//! Secrets are blanked out of terminal text before any of it is sent to a model: private keys,
//! tokens with a known shape, passwords in addresses, headers, assignments and options.
//!
//! This catches the usual forms, not every secret there is.

use std::sync::LazyLock;

use regex::Regex;

/// A pattern written here, which `every_rule_compiles` builds.
trait Static {
    fn expect_static(self) -> Regex;
}

impl Static for Result<Regex, regex::Error> {
    fn expect_static(self) -> Regex {
        // A pattern that does not build must not let secrets through in silence.
        match self {
            Ok(r) => r,
            Err(e) => panic!("a fixed pattern does not build: {e}"),
        }
    }
}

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
            r"\b(?:sk-[A-Za-z0-9_\-]{16,}|gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|glpat-[A-Za-z0-9_\-]{16,}|xox[abprs]-[A-Za-z0-9\-]{10,}|A[KS]IA[0-9A-Z]{16}|[sr]k_(?:live|test)_[A-Za-z0-9]{16,}|npm_[A-Za-z0-9]{30,}|AIza[0-9A-Za-z_\-]{30,}|eyJ[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]{8,})",
            "[hidden]",
        ),
        // The password in `scheme://user:password@host`, with a slash in it or without. Not
        // `host:8080/a@b`, where what stands before the slash is a port.
        (
            r"(?P<k>://[^/\s:@]*:)(?:[^/\s@]+|[^\s@/]*[^0-9\s@/][^\s@]*)@",
            "${k}[hidden]@",
        ),
        // Cookies, and `Authorization:` whatever the scheme is called.
        (
            r#"(?i)(?P<k>\b(?:set-)?cookie:[ \t]*)[^\r\n'"]+"#,
            "${k}[hidden]",
        ),
        (
            r#"(?i)(?P<k>\bauthorization["']?[ \t]*[:=][ \t]*["']?(?:(?:token|apikey|key)[ \t]+)?)[A-Za-z0-9._~+/=\-]{12,}"#,
            "${k}[hidden]",
        ),
        // Programs that take `user:password` or a password after an option.
        (
            r#"(?P<k>\bcurl\b[^\n|;&]*?[ \t](?:-u|--user)[ \t]*["']?[^:\s"']+:)[^\s"']+"#,
            "${k}[hidden]",
        ),
        (
            r"(?P<k>\bredis-cli\b[^\n|;&]*?[ \t]-a[ \t]+)\S+",
            "${k}[hidden]",
        ),
        (
            r"(?P<k>hooks\.slack\.com/services/)[A-Za-z0-9/_\-]{20,}",
            "${k}[hidden]",
        ),
        // A YAML block under a secret name, and the values of a Kubernetes Secret.
        (
            r"(?im)^(?P<k>[ \t]*[A-Za-z0-9_\-]*(?:password|secret|token|private[_\-]?key)[A-Za-z0-9_\-]*:[ \t]*[|>][-+0-9]*[ \t]*\r?\n)(?:[ \t]+\S.*(?:\r?\n|\z))+",
            "${k}  [hidden]\n",
        ),
        (
            r"(?m)^(?P<k>[ \t]*data:[ \t]*\r?\n)(?:[ \t]+[\w.\-]+:[ \t]*[A-Za-z0-9+/]{8,}={0,2}[ \t]*(?:\r?\n|\z))+",
            "${k}  [hidden]\n",
        ),
        // The same inside a string of a string: `\"password\":\"…\"`.
        (
            r#"(?i)(?P<k>(?:password|passwd|secret|token|api[_\-]?key)[A-Za-z0-9_\-]*\\"[ \t]*:[ \t]*\\")[^"\\\n]+"#,
            "${k}[hidden]",
        ),
        // `Authorization: Bearer …`.
        (
            r"(?i)(?P<k>\b(?:bearer|basic)\s+)[A-Za-z0-9._~+/=\-]{12,}",
            "${k}[hidden]",
        ),
        // `PASSWORD=…`, `"api_key": "…"`, `token: …`.
        (
            r#"(?i)(?P<k>[A-Za-z0-9_\-]*(?:password|passwd|passphrase|secret|token|api[_\-]?key|access[_\-]?key|private[_\-]?key)[A-Za-z0-9_\-]*["']?[ \t]*[=:][ \t]*(?:\\\r?\n[ \t]*)?)(?:"[^"\n]*"|'[^'\n]*'|[^\s"',;]+)"#,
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

static AWS_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bA[KS]IA[0-9A-Z]{16}\b").expect_static());
static FORTY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)(?P<a>^|[^A-Za-z0-9/+=])(?P<s>[A-Za-z0-9/+]{40})(?P<z>$|[^A-Za-z0-9/+=])")
        .expect_static()
});

