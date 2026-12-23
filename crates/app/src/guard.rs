//! The question before a dangerous command on a server marked as production.

/// Is there a command in `line` that deletes, stops or restarts something? `line` is what stands
/// on the screen, prompt included, or what is about to be typed. It is a reminder to look twice,
/// not a fence: a script or an alias gets past it.
pub fn dangerous(line: &str) -> bool {
    let line = line.to_lowercase();
    line.split([';', '|', '&', '\n', '\r']).any(|part| {
        let words: Vec<&str> = part
            .split_whitespace()
            .map(|w| w.trim_matches(['"', '\'', '(', ')', '`']))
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
            "reboot", "shutdown", "poweroff", "halt", "userdel", "deluser", "groupdel", "wipefs",
            "shred", "kill", "pkill", "killall",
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
            || after("drop", &|w| matches!(w, "table" | "database" | "schema"))
            || after("truncate", &|w| w == "table")
            || after("git", &|w| w == "--force")
            || after("chmod", &|w| flag(w, &['r']))
            || after("chown", &|w| flag(w, &['r']))
            || after("iptables", &|w| flag(w, &['f']))
            || part.contains("> /dev/sd")
    })
}

#[cfg(test)]
mod tests {
    use super::dangerous;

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
    fn everyday_commands_pass() {
        for line in [
            "ann@reboot-box:~$ ls -la",
            "rm notes.txt",
            "systemctl status nginx",
            "docker ps",
            "grep -rf patterns.txt .",
            "git push origin main",
        ] {
            assert!(!dangerous(line), "{line}");
        }
    }
}
