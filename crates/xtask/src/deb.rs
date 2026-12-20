//! `cargo xtask deb`: a Debian package, assembled here in Rust (no dpkg-deb needed).
//!
//! A .deb is an `ar` archive of three members: `debian-binary`, `control.tar.gz` and
//! `data.tar.gz`.

use std::error::Error;
use std::io::Write;
use std::process::Command;

use flate2::Compression;
use flate2::write::GzEncoder;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const DESKTOP: &str = "[Desktop Entry]\nType=Application\nName=Tessarum\nComment=Terminal with tabs, SSH, SFTP and serial\nExec=tessarum\nIcon=utilities-terminal\nTerminal=false\nCategories=System;TerminalEmulator;\n";

/// Debian's name for the CPU of this machine.
fn deb_arch() -> Result<&'static str> {
    match std::env::consts::ARCH {
        "x86_64" => Ok("amd64"),
        "aarch64" => Ok("arm64"),
        other => Err(format!("no Debian architecture for {other}").into()),
    }
}

/// The `control` file.
fn control(version: &str, arch: &str, installed_kib: u64) -> String {
    format!(
        "Package: tessarum\nVersion: {version}\nSection: utils\nPriority: optional\nArchitecture: {arch}\nInstalled-Size: {installed_kib}\nMaintainer: Quix <quix.git@gmail.com>\nDepends: libc6, libxkbcommon0, libwayland-client0, libvulkan1\nDescription: Terminal with tabs, split panes, SSH, SFTP and serial\n Tessarum is a terminal written in Rust: tabs, panes, SSH with jump hosts,\n an SFTP panel, serial ports, an encrypted vault and sandboxed plugins.\n"
    )
}

fn tar_gz(files: &[(&str, &[u8], u32)], dirs: &[&str]) -> Result<Vec<u8>> {
    let gz = GzEncoder::new(Vec::new(), Compression::best());
    let mut tar = tar::Builder::new(gz);
    let header = |path: &str, size: u64, mode: u32, dir: bool| -> Result<tar::Header> {
        let mut h = tar::Header::new_gnu();
        h.set_path(path)?;
        h.set_size(size);
        h.set_mode(mode);
        h.set_uid(0);
        h.set_gid(0);
        h.set_mtime(0);
        h.set_entry_type(if dir {
            tar::EntryType::Directory
        } else {
            tar::EntryType::Regular
        });
        h.set_cksum();
        Ok(h)
    };
    for d in dirs {
        tar.append(&header(d, 0, 0o755, true)?, std::io::empty())?;
    }
    for (path, data, mode) in files {
        tar.append(&header(path, data.len() as u64, *mode, false)?, *data)?;
    }
    Ok(tar.into_inner()?.finish()?)
}

fn ar(members: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = b"!<arch>\n".to_vec();
    for (name, data) in members {
        out.extend(
            format!(
                "{name:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n",
                0,
                0,
                0,
                "100644",
                data.len()
            )
            .as_bytes(),
        );
        out.extend(*data);
        if data.len() % 2 == 1 {
            out.push(b'\n');
        }
    }
    out
}

/// Builds the package bytes.
pub fn build(version: &str, arch: &str, binary: &[u8]) -> Result<Vec<u8>> {
    let control_file = control(version, arch, binary.len().div_ceil(1024) as u64);
    let control_tar = tar_gz(&[("./control", control_file.as_bytes(), 0o644)], &["./"])?;
    let data_tar = tar_gz(
        &[
            ("./usr/bin/tessarum", binary, 0o755),
            (
                "./usr/share/applications/tessarum.desktop",
                DESKTOP.as_bytes(),
                0o644,
            ),
        ],
        &[
            "./",
            "./usr/",
            "./usr/bin/",
            "./usr/share/",
            "./usr/share/applications/",
        ],
    )?;
    Ok(ar(&[
        ("debian-binary", b"2.0\n"),
        ("control.tar.gz", &control_tar),
        ("data.tar.gz", &data_tar),
    ]))
}

/// Builds the release binary and writes `dist/tessarum_<version>_<arch>.deb`.
pub fn command() -> Result<()> {
    let root = crate::root()?;
    let status = Command::new("cargo")
        .args(["build", "--release", "--locked", "-p", "tessarum"])
        .current_dir(&root)
        .status()?;
    if !status.success() {
        return Err("the release build failed".into());
    }
    let binary = std::fs::read(root.join("target/release/tessarum"))?;
    let version = crate::version(&root)?;
    let arch = deb_arch()?;
    let bytes = build(&version, arch, &binary)?;
    let dist = root.join("dist");
    std::fs::create_dir_all(&dist)?;
    let out = dist.join(format!("tessarum_{version}_{arch}.deb"));
    std::fs::File::create(&out)?.write_all(&bytes)?;
    println!("{}", out.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]
    use super::*;

    #[test]
    fn the_archive_has_the_three_members_in_order() {
        let deb = build("1.2.3", "amd64", b"\x7fELF fake").expect("build");
        assert!(deb.starts_with(b"!<arch>\ndebian-binary   "));
        let text = String::from_utf8_lossy(&deb);
        let (a, b, c) = (
            text.find("debian-binary").expect("a"),
            text.find("control.tar.gz").expect("b"),
            text.find("data.tar.gz").expect("c"),
        );
        assert!(a < b && b < c);
    }

    #[test]
    fn dpkg_accepts_the_package() {
        if Command::new("dpkg-deb").arg("--version").output().is_err() {
            eprintln!("skipped: no dpkg-deb");
            return;
        }
        let dir = std::env::temp_dir().join(format!("tessarum-deb-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("t.deb");
        std::fs::write(
            &path,
            build("0.0.1", "amd64", b"#!fake binary\n").expect("build"),
        )
        .expect("write");
        let field = |f: &str| {
            let o = Command::new("dpkg-deb")
                .args(["-f", &path.display().to_string(), f])
                .output()
                .expect("run");
            assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
            String::from_utf8_lossy(&o.stdout).trim().to_string()
        };
        assert_eq!(field("Package"), "tessarum");
        assert_eq!(field("Version"), "0.0.1");
        assert_eq!(field("Architecture"), "amd64");
        let list = Command::new("dpkg-deb")
            .args(["-c", &path.display().to_string()])
            .output()
            .expect("run");
        let list = String::from_utf8_lossy(&list.stdout);
        assert!(
            list.contains(" usr/bin/tessarum") && list.contains("rwxr-xr-x"),
            "{list}"
        );
        assert!(list.contains("tessarum.desktop"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
