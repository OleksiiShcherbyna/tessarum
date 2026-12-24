# Packages

`cargo xtask packages VERSION` writes, from the checksums of a published release:

- `homebrew/tessarum.rb`, a cask. It goes into a tap, a repository named
  `homebrew-tap`, as `Casks/tessarum.rb`; then `brew install --cask OWNER/tap/tessarum`.
- `winget/`, the three manifests. They go by pull request to
  [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs) under
  `manifests/o/OleksiiShcherbyna/Tessarum/VERSION/`. Test them first on Windows with
  `winget validate --manifest packaging\winget`.

Nothing here is published by itself.
