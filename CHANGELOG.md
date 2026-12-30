# Changelog

## 0.7.2 (2026-12-30)

- The account on GitHub has a new name, Pitchfork-us. Updates, the page of the project and "Report a problem" go there directly and no longer rely on GitHub leading on from the old name.

## 0.7.1 (2026-12-28)

- The installer is a small program in Rust (`tessarum-get`) in place of `install.sh` and `install.ps1`, so the lines that install Tessarum are new; it also checks the signature of the release. The repository holds no code in other languages.
- Once an update is installed, the app says so plainly and asks you to restart it, also when the settings are already closed. A button restarts it: the tabs open again, and it asks first if a program is still running.
- The answer of the AI stands under the lines it is about, or beside them, and no longer covers the error it explains.
- Server list: names and addresses have the whole width. The star and the pencil come with the pointer; a favorite keeps its star.
- The bar of a production server is tinted red and carries the word in a badge. The red line that ran into the line of the open tab is gone.
- Containers: one container or pod has its own heading with "Back", its name and state; the tabs, what can be done and the text are apart. Failures and warnings in a log are in colour, and a log opens at its newest lines. A container can be restarted, stopped or started from there.
- macOS: when a program in a tab meets "No route to host" in the local network, the app says that the system may not know it yet after an update, and leads to the setting. "Explain the last error" knows this error on every system.

## 0.7.0 (2026-12-28)

- The pictures of the README are drawn anew, all fourteen in one look: a see-through window over a background of light, with clear corners.
- One line installs Tessarum on macOS, Windows and Linux, or brings a newer version: no question of the system about the app, no administrator password (`install.sh`, `install.ps1`). The page of a release shows the lines too.
- A tab you do not see no longer makes the whole window redraw at full speed while its program prints; it catches up the moment you open it. The global shortcut and the blinking cursor do no work while they are not needed.
- After a flood of output the end of a command is always told, to you and to an agent that waits for it. Closing a tab answers an agent or the chat that waited for a command there.
- Containers: a slow cluster is waited for instead of being asked again every ten seconds, the outcome of an action is not lost, and deleting a pod no longer reports "no answer" while the pod is ending. The window keeps its size while lists change.
- `Escape` closes one thing at a time: from a container's log it goes back to the list, and a question about a command closes alone.
- Emptying the global shortcut gives the keys back to the system at once.
- Buttons stand in one order everywhere, Cancel before the action at the right edge. The buttons of a command in the chat are on one line, and text boxes and settings rows line up.
- Linux: a flaw in the D-Bus library (RUSTSEC-2026-0724), by which another program could cut Tessarum off from the bus, is gone with the library. Passwords saved in the system keychain stay where they were.
- A package for the Microsoft Store can be built (Actions, MSIX). Installed from there, the program leaves updates to the Store.
- The containers window is wider and reads its list again every ten seconds.
- One button adds in Settings, Profiles. The welcome card shows the colour schemes in their colours. The pane bar is shorter: Ports and Pin are in its menu. The command palette lists servers before window actions.
- The chat keeps earlier conversations. Where a server does not mark its commands, the chat offers to switch that on in its profile.
- A pod with several containers lets you choose whose log and shell you open; the log of its previous run can be read; a port of a pod or a service can be forwarded to this computer.
- In the server list and beside the strip, the star and the pencil lie inside the server's card, clear of its frame.
- macOS: a screen reader is now told the words of the rest of the window too: settings, panels, dialogs, button labels and the last answer of the chat. It reads them; it cannot press them.
- A one-line command in an answer of the chat can be run from there, after you have read it and said yes. What it prints goes back to the chat, with secrets hidden, and the answer goes on from it. The terminal must be at an empty prompt with marked commands.
- The containers window shows the deployments and services of a cluster. A deployment can be restarted and given one replica more or less, after a question; a service can be described and read as YAML.
- A long command in the commands menu and a long address in the list of profiles end in "…".
- Where `docker` or `kubectl` is not on this computer, the containers window says why one may be looking at the wrong one, and leads to adding the server.
- The containers window says a container's state and health in Russian and Ukrainian.

## 0.6.0 (2026-12-26)

- The strip's list of servers opens beside the category you press, and pressing another category goes straight to it.
- Long server names and addresses end in "…" instead of being cut through a letter; in the narrowest panes the name and the three dots stay, and everything else is behind them.
- Names in questions and messages stand in quotes, not in backquotes.
- A stopped container offers Start in the right words in Russian and Ukrainian.
- A pane too narrow for all its buttons shows three dots that open the rest.
- Row height in three steps (Settings → Application): compact, comfortable, spacious.
- The server list: categories fold and say how many they hold; Docker, Kubernetes, the assistant, runbooks, changes and settings are under it, and while it is kept open they are not repeated in the top bar. It folds into a strip with a named button for each category, which opens its servers beside it. Whether it is kept open and folded is remembered.
- The containers window shows published ports and health, switches the cluster and the namespace, and reads an item without touching it: overview, log, events, `inspect` or YAML (secrets blanked).
- **Explain the last error** (command palette, or **Why?** on a closed connection): what a known SSH, DNS, Docker, Kubernetes or port error means, its likely causes, and commands that only look. Nothing is run for you.
- The status bar says where the pane in front is: the folder, the Git branch, the Kubernetes context and namespace and the Docker context of this computer, and PRODUCTION for such a server.
- **Diagnostics report** (command palette): version, system and what is switched on, with no names, addresses or secrets; shown to you before you copy or save it.
- Three more looks, picked as colour schemes: **graphite**, **cloud** (light) and **slate**.
- In the light look, red, yellow and green words and marks are now dark enough to read.
- The chosen tab has a line in the accent colour. Production servers say PROD in the server list.
- Command palette: what you ran last is listed first, the keys it takes are written under it, and it can switch between the light and dark look.
- Dialogs have their buttons at the right.
- SFTP: the path says it is the server's, and each folder in it can be clicked.
- With no saved servers, the server list offers to add or import one.
- **Containers and pods** (command palette): Docker and Kubernetes of this computer or of the server in front, with a shell, logs, and restart, stop or delete, each asked about first.
- SFTP shows this computer beside the server, and asks before an upload writes over a name that is there.
- Connections can be marked as favorites, kept at the top of the server list.
- From the keyboard: open the server list (Cmd+Shift+E, or Ctrl+Shift+S) and walk it with the arrows; move the divider of a pane (Cmd+Ctrl+arrows, or Alt+Shift+arrows).
- The settings pages are aligned to the left again.
- The grey of comments and suggestions can be read in every colour scheme, also in a see-through window.
- In an answer of the AI, each command of a block has its own Copy and Type at prompt.
- "Paste new lines as spaces" leaves the lines alone when a comment in one would swallow the commands after it.
- **Run a command on the servers of this tab** (command palette): the answers side by side, servers that said the same put together. A command that deletes, stops or restarts is asked about once more.
- "Agents: what each is doing" also says how much each has changed since the last commit.
- AI chat: a switch sends the end of the active terminal with each question, secrets blanked out. Off until you press it, and off again at the next launch.
- The first time you open a server, a card says what can be done there: its files, the production mark, command blocks. It is shown once.
- Command blocks on SSH servers with bash or zsh, without editing anything there: switch it on in the profile. Also in a session kept on the server, where it needs tmux there; the history of such a session comes back after a reconnect.
- macOS: with blur switched on, the four corners of the window no longer show pale wedges.
- A program or server could freeze a tab by asking for more keyboard modes than are kept.
- A stream of combining marks can no longer grow one cell until the memory is gone: a cell holds
  32 at most.
- The terminal engine has no unsafe code left, and the vi mode and pattern search it never used
  are gone.

## 0.5.0 (2026-12-25)

