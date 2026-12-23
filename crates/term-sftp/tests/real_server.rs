//! The file operations against OpenSSH's own file server, where this computer has one.
#![cfg(unix)]
#![allow(clippy::expect_used)]

use std::os::unix::fs::PermissionsExt;
use std::process::Stdio;

use term_sftp::SftpClient;

const SERVERS: [&str; 3] = [
    "/usr/lib/openssh/sftp-server",
    "/usr/libexec/sftp-server",
    "/usr/libexec/openssh/sftp-server",
];

#[test]
fn a_file_is_edited_in_place_renamed_and_given_permissions() {
    let Some(server) = SERVERS.iter().find(|p| std::path::Path::new(p).exists()) else {
        eprintln!("no sftp-server here: not tested");
        return;
    };
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("runtime");
    let mut child = rt.block_on(async {
        tokio::process::Command::new(server)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .expect("sftp-server")
    });
    let stream = tokio::io::join(
        child.stdout.take().expect("output"),
        child.stdin.take().expect("input"),
    );
    let client = SftpClient::start(stream).expect("start");

    let dir = tempfile::tempdir().expect("dir");
    let file = dir.path().join("app.conf");
    std::fs::write(&file, "a longer first version\n").expect("write");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).expect("mode");
    let remote = file.to_str().expect("path");
    let mode = |p: &std::path::Path| std::fs::metadata(p).expect("there").permissions().mode();

    let before = client.stamp(remote).expect("stamp");
    let copy = dir.path().join("copy");
    std::fs::write(&copy, "short\n").expect("write");
    client.overwrite(&copy, remote).expect("overwrite");
    assert_eq!(std::fs::read_to_string(&file).expect("read"), "short\n");
    assert_eq!(mode(&file) & 0o777, 0o640, "permissions stay");
    assert_ne!(client.stamp(remote).expect("stamp"), before);

    client.chmod(remote, 0o600).expect("chmod");
    assert_eq!(mode(&file) & 0o777, 0o600);
    assert_eq!(std::fs::read_to_string(&file).expect("read"), "short\n");

    let renamed = dir.path().join("new.conf");
    client
        .rename(remote, renamed.to_str().expect("path"))
        .expect("rename");
    assert!(renamed.exists() && !file.exists());
}
