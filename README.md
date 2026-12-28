<p align="center">
  <img src="packaging/icon/icon-128.png" width="96" alt="">
</p>

<h1 align="center">Tessarum AI terminal</h1>

<p align="center">
  <b>The terminal that explains the error, and helps you fix it.</b><br>
  For your computer and your servers. macOS, Windows, Linux. Free and open source.
</p>

<p align="center">
  <a href="https://github.com/OleksiiShcherbyna/tessarum/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/OleksiiShcherbyna/tessarum?style=flat-square&color=5b9dff&label=release"></a>
  <a href="https://github.com/OleksiiShcherbyna/tessarum/actions/workflows/ci.yml"><img alt="Build" src="https://img.shields.io/github/actions/workflow/status/OleksiiShcherbyna/tessarum/ci.yml?branch=main&style=flat-square&label=build"></a>
  <img alt="Written in Rust, no browser inside" src="https://img.shields.io/badge/Rust-no%20browser%20inside-e8833a?style=flat-square&logo=rust&logoColor=white">
  <img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-3fb87f?style=flat-square">
</p>

<p align="center">
  <a href="#install"><img alt="Download for macOS" src="https://img.shields.io/badge/Download-macOS-5b9dff?style=for-the-badge&logo=apple&logoColor=white"></a>
  <a href="https://github.com/OleksiiShcherbyna/tessarum/releases/download/v0.7.1/Tessarum-0.7.1-windows-x86_64.zip"><img alt="Download for Windows" src="https://img.shields.io/badge/Download-Windows-5b9dff?style=for-the-badge"></a>
  <a href="https://github.com/OleksiiShcherbyna/tessarum/releases/download/v0.7.1/tessarum_0.7.1_amd64.deb"><img alt="Download for Linux" src="https://img.shields.io/badge/Download-Linux-5b9dff?style=for-the-badge&logo=linux&logoColor=white"></a>
</p>

<a id="install-with-one-line"></a>**Install with one line.** The same line updates it later. No administrator password, and the system does not ask about the app.

**macOS** (Apple silicon), in the Terminal:

```sh
f=$(mktemp) && curl -fsSL https://github.com/OleksiiShcherbyna/tessarum/releases/latest/download/tessarum-get-macos-arm64 -o "$f" && chmod +x "$f" && "$f"
```

**Windows**, in PowerShell:

```powershell
curl.exe -fsSLo "$env:TEMP\tessarum-get.exe" https://github.com/OleksiiShcherbyna/tessarum/releases/latest/download/tessarum-get-windows-x86_64.exe; & "$env:TEMP\tessarum-get.exe"
```

**Linux** (x86_64), in a terminal:

```sh
f=$(mktemp) && curl -fsSL https://github.com/OleksiiShcherbyna/tessarum/releases/latest/download/tessarum-get-linux-x86_64 -o "$f" && chmod +x "$f" && "$f"
```

<p align="center">
  <img src="assets/readme/window.png" width="920" alt="Tessarum: the server list with categories beside two panes on a production server">
</p>

<p align="center">
  <a href="#stuck-ask-right-there">AI help</a> ·
  <a href="#agents-that-tell-you-when-they-need-you">Agents</a> ·
  <a href="#your-servers">Servers</a> ·
  <a href="#containers-and-pods">Containers</a> ·
  <a href="#when-something-breaks">Errors</a> ·
  <a href="#find-it-run-it">Search and commands</a> ·
  <a href="#a-complete-terminal">Terminal</a> ·
  <a href="#fast">Speed</a> ·
  <a href="#install">Install</a>
</p>

---


## Stuck? Ask right there

Select the message that makes no sense and press **Explain**. A short answer in plain words comes back, with a command you can put at your prompt in one click. **Nothing runs until you press Enter.**

<p align="center">
  <img src="assets/readme/ai-answer.png" width="920" alt="An explanation of a failed command with a ready fix">
</p>

<table>
<tr>
<td width="50%" valign="top">

**Use what you already pay for**<br>
A Claude or ChatGPT subscription works without an API key. Keys for Anthropic, OpenAI and OpenRouter work too.

</td>
<td width="50%" valign="top">

**It knows where you are**<br>
Over SSH the answer fits the server's system, not your computer's.

</td>
</tr>
<tr>
<td valign="top">

**Words in, command out**<br>
"Find the biggest files here" becomes a command typed at your prompt, for you to check.

</td>
<td valign="top">

**Secrets stay home**<br>
Text leaves your computer only when you ask, with passwords, keys and tokens in the usual forms blanked out first.

