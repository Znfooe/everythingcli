#requires -Version 7.4
# Run from the repository root. No credentials, global PATH edits or downloads of runtimes.
. "$PSScriptRoot\env.ps1"
$ErrorActionPreference='Stop'
if (!$IsWindows -or (rustc -vV | Out-String) -notmatch 'host: x86_64-pc-windows-msvc') {
    throw 'Use the Windows x64 MSVC toolchain.'
}
$original = $env:CARGO_ENCODED_RUSTFLAGS
try {
    $env:CARGO_ENCODED_RUSTFLAGS = @(
        "--remap-path-prefix=$((Get-Location).Path)=.",
        "--remap-path-prefix=$env:CARGO_HOME=/cargo",
        "--remap-path-prefix=$(rustc --print sysroot)=/rust",
        "--remap-path-prefix=$env:CARGO_TARGET_DIR=/target"
    ) -join [char]31
    cargo build --locked --release --all-features --bins
    if ($LASTEXITCODE) {throw 'Release build failed'}
} finally { $env:CARGO_ENCODED_RUSTFLAGS = $original }
