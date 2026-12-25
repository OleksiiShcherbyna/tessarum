//! Talks to an SSH server started inside the test: host key question, password, data both ways,
//! changed key refused.

#![allow(clippy::expect_used)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use russh::keys::{Algorithm, PrivateKey};
use russh::server::{self, Auth, Msg, Server as _, Session};
use russh::{Channel, ChannelId};
use term_api::Transport;
use term_ssh::{HostStore, Later, SshTransport, Target};

#[derive(Clone)]
struct Echo {
    shell: Option<ChannelId>,
    channels: Arc<std::sync::Mutex<std::collections::HashMap<ChannelId, Channel<Msg>>>>,
}

impl Echo {
    fn new() -> Echo {
        Echo {
            shell: None,
            channels: Arc::default(),
        }
    }
}

impl server::Server for Echo {
    type Handler = Echo;
    fn new_client(&mut self, _: Option<std::net::SocketAddr>) -> Echo {
        Echo::new()
    }
}

impl server::Handler for Echo {
    type Error = russh::Error;

    async fn auth_openssh_certificate(
        &mut self,
        user: &str,
        certificate: &russh::keys::Certificate,
    ) -> Result<Auth, Self::Error> {
        // `cleo` is let in by certificate and by nothing else.
        let named = certificate.valid_principals().iter().any(|p| p == user);
        Ok(if user == "cleo" && named {
            Auth::Accept
        } else {
            Auth::reject()
        })
    }

    async fn auth_none(&mut self, user: &str) -> Result<Auth, Self::Error> {
        // `kay` has no password login, only a verification code.
        Ok(if user == "kay" {
            Auth::Reject {
                proceed_with_methods: Some(russh::MethodSet::from(
                    &[russh::MethodKind::KeyboardInteractive][..],
                )),
                partial_success: false,
            }
        } else {
            Auth::reject()
        })
    }

    async fn auth_keyboard_interactive<'a>(
        &'a mut self,
        user: &str,
        _submethods: &str,
        response: Option<server::Response<'a>>,
    ) -> Result<Auth, Self::Error> {
        if user != "kay" {
            return Ok(Auth::reject());
        }
        match response {
            None => Ok(Auth::Partial {
                name: "Two step login".into(),
                instructions: "A code was sent to you.".into(),
                prompts: std::borrow::Cow::Owned(vec![("Verification code: ".into(), false)]),
            }),
            Some(mut r) => Ok(if r.next().as_deref() == Some(b"123456".as_slice()) {
                Auth::Accept
            } else {
                Auth::reject()
            }),
        }
    }

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        Ok(if user == "ann" && password == "secret" {
            Auth::Accept
        } else {
            Auth::reject()
        })
    }

    async fn channel_open_session(
        &mut self,
        channel: Channel<Msg>,
        reply: server::ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.channels
            .lock()
            .expect("lock")
            .insert(channel.id(), channel);
        reply.accept().await;
        Ok(())
    }

    async fn subsystem_request(
        &mut self,
        channel: ChannelId,
        name: &str,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let taken = self.channels.lock().expect("lock").remove(&channel);
        match (name, taken, sftp_server_path()) {
            ("sftp", Some(ch), Some(bin)) => {
                session.channel_success(channel)?;
                tokio::spawn(async move {
                    let Ok(mut child) = tokio::process::Command::new(bin)
                        .stdin(std::process::Stdio::piped())
                        .stdout(std::process::Stdio::piped())
                        .spawn()
                    else {
                        return;
                    };
                    let (Some(mut stdin), Some(mut stdout)) =
                        (child.stdin.take(), child.stdout.take())
                    else {
                        return;
                    };
                    let (mut rd, mut wr) = tokio::io::split(ch.into_stream());
                    let up = tokio::io::copy(&mut rd, &mut stdin);
                    let down = tokio::io::copy(&mut stdout, &mut wr);
                    let _ = tokio::join!(up, down);
                    let _ = child.kill().await;
                });
                Ok(())
            }
            _ => session.channel_failure(channel),
        }
    }

    /// Acts as a program on the server that opens a window: it shows the key it was given to
    /// the client, then says something to the display.
    async fn x11_request(
        &mut self,
        _channel: ChannelId,
        _single_connection: bool,
        protocol: &str,
        cookie: &str,
        _screen: u32,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let key: Vec<u8> = (0..cookie.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&cookie[i..i + 2], 16).expect("hex"))
            .collect();
        let message = x11_setup(protocol, &key);
        let handle = session.handle();
        tokio::spawn(async move {
            let Ok(window) = handle.channel_open_x11("127.0.0.1", 1).await else {
                return;
            };
            let mut stream = window.into_stream();
            let _ = tokio::io::AsyncWriteExt::write_all(&mut stream, &message).await;
            let mut rest = Vec::new();
            let _ = tokio::io::AsyncReadExt::read_to_end(&mut stream, &mut rest).await;
        });
        Ok(())
    }

    async fn pty_request(
        &mut self,
        channel: ChannelId,
        _term: &str,
        _c: u32,
        _r: u32,
        _pw: u32,
        _ph: u32,
        _modes: &[(russh::Pty, u32)],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        session.channel_success(channel)
    }

    async fn shell_request(
        &mut self,
        channel: ChannelId,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.shell = Some(channel);
        session.channel_success(channel)?;
        session.data(channel, b"welcome\r\n".to_vec())
    }

    async fn exec_request(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        session.channel_success(channel)?;
        let mut out = b"ran: ".to_vec();
        out.extend_from_slice(data);
        session.data(channel, out)?;
        session.exit_status_request(channel, 0)?;
        session.eof(channel)?;
        session.close(channel)
    }

    async fn channel_open_direct_tcpip(
        &mut self,
        channel: Channel<Msg>,
        host: &str,
        port: u32,
        _originator_address: &str,
        _originator_port: u32,
        reply: server::ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        if let Ok(mut tcp) = tokio::net::TcpStream::connect(format!("{host}:{port}")).await {
            reply.accept().await;
            tokio::spawn(async move {
                let mut stream = channel.into_stream();
                let _ = tokio::io::copy_bidirectional(&mut tcp, &mut stream).await;
            });
        }
        Ok(())
    }

    async fn tcpip_forward(
        &mut self,
        address: &str,
        port: &mut u32,
        session: &mut Session,
    ) -> Result<bool, Self::Error> {
        let Ok(listener) = tokio::net::TcpListener::bind((address, *port as u16)).await else {
            return Ok(false);
        };
        let Ok(local) = listener.local_addr() else {
            return Ok(false);
        };
        *port = u32::from(local.port());
        let (handle, address, bound) = (session.handle(), address.to_string(), *port);
        tokio::spawn(async move {
            while let Ok((mut tcp, peer)) = listener.accept().await {
                let Ok(channel) = handle
                    .channel_open_forwarded_tcpip(
                        address.clone(),
                        bound,
                        peer.ip().to_string(),
                        u32::from(peer.port()),
                    )
                    .await
                else {
                    continue;
                };
                tokio::spawn(async move {
                    let mut stream = channel.into_stream();
                    let _ = tokio::io::copy_bidirectional(&mut tcp, &mut stream).await;
                });
            }
        });
        Ok(true)
    }

    async fn data(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        if self.shell != Some(channel) {
            return Ok(());
        }
        if data.starts_with(b"flood") {
            let mut much = vec![b'.'; FLOOD];
            much.extend_from_slice(b"end of the flood");
            return session.data(channel, much);
        }
        let mut reply = b"got: ".to_vec();
        reply.extend_from_slice(data);
        session.data(channel, reply)
    }
}

