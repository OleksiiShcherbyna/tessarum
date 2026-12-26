//! Running Docker containers and Kubernetes pods, offered as profiles that open a shell in them.
//!
//! The lists come from `docker ps` and `kubectl get pods`, each given a couple of seconds: a
//! stopped daemon or an unreachable cluster must not hold anything up.

use std::collections::BTreeMap;
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::Profile;

/// How long a listing may take before it is given up.
const WAIT: Duration = Duration::from_secs(2);
/// Most entries taken from one listing.
const MAX: usize = 40;
/// Starts bash when the container has it, else sh.
const SHELL: &str = "[ -x /bin/bash ] && exec /bin/bash || exec /bin/sh";

/// A name that is safe to pass on: letters, digits and `_ . -` only.
pub(crate) fn clean(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 253
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

fn profile(program: &str, args: Vec<String>) -> Profile {
    Profile {
        kind: "local".into(),
        program: Some(program.into()),
        args,
        ..Default::default()
    }
}

/// Profiles for the names `docker ps --format {{.Names}}` printed.
pub fn docker_profiles(output: &str) -> BTreeMap<String, Profile> {
    output
        .lines()
        .map(str::trim)
        .filter(|n| clean(n))
        .take(MAX)
        .map(|name| {
            let args = ["exec", "-it", name, "sh", "-c", SHELL]
                .map(String::from)
                .to_vec();
            (format!("docker: {name}"), profile("docker", args))
        })
        .collect()
}

/// Profiles for the lines `kubectl get pods -o name` printed (`pod/name`).
pub fn kube_profiles(output: &str) -> BTreeMap<String, Profile> {
    output
        .lines()
        .map(str::trim)
        .filter_map(|l| l.strip_prefix("pod/"))
        .filter(|n| clean(n))
        .take(MAX)
        .map(|name| {
            let args = ["exec", "-it", name, "--", "sh", "-c", SHELL]
                .map(String::from)
                .to_vec();
            (format!("k8s: {name}"), profile("kubectl", args))
        })
        .collect()
}

/// Runs a program and returns what it printed, or `None` if it failed or took too long.
fn run(program: &str, args: &[&str]) -> Option<String> {
    let path = std::env::var_os("PATH");
    let exe = crate::find_program(program, path.as_deref())?;
    let mut command = Command::new(exe);
    // No console window of its own on Windows.
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    let mut child = command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // Read while waiting: a long list fills the pipe, and the program then waits for us.
    let mut pipe = child.stdout.take()?;
    let (done, listed) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out = String::new();
        let read = pipe.read_to_string(&mut out).map(|_| out);
        let _ = done.send(read);
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                // Not without limit: a program it started may hold the pipe.
                return listed.recv_timeout(WAIT).ok()?.ok();
            }
            Ok(None) if start.elapsed() < WAIT => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// Looks for running containers and pods. Slow when a daemon or cluster does not answer (up to
/// a couple of seconds), so call it off the interface thread.
pub fn detect() -> BTreeMap<String, Profile> {
    let docker = std::thread::spawn(|| {
        run("docker", &["ps", "--format", "{{.Names}}"])
            .map(|o| docker_profiles(&o))
            .unwrap_or_default()
    });
    let kube = std::thread::spawn(|| {
        run(
            "kubectl",
            &["get", "pods", "-o", "name", "--request-timeout=2s"],
        )
        .map(|o| kube_profiles(&o))
        .unwrap_or_default()
    });
    let mut all = docker.join().unwrap_or_default();
    all.extend(kube.join().unwrap_or_default());
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn containers_become_profiles_that_exec_a_shell() {
        let found = docker_profiles("web\ndb-1\n\nbad name\n$(evil)\n");
        let names: Vec<&String> = found.keys().collect();
        assert_eq!(names, vec!["docker: db-1", "docker: web"]);
        let web = &found["docker: web"];
        assert_eq!(web.program.as_deref(), Some("docker"));
        assert_eq!(&web.args[..3], ["exec", "-it", "web"]);
    }

    #[test]
    fn pods_are_listed_by_name_only() {
        let found = kube_profiles("pod/api-7d9\npod/worker\nnode/n1\npod/bad;name\n");
        let names: Vec<&String> = found.keys().collect();
        assert_eq!(names, vec!["k8s: api-7d9", "k8s: worker"]);
        assert_eq!(found["k8s: worker"].program.as_deref(), Some("kubectl"));
        assert!(found["k8s: worker"].args.contains(&"--".to_string()));
    }

    #[test]
    fn a_missing_program_gives_nothing() {
        assert_eq!(run("tessarum-no-such-program-xyz", &[]), None);
    }
}
