# Changelog

## Unreleased

- Speed measurements (`term-core/tests/perf.rs`, run on demand) and a Speed section in the README with the first real numbers.
- SSH jump hosts: `jump = "[user@]host[:port]"` in an SSH profile connects through that server first (a tunnel inside the first connection; both host keys are checked and both logins are asked for). Tested end to end.
- The vault locks itself after 15 idle minutes (`[vault] autolock_minutes`, 0 turns it off) and wipes its secrets from memory.
- Terminal settings: cursor shape (`program`, `block`, `beam`, `underline`), blinking cursor, word separators for double click, trim pasted text, turn line breaks in a paste into spaces. All are on the Settings, Terminal page and in `[terminal]`.
- `tessarum --import config.yaml` brings profiles (local, SSH with keys and port forwards, serial) and shortcuts from another terminal's config. Saved passwords and its vault are never read; what was skipped is listed. Existing entries are kept.
- Plugins (`term-plugin`, M7 first step): WebAssembly programs in the `plugins` folder add commands. No rights by default: no files, network or processes; memory capped at 16 MB; runaway loops are stopped; a crash is an error message, not a crash of the app. `terminal.write` and `notify` work only when both the plugin's manifest asks for them and `[plugins.<id>] allow` grants them.
- Command palette (`Cmd+Shift+P`, `Ctrl+Shift+P`): every command, profile and plugin command in one searchable list.
- Vault in the window: Settings, Vault creates the vault (passphrase of at least 8 characters, asked twice), lists, adds and deletes entries, and locks it. A profile with `vault_password` or `vault_passphrase` asks to unlock the vault first, then connects without typing the password.
- Vault (`term-vault`, M6 first step): an encrypted file for passwords and key passphrases. Key from the passphrase with Argon2id (64 MiB, 3 passes), ChaCha20-Poly1305 with the header authenticated, fresh nonce on every save, file mode 0600, secrets wiped from memory, never printed. Damaged or tampered files are refused; a hostile header cannot demand huge memory. SSH takes a password or key passphrase from the vault without asking, and falls back to asking when it is refused.
- File panel for SSH panes (SFTP button in the connection strip): browse the server's folders, download to the Downloads folder (never overwriting: `a (1).txt`), drop files on the window to upload to the open folder, make folders, delete with a confirmation, with progress.
- SFTP library (`term-sftp`) over the SSH connection that is already open: list folders (folders first), upload, download (through a `.part` file, so a failed transfer leaves nothing under the final name), make folders, rename, delete, with progress counters. Tested against OpenSSH's own `sftp-server`. The panel in the window comes next.
- Serial ports (`term-serial`, M5 first step): profiles with `kind = "serial"` (`device`, `baud`, `data_bits`, `parity`, `stop_bits`, `flow`), shown with a connection strip like SSH. A port that goes away ends the session and offers Reconnect. Tested over a pseudo-terminal pair.
- SSH port forwarding: `forwards = ["8080:localhost:80"]` in an `ssh` profile opens a local port that leads to a host and port as seen from the server (`[bind:]listen:host:port`; loopback unless a bind address is given). Mistakes in the text are explained. Tested end to end through a test server.
- Connection panes: a strip above SSH panes with a status dot, `user@host:port` and, after a disconnect, a Reconnect button. A dropped connection no longer closes the pane.
- SSH (`term-ssh`, M4 first step): profiles with `kind = "ssh"` (`host`, `user`, `port`, `identity`, `agent`). Strict host keys: a new host shows its fingerprint and asks, a changed key is refused. Keys from the SSH agent and key files (with passphrase prompt), then password; everything is typed into the terminal, nothing is stored. Trusted hosts go to Tessarum's own `known_hosts`; `~/.ssh/known_hosts` is read but never written. Tested against an SSH server started inside the tests.
- Rename a tab (`Cmd+R`, `Ctrl+Shift+R`; an empty name restores the automatic one) and reopen the last closed tab (`Cmd+Shift+T`, `Ctrl+Shift+Z`), with its folder, profile, name, colour and pin.
- Icons: one consistent set (Font Awesome glyphs from the bundled symbols font) replaces emoji and text symbols in the tab strip, search bar and settings; a test keeps emoji out of the interface code.
- Settings page as a tab (gear button, `Cmd+,` / `Ctrl+Shift+,`): sidebar with Application, Appearance, Terminal, Window, Hotkeys, Profiles and Config file. Changes apply at once and are saved to `config.toml`; the raw editor checks the text before saving and shows errors inline.
- Look: macOS title bar merged with the tab strip (traffic lights inside, empty space drags the window), tab strip darker than the terminal, flat hover buttons, theme built from the colour scheme, bundled UI font (Source Sans 3) and a symbols font so Powerline and icon glyphs show instead of boxes; Menlo/Consolas as default terminal fonts.
- Search: whole-word and regular-expression modes next to case; an invalid pattern is reported instead of silently finding nothing.
- Zoom text (`Cmd/Ctrl` with `+`, `-`, `0`), clear screen (`Cmd+K`, `Ctrl+Shift+K`), middle click pastes.
- Tab bar redesign: equal-width tabs, number badge, close button on hover, accent bar for the selected tab, optional colour bar, activity mark for background output; right-click pins a tab, middle-click closes it. Panes that are not focused are dimmed.
- Settings loader: commented default `config.toml` on first run, user colour schemes (TOML, JSON, iTerm), last good settings kept after a bad edit, live reload when the file changes.
- Keyboard shortcuts can be changed in `[keys]` (`"split.columns" = "ctrl+shift+d"`, `"none"` turns one off).
- Window follows the settings: font, colour scheme per profile, minimum contrast, ligatures, copy on select, right-click paste, paste warnings, tab bar position (top, bottom, left, right).
- Profiles menu next to `+`; sessions remember which profile they came from.
- Project skeleton: workspace of crates, CI, manual macOS build (`cargo xtask mac`).
- M1 steps 1-2: `term-core` runs a program on a PTY, feeds `alacritty_terminal`, and hands out colour-resolved screen snapshots (alt-screen, bracketed paste, scrollback, resize). OSC 52 clipboard access is off; window titles are cleaned of control characters.
- Toolchain: Rust 1.100, edition 2024; GitHub Actions bumped to current majors.
- M1 steps 3-5: iced window with a canvas terminal widget (ligature-friendly text runs, cursor shapes, selection with word/line modes, scrollback, mouse reports, xterm key encoding) and paste-jacking protection (confirmation for control characters, multi-line text and early bracketed-paste end).
- CI: `Build GUI` workflow builds Windows, Linux, macOS on x86_64 and arm64.
- `cargo xtask install-mac`: pull, build, replace /Applications/Tessarum.app.
- M2 step 1: `workspace` in `term-ui`: tabs and nested split panes as tested pure data (split, close, neighbour focus, dividers and ratios, tab moves, TOML save/load with validation).
- M2: tabs and nested split panes in one window (drag dividers, drag tabs, keyboard shortcuts), scrollback search with highlights, session restore on start (layout and directories, saved with mode 0600 and checked when read).
- Architecture: `term-api` (core -> modules -> plugins): any connection is a `Transport`; shells are opened through a module registry, so SSH, serial and telnet will plug in the same way.
- M3 (config): settings schema with defaults and validation, errors that name file, line and column and say what is allowed; minimum-contrast helper (WCAG); six built-in color schemes and importers for Alacritty, Windows Terminal and iTerm2 files.
