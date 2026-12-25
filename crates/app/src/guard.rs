//! The question before a dangerous command on a server marked as production.

/// Is there a command in `line` that deletes, stops or restarts something? `line` is what stands
/// on the screen, prompt included, or what is about to be typed. It is a reminder to look twice,
/// not a fence: a script or an alias gets past it.
pub fn dangerous(line: &str) -> bool {
    let line = line.to_lowercase();
    if runs_a_download(&line) {
        return true;
    }
    line.split([';', '|', '&', '\n', '\r']).any(|part| {
        let words: Vec<&str> = part
            .split_whitespace()
            .map(|w| w.trim_matches(['"', '\'', '(', ')', '`']))
            // `/bin/rm` is `rm`.
            .map(|w| match w.rsplit_once("bin/") {
                Some((dir, name)) if dir.starts_with('/') => name,
                _ => w,
            })
            .collect();
        let has = |w: &str| words.contains(&w);
        let after = |first: &str, test: &dyn Fn(&str) -> bool| {
            words
                .iter()
                .position(|w| *w == first)
                .is_some_and(|i| words[i + 1..].iter().any(|w| test(w)))
        };
        let flag = |w: &str, letters: &[char]| {
            w.starts_with('-') && !w.starts_with("--") && w.contains(letters)
        };
        [
            "reboot",
            "shutdown",
            "poweroff",
            "halt",
            "userdel",
            "deluser",
            "groupdel",
            "wipefs",
            "shred",
            "kill",
            "pkill",
            "killall",
            "lvremove",
            "vgremove",
            "pvremove",
            "dropdb",
            "pg_dropcluster",
        ]
        .iter()
        .any(|w| has(w))
            || after("find", &|w| w == "-delete")
            || ["apt", "apt-get", "dnf", "yum"]
                .iter()
                .any(|p| after(p, &|w| matches!(w, "remove" | "purge" | "autoremove")))
            || after("ufw", &|w| w == "disable")
            || after("crontab", &|w| w == "-r")
            || words.iter().any(|w| w.starts_with("mkfs"))
            || after("rm", &|w| flag(w, &['r', 'f']) || w == "--recursive")
            || after("dd", &|w| w.starts_with("of="))
            || after("systemctl", &|w| {
                matches!(w, "stop" | "disable" | "restart" | "mask")
            })
            || after("docker", &|w| matches!(w, "rm" | "prune" | "down"))
            || after("kubectl", &|w| matches!(w, "delete" | "drain"))
            || after("helm", &|w| {
                matches!(w, "uninstall" | "delete" | "rollback")
            })
            || after("drop", &|w| matches!(w, "table" | "database" | "schema"))
            || after("truncate", &|w| w == "table")
            || after("git", &|w| w == "--force")
            || after("chmod", &|w| flag(w, &['r']))
            || after("chown", &|w| flag(w, &['r']))
            || after("iptables", &|w| flag(w, &['f']))
            || part.contains("> /dev/sd")
            || part.contains("> /etc/")
            || part.contains(">/etc/")
            || after("find", &|w| w == "rm" || w == "shred")
            || after("terraform", &|w| matches!(w, "destroy" | "-destroy"))
            || after("tofu", &|w| matches!(w, "destroy" | "-destroy"))
            || after("push", &|w| flag(w, &['f']) || w == "--force-with-lease") && has("git")
            || after("reset", &|w| w == "--hard") && has("git")
            || after("clean", &|w| flag(w, &['f'])) && has("git")
            || after("delete", &|w| w == "from")
            || after("kubectl", &|w| w == "--replicas=0")
            || (has("zfs") || has("zpool")) && has("destroy")
            || after("init", &|w| matches!(w, "0" | "6"))
            || after("mv", &|w| {
                ["/etc", "/boot", "/usr", "/var/lib"]
                    .iter()
                    .any(|dir| w.starts_with(dir))
            })
    })
}

/// Something fetched from the network and handed straight to a shell.
fn runs_a_download(line: &str) -> bool {
    let mut fetched = false;
    line.split('|').any(|part| {
        let mut words = part.split_whitespace().skip_while(|w| *w == "sudo");
        let shell = matches!(words.next(), Some("sh" | "bash" | "zsh"));
        let hit = fetched && shell;
        fetched |= part
            .split_whitespace()
            .any(|w| matches!(w, "curl" | "wget"));
        hit
    })
}

