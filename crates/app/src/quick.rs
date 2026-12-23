//! The commands of the Commands button, sorted into categories: your own, and ready ones for
//! the usual tools. A category comes from what you wrote for it, or else from the command.

use term_config::{Config, QuickCategory, QuickCommand};

/// Where the commands of a removed category are kept.
const OTHER: &str = "other";

/// A ready category: its id in the settings, its name, and its commands (name, command, Enter).
pub struct Set {
    pub id: &'static str,
    pub title: &'static str,
    commands: &'static [(&'static str, &'static str, bool)],
}

/// Every ready command only looks: none of them changes anything on a server. One with a
/// `{?name}` asks for that part before it runs.
pub const SETS: [Set; 8] = [
    Set {
        id: "kubernetes",
        title: "Kubernetes",
        commands: &[
            ("Pods", "kubectl get pods -A", true),
            ("Nodes", "kubectl get nodes -o wide", true),
            ("Services", "kubectl get svc -A", true),
            ("Deployments", "kubectl get deploy -A", true),
            (
                "Events",
                "kubectl get events -A --sort-by=.lastTimestamp | tail -20",
                true,
            ),
            ("Contexts", "kubectl config get-contexts", true),
            ("Usage", "kubectl top pods -A", true),
            ("Describe a pod", "kubectl describe pod {?pod}", true),
            ("Pod log", "kubectl logs -f --tail 100 {?pod}", true),
        ],
    },
    Set {
        id: "docker",
        title: "Docker",
        commands: &[
            ("Containers", "docker ps", true),
            ("All containers", "docker ps -a", true),
            ("Images", "docker images", true),
            ("Usage", "docker stats --no-stream", true),
            ("Disk space", "docker system df", true),
            ("Networks", "docker network ls", true),
            ("Volumes", "docker volume ls", true),
            ("Compose services", "docker compose ps", true),
            (
                "Container log",
                "docker logs -f --tail 100 {?container}",
                true,
            ),
        ],
    },
    Set {
        id: "linux",
        title: "Linux",
        commands: &[
            ("Disk space", "df -h", true),
            ("Memory", "free -h", true),
            ("Load", "uptime", true),
            ("Processes", "ps aux --sort=-%cpu | head -15", true),
            ("Ports", "ss -tulpn", true),
            ("Addresses", "ip -br a", true),
            ("Failed services", "systemctl --failed", true),
            ("Recent errors", "journalctl -p err -n 30 --no-pager", true),
            ("System", "uname -a", true),
            ("Release", "cat /etc/os-release", true),
        ],
    },
    Set {
        id: "ansible",
        title: "Ansible",
        commands: &[
            ("Version", "ansible --version", true),
            ("Ping all", "ansible all -m ping", true),
            ("Hosts", "ansible-inventory --graph", true),
            ("Facts of a host", "ansible {?host} -m setup", true),
            (
                "Check a playbook",
                "ansible-playbook {?playbook} --syntax-check",
                true,
            ),
            (
                "Dry run",
                "ansible-playbook {?playbook} --check --diff",
                true,
            ),
            ("Collections", "ansible-galaxy collection list", true),
        ],
    },
    Set {
        id: "aws",
        title: "AWS",
        commands: &[
            ("Who am I", "aws sts get-caller-identity", true),
            ("Profiles", "aws configure list-profiles", true),
            (
                "Instances",
                "aws ec2 describe-instances --output table",
                true,
            ),
            ("Buckets", "aws s3 ls", true),
            ("Clusters", "aws eks list-clusters", true),
            (
                "Databases",
                "aws rds describe-db-instances --output table",
                true,
            ),
            (
                "Functions",
                "aws lambda list-functions --output table",
                true,
            ),
        ],
    },
    Set {
        id: "azure",
        title: "Azure",
        commands: &[
            ("Who am I", "az account show -o table", true),
            ("Subscriptions", "az account list -o table", true),
            ("Resource groups", "az group list -o table", true),
            ("Machines", "az vm list -d -o table", true),
            ("Clusters", "az aks list -o table", true),
            ("Storage", "az storage account list -o table", true),
            ("Web apps", "az webapp list -o table", true),
        ],
    },
    Set {
        id: "google",
        title: "Google Cloud",
        commands: &[
            ("Who am I", "gcloud auth list", true),
            ("Settings", "gcloud config list", true),
            ("Projects", "gcloud projects list", true),
            ("Machines", "gcloud compute instances list", true),
            ("Clusters", "gcloud container clusters list", true),
            ("Buckets", "gcloud storage ls", true),
            ("Cloud Run services", "gcloud run services list", true),
        ],
    },
    Set {
        id: "git",
        title: "Git",
        commands: &[
            ("Git state", "git status", true),
            ("Git history", "git log --oneline -10", true),
            ("Branches", "git branch -a", true),
            ("Changes", "git diff --stat", true),
        ],
    },
];

