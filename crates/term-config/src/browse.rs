//! What Docker and Kubernetes have, read from the lines their programs print, and the arguments
//! of what can be done with each. The same arguments serve this computer and a server.

/// What is looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Docker,
    /// The pods of a cluster.
    Kubernetes,
    Deployments,
    Services,
}

impl Kind {
    /// It is of a cluster, asked through `kubectl`.
    pub fn cluster(self) -> bool {
        self != Kind::Docker
    }

    /// What `kubectl` calls one of them.
    fn resource(self) -> &'static str {
        match self {
            Kind::Deployments => "deployment",
            Kind::Services => "service",
            Kind::Docker | Kind::Kubernetes => "pod",
        }
    }
}

/// One container, pod, deployment or service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// Namespace of a pod; empty for a container.
    pub space: String,
    pub name: String,
    /// The image of a container; `1/1` ready of a pod or a deployment; the address of a service.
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

    /// How many copies a deployment is asked to run.
    pub fn replicas(&self) -> Option<u32> {
        self.detail.split_once('/')?.1.parse().ok()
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
    /// One replica more of a deployment.
    ScaleUp,
    /// One replica less.
    ScaleDown,
    /// Brings this port of a pod or a service to the computer.
    Forward(u16),
}

impl Action {
    /// It takes something away for a while or for good, so it is asked about first.
    pub fn destructive(self) -> bool {
        matches!(
            self,
            Action::Stop | Action::Restart | Action::Delete | Action::ScaleUp | Action::ScaleDown
        )
    }

    /// It is watched in a terminal; the rest are done and reported.
    pub fn in_terminal(self) -> bool {
        matches!(
            self,
            Action::Shell | Action::Logs | Action::Describe | Action::Forward(_)
        )
    }
}

const SHELL: &str = "[ -x /bin/bash ] && exec /bin/bash || exec /bin/sh";

/// The program of a kind.
pub fn program(kind: Kind) -> &'static str {
    match kind {
        Kind::Docker => "docker",
        Kind::Kubernetes | Kind::Deployments | Kind::Services => "kubectl",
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
        Kind::Deployments => &[
            "get",
            "deployments",
            "-A",
            "--no-headers",
            "--request-timeout=8s",
        ],
        Kind::Services => &[
            "get",
            "services",
            "-A",
            "--no-headers",
            "--request-timeout=8s",
        ],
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
    if kind.cluster() && !crate::containers::clean(space) {
        return None;
    }
    let deployment = format!("deployment/{name}");
    let replicas = match action {
        Action::ScaleUp => item.replicas()?.checked_add(1)?,
        Action::ScaleDown => item.replicas()?.checked_sub(1)?,
        _ => 0,
    };
    let replicas = format!("--replicas={replicas}");
    let pair = match action {
        Action::Forward(port) => format!("{}:{port}", local_port(port)),
        _ => String::new(),
    };
    let target = format!("{}/{name}", kind.resource());
    let args: Vec<&str> = match (kind, action) {
        (Kind::Kubernetes | Kind::Services, Action::Forward(_)) => {
            vec!["port-forward", "-n", space, &target, &pair]
        }
        (Kind::Docker, Action::Shell) => vec!["exec", "-it", name, "sh", "-c", SHELL],
        (Kind::Docker, Action::Logs) => vec!["logs", "--tail", "200", "-f", name],
        (Kind::Docker, Action::Describe) => vec!["inspect", name],
        (Kind::Docker, Action::Start) => vec!["start", name],
        (Kind::Docker, Action::Stop) => vec!["stop", name],
        (Kind::Docker, Action::Restart) => vec!["restart", name],
        (Kind::Kubernetes, Action::Shell) => {
            vec!["exec", "-it", "-n", space, name, "--", "sh", "-c", SHELL]
        }
        (Kind::Kubernetes, Action::Logs) => vec!["logs", "--tail=200", "-f", "-n", space, name],
        (Kind::Kubernetes, Action::Delete) => {
            // Its end can take longer than an answer is waited for; the list shows it going.
            vec!["delete", "pod", "--wait=false", "-n", space, name]
        }
        (Kind::Deployments, Action::Logs) => {
            vec!["logs", "--tail=200", "-f", "-n", space, &deployment]
        }
        (Kind::Deployments, Action::Restart) => {
            vec!["rollout", "restart", "-n", space, &deployment]
        }
        (Kind::Deployments, Action::ScaleUp | Action::ScaleDown) => {
            vec!["scale", &replicas, "-n", space, &deployment]
        }
        (Kind::Kubernetes | Kind::Deployments | Kind::Services, Action::Describe) => {
            vec!["describe", kind.resource(), "-n", space, name]
        }
        _ => return None,
    };
    Some(args.into_iter().map(str::to_string).collect())
}

