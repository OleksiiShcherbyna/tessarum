//! The profile editor on the Profiles page: a form of plain text fields that turns into a
//! [`Profile`] only when it is valid.

use term_config::Profile;

/// The kinds of profile the form can make.
pub const KINDS: [&str; 5] = ["local", "ssh", "mosh", "telnet", "serial"];

/// A field of the form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Name,
    Program,
    Args,
    Cwd,
    Scheme,
    Host,
    User,
    Port,
    Identity,
    VaultPassword,
    Jump,
    Device,
    Baud,
    Group,
    Color,
    Env,
    Forwards,
    AfterConnect,
    VaultPassphrase,
    DataBits,
    Parity,
    StopBits,
    Flow,
}

/// What is typed in the editor. Every value is text, as typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProfileForm {
    /// The name the profile had when the form was opened; `None` for a new one.
    pub original: Option<String>,
    pub kind: String,
    pub name: String,
    pub program: String,
    pub args: String,
    pub cwd: String,
    pub scheme: String,
    pub host: String,
    pub user: String,
    pub port: String,
    pub identity: String,
    pub vault_password: String,
    pub jump: String,
    pub device: String,
    pub baud: String,
    pub group: String,
    pub color: String,
    /// `NAME=value`, separated by commas.
    pub env: String,
    /// One forward per entry, separated by commas.
    pub forwards: String,
    /// SSH: ask the agent for keys first.
    pub agent: bool,
    /// Ask before dangerous commands here.
    pub production: bool,
    /// SSH: show windows of the server's programs on this display.
    pub x11: bool,
    /// SSH: typed into the shell once connected.
    pub after_connect: String,
    /// SSH: keep the work on the server when the connection drops.
    pub persist: bool,
    /// SSH: command blocks in the server's bash or zsh.
    pub blocks: bool,
    pub vault_passphrase: String,
    pub data_bits: String,
    pub parity: String,
    pub stop_bits: String,
    pub flow: String,
    /// The Advanced tab is showing.
    pub advanced: bool,
    pub error: Option<String>,
}

impl ProfileForm {
    /// A blank form for a new profile of this kind.
    pub fn new(kind: &str) -> Self {
        Self {
            kind: kind.into(),
            agent: true,
            persist: true,
            ..Self::default()
        }
    }

    /// A form filled from a saved profile.
    pub fn from_profile(name: &str, p: &Profile) -> Self {
        Self {
            original: Some(name.into()),
            kind: p.kind.clone(),
            name: name.into(),
            program: p.program.clone().unwrap_or_default(),
            args: p.args.join(" "),
            cwd: p.cwd.clone().unwrap_or_default(),
            scheme: p.scheme.clone().unwrap_or_default(),
            host: p.host.clone().unwrap_or_default(),
            user: p.user.clone().unwrap_or_default(),
            port: p.port.map(|v| v.to_string()).unwrap_or_default(),
            identity: p.identity.join(", "),
            vault_password: p.vault_password.clone().unwrap_or_default(),
            jump: p.jump.clone().unwrap_or_default(),
            device: p.device.clone().unwrap_or_default(),
            baud: p.baud.map(|v| v.to_string()).unwrap_or_default(),
            group: p.group.clone().unwrap_or_default(),
            color: p.color.clone().unwrap_or_default(),
            env: p
                .env
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join(", "),
            forwards: p.forwards.join(", "),
            agent: p.agent.unwrap_or(true),
            production: p.production.unwrap_or(false),
            x11: p.forward_x11.unwrap_or(false),
            after_connect: p.after_connect.clone().unwrap_or_default(),
            persist: p.persist.unwrap_or(false),
            blocks: p.command_blocks.unwrap_or(false),
            vault_passphrase: p.vault_passphrase.clone().unwrap_or_default(),
            data_bits: p.data_bits.map(|v| v.to_string()).unwrap_or_default(),
            parity: p.parity.clone().unwrap_or_default(),
            stop_bits: p.stop_bits.map(|v| v.to_string()).unwrap_or_default(),
            flow: p.flow.clone().unwrap_or_default(),
            advanced: false,
            error: None,
        }
    }