/// OpenSSH's SFTP service, when this machine has it (the SFTP tests are skipped without it).
fn sftp_server_path() -> Option<std::path::PathBuf> {
    [
        "/usr/lib/openssh/sftp-server",
        "/usr/libexec/sftp-server",
        "/usr/lib/ssh/sftp-server",
        "/usr/libexec/openssh/sftp-server",
    ]
    .iter()
    .map(std::path::PathBuf::from)
    .find(|p| p.exists())
}

/// Starts a server on a free port with the given host key; returns the port.
fn start_server(key: PrivateKey) -> u16 {
    start_server_with(key, Vec::new())
}

fn start_server_with(key: PrivateKey, certificates: Vec<russh::keys::Certificate>) -> u16 {
    start_server_keys(vec![key], certificates)
}

fn start_server_keys(keys: Vec<PrivateKey>, certificates: Vec<russh::keys::Certificate>) -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    listener.set_nonblocking(true).expect("nonblocking");
    let port = listener.local_addr().expect("addr").port();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("rt");
        rt.block_on(async move {
            let listener = tokio::net::TcpListener::from_std(listener).expect("listener");
            let config = Arc::new(server::Config {
                keys,
                certificates,
                auth_rejection_time: Duration::from_millis(1),
                auth_rejection_time_initial: Some(Duration::ZERO),
                ..server::Config::default()
            });
            let _ = Echo::new().run_on_socket(config, &listener).await;
        });
    });
    port
}

fn certificate(
    of: &PrivateKey,
    by: &PrivateKey,
    host: bool,
    name: &str,
) -> russh::keys::Certificate {
    use russh::keys::ssh_key::certificate::{Builder, CertType};
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_secs();
    let mut b = Builder::new_with_random_nonce(
        &mut rand::rng(),
        of.public_key().key_data().clone(),
        now - 60,
        now + 3600,
    )
    .expect("builder");
    b.cert_type(if host { CertType::Host } else { CertType::User })
        .expect("type");
    b.valid_principal(name).expect("principal");
    b.sign(by).expect("sign")
}

fn host_key() -> PrivateKey {
    PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).expect("key")
}

fn target(port: u16, user: &str) -> Target {
    Target {
        password_later: None,
        passphrase_later: None,
        host: "127.0.0.1".into(),
        port,
        user: user.into(),
        identities: vec![std::path::PathBuf::from("/nonexistent/key")],
        use_agent: false,
        identity_agent: None,
        forward_agent: false,
        x11: None,
        forwards: Vec::new(),
        password: None,
        key_passphrase: None,
        jump: None,
        command: None,
        after_connect: None,
        shell_command: None,
    }
}

/// Reads output on a thread so tests can wait for text with a deadline.
struct Screen {
    text: Arc<std::sync::Mutex<String>>,
    t: Arc<SshTransport>,
}

