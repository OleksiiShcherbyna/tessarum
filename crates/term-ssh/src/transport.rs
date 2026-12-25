//! An SSH shell as a [`Transport`]. The connection runs on its own thread; questions (host key,
//! passphrase, password) are asked inside the terminal.

use std::collections::VecDeque;
use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use term_api::i18n::{tr, trf};

use russh::client::{self, Handler};
use russh::keys::{PrivateKeyWithHashAlg, PublicKeyOrCertificate};
use russh::{ChannelMsg, Disconnect};
use term_api::Transport;
use tokio::sync::Semaphore;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use zeroize::Zeroizing;

use crate::security_key;

use crate::forward::{Forward, Kind};
use crate::hosts::{HostStore, Verdict, check_host_certificate, fingerprint};
use crate::prompt::{Fed, LineReader};
use crate::x11::{self, Forwarding, X11};

/// A byte stream carrying the SFTP service of the server, for `term-sftp`.
pub type SftpStream = russh::ChannelStream<client::Msg>;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);

/// A bidirectional byte stream, as handed to a [`Tunnel`].
pub trait AsyncIo: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send {}

impl<T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send> AsyncIo for T {}

/// The end of a reverse tunnel on this computer: the server listens on a port of its own and every
/// connection to it arrives here, through the SSH connection. Nothing listens on this computer.
pub trait Tunnel: Send + Sync {
    /// Takes over one connection. Called inside the connection's async runtime, so it may spawn.
    fn accept(&self, stream: Box<dyn AsyncIo>);
}

type Tunnels = Mutex<std::collections::BTreeMap<u32, Arc<dyn Tunnel>>>;

/// Where to connect and how.
#[derive(Debug, Clone)]
pub struct Target {
    /// Host name or address.
    pub host: String,
    /// TCP port.
    pub port: u16,
    /// Login name.
    pub user: String,
    /// Private key files to try, in order. Empty means the usual ones in `~/.ssh`.
    pub identities: Vec<PathBuf>,
    /// Ask the running SSH agent first.
    pub use_agent: bool,
    /// Socket (Unix) or pipe (Windows) of the agent to ask instead of the default one.
    pub identity_agent: Option<PathBuf>,
    /// Let the server use your agent while you are connected (`ssh -A`). Off by default: the
    /// server's administrators can then sign in as you elsewhere for as long as you are connected.
    pub forward_agent: bool,
    /// Show windows of the server's graphical programs on this display (`ssh -X`). Off by
    /// default: administrators of the server could reach the display meanwhile.
    pub x11: Option<X11>,
    /// Local ports to forward once connected.
    pub forwards: Vec<Forward>,
    /// A password to use without asking (from the vault).
    pub password: Option<Zeroizing<String>>,
    /// The passphrase of the private key files (from the vault).
    pub key_passphrase: Option<Zeroizing<String>>,
    /// The same two from a password manager: asked for when they are needed.
    pub password_later: Option<Later>,
    pub passphrase_later: Option<Later>,
    /// A server to go through first (a jump host). It may have a jump host of its own.
    pub jump: Option<Box<Target>>,
    /// What starts the login shell instead of the plain request for one. Unlike `command`, what
    /// follows is still a shell, so `after_connect` is typed into it.
    pub shell_command: Option<String>,
    /// A command to run instead of the login shell (still on a terminal, as `ssh -t` does).
    pub command: Option<String>,
    /// A line typed into the login shell once it has spoken. Not used with `command`.
    pub after_connect: Option<String>,
}

/// A forward on a live connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForwardStatus {
    /// What was asked for.
    pub forward: Forward,
    /// Why it is not listening, if it is not.
    pub error: Option<String>,
}

struct ForwardEntry {
    status: ForwardStatus,
    stop: Option<tokio::task::AbortHandle>,
    /// A remote forward: the address and port the server listens on, to cancel with it.
    remote: Option<(String, u32)>,
}

type Forwards = Arc<Mutex<Vec<ForwardEntry>>>;

enum Cmd {
    Input(Vec<u8>),
    AddForward(Forward, std::sync::mpsc::Sender<Result<(), String>>),
    RemoveForward(usize),
    Sftp(std::sync::mpsc::Sender<Result<SftpStream, String>>),
    AddTunnel(
        Arc<dyn Tunnel>,
        std::sync::mpsc::Sender<Result<u16, String>>,
    ),
    /// Run one command on a channel of its own and hand back what it printed.
    Exec(String, std::sync::mpsc::Sender<Result<String, String>>),
    Resize(u16, u16),
    Close,
}

/// The side of the connection that talks to the screen: output and questions.
struct Io {
    out: Sender<Vec<u8>>,
    /// Room for the server's output that the screen has not taken yet, one permit a byte.
    room: Arc<Semaphore>,
    input: tokio::sync::Mutex<UnboundedReceiver<Cmd>>,
    size: Mutex<(u16, u16)>,
    forwards: Forwards,
    tunnels: Tunnels,
}

impl Io {
    fn say(&self, text: &str) {
        let _ = self.out.send(text.replace('\n', "\r\n").into_bytes());
    }

    fn note(&self, text: &str) {
        self.say(&format!("\x1b[2m{text}\x1b[0m\n"));
    }

    fn fail(&self, text: &str) {
        self.say(&format!("\x1b[31m{text}\x1b[0m\n"));
    }

    fn size(&self) -> (u16, u16) {
        self.size.lock().map(|s| *s).unwrap_or((80, 24))
    }

    /// Asks a question on the terminal and waits for the typed answer.
    async fn ask(&self, label: &str, echo: bool) -> Option<Zeroizing<String>> {
        self.say(label);
        let mut reader = LineReader::new(echo);
        let mut input = self.input.lock().await;
        loop {
            match input.recv().await? {
                Cmd::Input(data) => {
                    let (shown, fed) = reader.feed(&data);
                    if !shown.is_empty() {
                        let _ = self.out.send(shown);
                    }
                    match fed {
                        Fed::Pending => {}
                        Fed::Line(l) => return Some(Zeroizing::new(l)),
                        Fed::Cancel => return None,
                    }
                }
                Cmd::Sftp(reply) => {
                    let _ = reply.send(Err(tr("still signing in").to_string()));
                }
                Cmd::AddForward(_, reply) => {
                    let _ = reply.send(Err(tr("still signing in").to_string()));
                }
                Cmd::RemoveForward(_) => {}
                Cmd::Exec(_, reply) => {
                    let _ = reply.send(Err(tr("still signing in").to_string()));
                }
                Cmd::AddTunnel(_, reply) => {
                    let _ = reply.send(Err(tr("still signing in").to_string()));
                }
                Cmd::Resize(c, r) => {
                    if let Ok(mut s) = self.size.lock() {
                        *s = (c, r);
                    }
                }
                Cmd::Close => return None,
            }
        }
    }
}

