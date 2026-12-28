//! Two windows that only tell: what the last error means, and a report about this copy of the
//! program with nothing private in it. Neither runs anything or sends anything by itself.

use std::sync::LazyLock;

use crate::press::button;
use iced::widget::{column, container, row, text};
use iced::{Background, Element, Fill, Task, clipboard};
use regex::Regex;
use term_config::diagnose::{Diagnosis, diagnose};

use super::*;

/// The window that is open.
pub(super) enum Insight {
    Why(Diagnosis),
    Report {
        text: String,
        /// Where it was saved, or why not.
        saved: Option<Result<String, String>>,
    },
}

#[derive(Debug, Clone)]
pub(super) enum Msg4 {
    LocalNetwork,
    Close,
    /// A check is put at the prompt, without Enter.
    Type(String),
    Copy(String),
    /// The error goes to the assistant's box, for the person to send.
    Ask,
    Save,
}

/// Addresses with a user, and numeric ones.
static ADDRESS: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"\b[\w.\-]+@[\w.\-]+|\b(?:\d{1,3}\.){3}\d{1,3}\b|\b(?:[0-9a-fA-F]{1,4}:){4,7}[0-9a-fA-F]{1,4}\b",
    )
    .ok()
});

/// `text` with secrets, the home folder, addresses and the given names taken out.
fn sanitize(text: &str, home: Option<&str>, names: &[String]) -> String {
    let mut out = crate::redact::redact(text);
    if let Some(home) = home.filter(|h| h.len() > 1) {
        out = out.replace(home, "~");
    }
    // The longer first: one name may be a part of another.
    let mut names: Vec<&String> = names.iter().filter(|n| n.len() > 2).collect();
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    for name in names {
        out = out.replace(name.as_str(), "[server]");
    }
    match ADDRESS.as_ref() {
        Some(address) => address.replace_all(&out, "[address]").into_owned(),
        // Better nothing than an address let through.
        None => String::new(),
    }
}

/// The lines among the last of the screen that say a machine near by cannot be reached.
pub(super) fn no_route(snap: &term_core::Snapshot) -> Vec<String> {
    const SIGN: &str = "no route to host";
    if snap.modes.alt_screen {
        return Vec::new();
    }
    let row = |r: usize| &snap.cells[r * snap.cols..(r + 1) * snap.cols];
    let used = |r: &usize| row(*r).iter().any(|c| !matches!(c.ch, ' ' | '\0'));
    let Some(last) = (0..snap.rows).rev().find(used) else {
        return Vec::new();
    };
    // Rows are put together without a break: a narrow pane folds the line anywhere.
    let first = last.saturating_sub(8);
    let text: String = (first..=last)
        .flat_map(row)
        .map(|c| if c.ch.is_ascii_graphic() { c.ch } else { ' ' })
        .collect();
    let lower = text.to_ascii_lowercase();
    lower
        .match_indices(SIGN)
        .filter_map(|(at, _)| {
            let line = text[at.saturating_sub(120)..at + SIGN.len()].trim();
            let line = line.rsplit("  ").next().unwrap_or(line).to_string();
            let far = line
                .split(|c: char| !c.is_ascii_digit() && c != '.')
                .filter_map(|w| w.trim_matches('.').parse::<std::net::Ipv4Addr>().ok())
                .any(|ip| !ip.is_private() && !ip.is_link_local());
            (!far).then_some(line)
        })
        .collect()
}

/// The page of the system's settings that lets an app into the local network.
const LOCAL_NETWORK: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_LocalNetwork";

impl App {
    /// Says what the last known error on the screen of the pane in front means.
    pub(super) fn explain_screen(&mut self) {
        let found = self
            .workspace
            .active_pane()
            .and_then(|id| self.screen_text(id))
            .and_then(|t| diagnose(&t));
        self.palette = None;
        match found {
            Some(d) => self.insight = Some(Insight::Why(d)),
            None => {
                self.notice = Some(crate::i18n::tr("No known error is on the screen.").to_string());
            }
        }
    }

    /// Whether the pane holds an error that can be explained.
    pub(super) fn explainable(&self, pane: PaneId) -> bool {
        self.screen_text(pane)
            .is_some_and(|t| diagnose(&t).is_some())
    }

