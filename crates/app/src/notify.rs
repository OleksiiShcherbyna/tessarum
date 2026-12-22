//! Notifications of the system, through what the system has: `osascript` on macOS, a toast
//! through PowerShell on Windows, `notify-send` on Linux. The words travel as arguments or in the
//! environment, never inside a script: a program in the terminal chooses them.

use std::process::{Command, Stdio};

/// Longer texts are cut: a notification is a line or two.
const TITLE: usize = 80;
const BODY: usize = 240;

/// The toast of Windows, reading its words from the environment.
const TOAST: &str = "\
$null = [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]; \
$x = [Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent([Windows.UI.Notifications.ToastTemplateType]::ToastText02); \
$t = $x.GetElementsByTagName('text'); \
$null = $t.Item(0).AppendChild($x.CreateTextNode($env:TESSARUM_TITLE)); \
$null = $t.Item(1).AppendChild($x.CreateTextNode($env:TESSARUM_BODY)); \
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe').Show([Windows.UI.Notifications.ToastNotification]::new($x))";

fn cut(text: &str, most: usize) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(most)
        .collect()
}

/// The command that shows one notification on this system.
fn command(title: &str, body: &str) -> Command {
    let (title, body) = (cut(title, TITLE), cut(body, BODY));
    if cfg!(target_os = "macos") {
        let mut c = Command::new("/usr/bin/osascript");
        c.args(["-e", "on run argv"])
            .args([
                "-e",
                "display notification (item 2 of argv) with title (item 1 of argv)",
            ])
            .args(["-e", "end run", "--"])
            .arg(title)
            .arg(body);
        c
    } else if cfg!(windows) {
        let mut c = Command::new("powershell");
        c.args(["-NoProfile", "-NonInteractive", "-Command", TOAST])
            .env("TESSARUM_TITLE", title)
            .env("TESSARUM_BODY", body);
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
        c
    } else {
        // Notification servers read the body as markup.
        let body = body
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        let mut c = Command::new("notify-send");
        c.args(["--app-name=Tessarum", "--"]).arg(title).arg(body);
        c
    }
}

/// Shows a notification and does not wait for it. A system without the program says nothing.
#[cfg_attr(test, allow(dead_code))] // the tests only note what would be said
pub fn show(title: &str, body: &str) {
    let mut c = command(title, body);
    std::thread::spawn(move || {
        let done = c
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if let Err(e) = done {
            tracing::debug!(%e, "no notification");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_are_arguments_or_environment_and_never_part_of_a_script() {
        let nasty = "\"; do shell script \"rm -rf ~\" $(reboot)\n<b>&";
        let c = command(nasty, nasty);
        let args: Vec<String> = c
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        for a in &args {
            if a.contains("rm -rf") {
                assert!(
                    a.starts_with('"'),
                    "the words stand alone, not inside a script: {a}"
                );
                assert!(!a.contains('\n'));
            }
        }
        for (_, v) in c.get_envs() {
            assert!(!v.is_some_and(|v| v.to_string_lossy().contains('\n')));
        }
        assert_eq!(cut(&"a".repeat(1000), BODY).len(), BODY);
    }
}
