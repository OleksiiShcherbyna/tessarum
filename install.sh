#!/bin/sh
# Installs Tessarum on a Mac with Apple silicon or on Linux (x86_64), or brings it up to date:
#
#   curl -fsSL https://raw.githubusercontent.com/OleksiiShcherbyna/tessarum/main/install.sh | sh
#
# macOS asks about programs that a browser marked as downloaded. This way there is no such mark,
# so nothing has to be allowed in System Settings; no protection is switched off. No administrator
# password is asked on either system. The file is checked against the checksums of the release.
# Windows has install.ps1.
#
# TESSARUM_DIR   where to put it: /Applications, else ~/Applications; on Linux ~/.local/bin
# TESSARUM_TAG   a release other than the latest, such as v0.6.0
set -eu

repo="https://github.com/OleksiiShcherbyna/tessarum/releases"

fail() {
    echo "Tessarum was not installed: $1" >&2
    exit 1
}

get() {
    curl --proto '=https' --tlsv1.2 -fsSL --retry 3 "$1" -o "$2" || fail "cannot download $1"
}

# Makes the folder $work beside the place of the program, so that the last step is a rename and
# not a copy.
prepare() {
    mkdir -p "$1" || fail "cannot write to $1"
    work=$(mktemp -d "$1/.tessarum-install.XXXXXX") || fail "cannot write to $1"
    trap 'rm -rf "$work"' EXIT
    trap 'exit 1' HUP INT TERM
}

# Downloads the file of the release whose name ends in $1, checks it and unpacks it into $work.
fetch() {
    from="$repo/latest/download"
    [ -z "${TESSARUM_TAG:-}" ] || from="$repo/download/$TESSARUM_TAG"

    get "$from/SHA256SUMS.txt" "$work/sums"
    file=$(awk -v end="$1" '{ sub(/^\*/, "", $2) }
        $2 ~ /^Tessarum-[0-9.]+-/ && substr($2, length($2) - length(end) + 1) == end { print $2; exit }' "$work/sums")
    want=$(awk -v f="$file" '{ sub(/^\*/, "", $2) } $2 == f { print $1; exit }' "$work/sums")
    [ -n "$file" ] && [ -n "$want" ] || fail "the release has no file for this computer"

    echo "Downloading $file"
    get "$from/$file" "$work/file.tar.gz"
    if command -v sha256sum >/dev/null 2>&1; then
        have=$(sha256sum "$work/file.tar.gz")
    else
        have=$(shasum -a 256 "$work/file.tar.gz")
    fi
    [ "${have%% *}" = "$want" ] || fail "the file is damaged or is not the one that was released"
    tar -xzf "$work/file.tar.gz" -C "$work" || fail "the file cannot be unpacked"
}

mac() {
    # A shell under Rosetta says x86_64 on Apple silicon too.
    [ "$(sysctl -n hw.optional.arm64 2>/dev/null || echo 0)" = 1 ] ||
        fail "there is no build for Intel Macs yet; README.md says how to build it"
    dir="${TESSARUM_DIR:-/Applications}"
    if [ -z "${TESSARUM_DIR:-}" ] && [ ! -w "$dir" ]; then
        dir="$HOME/Applications"
    fi
    prepare "$dir"
    fetch "-macos-arm64.app.tar.gz"
    codesign --verify --deep --strict "$work/Tessarum.app" 2>/dev/null ||
        fail "the app is not whole"

    app="$dir/Tessarum.app"
    if [ -e "$app" ]; then
        mv "$app" "$work/old.app" || fail "cannot replace $app"
    fi
    if ! mv "$work/Tessarum.app" "$app"; then
        [ ! -e "$work/old.app" ] || mv "$work/old.app" "$app"
        fail "cannot write to $dir"
    fi
    echo "Installed: $app"
}

linux() {
    [ "$(uname -m)" = x86_64 ] ||
        fail "there is no build for $(uname -m) yet; README.md says how to build it"
    # A second copy beside the one of the package would only confuse.
    if [ -z "${TESSARUM_DIR:-}" ] && dpkg -s tessarum >/dev/null 2>&1; then
        fail "it is here already as a package. Update it with the .deb from $repo/latest, or remove it first: sudo apt remove tessarum"
    fi
    dir="${TESSARUM_DIR:-$HOME/.local/bin}"
    prepare "$dir"
    fetch "-linux-x86_64.tar.gz"
    chmod 755 "$work/tessarum"
    # An older system may lack a library or have too old a one: better to know before the old
    # version is replaced.
    said=$("$work/tessarum" --version 2>&1) || fail "it does not start on this system: $said"
    mv -f "$work/tessarum" "$dir/tessarum" || fail "cannot write to $dir"

    menu="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
    if mkdir -p "$menu" 2>/dev/null; then
        cat >"$menu/tessarum.desktop" <<END
[Desktop Entry]
Type=Application
Name=Tessarum
Comment=Terminal with tabs, SSH, SFTP and serial
Exec="$dir/tessarum"
Icon=utilities-terminal
Terminal=false
Categories=System;TerminalEmulator;
END
    fi
    echo "Installed: $dir/tessarum, and in the menu of applications"
    case ":$PATH:" in
    *":$dir:"*) ;;
    *) echo "To start it by name, add $dir to your PATH, or sign in again if your system does that." ;;
    esac
}

main() {
    case "$(uname -s)" in
    Darwin) mac ;;
    Linux) linux ;;
    *) fail "this is for macOS and Linux; Windows has a line of its own: https://github.com/OleksiiShcherbyna/tessarum#install" ;;
    esac
    echo "If Tessarum is open, quit it and open it again to have this version."
}

# At the very end: a script cut off on its way does nothing.
main "$@"