fn entry<'a>(config: &'a Config, id: &str) -> Option<&'a QuickCategory> {
    config.quick_categories.iter().find(|c| c.id == id)
}

pub fn hidden(config: &Config, id: &str) -> bool {
    entry(config, id).is_some_and(|c| c.hidden)
}

/// The name of a category as shown.
pub fn title(config: &Config, id: &str) -> String {
    if let Some(c) = entry(config, id).filter(|c| !c.title.is_empty()) {
        return c.title.clone();
    }
    match SETS.iter().find(|s| s.id == id) {
        Some(set) => set.title.to_string(),
        None if id == OTHER => crate::i18n::tr("Other").to_string(),
        None => id.to_string(),
    }
}

/// Your commands, then the ready ones you have not removed, each with its category filled in.
/// A ready command you already have is not listed twice.
pub fn all(config: &Config) -> Vec<QuickCommand> {
    let mut out: Vec<QuickCommand> = config.quick_commands.clone();
    for q in &mut out {
        q.group = category(config, q);
    }
    for set in &SETS {
        if hidden(config, set.id) {
            continue;
        }
        for &(name, command, enter) in set.commands {
            if config.quick_removed.iter().any(|r| r == command)
                || config
                    .quick_commands
                    .iter()
                    .any(|q| q.command.trim() == command)
            {
                continue;
            }
            out.push(QuickCommand {
                name: crate::i18n::tr(name).to_string(),
                command: command.to_string(),
                enter,
                group: set.id.to_string(),
            });
        }
    }
    out
}

/// The id of the category a command is in. A removed category takes nothing: what would go
/// there is under "Other".
fn category(config: &Config, q: &QuickCommand) -> String {
    let written = q.group.trim();
    let id = if written.is_empty() {
        by_command(&q.command).to_string()
    } else {
        SETS.iter()
            .find(|s| s.id.eq_ignore_ascii_case(written) || s.title.eq_ignore_ascii_case(written))
            .map(|s| s.id.to_string())
            .or_else(|| {
                config
                    .quick_categories
                    .iter()
                    .find(|c| c.id == written || c.title.eq_ignore_ascii_case(written))
                    .map(|c| c.id.clone())
            })
            .unwrap_or_else(|| written.to_string())
    };
    if hidden(config, &id) {
        OTHER.to_string()
    } else {
        id
    }
}

/// The category a command belongs to by its first program; anything unknown is Linux.
fn by_command(command: &str) -> &'static str {
    let program = command
        .split_whitespace()
        .find(|w| *w != "sudo" && !w.starts_with('-') && !w.contains('='))
        .unwrap_or_default();
    match program {
        "kubectl" | "helm" | "k9s" | "kubectx" | "kubens" | "k" => "kubernetes",
        "docker" | "docker-compose" | "podman" => "docker",
        "aws" | "eksctl" => "aws",
        "az" => "azure",
        "gcloud" | "gsutil" | "bq" => "google",
        "git" => "git",
        p if p.starts_with("ansible") => "ansible",
        _ => "linux",
    }
}

/// One category of the menu.
pub struct Group {
    pub id: String,
    pub title: String,
    /// Places in the list the groups were made from.
    pub commands: Vec<usize>,
}

