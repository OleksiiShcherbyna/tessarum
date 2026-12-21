//! Recognising a password request on the screen.

/// Whether a screen line is the question `sudo` asks for the password
/// (`[sudo] password for ann:`), and nothing else.
pub fn sudo_prompt(line: &str) -> bool {
    let l = line.trim_end();
    if !l.ends_with(':') {
        return false;
    }
    let l = l.to_lowercase();
    l.starts_with("[sudo] password")
}

#[cfg(test)]
mod tests {
    use super::sudo_prompt;

    #[test]
    fn the_sudo_question_is_found() {
        assert!(sudo_prompt("[sudo] password for ann:"));
        assert!(sudo_prompt("[sudo] password for ann: "));
    }

    #[test]
    fn other_lines_are_not() {
        assert!(!sudo_prompt("Password:"));
        assert!(!sudo_prompt("echo '[sudo] password for ann:' > x"));
        assert!(!sudo_prompt("ann@host:~$ sudo ls"));
    }
}