- Security: a command from a model is never run by being typed at the prompt. Control characters are dropped; several lines go in as one paste, or are asked about where the shell cannot hold them together.
- A settings file with an error in it is no longer written over when a setting is changed. Dated backups are on by default. A setting this version does not know is reported and the rest of the file is used.
- An upload over a file on a server keeps its permissions and links, and the old file stays until the new one is in place. A continued transfer checks the start of the file too.
- The question on production also covers `terraform destroy`, `git push -f`, `git reset --hard`, `DELETE FROM`, `find -exec rm`, `curl | sh` and more; a plugin's input is asked about too, and an agent's request says when the server is production.
- More forms of secrets are blanked out before text goes to a model; settings such as `max_tokens` are no longer blanked.
- A model's answer that was cut off or ended in an error is shown as failed, not as the answer.
- Accents written as separate characters (file names from macOS, `й`, `é`) are shown.
- Buttons are reached with Tab (Shift+Tab goes back) and pressed with Enter or Space, wherever the terminal does not have the keyboard. In a confirmation question the safe button is chosen first.
- A settings file changed by another window or an editor is read again instead of being written over. A second program started while one runs no longer writes over its open tabs.
- The SSH settings page lists profiles with their addresses and has "Reset to defaults". Gaps and corners follow one scale. The macOS build is for Apple silicon only.
- The command palette shows shortcuts. Hints and status colours read better in the light look. A production server's pane has a red line along the top.
- `Include` in `~/.ssh/config` is followed.
- Programs that ask are told when their pane gains or loses focus.
- Warnings and errors are written to `tessarum.log` beside the settings file.

## 0.4.1 (2026-12-25)

- The list of profiles opens under its button, not in the middle of the window.
- A see-through window no longer shows bright stripes around the text and between panes; panes of a split are divided by one thin line.
- Starting an AI agent on a server with an API key no longer holds the window until the server answers.
- Fixed the window freezing when an SSH connection was lost or could not be made: the pause before each new try, up to 30 seconds, was waited out on the window's own thread.
- In narrow panes the port forwarding window, the search bar, the file list and the commands menu keep their buttons and names readable.
- Search in a long history with very many matches now finds the newest ones; before, it stopped at the oldest ten thousand.
- Search across all panes looks through them at the same time.
- A tab with many panes and long histories no longer freezes while the window or a divider is dragged: slow panes wrap their history once, when the dragging stops, and several of them at the same time.
- The record of open tabs is written to the disk only when it changed.
- Removed the strip that kept a command at the top of a long output: during `ssh` it stayed for the whole session, covering a line.
- Errors and warnings are coloured (`command not found`, `error:`, `WARNING` and the like) in output that has no colour of its own; switched off under Settings, Terminal.
- Removed the coloured marks beside commands: selecting text copies what is needed, and the marks were in the way. Jumping between commands, copying the last output and Explain on a failed command stay.

## 0.4.0 (2026-12-24)

- Security: a server key marked `@revoked` in `known_hosts` is now refused (only revoked authorities were).
- Security: a server in tmux mode, or a plugin allowed to type, could make the program take memory without limit.
- macOS: a first support for screen readers. VoiceOver is told the tabs, the lines of the terminal with the cursor, and the question or notice on screen. The rest of the window (settings, panels, buttons) is not told yet.
- Fixed: in a narrow pane (beside the chat, the changes or a runbook) the strip above a server no longer loses the server's name.
- Security: the question before an agent or a paste sends text now shows characters that turn the reading order around or take no room (they could make a command read otherwise than it runs); such a paste asks first.
- Security: a received file no longer keeps those characters in its name, or a name Windows takes for a device (`CON`, `COM1`).
- Fixed: a program on this computer could fill the memory through the agent (MCP) port without knowing its token.
- Input methods (Chinese, Japanese, Korean, dead keys), off until switched on under Settings, Terminal.
- "Agents: what each is doing" (command palette) lists the agents, the ones waiting for you first; choosing one shows it.
- "Compare the servers of this tab" (command palette) reads each SSH server of the tab and asks the model what differs. Nothing is changed on them.
- While you read back through a long output, the command it belongs to stays at the top; a click goes to it.
- "Make a runbook from this session" (command palette) saves the commands that worked, without secrets.
- bash 4.4 and newer (not started as a login shell) marks its commands without setting anything up, as zsh does.
- Cmd+click (Ctrl+click elsewhere) on `file:line` in a local terminal opens the file in your editor at that line.
- Search command history (Cmd+Shift+R, Ctrl+Shift+H elsewhere): the chosen command is put on the line, not run.
- Agents (MCP) can run a command and get its exit code and output (`run_command`, asks you first) and read the last command (`last_command`). The question now says which terminal. Secrets are hidden in what agents read.
- A mark beside each command shows how it ended (green, red for a failure, amber while it runs); a click copies what it printed.
- Fixed: after `clear`, or once the history was full, jumping between commands and copying their output took the wrong lines.
- Command blocks work in a new local zsh without setting anything up (Settings, Terminal, Command blocks to switch it off). Jumping between commands, copying their output, Explain on a failed one and command suggestions come with it; your shell files are not changed.
- Security: the history of suggested commands no longer keeps a command with anything that would be hidden from a model, such as `sshpass -p` or `mysql -p`.
- The kitty keyboard protocol: a program that asks for it (Neovim, assistants) can tell Shift+Enter, Ctrl+I, Esc and combinations with Alt and Ctrl apart.
- Wavy, double, dotted and dashed underlines, in their own colour, are drawn as such instead of as one plain line.
- Building from source on a Mac: `TESSARUM_PGO=1 cargo xtask mac` makes a profile-guided build, whose emulator on its own is about 5 to 35% faster (measured on an M4).
- Windows: Ctrl+C stops programs also when Tessarum was started from a program that had switched it off, such as Git Bash.
- The emulator takes heavy output about 1.4 to 2.4 times as fast (measured on Linux, apart from the terminal device): history lines reuse the memory of the lines they push out, coloured lines are packed straight from the text, and plain ASCII is copied as it arrives. A full 100,000-line history takes a few megabytes more.
- Fixed: a paste or typing into a program that was not reading (a busy one, a stalled network, a serial line held by flow control) could freeze the window. Local shells, telnet and serial ports now write from a thread of their own.
- Fixed: closing a tab whose background program kept the terminal open left its threads and the terminal behind.
- Fixed: a flood of output over SSH, faster than the screen could take it, filled the memory without limit; at most 8 MB now waits, then the server does.
- Fixed: a trz/tsz transfer could be made to fill the memory by the far side; a transfer that failed left a half file under the real name; a ZMODEM transfer could overwrite a `.part` file that was already there, and failed on long non-Latin file names.
- Fixed: a long list of containers or pods was not shown at all.
- Fixed: a long answer of the AI chat could stall when the assistant's program wrote a lot of messages; a program asked for a command is now ended when it does not answer, or when the window closes.
- Fixed: programs started for links, files, editors and new windows were left behind as finished processes (macOS, Linux).
- Fixed (Windows): a shell that ended is noticed, and its pseudo-console is closed.
- A serial paste is no longer cut off when the line is slow.
- The build and check scripts are Rust now: `cargo xtask packages`, `frame` and `gui-check`.
- Fixed: "Check for updates" no longer waits up to ten minutes when the releases page does not answer; it says so after about 20 seconds.
- Fixed: the window closes at once. It used to stay on the screen until the background work (the search for containers and pods, the check for updates, file transfers) had ended.

## 0.3.0 (2026-12-23)

