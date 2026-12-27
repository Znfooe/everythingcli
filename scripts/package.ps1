#requires -Version 7.4
# Stage the same explicit payload into a portable ZIP and NSIS installers.
# Nothing is installed on the build machine; all output paths must be new.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidatePattern('^[a-zA-Z0-9_-]{1,32}$')][string]$Candidate,
    [switch]$IncludeSandbox,
    [string]$MakeNsis = 'makensis.exe'
)
. "$PSScriptRoot\env.ps1"
$root = Split-Path $PSScriptRoot
$release = Join-Path $env:CARGO_TARGET_DIR 'release'
$work = Join-Path $dev $Candidate
if (Test-Path -LiteralPath $work) {throw "Will not overwrite $work; choose a new candidate name"}
if (!(Get-Command $MakeNsis)) {throw 'NSIS 3 is required'}
node "$PSScriptRoot/check-installer.mjs" --nsis $MakeNsis
if ($LASTEXITCODE) {throw 'NSIS directory predicate unit tests failed'}
$payload = Join-Path $work 'everythingcli'
$dist = Join-Path $work 'dist'
$test = Join-Path $work 'test'
foreach ($dir in $payload,$dist,(Join-Path $payload 'examples'),$test) {
    [void](New-Item -ItemType Directory -Path $dir)
}
$copyright = Join-Path (rustc --print sysroot) 'share\doc\rust\COPYRIGHT-library.html'
if (!(Test-Path -LiteralPath $copyright)) {throw 'Use a Rust toolchain that includes the standard library copyright document.'}
$files = [ordered]@{
    'everythingcli-desktop.exe' = Join-Path $release 'everythingcli-desktop.exe'
    'everythingcli.exe' = Join-Path $release 'everythingcli.exe'
    'examples/LabelDesk.exe' = Join-Path $release 'labeldesk.exe'
    'examples/read-nav.json' = Join-Path $root 'examples/read-nav.json'
    '使用说明.md' = Join-Path $root 'docs/guide.md'
    'LICENSE' = Join-Path $root 'LICENSE'
    'Material-Symbols-LICENSE.txt' = Join-Path $root 'design/Material-Symbols-LICENSE.txt'
    'THIRD_PARTY_NOTICES.txt' = Join-Path $root 'THIRD_PARTY_NOTICES.txt'
    'Rust-COPYRIGHT.html' = $copyright
}
function Hash([string]$path) { (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant() }
$version = (Get-Item -LiteralPath $files['everythingcli-desktop.exe']).VersionInfo.FileVersion
$metadata = cargo metadata --no-deps --locked --format-version 1 --manifest-path "$root\Cargo.toml" | ConvertFrom-Json
if ($LASTEXITCODE -or $version -notmatch '^\d+\.\d+\.\d+$' -or $version -ne $metadata.packages[0].version) {throw 'Unexpected release version'}
$checksums = foreach ($name in $files.Keys) {
    $inputFile=$files[$name]
    if ($name.EndsWith('.exe') -and (Get-Item -LiteralPath $inputFile).VersionInfo.FileVersion -ne $version) {
        throw "Mismatched version: $name"
    }
    [IO.File]::Copy($inputFile,(Join-Path $payload $name),$false)
    "$(Hash $inputFile)  $name"
}
$manifest = Join-Path $payload 'SHA256SUMS.txt'
[IO.File]::WriteAllLines($manifest,$checksums)
$archive = Join-Path $dist "03-everythingcli-Windows-64bit-Portable-v$version.zip"
$zip = [IO.Compression.ZipFile]::Open($archive,'Create')
try {
    foreach ($relative in @($files.Keys) + 'SHA256SUMS.txt') {
        [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip,(Join-Path $payload $relative),"everythingcli/$relative")
    }
} finally { $zip.Dispose() }
$check = [IO.Compression.ZipFile]::OpenRead($archive)
try {
    if ($check.Entries.Count -ne 1+$files.Count) {throw 'Unexpected ZIP contents'}
    foreach ($relative in @($files.Keys) + 'SHA256SUMS.txt') {
        $stream=$check.GetEntry("everythingcli/$relative").Open()
        try { $packed=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($stream)) }
        finally { $stream.Dispose() }
        if ($packed -ne (Hash (Join-Path $payload $relative))) {throw "ZIP mismatch: $relative"}
    }
} finally { $check.Dispose() }

$helper = Join-Path $work 'icons.exe'
$icon = Join-Path $work 'installer.ico'
rustc --edition 2024 -O "$root\packaging\icons.rs" -o $helper
if ($LASTEXITCODE) {throw 'Icon compiler failed'}
& $helper $icon
if ($LASTEXITCODE) {throw 'Icon conversion failed'}

function Installer([string]$File, [bool]$Sandbox) {
    $argsList=@('/V3','/WX','/INPUTCHARSET','UTF8',"/DVERSION=$version","/DPAYLOAD=$payload","/DOUTPUT=$File","/DAPPICON=$icon")
    if ($Sandbox) { $argsList+='/DSANDBOX' }
    & $MakeNsis @argsList "$root\packaging\windows.nsi"
    if ($LASTEXITCODE) {throw 'NSIS compilation failed'}
    $meta=(Get-Item -LiteralPath $File).VersionInfo
    $label=if ($Sandbox) {'everythingcli QA SANDBOX'} else {'everythingcli'}
    if ($meta.ProductName -cne $label -or $meta.FileVersion -ne $version) { throw "Unexpected installer metadata: $meta" }
}
$setup = Join-Path $dist "01-everythingcli-Windows-10-11-64bit-Setup-v$version.exe"
Installer $setup $false
$info=[ordered]@{version=$version;manifest=(Hash $manifest);setup=(Hash $setup);zip=(Hash $archive);zipVerified=$true}
if ($IncludeSandbox) {
    $sandbox = Join-Path $test 'QA-SANDBOX.exe'
    Installer $sandbox $true
    $info.sandbox=Hash $sandbox
}
$info | ConvertTo-Json | Tee-Object -FilePath "$work\package.json"
"Payload and release files: $work"
