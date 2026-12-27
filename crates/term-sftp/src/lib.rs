//! SFTP for Tessarum: browse a server's files and move files both ways.
//!
//! [`SftpClient`] has a blocking interface, so the window can call it from a worker thread. It
//! runs on any byte stream, such as an SSH channel.
#![cfg_attr(test, allow(clippy::expect_used))]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::UNIX_EPOCH;
use term_api::i18n::trf;

use russh_sftp::client::SftpSession;
use russh_sftp::protocol::{FileAttributes, OpenFlags};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncSeekExt, AsyncWrite, AsyncWriteExt};
use tokio::runtime::Runtime;

/// What can go wrong.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The server refused or failed an operation.
    #[error("{0}")]
    Remote(String),
    /// A local file could not be read or written.
    #[error("{path}: {source}")]
    Local {
        /// The file.
        path: PathBuf,
        /// What happened.
        source: std::io::Error,
    },
    /// The client could not start.
    #[error("{}", trf("cannot start SFTP: {}", &[_0]))]
    Start(String),
    /// A name is not safe to use as a local file name.
    #[error("{}", trf("“{}” is not a safe file name", &[_0]))]
    UnsafeName(String),
}

/// Result alias.
pub type Result<T> = std::result::Result<T, Error>;

fn remote<E: std::fmt::Display>(e: E) -> Error {
    Error::Remote(e.to_string())
}

/// One item in a remote folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// File name, without the folder.
    pub name: String,
    /// A folder.
    pub is_dir: bool,
    /// A symbolic link.
    pub is_symlink: bool,
    /// Size in bytes.
    pub size: u64,
    /// Last change, seconds since 1970.
    pub modified: Option<u64>,
    /// Unix permission bits, such as 0o644.
    pub mode: Option<u32>,
}

/// Joins remote path parts with `/`, without doubling slashes.
pub fn join(folder: &str, name: &str) -> String {
    if folder.ends_with('/') {
        format!("{folder}{name}")
    } else {
        format!("{folder}/{name}")
    }
}

/// The folder part of a remote path (`/` stays `/`).
pub fn parent(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    match trimmed.rfind('/') {
        Some(0) | None => "/".to_string(),
        Some(i) => trimmed[..i].to_string(),
    }
}

/// A file name that is safe to create locally: not empty, no separators, not `.` or `..`. On
/// Windows also no `:`, which there names a drive (`C:x` leaves the folder) or a hidden stream.
pub fn safe_name(name: &str) -> Result<&str> {
    let drive = cfg!(windows) && name.contains(':');
    if drive || name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\', '\0']) {
        Err(Error::UnsafeName(name.to_string()))
    } else {
        Ok(name)
    }
}

/// Progress of a transfer, shared with the window.
#[derive(Debug, Default)]
pub struct Progress {
    /// Bytes moved so far.
    pub done: AtomicU64,
    /// Bytes expected in total (0 while unknown).
    pub total: AtomicU64,
    /// Files finished so far (a whole folder counts every file in it).
    pub files_done: AtomicU64,
    /// Files in the whole transfer (1 for a single file).
    pub files_total: AtomicU64,
    /// A folder transfer: the total is for the whole tree, and `base` is what the finished
    /// files already moved.
    tree: std::sync::atomic::AtomicBool,
    base: AtomicU64,
}

impl Progress {
    /// A fresh counter.
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// A file begins: its size, unless a folder transfer already knows the whole.
    fn begin(&self, size: u64) {
        if !self.tree.load(Ordering::Relaxed) {
            self.total.store(size, Ordering::Relaxed);
            self.files_total.store(1, Ordering::Relaxed);
        }
    }

    /// The current file has moved this many bytes.
    fn moved(&self, bytes: u64) {
        self.done
            .store(self.base.load(Ordering::Relaxed) + bytes, Ordering::Relaxed);
    }

    /// A folder transfer starts, with what it will move.
    fn begin_tree(&self, bytes: u64, files: u64) {
        self.tree.store(true, Ordering::Relaxed);
        self.total.store(bytes, Ordering::Relaxed);
        self.files_total.store(files, Ordering::Relaxed);
        self.files_done.store(0, Ordering::Relaxed);
        self.base.store(0, Ordering::Relaxed);
        self.done.store(0, Ordering::Relaxed);
    }