</td>
</tr>
</table>

**A chat beside the terminal.** A panel on the right with Claude Code, Codex or a provider whose key you stored, and the model you pick. What you type there is sent, with what you attach; switch on **Send the screen with each question** and it sees the active terminal too, with secrets blanked out. A one-line command in an answer can be run from the chat: you read it and say yes, and what it prints goes back so the answer can go on. Earlier conversations are kept.

<p align="center">
  <img src="assets/readme/chat.png" width="920" alt="The AI chat panel beside the terminal">
</p>

## Agents that tell you when they need you

Claude Code, Codex, Gemini CLI and others open in a tab with one click. A ring means the assistant is working, a **yellow dot** that it waits for your answer, a **green one** that it is done. `Shift+Enter` starts a new line, so long messages are easy to write.

<p align="center">
  <img src="assets/readme/ai-agents.png" width="920" alt="The AI agents page">
</p>

## Your servers

<table>
<tr>
<td width="50%" valign="top">

**One list, one click**<br>
Your categories, favorites, jump hosts, hosts from `~/.ssh/config`, the files it includes too. A server can run a line of its own once you are in, such as `cd /var/www`.

</td>
<td width="50%" valign="top">

**Survives bad Wi-Fi**<br>
Long jobs keep running on the server, and the tab reconnects by itself. Mosh, telnet and serial ports are there too.

</td>
</tr>
<tr>
<td valign="top">

**What is wrong here?**<br>
One button reads load, disks, memory, failed services and recent errors, and the model says what is wrong. Only reading commands are run.

</td>
<td valign="top">

**Careful on production**<br>
A marked server is red in the list, the bar over its pane is tinted red and says PRODUCTION, and a command that deletes, stops or restarts is asked about first. It reads the line you are on, so a script or an alias gets past it.

</td>
</tr>
<tr>
<td valign="top">

**Files and ports**<br>
This computer and the server side by side; you are asked before a file is written over. Edit a file on the server in your own editor, rename it, change its permissions. Transfers queue up and show speed and time left. Forward a port in a small window.

</td>
<td valign="top">

**A whole group at once**<br>
**Open all** puts up to 8 servers side by side; with broadcast on, one command goes to every one. **Run a command on the servers of this tab** runs it on each and puts together the ones that answered the same, so the odd one out is seen at once.

</td>
</tr>
<tr>
<td valign="top">

**An agent on the server**<br>
Write a task. The model proposes one command at a time, and each runs only when you press the button.

</td>
<td valign="top">

**Keys and certificates**<br>
SSH certificates for you and for servers. A YubiKey or another FIDO2 key signs in directly on macOS and Linux: touch it when asked, give its PIN if it has one. On Windows use the SSH agent.

</td>
</tr>
</table>

**The list your way.** Keep it open beside the terminal, fold categories, or fold the whole list into a narrow strip with a named button for each category. `Cmd+Shift+E` (`Ctrl+Shift+S`) walks it from the keyboard. Docker, Kubernetes, the chat, runbooks and settings sit under it.

<p align="center">
  <img src="assets/readme/server-list.png" width="920" alt="The server list kept open: categories, favorites, production marks, and the tools under it">
</p>

<p align="center">
  <img src="assets/readme/server-strip.png" width="920" alt="The list folded into a strip, one category opened beside its button">
</p>

<p align="center">
  <img src="assets/readme/ports-window.png" width="920" alt="Adding a port forwarding">
</p>

Passwords live in an encrypted vault. A new or changed server key is never accepted silently.

<details>
<summary><b>Graphical programs from a server (X11 forwarding)</b></summary>
<br>

A program on the server can open its window on your screen. Turn it on in the SSH profile, on the **Advanced** tab, and only for servers you trust. It needs an X server on your computer: XQuartz on macOS, or XWayland, which Wayland desktops on Linux normally have. Programs that speak only Wayland are not forwarded.

</details>

<p align="center">
  <img src="assets/readme/files.png" width="920" alt="The file panel: edit, rename and set permissions on the server">
</p>

## Containers and pods

Press **Docker** or **Kubernetes** under the server list. From a tab on a server you see that server's; otherwise this computer's.

- State, image, published ports and health; for pods, readiness, restarts and age.
- Deployments and services of a cluster beside its pods. A deployment can be restarted and given one replica more or less.
- Choose the cluster and the namespace. Your kubeconfig is not changed.
- A name opens its overview, log, events and `inspect` or YAML, with secrets blanked. Nothing is changed by looking.
- A pod with several containers: choose whose log and shell you open, read the log of the run before a restart, and forward its port to your computer.
- A shell or a followed log opens in a new tab. Stop, restart, delete and scaling name their target and ask first.