struct Client {
    io: Arc<Io>,
    store: HostStore,
    host: String,
    port: u16,
    /// Who may vouch for this host with a certificate.
    authorities: Vec<russh::keys::PublicKey>,
    /// Agent forwarding is on: where the local agent is (`None` inside means the default one).
    forward_agent: Option<Option<PathBuf>>,
    /// X11 forwarding is set up: where window connections go.
    x11: Option<Arc<Forwarding>>,
}

/// Connects the server's agent channel to the local agent and copies bytes both ways until one
/// side closes.
async fn pump_agent(stream: russh::ChannelStream<client::Msg>, socket: Option<PathBuf>) {
    let mut stream = stream;
    #[cfg(unix)]
    {
        let path = socket.or_else(|| std::env::var_os("SSH_AUTH_SOCK").map(PathBuf::from));
        let Some(path) = path else { return };
        let Ok(mut agent) = tokio::net::UnixStream::connect(path).await else {
            return;
        };
        let _ = tokio::io::copy_bidirectional(&mut stream, &mut agent).await;
    }
    #[cfg(windows)]
    {
        use tokio::net::windows::named_pipe::ClientOptions;
        let path = socket.map_or_else(
            || std::ffi::OsString::from(r"\\.\pipe\openssh-ssh-agent"),
            |p| p.into_os_string(),
        );
        let Ok(mut agent) = ClientOptions::new().open(path) else {
            return;
        };
        let _ = tokio::io::copy_bidirectional(&mut stream, &mut agent).await;
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (&mut stream, socket);
    }
}

impl Handler for Client {
    type Error = russh::Error;

    async fn server_channel_open_x11(
        &mut self,
        channel: russh::Channel<client::Msg>,
        _originator_address: &str,
        _originator_port: u32,
        reply: russh::client::ChannelOpenHandle,
        _session: &mut client::Session,
    ) -> Result<(), Self::Error> {
        // As with the agent: refused unless the profile asked for it.
        match &self.x11 {
            Some(forwarding) => {
                reply.accept().await;
                tokio::spawn(x11::pump(channel.into_stream(), Arc::clone(forwarding)));
            }
            None => drop(reply),
        }
        Ok(())
    }

    async fn server_channel_open_agent_forward(
        &mut self,
        channel: russh::Channel<client::Msg>,
        reply: russh::client::ChannelOpenHandle,
        _session: &mut client::Session,
    ) -> Result<(), Self::Error> {
        // Only when the profile asked for forwarding; otherwise a server that opens one anyway is
        // refused (dropping the handle rejects).
        match &self.forward_agent {
            Some(socket) => {
                reply.accept().await;
                let socket = socket.clone();
                tokio::spawn(pump_agent(channel.into_stream(), socket));
            }
            None => drop(reply),
        }
        Ok(())
    }

    async fn server_channel_open_forwarded_tcpip(
        &mut self,
        channel: russh::Channel<client::Msg>,
        _connected_address: &str,
        connected_port: u32,
        _originator_address: &str,
        _originator_port: u32,
        reply: russh::client::ChannelOpenHandle,
        _session: &mut client::Session,
    ) -> Result<(), Self::Error> {
        let tunnel = self
            .io
            .tunnels
            .lock()
            .ok()
            .and_then(|t| t.get(&connected_port).cloned());
        match tunnel {
            Some(t) => {
                reply.accept().await;
                t.accept(Box::new(channel.into_stream()));
            }
            // No tunnel of ours on that port: dropping the handle refuses the connection.
            None => drop(reply),
        }
        Ok(())
    }

    async fn check_server_key(
        &mut self,
        key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let inner;
        let key = match key {
            PublicKeyOrCertificate::PublicKey { key, .. } => key,
            PublicKeyOrCertificate::Certificate(cert) => {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs());
                match check_host_certificate(cert, &self.host, &self.authorities, now) {
                    Ok(()) => return Ok(true),
                    // As OpenSSH does: the key inside is then judged like any other key.
                    Err(why) => self.io.note(&trf(
                        "The server's certificate is not accepted: {}.",
                        &[why],
                    )),
                }
                inner = russh::keys::PublicKey::new(cert.public_key().clone(), "");
                &inner
            }
        };
        let fp = fingerprint(key);
        match self.store.verdict(&self.host, self.port, key) {
            Verdict::Known => Ok(true),
            Verdict::Changed => {
                self.io.fail(&trf(
                    "WARNING: THE KEY OF {}:{} HAS CHANGED.\nSomeone may be intercepting the connection, or the server was reinstalled.\nNew fingerprint: {}\nConnection refused. If you are sure, remove the old line from the known hosts file and connect again.",
                    &[&self.host, &self.port.to_string(), &fp.to_string()],
                ));
                Ok(false)
            }
            verdict @ (Verdict::Unknown | Verdict::OtherType) => {
                let label = if verdict == Verdict::OtherType {
                    trf(
                        "WARNING: {}:{} IS KNOWN, BUT WITH A KEY OF ANOTHER TYPE.\nThe server may have added a key, or someone may be intercepting the connection.\nNew {} fingerprint: {}\nContinue only if you can check it. Continue connecting (yes/no)? ",
                        &[
                            &self.host,
                            &self.port.to_string(),
                            key.algorithm().as_str(),
                            &fp.to_string(),
                        ],
                    )
                } else {
                    trf(
                        "The authenticity of host {}:{} cannot be established.\nKey fingerprint: {}\nContinue connecting (yes/no)? ",
                        &[&self.host, &self.port.to_string(), &fp.to_string()],
                    )
                };
                let accepted = loop {
                    match self.io.ask(&label, true).await {
                        Some(a) if a.trim().eq_ignore_ascii_case("yes") => break true,
                        Some(a) if a.trim().eq_ignore_ascii_case("no") => break false,
                        Some(_) => self.io.say(tr("Please type yes or no.\n")),
                        None => break false,
                    }
                };
                if accepted && let Err(e) = self.store.learn(&self.host, self.port, key) {
                    self.io
                        .note(&trf("Could not remember this host: {}", &[&e.to_string()]));
                }
                Ok(accepted)
            }
        }
    }
}

fn default_identities() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) else {
        return Vec::new();
    };
    let ssh = PathBuf::from(home).join(".ssh");
    [
        "id_ed25519",
        "id_ecdsa",
        "id_rsa",
        "id_ed25519_sk",
        "id_ecdsa_sk",
    ]
    .iter()
    .map(|n| ssh.join(n))
    .collect()
}

fn on_a_security_key(algorithm: &russh::keys::Algorithm) -> bool {
    use russh::keys::Algorithm;
    matches!(
        algorithm,
        Algorithm::SkEd25519 | Algorithm::SkEcdsaSha2NistP256
    )
}