    /// A file of a folder transfer is finished.
    fn file_finished(&self, bytes: u64) {
        let base = self.base.fetch_add(bytes, Ordering::Relaxed) + bytes;
        self.done.store(base, Ordering::Relaxed);
        self.files_done.fetch_add(1, Ordering::Relaxed);
    }
}

/// A connection to a server's SFTP service.
pub struct SftpClient {
    rt: Runtime,
    session: SftpSession,
}

const CHUNK: usize = 64 * 1024;

impl SftpClient {
    /// Starts SFTP over `stream`. Blocks until the server has answered.
    pub fn start<S>(stream: S) -> Result<Self>
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .thread_name("tessarum-sftp")
            .build()
            .map_err(|e| Error::Start(e.to_string()))?;
        let session = rt
            .block_on(SftpSession::new(stream))
            .map_err(|e| Error::Start(e.to_string()))?;
        Ok(Self { rt, session })
    }

    /// The server's idea of a path: resolves `.`, `..` and relative names. `"."` is the home folder.
    pub fn resolve(&self, path: &str) -> Result<String> {
        self.rt
            .block_on(self.session.canonicalize(path))
            .map(|p| p.to_string())
            .map_err(remote)
    }

    /// The items in a folder: folders first, then files, each sorted by name ignoring case.
    pub fn list(&self, path: &str) -> Result<Vec<Entry>> {
        self.rt.block_on(async {
            let dir = self.session.read_dir(path).await.map_err(remote)?;
            let mut out: Vec<Entry> = dir
                .map(|e| {
                    let md = e.metadata();
                    let ft = e.file_type();
                    Entry {
                        name: e.file_name(),
                        is_dir: ft.is_dir(),
                        is_symlink: ft.is_symlink(),
                        size: md.len(),
                        modified: md
                            .modified()
                            .ok()
                            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                            .map(|d| d.as_secs()),
                        mode: md.permissions.map(|p| p & 0o7777),
                    }
                })
                .filter(|e| e.name != "." && e.name != "..")
                .collect();
            out.sort_by(|a, b| {
                b.is_dir
                    .cmp(&a.is_dir)
                    .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            });
            Ok(out)
        })
    }

    /// Makes a folder.
    pub fn mkdir(&self, path: &str) -> Result<()> {
        self.rt
            .block_on(self.session.create_dir(path))
            .map_err(remote)
    }

    /// Deletes a file, or an empty folder.
    pub fn remove(&self, path: &str, is_dir: bool) -> Result<()> {
        self.rt
            .block_on(async {
                if is_dir {
                    self.session.remove_dir(path).await
                } else {
                    self.session.remove_file(path).await
                }
            })
            .map_err(remote)
    }

    /// Size and time of change of a file.
    pub fn stamp(&self, path: &str) -> Result<(u64, Option<u64>)> {
        let found = self
            .rt
            .block_on(self.session.metadata(path))
            .map_err(remote)?;
        Ok((found.len(), found.mtime.map(u64::from)))
    }

    /// Sets the permission bits.
    pub fn chmod(&self, path: &str, mode: u32) -> Result<()> {
        let attributes = FileAttributes {
            permissions: Some(mode & 0o7777),
            ..FileAttributes::empty()
        };
        self.rt
            .block_on(self.session.set_metadata(path, attributes))
            .map_err(remote)
    }

    /// Writes the local file over the remote one where it is, so the file keeps its owner and
    /// permissions. For small files that were edited: an upload makes a new file instead.
    pub fn overwrite(&self, local: &Path, remote_path: &str) -> Result<u64> {
        self.rt.block_on(async {
            let bytes = tokio::fs::read(local)
                .await
                .map_err(|source| Error::Local {
                    path: local.to_path_buf(),
                    source,
                })?;
            let mut file = self
                .session
                .open_with_flags(remote_path, OpenFlags::WRITE | OpenFlags::TRUNCATE)
                .await
                .map_err(remote)?;
            file.write_all(&bytes).await.map_err(remote)?;
            file.shutdown().await.map_err(remote)?;
            Ok(bytes.len() as u64)
        })
    }

    /// Renames or moves.
    pub fn rename(&self, from: &str, to: &str) -> Result<()> {
        self.rt
            .block_on(self.session.rename(from, to))
            .map_err(remote)
    }

    /// Copies a remote file to `local`. The data goes to a temporary neighbour first (`.part`), so a
    /// failed transfer never leaves half a file under the final name. The part file is kept after a
    /// failure: the next download continues from where it stopped, provided the end of the part
    /// still matches the remote file (a changed file starts over).
    pub fn download(&self, remote_path: &str, local: &Path, progress: &Progress) -> Result<u64> {
        self.rt.block_on(async {
            let local_err = |source| Error::Local {
                path: local.to_path_buf(),
                source,
            };
            let mut src = self.session.open(remote_path).await.map_err(remote)?;
            let total = self
                .session
                .metadata(remote_path)
                .await
                .map(|m| m.len())
                .unwrap_or(0);
            progress.begin(total);
            let mut tmp_name = local.as_os_str().to_owned();
            tmp_name.push(".part");
            let tmp = PathBuf::from(tmp_name);
            let mut buf = vec![0u8; CHUNK];
            let mut moved = 0u64;
            let have = tokio::fs::metadata(&tmp)
                .await
                .map(|m| m.len())
                .unwrap_or(0);
            let mut resume = false;
            if have > 0 && have <= total {
                // Compare the last stretch of the part with the same stretch of the remote file.
                let from = have.saturating_sub(RESUME_CHECK as u64);
                let mut local_tail = vec![0u8; (have - from) as usize];
                let mut part = tokio::fs::File::open(&tmp).await.map_err(local_err)?;
                part.seek(std::io::SeekFrom::Start(from))
                    .await
                    .map_err(local_err)?;
                part.read_exact(&mut local_tail).await.map_err(local_err)?;
                src.seek(std::io::SeekFrom::Start(from))
                    .await
                    .map_err(local_err)?;
                let mut remote_tail = vec![0u8; local_tail.len()];
                resume =
                    src.read_exact(&mut remote_tail).await.is_ok() && remote_tail == local_tail;
                // A file rewritten since may still end the same way: its start tells.
                if resume {
                    let n = RESUME_CHECK.min(have as usize);
                    let (mut ours, mut theirs) = (vec![0u8; n], vec![0u8; n]);
                    part.seek(std::io::SeekFrom::Start(0))
                        .await
                        .map_err(local_err)?;
                    part.read_exact(&mut ours).await.map_err(local_err)?;
                    src.seek(std::io::SeekFrom::Start(0))
                        .await
                        .map_err(remote)?;
                    resume = src.read_exact(&mut theirs).await.is_ok() && ours == theirs;
                    src.seek(std::io::SeekFrom::Start(have))
                        .await
                        .map_err(remote)?;
                }
            }
            let mut dst = if resume {
                moved = have;
                progress.moved(moved);
                tokio::fs::OpenOptions::new()
                    .append(true)
                    .open(&tmp)
                    .await
                    .map_err(local_err)?
            } else {
                src.seek(std::io::SeekFrom::Start(0))
                    .await
                    .map_err(local_err)?;
                tokio::fs::File::create(&tmp).await.map_err(local_err)?
            };
            let result: Result<()> = async {
                loop {
                    let n = src.read(&mut buf).await.map_err(remote)?;
                    if n == 0 {
                        break;
                    }
                    dst.write_all(&buf[..n]).await.map_err(local_err)?;
                    moved += n as u64;
                    progress.moved(moved);
                }
                dst.flush().await.map_err(local_err)
            }
            .await;
            drop(dst);
            match result {
                Ok(()) => {
                    tokio::fs::rename(&tmp, local).await.map_err(local_err)?;
                    Ok(moved)
                }
                // The part file stays so that the next try can continue.
                Err(e) => Err(e),
            }
        })
    }

    /// Copies a local file to the server as `remote_path`. The data goes to `remote_path.part`
    /// first and is renamed when complete, so a half-sent file never sits under the real name. After
    /// an interruption the part file stays and the next upload continues from it, provided its end
    /// still matches the local file (a changed file starts over).
    pub fn upload(&self, local: &Path, remote_path: &str, progress: &Progress) -> Result<u64> {
        self.rt.block_on(async {
            let local_err = |source| Error::Local {
                path: local.to_path_buf(),
                source,
            };
            let mut src = tokio::fs::File::open(local).await.map_err(local_err)?;
            let total = src.metadata().await.map(|m| m.len()).unwrap_or(0);
            progress.begin(total);
            let part = format!("{remote_path}.part");
            let have = self
                .session
                .metadata(part.as_str())
                .await
                .map(|m| m.len())
                .unwrap_or(0);
            let mut resume = false;
            if have > 0 && have <= total {
                let from = have.saturating_sub(RESUME_CHECK as u64);
                let mut remote_tail = vec![0u8; (have - from) as usize];
                let mut local_tail = vec![0u8; remote_tail.len()];
                if let Ok(mut r) = self.session.open(part.as_str()).await {
                    resume = r.seek(std::io::SeekFrom::Start(from)).await.is_ok()
                        && r.read_exact(&mut remote_tail).await.is_ok();
                }
                if resume {
                    src.seek(std::io::SeekFrom::Start(from))
                        .await
                        .map_err(local_err)?;
                    src.read_exact(&mut local_tail).await.map_err(local_err)?;
                    resume = remote_tail == local_tail;
                }
                if resume {
                    let n = RESUME_CHECK.min(have as usize);
                    let (mut ours, mut theirs) = (vec![0u8; n], vec![0u8; n]);
                    src.seek(std::io::SeekFrom::Start(0))
                        .await
                        .map_err(local_err)?;
                    src.read_exact(&mut ours).await.map_err(local_err)?;
                    resume = match self.session.open(part.as_str()).await {
                        Ok(mut r) => r.read_exact(&mut theirs).await.is_ok() && ours == theirs,
                        Err(_) => false,
                    };
                }
            }
            let mut dst = if resume {
                let mut f = self
                    .session
                    .open_with_flags(part.as_str(), OpenFlags::WRITE)
                    .await
                    .map_err(remote)?;
                f.seek(std::io::SeekFrom::Start(have))
                    .await
                    .map_err(remote)?;
                f
            } else {
                self.session.create(part.as_str()).await.map_err(remote)?
            };
            let mut moved = if resume { have } else { 0 };
            src.seek(std::io::SeekFrom::Start(moved))
                .await
                .map_err(local_err)?;
            progress.moved(moved);
            let mut buf = vec![0u8; CHUNK];
            loop {
                let n = src.read(&mut buf).await.map_err(local_err)?;
                if n == 0 {
                    break;
                }
                dst.write_all(&buf[..n]).await.map_err(remote)?;
                moved += n as u64;
                progress.moved(moved);
            }
            dst.shutdown().await.map_err(remote)?;
            self.put_in_place(&part, remote_path).await?;
            Ok(moved)
        })
    }

    /// Gives the finished `part` the name `remote_path`. What stands there is never gone before
    /// the new file is in: a link stays a link, and the permissions stay as they were.
    async fn put_in_place(&self, part: &str, remote_path: &str) -> Result<()> {
        let mut target = remote_path.to_string();
        if self
            .session
            .symlink_metadata(remote_path)
            .await
            .is_ok_and(|m| m.is_symlink())
        {
            // The file the link leads to is the one to replace.
            let real = self
                .session
                .canonicalize(remote_path)
                .await
                .map_err(remote)?;
            target = real.to_string();
        }
        let old = self.session.metadata(target.as_str()).await.ok();
        if let Some(mode) = old.as_ref().and_then(|m| m.permissions) {
            let attributes = FileAttributes {
                permissions: Some(mode & 0o7777),
                ..FileAttributes::empty()
            };
            // Some servers keep no permissions; the file is still worth having.
            if let Err(e) = self.session.set_metadata(part, attributes).await {
                tracing::debug!(%e, "cannot keep the permissions");
            }
        }
        // In one step where the server can (OpenSSH).
        if self
            .session
            .posix_rename(part, target.as_str())
            .await
            .map_err(remote)?
        {
            return Ok(());
        }
        if old.is_none() {
            return self
                .session
                .rename(part, target.as_str())
                .await
                .map_err(remote);
        }
        // Elsewhere a rename onto a file fails: the old one steps aside and comes back if the
        // new one cannot take its place.
        let aside = format!("{target}.tessarum-old");
        self.session
            .rename(target.as_str(), aside.as_str())
            .await
            .map_err(remote)?;
        if let Err(e) = self.session.rename(part, target.as_str()).await {
            if let Err(back) = self.session.rename(aside.as_str(), target.as_str()).await {
                tracing::warn!(%back, %aside, "the old file is left under this name");
            }
            return Err(remote(e));
        }
        if let Err(e) = self.session.remove_file(aside.as_str()).await {
            tracing::warn!(%e, %aside, "cannot remove the old copy");
        }
        Ok(())
    }

    /// Copies a remote folder, with everything in it, to `local` (which is made). Returns the
    /// bytes moved. Links are skipped, so a loop cannot trap the walk.
    pub fn download_tree(
        &self,
        remote_dir: &str,
        local: &Path,
        progress: &Progress,
    ) -> Result<u64> {
        let local_err = |source| Error::Local {
            path: local.to_path_buf(),
            source,
        };
        // First walk: what is there, so the bar knows the whole.
        let mut dirs = vec![(remote_dir.to_string(), PathBuf::new())];
        let mut files: Vec<(String, PathBuf, u64)> = Vec::new();
        let mut folders: Vec<PathBuf> = vec![PathBuf::new()];
        while let Some((rdir, rel)) = dirs.pop() {
            for e in self.list(&rdir)? {
                if e.is_symlink {
                    continue;
                }
                let name = safe_name(&e.name)?.to_string();
                let child = rel.join(&name);
                let rpath = join(&rdir, &name);
                if e.is_dir {
                    folders.push(child.clone());
                    dirs.push((rpath, child));
                } else {
                    files.push((rpath, child, e.size));
                }
            }
        }
        progress.begin_tree(files.iter().map(|f| f.2).sum(), files.len() as u64);
        for f in &folders {
            std::fs::create_dir_all(local.join(f)).map_err(local_err)?;
        }
        let mut moved = 0;
        for (rpath, rel, size) in files {
            let n = self.download(&rpath, &local.join(&rel), progress)?;
            progress.file_finished(n);
            moved += n;
            let _ = size;
        }
        Ok(moved)
    }

    /// Copies a local folder, with everything in it, to the server as `remote_dir`. Links are
    /// skipped. Returns the bytes moved.
    pub fn upload_tree(&self, local: &Path, remote_dir: &str, progress: &Progress) -> Result<u64> {
        let mut folders = vec![remote_dir.to_string()];
        let mut files = Vec::new();
        collect_local(local, remote_dir, &mut folders, &mut files)?;
        self.upload_collected(&folders, files, progress)
    }

    /// Copies several local files and folders into the server folder `remote_dir`, each under
    /// its own name, as one transfer: the progress counts all of it.
    pub fn upload_paths(
        &self,
        paths: &[PathBuf],
        remote_dir: &str,
        progress: &Progress,
    ) -> Result<u64> {
        let mut named = Vec::new();
        for path in paths {
            let name = path.file_name().and_then(|n| n.to_str()).ok_or_else(|| {
                Error::Remote(trf("“{}” has no name", &[&path.display().to_string()]))
            })?;
            named.push((path.clone(), name.to_string()));
        }
        self.upload_named(&named, remote_dir, progress)
    }

    /// As [`Self::upload_paths`], each under the name given beside it.
    pub fn upload_named(
        &self,
        items: &[(PathBuf, String)],
        remote_dir: &str,
        progress: &Progress,
    ) -> Result<u64> {
        let mut folders = Vec::new();
        let mut files = Vec::new();
        for (path, name) in items {
            let target = join(remote_dir, safe_name(name)?);
            if path.is_dir() {
                folders.push(target.clone());
                collect_local(path, &target, &mut folders, &mut files)?;
            } else {
                let size = std::fs::metadata(path)
                    .map_err(|source| Error::Local {
                        path: path.clone(),
                        source,
                    })?
                    .len();
                files.push((path.clone(), target, size));
            }
        }
        self.upload_collected(&folders, files, progress)
    }

    fn upload_collected(
        &self,
        folders: &[String],
        files: Vec<(PathBuf, String, u64)>,
        progress: &Progress,
    ) -> Result<u64> {
        progress.begin_tree(files.iter().map(|f| f.2).sum(), files.len() as u64);
        for f in folders {
            // An existing folder is fine: a folder may be sent again.
            let _ = self.mkdir(f);
        }
        let mut moved = 0;
        for (path, rpath, _) in files {
            let n = self.upload(&path, &rpath, progress)?;
            progress.file_finished(n);
            moved += n;
        }
        Ok(moved)
    }
}