/// `max_tokens=`, `secret_name:`, `password_file=`: a setting about a secret, not one.
fn only_sounds_secret(before: &str) -> bool {
    let name = before
        .trim_end_matches(|c: char| !c.is_ascii_alphanumeric())
        .to_ascii_lowercase();
    [
        "_count", "_name", "_file", "_path", "_limit", "_ttl", "_type", "-name", "-file",
    ]
    .iter()
    .any(|end| name.ends_with(end))
        || ["max_tokens", "num_tokens", "total_tokens", "max-tokens"]
            .iter()
            .any(|word| name.ends_with(word))
}

/// `text` with its secrets replaced by `[hidden]`.
pub fn redact(text: &str) -> String {
    let mut out = text.to_string();
    // An AWS secret has no shape of its own, but it comes with its key id: where one stands,
    // any forty letters and digits of the kind are taken for the secret.
    if AWS_ID.is_match(&out) {
        out = FORTY
            .replace_all(&out, |found: &regex::Captures<'_>| {
                let s = &found["s"];
                let mixed = s.bytes().any(|b| b.is_ascii_uppercase())
                    && s.bytes().any(|b| b.is_ascii_lowercase())
                    && s.bytes().any(|b| b.is_ascii_digit());
                let put = if mixed { HIDDEN } else { s };
                format!("{}{put}{}", &found["a"], &found["z"])
            })
            .into_owned();
    }
    for (find, put) in RULES.iter() {
        if find.is_match(&out) {
            out = find
                .replace_all(&out, |found: &regex::Captures<'_>| {
                    let whole = found.get(0).map_or("", |m| m.as_str());
                    if found
                        .name("k")
                        .is_some_and(|k| only_sounds_secret(k.as_str()))
                    {
                        return whole.to_string();
                    }
                    let mut new = String::new();
                    found.expand(put, &mut new);
                    new
                })
                .into_owned();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_rule_compiles() {
        assert_eq!(RULES.len(), 19);
        assert!(AWS_ID.is_match("AKIAIOSFODNN7EXAMPLE"));
        assert!(FORTY.is_match(&"a".repeat(40)));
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
    fn other_usual_forms_are_hidden_and_settings_about_secrets_are_not() {
        let s = "Zz9".repeat(12);
        for text in [
            "ASIAIOSFODNN7EXAMPLE".to_string(),
            format!("Cookie: session={s}"),
            format!("Set-Cookie: sid={s}; Path=/"),
            format!("Authorization: token {s}"),
            format!("curl -u admin:{s} https://x"),
            format!("redis-cli -a {s} ping"),
            format!("sk_live_{s}"),
            format!("npm_{s}"),
            format!("https://hooks.slack.com/services/T000/B000/{s}"),
            format!("password: |\n  {s}\n"),
            format!("{{\\\"password\\\":\\\"{s}\\\"}}"),
            format!("data:\n  db: {s}"),
            format!("postgres://u:ab/{s}@db/x"),
            format!("PASSWORD=\\\n{s}"),
        ] {
            let out = redact(&text);
            let secret = if text.contains(&s) {
                s.as_str()
            } else {
                text.as_str()
            };
            assert!(!out.contains(secret), "{text:?} -> {out:?}");
        }
        for text in [
            "token_count: 512",
            "max_tokens=4096",
            "secret_name: db-credentials",
            "password_file=/run/secrets/x",
            "open http://host:8080/users/a@b",
        ] {
            assert_eq!(redact(text), text);
        }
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

    #[test]
    fn a_bare_aws_secret_beside_its_key_id_is_hidden() {
        let secret = ["wJalrXUtnFEMI/K7MDENG", "bPxRfiCYEXAMPLEKEY"].join("/");
        let hash = "0123456789abcdef0123456789abcdef01234567";
        let out = redact(&format!("AKIAIOSFODNN7EXAMPLE,{secret}\ncommit {hash}\n"));
        assert!(!out.contains(&secret), "{out}");
        assert!(out.contains(hash), "{out}");
        assert_eq!(redact(&secret), secret);
    }
}
