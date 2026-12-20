//! SFTP for Tessarum: browse a server's files and move files both ways.
//!
//! [`SftpClient`] has a blocking interface, so the window can call it from a worker thread. It
//! runs on any byte stream, such as an SSH channel.
#![cfg_attr(test, allow(clippy::expect_used))]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::UNIX_EPOCH;

use russh_sftp::client::SftpSession;
use russh_sftp::protocol::OpenFlags;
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
    #[error("cannot start SFTP: {0}")]
    Start(String),
    /// A name is not safe to use as a local file name.
    #[error("`{0}` is not a safe file name")]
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

/// A file name that is safe to create locally: not empty, no separators, not `.` or `..`.
pub fn safe_name(name: &str) -> Result<&str> {
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\', '\0']) {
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
}

impl Progress {
    /// A fresh counter.
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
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
            progress.total.store(total, Ordering::Relaxed);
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
            }
            let mut dst = if resume {
                moved = have;
                progress.done.store(moved, Ordering::Relaxed);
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
                    progress.done.store(moved, Ordering::Relaxed);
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
            progress.total.store(total, Ordering::Relaxed);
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
            progress.done.store(moved, Ordering::Relaxed);
            let mut buf = vec![0u8; CHUNK];
            loop {
                let n = src.read(&mut buf).await.map_err(local_err)?;
                if n == 0 {
                    break;
                }
                dst.write_all(&buf[..n]).await.map_err(remote)?;
                moved += n as u64;
                progress.done.store(moved, Ordering::Relaxed);
            }
            dst.shutdown().await.map_err(remote)?;
            // A rename onto an existing file fails on many servers: clear the way first.
            if self.session.metadata(remote_path).await.is_ok() {
                self.session
                    .remove_file(remote_path)
                    .await
                    .map_err(remote)?;
            }
            self.session
                .rename(part.as_str(), remote_path)
                .await
                .map_err(remote)?;
            Ok(moved)
        })
    }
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
        for bad in ["", ".", "..", "a/b", "a\\b", "..\\x", "x\0y"] {
            assert!(safe_name(bad).is_err(), "{bad:?}");
        }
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