It uses the `docker` and `kubectl` that are already there.

<p align="center">
  <img src="assets/readme/containers.png" width="920" alt="The log of a container, with its shell and overview one press away">
</p>

## When something breaks

**Explain the last error** (command palette, or **Why?** on a closed connection) reads the error on the screen: SSH sign-in, a changed server key, DNS, a timeout, a port taken, the Docker daemon, a cluster that refuses you, a crashing pod. You get the likely causes and commands that only look. No model is needed, and nothing is run for you.

<p align="center">
  <img src="assets/readme/explain.png" width="920" alt="What a failed sign-in means, and how to make sure">
</p>

The status bar (Settings, Window) says where you are: folder, Git branch, Kubernetes context and Docker context of this computer, and **PRODUCTION** for such a server. **Diagnostics report** collects what helps with an issue, without names, addresses or secrets, and shows all of it before you copy or save it.

## Find it, run it

**Each command on its own.** Jump from command to command and copy the output of the last one. `Cmd`+click on `file:line` opens it in your editor. zsh and bash 4.4 or newer need no setup.

**Search every tab at once.** Which window printed that error? Open the command palette, choose **Find in all tabs**, click the line, and you are there.

<p align="center">
  <img src="assets/readme/find-all.png" width="920" alt="Lines that match a word, from all tabs">
</p>

**Commands by category.** Kubernetes, Docker, Linux, Ansible, AWS, Azure, Google Cloud and Git, each with ready commands that only look and change nothing. Add your own categories, rename or remove any of them, change any command.

**Save the commands you keep retyping.** Run them with a click. Write `{?name}` where something changes, and Tessarum asks for it first and shows what will be typed.

<p align="center">
  <img src="assets/readme/blanks.png" width="920" alt="A saved command asking for the number of lines and the container">
</p>

<p align="center">
  <img src="assets/readme/commands.png" width="920" alt="The commands menu by category">
</p>

**What did the agent change?** A panel on the right lists what differs from the last commit in the folder of the tab, on this computer or on the server of an SSH tab, new files included, with the lines added and removed. It keeps up with an agent at work and only reads.

**Passwords from your manager.** In a profile write `op://Work/web/password` (1Password) or `bw:web server` (Bitwarden) where a vault entry would go. The password is asked from `op` or `bw` only when the server wants it, and is not stored. Bitwarden needs an unlocked session: `BW_SESSION` in the environment, or in the vault under `bw_session`.

**What changed between servers?** Put them side by side in one tab and choose **Compare the servers of this tab**: each is read, nothing is changed, and your model says what differs.

**Branch and ports at a glance.** An agent's tab says which git branch it works on and which ports its programs listen on, so you know where the development server came up.

**Conversations survive a restart.** An agent tab brought back at launch goes on where it was: Claude Code, Codex and opencode are resumed in their folder.

**Session player.** The recordings of your sessions play back in a tab, with long pauses cut short: space pauses, arrows step, up to 16x; speed, the longest pause and the folder are set in Settings, and the player can be switched off there. Search all of them for a command or an error and start playing at that line. One button asks your model what was done on the machine; secrets are blanked out before anything is sent.

**Runbooks.** **Make a runbook from this session** saves the commands that worked, without secrets. Keep the steps of a task in a Markdown file: the panel on the right shows its words, and every command gets a button to run it or to type it at your prompt. The pencil edits the file, the bin removes it (it asks first). A blank like `{?service}` is asked once. Point the folder at a repository and the whole team has the same steps. Production servers still ask before a command that changes things.

## A complete terminal