    /// The field with this key.
    pub fn field_mut(&mut self, key: Key) -> &mut String {
        match key {
            Key::Name => &mut self.name,
            Key::Program => &mut self.program,
            Key::Args => &mut self.args,
            Key::Cwd => &mut self.cwd,
            Key::Scheme => &mut self.scheme,
            Key::Host => &mut self.host,
            Key::User => &mut self.user,
            Key::Port => &mut self.port,
            Key::Identity => &mut self.identity,
            Key::VaultPassword => &mut self.vault_password,
            Key::Jump => &mut self.jump,
            Key::Device => &mut self.device,
            Key::Baud => &mut self.baud,
            Key::Group => &mut self.group,
            Key::Color => &mut self.color,
            Key::Env => &mut self.env,
            Key::Forwards => &mut self.forwards,
            Key::AfterConnect => &mut self.after_connect,
            Key::VaultPassphrase => &mut self.vault_passphrase,
            Key::DataBits => &mut self.data_bits,
            Key::Parity => &mut self.parity,
            Key::StopBits => &mut self.stop_bits,
            Key::Flow => &mut self.flow,
        }
    }

    /// The everyday fields of this kind of profile, in order, with their labels.
    pub fn general_keys(&self) -> Vec<(Key, &'static str)> {
        let mut k = vec![(Key::Name, "Name")];
        match self.kind.as_str() {
            "ssh" | "mosh" => k.extend([
                (Key::Host, "Host"),
                (Key::Port, "Port"),
                (Key::User, "User"),
            ]),
            "telnet" => k.extend([(Key::Host, "Host"), (Key::Port, "Port")]),
            "serial" => k.extend([(Key::Device, "Device"), (Key::Baud, "Baud rate")]),
            _ => k.extend([(Key::Program, "Program"), (Key::Args, "Arguments")]),
        }
        if self.kind == "ssh" {
            k.push((Key::AfterConnect, "Commands after connecting"));
        }
        k.push((Key::Group, "Group"));
        k.push((Key::Color, "Tab colour"));
        k
    }

    /// The fields for the Advanced tab.
    pub fn advanced_keys(&self) -> Vec<(Key, &'static str)> {
        let mut k = Vec::new();
        match self.kind.as_str() {
            "ssh" | "mosh" => k.extend([
                (Key::Identity, "Key files"),
                (Key::VaultPassword, "Password: vault entry, op:// or bw:"),
                (
                    Key::VaultPassphrase,
                    "Key passphrase: vault entry, op:// or bw:",
                ),
                (Key::Jump, "Jump host"),
                (Key::Forwards, "Port forwards"),
            ]),
            "telnet" => {}
            "serial" => k.extend([
                (Key::DataBits, "Data bits"),
                (Key::Parity, "Parity"),
                (Key::StopBits, "Stop bits"),
                (Key::Flow, "Flow control"),
            ]),
            _ => k.extend([(Key::Cwd, "Starting directory"), (Key::Env, "Environment")]),
        }
        k.push((Key::Scheme, "Color scheme"));
        k
    }

