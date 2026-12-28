#![cfg_attr(not(unix), allow(unused))]
//! Build helpers (run on a Mac): `cargo xtask deb` builds a Debian package on Linux; `cargo xtask mac` builds Tessarum.app and a .dmg
//! (with `TESSARUM_PGO=1`, a faster one, guided by a profile of a training run);
//! `cargo xtask throughput` measures how fast the terminal it runs in takes big output;
//! `cargo xtask install-mac` pulls the latest source, builds, and replaces /Applications/Tessarum.app.
//! `cargo xtask install-mac-dev` builds what is checked out and installs it beside that one, as
//! "Tessarum Dev.app" with a settings folder of its own.

mod deb;
mod frame;
mod gui_check;
mod packages;
#[cfg(unix)]
mod pgo;
mod release;
mod throughput;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["mac"] => mac(),
        ["install-mac"] => install_mac(),
        ["install-mac-dev"] => install_mac_dev(),
        ["deb"] => deb::command(),
        ["gui-check", app, out] => gui_check::command(app, out),
        ["packages", version] => packages::command(version),
        ["frame", from, to] => frame::command(from, to),
        ["throughput"] => throughput::command(),
        ["update-key", path] => release::new_key(path),
        ["release-manifest", dir, tag] => root()
            .and_then(|r| version(&r))
            .and_then(|v| release::manifest(dir, tag, &v)),
        _ => Err("usage: cargo xtask mac | install-mac | install-mac-dev | deb | packages <version> | frame <in> <out> | gui-check <program> <folder> | throughput | update-key <file> | release-manifest <dir> <tag>".into()),
    };
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn root() -> Result<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    Ok(dir
        .parent()
        .and_then(Path::parent)
        .ok_or("cannot find the workspace root")?
        .to_path_buf())
}

#[cfg(unix)]
fn run(dir: &Path, program: &str, args: &[&str]) -> Result<()> {
    let status = Command::new(program).args(args).current_dir(dir).status()?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("`{program} {}` failed", args.join(" ")).into())
    }
}

#[cfg(unix)]
fn have(program: &str) -> bool {
    Command::new(program).arg("--version").output().is_ok()
}

fn version(root: &Path) -> Result<String> {
    let toml = fs::read_to_string(root.join("Cargo.toml"))?;
    toml.lines()
        .find_map(|l| {
            l.strip_prefix("version = \"")?
                .strip_suffix('"')
                .map(String::from)
        })
        .ok_or_else(|| "no version in Cargo.toml".into())
}

#[cfg(unix)]
fn plist(version: &str, flavor: &Flavor) -> String {
    let Flavor { name, id, exe, .. } = flavor;
    // The dev app keeps its settings apart, so trying it out cannot spoil the everyday ones.
    let environment = flavor.home.as_ref().map_or_else(String::new, |home| {
        let home = home.to_string_lossy();
        let home = home.replace('&', "&amp;").replace('<', "&lt;");
        format!(
            "  <key>LSEnvironment</key><dict><key>TESSARUM_HOME</key><string>{home}</string></dict>\n"
        )
    });
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>{name}</string>
  <key>CFBundleIdentifier</key><string>{id}</string>
  <key>CFBundleExecutable</key><string>{exe}</string>
  <key>CFBundleIconFile</key><string>Tessarum</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSLocalNetworkUsageDescription</key><string>To reach the servers and virtual machines of your own network from the terminal.</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>{version}</string>
  <key>CFBundleVersion</key><string>{version}</string>
{environment}</dict>
</plist>
"#
    )
}

/// What one installed copy of the app is told apart by.
#[cfg(unix)]
struct Flavor {
    name: &'static str,
    id: &'static str,
    /// Its own name, so that replacing one copy does not stop the other.
    exe: &'static str,
    /// The settings folder, when it is not the usual one.
    home: Option<PathBuf>,
}

#[cfg(unix)]
const RELEASE: Flavor = Flavor {
    name: "Tessarum",
    id: "io.github.tessarum.app",
    exe: "tessarum",
    home: None,
};

#[cfg(not(unix))]
fn mac() -> Result<()> {
    Err("Run this on a Mac.".into())
}

