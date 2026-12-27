# Dot-source: isolated per-checkout defaults. Set EVERYTHINGCLI_DEV before
# building to use another work drive. Never modify the machine's PATH.
$ErrorActionPreference = 'Stop'
$dev = if ($env:EVERYTHINGCLI_DEV) { $env:EVERYTHINGCLI_DEV } else { Join-Path (Split-Path $PSScriptRoot) '.build' }
if (![IO.Path]::IsPathFullyQualified($dev)) { throw 'EVERYTHINGCLI_DEV must be an absolute path' }
if (!$env:CARGO_HOME) { $env:CARGO_HOME = Join-Path $dev 'cargo' }
if (!$env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = Join-Path $dev 'target' }
$env:TEMP = Join-Path $dev 'tmp'
$env:TMP = $env:TEMP
$env:npm_config_cache = Join-Path $dev 'npm'
if (!$env:CARGO_BUILD_JOBS) { $env:CARGO_BUILD_JOBS = 2 }
foreach ($d in $env:CARGO_HOME,$env:CARGO_TARGET_DIR,$env:TEMP) {
    New-Item -ItemType Directory -Force -Path $d | Out-Null
}
