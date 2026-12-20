# Changelog

## Unreleased

- Project skeleton: workspace of crates, CI, manual macOS build (`cargo xtask mac`).
- M1 steps 1-2: `term-core` runs a program on a PTY, feeds `alacritty_terminal`, and hands out colour-resolved screen snapshots (alt-screen, bracketed paste, scrollback, resize). OSC 52 clipboard access is off; window titles are cleaned of control characters.
- Toolchain: Rust 1.100, edition 2024; GitHub Actions bumped to current majors.
- M1 steps 3-5: iced window with a canvas terminal widget (ligature-friendly text runs, cursor shapes, selection with word/line modes, scrollback, mouse reports, xterm key encoding) and paste-jacking protection (confirmation for control characters, multi-line text and early bracketed-paste end).
- CI: `Build GUI` workflow builds Windows, Linux, macOS on x86_64 and arm64.
- `cargo xtask install-mac`: pull, build, replace /Applications/Tessarum.app.
- docs/FEATURES.md: feature checklist mapped to milestones, with what must be better.
- M2 step 1: `workspace` in `term-ui`: tabs and nested split panes as tested pure data (split, close, neighbour focus, dividers and ratios, tab moves, TOML save/load with validation).