- **Tabs and split panes**, dragged, renamed, coloured and pinned. A closed tab can be opened again, and the last session comes back at launch.
- **Profiles** for local shells, SSH, Mosh, telnet and serial ports. Running Docker containers and Kubernetes pods are listed by themselves.
- **tmux as tabs.** With tmux control mode in a profile, every tmux pane is a tab of its own, on this computer or over SSH.
- **Long history, fast search**: 100,000 lines per pane by default, with regular expressions and whole words.
- **Shell integration**: jump from prompt to prompt, copy the output of a command, be told when a long one ends, and see the rest of a command you ran before in grey. A new local zsh or bash is set up by itself; for an SSH server with bash or zsh there is a switch in its profile, and nothing on the server is edited.
- **Pictures in the terminal** (Sixel, kitty and iTerm2 protocols), ligatures, 24-bit colour, links you can click.
- **Files over the terminal itself**: what `sz` or `tsz` sends lands in Downloads; for `rz` or `trz` you drop files on the window. `tsz` and `trz` also work through tmux.
- **Workspaces** keep a set of tabs and splits under a name. **Highlight** rules colour the words you care about.
- **A drop-down hotkey** that shows or hides the window from any program (Settings, Window; on Linux it needs X11).
- **A careful paste**: text with several lines or control characters is shown to you first. A program in the terminal cannot read or write your clipboard. A command suggested by a model is typed at the prompt and never runs by itself.
- **Without the mouse**: where the terminal does not have the keyboard, `Tab` and `Shift+Tab` walk the buttons and `Enter` or `Space` presses.
- **Your settings file is safe**: a file with a mistake in it, or changed somewhere else, is not written over, and dated copies are kept.

## Keys worth knowing

| | macOS | Windows and Linux |
|---|---|---|
| Command palette | `Cmd+Shift+P` | `Ctrl+Shift+P` |
| Search command history | `Cmd+Shift+R` | `Ctrl+Shift+H` |
| New tab | `Cmd+T` | `Ctrl+Shift+T` |
| Split side by side | `Cmd+D` | `Ctrl+Shift+D` |
| Split top and bottom | `Cmd+Shift+D` | `Ctrl+Shift+E` |
| Close a pane | `Cmd+W` | `Ctrl+Shift+W` |
| Next and previous tab | `Ctrl+Tab`, `Ctrl+Shift+Tab` | `Ctrl+Tab`, `Ctrl+Shift+Tab` |
| Previous and next prompt | `Cmd+Up`, `Cmd+Down` | `Ctrl+Shift+Up`, `Ctrl+Shift+Down` |
| Find | `Cmd+F` | `Ctrl+Shift+F` |
| Server list | `Cmd+Shift+E` | `Ctrl+Shift+S` |
| Move a pane divider | `Cmd+Ctrl`+arrows | `Alt+Shift`+arrows |
| Type in all panes | `Cmd+Shift+I` | `Ctrl+Shift+I` |
| Move the cursor to the mouse | `Option`-click | `Alt`-click |

All of them can be changed in **Settings → Hotkeys**.

## Fast

One native program written in Rust. It keeps up with floods of output:

| Output, MB/s (more is better) | Tessarum | Ghostty 1.4.0 |
|---|---:|---:|
| Plain text | **421** | 405 |
| 16 colours | **346** | 313 |
| True colour | **360** | 183 |
| Unicode | **442** | 420 |
| Numbered lines | **264** | 152 |

<sub>Measured on one MacBook Air (M4) in December 2026: 64 MB per stream, median of three runs, both windows in front (230×60 cells in Tessarum, 209×61 in Ghostty). Differences of a few percent are a tie, other machines will differ, and this measures output only.</sub>

## Make it yours

45 colour schemes, light and dark that follow your system, tabs on any side, your own shortcuts. The window can be see-through and blur what is behind it, as in these pictures: **Settings → Appearance**. In English, Russian and Ukrainian.

<p align="center">
  <img src="assets/readme/color-schemes.png" width="920" alt="Colour schemes">
</p>

<details>
<summary><b>Extras you switch on in Settings → Plugins</b></summary>
<br>

| Extra | What it does |
|---|---|
| Server load | Load, CPU, memory and disk of the SSH server in the status bar (Linux servers) |
| Confirm before closing | Asks before a tab, or all tabs, are closed |
| Automatic sudo password | Types the vault entry named `sudo` when sudo asks |
| One-time codes | Types the code for a two-step login from the vault |
| Backups of settings | Keeps the last twenty dated copies of your settings (on unless you switch it off) |
| Keep scrollback on clear | Clear moves the screen into history instead of erasing it |
| Control from agents (MCP) | An agent can list and read your terminals and get the last command with its exit code; it needs your yes each time it types or runs a command |
| Read aloud | Speaks the selected text with your system's voice; on Linux it needs `espeak-ng`, `espeak` or Speech Dispatcher |

You can also add your own plugins, written as WebAssembly. A plugin can do nothing until you allow it.

</details>

<details>
<summary><b>Several computers</b></summary>
<br>

Point **Settings → Application** at a folder that Dropbox, iCloud Drive or Syncthing keeps in step, and send your settings, colour schemes and encrypted vault from one computer to another.

</details>

## Install

