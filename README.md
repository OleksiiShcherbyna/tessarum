# Tessarum

A fast, safe, good-looking terminal written in Rust. Tabs, panes, profiles, SSH, SFTP, serial, an encrypted vault, themes and WASM plugins, with no Electron, no Node.js and no WebView.

**Status: M1 done, M2 and M3 (settings) in progress.** `term-core` (PTY, emulator, snapshots) and the iced window with input, selection, scrollback and paste protection are in; vttest/vim/htop/tmux checks on a real screen are still to do. Targets: cold start < 150 ms, < 80 MB with one tab, input latency < 16 ms, `cat` of a large file within 20% of the fastest terminals.

## Build

```sh
cargo build --release          # target/release/tessarum
cargo test --workspace
```

### macOS app (by hand)

On a Mac with Rust and the Xcode command line tools:

```sh
cargo xtask mac                # dist/Tessarum.app and dist/Tessarum-<version>-macos-<arch>.dmg
```

The window targets Windows, Linux and macOS on x86_64 and arm64: GitHub → Actions → **Build GUI** builds all six.

Update and install in one line (clone into `~/Downloads/tessarum` once):

```sh
cd ~/Downloads/tessarum && git pull && cargo xtask install-mac
```

It pulls, builds, quits the running Tessarum, replaces `/Applications/Tessarum.app` and opens it.

Without a Mac: GitHub → Actions → **macOS app** → Run workflow; the `.dmg` appears under the run's Artifacts. The app is ad-hoc signed, so on first start use right click → Open.

## Shortcuts