impl Screen {
    fn new(t: SshTransport) -> Self {
        let t = Arc::new(t);
        let text = Arc::new(std::sync::Mutex::new(String::new()));
        let (reader, sink) = (Arc::clone(&t), Arc::clone(&text));
        std::thread::spawn(move || {
            let mut buf = [0u8; 1024];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 {
                    break;
                }
                sink.lock()
                    .expect("lock")
                    .push_str(&String::from_utf8_lossy(&buf[..n]));
            }
        });
        Self { text, t }
    }

    fn wait_for(&self, needle: &str) {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(20) {
            if self.text.lock().expect("lock").contains(needle) {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!(
            "never saw {needle:?}; screen:\n{}",
            self.text.lock().expect("lock")
        );
    }

    fn type_line(&self, s: &str) {
        self.t
            .write_all(format!("{s}\r").as_bytes())
            .expect("write");
    }

    fn text(&self) -> String {
        self.text.lock().expect("lock").clone()
    }
}

fn open(port: u16, user: &str, store: &HostStore) -> Screen {
    Screen::new(SshTransport::connect(target(port, user), store.clone(), 80, 24).expect("connect"))
}

#[test]
fn new_host_password_and_data_then_the_host_is_remembered_and_a_changed_key_refused() {
    let dir = tempfile::tempdir().expect("dir");
    let store = HostStore::new(dir.path().join("known_hosts"), None);
    let port = start_server(host_key());

    // First visit: the host is new, ask, then the password.
    let s = open(port, "ann", &store);
    s.wait_for("Continue connecting (yes/no)?");
    assert!(s.text().contains("SHA256:"));
    s.type_line("yes");
    s.wait_for("ann@127.0.0.1's password:");
    s.type_line("secret");
    s.wait_for("welcome");
    assert!(
        !s.text().contains("secret"),
        "the password must not be echoed"
    );
    s.type_line("hi");
    s.wait_for("got: hi");
    s.t.close();

    // Second visit: known now, no question.
    let s2 = open(port, "ann", &store);
    s2.wait_for("password:");
    assert!(!s2.text().contains("Continue connecting"));
    s2.type_line("secret");
    s2.wait_for("welcome");
    s2.t.close();

    // Same address, different key: refused before any password is asked.
    let port_changed = start_server(host_key());
    let store2 = HostStore::new(dir.path().join("known_hosts"), None);
    // Pretend the new server lives at the remembered address and port.
    let known_text = std::fs::read_to_string(dir.path().join("known_hosts")).expect("read");
    let moved = known_text.replace(
        &format!("[127.0.0.1]:{port}"),
        &format!("[127.0.0.1]:{port_changed}"),
    );
    std::fs::write(dir.path().join("known_hosts"), moved).expect("write");
    let s3 = open(port_changed, "ann", &store2);
    s3.wait_for("HAS CHANGED");
    assert!(!s3.text().contains("password:"));
}

fn ecdsa_key() -> PrivateKey {
    let curve = russh::keys::EcdsaCurve::NistP256;
    PrivateKey::random(&mut rand::rng(), Algorithm::Ecdsa { curve }).expect("key")
}

#[test]
fn a_known_host_with_a_key_of_another_type_is_warned_about() {
    let dir = tempfile::tempdir().expect("dir");
    let store = HostStore::new(dir.path().join("known_hosts"), None);
    let port = start_server(ecdsa_key());
    store
        .learn("127.0.0.1", port, host_key().public_key())
        .expect("learn");
    let s = open(port, "ann", &store);
    s.wait_for("KEY OF ANOTHER TYPE");
    s.type_line("no");
    s.wait_for("Cannot connect");
    assert!(!s.text().contains("password:"), "{}", s.text());
}

#[test]
fn a_server_with_several_keys_is_asked_for_the_remembered_type() {
    let dir = tempfile::tempdir().expect("dir");
    let store = HostStore::new(dir.path().join("known_hosts"), None);
    let remembered = ecdsa_key();
    let port = start_server_keys(vec![host_key(), remembered.clone()], Vec::new());
    store
        .learn("127.0.0.1", port, remembered.public_key())
        .expect("learn");
    // Ed25519 is preferred otherwise, and would be a key of another type.
    let s = open(port, "ann", &store);
    s.wait_for("password:");
    assert!(!s.text().contains("Continue connecting"), "{}", s.text());
    s.t.close();
}

#[test]
fn saying_no_to_a_new_host_stops_the_connection() {
    let dir = tempfile::tempdir().expect("dir");
    let store = HostStore::new(dir.path().join("known_hosts"), None);
    let port = start_server(host_key());
    let s = open(port, "ann", &store);
    s.wait_for("(yes/no)?");
    s.type_line("no");
    s.wait_for("Cannot connect");
    assert!(!dir.path().join("known_hosts").exists());
}

#[test]
fn a_server_vouched_for_by_a_trusted_authority_is_not_asked_about() {
    let dir = tempfile::tempdir().expect("dir");
    let known = dir.path().join("known_hosts");
    let authority = host_key();
    let key = host_key();
    let cert = certificate(&key, &authority, true, "127.0.0.1");
    let port = start_server_with(key, vec![cert]);
    let line = format!(
        "@cert-authority [127.0.0.1]:{port} {}\n",
        authority.public_key().to_openssh().expect("text")
    );
    std::fs::write(&known, line).expect("write");
    let s = open(port, "ann", &HostStore::new(known.clone(), None));
    s.wait_for("password:");
    assert!(!s.text().contains("Continue connecting"), "{}", s.text());
    s.t.close();

    // Another authority than the trusted one: the server is as unknown as without it.
    let other = format!(
        "@cert-authority * {}\n",
        host_key().public_key().to_openssh().expect("text")
    );
    std::fs::write(&known, other).expect("write");
    let s = open(port, "ann", &HostStore::new(known, None));
    s.wait_for("Continue connecting (yes/no)?");
    assert!(
        s.text().contains("certificate is not accepted"),
        "{}",
        s.text()
    );
    s.t.close();
}

#[test]
fn a_certificate_beside_the_key_file_signs_in() {
    let dir = tempfile::tempdir().expect("dir");
    let store = HostStore::new(dir.path().join("known_hosts"), None);
    let port = start_server(host_key());
    let key = host_key();
    let path = dir.path().join("id_ed25519");
    let text = key
        .to_openssh(russh::keys::ssh_key::LineEnding::LF)
        .expect("text");
    std::fs::write(&path, text.as_bytes()).expect("write");
    let cert = certificate(&key, &host_key(), false, "cleo");
    std::fs::write(
        dir.path().join("id_ed25519-cert.pub"),
        cert.to_openssh().expect("text"),
    )
    .expect("write");
    let mut wanted = target(port, "cleo");
    wanted.identities = vec![path];
    let s = Screen::new(SshTransport::connect(wanted, store, 80, 24).expect("connect"));
    s.wait_for("Continue connecting (yes/no)?");
    s.type_line("yes");
    s.wait_for("Signed in with a certificate.");
    s.wait_for("welcome");
}

#[test]
fn a_line_given_for_after_connecting_is_typed_once_the_shell_speaks() {
    let dir = tempfile::tempdir().expect("dir");
    let store = HostStore::new(dir.path().join("known_hosts"), None);
    let port = start_server(host_key());
    let mut wanted = target(port, "ann");
    wanted.after_connect = Some("cd /srv && ls".into());
    let s = Screen::new(SshTransport::connect(wanted, store, 80, 24).expect("connect"));
    s.wait_for("Continue connecting (yes/no)?");
    s.type_line("yes");
    s.wait_for("password:");
    s.type_line("secret");
    s.wait_for("got: cd /srv && ls");
    assert_eq!(s.text().matches("got: cd /srv").count(), 1);
}

#[test]
fn a_wrong_password_is_refused_three_times() {
    let dir = tempfile::tempdir().expect("dir");
    let store = HostStore::new(dir.path().join("known_hosts"), None);
    let port = start_server(host_key());
    let s = open(port, "ann", &store);
    s.wait_for("(yes/no)?");
    s.type_line("yes");
    for _ in 0..3 {
        s.wait_for("password:");
        s.type_line("wrong");
        std::thread::sleep(Duration::from_millis(300));
    }
    s.wait_for("Authentication failed.");
}

#[test]
fn a_forwarded_port_reaches_a_service_behind_the_server() {
    use std::io::{Read, Write};
    // A tiny service that answers "pong" to anything.
    let service = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let service_port = service.local_addr().expect("addr").port();
    std::thread::spawn(move || {
        for conn in service.incoming().flatten() {
            let mut conn = conn;
            let mut buf = [0u8; 16];
            if conn.read(&mut buf).is_ok() {
                let _ = conn.write_all(b"pong");
            }
        }
    });
    let free = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let local_port = free.local_addr().expect("addr").port();
    drop(free);

    let dir = tempfile::tempdir().expect("dir");
    let store = HostStore::new(dir.path().join("known_hosts"), None);
    let port = start_server(host_key());
    let mut t = target(port, "ann");
    t.forwards = vec![
        term_ssh::Forward::parse(&format!("{local_port}:127.0.0.1:{service_port}"))
            .expect("forward"),
    ];
    let s = Screen::new(SshTransport::connect(t, store, 80, 24).expect("connect"));
    s.wait_for("(yes/no)?");
    s.type_line("yes");
    s.wait_for("password:");
    s.type_line("secret");
    s.wait_for("Forwarding");
    s.wait_for("welcome");

    let mut c =
        std::net::TcpStream::connect(("127.0.0.1", local_port)).expect("connect to the forward");
    c.set_read_timeout(Some(Duration::from_secs(10)))
        .expect("timeout");
    c.write_all(b"ping").expect("write");
    let mut got = [0u8; 4];
    if let Err(e) = c.read_exact(&mut got) {
        std::thread::sleep(Duration::from_millis(300));
        panic!("read failed: {e}; screen:\n{}", s.text());
    }
    assert_eq!(&got, b"pong");
    s.t.close();
}

#[test]
fn sftp_over_the_same_connection_lists_uploads_downloads_renames_and_removes() {
    if sftp_server_path().is_none() {
        eprintln!("skipped: no sftp-server on this machine");
        return;
    }
    let dir = tempfile::tempdir().expect("dir");
    let store = HostStore::new(dir.path().join("known_hosts"), None);
    let port = start_server(host_key());
    let transport = SshTransport::connect(target(port, "ann"), store, 80, 24).expect("connect");
    let transport = Arc::new(transport);
    let screen = Screen {
        text: Arc::new(std::sync::Mutex::new(String::new())),
        t: Arc::clone(&transport),
    };
    let sink = Arc::clone(&screen.text);
    let reader = Arc::clone(&transport);
    std::thread::spawn(move || {
        let mut buf = [0u8; 1024];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 {
                break;
            }
            sink.lock()
                .expect("lock")
                .push_str(&String::from_utf8_lossy(&buf[..n]));
        }
    });
    screen.wait_for("(yes/no)?");
    screen.type_line("yes");
    screen.wait_for("password:");
    screen.type_line("secret");
    screen.wait_for("welcome");

    let stream = transport.sftp_stream().expect("sftp channel");
    let sftp = term_sftp::SftpClient::start(stream).expect("sftp");
    let remote_dir = dir.path().join("remote");
    let remote = remote_dir.display().to_string();
    sftp.mkdir(&remote).expect("mkdir");
    let local = dir.path().join("up.txt");
    let pattern: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(&local, &pattern).expect("write");
    let progress = term_sftp::Progress::new();
    let remote_file = term_sftp::join(&remote, "up.txt");
    let moved = sftp
        .upload(&local, &remote_file, &progress)
        .expect("upload");
    assert_eq!(moved, 200_000);
    assert_eq!(
        progress.done.load(std::sync::atomic::Ordering::Relaxed),
        200_000
    );
    assert!(
        !std::path::Path::new(&format!("{remote_file}.part")).exists(),
        "no part file is left after a finished upload"
    );
    // An interrupted upload continues from its part file ...
    let big = dir.path().join("big.bin");
    std::fs::write(&big, &pattern).expect("write");
    let big_remote = term_sftp::join(&remote, "big.bin");
    std::fs::write(format!("{big_remote}.part"), &pattern[..130_000]).expect("part");
    sftp.upload(&big, &big_remote, &term_sftp::Progress::new())
        .expect("resume upload");
    assert_eq!(std::fs::read(&big_remote).expect("read"), pattern);
    assert!(!std::path::Path::new(&format!("{big_remote}.part")).exists());
    // ... a part that does not match starts over, and an existing file is replaced.
    std::fs::write(format!("{big_remote}.part"), vec![0xEEu8; 130_000]).expect("part");
    std::fs::write(&big, pattern.iter().rev().copied().collect::<Vec<u8>>()).expect("write");
    sftp.upload(&big, &big_remote, &term_sftp::Progress::new())
        .expect("restart upload");
    assert_eq!(
        std::fs::read(&big_remote).expect("read"),
        pattern.iter().rev().copied().collect::<Vec<u8>>()
    );
    std::fs::remove_file(&big_remote).expect("cleanup");
    sftp.mkdir(&term_sftp::join(&remote, "Zdir"))
        .expect("mkdir");
    sftp.mkdir(&term_sftp::join(&remote, "adir"))
        .expect("mkdir");

    // A whole folder goes up and comes back, with the bar counting the whole tree.
    let tree = dir.path().join("tree");
    std::fs::create_dir_all(tree.join("sub/deeper")).expect("dirs");
    std::fs::write(tree.join("a.txt"), b"first").expect("write");
    std::fs::write(tree.join("sub/b.bin"), &pattern[..100_000]).expect("write");
    std::fs::write(tree.join("sub/deeper/c.txt"), b"third").expect("write");
    let tree_remote = dir.path().join("tree_remote").display().to_string();
    let up = term_sftp::Progress::new();
    let moved = sftp.upload_tree(&tree, &tree_remote, &up).expect("tree up");
    assert_eq!(moved, 5 + 100_000 + 5);
    let load = |a: &std::sync::atomic::AtomicU64| a.load(std::sync::atomic::Ordering::Relaxed);
    assert_eq!(load(&up.total), 100_010);
    assert_eq!(load(&up.done), 100_010);
    assert_eq!((load(&up.files_done), load(&up.files_total)), (3, 3));
    assert_eq!(
        std::fs::read(dir.path().join("tree_remote/sub/b.bin")).expect("read"),
        &pattern[..100_000]
    );
    let tree_back = dir.path().join("tree_back");
    let down = term_sftp::Progress::new();
    sftp.download_tree(&tree_remote, &tree_back, &down)
        .expect("tree down");
    assert_eq!(load(&down.done), 100_010);
    assert_eq!(
        std::fs::read(tree_back.join("sub/deeper/c.txt")).expect("read"),
        b"third"
    );

    let list = sftp.list(&remote).expect("list");
    let names: Vec<_> = list.iter().map(|e| (e.name.as_str(), e.is_dir)).collect();
    assert_eq!(
        names,
        [("adir", true), ("Zdir", true), ("up.txt", false)],
        "folders first, by name"
    );
    assert_eq!(list[2].size, 200_000);

    let back = dir.path().join("down.txt");
    sftp.download(&remote_file, &back, &term_sftp::Progress::new())
        .expect("download");
    assert_eq!(
        std::fs::read(&back).expect("read"),
        std::fs::read(&local).expect("read")
    );
    assert!(!dir.path().join("down.txt.part").exists());

    // An interrupted download continues from its part file ...
    let resumed = dir.path().join("resumed.bin");
    let part = dir.path().join("resumed.bin.part");
    std::fs::write(&part, &pattern[..120_000]).expect("write");
    let progress = term_sftp::Progress::new();
    sftp.download(&remote_file, &resumed, &progress)
        .expect("resume");
    assert_eq!(std::fs::read(&resumed).expect("read"), pattern);
    assert!(!part.exists());
    // ... a part file that does not match the remote file starts over ...
    let other = dir.path().join("other.bin");
    std::fs::write(dir.path().join("other.bin.part"), vec![0xFFu8; 120_000]).expect("write");
    sftp.download(&remote_file, &other, &term_sftp::Progress::new())
        .expect("restart");
    assert_eq!(std::fs::read(&other).expect("read"), pattern);
    // ... and so does one that is longer than the file.
    let longer = dir.path().join("longer.bin");
    std::fs::write(dir.path().join("longer.bin.part"), vec![1u8; 300_000]).expect("write");
    sftp.download(&remote_file, &longer, &term_sftp::Progress::new())
        .expect("restart");
    assert_eq!(std::fs::read(&longer).expect("read"), pattern);

    sftp.rename(&remote_file, &term_sftp::join(&remote, "moved.txt"))
        .expect("rename");
    assert!(
        sftp.list(&remote)
            .expect("list")
            .iter()
            .any(|e| e.name == "moved.txt")
    );
    sftp.remove(&term_sftp::join(&remote, "moved.txt"), false)
        .expect("remove file");
    sftp.remove(&term_sftp::join(&remote, "adir"), true)
        .expect("remove dir");
    assert_eq!(sftp.list(&remote).expect("list").len(), 1);

    // A missing file is an error that says so, and leaves nothing behind.
    let nope = dir.path().join("nope.txt");
    assert!(
        sftp.download(
            &term_sftp::join(&remote, "absent"),
            &nope,
            &term_sftp::Progress::new()
        )
        .is_err()
    );
    assert!(!nope.exists());
    // The server answers with the real path (on macOS /var is a link to /private/var).
    let real = std::fs::canonicalize(&remote_dir)
        .expect("canonical")
        .display()
        .to_string();
    assert_eq!(
        sftp.resolve(&format!("{remote}/Zdir/..")).expect("resolve"),
        real
    );
    transport.close();
}