    /// Checks the form. `taken` are the names that already exist (not counting this profile's
    /// own). On success: the name and the profile.
    pub fn build(&self, taken: &[String]) -> Result<(String, Profile), String> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err(crate::i18n::tr("The profile needs a name.").into());
        }
        if name.ends_with(term_config::SSH_CONFIG_SUFFIX) {
            return Err(
                crate::i18n::tr("That name is reserved for hosts from the SSH config.").into(),
            );
        }
        if Some(name) != self.original.as_deref() && taken.iter().any(|t| t == name) {
            return Err(crate::i18n::tr("A profile with this name already exists.").into());
        }
        let opt = |s: &str| (!s.trim().is_empty()).then(|| s.trim().to_string());
        let num = |s: &str, what: &str| -> Result<Option<u32>, String> {
            match s.trim() {
                "" => Ok(None),
                t => t
                    .parse::<u32>()
                    .map(Some)
                    .map_err(|_| format!("{what} must be a number.")),
            }
        };
        let color = opt(&self.color);
        if let Some(c) = &color
            && term_config::parse_hex_color(c).is_none()
        {
            return Err(crate::i18n::tr("The tab colour must look like #0275d8.").into());
        }
        let mut env = std::collections::BTreeMap::new();
        for part in self.env.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let (k, v) = part
                .split_once('=')
                .ok_or("Environment entries look like NAME=value, separated by commas.")?;
            let k = k.trim();
            if k.is_empty() || k.contains(char::is_whitespace) {
                return Err(crate::i18n::tr(
                    "An environment name cannot be empty or contain spaces.",
                )
                .into());
            }
            env.insert(k.to_string(), v.trim().to_string());
        }
        let mut p = Profile {
            kind: self.kind.clone(),
            scheme: opt(&self.scheme),
            group: opt(&self.group),
            color,
            env,
            ..Profile::default()
        };
        match self.kind.as_str() {
            "ssh" | "mosh" | "telnet" => {
                p.host = Some(opt(&self.host).ok_or("The host is empty.")?);
                p.port = match num(&self.port, "The port")? {
                    None => None,
                    Some(v) => Some(
                        u16::try_from(v)
                            .ok()
                            .filter(|v| *v > 0)
                            .ok_or("The port must be 1 to 65535.")?,
                    ),
                };
                if self.kind == "ssh" || self.kind == "mosh" {
                    p.user = opt(&self.user);
                    p.identity = self
                        .identity
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(String::from)
                        .collect();
                    p.vault_password = opt(&self.vault_password);
                    p.vault_passphrase = opt(&self.vault_passphrase);
                    p.jump = opt(&self.jump);
                    p.agent = (!self.agent).then_some(false);
                    p.forward_x11 = self.x11.then_some(true);
                    if self.kind == "ssh" {
                        p.after_connect = opt(&self.after_connect);
                    }
                    p.production = self.production.then_some(true);
                    p.persist = self.persist.then_some(true);
                    if self.kind == "ssh" {
                        p.command_blocks = self.blocks.then_some(true);
                    }
                    p.forwards = self
                        .forwards
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(String::from)
                        .collect();
                    p.cwd = opt(&self.cwd);
                }
            }
            "serial" => {
                p.device = Some(opt(&self.device).ok_or("The device is empty.")?);
                p.baud = num(&self.baud, "The baud rate")?;
                p.data_bits = match num(&self.data_bits, "Data bits")? {
                    None => None,
                    Some(v @ 5..=8) => Some(v as u8),
                    Some(_) => return Err(crate::i18n::tr("Data bits are 5 to 8.").into()),
                };
                p.stop_bits = match num(&self.stop_bits, "Stop bits")? {
                    None => None,
                    Some(v @ 1..=2) => Some(v as u8),
                    Some(_) => return Err(crate::i18n::tr("Stop bits are 1 or 2.").into()),
                };
                p.parity = opt(&self.parity);
                p.flow = opt(&self.flow);
            }
            _ => {
                p.program = opt(&self.program);
                p.args = self.args.split_whitespace().map(String::from).collect();
                p.cwd = opt(&self.cwd);
            }
        }
        Ok((name.to_string(), p))
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn a_valid_ssh_form_becomes_a_profile() {
        let mut f = ProfileForm::new("ssh");
        f.name = "prod".into();
        f.host = "10.0.0.1".into();
        f.port = "2222".into();
        f.identity = "~/.ssh/a, ~/.ssh/b".into();
        let (name, p) = f.build(&[]).expect("valid");
        assert_eq!(name, "prod");
        assert_eq!(p.port, Some(2222));
        assert_eq!(p.identity, ["~/.ssh/a", "~/.ssh/b"]);
        assert_eq!(p.user, None);
    }

    #[test]
    fn mistakes_are_named() {
        let mut f = ProfileForm::new("ssh");
        assert!(f.build(&[]).is_err(), "no name");
        f.name = "x".into();
        assert!(f.build(&[]).expect_err("an error").contains("host"));
        f.host = "h".into();
        f.port = "70000".into();
        assert!(f.build(&[]).expect_err("an error").contains("port"));
        f.port = "abc".into();
        assert!(f.build(&[]).expect_err("an error").contains("number"));
        f.port.clear();
        assert!(
            f.build(&["x".into()])
                .expect_err("an error")
                .contains("already")
        );
        f.original = Some("x".into());
        assert!(
            f.build(&["x".into()]).is_ok(),
            "keeping its own name is fine"
        );
        f.name = format!("y{}", term_config::SSH_CONFIG_SUFFIX);
        assert!(f.build(&[]).expect_err("an error").contains("reserved"));
    }

    #[test]
    fn a_saved_profile_round_trips_through_the_form() {
        let mut f = ProfileForm::new("local");
        f.name = "zsh".into();
        f.program = "/bin/zsh".into();
        f.args = "-l -i".into();
        let (_, p) = f.build(&[]).expect("valid");
        let back = ProfileForm::from_profile("zsh", &p);
        assert_eq!(back.args, "-l -i");
        assert_eq!(back.build(&[]).expect("again").1, p);
    }

    #[test]
    fn serial_line_settings_are_checked_and_kept() {
        let mut f = ProfileForm::new("serial");
        f.name = "router".into();
        f.device = "/dev/ttyUSB0".into();
        f.data_bits = "7".into();
        f.stop_bits = "2".into();
        f.parity = "even".into();
        f.flow = "hardware".into();
        let (_, p) = f.build(&[]).expect("valid");
        assert_eq!((p.data_bits, p.stop_bits), (Some(7), Some(2)));
        assert_eq!(
            ProfileForm::from_profile("router", &p)
                .build(&[])
                .expect("again")
                .1,
            p
        );
        f.data_bits = "9".into();
        assert!(f.build(&[]).expect_err("bits").contains("5 to 8"));
        f.data_bits.clear();
        f.stop_bits = "3".into();
        assert!(f.build(&[]).expect_err("stop").contains("1 or 2"));
    }

    #[test]
    fn group_colour_and_environment_are_kept_and_checked() {
        let mut f = ProfileForm::new("local");
        f.name = "dev".into();
        f.group = "Work".into();
        f.color = "#0275d8".into();
        f.env = "A=1, B = two".into();
        let (_, p) = f.build(&[]).expect("valid");
        assert_eq!(p.group.as_deref(), Some("Work"));
        assert_eq!(p.env.get("B").map(String::as_str), Some("two"));
        let back = ProfileForm::from_profile("dev", &p);
        assert_eq!(back.build(&[]).expect("again").1, p);
        f.color = "blue".into();
        assert!(f.build(&[]).expect_err("colour").contains("colour"));
        f.color.clear();
        f.env = "oops".into();
        assert!(f.build(&[]).expect_err("env").contains("NAME=value"));
    }

    #[test]
    fn serial_and_telnet_need_their_own_fields() {
        let mut s = ProfileForm::new("serial");
        s.name = "s".into();
        assert!(s.build(&[]).expect_err("an error").contains("device"));
        s.device = "/dev/ttyUSB0".into();
        s.baud = "9600".into();
        assert_eq!(s.build(&[]).expect("ok").1.baud, Some(9600));
        let keys = ProfileForm::new("telnet").general_keys();
        assert!(keys.iter().any(|(k, _)| *k == Key::Host));
        assert!(!keys.iter().any(|(k, _)| *k == Key::Program));
    }
}