    pub(super) fn explain_pane(&mut self, pane: PaneId) {
        if let Some(d) = self.screen_text(pane).and_then(|t| diagnose(&t)) {
            self.insight = Some(Insight::Why(d));
        }
    }

    /// The report about this copy of the program.
    pub(super) fn open_report(&mut self) {
        self.palette = None;
        self.insight = Some(Insight::Report {
            text: self.report(),
            saved: None,
        });
    }

    fn report(&self) -> String {
        use std::fmt::Write as _;
        let config = &self.settings.config;
        let mut out = String::new();
        let _ = writeln!(
            out,
            "Tessarum {} ({})",
            env!("CARGO_PKG_VERSION"),
            option_env!("TESSARUM_COMMIT").unwrap_or("unknown commit")
        );
        let _ = writeln!(
            out,
            "system: {} {}",
            std::env::consts::OS,
            std::env::consts::ARCH
        );
        let _ = writeln!(
            out,
            "window: {:.0} x {:.0}, {} panes",
            self.window.width,
            self.window.height,
            self.panes.len()
        );
        // Only what is switched on or off, never a value someone typed.
        if let Ok(serde_json::Value::Object(features)) = serde_json::to_value(&config.features) {
            let on: Vec<&str> = features
                .iter()
                .filter(|(_, v)| v.as_bool() == Some(true))
                .map(|(k, _)| k.as_str())
                .collect();
            let _ = writeln!(out, "switched on: {}", on.join(", "));
        }
        let mut kinds: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
        for p in config.profiles.values() {
            *kinds.entry(p.kind.as_str()).or_default() += 1;
        }
        let kinds: Vec<String> = kinds.iter().map(|(k, n)| format!("{k} {n}")).collect();
        let _ = writeln!(out, "profiles: {}", kinds.join(", "));
        let mut names: Vec<String> = config.profiles.keys().cloned().collect();
        names.extend(config.profiles.values().filter_map(|p| p.host.clone()));
        names.extend(config.profiles.values().filter_map(|p| p.user.clone()));
        for (name, p) in &self.settings.ssh_hosts {
            names.push(
                name.trim_end_matches(term_config::SSH_CONFIG_SUFFIX)
                    .to_string(),
            );
            names.extend(p.host.clone());
            names.extend(p.user.clone());
        }
        let problems: Vec<&String> = self.problems.iter().chain(&self.notice).collect();
        let _ = writeln!(out, "\nrecent problems: {}", problems.len());
        let home = dirs::home_dir().map(|h| h.display().to_string());
        for p in problems {
            let _ = writeln!(out, "- {}", sanitize(p, home.as_deref(), &names));
        }
        out
    }

    pub(super) fn on_insight(&mut self, m: Msg4) -> Task<Msg> {
        match m {
            Msg4::Close => self.insight = None,
            Msg4::LocalNetwork => open_url(LOCAL_NETWORK),
            Msg4::Copy(t) => return clipboard::write(t),
            Msg4::Type(command) => {
                self.insight = None;
                if let Some(pane) = self.workspace.active_pane() {
                    return self.update_inner(Msg::AiType(pane, command));
                }
            }
            Msg4::Ask => {
                if let Some(Insight::Why(d)) = self.insight.take() {
                    let line = d.line.clone();
                    let open = if self.chat.open {
                        Task::none()
                    } else {
                        self.toggle_chat()
                    };
                    if self.chat.open {
                        return Task::batch([
                            open,
                            self.on_chat(crate::chat::Msg::Attached(Some(line))),
                        ]);
                    }
                }
            }
            Msg4::Save => {
                if let Some(Insight::Report { text, saved }) = self.insight.as_mut() {
                    *saved = Some(
                        dirs::download_dir()
                            .ok_or_else(|| "no Downloads folder".to_string())
                            .and_then(|dir| {
                                let file = dir.join("tessarum-report.txt");
                                std::fs::write(&file, text.as_bytes())
                                    .map(|()| file.display().to_string())
                                    .map_err(|e| e.to_string())
                            }),
                    );
                }
            }
        }
        Task::none()
    }

