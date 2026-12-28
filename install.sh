#!/bin/sh
# Installs Tessarum on a Mac with Apple silicon, or brings it up to date:
#
#   curl -fsSL https://raw.githubusercontent.com/OleksiiShcherbyna/tessarum/main/install.sh | sh
#
# macOS asks about programs that a browser marked as downloaded. This way there is no such mark,
# so nothing has to be allowed in System Settings; no protection is switched off, and no
# administrator password is asked. The file is checked against the checksums of the release.
#
# TESSARUM_DIR   where to put the app (/Applications, else ~/Applications)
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

main() {
    [ "$(uname -s)" = Darwin ] || fail "this is for macOS; other systems: $repo/latest"
    # A shell under Rosetta says x86_64 on Apple silicon too.
    [ "$(sysctl -n hw.optional.arm64 2>/dev/null || echo 0)" = 1 ] ||
        fail "there is no build for Intel Macs yet; README.md says how to build it"

    from="$repo/latest/download"
    [ -z "${TESSARUM_TAG:-}" ] || from="$repo/download/$TESSARUM_TAG"

    dir="${TESSARUM_DIR:-/Applications}"
    if [ -z "${TESSARUM_DIR:-}" ] && [ ! -w "$dir" ]; then
        dir="$HOME/Applications"
    fi
    mkdir -p "$dir" || fail "cannot write to $dir"

    # Beside its place, so that the last step is a rename and not a copy.
    work=$(mktemp -d "$dir/.tessarum-install.XXXXXX") || fail "cannot write to $dir"
    trap 'rm -rf "$work"' EXIT
    trap 'exit 1' HUP INT TERM

    get "$from/SHA256SUMS.txt" "$work/sums"
    file=$(awk '$2 ~ /^\*?Tessarum-[0-9.]+-macos-arm64\.app\.tar\.gz$/ { sub(/^\*/, "", $2); print $2; exit }' "$work/sums")
    want=$(awk -v f="$file" '{ sub(/^\*/, "", $2) } $2 == f { print $1; exit }' "$work/sums")
    [ -n "$file" ] && [ -n "$want" ] || fail "the release has no app for this Mac"

    echo "Downloading $file"
    get "$from/$file" "$work/app.tar.gz"
    have=$(shasum -a 256 "$work/app.tar.gz" | cut -d ' ' -f 1)
    [ "$have" = "$want" ] || fail "the file is damaged or is not the one that was released"

    tar -xzf "$work/app.tar.gz" -C "$work" || fail "the file cannot be unpacked"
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
    echo "If Tessarum is open, quit it and open it again to have this version."
}

# At the very end: a script cut off on its way does nothing.
main "$@"
