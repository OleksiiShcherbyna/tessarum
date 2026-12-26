//! What Docker and Kubernetes have, read from the lines their programs print, and the arguments
//! of what can be done with each. The same arguments serve this computer and a server.

/// Which of the two is looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Docker,
    Kubernetes,
}

/// One container or pod.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// Namespace of a pod; empty for a container.
    pub space: String,
    pub name: String,
    /// The image of a container; `1/1` containers ready of a pod.
    pub detail: String,
    /// `running`, `exited`, `Pending`...
    pub state: String,
    /// What the program says about it: `Up 2 hours`, `3 restarts`.
    pub note: String,
    /// The published ports of a container; the age of a pod.
    pub extra: String,
}

impl Item {
    /// What the health check of a container says, when it has one.
    pub fn health(&self) -> Option<&'static str> {
        [
            ("(healthy)", "healthy"),
            ("(unhealthy)", "unhealthy"),
            ("(health: starting)", "health starting"),
        ]
        .iter()
        .find_map(|(sign, word)| self.note.contains(sign).then_some(*word))
    }

    /// Whether it is at work.
    pub fn running(&self) -> bool {
        self.state.eq_ignore_ascii_case("running")
    }
}

/// What can be asked of one item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Shell,
    Logs,
    Describe,
    Start,
    Stop,
    Restart,
    Delete,
}

impl Action {
    /// It takes something away for a while or for good, so it is asked about first.
    pub fn destructive(self) -> bool {
        matches!(self, Action::Stop | Action::Restart | Action::Delete)
    }

    /// It is watched in a terminal; the rest are done and reported.
    pub fn in_terminal(self) -> bool {
        matches!(self, Action::Shell | Action::Logs | Action::Describe)
    }
}

const SHELL: &str = "[ -x /bin/bash ] && exec /bin/bash || exec /bin/sh";

/// The program of a kind.
pub fn program(kind: Kind) -> &'static str {
    match kind {
        Kind::Docker => "docker",
        Kind::Kubernetes => "kubectl",
    }
}

/// The arguments that list everything.
pub fn list_args(kind: Kind) -> Vec<String> {
    let args: &[&str] = match kind {
        Kind::Docker => &[
            "ps",
            "-a",
            "--format",
            "{{.Names}}\t{{.Image}}\t{{.State}}\t{{.Status}}\t{{.Ports}}",
        ],
        Kind::Kubernetes => &["get", "pods", "-A", "--no-headers", "--request-timeout=8s"],
    };
    args.iter().map(|a| (*a).to_string()).collect()
}

/// The arguments of `action` on `item`; `None` when its kind has no such thing, or its name is
/// not safe to pass on.
pub fn action_args(kind: Kind, action: Action, item: &Item) -> Option<Vec<String>> {
    let name = item.name.as_str();
    let space = item.space.as_str();
    if !crate::containers::clean(name) {
        return None;
    }
    let args: Vec<&str> = match (kind, action) {
        (Kind::Docker, Action::Shell) => vec!["exec", "-it", name, "sh", "-c", SHELL],
        (Kind::Docker, Action::Logs) => vec!["logs", "--tail", "200", "-f", name],
        (Kind::Docker, Action::Describe) => vec!["inspect", name],
        (Kind::Docker, Action::Start) => vec!["start", name],
        (Kind::Docker, Action::Stop) => vec!["stop", name],
        (Kind::Docker, Action::Restart) => vec!["restart", name],
        (Kind::Docker, Action::Delete) => return None,
        (Kind::Kubernetes, _) if !crate::containers::clean(space) => return None,
        (Kind::Kubernetes, Action::Shell) => {
            vec!["exec", "-it", "-n", space, name, "--", "sh", "-c", SHELL]
        }
        (Kind::Kubernetes, Action::Logs) => vec!["logs", "--tail=200", "-f", "-n", space, name],
        (Kind::Kubernetes, Action::Describe) => vec!["describe", "pod", "-n", space, name],
        (Kind::Kubernetes, Action::Delete) => vec!["delete", "pod", "-n", space, name],
        (Kind::Kubernetes, Action::Start | Action::Stop | Action::Restart) => return None,
    };
    Some(args.into_iter().map(str::to_string).collect())
}

/// The program and its arguments as one line for a shell, quoted where needed.
pub fn command_line(kind: Kind, args: &[String]) -> String {
    let mut line = program(kind).to_string();
    for a in args {
        line.push(' ');
        let plain = !a.is_empty()
            && a.chars()
                .all(|c| c.is_ascii_alphanumeric() || "_.-=/:".contains(c));
        if plain {
            line.push_str(a);
        } else {
            line.push('\'');
            line.push_str(&a.replace('\'', "'\\''"));
            line.push('\'');
        }
    }
    line
}

/// What can be read about one item without touching it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Overview,
    Logs,
    /// Of a pod only.
    Events,
    /// `docker inspect`, or the pod as YAML.
    Source,
}