/// The port of this computer a forwarded one is reached on: the low ones need no rights this
/// way.
pub fn local_port(port: u16) -> u16 {
    if port < 1024 { 8000 + port } else { port }
}

/// The arguments that say which containers a pod has and which ports they open.
pub fn inside_args(item: &Item) -> Option<Vec<String>> {
    let (name, space) = (item.name.as_str(), item.space.as_str());
    (crate::containers::clean(name) && crate::containers::clean(space)).then(|| {
        [
            "get",
            "pod",
            "-n",
            space,
            name,
            "-o",
            "jsonpath=names: {.spec.containers[*].name}{\"\\n\"}ports: {.spec.containers[*].ports[*].containerPort}",
            "--request-timeout=8s",
        ]
        .map(str::to_string)
        .to_vec()
    })
}

/// The containers and the ports in what `inside_args` printed.
pub fn inside(output: &str) -> (Vec<String>, Vec<u16>) {
    // A server may print a warning before or after.
    let line = |sign: &str| {
        output
            .lines()
            .find_map(|l| l.strip_prefix(sign))
            .unwrap_or_default()
    };
    let names = line("names:")
        .split_whitespace()
        .filter(|n| crate::containers::clean(n))
        .map(str::to_string)
        .collect();
    let ports = line("ports:")
        .split_whitespace()
        .filter_map(|p| p.parse().ok())
        .collect();
    (names, ports)
}

/// The ports a service listens on, from its `80:31000/TCP,443/TCP`.
pub fn service_ports(note: &str) -> Vec<u16> {
    note.split(" →")
        .next()
        .unwrap_or_default()
        .split(',')
        .filter(|p| p.ends_with("/TCP"))
        .filter_map(|p| p.split([':', '/']).next()?.parse().ok())
        .collect()
}

/// `args` aimed at one container of a pod.
pub fn in_container(mut args: Vec<String>, container: Option<&str>) -> Vec<String> {
    if let Some(c) = container.filter(|c| crate::containers::clean(c)) {
        let at = args.iter().position(|a| a == "--").unwrap_or(args.len());
        args.splice(at..at, ["-c".to_string(), c.to_string()]);
    }
    args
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
    /// The log of the run before this one, of a pod that was restarted.
    Previous,
    /// Of what is in a cluster.
    Events,
    /// `docker inspect`, or the pod as YAML.
    Source,
}