impl security_key::Person for Arc<Io> {
    async fn pin(&self, prompt: &str) -> Option<Zeroizing<String>> {
        self.ask(prompt, false).await
    }

    fn tell(&self, text: &str) {
        self.note(text);
    }
}

/// Answers the server's "sign this" with the security key.
struct OnDevice<'a> {
    io: &'a Arc<Io>,
    key: security_key::SkKey,
    /// Why the key did not sign, to be told after.
    why: Option<String>,
}

#[derive(Debug)]
struct NotSigned;

impl From<russh::SendError> for NotSigned {
    fn from(_: russh::SendError) -> Self {
        NotSigned
    }
}

impl russh::Signer for OnDevice<'_> {
    type Error = NotSigned;

    /// What was to be signed, with the signature after it: the shape the SSH library wants.
    async fn auth_sign(
        &mut self,
        _: &russh::keys::agent::AgentIdentity,
        _: Option<russh::keys::HashAlg>,
        mut to_sign: Vec<u8>,
    ) -> Result<Vec<u8>, NotSigned> {
        let devices = security_key::devices().await;
        match security_key::sign_in_time(devices, &self.key, self.io, &to_sign).await {
            Ok(signature) => {
                let length = u32::try_from(signature.len()).map_err(|_| NotSigned)?;
                to_sign.extend_from_slice(&length.to_be_bytes());
                to_sign.extend_from_slice(&signature);
                Ok(to_sign)
            }
            Err(refusal) => {
                self.why = Some(refusal.words());
                Err(NotSigned)
            }
        }
    }
}

/// Signs in with a key file whose secret is on a security key. The device is only asked once
/// the server has said it would accept the key.
async fn sign_in_with_security_key(
    io: &Arc<Io>,
    session: &mut client::Handle<Client>,
    user: &str,
    path: &std::path::Path,
    key: &russh::keys::PrivateKey,
) -> bool {
    let through_agent = format!("ssh-add {}", path.display());
    let Some(sk) = security_key::SkKey::of(key).filter(|_| security_key::DIRECT) else {
        io.note(&trf(
            "{} is a key on a security key. Add it to the SSH agent ({}) and connect again.",
            &[&path.display().to_string(), &through_agent],
        ));
        return false;
    };
    let mut signer = OnDevice {
        io,
        key: sk,
        why: None,
    };
    let answer = session
        .authenticate_publickey_with(user, key.public_key().clone(), None, &mut signer)
        .await;
    if let Some(why) = signer.why {
        io.say(&format!("{}: {why}.\n", path.display()));
    }
    let signed_in = answer.is_ok_and(|a| a.success());
    if signed_in {
        io.note(tr("Signed in with a security key."));
    }
    signed_in
}

async fn rsa_hash(session: &client::Handle<Client>) -> Option<russh::keys::HashAlg> {
    session
        .best_supported_rsa_hash()
        .await
        .ok()
        .flatten()
        .flatten()
}

/// Signs in with the first key that `agent` offers and the server accepts.
macro_rules! sign_in_with_agent {
    ($io:expr, $session:expr, $user:expr, $agent:expr) => {{
        let mut agent = $agent;
        let Ok(identities) = agent.request_identities().await else {
            return false;
        };
        let hash = rsa_hash($session).await;
        for id in identities {
            let answer = match id {
                russh::keys::agent::AgentIdentity::PublicKey { key, .. } => {
                    $session
                        .authenticate_publickey_with($user, key, hash, &mut agent)
                        .await
                }
                russh::keys::agent::AgentIdentity::Certificate { certificate, .. } => {
                    $session
                        .authenticate_certificate_with($user, certificate, hash, &mut agent)
                        .await
                }
            };
            if answer.is_ok_and(|res| res.success()) {
                $io.note(term_api::i18n::tr(
                    "Signed in with a key from the SSH agent.",
                ));
                return true;
            }
        }
        false
    }};
}

/// Asks an SSH agent for keys: the one named in the profile, else `SSH_AUTH_SOCK`.
#[cfg(unix)]
async fn try_agent(
    io: &Io,
    session: &mut client::Handle<Client>,
    user: &str,
    socket: Option<&std::path::Path>,
) -> bool {
    use russh::keys::agent::client::AgentClient;
    let connected = match socket {
        Some(path) => AgentClient::connect_uds(path).await,
        None => AgentClient::connect_env().await,
    };
    let Ok(agent) = connected else {
        return false;
    };
    sign_in_with_agent!(io, session, user, agent)
}

/// Asks an SSH agent for keys: the pipe named in the profile, else the Windows OpenSSH agent,
/// then Pageant.
#[cfg(windows)]
async fn try_agent(
    io: &Io,
    session: &mut client::Handle<Client>,
    user: &str,
    pipe: Option<&std::path::Path>,
) -> bool {
    use russh::keys::agent::client::AgentClient;
    let pipe = pipe.map_or_else(
        || std::ffi::OsString::from(r"\\.\pipe\openssh-ssh-agent"),
        |p| p.as_os_str().to_os_string(),
    );
    if let Ok(agent) = AgentClient::connect_named_pipe(&pipe).await {
        // An agent that is there but has no key falls through to Pageant.
        if try_agent_keys(io, session, user, agent).await {
            return true;
        }
    }
    let Ok(agent) = AgentClient::connect_pageant().await else {
        return false;
    };
    sign_in_with_agent!(io, session, user, agent)
}

/// The key loop for the Windows pipe agent, as a function so that `try_agent` can go on after it.
#[cfg(windows)]
async fn try_agent_keys(
    io: &Io,
    session: &mut client::Handle<Client>,
    user: &str,
    agent: russh::keys::agent::client::AgentClient<
        tokio::net::windows::named_pipe::NamedPipeClient,
    >,
) -> bool {
    sign_in_with_agent!(io, session, user, agent)
}

#[cfg(not(any(unix, windows)))]
async fn try_agent(
    _: &Io,
    _: &mut client::Handle<Client>,
    _: &str,
    _: Option<&std::path::Path>,
) -> bool {
    false
}