/// Every category there is, the empty ones too: the ready ones in their order, then your own.
pub fn groups(config: &Config, commands: &[QuickCommand]) -> Vec<Group> {
    let mut ids: Vec<&str> = SETS.iter().map(|s| s.id).collect();
    let own = config.quick_categories.iter().map(|c| c.id.as_str());
    let used = commands.iter().map(|q| q.group.as_str());
    for id in own.chain(used) {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids.into_iter()
        .filter(|id| !hidden(config, id))
        .map(|id| Group {
            id: id.to_string(),
            title: title(config, id),
            commands: (0..commands.len())
                .filter(|&i| commands[i].group == id)
                .collect(),
        })
        .collect()
}

/// Which programs a server has, asked for with this; harmless and quick.
pub const PROBE: &str =
    "command -v kubectl helm docker podman ansible aws az gcloud git 2>/dev/null; true";

/// The categories a server has a program for, from what [`PROBE`] printed. Linux is always one.
pub fn present(output: &str) -> Vec<&'static str> {
    let mut found = vec!["linux"];
    for path in output.lines() {
        let program = path.trim().rsplit('/').next().unwrap_or_default();
        let id = by_command(program);
        if id != "linux" && !found.contains(&id) {
            found.push(id);
        }
    }
    found
}

/// The categories removed, to be offered back.
pub fn removed(config: &Config) -> Vec<(&str, String)> {
    config
        .quick_categories
        .iter()
        .filter(|c| c.hidden)
        .map(|c| (c.id.as_str(), title(config, &c.id)))
        .collect()
}

fn entry_mut<'a>(config: &'a mut Config, id: &str) -> &'a mut QuickCategory {
    let at = config.quick_categories.iter().position(|c| c.id == id);
    let at = at.unwrap_or_else(|| {
        config.quick_categories.push(QuickCategory {
            id: id.to_string(),
            ..QuickCategory::default()
        });
        config.quick_categories.len() - 1
    });
    &mut config.quick_categories[at]
}

/// Whether a category is already shown under this name.
fn taken(config: &Config, name: &str, but: &str) -> bool {
    groups(config, &all(config))
        .iter()
        .any(|g| g.id != but && g.title.eq_ignore_ascii_case(name))
}

/// Adds a category of your own; `false` when the name is empty or in use.
pub fn add_category(config: &mut Config, name: &str) -> bool {
    let name = name.trim();
    if name.is_empty() || taken(config, name, "") {
        return false;
    }
    // A name used before by a removed or renamed one needs an id of its own.
    let mut id = name.to_string();
    let mut n = 2;
    while entry(config, &id).is_some() || SETS.iter().any(|s| s.id.eq_ignore_ascii_case(&id)) {
        id = format!("{name} {n}");
        n += 1;
    }
    let title = if id == name { "" } else { name };
    entry_mut(config, &id).title = title.to_string();
    true
}

pub fn rename_category(config: &mut Config, id: &str, name: &str) -> bool {
    let name = name.trim();
    if name.is_empty() || taken(config, name, id) {
        return false;
    }
    entry_mut(config, id).title = name.to_string();
    true
}

/// A ready category is hidden and can be brought back. One of your own is forgotten, and its
/// commands go where their programs belong.
pub fn delete_category(config: &mut Config, id: &str) {
    if SETS.iter().any(|s| s.id == id) || id == OTHER {
        entry_mut(config, id).hidden = true;
        return;
    }
    let theirs: Vec<bool> = config
        .quick_commands
        .iter()
        .map(|q| category(config, q) == id)
        .collect();
    for (q, theirs) in config.quick_commands.iter_mut().zip(theirs) {
        if theirs {
            q.group.clear();
        }
    }
    config.quick_categories.retain(|c| c.id != id);
}

/// Shows a removed category again, or brings back the ready commands removed from one.
pub fn restore_category(config: &mut Config, id: &str) {
    if let Some(c) = config.quick_categories.iter_mut().find(|c| c.id == id) {
        c.hidden = false;
    }
    if let Some(set) = SETS.iter().find(|s| s.id == id) {
        config
            .quick_removed
            .retain(|r| set.commands.iter().all(|(_, command, _)| command != r));
    }
}

/// Whether ready commands of this category were removed or replaced.
pub fn has_removed(config: &Config, id: &str) -> bool {
    SETS.iter().filter(|s| s.id == id).any(|s| {
        s.commands
            .iter()
            .any(|(_, command, _)| config.quick_removed.iter().any(|r| r == command))
    })
}

fn is_ready(command: &str) -> bool {
    SETS.iter()
        .any(|s| s.commands.iter().any(|(_, c, _)| *c == command))
}