- The AI chat is switched on and off under Settings, Plugins, where you also choose who answers in it and with which model; a choice made in the panel is remembered.
- The chat lists models with their versions. With an API key the provider's own current list is asked for; Codex's list is the one it keeps itself.
- The Commands menu is sorted into categories that fold: Kubernetes, Docker, Linux, Ansible, AWS, Azure, Google Cloud, Git, with ready commands that only look, Your own commands join them by their program or by the category you pick. Categories can be added, renamed, removed and brought back, and every command, ready ones too, changed or removed in the settings. A press anywhere else closes the menu.
- The chat writes its answer as it comes and can be stopped; the selected text or the output of the last command can be attached (secrets hidden); the conversation is kept for the next launch.
- Fixed: Claude Code started by the app still had the connectors of your account as tools; they are now switched off.
- The Commands menu has a search, and on a server shows first the categories it has programs for.
- A failed command offers to explain what went wrong; dangerous kubectl and helm commands in a production context ask first; sessions on production servers can be recorded by themselves.
- Scrollbars are thinner, come softly when you scroll or point at a list, and fade away.
- Buttons that sit in a row in the settings have room between them.
- Coloured lines take about a tenth of the memory they did in the scrollback (35-50 MB instead of 330-400 MB for 100,000 long log lines, whatever their alphabet), and floods of them are faster.
- A panel of changes (the untracked notes and settings of assistants, such as `.claude`, stay folded away): what differs from the last commit in the folder of the tab (on this computer, or on the server over SSH), file by file, kept up to date while an agent works.
- A profile can take its password or key passphrase from 1Password (`op://vault/item/field`) or Bitwarden (`bw:item`).
- Agent tabs show the git branch of their folder and the ports their programs listen on.
- Agent tabs restored at launch go on with their last conversation (Claude Code, Codex, opencode; `resume` in `[agents.<id>]` for others).
- Session player: recordings play back in a tab (pause, speed, seeking), with a search through all of them and a summary by the model of what was done.
- Runbooks: Markdown files whose commands run one at a time by button, with blanks asked once (the book button beside the chat, or the palette).
- macOS: the window buttons no longer jump while the window is resized.
- Servers can also come from a Tailscale network and from an Ansible inventory (INI or YAML).
- Take the list of machines from AWS, Azure or Google Cloud (Settings, Profiles, From a cloud), with AWS Session Manager as a choice.
- Import servers from PuTTY (registry export), MobaXterm (sessions file) and CSV: Settings, Profiles, Import.
- File transfers wait in a queue instead of running over each other, and show their speed and the time left.
- Files on the server can be edited in your editor (each save is sent back), renamed and given other permissions from the file panel.
- Option-click (Alt-click) moves the cursor in the line you are typing.
- AI chat in a panel on the right (the button beside the settings, or "AI chat" in the command palette). Pick who answers, a signed-in Claude Code or Codex or a provider whose API key you stored, and the model. Only what you type there is sent; a command in an answer can be copied or typed at your prompt, never run by itself.
- The menu of quick commands is as wide as what is in it, and a long list goes in two columns.
- Resting the pointer on a button with only a picture now says what it is: the buttons above a pane (with a line on what each does), the tab bar, search, the list of servers and the delete buttons.
- The menu of quick commands is compact: one line for each, the names in a column and the commands highlighted beside them. The list in the settings highlights them too.
- Messages of SSH and SFTP (connecting, passwords and questions about server keys, security keys, port forwarding, errors) are in Russian and Ukrainian too, and the common reasons a connection fails are said in words.
- Fixed (Windows): a console window opened beside the program, and closing it closed the program.
- Fixed: in a narrow window a long quick command in the settings was squeezed into a thin column; its name now takes less room.
- Fixed: a quick click or a tap on a touchpad could leave one cell selected.
- Fixed (Linux and others): with a Russian, Ukrainian or other non-Latin layout active, shortcuts did nothing, Ctrl+C among them.
- Security (Windows): a file name from a server such as `C:name` can no longer place a download outside the Downloads folder.
- Fixed: an AI answer that arrived after its question was cancelled could still be shown, or its command typed at the prompt. In the server agent, an answer about an earlier task could appear under a new one.
- Fixed: with "Confirm before closing" on, a tab whose shell ended while the question was open shifted the others, and "Close" then closed a different tab.
- Fixed: a link written right after Russian or other non-Latin text (`см:https://…`) did not open when clicked near its start.
- Fixed: in the light look the text shown before a paste stood in a black box.
- Fixed: a long name of a saved command was cut in the middle of a word in the menu of commands, which now ends such a name with dots.
- Fixed: in a small window the settings file was squeezed to a few lines and one of its buttons was cut off.
- Fixed: the tab position and tab width lists are translated, and hosts from `.ssh/config` are listed in the settings without "(.ssh/config)" after each.
- Security: a known server that shows a key of another type (say RSA where Ed25519 is remembered) now gets a warning of its own instead of the question asked about a new server. The remembered type is asked for first, so a server with several keys is recognised.
- Security: more secrets are blanked before text is sent to a model (`DB_PASS`, `MYSQL_PWD`, `requirepass`, `sshpass -p`, `mysql -p…`, password hashes), and the server agent blanks output before cutting it.
- The warning about a dangerous command also notices `userdel`, `kill`, `find -delete`, removing packages, `ufw disable` and `crontab -r`.
- Fixed (macOS): the red, yellow and green window buttons jumped when switching tabs.
- An agent on the server (the Agent button above an SSH pane, or the palette): write a task, and the model proposes one command at a time. Each runs only when you press the button, on a channel of its own, and what it printed goes back to the model with secrets blanked out. Commands that delete, stop or restart are marked.
- Security keys (YubiKey and other FIDO2 keys): on macOS and Linux a key file made with `ssh-keygen -t ed25519-sk` or `ecdsa-sk` now signs in directly, with no SSH agent. Tessarum asks for the PIN if the key requires one and tells you when to touch it. On Windows such keys work through the SSH agent (`ssh-add`).
- SSH certificates. A key file with a certificate beside it (`id_ed25519-cert.pub`) and certificates held by the SSH agent sign you in. A server that shows a certificate signed by an authority from an `@cert-authority` line of `known_hosts` is trusted without asking.
- An agent can work in its own copy of a project (palette, "Agent in its own copy of the project"): a git worktree beside the repository on a new branch, so two agents do not write over each other. Nothing is removed for you; `git worktree remove` when you are done.
- System notifications while the window is not in front: an assistant waits for your answer or has finished, a long command ended, or a program asked to say something (OSC 9 and OSC 777). Settings, Terminal. On macOS they appear under the name Script Editor; Linux needs `notify-send`.
- The pin icon is drawn with the same thin line as the icons beside it.
- In a light look the shadows under menus and dialogs, and the dimming behind a dialog, are much softer.
- Fixed: the light and dark buttons on the colour scheme page often changed nothing. "System" on a light computer and "Always light" now give the light scheme unless you chose another one for light, and "Always dark" works when your main scheme is a light one. The page opens on the side in use and previews it.
- Fixed: running containers disappeared from the lists after any change of the settings.

## 0.2.3 (2026-12-22)