/// The arguments that read `view` of `item`; the overview needs none.
pub fn view_args(kind: Kind, view: View, item: &Item) -> Option<Vec<String>> {
    let name = item.name.as_str();
    let space = item.space.as_str();
    if !crate::containers::clean(name)
        || (kind == Kind::Kubernetes && !crate::containers::clean(space))
    {
        return None;
    }
    let of_this = format!("involvedObject.name={name}");
    let args: Vec<&str> = match (kind, view) {
        (_, View::Overview) | (Kind::Docker, View::Events) => return None,
        (Kind::Docker, View::Logs) => vec!["logs", "--tail", "200", name],
        (Kind::Docker, View::Source) => vec!["inspect", name],
        (Kind::Kubernetes, View::Logs) => vec!["logs", "--tail=200", "-n", space, name],
        (Kind::Kubernetes, View::Events) => vec![
            "get",
            "events",
            "-n",
            space,
            "--field-selector",
            &of_this,
            "--request-timeout=8s",
        ],
        (Kind::Kubernetes, View::Source) => {
            vec!["get", "pod", "-n", space, name, "-o", "yaml"]
        }
    };
    Some(args.into_iter().map(str::to_string).collect())
}

/// The names of the clusters a kubeconfig can talk to, from `get-contexts -o name`.
pub fn contexts(output: &str) -> Vec<String> {
    output
        .lines()
        .map(str::trim)
        .filter(|c| context_name(c))
        .map(str::to_string)
        .collect()
}

/// Whether `name` can be handed to `--context`: a word, and not an option.
fn context_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && !name.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// `args` aimed at the cluster `context`; the kubeconfig itself is not changed.
pub fn in_context(kind: Kind, context: Option<&str>, args: Vec<String>) -> Vec<String> {
    match context.filter(|c| kind == Kind::Kubernetes && context_name(c)) {
        Some(c) => ["--context".to_string(), c.to_string()]
            .into_iter()
            .chain(args)
            .collect(),
        None => args,
    }
}

/// The items in what the listing printed. Lines that are not items are left out.
pub fn parse(kind: Kind, output: &str) -> Vec<Item> {
    output
        .lines()
        .filter_map(|line| match kind {
            Kind::Docker => {
                let mut f = line.split('\t');
                let (name, image, state, note) = (f.next()?, f.next()?, f.next()?, f.next()?);
                Some(Item {
                    space: String::new(),
                    name: name.to_string(),
                    detail: image.to_string(),
                    state: state.to_string(),
                    note: note.to_string(),
                    extra: f.next().unwrap_or_default().to_string(),
                })
            }
            Kind::Kubernetes => {
                let f: Vec<&str> = line.split_whitespace().collect();
                let [space, name, ready, state, restarts, ..] = f.as_slice() else {
                    return None;
                };
                // `0/1`: anything else is a message, not a pod.
                ready.split_once('/')?.0.parse::<u32>().ok()?;
                Some(Item {
                    space: (*space).to_string(),
                    name: (*name).to_string(),
                    detail: (*ready).to_string(),
                    state: (*state).to_string(),
                    note: (*restarts).to_string(),
                    // The age is the last column: `3 (5m ago)` puts words between.
                    extra: f
                        .last()
                        .filter(|_| f.len() > 5)
                        .map_or_else(String::new, |a| (*a).to_string()),
                })
            }
        })
        .filter(|i| crate::containers::clean(&i.name))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn containers_and_pods_are_read_from_their_listings() {
        let found = parse(
            Kind::Docker,
            "web\tnginx:1\trunning\tUp 2 hours\nbad name\tx\ty\tz\nCannot connect to the daemon\n",
        );
        assert_eq!(found.len(), 1);
        assert!(found[0].running());
        let pods = parse(
            Kind::Kubernetes,
            "default  api-1  0/1  Pending  3  5m\nerror: the server could not be reached now\n",
        );
        assert_eq!(pods.len(), 1);
        assert_eq!(
            (pods[0].space.as_str(), pods[0].note.as_str()),
            ("default", "3")
        );
    }

    #[test]
    fn health_ports_and_age_are_read_and_reading_changes_nothing() {
        let c = parse(Kind::Docker, "web\ti\trunning\tUp 1h (healthy)\t80/tcp").remove(0);
        assert_eq!((c.health(), c.extra.as_str()), (Some("healthy"), "80/tcp"));
        let p = parse(Kind::Kubernetes, "a  b  1/1  Running  2 (5m ago)  3d").remove(0);
        assert_eq!(p.extra, "3d");
        for view in [View::Logs, View::Events, View::Source] {
            let args = view_args(Kind::Kubernetes, view, &p).expect("args");
            assert!(["logs", "get"].contains(&args[0].as_str()));
        }
        assert!(view_args(Kind::Docker, View::Events, &c).is_none());
        let aimed = in_context(Kind::Kubernetes, Some("arn:aws:eks/x"), vec!["get".into()]);
        assert_eq!(aimed, ["--context", "arn:aws:eks/x", "get"]);
        assert_eq!(contexts("one\n--kubeconfig=/x\nbad name\n"), ["one"]);
    }

    #[test]
    fn only_safe_names_become_arguments_and_the_line_is_quoted() {
        let mut item = parse(Kind::Docker, "web\ti\texited\tx").remove(0);
        let args = action_args(Kind::Docker, Action::Shell, &item).expect("args");
        assert_eq!(
            command_line(Kind::Docker, &args),
            format!("docker exec -it web sh -c '{SHELL}'")
        );
        assert!(action_args(Kind::Docker, Action::Delete, &item).is_none());
        item.name = "a;reboot".into();
        assert!(action_args(Kind::Docker, Action::Stop, &item).is_none());
    }
}