/// Tessarum.app and its disk image, built on a Mac.
#[cfg(unix)]
fn mac() -> Result<()> {
    let app = bundle(&RELEASE)?;
    disk_image(&app)
}

/// Builds the app and puts it into `dist/<name>.app`, signed.
#[cfg(unix)]
fn bundle(flavor: &Flavor) -> Result<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    if !cfg!(target_os = "macos") {
        return Err("Run this on a Mac.".into());
    }
    if !have("cargo") {
        return Err(
            "Install Rust first: https://rustup.rs (then open a new Terminal window)".into(),
        );
    }
    if !have("cc") {
        return Err("Install Xcode command line tools first: xcode-select --install".into());
    }
    let root = root()?;
    let version = version(&root)?;
    // A Mac of one processor can build for the other: the release does when GitHub has no
    // Apple silicon machine to give. Not CARGO_BUILD_TARGET, which would build this tool too.
    let triple = std::env::var("TESSARUM_TARGET")
        .ok()
        .filter(|t| !t.is_empty());
    let target = std::env::var("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| root.join("target"));
    let target = if std::env::var_os("TESSARUM_PGO").is_some_and(|v| v == "1") {
        // The training runs what was just built, so it cannot be for another processor.
        if triple.is_some() {
            return Err("TESSARUM_PGO cannot be used with TESSARUM_TARGET".into());
        }
        pgo::build(&root, &target.join("pgo"))?
    } else {
        let mut build = vec!["build", "--release", "--locked", "-p", "tessarum"];
        if let Some(triple) = &triple {
            build.extend(["--target", triple]);
        }
        run(&root, "cargo", &build)?;
        target
    };

    let app = root.join(format!("dist/{}.app", flavor.name));
    let _ = fs::remove_dir_all(&app);
    fs::create_dir_all(app.join("Contents/MacOS"))?;
    fs::create_dir_all(app.join("Contents/Resources"))?;
    let exe = app.join("Contents/MacOS").join(flavor.exe);
    let built = match &triple {
        Some(triple) => target.join(triple),
        None => target,
    };
    fs::copy(built.join("release/tessarum"), &exe)?;
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o755))?;

    // The icon: one 1024 px picture scaled to every size macOS asks for. Optional until one exists.
    let icon = root.join("packaging/macos/icon/icon-1024.png");
    if icon.exists() {
        let set = std::env::temp_dir().join(format!(
            "tessarum-icon-{}/Tessarum.iconset",
            std::process::id()
        ));
        fs::create_dir_all(&set)?;
        for size in [16u32, 32, 128, 256, 512] {
            for (scale, suffix) in [(1, ""), (2, "@2x")] {
                let px = (size * scale).to_string();
                let out = set.join(format!("icon_{size}x{size}{suffix}.png"));
                run(
                    &root,
                    "sips",
                    &[
                        "-z",
                        &px,
                        &px,
                        &icon.to_string_lossy(),
                        "--out",
                        &out.to_string_lossy(),
                    ],
                )?;
            }
        }
        let icns = app.join("Contents/Resources/Tessarum.icns");
        run(
            &root,
            "iconutil",
            &[
                "-c",
                "icns",
                &set.to_string_lossy(),
                "-o",
                &icns.to_string_lossy(),
            ],
        )?;
        let _ = fs::remove_dir_all(set.parent().unwrap_or(&set));
    } else {
        println!("No packaging/macos/icon/icon-1024.png yet: building without an icon.");
    }
    fs::write(app.join("Contents/Info.plist"), plist(&version, flavor))?;
    // Apple Silicon runs only signed code; an ad-hoc signature is enough for your own Mac.
    // With a Developer ID in TESSARUM_SIGN_IDENTITY it is signed the way Apple notarizes.
    let identity = std::env::var("TESSARUM_SIGN_IDENTITY")
        .ok()
        .filter(|i| !i.is_empty());
    let entitlements = root.join("packaging/macos/entitlements.plist");
    let (app_path, rights) = (app.to_string_lossy(), entitlements.to_string_lossy());
    let sign = match &identity {
        Some(identity) => vec![
            "--force",
            "--options",
            "runtime",
            "--timestamp",
            "--entitlements",
            &rights,
            "--sign",
            identity,
            &app_path,
        ],
        None => vec!["--force", "--deep", "--sign", "-", &app_path],
    };
    run(&root, "codesign", &sign)?;
    Ok(app)
}