/// The arguments that read `view` of `item`; the overview needs none.
pub fn view_args(kind: Kind, view: View, item: &Item) -> Option<Vec<String>> {
    let name = item.name.as_str();
    let space = item.space.as_str();
    if !crate::containers::clean(name) || (kind.cluster() && !crate::containers::clean(space)) {
        return None;
    }
    let of_this = format!("involvedObject.name={name}");
    let deployment = format!("deployment/{name}");
    let args: Vec<&str> = match (kind, view) {
        (_, View::Overview)
        | (Kind::Docker, View::Events)
        | (Kind::Services, View::Logs)
        | (Kind::Docker | Kind::Deployments | Kind::Services, View::Previous) => {
            return None;
        }
        (Kind::Kubernetes, View::Previous) => {
            vec!["logs", "--previous", "--tail=200", "-n", space, name]
        }
        (Kind::Docker, View::Logs) => vec!["logs", "--tail", "200", name],
        (Kind::Docker, View::Source) => vec!["inspect", name],
        (Kind::Kubernetes, View::Logs) => vec!["logs", "--tail=200", "-n", space, name],
        (Kind::Deployments, View::Logs) => vec!["logs", "--tail=200", "-n", space, &deployment],
        (_, View::Events) => vec![
            "get",
            "events",
            "-n",
            space,
            "--field-selector",
            &of_this,
            "--request-timeout=8s",
        ],
        (_, View::Source) => vec!["get", kind.resource(), "-n", space, name, "-o", "yaml"],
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
    match context.filter(|c| kind.cluster() && context_name(c)) {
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
            Kind::Deployments => {
                let f: Vec<&str> = line.split_whitespace().collect();
                let [space, name, ready, _updated, available, age] = f.as_slice() else {
                    return None;
                };
                let (up, asked) = ready.split_once('/')?;
                let (up, asked) = (up.parse::<u32>().ok()?, asked.parse::<u32>().ok()?);
                let state = match () {
                    () if asked == 0 => "stopped",
                    () if up >= asked => "running",
                    () => "degraded",
                };
                Some(Item {
                    space: (*space).to_string(),
                    name: (*name).to_string(),
                    detail: (*ready).to_string(),
                    state: state.to_string(),
                    note: (*available).to_string(),
                    extra: (*age).to_string(),
                })
            }
            Kind::Services => {
                let f: Vec<&str> = line.split_whitespace().collect();
                let [space, name, kind, address, outside, ports, age] = f.as_slice() else {
                    return None;
                };
                if !["ClusterIP", "NodePort", "LoadBalancer", "ExternalName"].contains(kind) {
                    return None;
                }
                Some(Item {
                    space: (*space).to_string(),
                    name: (*name).to_string(),
                    detail: (*address).to_string(),
                    state: (*kind).to_string(),
                    note: match *outside {
                        "<none>" => (*ports).to_string(),
                        _ => format!("{ports} → {outside}"),
                    },
                    extra: (*age).to_string(),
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
    fn deployments_and_services_are_read_and_asked_for_by_their_names() {
        let d = parse(
            Kind::Deployments,
            "default  web  2/2  2  2  29d\nkube-system  dns  0/1  1  0  29d\nshop  old  0/0  0  0  1d\n",
        );
        let states: Vec<&str> = d.iter().map(|i| i.state.as_str()).collect();
        assert_eq!(states, ["running", "degraded", "stopped"]);
        let line =
            |action, item: &Item| action_args(Kind::Deployments, action, item).map(|a| a.join(" "));
        assert_eq!(
            line(Action::ScaleUp, &d[0]).as_deref(),
            Some("scale --replicas=3 -n default deployment/web")
        );
        assert_eq!(
            line(Action::Restart, &d[0]).as_deref(),
            Some("rollout restart -n default deployment/web")
        );
        assert!(line(Action::ScaleDown, &d[2]).is_none());
        assert!(line(Action::Delete, &d[0]).is_none());
        let s = parse(
            Kind::Services,
            "kube-system  traefik  LoadBalancer  10.43.0.2  192.168.252.4  80:31/TCP,443:32/TCP  29d\n\
             default  kubernetes  ClusterIP  10.43.0.1  <none>  443/TCP  29d\nNo resources found\n",
        );
        assert_eq!(s[0].note, "80:31/TCP,443:32/TCP → 192.168.252.4");
        assert_eq!((s.len(), s[1].note.as_str()), (2, "443/TCP"));
        assert!(action_args(Kind::Services, Action::Delete, &s[0]).is_none());
        let yaml = view_args(Kind::Services, View::Source, &s[0]).expect("args");
        assert_eq!(yaml[1], "service");
    }

    #[test]
    fn a_pod_of_several_containers_and_its_ports() {
        let pod = parse(Kind::Kubernetes, "a  web  2/2  Running  0  1d").remove(0);
        assert!(inside_args(&pod).is_some());
        assert_eq!(
            inside("WARN[0000] cannot read k3s.yaml\nnames: app sidecar\nports: 80 9090\n"),
            (
                vec!["app".to_string(), "sidecar".to_string()],
                vec![80, 9090]
            )
        );
        let shell = action_args(Kind::Kubernetes, Action::Shell, &pod).expect("args");
        let aimed = in_container(shell, Some("sidecar")).join(" ");
        assert!(aimed.contains("web -c sidecar -- sh"), "{aimed}");
        let before = view_args(Kind::Kubernetes, View::Previous, &pod).expect("args");
        assert_eq!(before[1], "--previous");
        assert_eq!(
            service_ports("80:30868/TCP,53/UDP,443/TCP → 1.2.3.4"),
            [80, 443]
        );
        let forward = action_args(Kind::Kubernetes, Action::Forward(80), &pod).expect("args");
        assert_eq!(forward.join(" "), "port-forward -n a pod/web 8080:80");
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