async fn try_key_files(
    io: &Arc<Io>,
    session: &mut client::Handle<Client>,
    target: &Target,
) -> bool {
    let files = if target.identities.is_empty() {
        default_identities()
    } else {
        target.identities.clone()
    };
    for path in files.into_iter().filter(|p| p.is_file()) {
        let mut passphrase: Option<Zeroizing<String>> = target.key_passphrase.clone();
        let mut manager = target.passphrase_later.as_ref();
        let mut attempts = 0;
        let key = loop {
            match russh::keys::load_secret_key(&path, passphrase.as_deref().map(String::as_str)) {
                Ok(k) => break Some(k),
                Err(russh::keys::Error::KeyIsEncrypted) if attempts < 3 => {
                    attempts += 1;
                    if passphrase.is_none()
                        && let Some(later) = manager.take()
                        && let Some(found) = later.get(io).await
                    {
                        passphrase = Some(found);
                        continue;
                    }
                    let label = trf("Passphrase for {}: ", &[&path.display().to_string()]);
                    match io.ask(&label, false).await {
                        Some(p) => passphrase = Some(p),
                        None => break None,
                    }
                }
                Err(_) => break None,
            }
        };
        let Some(key) = key else { continue };
        // The secret of a security key is on the device; the file only points to it.
        if on_a_security_key(&key.algorithm()) {
            if sign_in_with_security_key(io, session, &target.user, &path, &key).await {
                return true;
            }
            continue;
        }
        let hash = rsa_hash(session).await;
        let mut beside = path.clone().into_os_string();
        beside.push("-cert.pub");
        if let Ok(cert) = russh::keys::load_openssh_certificate(&beside)
            && let Ok(res) = session
                .authenticate_openssh_cert(
                    &target.user,
                    PrivateKeyWithHashAlg::new(Arc::new(key.clone()), hash),
                    cert,
                )
                .await
            && res.success()
        {
            io.note(tr("Signed in with a certificate."));
            return true;
        }
        if let Ok(res) = session
            .authenticate_publickey(
                &target.user,
                PrivateKeyWithHashAlg::new(Arc::new(key), hash),
            )
            .await
            && res.success()
        {
            return true;
        }
    }
    false
}

/// What the server accepts after "none"; unknown when it does not say.
async fn server_methods(
    session: &mut client::Handle<Client>,
    user: &str,
) -> Option<Vec<russh::MethodKind>> {
    match session.authenticate_none(user).await {
        Ok(client::AuthResult::Failure {
            remaining_methods, ..
        }) => Some(remaining_methods.to_vec()),
        _ => None,
    }
}

/// Questions from the server (codes, one-time passwords, ...), asked in the terminal. Answers that
/// are not echoed are never shown.
async fn try_keyboard_interactive(
    io: &Io,
    session: &mut client::Handle<Client>,
    user: &str,
) -> bool {
    use client::KeyboardInteractiveAuthResponse as R;
    let Ok(mut reply) = session
        .authenticate_keyboard_interactive_start(user, None)
        .await
    else {
        return false;
    };
    // A server may ask several rounds; stop at a sensible number.
    for _ in 0..6 {
        match reply {
            R::Success => return true,
            R::Failure { .. } => return false,
            R::InfoRequest {
                name,
                instructions,
                prompts,
            } => {
                for text in [&name, &instructions] {
                    if !text.trim().is_empty() {
                        io.say(&format!("{}\n", text.trim()));
                    }
                }
                let mut answers = Vec::with_capacity(prompts.len());
                for p in &prompts {
                    let Some(a) = io.ask(&p.prompt, p.echo).await else {
                        return false;
                    };
                    answers.push(a.to_string());
                }
                let next = session
                    .authenticate_keyboard_interactive_respond(answers)
                    .await;
                match next {
                    Ok(r) => reply = r,
                    Err(_) => return false,
                }
            }
        }
    }
    false
}

/// A secret asked of a password manager at the moment it is needed.
#[derive(Clone)]
pub struct Later(pub term_api::Fetch);

impl std::fmt::Debug for Later {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Later")
    }
}

impl Later {
    /// `None`, with the reason on screen, when the manager does not give it: the connection
    /// then asks in the terminal.
    async fn get(&self, io: &Io) -> Option<Zeroizing<String>> {
        io.note(tr("Asking the password manager..."));
        let fetch = Arc::clone(&self.0);
        match tokio::task::spawn_blocking(move || fetch()).await {
            Ok(Ok(secret)) => Some(secret),
            Ok(Err(why)) => {
                io.say(&format!(
                    "{}: {why}\n",
                    tr("The password manager did not give it")
                ));
                None
            }
            Err(_) => None,
        }
    }
}

async fn try_password(io: &Io, session: &mut client::Handle<Client>, target: &Target) -> bool {
    let mut known = target.password.clone();
    let mut from = "Using the password from the vault.";
    if known.is_none()
        && let Some(later) = &target.password_later
    {
        known = later.get(io).await;
        from = "Using the password from the password manager.";
    }
    if let Some(pw) = &known {
        io.note(tr(from));
        if let Ok(res) = session
            .authenticate_password(&target.user, pw.as_str())
            .await
            && res.success()
        {
            return true;
        }
        io.say(tr("The stored password was refused.\n"));
    }
    for _ in 0..3 {
        let label = trf("{}@{}'s password: ", &[&target.user, &target.host]);
        let Some(pw) = io.ask(&label, false).await else {
            return false;
        };
        if let Ok(res) = session
            .authenticate_password(&target.user, pw.as_str())
            .await
            && res.success()
        {
            return true;
        }
        io.say(tr("Permission denied, please try again.\n"));
    }
    false
}

/// Listens for the forward and bridges each connection through the server.
async fn start_forward(
    io: Arc<Io>,
    session: Arc<client::Handle<Client>>,
    f: Forward,
) -> Result<tokio::task::AbortHandle, String> {
    match f.kind {
        Kind::Local => {}
        Kind::Dynamic => return start_socks(io, session, f).await,
        Kind::Remote => return start_remote(&io, &session, &f).await,
    }
    let listener = tokio::net::TcpListener::bind((f.bind.as_str(), f.listen))
        .await
        .map_err(|e| e.to_string())?;
    let task = tokio::spawn(async move {
        loop {
            let Ok((mut socket, peer)) = listener.accept().await else {
                break;
            };
            let session = Arc::clone(&session);
            let io = Arc::clone(&io);
            let (host, port) = (f.host.clone(), f.port);
            tokio::spawn(async move {
                let opened = session
                    .channel_open_direct_tcpip(
                        host.clone(),
                        u32::from(port),
                        peer.ip().to_string(),
                        u32::from(peer.port()),
                    )
                    .await;
                match opened {
                    Ok(channel) => {
                        let mut stream = channel.into_stream();
                        let _ = tokio::io::copy_bidirectional(&mut socket, &mut stream).await;
                    }
                    Err(e) => io.note(&trf(
                        "Forward to {}:{} failed: {}",
                        &[&host, &port.to_string(), &reason(&e)],
                    )),
                }
            });
        }
    });
    Ok(task.abort_handle())
}

/// A remote forward: the server listens, and each connection is made to the target from here.
struct RemoteTarget {
    host: String,
    port: u16,
}

impl Tunnel for RemoteTarget {
    fn accept(&self, mut stream: Box<dyn AsyncIo>) {
        let (host, port) = (self.host.clone(), self.port);
        tokio::spawn(async move {
            if let Ok(mut local) = tokio::net::TcpStream::connect((host.as_str(), port)).await {
                let _ = tokio::io::copy_bidirectional(&mut local, &mut stream).await;
            }
        });
    }
}

