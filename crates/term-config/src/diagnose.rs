//! What a known error means: read from the words the program printed, never guessed. Each answer
//! keeps the line it was found in, gives the likely causes, and commands that only look.

/// An error that was recognised.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnosis {
    /// What happened.
    pub what: &'static str,
    /// The line it was read from.
    pub line: String,
    /// Why it usually happens.
    pub causes: &'static [&'static str],
    /// Commands that change nothing, to make sure.
    pub checks: Vec<String>,
}

struct Rule {
    what: &'static str,
    /// Any of these, in lower case, in one line.
    signs: &'static [&'static str],
    causes: &'static [&'static str],
    /// `{host}` and `{port}` are filled from the line; a check that lacks them is left out.
    checks: &'static [&'static str],
}

/// The heading of the rule about a machine with no way to it.
pub const NO_ROUTE: &str = "There is no way to that machine";

/// The more telling rules stand first: a line may fit several.
const RULES: &[Rule] = &[
    Rule {
        what: "The server's key is not the one seen before",
        signs: &[
            "host key verification failed",
            "remote host identification has changed",
            "host key mismatch",
            "host key has changed",
        ],
        causes: &[
            "The server was reinstalled or its keys were made again.",
            "The address now leads to another machine.",
            "Someone stands between you and the server.",
        ],
        checks: &["ssh-keygen -F {host}", "ssh-keyscan -p {port} {host}"],
    },
    Rule {
        what: "The server did not accept the sign-in",
        signs: &["authentication failed", "permission denied (publickey"],
        causes: &[
            "The user name is not the one on the server.",
            "The key is not in authorized_keys there, or another key was offered.",
            "The password or the one-time code was wrong.",
        ],
        checks: &["ssh-add -l", "ssh -v -p {port} {host} true"],
    },
    Rule {
        what: "The name of the server was not found",
        signs: &[
            "failed to lookup address",
            "nodename nor servname",
            "name or service not known",
            "could not resolve host",
            "no such host",
            "temporary failure in name resolution",
        ],
        causes: &[
            "The name is misspelled.",
            "The name is known only inside a network or VPN you are not in.",
            "The DNS server does not answer.",
        ],
        checks: &["nslookup {host}"],
    },
    Rule {
        what: "The Docker daemon does not answer",
        signs: &[
            "cannot connect to the docker daemon",
            "docker daemon is not running",
            "docker.sock: connect",
            "docker.sock: no such file",
        ],
        causes: &[
            "Docker is not started.",
            "Your user may not use the Docker socket.",
            "DOCKER_HOST or the Docker context points somewhere else.",
        ],
        checks: &["docker context ls", "systemctl is-active docker"],
    },
    Rule {
        what: "The cluster did not accept who you are",
        signs: &[
            "you must be logged in to the server",
            "error: unauthorized",
            "(unauthorized)",
            "(forbidden)",
            "is forbidden:",
            "the server has asked for the client to provide credentials",
        ],
        causes: &[
            "The token or certificate in the kubeconfig has expired.",
            "The account lacks the right to do this.",
            "Another context is current than the one you meant.",
        ],
        checks: &[
            "kubectl config current-context",
            "kubectl auth can-i --list",
        ],
    },
    Rule {
        what: "The cluster cannot be reached",
        signs: &[
            "was refused - did you specify the right host or port",
            "unable to connect to the server",
            "no configuration has been provided",
            "current-context is not set",
        ],
        causes: &[
            "The cluster is off, or reachable only through a VPN.",
            "The kubeconfig names an address that is no longer used.",
            "No context is chosen.",
        ],
        checks: &[
            "kubectl config get-contexts",
            "kubectl config view --minify",
        ],
    },
    Rule {
        what: "A pod keeps crashing",
        signs: &["crashloopbackoff"],
        causes: &[
            "The program in the container ends with an error.",
            "A setting, secret or service it needs is missing.",
            "It is killed for using more memory than allowed.",
        ],
        checks: &[
            "kubectl get pods -A",
            "kubectl get events -A --sort-by=.lastTimestamp",
        ],
    },
    Rule {
        what: "A container keeps restarting",
        signs: &["restarting (", "back-off restarting failed container"],
        causes: &[
            "The program in the container ends with an error.",
            "A file, variable or service it needs is missing.",
            "It is killed for using more memory than allowed.",
        ],
        checks: &["docker ps -a"],
    },
    Rule {
        what: "The port is already taken",
        signs: &[
            "address already in use",
            "port is already allocated",
            "eaddrinuse",
        ],
        causes: &[
            "Another program already listens on this port.",
            "An earlier copy of this one is still running.",
        ],
        checks: &["lsof -nP -iTCP:{port} -sTCP:LISTEN"],
    },
    Rule {
        what: NO_ROUTE,
        signs: &["no route to host"],
        causes: &[
            "The machine is off or the address is wrong.",
            "It is in another network, or a VPN is on or off when it should not be.",
            "On a Mac: the app is not allowed into the local network. After an update that may last a few seconds; the switch is in System Settings, Privacy & Security, Local Network.",
        ],
        checks: &["ping -c 3 {host}", "nc -vz {host} {port}"],
    },
    Rule {
        what: "Nothing listens at that address",
        signs: &["connection refused"],
        causes: &[
            "The service is not running.",
            "The port is not the one it listens on.",
            "A firewall turns the connection away.",
        ],
        checks: &["nc -vz {host} {port}"],
    },
    Rule {
        what: "No answer came in time",
        signs: &[
            "timed out connecting",
            "connection timed out",
            "operation timed out",
            "i/o timeout",
            "context deadline exceeded",
        ],
        causes: &[
            "The machine is off or the address is wrong.",
            "A firewall drops the packets without a word.",
            "You need a VPN or a jump host to reach it.",
        ],
        checks: &["ping -c 3 {host}", "nc -vz {host} {port}"],
    },
];

