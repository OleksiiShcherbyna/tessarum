//! The two plugins that work with command blocks: marks beside commands, and the name of the
//! command being read in a corner. Both are off until switched on, and both need the shell to
//! mark its commands.

use super::*;

/// The widest the name of a command in the corner gets.
const HEADER_WIDTH: f32 = 420.0;
/// Room over the right side of a pane for a mark and the words it says.
const MARK_ROOM: f32 = 220.0;

/// The command, when it is one to name: not a program that is a place to work in (`quiet`),
/// such as `ssh`, where everything printed for hours is "that command".
pub(super) fn worth_naming(command: &str, quiet: &str) -> bool {
    let words: Vec<&str> = command
        .split_whitespace()
        .skip_while(|w| {
            w.contains('=') || matches!(*w, "sudo" | "nohup" | "time" | "env" | "exec" | "command")
        })
        .collect();
    let Some(first) = words.first() else {
        return false;
    };
    let program = first.rsplit('/').next().unwrap_or(first);
    if quiet.split_whitespace().any(|q| q == program) {
        return false;
    }
    // A shell somewhere else reached through another tool.
    let remote = matches!(program, "gcloud" | "aws" | "az" | "vagrant" | "tsh")
        && words.iter().any(|w| matches!(*w, "ssh" | "start-session"));
    let inside = matches!(program, "docker" | "podman" | "kubectl" | "oc")
        && words
            .iter()
            .any(|w| matches!(*w, "exec" | "attach" | "run"))
        && words
            .iter()
            .any(|w| matches!(*w, "-it" | "-ti" | "-i" | "--stdin"));
    !remote && !inside
}

impl App {
    /// The marks of the commands in view, over the right side of the pane at `r`.
    pub(super) fn command_marks<'a>(
        &'a self,
        id: PaneId,
        p: &'a Pane,
        r: Rect,
        pad: f32,
    ) -> Option<Element<'a, Msg>> {
        let on = self.settings.config.features.command_marks;
        if !on || p.blocks.is_empty() || p.snapshot.modes.alt_screen {
            return None;
        }
        let scheme = self.settings.scheme_for(&p.profile);
        let width = r.w.min(MARK_ROOM);
        let marks = Canvas::new(Gutter {
            blocks: &p.blocks,
            row: self.metrics.height,
            edge: pad.max(14.0),
            successful: self.settings.config.command_marks.successful,
            label: crate::i18n::tr("Copy output"),
            ok: crate::tokens::OK,
            failed: crate::tokens::DANGER,
            paper: shifted(rgb(scheme.background), 0.12),
            ink: rgb(scheme.foreground),
        })
        .width(Length::Fixed(width))
        .height(Length::Fixed(r.h - 2.0 * pad));
        let marks: Element<'_, term_ui::Pressed> = marks.into();
        Some(
            pin(marks.map(move |m| Msg::CopyBlock(id, m.0)))
                .x(r.x + r.w - width)
                .y(r.y + pad)
                .into(),
        )
    }

    /// The name of the command being read, in the upper right corner. Only while the person has
    /// scrolled back, so that nothing covers the screen they work on.
    pub(super) fn command_header<'a>(
        &'a self,
        id: PaneId,
        p: &'a Pane,
        r: Rect,
        pad: f32,
    ) -> Option<Element<'a, Msg>> {
        let on = self.settings.config.features.command_header;
        if !on || p.snapshot.modes.alt_screen || p.snapshot.display_offset == 0 {
            return None;
        }
        let (index, command) = p.above.as_ref()?;
        if !worth_naming(command, &self.settings.config.command_header.quiet_for) {
            return None;
        }
        let size = self.metrics.font_size * 0.9;
        let room = (r.w - 2.0 * pad).min(HEADER_WIDTH);
        let most = ((room - 40.0) / (size * 0.62)).max(8.0) as usize;
        let mut words = visible(command);
        if words.chars().count() > most {
            words = words.chars().take(most - 1).chain(['…']).collect();
        }
        let chip = button(
            text(format!("↑ {words}"))
                .font(Font::MONOSPACE)
                .size(size)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .padding([3, 10])
        .style(crate::kit::secondary)
        .on_press(Msg::JumpToCommand(id, *index));
        Some(
            pin(container(chip)
                .width(Length::Fixed((r.w - 2.0 * pad).max(0.0)))
                .align_x(iced::alignment::Horizontal::Right))
            .x(r.x + pad)
            .y(r.y + pad / 2.0)
            .into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_one_works_in_are_not_named_as_commands() {
        let quiet = term_config::Config::default().command_header.quiet_for;
        for command in [
            "ssh quix@10.0.0.1",
            "sudo ssh host",
            "TERM=xterm /usr/bin/ssh host",
            "gcloud compute ssh vm-1",
            "aws ssm start-session --target i-1",
            "docker exec -it web sh",
            "kubectl exec -it pod -- bash",
            "tmux attach",
            "claude",
            "",
        ] {
            assert!(!worth_naming(command, &quiet), "{command:?}");
        }
        for command in [
            "du -sh /var",
            "journalctl -u nginx -f",
            "docker ps -a",
            "kubectl logs pod",
            "cat ssh.log",
            "sudo cargo build",
        ] {
            assert!(worth_naming(command, &quiet), "{command:?}");
        }
        // The list is the person's own.
        assert!(!worth_naming("du -sh", "du"));
        assert!(worth_naming("ssh host", ""));
    }
}