- The made-up sample servers are no longer added, and the palette command that added them is gone. Those already in your settings stay until you delete them.
- Russian and Ukrainian: the rest of the command palette is translated, and the buttons under the settings file are no longer cut off.
- Fixed: AI agents, local shells and containers were listed under "Imported from .ssh/config". The agents have their own heading, and the rest are under "On this computer".
- Find in all tabs (palette, Ctrl/Cmd+Shift+P): the matching lines of every pane in one list; a click goes there with the words marked.
- A saved command can have blanks: `docker logs --tail {?lines} {?container}` asks for them, shows the command as it will be typed, and runs it once all are filled.
- Fixed: while the question about a command on a production server was open, typed keys still reached the terminal.
- An SSH profile can have a line that is typed once connected, such as `cd /var/www` or `sudo -i` (profile, General). In a session kept on the server it runs when the session is made, not on every reconnect.
- The starting folder and the environment are no longer offered for SSH and mosh profiles: they were never sent to the server.
- Every floating window looks the same: menus, the lists of the selects, port forwarding, search, dialogs and the AI card have the dark surface and thin line of the server list.
- The menu of saved commands is as dark as the server list, with the same thin line around it.
- A message says so when a paste of several lines was put on one line by the setting that turns line breaks into spaces.
- In a narrow pane the buttons above an SSH session (Check server, SFTP, Ports, Pin) stay in reach: the name is cut instead of pushing them off the edge.
- Buttons in the dialogs, the search bar and the settings have the same rounded look as the rest.
- Long names no longer run into their neighbours in the menu of saved commands and in the list of profiles, and the cross of a message keeps clear of its text.
- A suggested fix that comes with an explanation is shown as written, not as one block of code.
- The menu of saved commands is drawn over the terminal instead of under it, where it could hardly be read, and scrolls when the list is long.
- Long names in the server list are cut at the edge instead of wrapping into the next row, and servers from `.ssh/config` are listed without "(.ssh/config)" after each name.
- macOS: the red, yellow and green window buttons are in the middle of the tab strip.
- The server list marks the server in front with the soft fill alone, without the bar beside it.
- The cross on a tab is smaller and in the middle of its round highlight.
- The lightbulb above an SSH pane is now a button that says Commands, and it is shown only when you have saved commands (Settings, Quick commands). Each saved command is also in the command palette as "Run: name", which works in local terminals too.
- Downloads are smaller: releases are built with full link-time optimisation (on Linux the program went from 59 to 49 MB).
- Check server (the button above an SSH pane, or "Server: what is wrong here?" in the palette) reads load, disks, memory, failed services, the busiest processes and recent errors from the server, and the model says what is wrong. Only reading commands are run.
- A profile can be marked as a production server: it is red in the list and above the pane, and a command that deletes, stops or restarts something is asked about before it runs. It looks at the line you are on, so a script or an alias gets past it.
- "Open all" beside a group opens its servers (up to 8) side by side; with broadcast on, one command goes to all of them.

## 0.2.2 (2026-12-22)

- Explain, Fix and Ask AI in an SSH tab tell the model which system the server runs (asked from the server with `uname` and `/etc/os-release`), not the system of your computer. A selection of up to 24,000 characters is sent, so a long log fits.
- Settings, Application has the sync folder with buttons to send and get, which so far were in the config file and the command palette.
- A welcome card the first time Tessarum is opened: your servers (with import from another terminal), colours and AI. The command palette opens it again ("Welcome screen").
- Updates from inside the application. It asks GitHub at start whether a newer version is out (Settings, Application, can be turned off) and installs it on your click; it starts with the next launch. Only a release signed with the project's key is accepted. A copy installed from the `.deb` package cannot replace itself. Versions before 0.2.2 have to be updated by hand once.
- A pinned server list no longer covers the terminal: the panes move beside it, sliding there without redrawing the programs in them on every step.
- The server list marks the server of the pane in front with a bar and a soft fade of the accent colour. Names without an address line up with their icons.
- The filter of the server list and the other fields of the window have rounded corners, like the rest.
- Settings pages start beside the side bar instead of floating in the middle of a wide window.