/// The last known error in `text`, newest line first.
pub fn diagnose(text: &str) -> Option<Diagnosis> {
    text.lines().rev().find_map(|line| {
        let lower = line.to_lowercase();
        let rule = RULES
            .iter()
            .find(|r| r.signs.iter().any(|s| lower.contains(s)))?;
        let (host, port) = address(line);
        let checks = rule
            .checks
            .iter()
            .filter_map(|c| fill(c, host.as_deref(), port))
            .collect();
        Some(Diagnosis {
            what: rule.what,
            line: line.trim().to_string(),
            causes: rule.causes,
            checks,
        })
    })
}

fn fill(check: &str, host: Option<&str>, port: Option<u16>) -> Option<String> {
    let mut out = check.to_string();
    if out.contains("{host}") {
        out = out.replace("{host}", host?);
    }
    if out.contains("{port}") {
        out = out.replace("{port}", &port?.to_string());
    }
    Some(out)
}

/// A `host:port` in the line. Only plain names and numbers pass: the result goes into a command.
fn address(line: &str) -> (Option<String>, Option<u16>) {
    for word in line.split(|c: char| c.is_whitespace() || "()\"',".contains(c)) {
        let word = word.trim_end_matches([':', '.']);
        let Some((host, port)) = word.rsplit_once(':') else {
            continue;
        };
        let Ok(port) = port.parse::<u16>() else {
            continue;
        };
        let host = host.rsplit('/').next().unwrap_or(host);
        let plain = !host.starts_with('-')
            && host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c));
        if plain {
            let host = (!host.is_empty()).then(|| host.to_string());
            return (host, Some(port));
        }
    }
    (None, None)
}

/// Every phrase of every rule, for the translations.
pub fn phrases() -> impl Iterator<Item = &'static str> {
    RULES
        .iter()
        .flat_map(|r| std::iter::once(r.what).chain(r.causes.iter().copied()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_known_error_is_read_with_its_address() {
        let d =
            diagnose("$ ssh web\nAuthentication failed. (web.example.com:2222)\n").expect("known");
        assert_eq!(d.what, "The server did not accept the sign-in");
        assert_eq!(d.line, "Authentication failed. (web.example.com:2222)");
        assert!(
            d.checks
                .contains(&"ssh -v -p 2222 web.example.com true".to_string())
        );
    }

    #[test]
    fn the_newest_error_wins_and_unknown_text_is_left_alone() {
        let d = diagnose(
            "connect: connection refused\nbind: address already in use 0.0.0.0:8080\nbye\n",
        )
        .expect("known");
        assert_eq!(d.what, "The port is already taken");
        assert_eq!(d.checks, vec!["lsof -nP -iTCP:8080 -sTCP:LISTEN"]);
        assert!(diagnose("total 0\n$ ls\n").is_none());
    }

    #[test]
    fn a_name_that_could_be_a_command_is_not_put_into_one() {
        let d = diagnose("Connection timed out $(reboot):22").expect("known");
        assert!(d.checks.is_empty());
        let d = diagnose("connection timed out -oProxyCommand=x:22").expect("known");
        assert!(d.checks.is_empty());
    }

    #[test]
    fn a_check_that_needs_an_unknown_address_is_left_out() {
        let d = diagnose("Cannot connect to the Docker daemon at unix:///var/run/docker.sock.")
            .expect("known");
        assert_eq!(d.checks.len(), 2);
    }
}
