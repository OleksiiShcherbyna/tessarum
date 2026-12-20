# Tabby → Tessarum: feature parity

Source: the Tabby README and plugin list (github.com/Eugeny/tabby). Everything Tabby does, Tessarum does too, in Rust and without Electron. Status: ✅ done, 🟡 partly, ⬜ planned. "Better" says where Tessarum should beat Tabby, measured by the benchmarks in [SPEC.md](SPEC.md).

## Terminal

| Tabby | Tessarum | Milestone | Status | Better |
|---|---|---|---|---|
| VT220 + extensions | `alacritty_terminal` emulator, xterm keys, mouse reports, alt-screen | M1 | ✅ (vttest pass ⬜) | Native GPU rendering, no Chromium |
| Fast-flowing output | Reader thread, coalesced redraws | M1 | 🟡 (benchmark ⬜) | Target: within 20% of Alacritty on `cat` of 100 MB |
| Full Unicode, double-width | Wide cells, spacer cells | M1 | ✅ | |
| Font ligatures | Shaped text runs (cosmic-text) | M1 | ✅ | |
| Bracketed paste, multiline paste warning | `paste_guard`: control chars, several lines, early end marker | M1 | ✅ | Also flags `ESC[201~` smuggling |
| Copy-on-select, right-click paste (PuTTY) | Options in config | M3 | ⬜ | |
| Scrollback, search | 100 000 lines; search | M1/M2 | 🟡 | Search over history without a DOM |
| Selection: word, line | Double and triple click | M1 | ✅ | |
| Progress detection (OSC 9;4) | Show progress in tab and dock | M2 | ⬜ | |
| Notification when a process ends | Native notification when a long command finishes in a background tab | M2 | ⬜ | |

## Tabs, panes, workspace

| Tabby | Tessarum | Milestone | Status |
|---|---|---|---|
| Tabs, on any side of the window | Tabs top/bottom/left/right | M2 | ⬜ |
| Multiple nested split panes | Pane tree | M2 | ⬜ |
| Remember tabs / restore | Session restore at start | M2 | ⬜ |
| Drag tabs | Reorder and move between windows | M2 | ⬜ |
| Fully configurable, multi-chord shortcuts | Keymap in TOML, chords | M2/M3 | ⬜ |
| Quake console with global hotkey | Dockable drop-down window | M8 | ⬜ |
| Workspace manager plugin | Saved workspaces (tabs + panes + profiles) | M3 | ⬜ |
| Tab title control plugin | Title rules (prefix, suffix, strip) | M3 | ⬜ |
| Quick commands plugin | Send a command to one or all tabs | M2 | ⬜ |
| Save output plugin | Record a session to a file | M3 | ⬜ |
| Highlight plugin | Keyword highlighting rules | M3 | ⬜ |
| Background image plugin | Background image, blur, opacity | M3 | ⬜ |
| Search in browser plugin | "Search selection" action, explicit only | M3 | ⬜ |

## Profiles, themes, config

| Tabby | Tessarum | Milestone | Status |
|---|---|---|---|
| Custom shell profiles | Profiles: shell, args, env, cwd, colors | M3 | ⬜ |
| Windows shells: PowerShell, PS Core, WSL, Git-Bash, Cygwin, MSYS2, Cmder, CMD | Auto-detected profiles | M3 | ⬜ |
| Themes and color schemes; install from Settings | Light/dark, import iTerm2/Alacritty/Windows Terminal schemes; bundled hype, relaxed, gruvbox, catppuccin, noctis, altair | M3 | ⬜ |
| Settings UI | Settings screen over a validated TOML file | M3 | ⬜ |
| Portable mode | `data` folder next to the executable | M3 | ⬜ |
| Config sync (Gist, Gitee) | Encrypted sync: private Gist, Gitea, WebDAV, folder | M8 | ⬜ |

## SSH and friends

| Tabby | Tessarum | Milestone | Status | Better |
|---|---|---|---|---|
| SSH2 client + connection manager | `russh`, connection manager | M4 | ⬜ | Pure Rust, no OpenSSL; strict known_hosts |
| Keys, agent, Pageant, Windows OpenSSH agent | Agent on Unix socket, Windows named pipe, Pageant | M4 | ⬜ | |
| Agent forwarding | Opt-in per host | M4 | ⬜ | |
| Jump hosts | Automatic chain | M4 | ⬜ | |
| Port forwarding (local, remote, dynamic) | Rules per connection | M4 | ⬜ | |
| X11 forwarding | Opt-in | M4 | ⬜ | |
| Login scripts | Expect-style steps | M4 | ⬜ | |
| `ssh-keymap`: keys by name | Key references in vault | M6 | ⬜ | Never synced |
| Telnet | `term-telnet` crate or part of `term-ssh` | M4 | ⬜ | |
| Zmodem file transfer | Receive/send inside SSH and serial | M5 | ⬜ | |
| SFTP tab from an SSH connection | File panel beside the terminal, drag and drop, resume | M5 | ⬜ | Native panel, not a web app |
| Keepalive, reconnect | Automatic | M4 | ⬜ | |

## Serial

| Tabby | Tessarum | Milestone | Status |
|---|---|---|---|
| Saved connections | Profiles | M5 | ⬜ |
| Readline input | Line editing before send | M5 | ⬜ |
| Hex input and hexdump output | Hex view | M5 | ⬜ |
| Newline conversion | CR/LF/CRLF per direction | M5 | ⬜ |
| Auto-reconnect | On device re-plug | M5 | ⬜ |
| Timestamps (serial-timestamp) | Per-line timestamps | M5 | ⬜ |

## Vault

| Tabby | Tessarum | Milestone | Status | Better |
|---|---|---|---|---|
| Encrypted container for SSH secrets and config | `term-vault`: age or ChaCha20-Poly1305, master password + OS keyring | M6 | ⬜ | Zeroized memory, auto-lock, 0600 files, encrypted export |

## Plugins and integrations

| Tabby | Tessarum | Milestone | Status | Better |
|---|---|---|---|---|
| JavaScript plugins (full access) | WASM plugins, no rights by default, user grants | M7 | ⬜ | Sandboxed |
| Docker plugin | Connect to containers | M7 | ⬜ | |
| MCP server plugin | MCP server for AI assistants, off by default, scoped | M7 | ⬜ | |
| cctabs: named tabs for Claude Code / Codex | Named agent tabs, open/read/prompt/restore | M7 | ⬜ | |
| Web auth handler (Warpgate) | In-app auth popup, explicit | M7 | ⬜ | |

## Platforms and delivery

| Tabby | Tessarum | Milestone | Status |
|---|---|---|---|
| Windows, macOS, Linux | Same, x86_64 and arm64 | M1 | ✅ builds (`Build GUI`) |
| GitHub Releases, apt, rpm, nightly | Releases, apt/rpm repos, nightly workflow, dmg/msi/AppImage/deb | M8 | ⬜ |
| Auto-update | Signed updates | M8 | ⬜ |
| Web app (tabby.sh/app, tabby-web) | **Not a goal**: the project is native, no WebView or browser build | n/a | n/a |

## Not copied on purpose
- Full-trust JavaScript plugins: replaced by sandboxed WASM.
- Electron/Node.js and a web build.