- X11 forwarding: windows of graphical programs on an SSH server appear on your computer (`forward_x11 = true`, or the switch on a profile's Advanced tab). Needs an X server here (XQuartz on macOS). The server gets a made-up display key; the real one never leaves your computer. Tested against the test SSH server, not yet with a real X server.
- Read aloud (Settings, Plugins, off by default): a Read button by selected text and palette commands speak it with the system's own voice. Escape stops it.
- Settings, Plugins lists only what can be switched on and off. The "Built in" entries and the switches of features that do not exist yet are gone.
- Every switch in the settings looks and moves the same (three were of another kind).
- Fixed: agents such as `claude` were not found when Tessarum was opened from the Dock or a desktop menu, so Settings, AI agents was empty.
- Settings, AI agents says who answers Explain, Fix and Ask AI right now.
- Fixed on macOS: the shell is started as a login shell, as other Mac terminals do. When Tessarum was opened from the Dock, programs installed with Homebrew were "command not found".
- The card in the lower right corner ("Not a command. Ask AI what you meant?" and "Command failed") is gone. It appeared by itself and stayed while the words were on the screen. Explain and Fix now appear only next to text you select; the palette commands still work.

## 0.2.1 (2026-12-22)

- Explain and Fix have an arrow beside them that opens a small box: describe the problem or what you want done in your own words, then ask.
- Buttons that belong together are drawn as one block, rounded outside and straight where they meet.
## 0.2.0 (2026-12-22)

Tessarum is now an AI terminal that works with the subscription you already have, shows what your assistants are doing, and takes in output a lot faster.

- Passwords, keys and tokens are replaced with `[hidden]` in terminal text before it is sent to a model.
- The answer card takes a follow-up question.
- Tabs show what an assistant in them is doing: working, waiting for your answer, or finished.
- Explain, Fix and Ask AI can use a ChatGPT subscription without an API key, through the Codex CLI (`codex login`), as they already use a Claude one through Claude Code. Choose the provider in Settings, AI agents.
- Shift+Enter starts a new line in Claude Code and at shell prompts that take it, instead of sending; Alt (Option)+Enter does so everywhere.
- Interface fixes. Titles on narrow tabs no longer run under the shortcut number. The command palette, the tab menu and the search switches are readable in light mode, and "Always light" picks the light scheme. Dialogs keep to their width, fit a small window and no longer let presses through to the tabs and panes behind them. The tab menu opens under its tab and scrolls when the window is short. The palette list follows the highlight. A paste goes to the pane it was asked for. Closing a tab drops its file and port panels. Escape closes the passphrase question, quick commands and the port window. Settings rows, the file panel and the connection strip fold in narrow windows and panes. With tabs on the left, right or bottom the macOS window buttons no longer lie over the content. Many more texts are translated into Russian and Ukrainian.
- Faster output, most of all on macOS. The thread that reads a local shell asks again for a few microseconds before it sleeps: a pseudo-terminal hands over about 1 KB at a time, and waking up for each piece held a flood to about three quarters of what it can carry. Coloured and non-Latin lines are gone through once instead of several times, and the scans for picture and shell-integration sequences no longer stop at every `ESC`. On a MacBook (Apple M4, 230x60) plain ASCII went from about 270 to 410 MB/s, 16 colours from 200 to 330, true colour from 210 to 350, Unicode text from 235 to 430, numbered lines from 170 to 265.
- Long runs of coloured lines go straight into the scrollback, like plain ones. On a Linux test machine a session takes 16-colour output about 20% faster (49 to about 60 MB/s) and true-colour output about 15% faster (52 to 60); not yet measured on macOS.
- Fixed: `CSI b` (repeat the last character) after ordinary text could repeat the wrong character.
- Fixed: after scrolling with a background colour set, a long run of lines could lose the colour left on the blank line under it.
- Fixed: bytes from `0x7F` up right after `ESC` (broken or binary output) could show the following text differently from what the terminal protocol asks.
- `TESSARUM_STATS=1` makes a terminal started from a shell print, every 16 MB of output, where the time of receiving goes: the reading thread in `read` or waiting for room, the parser asleep, waiting or busy. For finding what limits speed on a given machine.
- Pasting several lines no longer asks for confirmation when the program has asked for bracketed paste (shells, editors, AI assistants): it gets the text as one paste and runs nothing by itself. The question stays for control characters, a faked end of paste, and programs without bracketed paste. The question window is wider and scrolls for long text.
- Reading the connection and parsing it now run on two threads. A pseudo-terminal hands over only about 1 KB per read on macOS, and the reader used to parse each piece before reading again, so the program on the other side waited. Now one thread only reads into a mailbox (at most 8 MB pending, then the program waits) and the parser takes everything that has arrived in one piece, which also lets long runs of lines take the direct road into the scrollback. File transfers (ZMODEM, trzsz) read through the same mailbox, so they see the bytes in order.
- Lines of plain text (any character of the basic plane, wide ones included, default colours) in the scrollback are stored as 2 bytes a character instead of 24 and turn back into cells only when something writes to them. A file shown with `cat` goes through a session at about 400 MB/s (120 before) with the history growing.
- A short line in the scrollback no longer keeps the big buffer of the long line that was there before it, so the memory saving for short lines also holds after long output, and new lines are no longer written into cold memory.

- A long run of plain lines (a file shown with `cat`, a long listing) goes straight into the scrollback instead of being drawn on the screen and moved off it; only the last screenful is drawn. Colour and style sequences, box drawing, braille and wide letters take the fast road too. Checked against the general road on random floods. In the emulator alone, scrolling text went from about 55 to 220-280 MB/s and numbered lines from about 30 to 115-155 MB/s.
- Output keeps getting faster: plain ASCII is written into the screen as one slice per line and lines moving into the history are copied without per-cell checks. In the emulator alone plain text without scrolling reaches about 400 MB/s and scrolling text about 150 MB/s (from 100 and 55 at the start of this work).
- Scrollback takes a fraction of the memory for ordinary output: a line that goes into the history keeps only the cells up to its last used one. 100,000 lines of short output went from about 280 MB to about 30 MB, and fast output no longer slows down as the history grows (short lines with a full history: 30 to 80 MB/s). Covered by a test that runs 200 random sessions with resizes, scrolling and the alternate screen with and without it and compares every cell.
- Faster output: plain text (letters, digits, Latin and Cyrillic) and line breaks are written into the screen directly instead of one character at a time through the parser, the five scanners over every read use a vectorised search, and the emulator is now our own copy of the screen model (so it can be tuned). Plain text without scrolling went from about 100 to about 300 MB/s, scrolling text from about 55 to 90-160 MB/s in the emulator alone. Colored text is not faster yet. A Cyrillic letter cut in two by the end of a read no longer loses the next character.

- Random-input tests for every parser of data from the network or a program (picture sequences, shell marks, file transfers, telnet, Mosh); none can panic or hang. Picture parsing now leaves other string sequences alone and uses at most 64 MB while drawing a Sixel.

- Pictures in the terminal: the Kitty graphics protocol (PNG and raw pixels, chunked, with queries answered, place and delete by id), inline images (PNG, JPEG, GIF) and Sixel. Pictures live in cells and scroll and clear with the text. Files named by the far side are never read; sizes are capped. Checked in a real window with all three.
- More windows: `Ctrl+Shift+O` (`Cmd+N`) and Open in new window in the tab menu start another window with its own tabs. It leaves the saved session, the global shortcut and the agent connection to the first window.
- Settings open with `Ctrl+Shift+,` on Linux and Windows (listed in the shortcuts table).

- Frames of text-mode programs (file managers, container and system monitors, editors) no longer break: box-drawing and block characters are drawn as shapes that fill the cell exactly, so lines meet at corners and between rows, rounded corners are smooth, and shades and half blocks line up in any font.
- With many tabs open they get narrower instead of pushing the new-tab, menu and settings buttons out of the window.
- The search count ("no matches") no longer wraps over the buttons, and is translated.
- The installed fonts are read once instead of twice.

- Quick window shortcut: set `quake_hotkey = "ctrl+Backquote"` under `[window]` (any combination such as `cmd+shift+KeyT`) and that shortcut, pressed in any program, hides the window or brings it back. Works on Windows, macOS and X11 (Wayland does not allow global shortcuts). Checked on a real X11 window: the first press hides it, the second shows it.

- Mosh, written from the protocol up in pure Rust (new crate `term-mosh`): a `mosh` profile signs in over SSH (keys, agent, password, host key checks as for `ssh`), starts `mosh-server` there and then talks to it over UDP, encrypted with AES-128 OCB. The connection survives Wi-Fi changes, sleep and packet loss. `mosh-server` must be installed on the server. Profile settings: the SSH ones plus `mosh_server` and `mosh_locale`. Checked against a real `mosh-server` 1.4.0: output arrives, typed input comes back, resizes are accepted.

- Docker containers and Kubernetes pods: running containers (`docker ps`) and pods (`kubectl get pods`) are offered as profiles (`docker: web`, `k8s: api-7d9`) that open a shell inside them. The lists are looked up in the background at start (two seconds at most each, so a stopped daemon or an unreachable cluster never holds the window up) and again with "Find containers and pods" in the palette.

- Suggestions while typing: the rest of a command you ran before shows in grey after the cursor, and the Right arrow accepts it. It needs command blocks (the shell must mark its prompts). Commands that look like they hold a secret (password, token, key, a leading space) are never kept; the list lives in a private `history` file next to the config. Setting: Terminal, "Suggest commands while typing".

- Agent forwarding (`ssh -A`), off unless a profile sets `forward_agent = true`: the server can then use your local agent while you are connected. The agent is never forwarded to jump hosts, and a server that opens an agent channel without being asked is refused.

- Sync through a folder: set `sync_folder` in the config file to a folder that Dropbox, iCloud Drive, Syncthing or a share keeps in step, then use "Sync: send settings to the folder" and "Sync: get settings from the folder" in the palette. The settings, your colour schemes and the encrypted vault travel; saved tabs and host keys do not. A synced settings file is checked before it replaces yours, the old one is backed up, and a vault already in use is never replaced.

- Session recording: "Start or stop recording" in the palette writes what the program prints to `recordings/<profile>-<time>.cast` (asciicast v2, owner-only file) and shows a Recording chip with Stop. What you type is never recorded, so passwords stay out of the file.

- SSH agent: the Windows OpenSSH agent (named pipe) and Pageant are used on Windows, and a profile can name its own agent with `identity_agent = "<socket or pipe>"` (a password manager's agent, for example). `IdentityAgent` in `~/.ssh/config` is read too, and `IdentityAgent none` turns the agent off for that host.

- Shells found on the machine are offered in the picker and the palette: the programs of `/etc/shells` on Linux and macOS; PowerShell, Windows PowerShell, Command Prompt, Git Bash and every WSL distribution on Windows. A profile of your own with the same name wins.

- A long command that ends in a tab you are not looking at marks that tab with a dot (and bounces the dock icon if that is on). Command blocks must be set up. Setting: Terminal, "Tell me when a long command ends".

- Links: Cmd+click (Ctrl+click on Windows and Linux) opens a web address in the output, also explicit links (OSC 8). Only http, https, ftp and mailto open; the address is checked for control characters, and on Windows it no longer goes through `cmd`.

- Command blocks: with shell integration marks (OSC 133) the window knows each command, its output and exit code. Jump between commands (Cmd+Up/Down, Ctrl+Shift+Up/Down), copy the output of the last command, and a failed command shows a chip with Explain and Fix that use that command and its output. "Set up command blocks" in the palette shows the lines for bash, zsh and fish.

- The Explain and Fix buttons appear right by the end of the selected text, and only after the mouse is let go (not while still selecting).

- Explain and Fix open a card at once ("Thinking…") and fill it when the answer arrives. The answer is laid out as headings, short paragraphs, bullets and code blocks; commands are coloured like in a shell (command, flags, strings, variables, operators, comments), with Copy and Type at prompt buttons (the command is never run for you). Fix shows its command in this card instead of typing it by itself. Buttons and panels are translucent with a thin outline (a true background blur is not available in this toolkit).
- Explain and Fix moved from the top row to the selection: select a line or a piece of output and two small buttons appear next to it (above it, or below when there is no room); only the selected text is sent. With nothing selected the palette commands still use the last lines of the screen. The `claude` program is also looked for where installers put it, since a program started from the Dock has a short `PATH`.

- Explain, Fix and Ask AI work with a Claude subscription: with no API key, the signed-in `claude` program (Claude Code) is used, with its tools switched off and no saved session.

- Explain and Fix are no longer shown twice: they live only in the top row. With a locked vault they ask for the passphrase and go on by themselves; a key set in the environment (such as `ANTHROPIC_API_KEY`) is used too; with no key at all the AI agents page opens with an explanation that a Claude Code or Codex login is not an API key.

- Explain and Fix are in the top row, next to the settings button, for every pane (local ones too), not only in the connection bar of an SSH pane.
- Review pass: shortcuts with the plus key are written and read correctly (`ctrl+plus`), the built-in shortcut table and the installed fonts are worked out once instead of on every redraw, the not-a-command hint reads only the last rows of the screen, and every public item and test module has a doc comment.
- README redesigned with new pictures (ports window, transfer card, hotkeys, application page and the rest redrawn).
- AI on the screen: an Explain and a Fix button in the connection bar and palette commands send the last lines of the screen to the model, which explains what happened or gives one command that fixes it. When the shell says a command was not found, a small hint offers the same, so a sentence typed by mistake (in any language) can become a command. Only these lines leave the computer, and only when you press the button.
- Font: the Appearance page lists the installed fixed-width fonts (and well known ones such as Ubuntu or Arial) in a picker; any other name can still be typed.
- The logo on the Application page no longer blinks (its image was being loaded again on every redraw).
- Releases are published as regular releases and the newest is marked Latest, so GitHub shows them in the sidebar of the repository.
## 0.1.2 (2026-12-21)

- README rewritten: downloads for every system, why Tessarum, highlights.
- The ports window is drawn over the terminal text, solid (it was still being drawn under it), and a click anywhere outside closes it. The same click-outside closing works for the new-tab menu, the tab menu, the rename box, the Ask AI box and its answer, and the command palette.
- The pin icon, in the pane bar and on tabs, stands upright.
- The app icon is flat: one solid colour for the body, the chevron and the cursor, with no glow, gradient or edge sheen.
- OpenRouter is a provider next to Anthropic and OpenAI: one key, many models, some free (names ending in `:free`). The AI agents page has an Ask AI group to choose the provider and model.
- Ask AI a question (command palette): the answer is shown in a card; Ask AI for a command still types the command at the prompt.
- Every settings page now has room under the title line instead of starting right against it.
- Ask AI for a command (command palette): describe what you want in a few words and the answer is typed at your prompt, not run, so you read it and press Enter. It uses the first provider with a key in the vault (Anthropic, then OpenAI) through the same gate as the remote agents; only your description and the name of the operating system are sent.
- The profile picker (new tab menu) is smaller and tighter: a narrower window, a slimmer search field in the same style as the other inputs, denser rows.
- Profiles: you can make groups (a name and Add group), open a new connection of any kind inside a group, and delete a group (its connections move to the top level). Empty groups are kept in the `groups` list of the settings file.
- Hotkeys: every command shows its current shortcut; click it and press the keys to change it, the cross turns it off, Reset brings back the built-in one. A shortcut given to one command is taken from another.
- Window: tabs and window headings; options to hide the tab numbers and the tab close button. Terminal: bell marks on tabs can be turned off, and the taskbar or dock can be asked for attention on the bell.
- 19 more colour schemes (light and dark): Tokyo Night Storm and Day, Rose Pine Moon and Dawn, One Light, Ayu Mirage and Light, Palenight, Synthwave 84, Cobalt2, Zenburn, Oceanic Next, Horizon, Nightfox, Everforest Light, Iceberg, Poimandres, Tomorrow Night, Snazzy.
- Application page: logo, version, Check for updates, links to report a problem, the source and the release notes.
- Switches in the settings glide: the knob slides and the track changes colour.

## 0.1.1 (2026-12-21)

- The servers sidebar that opens when the pointer is on the left edge now closes by watching the pointer itself (off the sidebar, or out of the window), instead of relying on the widget's enter and exit events, which could leave it stuck open.
- The six sample servers of the group Devops are added by themselves the first time this version starts (a marker file keeps them from coming back after you delete them); the palette command stays for adding them again.

## 0.1.0 (2026-12-21)

- SFTP: a click on a file's name opens the system save dialog to choose where it goes; the panel header has Upload files and Upload folder, which open the system open dialog (the drop still works too). Several files and folders go as one transfer. The card at the top shows a soft green bar, then "Done" for a few seconds; if it fails the bar turns red and the reason stays for longer. The ports window and the transfer card are drawn above the terminal text and are solid.
- Transfers show a card at the top of the pane while they run: what is moving, how many files, the percentage and a thin bar. Whole folders can be sent (drop a folder on the window) and fetched (the download button now shows on folders too), with the bar counting the whole tree.
- Ports: the button opens a window to add a forward, with the address fields on one line (listen address and port, an arrow, target address and port), a description, and a choice of Local, Remote and Dynamic. Remote opens a port on the server that leads back here; Dynamic is a SOCKS5 proxy on this computer that goes out through the server. Each forward lists with its note and can be removed.
- A palette command, "Add sample servers (group Devops)", adds six made-up SSH servers to try the sidebar groups with.
- CI: two permissive licenses allowed in the dependency check, a lint that only showed on Windows fixed. Releases are built for Linux and Windows (x86_64) and macOS (Apple silicon).
- The window follows the colour scheme: the line between split panes, and the settings pages, menus, drop-down lists and dialogs are now drawn from the chosen scheme's own background, text and accent colour (they used to stay on the fixed dark or light look unless the scheme was one of those two). The split line is faint at rest and takes the scheme's text colour under the pointer, instead of blue.
- One row, always (macOS): the tabs share the row with the window buttons whatever the settings file says; the "System title bar" switch is gone (the old key is still read and ignored). Before, a missing or older settings file kept the two-row look. Tabs show their shortcut (`⌘` and the number) at the right end.
- Tab buttons: the close and menu buttons on a tab are smaller and faint, and light up with a soft round highlight when the pointer is on them. macOS, tabs in the title bar: a tab can be dragged again. While the pointer is over the tabs the window is made unmovable so the press reaches the tab; over the empty part of the strip it moves the window as before. (New `src/mac.rs`, the only `unsafe` in the app, to reach the system window.)
- Softer, thinner icons: the whole interface now uses one set of thin line icons instead of the heavy solid ones. The tabs share one row with the window buttons by default on macOS (the "System title bar" setting brings the old two-row look back; in the one-row look tabs cannot be dragged, a limit of the system). README pictures redrawn.
- Work that survives a dropped connection: an SSH profile has a new option, "Keep working when the connection drops" (`persist`, on for new profiles). The shell then runs in tmux on the server (screen if there is no tmux, a plain shell if neither), in a session named after the profile and tab. When the connection drops, the tab reconnects by itself (waits of 2, 4, 8 up to 30 seconds, 20 tries) and lands in the same session, with the running task still going. A deliberate `exit` does not reconnect.
- trz / tsz file transfer (new crate `term-trzsz`): the terminal side of a transfer that is only text, so it works through tmux and SSH where ZMODEM does not. `tsz` on the far side saves files into Downloads; `trz` waits for files, which you give by dropping them on the window, the same as for ZMODEM. Base64 mode and plain files only (no directories). Checked against the reference `trz` and `tsz` in both directions with a 300 KB file holding every byte value; that test is skipped when those programs are not installed.
- tmux control mode (new crate `term-tmux`): `tmux = "name"` on a local or SSH profile attaches to (or creates) that tmux session and shows every tmux pane as a tab of its own; new tmux windows and panes appear as new tabs, what you type goes to the pane, and closing the last tab detaches (tmux keeps running). SSH profiles got an optional `command` run instead of the login shell, which is how the SSH case starts tmux. Tested against a real tmux on a socket of its own.
- Control from agents over MCP (`features.mcp`, off by default; new crate `term-mcp`): with it on, the window listens on the loopback address behind a secret token kept in a private file, and `tessarum mcp` (the command to give an agent as its MCP server) connects the agent to it. The agent can list terminals and read what one shows; typing into one waits for your yes in a dialog every time. The listener and the file go away when the switch is turned off. The side panel of saved connections that slides in at the left edge is now marked Built in.
- Backups of the settings file (`features.backups`, off by default): before each save a dated copy goes to a `backups` folder next to the file, the last twenty are kept, and an unchanged file makes no new copy.
- Server load in the status bar for SSH tabs (`features.server_load`, off by default): load, CPU, memory and disk of a Linux server, read every five seconds with a one-off command on a channel of its own (new `SshTransport::exec`, tested against the in-process server). Settings, Plugins also marks dragging a file onto an SSH session (upload) as built in.
- A picture behind the terminal text (Settings, Appearance: `background_image`, a PNG or JPEG path, and `background_cover`, how much of the colour scheme covers it). Pictures need the `image` feature of the GUI library, which pulls in pure-Rust decoders.
- Extra features, two more: type the vault entry `sudo` when sudo asks for a password, and type a one-time code (RFC 6238, secret in the vault entry `totp:<profile>`) when a login asks for it. Each is off by default, works only with the vault open, never answers the same question twice and waits ten seconds before another try. Settings, Plugins now marks input to many sessions, saving output and connecting every restored session at start as built in, because they already were.
- Extra features, off until switched on in Settings, Plugins (`[features]` in the file): confirm before closing a tab or pane, and keep the scrollback when a program asks to erase it (`clear`, `reset`).
- Settings, Plugins page: a list of what other terminals ship as plugins (quick commands, highlight, workspaces, file manager, vault and agents are marked Built in; input to many sessions, save output, server load, tmux, sidebar, one-time codes, sync, MCP, RDP and others are listed switched off and cannot be turned on yet).
- Settings redesigned as a flat page: no panels or frames of another colour. The sidebar has the page colour and is grouped (General, Connections, Tools, Advanced); the page is one centred column with a title, group headings and compact rows (name and hint on the left, control on the right) divided by thin lines. One shared set of controls (`kit.rs`): buttons (main, quiet, bare, danger), fields, lists, switches and badges, coloured from the design tokens in both themes.
- A picture of the whole window (tabs, two panes, coloured output) is drawn by a test from scripted screens, for the README.
- Agents on a server over SSH: the palette command "Agent here (this server)" starts an agent in the SSH pane. A stored API key stays on this computer: the server opens a loopback port (a reverse tunnel through the connection), the agent gets a throw-away token and that address, and the gate in `term-aigate` adds the real key and passes requests to the provider over TLS. `term-ssh` gained `SshTransport::add_tunnel` with a test against a real server connection.
- README rewritten: a centred title, badges, highlights, pictures of the interface (drawn by the real widgets without a display, `assets/readme`), a quick start, and the agents section; the stale status line is fixed.
- New crate `term-aigate`: a gate that checks a throw-away token, swaps it for the real API key and passes the request to the provider over TLS, streaming the answer back. Tested against a fake provider.
- Settings page "AI agents": the agents found on this machine with an Open button, and one field per provider for an API key. Keys are kept in the vault (`ai:<provider>` entries) and given only to the agents that use that provider, as environment variables of the agent's own process. Without a key an agent uses the subscription login it offers itself. `providers = [...]` in `[agents.<id>]` says which keys an agent may use.
- AI coding agents: ten well-known command line agents are offered when their program is on `PATH`, in the profile picker (section "AI agents") and in the command palette ("Agent: ..."). An agent opens in the folder of the pane you are in, in a tab named after it with its own colour. `[agents.<id>]` in `config.toml` adds your own agent, changes arguments, name, colour or environment of a built-in one, or hides it (`enabled = false`). The palette command "Send selection to <agent tab>" pastes the selected text into a running agent and switches to it.
- Hotkeys page lists each command with its name, id and your override.
- Settings pages Plugins (installed plugins, what each asks for and is allowed) and SSH (profiles and hosts from the OpenSSH config).
- Tabs show a grab hand (a closed one while held), as the reference does for its drag handle. Confirmed by the user: with the system title bar the tabs drag; the reference app only lets the tab number be dragged on macOS because the rest of its strip is a window drag region.
- Starship, Powerline and Nerd Font prompts: the separators (U+E0B0 to U+E0BF) are drawn as shapes that fill the cell, so coloured segments meet without gaps or broken glyphs; other private-use icons come from the bundled symbols font, one per cell.
- Drop-down lists and menus are solid whatever the window opacity (the theme background no longer carries it).
- macOS: the system title bar is used above the tabs by default (`window.native_titlebar`, a switch on the Window page, applies at the next start). With tabs in the title bar the system takes a press there as the start of a window drag, which is the likely reason tabs could not be dragged.
- Servers sidebar (the button left of the tabs, or the pointer at the left edge): your profiles by the groups and names you gave them, a filter, click to open, a pencil to edit, "+" to add; it slides in with an animation and can be pinned.
- Only the terminal's own area is see-through; the tab strip, sidebar, menus, dialogs and settings stay solid.
- A held tab is drawn lighter and its tooltip is off; a test drives the real widgets with press and move events and checks the tab changes place.
- Blur behind a see-through window: `appearance.blur` and a switch on the Appearance page, passed to the window when it is created (so it applies at the next start). Works on macOS and KDE Wayland. An earlier attempt with a vibrancy layer covered the whole window on macOS and was dropped, along with its extra native dependency.
- Scroll areas keep a 10 pt gap between the content and the bar, so nothing runs under it.
- The profile picker is a rounded card that fades and slides in; sections have small headings, the chosen line is highlighted, Up and Down move it, Enter opens it, and a hint line sits at the bottom.
- A tab held with the mouse follows the pointer along the strip; the strip itself reports the pointer, so it no longer depends on window-wide events (covered by a test).
- Window transparency: `appearance.opacity` (0.2 to 1) and a slider on the Appearance page; the tab strip and pane backgrounds let the desktop show through.
- Split panes: no frame around the focused pane; the others are simply darker.
- Tabs: the three dots and the cross show only while the pointer is on the tab; the colour line runs along the whole bottom edge.
- Tab menu: "Save as profile" (the pane's profile, with its current folder for local ones, as a new profile) and "New with profile" (opens the profile picker).
- Profiles: the editor has General and Advanced tabs. Advanced holds key files, vault entries for the password and the key passphrase, jump host, forwards, agent, starting directory, environment, colour scheme, and for serial profiles data bits, parity, stop bits and flow control (checked on save).
- Smooth transitions: a small animation clock (`anim.rs`) glides tab hover and divider highlights; it ticks only while something is moving, so an idle window stays idle.
- Settings rows light up softly under the pointer.
- Workspaces: save the open tabs and splits (profiles and folders) under a name, list, open (replaces the current tabs) and delete them on a new Settings page; files live in `workspaces/` in the config folder, mode 0600, names limited to plain characters.
- Speed: an idle window no longer redraws 60 times a second (frames tick only while a pane has output to draw); the progress and ZMODEM scanners no longer copy or window-scan every chunk of output.
- Tabs are 200 pt wide and show the whole title; the three dots and the cross appear over its right end on hover, as in a browser. The tab menu gained "Save output to a file" and "Type into all panes".
- Split dividers: an 8 pt gap with a thin rounded line that lights up under the pointer.
- New commands (palette, `[keys]`, no-conflict defaults): `pane.maximize` (Ctrl+Shift+M or Cmd+Shift+M), `broadcast` typing to all panes of a tab (…+I), `fullscreen` (also F11), `export` the scrollback to a private text file under `exports/` in the config folder.
- Tabs have one short fixed width (150 pt) in every width mode but "dynamic"; they no longer stretch across the strip.
- Quick commands: `[[quick_commands]]` (name, one-line command, Enter or not). A lightbulb button in the pane bar opens them; Settings has a page to add and remove.
- 16 more built-in colour schemes (dracula, tokyo-night, one-dark, solarized-light, gruvbox-light, three catppuccin flavours, rose-pine, github-dark and light, monokai, everforest-dark, kanagawa, ayu-dark, material-ocean, night-owl).
- Profiles: group, tab colour, environment, port forwards and agent switch in the edit form; the list and the picker are grouped; a new tab takes the profile colour.
- Tabs: at most 150 pt wide, the title fades out on the right instead of running under the buttons, hover shows a three-dot menu button and a close cross, a tooltip shows the full title.
- Terminal text padding defaults to 12 points (was 8); SSH pane bars have a grip and the actions on the right.
- SFTP is a dock along the bottom of the pane: header with Refresh, Filter and Create directory, path row, and rows with size, date and permissions.
- Profiles page: default profile for new tabs, a New menu (local, ssh, telnet, serial), click a profile to edit it (form with checks), save, rename, delete.
- Profile picker (the window button next to +): type to filter, recent profiles, groups, Enter connects; typing `[user@]host[:port]` and pressing Enter makes an SSH profile and connects.
- Highlight: `[[highlight]]` rules (regular expression, colour, bold) recolour matching text on the screen without touching the text; the first matching rule wins; a broken rule is reported and skipped. Settings has a Highlight page to add and remove rules.
- Config file page: Save and apply, Reload from disk, Show defaults (loads the default text into the editor), Show config file (opens the folder in the file manager).
- Color scheme page: System / Always dark / Always light (`appearance.theme_mode`), a dark and a light set, search and a sample for every scheme.
- Tabs are narrower (at most 168 pt), with rounded top corners and a short rounded colour line under the title instead of full-width bars.
- Profiles page: filter box, a group for your profiles and one for hosts imported from `.ssh/config`, a kind badge on each row.
- Program icon: a prompt chevron and cursor on a deep blue tile (`packaging/icon/tessarum.svg`, drawn for this project). The window and task bar use it; the Mac app bundle gets an .icns built from `packaging/macos/icon/icon-1024.png`; `packaging/icon/tessarum.ico` is ready for Windows packaging (not yet embedded in the .exe).
- Settings pages have group headings; switches stay readable when off; tabs without a colour show a faint underline.
- Settings rows are flat (title and hint left, control right, no boxes), closer to the reference.
- Screenshot tests: the gallery and settings pages are drawn without a window (software renderer); with `TESSARUM_GOLDEN=1` they are compared with recorded hashes (text rasterises differently per machine, so CI only draws them); `GALLERY_OUT=dir cargo test -p tessarum pictures -- --ignored` writes PNGs to look at.
- Component gallery: `tessarum --gallery` opens one page with the colours, buttons, fields, type scale and a setting row in both themes, with three accents and three corner styles to compare.
- Text weight: `[appearance] font_weight` (light, normal, medium, semibold) and `bold_weight` (semibold, bold, extrabold, black).
- Progress on tabs: programs that report progress (OSC 9;4: package managers, build tools, copiers) fill a thin bar under their tab; busy, error and warning states have their own look.
- Tab width: `[window] tab_width = "fill" | "fixed" | "dynamic"`.
- "Reset to defaults" on the Appearance, Terminal and Window pages.
- Line spacing: `[appearance] line_padding` (0 to 12 points, Settings, Appearance).
- Text padding: `[terminal] padding` (default 8 points, Settings, Terminal) keeps text off the edge of a pane; the pane colour fills the padding.
- A bell in a background tab puts an accent dot on that tab until you open it.
- Menus, dialogs and floating bars are raised layers with large corners and a soft shadow; modal dialogs dim the window behind them.
- Colour scheme preview in Settings, Appearance: the 16 colours, a selection, a cursor, an error and a dim line.
- Notices that report something done (a received file, a sent file) go away by themselves after about 5 to 10 seconds; failures stay until clicked.
- Interface languages: English, Russian and Ukrainian (`[appearance] language = "auto" | "en" | "ru" | "uk"`, Settings, Appearance, Language). Auto follows the system. Settings pages with their hints, the sidebar, search, the tab menu, the connection strip, dialogs, the command bar, the SFTP and Ports panels are translated; the main notices too; messages from the file-transfer engines stay in English.
- Status bar (Settings, Window, off by default; `[window] status_bar`): profile and connection on the left, grid size and state on the right.
- Settings sit on cards (soft lift, hairline edge, radius 8) with more air between them.
- Settings search: a box at the top of the sidebar finds settings by title, config key or section name; a click opens the page. A test keeps the search list and the pages in step.
- Design tokens (`tokens.rs`): the Midnight (dark) and Daylight (light) colour sets, spacing on a 4 px grid and corner radii from the design specification, with tests that every text and accent pair passes WCAG AA. The built-in `dark` and `light` schemes now use these backgrounds, and the tab strip, dividers and accent follow them. Other schemes keep the old derived chrome.
- Light theme that follows the system: `[appearance] scheme_light = "light"` (Settings, Appearance, Scheme in light mode) is used while the system is in light mode, and switches live when it changes. A profile's own scheme still wins.
- Config versioning: `version = 1` in `config.toml` (optional; missing means current). A file with a newer version is refused with a clear message instead of being half understood; the place for upgrades of older files is in place for the first format change.
- JSON Schema of `config.toml` in `schema/tessarum.schema.json` (`tessarum --schema` prints it; a test keeps the file current). Point an editor's TOML support at it to get completion and checks.
- ZMODEM engine (`term-zmodem`, pure Rust): detects a transfer in the output of `sz`/`rz`, receives files into a folder (`.part` then rename, never overwrites, names made safe) and sends files; tested sender to receiver, cancel and dropped connection. The session runs it on the reader thread when `SessionConfig::zmodem_dir` is set. Receiving is on in the app (`[terminal] zmodem = true`, files go to the Downloads folder, the result shows as a notice); when `rz` waits on the far side a bar asks for file paths (separated by `;`) and sends them; Escape or Cancel declines. The bottom strip shows the progress. Files up to 4 GiB.
- SFTP uploads resume: the data goes to `name.part` on the server and is renamed when done; an interrupted upload continues from the part file after the end of it is checked against the local file.
- Vault and the system keychain (`[vault] use_keychain`, Settings, Vault): the passphrase is saved at the next unlock in the macOS Keychain, the Windows Credential Manager or the Secret Service, and later unlocks need no typing. Off by default. The idle lock can now be chosen in Settings, Vault.
- Settings look: icons in the sidebar, the selected page filled with the accent color, softer +/- buttons, primary buttons in the accent instead of bright blue, and a title with the version on the Application page.
- Hosts from `~/.ssh/config` appear in the profile menu and the command palette as `name (.ssh/config)` (HostName, User, Port, IdentityFile, one-hop ProxyJump, defaults from `Host *`). They are read when the app starts and when the config changes, and are never written to `config.toml`.
- Tab menu (right click on a tab): rename, duplicate, pin, color, open the SFTP panel, split, new terminal, close, close others / to the right / to the left, copy the folder path.
- The strip above an SSH pane has Ports and Pin buttons. Ports opens a panel listing the connection's forwarded ports with a form to add one and a button to remove one while connected; Pin pins the tab (also on serial and Telnet panes).
- `term-update`: the trust checks for automatic updates (Ed25519 signature on the manifest, newer version only so an old signed manifest cannot downgrade, SHA-256 of the downloaded file). Downloading and installing are not built yet, so the app does not update itself.
- `cargo xtask deb` builds a Debian package (amd64 or arm64, assembled in Rust; `dpkg-deb` reads it). The `Build GUI` and `Release` workflows add the .deb on Linux.
- Vault backup: Settings, Vault can export a copy under its own passphrase and import such a copy (existing entries are kept).
- Telnet (`term-telnet`): profiles with `kind = "telnet"`, `host` and `port`. Negotiates server echo, window size and terminal type; refuses every other option. Plain text on the wire: use SSH where you can. `--import` now brings telnet profiles over too.
- SFTP downloads resume: an interrupted download keeps its `.part` file and the next try continues from it, after checking that the end of the part still matches the server's file (a changed or shorter file starts over). Uploads do not resume yet.
- SSH keyboard-interactive login (verification codes, one-time passwords): the questions appear in the terminal and secret answers are not echoed. The client asks the server which methods it takes first, so a server without password login no longer gets three useless password prompts.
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