async fn start_remote(
    io: &Arc<Io>,
    session: &Arc<client::Handle<Client>>,
    f: &Forward,
) -> Result<tokio::task::AbortHandle, String> {
    let port = session
        .tcpip_forward(f.bind.as_str(), u32::from(f.listen))
        .await
        .map_err(|e| trf("the server refused: {}", &[&reason(&e)]))?;
    // A port of 0 asks the server to choose; otherwise it is the one asked for.
    let port = if port == 0 { u32::from(f.listen) } else { port };
    io.tunnels
        .lock()
        .map_err(|_| "poisoned lock".to_string())?
        .insert(
            port,
            Arc::new(RemoteTarget {
                host: f.host.clone(),
                port: f.port,
            }),
        );
    // Nothing runs here to abort; a task that waits keeps the entry's shape the same.
    Ok(tokio::spawn(std::future::pending::<()>()).abort_handle())
}

/// A SOCKS5 proxy on this computer: no login, the CONNECT command only. Each connection goes
/// where its request says, through the server.
async fn start_socks(
    io: Arc<Io>,
    session: Arc<client::Handle<Client>>,
    f: Forward,
) -> Result<tokio::task::AbortHandle, String> {
    let listener = tokio::net::TcpListener::bind((f.bind.as_str(), f.listen))
        .await
        .map_err(|e| e.to_string())?;
    let task = tokio::spawn(async move {
        loop {
            let Ok((socket, peer)) = listener.accept().await else {
                break;
            };
            let session = Arc::clone(&session);
            let io = Arc::clone(&io);
            tokio::spawn(async move {
                if let Err(e) = socks_connection(socket, peer, &session).await {
                    io.note(&trf("SOCKS connection failed: {}", &[&e]));
                }
            });
        }
    });
    Ok(task.abort_handle())
}

async fn socks_connection(
    mut socket: tokio::net::TcpStream,
    peer: std::net::SocketAddr,
    session: &client::Handle<Client>,
) -> Result<(), String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let e = |x: std::io::Error| x.to_string();
    // Greeting: version, number of methods, the methods. Only "no login" (0) is offered back.
    let mut head = [0u8; 2];
    socket.read_exact(&mut head).await.map_err(e)?;
    if head[0] != 5 {
        return Err("not SOCKS5".into());
    }
    let mut methods = vec![0u8; usize::from(head[1])];
    socket.read_exact(&mut methods).await.map_err(e)?;
    if !methods.contains(&0) {
        socket.write_all(&[5, 0xFF]).await.map_err(e)?;
        return Err(tr("the client wants a login").into());
    }
    socket.write_all(&[5, 0]).await.map_err(e)?;
    // Request: version, command, reserved, address type, address, port.
    let mut req = [0u8; 4];
    socket.read_exact(&mut req).await.map_err(e)?;
    let refuse = |code: u8| [5, code, 0, 1, 0, 0, 0, 0, 0, 0];
    if req[1] != 1 {
        socket.write_all(&refuse(7)).await.map_err(e)?;
        return Err(tr("only CONNECT is supported").into());
    }
    let host = match req[3] {
        1 => {
            let mut a = [0u8; 4];
            socket.read_exact(&mut a).await.map_err(e)?;
            std::net::Ipv4Addr::from(a).to_string()
        }
        4 => {
            let mut a = [0u8; 16];
            socket.read_exact(&mut a).await.map_err(e)?;
            std::net::Ipv6Addr::from(a).to_string()
        }
        3 => {
            let mut n = [0u8; 1];
            socket.read_exact(&mut n).await.map_err(e)?;
            let mut name = vec![0u8; usize::from(n[0])];
            socket.read_exact(&mut name).await.map_err(e)?;
            String::from_utf8(name).map_err(|_| tr("a host name that is not text").to_string())?
        }
        _ => {
            socket.write_all(&refuse(8)).await.map_err(e)?;
            return Err(tr("unknown address type").into());
        }
    };
    let mut p = [0u8; 2];
    socket.read_exact(&mut p).await.map_err(e)?;
    let port = u16::from_be_bytes(p);
    match session
        .channel_open_direct_tcpip(
            host.clone(),
            u32::from(port),
            peer.ip().to_string(),
            u32::from(peer.port()),
        )
        .await
    {
        Ok(channel) => {
            socket.write_all(&refuse(0)).await.map_err(e)?;
            let mut stream = channel.into_stream();
            let _ = tokio::io::copy_bidirectional(&mut socket, &mut stream).await;
            Ok(())
        }
        Err(err) => {
            socket.write_all(&refuse(5)).await.map_err(e)?;
            Err(format!("{host}:{port}: {err}"))
        }
    }
}

/// Starts a forward and records it, with the reason when it could not start.
async fn add_forward(
    io: &Arc<Io>,
    session: &Arc<client::Handle<Client>>,
    f: Forward,
) -> Result<(), String> {
    let started = start_forward(Arc::clone(io), Arc::clone(session), f.clone()).await;
    let (stop, error) = match started {
        Ok(handle) => {
            io.note(&trf("Forwarding {}", &[&f.to_string()]));
            (Some(handle), None)
        }
        Err(e) => {
            io.fail(&trf("Cannot forward {}: {}", &[&f.to_string(), &e]));
            (None, Some(e))
        }
    };
    let result = error.clone().map_or(Ok(()), Err);
    if let Ok(mut list) = io.forwards.lock() {
        let remote = (f.kind == Kind::Remote && error.is_none())
            .then(|| (f.bind.clone(), u32::from(f.listen)));
        list.push(ForwardEntry {
            status: ForwardStatus { forward: f, error },
            stop,
            remote,
        });
    }
    result
}

/// The most output of a one-off command that is kept.
const EXEC_LIMIT: usize = 1024 * 1024;

/// Starts `command` on a new channel. What it prints is sent to `reply` when it ends, on a task
/// of its own, so the shell on the main channel is not held up.
async fn start_exec(
    session: &client::Handle<Client>,
    command: String,
    reply: std::sync::mpsc::Sender<Result<String, String>>,
) {
    let mut channel = match session.channel_open_session().await {
        Ok(c) => c,
        Err(e) => {
            let _ = reply.send(Err(e.to_string()));
            return;
        }
    };
    if let Err(e) = channel.exec(true, command).await {
        let _ = reply.send(Err(e.to_string()));
        return;
    }
    tokio::spawn(async move {
        let mut out = Vec::new();
        let read = async {
            while let Some(msg) = channel.wait().await {
                match msg {
                    ChannelMsg::Data { data } if out.len() < EXEC_LIMIT => {
                        out.extend_from_slice(&data);
                    }
                    ChannelMsg::Eof | ChannelMsg::Close => break,
                    _ => {}
                }
            }
        };
        let ended = tokio::time::timeout(Duration::from_secs(15), read).await;
        let _ = channel.close().await;
        let _ = reply.send(match ended {
            Ok(()) => Ok(String::from_utf8_lossy(&out).into_owned()),
            Err(_) => Err(tr("the command took too long").to_string()),
        });
    });
}

