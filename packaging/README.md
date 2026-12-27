# Packages

`cargo xtask packages VERSION` writes, from the checksums of a published release:

- `homebrew/tessarum.rb`, a cask. It goes into a tap, a repository named
  `homebrew-tap`, as `Casks/tessarum.rb`; then `brew install --cask OWNER/tap/tessarum`.
- `winget/`, the three manifests. They go by pull request to
  [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs) under
  `manifests/o/OleksiiShcherbyna/Tessarum/VERSION/`. Test them first on Windows with
  `winget validate --manifest packaging\winget`.

Nothing here is published by itself.

## Microsoft Store

`msix/` is the package the Store signs itself, so Windows asks nothing about an unknown publisher.

1. Register at <https://storedeveloper.microsoft.com> and reserve the name Tessarum.
2. In Partner Center open the app, **Product identity**: it shows Package/Identity/Name, Publisher and PublisherDisplayName.
3. GitHub, Actions, **MSIX**, Run workflow with those three. Download the `msix` artifact.
4. Upload it in a new submission. For `runFullTrust` write: a terminal runs the person's own shells and programs.