    pub(super) fn insight_box<'a>(&'a self, open: &'a Insight) -> Element<'a, Msg> {
        let send = Msg::Insight;
        let tr = crate::i18n::tr;
        let plain = |label: &'static str, m: Msg4| {
            button(text(tr(label)).size(13))
                .padding([4, 10])
                .style(crate::kit::secondary)
                .on_press(send(m))
        };
        let mono = self.font;
        let (title, body): (&str, Element<'a, Msg>) = match open {
            Insight::Why(d) => {
                let mut all = column![
                    text(tr(d.what)).size(15),
                    container(text(d.line.clone()).size(12).font(mono))
                        .padding(8)
                        .width(Fill)
                        .style(crate::kit::card),
                    text(tr("Likely causes")).size(12).style(crate::kit::muted),
                ]
                .spacing(8);
                for cause in d.causes {
                    all = all.push(text(format!("\u{2022} {}", tr(cause))).size(13));
                }
                if !d.checks.is_empty() {
                    all = all.push(
                        text(tr("Make sure (these only look; Enter is yours to press)"))
                            .size(12)
                            .style(crate::kit::muted),
                    );
                }
                // At a prompt that is there: a closed connection has none.
                let typing = self
                    .workspace
                    .active_pane()
                    .and_then(|id| self.panes.get(&id))
                    .is_some_and(|p| !p.ended);
                for check in &d.checks {
                    all = all.push(
                        row![
                            text(check.clone()).size(12).font(mono).width(Fill),
                            typing.then(|| plain("Type", Msg4::Type(check.clone()))),
                            plain("Copy", Msg4::Copy(check.clone())),
                        ]
                        .spacing(6)
                        .align_y(iced::Center),
                    );
                }
                let mut more = row![].spacing(8);
                if cfg!(target_os = "macos") && d.what == term_config::diagnose::NO_ROUTE {
                    more = more.push(plain("Local network settings", Msg4::LocalNetwork));
                }
                if self.settings.config.features.chat {
                    more = more.push(plain("Ask the assistant", Msg4::Ask));
                }
                all = all.push(more);
                ("What went wrong", all.into())
            }
            Insight::Report {
                text: report,
                saved,
            } => {
                let mut all = column![
                    text(tr(
                        "This is the whole report. Nothing is sent anywhere: read it, then copy or save it."
                    ))
                    .size(12)
                    .style(crate::kit::muted),
                    container(crate::tokens::vscroll(
                        text(report.clone()).size(12).font(mono)
                    ))
                    .max_height((self.window.height - 260.0).max(80.0))
                    .padding(8)
                    .width(Fill)
                    .style(crate::kit::card),
                    row![
                        plain("Copy", Msg4::Copy(report.clone())),
                        plain("Save to Downloads", Msg4::Save),
                    ]
                    .spacing(8),
                ]
                .spacing(8);
                match saved {
                    Some(Ok(path)) => {
                        all = all.push(
                            text(crate::i18n::trf("Saved: {}", &[path]))
                                .size(12)
                                .style(crate::kit::success_text),
                        );
                    }
                    Some(Err(why)) => {
                        all = all.push(text(why.clone()).size(12).style(crate::kit::danger_text));
                    }
                    None => {}
                }
                ("Diagnostics report", all.into())
            }
        };
        let panel = container(
            column![
                text(tr(title)).size(16),
                crate::tokens::vscroll(body).height(iced::Length::Shrink),
                row![container(text("")).width(Fill), plain("Close", Msg4::Close)],
            ]
            .spacing(12),
        )
        .padding(16)
        .max_width(640)
        .max_height((self.window.height - 40.0).max(160.0))
        .style(crate::tokens::raised);
        container(iced::widget::opaque(panel))
            .width(Fill)
            .height(Fill)
            .center_x(Fill)
            .center_y(Fill)
            .padding(12)
            .style(|theme| container::Style {
                background: Some(Background::Color(crate::tokens::backdrop(theme))),
                ..container::Style::default()
            })
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::sanitize;

    #[test]
    fn a_report_keeps_no_secret_home_name_or_address() {
        let out = sanitize(
            "cannot reach web-prod (10.1.2.3) as ann@db.local, key /Users/ann/.ssh/id, \
             password=hunter2222",
            Some("/Users/ann"),
            &["web-prod".to_string()],
        );
        for secret in [
            "web-prod",
            "10.1.2.3",
            "ann@db.local",
            "/Users/ann",
            "hunter2222",
        ] {
            assert!(!out.contains(secret), "{secret} left in: {out}");
        }
        assert!(out.contains("~/.ssh/id"));
    }
}