async fn open_sftp(session: &client::Handle<Client>) -> Result<SftpStream, String> {
    let channel = session
        .channel_open_session()
        .await
        .map_err(|e| e.to_string())?;
    channel
        .request_subsystem(true, "sftp")
        .await
        .map_err(|e| e.to_string())?;
    Ok(channel.into_stream())
}

type Opened = (
    client::Handle<Client>,
    Vec<client::Handle<Client>>,
    Option<Arc<Forwarding>>,
);

/// How connections are made. With `certificates`, the server is asked to prove itself with one.
/// Keys of the `recorded` types are asked for before others, so that a server with several is
/// recognised by the one that is remembered.
fn client_config(certificates: bool, recorded: &[russh::keys::Algorithm]) -> client::Config {
    use russh::keys::{Algorithm, EcdsaCurve, HashAlg};
    let mut config = client::Config {
        inactivity_timeout: None,
        keepalive_interval: Some(Duration::from_secs(30)),
        ..client::Config::default()
    };
    if !recorded.is_empty() {
        let mut keys = config.preferred.key.to_vec();
        // Stable: the order within each half stays. The hash of RSA is not part of the type.
        keys.sort_by_key(|a| {
            !recorded
                .iter()
                .any(|r| r == a || matches!((r, a), (Algorithm::Rsa { .. }, Algorithm::Rsa { .. })))
        });
        config.preferred.key = keys.into();
    }
    if certificates {
        config.preferred.host_key_certificates = vec![
            Algorithm::Ed25519,
            Algorithm::Ecdsa {
                curve: EcdsaCurve::NistP256,
            },
            Algorithm::Ecdsa {
                curve: EcdsaCurve::NistP384,
            },
            Algorithm::Ecdsa {
                curve: EcdsaCurve::NistP521,
            },
            Algorithm::Rsa {
                hash: Some(HashAlg::Sha512),
            },
            Algorithm::Rsa {
                hash: Some(HashAlg::Sha256),
            },
        ]
        .into();
    }
    config
}

/// Connects to the target (through its jump hosts, if any) and signs in. Also returns the
/// sessions of the jump hosts, which must stay open while the connection is used.
fn open_session<'a>(
    io: &'a Arc<Io>,
    target: &'a Target,
    store: &'a HostStore,
    config: &'a Arc<client::Config>,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Opened, String>> + 'a>> {
    Box::pin(async move {
        let authorities = store.authorities(&target.host, target.port);
        // Certificates are asked for only where an authority is trusted for the host.
        let recorded = store.recorded(&target.host, target.port);
        let own = if authorities.is_empty() && recorded.is_empty() {
            Arc::clone(config)
        } else {
            Arc::new(client_config(!authorities.is_empty(), &recorded))
        };
        let handler = Client {
            authorities,
            io: Arc::clone(io),
            store: store.clone(),
            host: target.host.clone(),
            port: target.port,
            forward_agent: target.forward_agent.then(|| target.identity_agent.clone()),
            x11: match &target.x11 {
                Some(x) => match x.prepare() {
                    Ok(f) => Some(Arc::new(f)),
                    Err(why) => {
                        // The shell is still wanted.
                        io.note(&trf("X11 forwarding is off: {}.", &[&why]));
                        None
                    }
                },
                None => None,
            },
        };
        let x11 = handler.x11.clone();
        let (mut session, jumps) = if let Some(jump) = &target.jump {
            io.note(&trf(
                "Going through {}@{}:{} ...",
                &[&jump.user, &jump.host, &jump.port.to_string()],
            ));
            let (via, mut jumps, _) = open_session(io, jump, store, config).await?;
            let channel = via
                .channel_open_direct_tcpip(
                    target.host.clone(),
                    u32::from(target.port),
                    "127.0.0.1",
                    0,
                )
                .await
                .map_err(|e| {
                    trf(
                        "{}:{} did not let us reach {}:{}: {}",
                        &[
                            &jump.host,
                            &jump.port.to_string(),
                            &target.host,
                            &target.port.to_string(),
                            &reason(&e),
                        ],
                    )
                })?;
            let session = tokio::time::timeout(
                CONNECT_TIMEOUT,
                client::connect_stream(Arc::clone(&own), channel.into_stream(), handler),
            )
            .await
            .map_err(|_| timed_out(&target.host, target.port))?
            .map_err(|e| cannot_connect(&target.host, target.port, &e))?;
            jumps.push(via);
            (session, jumps)
        } else {
            let session = tokio::time::timeout(
                CONNECT_TIMEOUT,
                client::connect(
                    Arc::clone(&own),
                    (target.host.as_str(), target.port),
                    handler,
                ),
            )
            .await
            .map_err(|_| timed_out(&target.host, target.port))?
            .map_err(|e| cannot_connect(&target.host, target.port, &e))?;
            (session, Vec::new())
        };
        let mut signed_in = (target.use_agent
            && try_agent(
                io,
                &mut session,
                &target.user,
                target.identity_agent.as_deref(),
            )
            .await)
            || try_key_files(io, &mut session, target).await;
        if !signed_in {
            // Ask the server what it takes, so that we do not ask for a password it will not accept.
            let methods = server_methods(&mut session, &target.user).await;
            let allows = |m| methods.as_ref().is_none_or(|l| l.contains(&m));
            if allows(russh::MethodKind::Password) {
                signed_in = try_password(io, &mut session, target).await;
            }
            if !signed_in && allows(russh::MethodKind::KeyboardInteractive) {
                signed_in = try_keyboard_interactive(io, &mut session, &target.user).await;
            }
        }
        if !signed_in {
            return Err(trf(
                "Authentication failed. ({}:{})",
                &[&target.host, &target.port.to_string()],
            ));
        }
        Ok((session, jumps, x11))
    })
}

fn timed_out(host: &str, port: u16) -> String {
    trf("Timed out connecting to {}:{}", &[host, &port.to_string()])
}

fn cannot_connect(host: &str, port: u16, error: &russh::Error) -> String {
    trf(
        "Cannot connect to {}:{}: {}",
        &[host, &port.to_string(), &reason(error)],
    )
}

