# Changelog

## Unreleased

- Project skeleton: workspace of crates, CI, manual macOS build (`cargo xtask mac`).
- M1 steps 1-2: `term-core` runs a program on a PTY, feeds `alacritty_terminal`, and hands out colour-resolved screen snapshots (alt-screen, bracketed paste, scrollback, resize). OSC 52 clipboard access is off; window titles are cleaned of control characters.
- Toolchain: Rust 1.100, edition 2024; GitHub Actions bumped to current majors.
