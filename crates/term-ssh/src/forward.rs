//! Port forwarding: a port on this machine that leads to a host and port as seen from the server.

use std::fmt;
use term_api::i18n::{tr, trf};

/// One local forward, written `[bind:]listen:host:port`, for example `8080:localhost:80` or
/// `0.0.0.0:5432:db.internal:5432`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Forward {
    /// Which way it goes.
    pub kind: Kind,
    /// Address to listen on (here for a local or dynamic forward, on the server for a remote
    /// one). Loopback unless asked otherwise.
    pub bind: String,
    /// Port to listen on.
    pub listen: u16,
    /// Where the connection leads: for a local forward the server connects there, for a remote
    /// one this computer does. Unused by a dynamic forward.
    pub host: String,
    /// Port of the target.
    pub port: u16,
    /// A note for the person, shown in the list.
    pub description: String,
}

/// The three kinds of forward.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    /// A port here leads to a host and port seen from the server.
    #[default]
    Local,
    /// A port on the server leads to a host and port seen from here.
    Remote,
    /// A port here speaks SOCKS5, and each connection goes where it asks, through the server.
    Dynamic,
}

impl Forward {
    /// Parses the text form. The error says what is wrong.
    pub fn parse(text: &str) -> Result<Forward, String> {
        let bad = |why: &str| {
            trf(
                "`{}`: {} (use [bind:]listen:host:port, e.g. 8080:localhost:80)",
                &[text, why],
            )
        };
        let port = |s: &str| {
            s.parse::<u16>()
                .ok()
                .filter(|p| *p > 0)
                .ok_or_else(|| bad(&trf("`{}` is not a port between 1 and 65535", &[s])))
        };
        // The host may be an IPv6 address in brackets, which contains colons.
        let mut parts: Vec<String> = Vec::new();
        let mut cur = String::new();
        let mut depth = 0;
        for c in text.trim().chars() {
            match c {
                '[' => depth += 1,
                ']' => depth -= 1,
                ':' if depth == 0 => {
                    parts.push(std::mem::take(&mut cur));
                    continue;
                }
                _ => {}
            }
            cur.push(c);
        }
        parts.push(cur);
        let strip = |s: &str| s.trim_matches(['[', ']']).to_string();
        let (bind, listen, host, remote) = match parts.as_slice() {
            [l, h, p] => ("127.0.0.1".to_string(), l, h, p),
            [b, l, h, p] if !b.is_empty() => (strip(b), l, h, p),
            _ => return Err(bad(tr("expected three or four parts separated by colons"))),
        };
        if host.is_empty() {
            return Err(bad(tr("the host is empty")));
        }
        Ok(Forward {
            kind: Kind::Local,
            description: String::new(),
            bind,
            listen: port(listen)?,
            host: strip(host),
            port: port(remote)?,
        })
    }
}

impl fmt::Display for Forward {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            Kind::Local => write!(
                f,
                "{}:{} -> {}:{}",
                self.bind, self.listen, self.host, self.port
            ),
            Kind::Remote => write!(
                f,
                "server {}:{} -> {}:{}",
                self.bind, self.listen, self.host, self.port
            ),
            Kind::Dynamic => write!(f, "{}:{} (SOCKS5)", self.bind, self.listen),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_and_four_part_forms_parse() {
        let f = Forward::parse("8080:localhost:80").expect("parse");
        assert_eq!(
            (f.bind.as_str(), f.listen, f.host.as_str(), f.port),
            ("127.0.0.1", 8080, "localhost", 80)
        );
        let g = Forward::parse(" 0.0.0.0:5432:db.internal:5432 ").expect("parse");
        assert_eq!(
            (g.bind.as_str(), g.listen, g.host.as_str()),
            ("0.0.0.0", 5432, "db.internal")
        );
        let v6 = Forward::parse("9000:[::1]:22").expect("parse");
        assert_eq!((v6.host.as_str(), v6.port), ("::1", 22));
        assert_eq!(f.to_string(), "127.0.0.1:8080 -> localhost:80");
    }

    #[test]
    fn mistakes_are_explained() {
        for bad in [
            "",
            "80",
            "80:host",
            "x:host:80",
            "0:host:80",
            "80:host:99999",
            "80::80",
            ":80:h:80",
        ] {
            let e = Forward::parse(bad).expect_err(bad);
            assert!(e.contains("[bind:]listen:host:port"), "{bad}: {e}");
        }
    }
}