/// The usual ways a connection fails, in words. What is rare keeps the library's own text after
/// a translated start.
fn reason(error: &russh::Error) -> String {
    use russh::Error as E;
    use std::io::ErrorKind as Kind;
    let words = match error {
        E::IO(e) => match e.kind() {
            Kind::ConnectionRefused => tr("the server refused the connection"),
            Kind::HostUnreachable | Kind::NetworkUnreachable => {
                tr("the network or the server cannot be reached")
            }
            Kind::ConnectionReset | Kind::ConnectionAborted | Kind::BrokenPipe => {
                tr("the server broke off the connection")
            }
            Kind::UnexpectedEof => tr("the server broke off the connection"),
            Kind::TimedOut => tr("the server did not answer"),
            Kind::PermissionDenied => tr("the system did not allow the connection"),
            _ if e.to_string().contains("lookup address") => {
                tr("no server with this name was found")
            }
            _ => return trf("network error: {}", &[&e.to_string()]),
        },
        E::Disconnect | E::HUP => tr("the server broke off the connection"),
        E::ConnectionTimeout | E::KeepaliveTimeout | E::InactivityTimeout | E::Elapsed(_) => {
            tr("the server did not answer")
        }
        E::UnknownKey => tr("the server's key was not accepted"),
        E::WrongServerSig => tr("the server's signature does not match its key"),
        E::Version => tr("the other end does not speak SSH"),
        E::KexInit | E::Kex | E::StrictKeyExchangeViolation { .. } => {
            tr("the key exchange with the server failed")
        }
        E::NoCommonAlgo { theirs, .. } => {
            return trf(
                "the server offers no algorithm this program accepts (it offers: {})",
                &[&theirs.join(", ")],
            );
        }
        E::PacketAuth | E::DecryptionError => tr("the data from the server arrived damaged"),
        E::ChannelOpenFailure(_) => tr("the server did not open a channel"),
        E::RequestDenied => tr("the server rejected the request"),
        other => return trf("SSH error: {}", &[&other.to_string()]),
    };
    words.to_string()
}

async fn add_tunnel(
    io: &Io,
    session: &client::Handle<Client>,
    tunnel: Arc<dyn Tunnel>,
) -> Result<u16, String> {
    let port = session
        .tcpip_forward("127.0.0.1", 0)
        .await
        .map_err(|e| trf("the server refused the tunnel: {}", &[&reason(&e)]))?;
    let port16 = u16::try_from(port)
        .ok()
        .filter(|p| *p != 0)
        .ok_or_else(|| tr("the server did not say which port it listens on").to_string())?;
    io.tunnels
        .lock()
        .map_err(|_| "poisoned lock".to_string())?
        .insert(port, tunnel);
    Ok(port16)
}

async fn run(
    io: Arc<Io>,
    target: Target,
    store: HostStore,
    exit: Arc<Mutex<Option<u32>>>,
) -> Result<(), String> {
    io.note(&trf(
        "Connecting to {}:{} ...",
        &[&target.host, &target.port.to_string()],
    ));
    let config = Arc::new(client_config(false, &[]));
    // Held for as long as the connection lives: the tunnel runs through these.
    let (session, _jumps, x11) = open_session(&io, &target, &store, &config).await?;

    let session = Arc::new(session);
    for f in &target.forwards {
        add_forward(&io, &session, f.clone()).await.ok();
    }
    let mut channel = session
        .channel_open_session()
        .await
        .map_err(|e| e.to_string())?;
    let (cols, rows) = io.size();
    channel
        .request_pty(
            false,
            "xterm-256color",
            u32::from(cols),
            u32::from(rows),
            0,
            0,
            &[],
        )
        .await
        .map_err(|e| e.to_string())?;
    if let Some(x) = &x11 {
        // Also refusable: without it the server sets no DISPLAY.
        let _ = channel
            .request_x11(false, false, x11::PROTOCOL, x11::hex(&x.fake), x.screen)
            .await;
    }
    if target.forward_agent {
        // The server may refuse; the shell still works, just without the agent.
        let _ = channel.agent_forward(false).await;
    }
    match target.command.as_ref().or(target.shell_command.as_ref()) {
        Some(command) => channel
            .exec(true, command.as_str())
            .await
            .map_err(|e| e.to_string())?,
        None => channel
            .request_shell(true)
            .await
            .map_err(|e| e.to_string())?,
    }

    // Typed once the shell has said something, so it is not sent before there is a shell.
    let mut after_connect = match &target.command {
        Some(_) => None,
        None => target.after_connect.clone(),
    };
    let mut input = io.input.lock().await;
    // Output of the server that waits for room. While it does, nothing more is taken from the
    // channel, so the server waits too; typed keys still go out.
    let mut held: Option<Vec<u8>> = None;
    loop {
        let wanted = held.as_ref().map_or(0, |d| permits(d.len()));
        tokio::select! {
            cmd = input.recv() => match cmd {
                Some(Cmd::Input(data)) => {
                    channel.data(&data[..]).await.map_err(|e| e.to_string())?;
                }
                Some(Cmd::AddForward(f, reply)) => {
                    let _ = reply.send(add_forward(&io, &session, f).await);
                }
                Some(Cmd::RemoveForward(i)) => {
                    let gone = io
                        .forwards
                        .lock()
                        .ok()
                        .and_then(|mut list| (i < list.len()).then(|| list.remove(i)));
                    if let Some(gone) = gone {
                        if let Some(stop) = gone.stop {
                            stop.abort();
                        }
                        if let Some((bind, port)) = gone.remote {
                            if let Ok(mut t) = io.tunnels.lock() {
                                t.remove(&port);
                            }
                            let _ = session.cancel_tcpip_forward(bind, port).await;
                        }
                    }
                }
                Some(Cmd::Sftp(reply)) => {
                    let _ = reply.send(open_sftp(&session).await);
                }
                Some(Cmd::Exec(command, reply)) => start_exec(&session, command, reply).await,
                Some(Cmd::AddTunnel(tunnel, reply)) => {
                    let _ = reply.send(add_tunnel(&io, &session, tunnel).await);
                }
                Some(Cmd::Resize(c, r)) => {
                    channel.window_change(u32::from(c), u32::from(r), 0, 0).await.map_err(|e| e.to_string())?;
                }
                Some(Cmd::Close) | None => break,
            },
            room = io.room.acquire_many(wanted), if held.is_some() => {
                // Closed: nobody reads any more.
                let Ok(room) = room else { break };
                room.forget();
                if let Some(data) = held.take() {
                    let _ = io.out.send(data);
                }
            }
            msg = channel.wait(), if held.is_none() => match msg {
                Some(ChannelMsg::Data { data }) | Some(ChannelMsg::ExtendedData { data, .. }) => {
                    held = Some(data.to_vec());
                    if let Some(line) = after_connect.take() {
                        let line = format!("{line}\r");
                        channel.data(line.as_bytes()).await.map_err(|e| e.to_string())?;
                    }
                }
                Some(ChannelMsg::ExitStatus { exit_status }) => {
                    if let Ok(mut e) = exit.lock() {
                        *e = Some(exit_status);
                    }
                }
                Some(ChannelMsg::Eof) | Some(ChannelMsg::Close) | None => break,
                Some(_) => {}
            },
        }
    }
    let _ = session
        .disconnect(Disconnect::ByApplication, "", "en")
        .await;
    Ok(())
}