[One line](#install-with-one-line) at the top of this page installs and updates it on every system. Or take the file yourself:

| System | How |
|---|---|
| **macOS** (Apple silicon) | The [`.dmg`](https://github.com/OleksiiShcherbyna/tessarum/releases/download/v0.7.1/Tessarum-0.7.1-macos-arm64.dmg): macOS asks about it, [see why](#macos-by-hand). |
| **Windows** | Unzip the [`.zip`](https://github.com/OleksiiShcherbyna/tessarum/releases/download/v0.7.1/Tessarum-0.7.1-windows-x86_64.zip) and run `tessarum.exe`. If a blue window says that Windows protected your PC: **More info → Run anyway**. |
| **Linux** | `sudo apt install ./tessarum_0.7.1_amd64.deb`, or unpack the [`.tar.gz`](https://github.com/OleksiiShcherbyna/tessarum/releases/download/v0.7.1/Tessarum-0.7.1-linux-x86_64.tar.gz). |

<a id="macos-by-hand"></a>
<details>
<summary><b>Why the system asks, and what the line does</b></summary>
<br>

**macOS, by hand.** Open the `.dmg` and drag Tessarum to Applications. The first time macOS refuses to open it: go to **System Settings → Privacy & Security**, scroll down and press **Open Anyway**. On macOS 14 and older, right click the app and choose **Open**.

A browser marks what it downloads, and macOS and Windows then ask for a signature that costs its developers a yearly fee; Tessarum has not paid for one. The line downloads a small installer written in Rust ([its source](crates/get/src/main.rs)) without a browser, so there is no mark. The installer takes the same program from the same release, checks the signature of the release and the checksum of the file, switches no protection off and needs no administrator. A Windows with Smart App Control on may still refuse a program without a signature. Like the program itself, the line is only as trustworthy as this repository.

**Where it goes.** macOS: Applications. Windows: `%LOCALAPPDATA%\Programs\Tessarum`, with a shortcut in the Start menu. Linux: `~/.local/bin`, with an entry in the menu of applications; if the `.deb` is installed, go on with the `.deb`.

</details>

For AI help, sign in to [Claude Code](https://claude.com/claude-code) or Codex (`codex login`), or add an API key in **Settings → AI agents**.

Coming from another terminal? **Settings → Profiles → Import** (or `tessarum --import <file>`) takes a PuTTY registry export (`.reg`), a MobaXterm sessions file (`.mxtsessions`), a CSV table with columns such as `name,host,user,port,group,key,jump`, an Ansible inventory (INI or YAML), or a `config.yaml` with profiles and shortcuts. Passwords are never imported.

Machines in a cloud come from **Settings → Profiles → From a cloud**: AWS, Azure, Google Cloud or a Tailscale network, through their own command line tools (`aws`, `az`, `gcloud`, `tailscale`) with the account and region they are set up for. **AWS (Session Manager)** makes tabs that run `aws ssm start-session`, which needs no open SSH port, only the Session Manager plugin.

**Updates.** From version 0.2.2 the app says when a new version is out and installs it when you click (**Settings → Application**). It accepts only releases signed with the project's key. The check at start asks GitHub and can be turned off.

<details>
<summary><b>Build from source</b></summary>
<br>

You need Rust 1.100 or newer. On Linux also the development packages of xkbcommon, Wayland, X11-xcb and Vulkan (`libxkbcommon-dev libwayland-dev libx11-xcb-dev libvulkan-dev pkg-config` on Debian and Ubuntu).

```sh
cargo build --release -p tessarum
```

On a Mac, `cargo xtask mac` makes `Tessarum.app` and a `.dmg`. For a faster emulator, build them guided by a profile of a training run (it takes longer to build):

```sh
rustup component add llvm-tools
TESSARUM_PGO=1 cargo xtask mac
```

On an M4 the emulator on its own took output about 5 to 35% faster this way. In a window on the same Mac the figures above did not change: there the pseudo-terminal of macOS sets the pace.

</details>

---

<p align="center">
  Tessarum is young, so you may meet rough edges.<br>
  <a href="https://github.com/OleksiiShcherbyna/tessarum/issues">Tell us</a> ·
  <a href="CHANGELOG.md">What changed</a> ·
  <a href="https://github.com/OleksiiShcherbyna/tessarum/releases">All downloads</a>
</p>

<p align="center"><sub>MIT license. Bundled fonts: Source Sans 3 (SIL OFL 1.1, Adobe) and Symbols Nerd Font Mono; see <code>crates/app/assets/fonts/NOTICE.txt</code>.</sub></p>
