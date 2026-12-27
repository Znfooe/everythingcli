param([string]$LlvmBin)
. "$PSScriptRoot\env.ps1"
if (!$LlvmBin) {
    $llvm = Get-Command llvm-cov -EA SilentlyContinue
    if ($llvm) { $LlvmBin = Split-Path $llvm.Source }
    else {
        $LlvmBin = Join-Path (rustc --print sysroot) 'lib\rustlib\x86_64-pc-windows-msvc\bin'
    }
}
$cov = Join-Path $LlvmBin 'llvm-cov.exe'
$prof = Join-Path $LlvmBin 'llvm-profdata.exe'
& $cov --version
if($LASTEXITCODE -ne 0){throw 'Missing LLVM coverage tools'}
$marks = New-Item -Path (Join-Path $dev ('coverage-' + [guid]::NewGuid().ToString('N'))) -ItemType Directory
$originalProfile = $env:LLVM_PROFILE_FILE
$originalTarget = $env:CARGO_TARGET_DIR
try {
$env:LLVM_PROFILE_FILE = "$marks\%p-%m.profraw"
$env:CARGO_TARGET_DIR = Join-Path $dev 'cov-target'
New-Item -ItemType Directory -Force -Path reports |Out-Null
# Instrument the product, not hundreds of third-party crates.
$artifact = cargo rustc --locked --profile test --lib --message-format json -- -C instrument-coverage
if($LASTEXITCODE -ne 0){throw 'Instrumented build failed'}
$exe = ($artifact | ConvertFrom-Json | Where-Object { $_.executable -and $_.target.name -eq 'everythingcli' } | Select-Object -Last 1).executable
if(!$exe){throw 'Unit test executable not found'}
& $exe --test-threads=1 | Tee-Object -FilePath reports\unit-coverage.txt
if($LASTEXITCODE -ne 0){throw 'Instrumented unit tests failed'}
$raw = @(Get-ChildItem -LiteralPath $marks -Filter '*.profraw' | ForEach-Object FullName)
& $prof merge -sparse $raw -o "$marks\units.profdata"
if($LASTEXITCODE -ne 0){throw 'Failed to merge profiles'}
& $cov report $exe "-instr-profile=$marks\units.profdata" -ignore-filename-regex='[\\/]registry[\\/]|[\\/]rustc[\\/]' | Tee-Object -FilePath reports\coverage.txt
if($LASTEXITCODE -ne 0){throw 'Coverage report failed'}
& $cov show $exe "-instr-profile=$marks\units.profdata" -ignore-filename-regex='[\\/]registry[\\/]|[\\/]rustc[\\/]' | Set-Content "$marks\lines.txt"
"Line details: $marks\lines.txt"
if($LASTEXITCODE -ne 0){throw 'Line coverage collection failed'}

# Exclude the fixture and the trailing #[cfg(test)] modules from the denominator.
# DA records are LLVM's per-line execution counts, not a guess based on source length.
$lcov = & $cov export $exe "-instr-profile=$marks\units.profdata" -format=lcov -ignore-filename-regex='[\\/]registry[\\/]|[\\/]rustc[\\/]'
if($LASTEXITCODE -ne 0){throw 'LCOV export failed'}
$lcov | Set-Content "$marks\units.lcov"
$critical = 'catalog','apple_catalog','paths','store','engine','flow','native','mcp','archive'
$src = (Resolve-Path src).Path
$expected = @(Get-ChildItem $src -File -Filter '*.rs' | Where-Object BaseName -ne 'platform_tests' | ForEach-Object BaseName)
$rows = @()
$module = $null
foreach ($record in $lcov) {
    if ($record -match '^SF:(.+)$') {
        $module = $null
        $path = [IO.Path]::GetFullPath($Matches[1])
        if ([IO.Path]::GetDirectoryName($path) -ne $src) {continue}
        $name = [IO.Path]::GetFileNameWithoutExtension($path)
        if ($name -notin $expected) {continue}
        $module = $name
        $cut = (Select-String -LiteralPath $path -Pattern '^#\[cfg\(test\)\]' | Select-Object -First 1).LineNumber
        if (!$cut) {$cut=[int]::MaxValue}
        $hits = 0
        $lines = 0
        $missed = @()
    } elseif ($module -and $record -match '^DA:(\d+),(\d+)') {
        $line=[int]$Matches[1]
        if ($line -lt $cut) {
            $lines++
            if ([long]$Matches[2] -gt 0) { $hits++ } else { $missed += $line }
        }
    } elseif ($module -and $record -eq 'end_of_record') {
        if (!$lines) {throw "Empty coverage: $module"}
        $key = $module -in $critical
        $rows += [pscustomobject]@{module=$module; covered=$hits; lines=$lines;
            percentage=[math]::Round($hits*100/$lines,2); key=$key;
            pass=(!$key -or $hits*100 -ge 90*$lines); missed=$missed}
        $module=$null
    }
}
if (!$rows.Count -or (Compare-Object $expected $rows.module)) { throw 'Incomplete module coverage data' }
$hits=($rows | Measure-Object -Property covered -Sum).Sum
$lines=($rows | Measure-Object -Property lines -Sum).Sum
$rows += [pscustomobject]@{module='TOTAL';covered=$hits;lines=$lines;percentage=[math]::Round($hits*100/$lines,2);
    key=$false;pass=($hits*100 -ge 80*$lines);missed=@()}
$rows | ConvertTo-Json -Depth 4 | Set-Content reports\production-coverage.json
$rows | Format-Table module,covered,lines,percentage,key,pass | Out-String | Tee-Object -FilePath reports\production-coverage.txt
if ($rows | Where-Object {!$_.pass}) {throw 'Coverage below 80% total or 90% per key module'}
} finally {
    $env:LLVM_PROFILE_FILE = $originalProfile
    $env:CARGO_TARGET_DIR = $originalTarget
}