/// Where a command of the list is among your own.
fn own_place(config: &Config, listed: &QuickCommand) -> Option<usize> {
    config
        .quick_commands
        .iter()
        .position(|q| q.name == listed.name && q.command == listed.command)
}

fn forget_ready(config: &mut Config, command: &str) {
    if is_ready(command) && !config.quick_removed.iter().any(|r| r == command) {
        config.quick_removed.push(command.to_string());
    }
}

/// Removes a command of the list, your own or a ready one.
pub fn delete_command(config: &mut Config, listed: &QuickCommand) {
    if let Some(at) = own_place(config, listed) {
        config.quick_commands.remove(at);
    }
    forget_ready(config, &listed.command);
}

/// Saves a command: a new one, or in place of `old`. A ready one that is changed becomes yours.
pub fn save_command(config: &mut Config, old: Option<&QuickCommand>, new: QuickCommand) {
    let Some(old) = old else {
        config.quick_commands.push(new);
        return;
    };
    if new.command != old.command {
        forget_ready(config, &old.command);
    }
    match own_place(config, old) {
        Some(at) => config.quick_commands[at] = new,
        None => config.quick_commands.push(new),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own(command: &str, group: &str) -> QuickCommand {
        QuickCommand {
            name: "x".into(),
            command: command.into(),
            enter: true,
            group: group.into(),
        }
    }

    fn shown(config: &Config) -> Vec<String> {
        let listed = all(config);
        groups(config, &listed)
            .into_iter()
            .map(|g| g.title)
            .collect()
    }

    #[test]
    fn a_command_goes_where_it_says_or_where_its_program_belongs() {
        let c = Config::default();
        assert_eq!(category(&c, &own("sudo docker ps", "")), "docker");
        assert_eq!(category(&c, &own("ansible-playbook a.yml", "")), "ansible");
        assert_eq!(category(&c, &own("df -h", "")), "linux");
        assert_eq!(category(&c, &own("df -h", "Google Cloud")), "google");
        assert_eq!(category(&c, &own("df -h", "My servers")), "My servers");
    }

    #[test]
    fn categories_are_added_renamed_removed_and_brought_back() {
        let mut c = Config::default();
        assert!(add_category(&mut c, "Mine"));
        assert!(!add_category(&mut c, "mine"));
        assert!(!add_category(&mut c, "Docker"));
        save_command(&mut c, None, own("make deploy", "Mine"));
        assert!(rename_category(&mut c, "Mine", "Deploy"));
        assert!(shown(&c).contains(&"Deploy".to_string()));
        assert_eq!(all(&c)[0].group, "Mine");
        delete_category(&mut c, "Mine");
        assert!(!shown(&c).contains(&"Deploy".to_string()));
        assert_eq!(all(&c)[0].group, "linux");
        delete_category(&mut c, "aws");
        assert!(!shown(&c).contains(&"AWS".to_string()));
        assert!(!all(&c).iter().any(|q| q.command.starts_with("aws ")));
        restore_category(&mut c, "aws");
        assert!(shown(&c).contains(&"AWS".to_string()));
    }

    #[test]
    fn a_server_is_offered_what_it_has() {
        let out = "/usr/bin/docker\n/usr/local/bin/kubectl\n/usr/bin/git\n";
        assert_eq!(present(out), ["linux", "docker", "kubernetes", "git"]);
        assert_eq!(present(""), ["linux"]);
    }

    #[test]
    fn ready_commands_can_be_changed_and_removed() {
        let mut c = Config::default();
        let ps = all(&c)
            .into_iter()
            .find(|q| q.command == "docker ps")
            .expect("a ready command");
        let mut changed = ps.clone();
        changed.command = "docker ps --format json".into();
        save_command(&mut c, Some(&ps), changed.clone());
        let listed = all(&c);
        assert!(listed.iter().any(|q| q.command == changed.command));
        assert!(!listed.iter().any(|q| q.command == "docker ps"));
        delete_command(&mut c, &changed);
        assert!(!all(&c).iter().any(|q| q.command == changed.command));
        assert!(has_removed(&c, "docker"));
        restore_category(&mut c, "docker");
        assert!(all(&c).iter().any(|q| q.command == "docker ps"));
    }
}