#[test]
fn a_password_from_the_vault_signs_in_without_asking() {
    let dir = tempfile::tempdir().expect("dir");
    let store = HostStore::new(dir.path().join("known_hosts"), None);
    let port = start_server(host_key());
    let mut t = target(port, "ann");
    t.password = Some(zeroize::Zeroizing::new("secret".to_string()));
    let s = Screen::new(SshTransport::connect(t, store.clone(), 80, 24).expect("connect"));
    s.wait_for("(yes/no)?");
    s.type_line("yes");
    s.wait_for("welcome");
    assert!(!s.text().contains("password:"), "no question was needed");
    assert!(s.text().contains("Using the password from the vault."));
    s.t.close();

    // A wrong stored password falls back to asking.
    let mut t = target(port, "ann");
    t.password = Some(zeroize::Zeroizing::new("old-password".to_string()));
    let s = Screen::new(SshTransport::connect(t, store, 80, 24).expect("connect"));
    s.wait_for("was refused");
    s.wait_for("password:");
    s.type_line("secret");
    s.wait_for("welcome");
    s.t.close();
}

#[test]
fn a_password_manager_is_asked_only_when_the_server_wants_it() {
    let dir = tempfile::tempdir().expect("dir");
    let store = HostStore::new(dir.path().join("known_hosts"), None);
    let port = start_server(host_key());
    let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let manager = |answer: Result<&'static str, &'static str>| {
        let asked = Arc::clone(&asked);
        Later(Arc::new(move || {
            asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            answer
                .map(|a| zeroize::Zeroizing::new(a.to_string()))
                .map_err(str::to_string)
        }))
    };
    let mut t = target(port, "ann");
    t.password_later = Some(manager(Ok("secret")));
    let s = Screen::new(SshTransport::connect(t, store.clone(), 80, 24).expect("connect"));
    s.wait_for("(yes/no)?");
    assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 0);
    s.type_line("yes");
    s.wait_for("welcome");
    assert!(!s.text().contains("password:"), "{}", s.text());
    assert!(!s.text().contains("secret"));
    s.t.close();

    // A locked manager says so, and the terminal asks.
    let mut t = target(port, "ann");
    t.password_later = Some(manager(Err("vault is locked")));
    let s = Screen::new(SshTransport::connect(t, store, 80, 24).expect("connect"));
    s.wait_for("vault is locked");
    s.wait_for("password:");
    s.type_line("secret");
    s.wait_for("welcome");
    s.t.close();
}