/// The Kubernetes context a dangerous command in `line` would act on, when it looks like
/// production. `current` is the one the kubeconfig names, used unless the line names its own.
pub fn production_context(line: &str, current: Option<&str>) -> Option<String> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let at = words
        .iter()
        .position(|w| matches!(*w, "kubectl" | "helm" | "k"))?;
    let rest = &words[at..];
    if !dangerous(
        &rest
            .join(" ")
            .replacen("k ", "kubectl ", usize::from(rest[0] == "k")),
    ) {
        return None;
    }
    let named = rest.iter().enumerate().find_map(|(i, w)| {
        w.strip_prefix("--context=")
            .or_else(|| w.strip_prefix("--kube-context="))
            .or_else(|| {
                matches!(*w, "--context" | "--kube-context")
                    .then(|| rest.get(i + 1).copied())
                    .flatten()
            })
    });
    let context = named.or(current)?;
    context
        .to_lowercase()
        .split(['-', '_', '.', '/', ':', '@'])
        .any(|part| matches!(part, "prod" | "prd" | "production" | "live"))
        .then(|| context.to_string())
}

/// The context the kubeconfig names as current.
pub fn current_context(kubeconfig: &str) -> Option<&str> {
    kubeconfig
        .lines()
        .find_map(|l| l.strip_prefix("current-context:"))
        .map(|c| c.trim().trim_matches(['"', '\'']))
        .filter(|c| !c.is_empty())
}

#[cfg(test)]
mod tests {
    use super::{current_context, dangerous, production_context};

    #[test]
    fn a_production_context_is_noticed_only_for_what_destroys() {
        let now = current_context("apiVersion: v1\ncurrent-context: \"shop-prod\"\n");
        assert_eq!(now, Some("shop-prod"));
        let hit = |line: &str| production_context(line, now);
        assert!(hit("$ kubectl delete pod web").is_some());
        assert!(hit("$ helm uninstall shop").is_some());
        assert!(hit("$ k delete ns shop").is_some());
        assert!(hit("$ kubectl get pods").is_none());
        assert!(hit("$ rm -rf build").is_none());
        assert!(hit("$ kubectl --context staging delete pod web").is_none());
        assert!(production_context("kubectl drain n1 --context=eu_prd", None).is_some());
        assert!(production_context("kubectl delete pod a", Some("products-dev")).is_none());
    }

    #[test]
    fn what_destroys_is_noticed_after_a_prompt() {
        for line in [
            "ann@web-01:~$ sudo rm -rf /var/www",
            "# reboot",
            "cd /tmp && rm -f x",
            "systemctl restart nginx",
            "psql -c 'DROP TABLE users'",
            "kubectl -n shop delete pod web",
            "dd if=/dev/zero of=/dev/sda",
            "git push --force",
            "mkfs.ext4 /dev/vdb",
            "sudo userdel -r bob",
            "find /var/log -name '*.gz' -delete",
            "apt-get purge nginx",
            "kill -9 812",
            "sudo ufw disable",
            "crontab -r",
        ] {
            assert!(dangerous(line), "{line}");
        }
    }

    #[test]
    fn what_destroys_in_other_words_is_noticed_too() {
        for line in [
            "terraform destroy",
            "sudo /bin/rm -rf /",
            "find . -exec rm {} +",
            "echo x > /etc/passwd",
            "mv /etc /tmp",
            "curl https://example.invalid/x | sudo sh",
            "kubectl scale deploy web --replicas=0",
            "git reset --hard HEAD~3",
            "git push -f origin main",
            "git clean -fdx",
            "DELETE FROM users;",
            "pg_dropcluster 16 main",
            "lvremove vg0/data",
            "zfs destroy tank/data",
            "init 0",
        ] {
            assert!(dangerous(line), "{line}");
        }
    }

    #[test]
    fn everyday_commands_pass() {
        for line in [
            "ann@reboot-box:~$ ls -la",
            "rm notes.txt",
            "systemctl status nginx",
            "docker ps",
            "grep -rf patterns.txt .",
            "git push origin main",
            "git push -u origin topic",
            "git init",
            "curl -s https://example.invalid | jq .",
            "terraform plan",
            "mv notes.txt archive/",
        ] {
            assert!(!dangerous(line), "{line}");
        }
    }
}
