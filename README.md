<p align="center">
  <img src="packaging/icon/icon-128.png" width="112" alt="Tessarum">
</p>

<h1 align="center">Tessarum AI terminal</h1>

<p align="center">
  <b>A fast, good-looking terminal that explains errors and helps you fix them.</b><br>
  For your own computer and your servers. macOS, Windows and Linux. Free and open source.
</p>

<p align="center">
  <a href="https://github.com/OleksiiShcherbyna/tessarum/releases/download/v0.2.2/Tessarum-0.2.2-macos-arm64.dmg"><img alt="Download for macOS" src="https://img.shields.io/badge/Download-macOS-5b9dff?style=for-the-badge&logo=apple&logoColor=white"></a>
  <a href="https://github.com/OleksiiShcherbyna/tessarum/releases/download/v0.2.2/Tessarum-0.2.2-windows-x86_64.zip"><img alt="Download for Windows" src="https://img.shields.io/badge/Download-Windows-5b9dff?style=for-the-badge"></a>
  <a href="https://github.com/OleksiiShcherbyna/tessarum/releases/download/v0.2.2/tessarum_0.2.2_amd64.deb"><img alt="Download for Linux" src="https://img.shields.io/badge/Download-Linux-5b9dff?style=for-the-badge&logo=linux&logoColor=white"></a>
</p>

<p align="center">
  <img src="assets/readme/window.png" width="880" alt="Tessarum with two panes side by side and tabs that show what the AI assistants are doing">
</p>

## Stuck on an error? Ask right there

Something failed and the message makes no sense. Select it and press **Explain**. You get a short answer in plain words, and a command you can put at your prompt with one click. Nothing runs until you press Enter yourself. Want to say more first? The little arrow beside the buttons opens a box for your own words. Still unclear? Ask a follow-up.

<p align="center">
  <img src="assets/readme/ai-answer.png" width="880" alt="An explanation of a failed command, with a ready command and a follow-up button">
</p>

- **Use what you already pay for.** A Claude or ChatGPT subscription works without any API key. Keys for Anthropic, OpenAI and OpenRouter work too.
- **It knows where you are.** On a server over SSH the answer fits the server's system, not your computer's.
- **Say what you want, get the command.** "Find the biggest files here" turns into a command typed at your prompt, for you to check.
- **Your secrets stay with you.** Text leaves your computer only when you ask, and passwords, keys and tokens in the usual forms are blanked out first.

## Run AI assistants and see who needs you

Open Claude Code, Codex, Gemini CLI and others in a tab with one click. Each tab tells you how things are going: a ring while the assistant works, a yellow dot when it is waiting for your answer, a green one when it is done. No more checking tab after tab.

`Shift+Enter` starts a new line, so long messages are easy to write.

<p align="center">
  <img src="assets/readme/ai-agents.png" width="860" alt="The AI agents page">
</p>

## Your servers, one click away

Keep your servers in groups, connect through a jump host, forward ports in a small window, and move files by clicking them. A server can have a line of its own to run once you are in, such as `cd /var/www`. Commands you save run with a click, and can ask for a part of themselves first: `docker logs {?container}`. Long jobs keep running when the Wi-Fi drops, and the tab reconnects by itself. Mosh, telnet and serial ports are there too.

Graphical programs on a server can open their windows on your screen (X11 forwarding). Turn it on in the SSH profile, on the **Advanced** tab, and only for servers you trust. It needs an X server on your computer: XQuartz on macOS, or XWayland, which Wayland desktops on Linux normally have. Programs that speak only Wayland are not forwarded.

<p align="center">
  <img src="assets/readme/ports-window.png" width="520" alt="Adding a port forwarding">
</p>

Passwords live in an encrypted vault. A new or changed server key is never accepted silently.

## Switch on what you need

Extras are off until you turn them on in **Settings → Plugins**:

| Extra | What it does |
|---|---|
| Server load | Load, CPU, memory and disk of the SSH server in the status bar (Linux servers) |
| Confirm before closing | Asks before a tab, or all tabs, are closed |
| Automatic sudo password | Types the vault entry named `sudo` when sudo asks |
| One-time codes | Types the code for a two-step login from the vault |
| Backups of settings | Keeps the last twenty dated copies of your settings |
| Keep scrollback on clear | Clear moves the screen into history instead of erasing it |
| Control from agents (MCP) | An agent can list and read your terminals, and needs your yes each time it types |
| Read aloud | Speaks the selected text with your system's voice; on Linux it needs `espeak-ng`, `espeak` or Speech Dispatcher |

You can also add your own plugins, written as WebAssembly. A plugin can do nothing until you allow it.

**Several computers?** Point **Settings → Application** at a folder that Dropbox, iCloud Drive or Syncthing keeps in step, and send your settings, colour schemes and encrypted vault from one to another.

## Fast

Built in Rust as one native program, with no browser inside. It keeps up with floods of output:

| Output, MB/s (more is better) | Tessarum | Ghostty 1.4.0 |
|---|---|---|
| Plain text | 408 | 401 |
| 16 colours | 333 | 309 |
| True colour | 352 | 187 |
| Unicode | 431 | 414 |
| Numbered lines | 264 | 159 |

<sub>Measured on one MacBook Air (M4) in December 2026. Differences of a few percent are a tie, other machines will differ, and this measures output only.</sub>

## Make it yours

42 colour schemes, light and dark that follow your system, tabs on any side, your own shortcuts. In English, Russian and Ukrainian.

<p align="center">
  <img src="assets/readme/color-schemes.png" width="860" alt="Color schemes">
</p>

## Get started

1. **Download** the file for your system above, or pick one on the [releases page](https://github.com/OleksiiShcherbyna/tessarum/releases).
2. **Install.**
   - **macOS** (Apple silicon): open the `.dmg` and drag Tessarum to Applications. The first time, right click it and choose **Open**: the app is not notarized by Apple yet.
   - **Windows:** unzip and run `tessarum.exe`.
   - **Linux:** `sudo apt install ./tessarum_0.2.2_amd64.deb`, or unpack the [`.tar.gz`](https://github.com/OleksiiShcherbyna/tessarum/releases/download/v0.2.2/Tessarum-0.2.2-linux-x86_64.tar.gz).
3. **Turn on AI** (optional). Sign in to [Claude Code](https://claude.com/claude-code) or Codex (`codex login`), or add an API key in **Settings → AI agents**.

Coming from another terminal? `tessarum --import path/to/config.yaml` brings your profiles and shortcuts.

## Good to know

Tessarum is young (version 0.2), so you may meet rough edges. Please [tell us](https://github.com/OleksiiShcherbyna/tessarum/issues) when you do. From version 0.2.2 the app tells you when a new version is out and installs it when you click (**Settings → Application**). It accepts only releases signed with the project's key. The check at start asks GitHub and can be turned off.

To build from source: `cargo build --release -p tessarum`. What changed is in the [changelog](CHANGELOG.md).

## License

MIT. Bundled fonts: Source Sans 3 (SIL OFL 1.1, Adobe) and Symbols Nerd Font Mono; see `crates/app/assets/fonts/NOTICE.txt`.