/// How much of the server's output may wait for the screen.
const OUTPUT_ROOM: usize = 8 << 20;

/// The permits a piece of output asks for. Never more than there are.
fn permits(len: usize) -> u32 {
    u32::try_from(len.min(OUTPUT_ROOM)).unwrap_or(u32::MAX)
}

/// A live (or connecting) SSH shell.
pub struct SshTransport {
    output: Mutex<Receiver<Vec<u8>>>,
    room: Arc<Semaphore>,
    leftover: Mutex<VecDeque<u8>>,
    commands: UnboundedSender<Cmd>,
    exit: Arc<Mutex<Option<u32>>>,
    forwards: Forwards,
}

impl SshTransport {
    /// Starts connecting in the background and returns at once; progress and questions appear in
    /// the terminal. `cols` and `rows` are the size of the screen it will be drawn on.
    pub fn connect(target: Target, store: HostStore, cols: u16, rows: u16) -> io::Result<Self> {
        let (out_tx, out_rx) = channel();
        let (cmd_tx, cmd_rx) = unbounded_channel();
        let room = Arc::new(Semaphore::new(OUTPUT_ROOM));
        let io = Arc::new(Io {
            out: out_tx,
            room: Arc::clone(&room),
            input: tokio::sync::Mutex::new(cmd_rx),
            size: Mutex::new((cols, rows)),
            forwards: Arc::default(),
            tunnels: Mutex::default(),
        });
        let forwards = Arc::clone(&io.forwards);
        let exit = Arc::new(Mutex::new(None));
        let worker_exit = Arc::clone(&exit);
        std::thread::Builder::new()
            .name("tessarum-ssh".into())
            .spawn(move || {
                let runtime = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(r) => r,
                    Err(e) => {
                        io.fail(&trf(
                            "Cannot start the network runtime: {}",
                            &[&e.to_string()],
                        ));
                        return;
                    }
                };
                let result = runtime.block_on(run(Arc::clone(&io), target, store, worker_exit));
                match result {
                    Ok(()) => io.note(&format!("\n{}", tr("Connection closed."))),
                    Err(e) => io.fail(&format!("\n{e}")),
                }
                // Dropping `io` ends the output stream, which tells the window the session is over.
            })?;
        Ok(Self {
            output: Mutex::new(out_rx),
            room,
            leftover: Mutex::new(VecDeque::new()),
            commands: cmd_tx,
            exit,
            forwards,
        })
    }

    /// Opens a second channel on the same connection for SFTP. Blocks until the server answers.
    pub fn sftp_stream(&self) -> Result<SftpStream, String> {
        let (tx, rx) = std::sync::mpsc::channel();
        self.send(Cmd::Sftp(tx)).map_err(|e| e.to_string())?;
        rx.recv_timeout(Duration::from_secs(20))
            .map_err(|_| tr("the server did not answer").to_string())?
    }

    /// Runs one command on the server, on a channel of its own, and returns what it printed.
    /// Blocks until it ends (at most about fifteen seconds).
    pub fn exec(&self, command: &str) -> Result<String, String> {
        let (tx, rx) = std::sync::mpsc::channel();
        self.send(Cmd::Exec(command.to_string(), tx))
            .map_err(|e| e.to_string())?;
        rx.recv_timeout(Duration::from_secs(20))
            .map_err(|_| tr("the server did not answer").to_string())?
    }

    /// Asks the server to listen on a port of its own (on its loopback address only) and send
    /// every connection to `tunnel`. Returns that port. The tunnel lives as long as the
    /// connection. Blocks until the server answers.
    pub fn add_tunnel(&self, tunnel: Arc<dyn Tunnel>) -> Result<u16, String> {
        let (tx, rx) = std::sync::mpsc::channel();
        self.send(Cmd::AddTunnel(tunnel, tx))
            .map_err(|e| e.to_string())?;
        rx.recv_timeout(Duration::from_secs(15))
            .map_err(|_| tr("the server did not answer").to_string())?
    }

    /// The forwards of this connection and whether each is listening.
    pub fn forwards(&self) -> Vec<ForwardStatus> {
        self.forwards
            .lock()
            .map(|l| l.iter().map(|e| e.status.clone()).collect())
            .unwrap_or_default()
    }

    /// Starts forwarding a local port while connected.
    pub fn add_forward(&self, forward: Forward) -> Result<(), String> {
        let (tx, rx) = std::sync::mpsc::channel();
        self.send(Cmd::AddForward(forward, tx))
            .map_err(|e| e.to_string())?;
        rx.recv_timeout(Duration::from_secs(10))
            .map_err(|_| tr("the connection did not answer").to_string())?
    }

    /// Stops listening for the forward at this position in [`SshTransport::forwards`]. Transfers
    /// already running finish.
    pub fn remove_forward(&self, index: usize) -> Result<(), String> {
        self.send(Cmd::RemoveForward(index))
            .map_err(|e| e.to_string())
    }

    fn send(&self, cmd: Cmd) -> io::Result<()> {
        self.commands
            .send(cmd)
            .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, tr("the connection is closed")))
    }
}

impl Transport for SshTransport {
    fn read(&self, buf: &mut [u8]) -> io::Result<usize> {
        let poisoned = || io::Error::other("poisoned lock");
        let mut left = self.leftover.lock().map_err(|_| poisoned())?;
        if left.is_empty() {
            let rx = self.output.lock().map_err(|_| poisoned())?;
            match rx.recv() {
                Ok(chunk) => left.extend(chunk),
                Err(_) => return Ok(0),
            }
            // Notes and questions took no room; only give back what is missing.
            let missing = OUTPUT_ROOM.saturating_sub(self.room.available_permits());
            self.room.add_permits(missing.min(left.len()));
        }
        let n = buf.len().min(left.len());
        for (dst, src) in buf.iter_mut().zip(left.drain(..n)) {
            *dst = src;
        }
        Ok(n)
    }

    fn write_all(&self, data: &[u8]) -> io::Result<()> {
        self.send(Cmd::Input(data.to_vec()))
    }

    fn resize(&self, cols: u16, rows: u16) -> io::Result<()> {
        self.send(Cmd::Resize(cols, rows))
    }

    fn close(&self) {
        // Ends a wait for room that no one would ever make.
        self.room.close();
        let _ = self.send(Cmd::Close);
    }

    fn exit_code(&self) -> Option<u32> {
        self.exit.lock().ok().and_then(|e| *e)
    }

    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
}
