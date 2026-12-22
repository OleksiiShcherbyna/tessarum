<p align="center">
  <img src="packaging/icon/icon-128.png" width="112" alt="Tessarum">
</p>

<h1 align="center">Tessarum</h1>

<p align="center">
  <b>The terminal for people who live in SSH.</b><br>
  Fast, safe and beautiful. Written in Rust, with no Electron, no Node.js and no WebView.
</p>

<p align="center">
  <a href="https://github.com/OleksiiShcherbyna/tessarum/releases/latest"><img alt="Download" src="https://img.shields.io/badge/Download-latest%20release-5b9dff?style=for-the-badge"></a>
</p>

<p align="center">
  <a href="https://github.com/OleksiiShcherbyna/tessarum/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/OleksiiShcherbyna/tessarum/actions/workflows/ci.yml/badge.svg"></a>
  <a href="https://github.com/OleksiiShcherbyna/tessarum/releases"><img alt="Release" src="https://img.shields.io/github/v/release/OleksiiShcherbyna/tessarum"></a>
  <img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-blue">
  <img alt="Windows, Linux, macOS" src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20%7C%20macOS-lightgrey">
  <img alt="Rust 2024" src="https://img.shields.io/badge/rust-2024-orange">
</p>

<p align="center">
  <img src="assets/readme/window.png" width="880" alt="The Tessarum window: tabs and two panes">
</p>

## Why you will like it

<table>
<tr>
<td width="50%" valign="top">

### Quick and light
One native program with a GPU window and a Rust terminal engine. It starts at once and keeps memory low, because there is no browser inside.

</td>
<td width="50%" valign="top">

### Built for servers
Groups of connections, jump hosts, local, remote and dynamic port forwarding, an SFTP panel with progress, and hosts picked up from your OpenSSH config. Also Mosh, telnet and serial ports.

</td>
</tr>
<tr>
<td valign="top">

### Work that survives a bad network
SSH tabs can run inside tmux or screen on the server and reconnect by themselves. A long task keeps going when the Wi-Fi drops.

</td>
<td valign="top">

### AI where you work
Coding agents in one click, on your machine or on a server, with your key never leaving your computer. Select a confusing piece of output and press Explain or Fix, or ask for a command in a few words.

</td>
</tr>
<tr>
<td valign="top">

### Secure by default
An encrypted vault, paste guard, program clipboard writes off, host key checks, sandboxed plugins. `unsafe` code is denied, except in a small macOS window module and two spots in the emulator core.

</td>
<td valign="top">

### Yours to shape
42 colour schemes, every surface coloured from the scheme, a flat icon, thin line icons, smooth animations, three languages, shortcuts you record by pressing them.

</td>
</tr>
</table>

## Contents

