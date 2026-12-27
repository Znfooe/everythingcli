#!/usr/bin/env bash
# Build one slice on each native Mac, then create and check the same disk image.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ "$(uname -s)" == Darwin ]] || { echo 'A native Mac is required.' >&2; exit 1; }
export MACOSX_DEPLOYMENT_TARGET=13.0
out="${EVERYTHINGCLI_DIST:-$PWD/dist}"
[[ "$out" == /* ]] || { echo 'Use an absolute output path.' >&2; exit 1; }
mkdir -p "$out"
work="$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/everythingcli.XXXXXXXX")"
arch="$(uname -m)"
version="$(awk -F '"' '/^version = /{print $2; exit}' Cargo.toml)"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
dmg="$out/02-everythingcli-Mac-Universal-Apple-and-Intel-v$version.dmg"
mount="$work/mounted"
readonly tool=everythingcli gui=everythingcli-desktop sample=labeldesk
echo "everythingcli $version: $(sw_vers -productVersion) $arch"

build() {
    [[ "$arch" == "$1" && ! -e "$out/$arch.tar.gz" ]]
    rustc -vV
    cargo --version
    clang --version
    node --version
    python3 --version
    if [[ "$arch" == arm64 ]]; then
        rustc -vV | grep -F 'host: aarch64-apple-darwin'
    else
        rustc -vV | grep -F 'host: x86_64-apple-darwin'
    fi
    cargo fmt --all --check
    cargo check --locked --no-default-features --bin everythingcli
    cargo clippy --locked --all-targets --all-features -- -D warnings
    node scripts/check-ui.mjs
    node --test scripts/ui-unit.mjs
    clang -fobjc-arc -fblocks -framework AppKit -framework Foundation \
        src/platform/apple/labeldesk_unit.m -o "$work/labeldesk-unit"
    "$work/labeldesk-unit" "$work"
    clang -fobjc-arc -fblocks -framework AppKit -framework Foundation -framework ApplicationServices \
        -framework CoreGraphics src/platform/apple/automation_unit.m -o "$work/automation-unit"
    "$work/automation-unit"
    cargo test --locked --all-features --all-targets -- --test-threads=1
    local sys cargo_home target
    sys="$(rustc --print sysroot)"
    cargo_home="${CARGO_HOME:-$HOME/.cargo}"
    target="${CARGO_TARGET_DIR:-$PWD/target}"
    export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$PWD=."$'\x1f'"--remap-path-prefix=$cargo_home=/cargo"$'\x1f'"--remap-path-prefix=$sys=/rust"$'\x1f'"--remap-path-prefix=$target=/target"
    export CFLAGS="-ffile-prefix-map=$PWD=."
    cargo build --release --bins --locked --all-features
    mkdir "$work/$arch"
    for binary in "$tool" "$gui" "$sample"; do
        local path="$target/release/$binary"
        [[ -x "$path" && "$(lipo -archs "$path")" == "$arch" ]]
        cp -p "$path" "$work/$arch/$binary"
    done
    rustc -vV > "$work/$arch/compiler.txt"
    [[ -s "$sys/share/doc/rust/COPYRIGHT-library.html" ]] || { echo 'Missing Rust library notices' >&2; exit 1; }
    cp "$sys/share/doc/rust/COPYRIGHT-library.html" "$work/$arch/COPYRIGHT.html"
    COPYFILE_DISABLE=1 tar -C "$work" -czf "$out/$arch.tar.gz" "$arch"
    shasum -a 256 "$out/$arch.tar.gz"
}

check_bundle() {
    local app="$1"
    local helper="$app/Contents/Helpers/LabelDesk.app"
    for dir in "$app" "$helper"; do
        plutil -lint "$dir/Contents/Info.plist"
        codesign --verify --strict --deep --verbose=2 "$dir"
    done
    for entry in "$app/Contents/MacOS/$tool" "$app/Contents/MacOS/$gui" "$helper/Contents/MacOS/LabelDesk"; do
        [[ -f "$entry" && -x "$entry" && ! -L "$entry" ]]
        lipo -info "$entry"
        lipo "$entry" -verify_arch arm64 x86_64
        codesign --verify --strict --all-architectures --verbose=2 "$entry"
        otool -arch all -L "$entry" | awk '/^\t/ && $1 !~ /^\/(System\/Library|usr\/lib)\// { print "Unexpected dependency:",$1; bad=1 } END { exit bad }'
    done
    for doc in LICENSE THIRD_PARTY_NOTICES.txt Material-Symbols-LICENSE.txt 使用说明.md Rust-COPYRIGHT-arm64.html Rust-COPYRIGHT-x86_64.html; do
        [[ -s "$app/Contents/Resources/$doc" ]]
    done
}

sign() {
    # Ad hoc, not a Developer ID signature or a notarization ticket.
    codesign --force --sign - --timestamp=none "$1"
}

package() {
    [[ ! -e "$dmg" ]]
    local volume="$work/image"
    local app="$volume/everythingcli.app"
    local helper="$app/Contents/Helpers/LabelDesk.app"
    local resources="$app/Contents/Resources"
    mkdir -p "$app/Contents/MacOS" "$helper/Contents/MacOS" "$helper/Contents/Resources" "$resources"
    for cpu in arm64 x86_64; do
        tar -C "$work" -xzf "$out/$cpu.tar.gz"
        cp "$work/$cpu/compiler.txt" "$resources/Rust-$cpu.txt"
        cp "$work/$cpu/COPYRIGHT.html" "$resources/Rust-COPYRIGHT-$cpu.html"
    done
    for binary in "$tool" "$gui" "$sample"; do
        local dest="$app/Contents/MacOS/$binary"
        if [[ "$binary" == "$sample" ]]; then dest="$helper/Contents/MacOS/LabelDesk"; fi
        for cpu in arm64 x86_64; do
            [[ -x "$work/$cpu/$binary" && "$(lipo -archs "$work/$cpu/$binary")" == "$cpu" ]]
        done
        lipo -create "$work/arm64/$binary" "$work/x86_64/$binary" -output "$dest"
        chmod 755 "$dest"
    done
    rustc --edition 2024 -O packaging/icons.rs -o "$work/icons"
    python3 -IB packaging/mac_resources.py "$app" "$version" "$work"
    cp LICENSE THIRD_PARTY_NOTICES.txt design/Material-Symbols-LICENSE.txt "$resources/"
    cp docs/guide.md "$resources/使用说明.md"
    mkdir "$resources/examples"
    cp examples/read-nav.json "$resources/examples/"
    sign "$app/Contents/MacOS/$tool"
    sign "$helper"
    sign "$app"
    check_bundle "$app"
    ln -s /Applications "$volume/Applications"
    cp packaging/mac-install.txt "$volume/安装说明.txt"
    hdiutil create -fs HFS+ -format UDZO -volname "everythingcli $version" -srcfolder "$volume" "$dmg"
    hdiutil verify "$dmg"
    (cd "$out" && shasum -a 256 "$(basename "$dmg")" > mac.sha256)
    cat "$out/mac.sha256"
}

verify() {
    [[ "$arch" == "$1" && -s "$dmg" ]]
    (cd "$out" && shasum -a 256 -c mac.sha256 && cat mac.sha256)
    hdiutil verify "$dmg"
    mkdir "$mount"
    hdiutil attach "$dmg" -readonly -nobrowse -noautoopen -mountpoint "$mount"
    trap 'hdiutil detach "$mount"' EXIT
    [[ "$(readlink "$mount/Applications")" == /Applications && -s "$mount/安装说明.txt" ]]
    check_bundle "$mount/everythingcli.app"
    EVERYTHINGCLI_QA_GUI=required bash qa/macos.sh "$mount/everythingcli.app" | tee "$work/acceptance.log"
    if [[ "${GITHUB_ACTIONS:-}" == true ]]; then
        grep -q '^PASS G01 ' "$work/acceptance.log"
        grep -q '^PASS G02 ' "$work/acceptance.log"
    fi
}

case "${1:-}" in
    build) build "${2:?expected host architecture}" ;;
    package) package ;;
    verify) verify "${2:?expected host architecture}" ;;
    *) echo 'Usage: bash packaging/macos.sh {build arm64|build x86_64|package|verify arm64|verify x86_64}' >&2; exit 2 ;;
esac