/// The .dmg of a built app.
#[cfg(unix)]
fn disk_image(app: &Path) -> Result<()> {
    let root = root()?;
    let version = version(&root)?;
    let triple = std::env::var("TESSARUM_TARGET")
        .ok()
        .filter(|t| !t.is_empty());
    let wanted = triple.as_deref().and_then(|t| t.split('-').next());
    let arch = if wanted.unwrap_or(std::env::consts::ARCH) == "aarch64" {
        "arm64"
    } else {
        "x86_64"
    };
    let dmg = root.join(format!("dist/Tessarum-{version}-macos-{arch}.dmg"));
    let stage = std::env::temp_dir().join(format!("tessarum-dmg-{}", std::process::id()));
    let _ = fs::remove_dir_all(&stage);
    fs::create_dir_all(&stage)?;
    run(
        &root,
        "cp",
        &["-R", &app.to_string_lossy(), &stage.to_string_lossy()],
    )?;
    std::os::unix::fs::symlink("/Applications", stage.join("Applications"))?;
    let _ = fs::remove_file(&dmg);
    run(
        &root,
        "hdiutil",
        &[
            "create",
            "-volname",
            "Tessarum",
            "-srcfolder",
            &stage.to_string_lossy(),
            "-ov",
            "-format",
            "UDZO",
            &dmg.to_string_lossy(),
        ],
    )?;
    let _ = fs::remove_dir_all(&stage);
    println!("Ready: {}\nReady: {}", app.display(), dmg.display());
    Ok(())
}

/// Pulls the latest source, builds the app and replaces the one in /Applications.
#[cfg(unix)]
fn install_mac() -> Result<()> {
    let root = root()?;
    run(&root, "git", &["pull", "--ff-only"])?;
    mac()?;
    // Close the running copy first, then replace it.
    let _ = Command::new("osascript")
        .args(["-e", "tell application \"Tessarum\" to quit"])
        .output();
    let _ = Command::new("pkill").args(["-x", "tessarum"]).output();
    let _ = fs::remove_dir_all("/Applications/Tessarum.app");
    run(&root, "cp", &["-R", "dist/Tessarum.app", "/Applications/"])?;
    let _ = Command::new("xattr")
        .args(["-dr", "com.apple.quarantine", "/Applications/Tessarum.app"])
        .output();
    println!("Installed Tessarum {} in /Applications", version(&root)?);
    run(&root, "open", &["/Applications/Tessarum.app"])
}

#[cfg(not(unix))]
fn install_mac() -> Result<()> {
    Err("Run this on a Mac.".into())
}

/// Builds what is checked out and installs it as "Tessarum Dev", beside the usual app. Nothing is
/// pulled: the branch may exist only on this Mac.
#[cfg(unix)]
fn install_mac_dev() -> Result<()> {
    let root = root()?;
    let support = PathBuf::from(std::env::var_os("HOME").ok_or("HOME is not set")?)
        .join("Library/Application Support");
    let home = support.join("tessarum-dev");
    let flavor = Flavor {
        name: "Tessarum Dev",
        id: "io.github.tessarum.app.dev",
        exe: "tessarum-dev",
        home: Some(home.clone()),
    };
    let app = bundle(&flavor)?;
    // The first time, start from a copy of the everyday settings; later ones are its own.
    let usual = support.join("tessarum");
    if !home.exists() && usual.exists() {
        run(
            &root,
            "cp",
            &["-Rp", &usual.to_string_lossy(), &home.to_string_lossy()],
        )?;
    }
    let _ = Command::new("pkill").args(["-x", flavor.exe]).output();
    let installed = format!("/Applications/{}.app", flavor.name);
    let _ = fs::remove_dir_all(&installed);
    run(&root, "cp", &["-R", &app.to_string_lossy(), &installed])?;
    println!("Installed {installed}, settings in {}", home.display());
    run(&root, "open", &["-n", &installed])
}

#[cfg(not(unix))]
fn install_mac_dev() -> Result<()> {
    Err("Run this on a Mac.".into())
}