/// Walks a local folder: the folders to make on the server and the files to send, links skipped.
fn collect_local(
    local: &Path,
    remote_dir: &str,
    folders: &mut Vec<String>,
    files: &mut Vec<(PathBuf, String, u64)>,
) -> Result<()> {
    let local_err = |path: &Path| {
        let path = path.to_path_buf();
        move |source| Error::Local { path, source }
    };
    let mut stack = vec![(local.to_path_buf(), remote_dir.to_string())];
    while let Some((dir, rdir)) = stack.pop() {
        for item in std::fs::read_dir(&dir).map_err(local_err(&dir))? {
            let item = item.map_err(local_err(&dir))?;
            let kind = item.file_type().map_err(local_err(&dir))?;
            let name = item.file_name().to_string_lossy().into_owned();
            let rpath = join(&rdir, safe_name(&name)?);
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                folders.push(rpath.clone());
                stack.push((item.path(), rpath));
            } else if kind.is_file() {
                let size = item.metadata().map(|m| m.len()).unwrap_or(0);
                files.push((item.path(), rpath, size));
            }
        }
    }
    Ok(())
}

/// How much of the end of a part file is compared with the remote file before resuming.
const RESUME_CHECK: usize = 64 * 1024;

/// `1.4 MB`-style size for lists.
pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut unit = 0;
    while v >= 1000.0 && unit < UNITS.len() - 1 {
        v /= 1000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_join_and_climb() {
        assert_eq!(join("/home/ann", "a.txt"), "/home/ann/a.txt");
        assert_eq!(join("/", "etc"), "/etc");
        assert_eq!(parent("/home/ann"), "/home");
        assert_eq!(parent("/home/ann/"), "/home");
        assert_eq!(parent("/home"), "/");
        assert_eq!(parent("/"), "/");
        assert_eq!(parent("relative"), "/");
    }

    #[test]
    fn names_that_could_escape_a_folder_are_refused() {
        assert!(safe_name("report.pdf").is_ok());
        assert_eq!(safe_name("C:x").is_ok(), !cfg!(windows));
        for bad in ["", ".", "..", "a/b", "a\\b", "..\\x", "x\0y"] {
            assert!(safe_name(bad).is_err(), "{bad:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_to_upload_is_walked_without_following_links() {
        let dir = tempfile::tempdir().expect("folder");
        let root = dir.path();
        std::fs::create_dir(root.join("sub")).expect("sub");
        std::fs::write(root.join("sub/a.txt"), "abc").expect("file");
        // A link could lead out of the folder, or round in a circle.
        std::os::unix::fs::symlink("/etc", root.join("out")).expect("link");
        std::os::unix::fs::symlink(root, root.join("sub/again")).expect("link");
        let (mut folders, mut files) = (Vec::new(), Vec::new());
        collect_local(root, "/srv/x", &mut folders, &mut files).expect("walked");
        assert_eq!(folders, ["/srv/x/sub"]);
        let sent: Vec<(&str, u64)> = files.iter().map(|f| (f.1.as_str(), f.2)).collect();
        assert_eq!(sent, [("/srv/x/sub/a.txt", 3)]);
    }

    #[test]
    fn sizes_read_like_a_file_manager() {
        assert_eq!(human_size(0), "0 B");
        assert_eq!(human_size(999), "999 B");
        assert_eq!(human_size(1_500), "1.5 KB");
        assert_eq!(human_size(2_500_000), "2.5 MB");
        assert_eq!(human_size(7_000_000_000), "7.0 GB");
    }
}