| | macOS | Linux / Windows |
|---|---|---|
| New tab / close pane | Cmd+T / Cmd+W | Ctrl+Shift+T / Ctrl+Shift+W |
| Split side by side / stacked | Cmd+D / Cmd+Shift+D | Ctrl+Shift+D / Ctrl+Shift+E |
| Next / previous tab | Ctrl+Tab, Cmd+Shift+] / [ | Ctrl+Tab, Ctrl+Shift+Tab |
| Tab 1..9 | Cmd+1..9 | Alt+1..9 |
| Move focus between panes | Cmd+Alt+arrows | Ctrl+Shift+Alt+arrows |
| Move tab | Cmd+Shift+Left/Right | Ctrl+Shift+PageUp/PageDown |
| Find in scrollback | Cmd+F | Ctrl+Shift+F |
| Copy / paste | Cmd+C / Cmd+V | Ctrl+Shift+C / Ctrl+Shift+V |
| Scroll history | Shift+PageUp/PageDown | same |

Tabs and panes are restored on start; run `tessarum --fresh` to ignore the saved session.

## Layout

Core, modules, plugins on one API (`term-api`): `term-core` (sessions, emulator, local shell) · `term-ui` (widget, keymap, panes) · `term-config` (private files) · `term-api` (transport and module interfaces) · modules to come: `term-ssh`, `term-serial`, `term-sftp`, `term-vault` · `term-plugin` (WASM) · `app`. Dependencies point down only.

## License

MIT

## Settings

On first run Tessarum writes a commented `config.toml` (in the user config folder under `tessarum/`, mode 0600). Edit it while the app runs: changes apply at once, and a broken edit keeps the last good settings and shows the problem with file, line and column. Your own colour schemes go into the `schemes/` folder next to it (`.toml`, Windows Terminal `.json`, iTerm `.itermcolors`). Shortcuts are changed in `[keys]`.

The Settings tab has pages for the look (colour schemes with a system, dark or light mode, a search and a sample of each), the terminal, the window, hotkeys, profiles (default profile, new and edit forms, hosts from `~/.ssh/config`), the vault, plugins, SSH and the raw file. Highlight rules (`[[highlight]]`: a regular expression, a colour, bold) recolour matching text on screen without touching the text. The button next to `+` opens a profile picker: type to filter, or type `[user@]host[:port]` and press Enter to connect over SSH. Quick commands (`[[quick_commands]]`: a name, a one-line command, Enter or not) are sent to a session from the lightbulb button in the pane bar; profiles can be grouped and coloured. Commands from the palette (and bindable in `[keys]`): maximize a pane, type into all panes of a tab, full screen (F11), save the scrollback to a file. The Workspaces page saves and brings back a set of tabs and splits.

## SSH

Add a profile to `config.toml` and pick it from the dropdown menu next to `+`:

```toml
[profiles.work]
kind = "ssh"
host = "server.example.com"
user = "ann"
identity = ["~/.ssh/id_ed25519"]
forwards = ["8080:localhost:80"]   # local port 8080 reaches port 80 on the server
jump = "ann@gateway.example.com"   # optional: go through this server first
```

`tessarum --gallery` opens a page with every interface component, for looking at colours and shapes side by side.

Editors can validate and complete `config.toml` with `schema/tessarum.schema.json`.

Hosts in your `~/.ssh/config` are offered too, as `name (.ssh/config)`.

The first connection shows the server's fingerprint and asks; a changed key is refused. Passwords and passphrases are typed into the terminal and never stored. The SFTP button above an SSH pane opens a file panel: browse, download, drop files to upload, make folders, delete. A Ports panel is next. The vault locks itself after 15 idle minutes (`[vault] autolock_minutes`).

## Telnet

For routers and old equipment. Everything, passwords included, travels unencrypted.

```toml
[profiles.switch]
kind = "telnet"
host = "192.168.1.2"
port = 23            # default
```

## Vault

Settings, Vault creates an encrypted file (`vault.bin` next to the config, mode 0600) for passwords and key passphrases. The key comes from your passphrase with Argon2id; the data is sealed with ChaCha20-Poly1305. There is no recovery if the passphrase is lost. Optionally the passphrase is kept in the system keychain (`use_keychain = true` under `[vault]`); then anyone who can use your account can open the vault. Refer to an entry from a profile:

```toml
[profiles.work]
kind = "ssh"
host = "server.example.com"
vault_password = "work"      # entry name; the password never appears in this file
```

## Serial ports

```toml
[profiles.board]
kind = "serial"
device = "/dev/ttyUSB0"   # COM3 on Windows, /dev/cu.usbserial-... on macOS
baud = 115200             # also: data_bits, parity, stop_bits, flow
```

## AI agents

Command line agents (Claude Code, Codex, Gemini CLI, opencode, Aider, Goose, Qwen Code, Amp, Cursor Agent, Copilot CLI) show up by themselves when their program is on `PATH`: in the profile picker under "AI agents" and in the command palette as "Agent: name". An agent opens in the folder of the current pane, in a tab named and coloured after it. Select text in any pane, then run "Send selection to <agent>" from the palette to paste it into that agent (no Enter, so you can add your question).

```toml
[agents.claude]            # change a built-in agent
args = ["--resume"]

[agents.mine]              # add your own
program = "my-agent"
name = "My agent"
color = "#6e40c9"

[agents.codex]
enabled = false            # hide one
```

Agents run as ordinary programs with your account's rights; Tessarum adds no network access and stores no keys. Keep API keys in your shell environment.

## Command palette and plugins

`Cmd+Shift+P` (`Ctrl+Shift+P`) lists every command, profile and plugin command; type a few letters to narrow it.

A plugin is a folder in the `plugins` directory (next to `config.toml`) with `plugin.toml` and a WebAssembly file:

```toml
id = "my-plugin"
name = "My plugin"
version = "0.1.0"
permissions = ["notify"]     # what it asks for; nothing works until you grant it
```

```toml
# config.toml
[plugins.my-plugin]
allow = ["notify"]           # terminal.write lets it type into the terminal
```

Plugins run in a sandbox: no files, network or processes, 16 MB of memory, and a limit on work per call. The interface (exports `memory`, `alloc`, `init`, `on_command`; imports `register_command`, `log`, `send_text`, `notify` from the module `tessarum`) is described in `crates/term-plugin/src/lib.rs`.

## Moving from another terminal

`tessarum --import path/to/config.yaml` adds its profiles and shortcuts to your config. Passwords are not copied: put them in the vault (Settings, Vault) and refer to them with `vault_password`.

## Speed

Measured on the emulator and shell side only (no window), release build, Linux:
`cargo test --release -p term-core --test perf -- --ignored --nocapture`.

| What | Result |
|---|---|
| 100 MB of text through the emulator (`yes \| head -c 100000000`) | 3.0 s |
| Key press to the echoed character on the screen model | 0.5 ms average, 3.2 ms worst |
| One fresh session | 0.7 MB more than nothing |
| 100,000 lines of scrollback, 120 columns, full | about 280 MB |

Not measured yet: start to the first frame, window memory, drawing speed, and a comparison with other terminals. A full 100,000 line history is memory hungry; lower `scrollback` in Settings to trade history for memory.

## Releases

On Linux, `cargo xtask deb` writes `dist/tessarum_<version>_<arch>.deb`. The `Release` workflow builds Windows, Linux and macOS (x86_64 and arm64), runs the tests on each, and publishes the files with checksums as a GitHub release. Run it from the Actions tab with a version, or push a tag such as `v0.1.0`. Versions below 1.0 are marked as pre-releases.

## Credits

Bundled fonts: Source Sans 3 (SIL OFL 1.1, Adobe) and Symbols Nerd Font Mono (Nerd Fonts project). See `crates/app/assets/fonts/NOTICE.txt`.