[Download](#download) · [A look around](#a-look-around) · [Build from source](#build-from-source) · [Shortcuts](#shortcuts) · [Terminal](#terminal) · [Tabs, panes and windows](#tabs-panes-and-windows) · [Connections](#connections) · [AI](#ai) · [Vault](#vault) · [Settings](#settings) · [Extra features and plugins](#extra-features-and-plugins) · [Speed](#speed) · [Project](#project)

## Download

Every release has a build for each system and a `SHA256SUMS.txt` to check them.

| System | File |
|---|---|
| **Windows** (x86_64) | `Tessarum-<version>-windows-x86_64.zip` |
| **Linux** (x86_64) | `Tessarum-<version>-linux-x86_64.tar.gz` or `tessarum_<version>_amd64.deb` |
| **macOS** (Apple silicon) | `Tessarum-<version>-macos-arm64.dmg` (not notarized yet: on first start, right click, Open) |

All versions are on the [Releases page](https://github.com/OleksiiShcherbyna/tessarum/releases); what changed in each is in the [changelog](CHANGELOG.md).

> **Status: early (0.1.x).** It is young software: expect rough edges and report them. This page describes the `main` branch, which can be ahead of the latest release; the [changelog](CHANGELOG.md) lists what is not released yet under Unreleased. The app does not update itself.

## A look around

### Connections, ports and files

<p align="center">
  <img src="assets/readme/ports-window.png" width="560" alt="Add port forwarding: local, remote and dynamic">
</p>

Shells installed on the machine (zsh, fish, PowerShell, Git Bash, each WSL distribution) and running Docker containers and Kubernetes pods are listed in the picker without any setup. Open a server from the sidebar or the picker (or just type `user@host`). The **Ports** window adds local, remote and dynamic (SOCKS) forwards in a few clicks. The **SFTP** panel browses, downloads (click a name, choose where), uploads files and whole folders, and shows a progress card while they move, red if one fails.

<p align="center">
  <img src="assets/readme/transfer-card.png" width="420" alt="The transfer card">
</p>

### AI agents and Ask AI

<p align="center">
  <img src="assets/readme/ai-agents.png" width="860" alt="The AI agents page">
</p>

Agents found on your machine open in the folder you are in, in a named tab. On a server, the agent reaches the provider through a tunnel and sees only a throw-away token. **Ask AI** (command palette) turns a few words into a command typed at your prompt (never run for you) or answers a question. Select a confusing piece of output and press **Explain** or **Fix** next to it: only the selected text is sent. Keys for Anthropic, OpenAI and OpenRouter (many models, some free) are kept in the vault.

### Make it yours

<p align="center">
  <img src="assets/readme/color-schemes.png" width="860" alt="Color schemes">
</p>

<p align="center">
  <img src="assets/readme/appearance.png" width="860" alt="The Appearance page">
</p>

<p align="center">
  <img src="assets/readme/hotkeys.png" width="860" alt="Hotkeys you record by pressing the keys">
</p>

## Build from source

You need Rust 1.100 or newer. On Linux also install the development packages for xkbcommon, Wayland, X11-xcb and Vulkan (on Debian and Ubuntu: `pkg-config libxkbcommon-dev libwayland-dev libx11-xcb-dev libvulkan-dev`).

```sh
git clone https://github.com/OleksiiShcherbyna/tessarum
cd tessarum
cargo run --release
cargo test --workspace
```

| Command | What it makes |
|---|---|
| `cargo build --release` | `target/release/tessarum` |
| `cargo xtask mac` | on a Mac: `dist/Tessarum.app` and a `.dmg` |
| `cargo xtask install-mac` | on a Mac: pulls, builds, replaces `/Applications/Tessarum.app` and opens it |
| `cargo xtask deb` | on Linux: `dist/tessarum_<version>_<arch>.deb` |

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
| Open a link in the output | Cmd+click | Ctrl+click |
| Previous / next command | Cmd+Up / Cmd+Down | Ctrl+Shift+Up / Ctrl+Shift+Down |
| Settings | Cmd+, | Ctrl+Shift+, |
| New window | Cmd+N | Ctrl+Shift+O |

Every shortcut can be changed in Settings, Hotkeys: click one and press the keys you want. Tabs and panes are restored on start; run `tessarum --fresh` to ignore the saved session.

## Terminal

- **Text.** Ligatures, wide characters, box drawing and Powerline separators drawn to fill the cell exactly, a bundled symbols font, choice of font, weight, line spacing and padding.
- **Scrollback and search.** 100,000 lines by default. Search by plain text, whole word or regular expression, with case on or off. Save the scrollback or the screen output to a private file.
- **Selection and paste.** Word and line selection, copy on select, right or middle click paste. A paste that could run something by itself asks first: control characters, a faked end of paste, or several lines into a program without bracketed paste.
- **Links.** Cmd+click (Ctrl+click) opens web addresses and explicit links; only `http`, `https`, `ftp` and `mailto`.
- **Progress and bell.** Progress reported by package managers and build tools fills a bar under the tab; a bell or a finished long command marks a background tab.
- **Highlight rules.** `[[highlight]]` (a regular expression, a colour, bold) recolours matching text on screen without touching it.

### Command blocks

When your shell writes the standard command marks (`ESC ] 133`), Tessarum knows where each command starts, where its output is and how it ended. Jump between commands, copy the output of the last one, and get **Explain** and **Fix** on a failed command. Choose **Set up command blocks** in the palette for the few lines to add to bash, zsh or fish; on a server, add them there.

With command blocks set up, Tessarum also remembers the commands that worked and shows the rest of the newest matching one in grey after the cursor; press Right arrow to take it. Commands that look like they carry a secret, or start with a space, are never stored.

### Pictures

The Kitty graphics protocol, inline images (PNG, JPEG, GIF, the `OSC 1337` form) and Sixel work. A picture sits in cells, scrolls with the text and goes away when the screen is cleared. Only data sent through the connection is read, never a file on your disk, and sizes are limited.

### Recording

**Start or stop recording** in the palette writes what the program prints to a `.cast` file (asciicast v2, readable only by you) in the `recordings` folder next to the config. A red chip stays on the pane until you press Stop. Keys you type are not recorded.

## Tabs, panes and windows

- Tabs can be renamed, coloured, pinned, duplicated, reopened after closing and dragged into another order. Panes split side by side or stacked; one can be maximized, and you can type into all panes of a tab at once.
- Tabs and panes are restored on start (`tessarum --fresh` skips it). **Workspaces** save a set of tabs and splits under a name.
- The **servers sidebar** (button left of the tabs, or the pointer at the left edge) lists your profiles by group, with a filter.
- **Quick commands** (`[[quick_commands]]`) are sent to a session from the button in the pane bar.
- **New window** (Ctrl+Shift+O, Cmd+N) opens another window. Only the first one restores and saves the tabs of the last run.
- **Quick window shortcut:** `quake_hotkey = "ctrl+Backquote"` under `[window]` hides or shows Tessarum from any program. Windows, macOS and X11; Wayland does not allow it.

## Connections

The picker next to `+` lists your profiles, hosts from `~/.ssh/config`, shells found on the machine (zsh, fish, PowerShell, Git Bash, each WSL distribution), running Docker containers and Kubernetes pods. Or type `[user@]host[:port]` and press Enter. Profiles are edited in Settings or in `config.toml`, and can be grouped and coloured.

### SSH

```toml
[profiles.work]
kind = "ssh"
host = "server.example.com"
user = "ann"
identity = ["~/.ssh/id_ed25519"]
forwards = ["8080:localhost:80"]   # local port 8080 reaches port 80 on the server
jump = "ann@gateway.example.com"   # optional: go through this server first
forward_agent = false              # true lets the server use your local agent
```

- **Host keys** are checked strictly: a new host shows its fingerprint and asks, a changed key is refused.
- **Login** with keys, the SSH agent (also the Windows agent and Pageant, or `identity_agent`), keyboard-interactive codes or a password. What you type is not stored.
- **Ports** button: local, remote and dynamic (SOCKS) forwards.
- **SFTP** button: browse, download and upload files and folders (interrupted transfers continue), make folders, delete.
- **Keep working when the connection drops** (`persist`, on for new profiles): the shell runs in tmux or screen on the server, and the tab reconnects by itself into the same session.
- **tmux control mode** (`tmux = "name"`): every tmux pane becomes a tab.

### Mosh

Choose the kind **mosh** to keep a session alive across Wi-Fi changes, sleep and lost packets. Tessarum signs in over SSH, starts `mosh-server` there (it must be installed on the server) and talks to it over UDP; no `mosh` program is needed on your machine. Open UDP ports 60000 to 61000 on the server's firewall. Optional: `mosh_server`, `mosh_locale` (default `en_US.UTF-8`).

### Telnet and serial

```toml
[profiles.switch]
kind = "telnet"           # everything, passwords included, travels unencrypted
host = "192.168.1.2"
port = 23

[profiles.board]
kind = "serial"
device = "/dev/ttyUSB0"   # COM3 on Windows, /dev/cu.usbserial-... on macOS
baud = 115200             # also: data_bits, parity, stop_bits, flow
```

### File transfer inside the session

`rz` / `sz` (ZMODEM) and `trz` / `tsz` work: received files go to Downloads and are never overwritten; to send, drop files on the window. `trz` / `tsz` also work through tmux and carry plain files, not folders.

## AI

### Explain, Fix and Ask AI

Select a confusing piece of output and press **Explain** or **Fix** next to it: only the selected text is sent, and only when you press the button. **Ask AI** (command palette) turns a few words into a command typed at your prompt, never run for you, or answers a question. It uses an API key from the vault or the environment (Anthropic, OpenAI or OpenRouter), or, without one, a subscription you are already signed in to: Claude through the `claude` program with its tools switched off, or ChatGPT through `codex` (`codex login`) with no shell, no web search and a read-only sandbox. `Shift+Enter` starts a new line in Claude Code instead of sending.

### Agents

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

### Control from an agent (MCP)

Off by default (`mcp` in `[features]`). Give an agent `tessarum mcp` as its MCP server and it can list your terminals and read what one shows. Typing into a terminal asks for your yes every time.

## Vault

Settings, Vault creates an encrypted file (`vault.bin` next to the config, mode 0600) for passwords and key passphrases. The key comes from your passphrase with Argon2id; the data is sealed with ChaCha20-Poly1305. There is no recovery if the passphrase is lost. Optionally the passphrase is kept in the system keychain (`use_keychain = true` under `[vault]`); then anyone who can use your account can open the vault. Refer to an entry from a profile:

```toml
[profiles.work]
kind = "ssh"
host = "server.example.com"
vault_password = "work"      # entry name; the password never appears in this file
```

The vault locks itself after 15 idle minutes (`[vault] autolock_minutes`) and can be exported to a copy under its own passphrase.

## Settings

On first run Tessarum writes a commented `config.toml` (in the user config folder under `tessarum/`, mode 0600). Edit it while the app runs: changes apply at once, and a broken edit keeps the last good settings and shows the file, line and column. Editors can validate it with [`schema/tessarum.schema.json`](schema/tessarum.schema.json).

The Settings tab (Cmd+, or Ctrl+Shift+,) has a search box and pages for everything in that file:

- **Look:** 42 colour schemes and your own in `schemes/` (also the scheme files of other terminals), separate light and dark schemes that follow the system, transparency, blur (macOS, KDE Wayland), a background picture.
- **Language:** English, Russian, Ukrainian.
- **Hotkeys:** click a shortcut and press the new keys.
- **Window:** tab position and width, status bar.

**Several machines:** set `sync_folder` to a folder that a sync service keeps in step, then use **Sync: send** and **Sync: get** in the palette. Settings, colour schemes and the encrypted vault travel; incoming settings are checked first and the old file is backed up. Tessarum talks to no server for this.

**Moving from another terminal:** `tessarum --import path/to/config.yaml` adds its profiles and shortcuts to yours. Passwords are not copied.

## Extra features and plugins

Switched off until you turn them on in Settings, Plugins (`[features]`):

| Name | What it does |
|---|---|
| `confirm_close` | asks before closing a tab or pane |
| `keep_scrollback` | keeps history when a program asks to erase it |
| `auto_sudo` | types the vault entry `sudo` when sudo asks |
| `one_time_codes` | types a one-time code from the vault entry `totp:<profile>` |
| `server_load` | CPU, memory, disk and load of a Linux server in the status bar |
| `backups` | dated copies of the settings file before each save |
| `mcp` | control from an agent (see above) |

### Plugins

Plugins add commands to the palette (Cmd+Shift+P, Ctrl+Shift+P).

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

## Speed

How fast a terminal takes a stream of output, in MB/s (more is better). MacBook Air (Apple M4, 16 GB, macOS 15.8, on battery), release builds, 22 December 2026:

| Output | Tessarum | Ghostty 1.4.0 |
|---|---|---|
| Plain ASCII | 408 | 401 |
| 16 colours | 333 | 309 |
| True colour | 352 | 187 |
| Unicode (Cyrillic, CJK, box drawing) | 431 | 414 |
| Numbered lines (`seq`) | 264 | 159 |

The streams are those of `cargo xtask throughput`, 64 MB each, median of three runs, three passes alternating between the two terminals. Unlike that command, each run here ends by asking for the cursor position, so the time counts until everything is read by the terminal and not only until it is written. The windows were close in size but not equal (Tessarum 230x60, Ghostty 209x61), each terminal ran with a separate copy of its settings and was in front. The differences of a few percent (ASCII, Unicode) are about a tie, and another machine can give other figures. This measures taking in output only, not key latency or drawing.

`TESSARUM_STATS=1` shows where the time of receiving goes. Linux and Windows have not been measured since the latest speed work.

Earlier measurements: key press to the echoed character on the screen model 0.5 ms on average; window shown 0.5 s after start on a virtual screen; 100,000 short lines of scrollback take about 30 MB, full-width coloured lines much more (up to about 280 MB at 120 columns). Lower `scrollback` to save memory.

```sh
cargo test --release -p term-core --test perf -- --ignored --nocapture
```

## Project

Core, modules, plugins on one API (`term-api`). Dependencies point down only.

| Crate | What is in it |
|---|---|
| `app` | the window and settings |
| `term-ui` | terminal widget, keymap, panes |
| `term-core`, `term-engine` | sessions, local shell, the emulator and screen model |
| `term-config` | settings, schemes, agents |
| `term-api` | transport and module interfaces |
| `term-ssh`, `term-sftp`, `term-mosh`, `term-telnet`, `term-serial` | connections |
| `term-zmodem`, `term-trzsz`, `term-tmux` | protocols inside a session |
| `term-vault`, `term-aigate`, `term-mcp`, `term-plugin`, `term-update` | vault, key gate, MCP, WASM plugins, update checks |
| `xtask` | build helpers |

**Developer extras:** `tessarum --gallery` shows every interface component; `tessarum --schema` prints the config schema. The pictures above are drawn by the real interface code without a display: `GALLERY_OUT=assets/readme cargo test -p tessarum -- --ignored pictures_for_the_readme picture_of_the_window`.

**Releases:** the `Release` workflow builds, tests and publishes files with checksums. Run it from the Actions tab with a version, or push a tag such as `v0.2.0`.

## License

MIT

## Credits

Bundled fonts: Source Sans 3 (SIL OFL 1.1, Adobe) and Symbols Nerd Font Mono (Nerd Fonts project). See `crates/app/assets/fonts/NOTICE.txt`.
