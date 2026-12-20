# Tessarum

A fast, safe, good-looking terminal written in Rust. Tabs, panes, profiles, SSH, SFTP, serial, an encrypted vault, themes and WASM plugins, with no Electron, no Node.js and no WebView.

**Status: M1 in progress.** `term-core` (PTY, emulator, snapshots) and the iced window with input, selection, scrollback and paste protection are in; vttest/vim/htop/tmux checks on a real screen are still to do. Feature parity with Tabby is tracked in [docs/PARITY.md](docs/PARITY.md). See [docs/SPEC.md](docs/SPEC.md) for the plan, the stack, the security rules and the performance targets (cold start < 150 ms, < 80 MB with one tab, input latency < 16 ms).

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

## Layout

`term-core` (PTY, emulation) · `term-ui` · `term-ssh` · `term-sftp` · `term-serial` · `term-vault` · `term-config` · `term-plugin` · `app`. Dependencies point down only.

## License

MIT
