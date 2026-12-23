//! Secrets are blanked out of terminal text before any of it is sent to a model: private keys,
//! tokens with a known shape, passwords in addresses, headers, assignments and options.
//!
//! This catches the usual forms, not every secret there is.

use std::sync::LazyLock;

use regex::Regex;

/// What stands where a secret was.
const HIDDEN: &str = "[hidden]";

/// Each rule: what to find, and what to put there (`$k` keeps the name before the secret).
static RULES: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    [
        // A private key, whole; or cut off at either end of the text.
        (
            r"(?s)-----BEGIN [A-Z ]*PRIVATE KEY-----.*?(?:-----END [A-Z ]*PRIVATE KEY-----|\z)",
            "[hidden]",
        ),
        (
            r"(?s)\A.*-----END [A-Z ]*PRIVATE KEY-----",
            "[hidden]",
        ),
        // Tokens that are recognised by how they begin.
        (
            r"\b(?:sk-[A-Za-z0-9_\-]{16,}|gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|glpat-[A-Za-z0-9_\-]{16,}|xox[abprs]-[A-Za-z0-9\-]{10,}|AKIA[0-9A-Z]{16}|AIza[0-9A-Za-z_\-]{30,}|eyJ[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]{8,})",
            "[hidden]",
        ),
        // The password in `scheme://user:password@host`.
        (r"(?P<k>://[^/\s:@]*:)[^/\s@]+@", "${k}[hidden]@"),
        // `Authorization: Bearer …`.
        (
            r"(?i)(?P<k>\b(?:bearer|basic)\s+)[A-Za-z0-9._~+/=\-]{12,}",
            "${k}[hidden]",
        ),
        // `PASSWORD=…`, `"api_key": "…"`, `token: …`.
        (
            r#"(?i)(?P<k>[A-Za-z0-9_\-]*(?:password|passwd|passphrase|secret|token|api[_\-]?key|access[_\-]?key|private[_\-]?key)[A-Za-z0-9_\-]*["']?[ \t]*[=:][ \t]*)(?:"[^"\n]*"|'[^'\n]*'|[^\s"',;]+)"#,
            "${k}[hidden]",
        ),
        // Shorter names of the same: `DB_PASS=…`, `MYSQL_PWD=…`, `pass: …`. Not `PWD`, which
        // is the current folder.
        (
            r#"(?i)(?P<k>(?:\b[A-Za-z0-9_\-]*[_\-](?:pass|pwd)|\bpass|\brediscli_auth)["']?[ \t]*[=:][ \t]*)(?:"[^"\n]*"|'[^'\n]*'|[^\s"',;]+)"#,
            "${k}[hidden]",
        ),
        // Redis settings, and the programs that take a password right after an option.
        (
            r"(?i)(?P<k>\b(?:requirepass|masterauth)[ \t]+|\bsshpass[ \t]+-p[ \t]*)\S+",
            "${k}[hidden]",
        ),
        (
            r"(?P<k>\b(?:mysql|mysqldump|mariadb|mariadb-dump)\b[^\n|;&]*?[ \t]-p)[^\s\-]\S*",
            "${k}[hidden]",
        ),
        // Password hashes, as in `/etc/shadow` and `.htpasswd`.
        (
            r#"\$(?:1|2[abxy]|5|6|7|y|gy|apr1|argon2(?:id|i|d))\$[^\s:'"]{8,}"#,
            "[hidden]",
        ),
        // `--password …`, `--token …`.
        (
            r#"(?i)(?P<k>--(?:password|passwd|token|secret|api-key)[ \t]+)(?:"[^"\n]*"|'[^'\n]*'|\S+)"#,
            "${k}[hidden]",
        ),
    ]
    .into_iter()
    .filter_map(|(find, put)| Regex::new(find).ok().map(|r| (r, put)))
    .collect()
});

/// `text` with its secrets replaced by `[hidden]`.
pub fn redact(text: &str) -> String {
    let mut out = text.to_string();
    for (find, put) in RULES.iter() {
        if find.is_match(&out) {
            out = find.replace_all(&out, *put).into_owned();
        }
    }
    debug_assert!(!HIDDEN.is_empty());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_rule_compiles() {
        assert_eq!(RULES.len(), 11);
    }

    #[test]
    fn secrets_are_hidden_and_the_rest_is_kept() {
        // Put together here so that no scanner takes these samples for real keys.
        let key = format!("sk-{}", "a1".repeat(12));
        let hub = format!("ghp_{}", "B2".repeat(18));
        for (text, secret) in [
            (format!("curl -H 'x-api-key: {key}'"), key.as_str()),
            (format!("remote: {hub} rejected"), hub.as_str()),
            ("export DB_PASSWORD=hunter2 && run".into(), "hunter2"),
            ("{\"client_secret\": \"s3cr3t v\"}".into(), "s3cr3t v"),
            ("postgres://app:pa55word@db:5432/x".into(), "pa55word"),
            (
                "Authorization: Bearer abcdef123456789".into(),
                "abcdef123456789",
            ),
            ("mysql --password hunter2 -u me".into(), "hunter2"),
        ] {
            let out = redact(&text);
            assert!(!out.contains(secret), "{out}");
            assert!(out.contains("[hidden]"), "{out}");
        }
        assert_eq!(
            redact("export DB_PASSWORD=hunter2 && run"),
            "export DB_PASSWORD=[hidden] && run"
        );
        let plain = "error: port 8080 is in use (exit code 1)\n$ git log --oneline";
        assert_eq!(redact(plain), plain);
    }

    #[test]
    fn short_names_hashes_and_options_are_hidden_too() {
        for (text, secret) in [
            ("DB_PASS=hunter2", "hunter2"),
            ("\"MYSQL_PWD=hunter2\",", "hunter2"),
            ("  pass: hunter2", "hunter2"),
            ("requirepass hunter2", "hunter2"),
            ("sshpass -p hunter2 ssh box", "hunter2"),
            ("mysqldump -u root -phunter2 shop", "hunter2"),
            (
                "root:$6$saltsalt$AbCdEfGhIjKlMnOp:19000:0:::",
                "AbCdEfGhIjKlMnOp",
            ),
        ] {
            let out = redact(text);
            assert!(!out.contains(secret), "{out}");
        }
        for plain in [
            "PWD=/var/www",
            "OLDPWD=/tmp",
            "tests passed: 12",
            "bypass=1",
            "mysql -u root -p shop",
        ] {
            assert_eq!(redact(plain), plain);
        }
    }

    #[test]
    fn a_private_key_is_hidden_whole_or_cut() {
        let begin = format!("-----BEGIN OPENSSH {} KEY-----", "PRIVATE");
        let end = format!("-----END OPENSSH {} KEY-----", "PRIVATE");
        let whole = redact(&format!("cat id\n{begin}\nAAAA\n{end}\ndone"));
        assert_eq!(whole, "cat id\n[hidden]\ndone");
        assert_eq!(redact(&format!("{begin}\nAAAA")), "[hidden]");
        assert_eq!(redact(&format!("BBBB\n{end}\nok")), "[hidden]\nok");
    }
}
