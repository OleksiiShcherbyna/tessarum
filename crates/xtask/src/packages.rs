//! `cargo xtask packages VERSION`: writes the Homebrew cask and the winget manifests of a
//! published release, from the checksums it was published with. Publishes nothing.

use std::fs;
use std::process::Command;

use super::Result;

const REPO: &str = "OleksiiShcherbyna/tessarum";
const ID: &str = "OleksiiShcherbyna.Tessarum";
const SCHEMA: &str = "https://aka.ms/winget-manifest";

/// The checksum of `name` in the text of `SHA256SUMS.txt`.
fn sum<'a>(sums: &'a str, name: &str) -> Result<&'a str> {
    sums.lines()
        .find_map(|l| {
            let mut words = l.split_whitespace();
            let hash = words.next()?;
            (words.next() == Some(name)).then_some(hash)
        })
        .filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| format!("no checksum of {name} in the release").into())
}

/// The files to write, by their place under `packaging`.
fn files(version: &str, sums: &str) -> Result<[(String, String); 4]> {
    let base = format!("https://github.com/{REPO}/releases/download/v{version}");
    let mac = sum(sums, &format!("Tessarum-{version}-macos-arm64.dmg"))?;
    let win = sum(sums, &format!("Tessarum-{version}-windows-x86_64.zip"))?.to_uppercase();
    let cask = format!(
        r##"cask "tessarum" do
  version "{version}"
  sha256 "{mac}"

  url "https://github.com/{REPO}/releases/download/v#{{version}}/Tessarum-#{{version}}-macos-arm64.dmg"
  name "Tessarum"
  desc "Terminal with SSH, SFTP and coding agents"
  homepage "https://github.com/{REPO}"

  depends_on arch: :arm64
  depends_on macos: ">= :ventura"

  app "Tessarum.app"

  zap trash: "~/Library/Application Support/tessarum"

  caveats <<~EOS
    Tessarum is not notarized by Apple yet, so macOS may ask about it the first time:
    System Settings, Privacy & Security, Open Anyway. Without that question it is installed by
      curl -fsSL https://raw.githubusercontent.com/{REPO}/main/install.sh | sh
  EOS
end
"##
    );
    let head = |kind: &str| {
        format!(
            "# yaml-language-server: $schema={SCHEMA}.{kind}.1.6.0.schema.json\nPackageIdentifier: {ID}\nPackageVersion: {version}\n"
        )
    };
    let root = format!(
        "{}DefaultLocale: en-US\nManifestType: version\nManifestVersion: 1.6.0\n",
        head("version")
    );
    let installer = format!(
        "{}InstallerType: zip
NestedInstallerType: portable
NestedInstallerFiles:
  - RelativeFilePath: tessarum.exe
    PortableCommandAlias: tessarum
Installers:
  - Architecture: x64
    InstallerUrl: {base}/Tessarum-{version}-windows-x86_64.zip
    InstallerSha256: {win}
ManifestType: installer
ManifestVersion: 1.6.0
",
        head("installer")
    );
    let locale = format!(
        "{}PackageLocale: en-US
Publisher: Oleksii Shcherbyna
PackageName: Tessarum
License: MIT
LicenseUrl: https://github.com/{REPO}/blob/main/LICENSE
ShortDescription: A terminal with SSH, SFTP and coding agents.
PackageUrl: https://github.com/{REPO}
Tags:
  - terminal
  - ssh
  - sftp
ManifestType: defaultLocale
ManifestVersion: 1.6.0
",
        head("defaultLocale")
    );
    Ok([
        ("homebrew/tessarum.rb".into(), cask),
        (format!("winget/{ID}.yaml"), root),
        (format!("winget/{ID}.installer.yaml"), installer),
        (format!("winget/{ID}.locale.en-US.yaml"), locale),
    ])
}

pub fn command(version: &str) -> Result<()> {
    let version = version.trim_start_matches('v');
    let url = format!("https://github.com/{REPO}/releases/download/v{version}/SHA256SUMS.txt");
    let out = Command::new("curl").args(["-fsSL", &url]).output()?;
    if !out.status.success() {
        return Err(format!("cannot read {url}").into());
    }
    let dir = super::root()?.join("packaging");
    for (name, text) in files(version, &String::from_utf8(out.stdout)?)? {
        fs::write(dir.join(&name), text)?;
        println!("written: packaging/{name}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]
    use super::*;

    #[test]
    fn a_release_without_a_checksum_is_refused_and_one_with_it_is_written() {
        assert!(files("1.0.0", "").is_err());
        let hash = "ab".repeat(32);
        let sums = format!(
            "{hash}  Tessarum-1.0.0-macos-arm64.dmg\n{hash}  Tessarum-1.0.0-windows-x86_64.zip\n"
        );
        let all = files("1.0.0", &sums).expect("files");
        assert!(all[0].1.contains("#{version}"));
        assert!(all[2].1.contains(&hash.to_uppercase()));
    }
}
