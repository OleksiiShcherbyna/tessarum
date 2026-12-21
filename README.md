<p align="center">
  <img src="packaging/icon/icon-128.png" width="96" alt="Tessarum">
</p>

<h1 align="center">Tessarum</h1>

<p align="center">
  A fast, safe, good-looking terminal written in Rust.<br>
  Tabs, panes, SSH, SFTP, serial, an encrypted vault, AI agents, themes and WASM plugins.<br>
  No Electron, no Node.js, no WebView.
</p>

<p align="center">
  <a href="https://github.com/OleksiiShcherbyna/tessarum/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/OleksiiShcherbyna/tessarum/actions/workflows/ci.yml/badge.svg"></a>
  <img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-blue">
  <img alt="Windows, Linux, macOS" src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20%7C%20macOS-lightgrey">
  <img alt="Rust 2024" src="https://img.shields.io/badge/rust-2024-orange">
</p>

<p align="center">
  <img src="assets/readme/window.png" width="860" alt="The Tessarum window: tabs and two panes">
</p>

<p align="center">
  <a href="https://github.com/OleksiiShcherbyna/tessarum/releases/latest"><b>Download</b></a> ·
  <a href="#why-tessarum">Why Tessarum</a> ·
  <a href="#quick-start">Build</a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>

## Download

Every release has a build for each system, with a `SHA256SUMS.txt` to check them.

| System | File |
|---|---|
| **Windows** (x86_64) | `Tessarum-<version>-windows-x86_64.zip` |
| **Linux** (x86_64) | `Tessarum-<version>-linux-x86_64.tar.gz` or `tessarum_<version>_amd64.deb` |
| **macOS** (Apple silicon) | `Tessarum-<version>-macos-arm64.dmg` (not notarized: first start, right click, Open) |

