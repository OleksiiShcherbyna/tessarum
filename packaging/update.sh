#!/bin/sh
# Writes the Homebrew cask and the winget manifests of a published release.
#   packaging/update.sh 0.2.3
# Reads the release's SHA256SUMS.txt; publishes nothing.
set -eu

version=${1:?usage: packaging/update.sh VERSION}
repo=OleksiiShcherbyna/tessarum
base=https://github.com/$repo/releases/download/v$version
here=$(cd "$(dirname "$0")" && pwd)

sums=$(curl -fsSL "$base/SHA256SUMS.txt")
sum() {
    found=$(printf '%s\n' "$sums" | awk -v f="$1" '$2 == f { print $1 }')
    [ -n "$found" ] || { echo "no checksum of $1 in the release" >&2; exit 1; }
    printf '%s' "$found"
}
mac=$(sum "Tessarum-$version-macos-arm64.dmg")
win=$(sum "Tessarum-$version-windows-x86_64.zip" | tr '[:lower:]' '[:upper:]')

cat > "$here/homebrew/tessarum.rb" <<RUBY
cask "tessarum" do
  version "$version"
  sha256 "$mac"

  url "https://github.com/$repo/releases/download/v#{version}/Tessarum-#{version}-macos-arm64.dmg"
  name "Tessarum"
  desc "Terminal with SSH, SFTP and coding agents"
  homepage "https://github.com/$repo"

  depends_on arch: :arm64
  depends_on macos: ">= :big_sur"

  app "Tessarum.app"

  zap trash: "~/Library/Application Support/tessarum"

  caveats <<~EOS
    Tessarum is not notarized by Apple yet. If macOS refuses to open it:
      xattr -dr com.apple.quarantine /Applications/Tessarum.app
  EOS
end
RUBY

id=OleksiiShcherbyna.Tessarum
out=$here/winget
schema=https://aka.ms/winget-manifest
cat > "$out/$id.yaml" <<YAML
# yaml-language-server: \$schema=$schema.version.1.6.0.schema.json
PackageIdentifier: $id
PackageVersion: $version
DefaultLocale: en-US
ManifestType: version
ManifestVersion: 1.6.0
YAML
cat > "$out/$id.installer.yaml" <<YAML
# yaml-language-server: \$schema=$schema.installer.1.6.0.schema.json
PackageIdentifier: $id
PackageVersion: $version
InstallerType: zip
NestedInstallerType: portable
NestedInstallerFiles:
  - RelativeFilePath: tessarum.exe
    PortableCommandAlias: tessarum
Installers:
  - Architecture: x64
    InstallerUrl: $base/Tessarum-$version-windows-x86_64.zip
    InstallerSha256: $win
ManifestType: installer
ManifestVersion: 1.6.0
YAML
cat > "$out/$id.locale.en-US.yaml" <<YAML
# yaml-language-server: \$schema=$schema.defaultLocale.1.6.0.schema.json
PackageIdentifier: $id
PackageVersion: $version
PackageLocale: en-US
Publisher: Oleksii Shcherbyna
PackageName: Tessarum
License: MIT
LicenseUrl: https://github.com/$repo/blob/main/LICENSE
ShortDescription: A terminal with SSH, SFTP and coding agents.
PackageUrl: https://github.com/$repo
Tags:
  - terminal
  - ssh
  - sftp
ManifestType: defaultLocale
ManifestVersion: 1.6.0
YAML
echo "written: $here/homebrew/tessarum.rb and $out/"