#[test]
fn a_connection_can_go_through_a_jump_host() {
    let dir = tempfile::tempdir().expect("dir");
    let store = HostStore::new(dir.path().join("known_hosts"), None);
    let jump_port = start_server(host_key());
    let end_port = start_server(host_key());
    let mut t = target(end_port, "ann");
    t.jump = Some(Box::new(target(jump_port, "ann")));
    let s = Screen::new(SshTransport::connect(t, store.clone(), 80, 24).expect("connect"));
    // First the jump host: its key, then its password.
    s.wait_for("(yes/no)?");
    s.type_line("yes");
    s.wait_for("password:");
    s.type_line("secret");
    // Then the real target, a different key, through the tunnel.
    s.wait_for(&format!("127.0.0.1:{end_port} cannot be established"));
    s.type_line("yes");
    // The prompt for the second password is the one after the target's host key question.
    let started = Instant::now();
    loop {
        let text = s.text();
        let after = text.rfind(&format!("127.0.0.1:{end_port} cannot be established"));
        if after.is_some_and(|i| text[i..].contains("password:")) {
            break;
        }
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "no second password prompt:\n{text}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    s.type_line("secret");
    s.wait_for("welcome");
    s.t.close();
}

#[test]
fn a_server_that_asks_for_a_code_gets_it_and_is_not_asked_for_a_password() {
    let dir = tempfile::tempdir().expect("dir");
    let store = HostStore::new(dir.path().join("known_hosts"), None);
    let port = start_server(host_key());
    let s = open(port, "kay", &store);
    s.wait_for("(yes/no)?");
    s.type_line("yes");
    s.wait_for("Verification code:");
    assert!(!s.text().contains("password:"), "{}", s.text());
    s.type_line("123456");
    s.wait_for("welcome");
    s.t.close();
}

#[test]
fn forwards_can_be_added_listed_and_removed_while_connected() {
    use std::io::{Read, Write};
    let service = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let service_port = service.local_addr().expect("addr").port();
    std::thread::spawn(move || {
        for mut conn in service.incoming().flatten() {
            let mut buf = [0u8; 16];
            if conn.read(&mut buf).is_ok() {
                let _ = conn.write_all(b"pong");
            }
        }
    });
    let free = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let local_port = free.local_addr().expect("addr").port();
    drop(free);

    let dir = tempfile::tempdir().expect("dir");
    let store = HostStore::new(dir.path().join("known_hosts"), None);
    let port = start_server(host_key());
    let s =
        Screen::new(SshTransport::connect(target(port, "ann"), store, 80, 24).expect("connect"));
    s.wait_for("(yes/no)?");
    s.type_line("yes");
    s.wait_for("password:");
    s.type_line("secret");
    s.wait_for("welcome");
    assert!(s.t.forwards().is_empty());

    // Nothing listens until the forward is added.
    assert!(std::net::TcpStream::connect(("127.0.0.1", local_port)).is_err());
    let f = term_ssh::Forward::parse(&format!("{local_port}:127.0.0.1:{service_port}"))
        .expect("forward");
    s.t.add_forward(f.clone()).expect("add");
    let list = s.t.forwards();
    assert_eq!(
        (list.len(), list[0].forward.clone(), list[0].error.clone()),
        (1, f.clone(), None)
    );
    let ask = || {
        let mut c = std::net::TcpStream::connect(("127.0.0.1", local_port)).expect("connect");
        c.set_read_timeout(Some(Duration::from_secs(10)))
            .expect("timeout");
        c.write_all(b"ping").expect("write");
        let mut got = [0u8; 4];
        c.read_exact(&mut got).expect("read");
        got
    };
    assert_eq!(&ask(), b"pong");

    // The same port again cannot be taken: the entry says why.
    assert!(s.t.add_forward(f).is_err());
    assert!(s.t.forwards()[1].error.is_some());

    // Removing stops the listening.
    s.t.remove_forward(1).expect("remove");
    s.t.remove_forward(0).expect("remove");
    let started = Instant::now();
    while std::net::TcpStream::connect(("127.0.0.1", local_port)).is_ok() {
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "still listening"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(s.t.forwards().is_empty());
    s.t.close();
}

/// Answers every connection with `pong` after reading four bytes.
struct Pong;

impl term_ssh::Tunnel for Pong {
    fn accept(&self, mut stream: Box<dyn term_ssh::AsyncIo>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        tokio::spawn(async move {
            let mut got = [0u8; 4];
            if stream.read_exact(&mut got).await.is_ok() {
                let _ = stream.write_all(b"pong").await;
                let _ = stream.shutdown().await;
            }
        });
    }
}

#[test]
fn a_reverse_tunnel_brings_connections_to_this_side() {
    use std::io::{Read, Write};
    let dir = tempfile::tempdir().expect("dir");
    let store = HostStore::new(dir.path().join("known_hosts"), None);
    let port = start_server(host_key());
    let s =
        Screen::new(SshTransport::connect(target(port, "ann"), store, 80, 24).expect("connect"));
    s.wait_for("(yes/no)?");
    s.type_line("yes");
    s.wait_for("password:");
    s.type_line("secret");
    s.wait_for("welcome");

    let remote_port = s.t.add_tunnel(Arc::new(Pong)).expect("tunnel");
    assert_ne!(remote_port, 0);
    // From the server's side, something connects to the port it opened.
    let mut c = std::net::TcpStream::connect(("127.0.0.1", remote_port)).expect("connect");
    c.set_read_timeout(Some(Duration::from_secs(10)))
        .expect("timeout");
    c.write_all(b"ping").expect("write");
    let mut got = Vec::new();
    c.read_to_end(&mut got).expect("read");
    assert_eq!(got, b"pong");
}

#[test]
fn a_command_runs_on_a_channel_of_its_own() {
    let dir = tempfile::tempdir().expect("dir");
    let store = HostStore::new(dir.path().join("known_hosts"), None);
    let port = start_server(host_key());
    let s =
        Screen::new(SshTransport::connect(target(port, "ann"), store, 80, 24).expect("connect"));
    s.wait_for("(yes/no)?");
    s.type_line("yes");
    s.wait_for("password:");
    s.type_line("secret");
    s.wait_for("welcome");

    let out = s.t.exec("uptime").expect("exec");
    assert_eq!(out, "ran: uptime");
}

/// More than may wait for the screen, so the server has to be held back and let go again.
const FLOOD: usize = 20 << 20;

#[test]
fn a_flood_of_output_arrives_whole_and_keys_still_go_through() {
    let (s, _dir) = signed_in_screen();
    s.type_line("flood");
    s.wait_for("end of the flood");
    assert!(s.text().matches('.').count() >= FLOOD);
    s.type_line("after");
    s.wait_for("got: after");
}

/// A tiny service that answers "pong" to anything; returns its port.
fn pong_service() -> u16 {
    use std::io::{Read, Write};
    let service = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = service.local_addr().expect("addr").port();
    std::thread::spawn(move || {
        for mut conn in service.incoming().flatten() {
            let mut buf = [0u8; 16];
            if conn.read(&mut buf).is_ok() {
                let _ = conn.write_all(b"pong");
            }
        }
    });
    port
}

fn free_port() -> u16 {
    let free = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    free.local_addr().expect("addr").port()
}

fn signed_in_screen() -> (Screen, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("dir");
    let store = HostStore::new(dir.path().join("known_hosts"), None);
    let port = start_server(host_key());
    let s =
        Screen::new(SshTransport::connect(target(port, "ann"), store, 80, 24).expect("connect"));
    s.wait_for("(yes/no)?");
    s.type_line("yes");
    s.wait_for("password:");
    s.type_line("secret");
    s.wait_for("welcome");
    (s, dir)
}

#[test]
fn a_dynamic_forward_is_a_socks5_proxy_through_the_server() {
    use std::io::{Read, Write};
    let service_port = pong_service();
    let proxy_port = free_port();
    let (s, _dir) = signed_in_screen();
    s.t.add_forward(term_ssh::Forward {
        kind: term_ssh::ForwardKind::Dynamic,
        bind: "127.0.0.1".into(),
        listen: proxy_port,
        host: String::new(),
        port: 0,
        description: "proxy".into(),
    })
    .expect("add");

    let mut c = std::net::TcpStream::connect(("127.0.0.1", proxy_port)).expect("connect");
    c.set_read_timeout(Some(Duration::from_secs(10)))
        .expect("timeout");
    c.write_all(&[5, 1, 0]).expect("greeting");
    let mut ans = [0u8; 2];
    c.read_exact(&mut ans).expect("method");
    assert_eq!(ans, [5, 0]);
    // CONNECT to 127.0.0.1:service_port by address, then by name.
    let mut req = vec![5, 1, 0, 1, 127, 0, 0, 1];
    req.extend_from_slice(&service_port.to_be_bytes());
    c.write_all(&req).expect("request");
    let mut rep = [0u8; 10];
    c.read_exact(&mut rep).expect("reply");
    assert_eq!(rep[..2], [5, 0], "connected");
    c.write_all(b"ping").expect("write");
    let mut got = [0u8; 4];
    c.read_exact(&mut got).expect("read");
    assert_eq!(&got, b"pong");

    let mut c = std::net::TcpStream::connect(("127.0.0.1", proxy_port)).expect("connect");
    c.set_read_timeout(Some(Duration::from_secs(10)))
        .expect("timeout");
    c.write_all(&[5, 1, 0]).expect("greeting");
    c.read_exact(&mut ans).expect("method");
    let mut req = vec![5, 1, 0, 3, 9];
    req.extend_from_slice(b"localhost");
    req.extend_from_slice(&service_port.to_be_bytes());
    c.write_all(&req).expect("request");
    c.read_exact(&mut rep).expect("reply");
    assert_eq!(rep[..2], [5, 0]);
    c.write_all(b"ping").expect("write");
    c.read_exact(&mut got).expect("read");
    assert_eq!(&got, b"pong");

    // A target nobody listens on is refused, not hung.
    let mut c = std::net::TcpStream::connect(("127.0.0.1", proxy_port)).expect("connect");
    c.set_read_timeout(Some(Duration::from_secs(10)))
        .expect("timeout");
    c.write_all(&[5, 1, 0]).expect("greeting");
    c.read_exact(&mut ans).expect("method");
    let mut req = vec![5, 1, 0, 1, 127, 0, 0, 1];
    req.extend_from_slice(&free_port().to_be_bytes());
    c.write_all(&req).expect("request");
    c.read_exact(&mut rep).expect("reply");
    assert_eq!(rep[..2], [5, 5], "connection refused");
}

#[test]
fn a_remote_forward_opens_a_port_on_the_server_that_leads_here() {
    use std::io::{Read, Write};
    let service_port = pong_service();
    let server_side = free_port();
    let (s, _dir) = signed_in_screen();
    s.t.add_forward(term_ssh::Forward {
        kind: term_ssh::ForwardKind::Remote,
        bind: "127.0.0.1".into(),
        listen: server_side,
        host: "127.0.0.1".into(),
        port: service_port,
        description: String::new(),
    })
    .expect("add");
    assert!(s.t.forwards()[0].error.is_none());

    // The test server runs on this machine, so its port is reachable directly.
    let mut c = std::net::TcpStream::connect(("127.0.0.1", server_side)).expect("connect");
    c.set_read_timeout(Some(Duration::from_secs(10)))
        .expect("timeout");
    c.write_all(b"ping").expect("write");
    let mut got = [0u8; 4];
    c.read_exact(&mut got).expect("read");
    assert_eq!(&got, b"pong");

    // Removing it takes it off the list (the server is told to stop listening).
    s.t.remove_forward(0).expect("remove");
    std::thread::sleep(Duration::from_millis(300));
    assert!(s.t.forwards().is_empty());
}

/// The opening message of an X11 connection, little endian.
fn x11_setup(protocol: &str, key: &[u8]) -> Vec<u8> {
    let mut m = vec![
        b'l',
        0,
        11,
        0,
        0,
        0,
        protocol.len() as u8,
        0,
        key.len() as u8,
        0,
        0,
        0,
    ];
    m.extend_from_slice(protocol.as_bytes());
    m.resize(m.len().div_ceil(4) * 4, 0);
    m.extend_from_slice(key);
    m.resize(m.len().div_ceil(4) * 4, 0);
    m
}

#[test]
fn a_window_from_the_server_reaches_the_display_with_the_real_key() {
    use std::io::Read;
    let port = start_server(host_key());
    let display = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let number = display
        .local_addr()
        .expect("addr")
        .port()
        .checked_sub(6000)
        .expect("a port above 6000");
    let expected = x11_setup("MIT-MAGIC-COOKIE-1", &[9; 16]);
    let wanted = expected.len();
    let got = std::thread::spawn(move || {
        let (mut conn, _) = display.accept().expect("accept");
        let mut buf = vec![0; wanted];
        conn.read_exact(&mut buf).expect("read");
        buf
    });
    let dir = tempfile::tempdir().expect("dir");
    let mut t = target(port, "ann");
    t.password = Some(zeroize::Zeroizing::new("secret".to_string()));
    t.x11 = Some(term_ssh::X11::At {
        display: format!("127.0.0.1:{number}"),
        cookie: vec![9; 16],
    });
    let store = HostStore::new(dir.path().join("known_hosts"), None);
    let screen = Screen::new(SshTransport::connect(t, store, 80, 24).expect("connect"));
    screen.wait_for("Continue connecting (yes/no)?");
    screen.type_line("yes");
    assert_eq!(got.join().expect("display"), expected);
    screen.t.close();
}