All versions are on the [Releases page](https://github.com/OleksiiShcherbyna/tessarum/releases); what changed in each is in the [changelog](CHANGELOG.md).

> **Status: early (0.1.x).** The terminal, tabs and panes, SSH, SFTP, telnet, serial, the vault, themes and plugins work. It is built and tested on Linux, Windows and macOS in CI, and the window is checked by hand on a Mac. Targets: cold start under 150 ms, under 80 MB with one tab, input latency under 16 ms.

## Why Tessarum

- **Light and fast.** One native program with a GPU window and a terminal engine in Rust. No Electron, no Node.js, no embedded browser: it starts quickly and keeps memory low.
- **Your connections, organised.** Groups of servers with SSH, telnet and serial connections inside them, a sidebar that slides in from the edge, a profile picker where you can also just type `user@host`, and your OpenSSH hosts picked up by themselves.
- **Work that survives a bad network.** Every SSH tab can run inside tmux or screen on the server and reconnect on its own, so a long task keeps going when the Wi-Fi drops.
- **SSH with everything in reach.** Jump hosts, local, remote and dynamic (SOCKS) port forwarding from a small window, a file panel with downloads, uploads of files and whole folders, and a progress card while they move.
- **AI where you work.** Coding agents open in one click in the folder you are in, on your machine or on a server, with your key never leaving your computer. Ask AI turns a few words into a command typed at your prompt, or answers a question, with Anthropic, OpenAI or OpenRouter (which has free models).
- **Secure by default.** An encrypted vault, paste guard, program clipboard writes off, host key checks, plugins in a sandbox, and no `unsafe` code in the application.
- **Yours to shape.** 40+ colour schemes, light and dark that follow the system, every surface and menu coloured from the scheme, transparency and blur, thin line icons, smooth animations, English, Russian and Ukrainian, and shortcuts you record by pressing them.
- **Plain files.** One commented `config.toml` with a JSON schema; edit it while the app runs and changes apply at once.

## Highlights

| | |
|---|---|
| **Tabs and panes** | Tabs share one row with the window buttons and can be dragged. Split any way, pin and colour tabs, restore everything on start, save whole workspaces. |
| **SSH** | Jump hosts, port forwarding (local, remote, dynamic), key and password login from the vault, host key checks, SFTP panel, hosts from your OpenSSH config, auto-reconnect with tmux. |
| **Also** | Telnet, serial ports, Zmodem and trz/tsz transfers, tmux control mode, server load in the status bar. |
| **AI** | Agents in named tabs, agents on a server through a tunnel, Ask AI for a command or a question, MCP so agents can use your terminal. |
| **Vault** | Passwords and key passphrases sealed with Argon2id and ChaCha20-Poly1305, locked after idle time. |
| **Looks** | Colour schemes with previews, themes that derive every colour from the scheme, a flat icon, switches and menus that glide. |

## Screenshots

<p align="center">
  <img src="assets/readme/color-schemes.png" width="860" alt="Color schemes">
</p>

<p align="center">
  <img src="assets/readme/ai-agents.png" width="860" alt="The AI agents page">
</p>

<p align="center">
  <img src="assets/readme/appearance.png" width="860" alt="The Appearance page">
</p>

The pictures are drawn by the real interface code without a display; the window shows scripted output, no shell runs in it. `GALLERY_OUT=assets/readme cargo test -p tessarum -- --ignored pictures_for_the_readme picture_of_the_window`.

## Quick start

```sh
git clone https://github.com/OleksiiShcherbyna/tessarum
cd tessarum
cargo run --release
```

```sh
cargo build --release          # target/release/tessarum
cargo test --workspace
```

### macOS app (by hand)

On a Mac with Rust and the Xcode command line tools:

```sh
cargo xtask mac                # dist/Tessarum.app and dist/Tessarum-<version>-macos-<arch>.dmg
```

The release workflow builds Windows and Linux (x86_64) and macOS (Apple silicon); other targets build from source with `cargo build --release`.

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

## AI agents

Command line AI agents show up by themselves when their program is on `PATH`: in the profile picker under "AI agents" and in the command palette as "Agent: name". An agent opens in the folder of the current pane, in a tab named and coloured after it. Select text in any pane, then run "Send selection to <agent>" from the palette to paste it into that agent (no Enter, so you can add your question).

Open **Settings, AI agents** to see what was found and to choose how each agent pays:

- **An API key** typed into the page is kept in the vault (entries `ai:<provider>`) and handed to agents that use that provider, as environment variables of the agent's own process. It is never written to the config file or the terminal.
- **A subscription login** is done by the agent itself the first time you open it; Tessarum does not read or copy its tokens.

### Agents on a server over SSH

In an SSH pane, open the palette and choose **Agent here (this server): name**. The agent starts inside that session, and your API key does **not** go to the server. Instead Tessarum asks the server to open a port on its loopback address and sends everything that arrives there back through the SSH connection to a small gate on your computer. The agent is given a throw-away token and that address; the gate checks the token, adds the real key, and passes the request to the provider over TLS. Nothing listens on your computer, the token stops working when the connection closes, and the key is never written on the server. The agent program itself must be installed on the server. Anyone who can reach the server's loopback port still needs the token.

A subscription login is done by the agent on that server, once per server.

```toml
[agents.<id>]              # change a built-in agent: args, name, colour, environment
args = ["--resume"]

[agents.mine]              # add your own
program = "my-agent"
name = "My agent"
color = "#6e40c9"
providers = ["openai"]     # which stored keys it may use: anthropic, openai, gemini

[agents.<id>]
enabled = false            # hide one
```

Agents run as ordinary programs with your account's rights; Tessarum adds nothing to what they can do.

## Settings

On first run Tessarum writes a commented `config.toml` (in the user config folder under `tessarum/`, mode 0600). Edit it while the app runs: changes apply at once, and a broken edit keeps the last good settings and shows the problem with file, line and column. Your own colour schemes go into the `schemes/` folder next to it (`.toml`, and the scheme files of other terminals). Shortcuts are changed in `[keys]`.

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

The first connection shows the server's fingerprint and asks; a changed key is refused. Passwords and passphrases are typed into the terminal and never stored. The SFTP button above an SSH pane opens a file panel: browse, download, drop files to upload, make folders, delete. The Ports button opens a window to add local, remote and dynamic forwards. The vault locks itself after 15 idle minutes (`[vault] autolock_minutes`).

## Telnet

For routers and old equipment. Everything, passwords included, travels unencrypted.

```toml
[profiles.switch]
kind = "telnet"
host = "192.168.1.2"
port = 23            # default
```

## Serial ports

```toml
[profiles.board]
kind = "serial"
device = "/dev/ttyUSB0"   # COM3 on Windows, /dev/cu.usbserial-... on macOS
baud = 115200             # also: data_bits, parity, stop_bits, flow
```

## Vault

Settings, Vault creates an encrypted file (`vault.bin` next to the config, mode 0600) for passwords and key passphrases. The key comes from your passphrase with Argon2id; the data is sealed with ChaCha20-Poly1305. There is no recovery if the passphrase is lost. Optionally the passphrase is kept in the system keychain (`use_keychain = true` under `[vault]`); then anyone who can use your account can open the vault. Refer to an entry from a profile:

```toml
[profiles.work]
kind = "ssh"
host = "server.example.com"
vault_password = "work"      # entry name; the password never appears in this file
```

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

`tessarum --import path/to/config.yaml` adds the profiles and shortcuts of another terminal's YAML config to yours. Passwords are not copied: put them in the vault (Settings, Vault) and refer to them with `vault_password`.

## Layout

Core, modules, plugins on one API (`term-api`): `term-core` (sessions, emulator, local shell) · `term-ui` (widget, keymap, panes) · `term-config` (settings and agents) · `term-api` (transport and module interfaces) · `term-ssh`, `term-sftp`, `term-serial`, `term-telnet`, `term-zmodem`, `term-vault`, `term-aigate` · `term-plugin` (WASM) · `app`. Dependencies point down only.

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

On Linux, `cargo xtask deb` writes `dist/tessarum_<version>_<arch>.deb`. The `Release` workflow builds Windows and Linux (x86_64) and macOS (Apple silicon), runs the tests on each, and publishes the files with checksums as a GitHub release. Run it from the Actions tab with a version, or push a tag such as `v0.1.0`. Versions below 1.0 are marked as pre-releases.

## License

MIT

## Credits

Bundled fonts: Source Sans 3 (SIL OFL 1.1, Adobe) and Symbols Nerd Font Mono (Nerd Fonts project). See `crates/app/assets/fonts/NOTICE.txt`.
