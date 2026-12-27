#requires -Version 7.4
. "$PSScriptRoot\env.ps1"
$report = New-Item -ItemType Directory -Force -Path reports
$static = "$report\static.txt"
"everythingcli Windows · $(Get-Date -Format o)" | Set-Content $static
function Check-Step {
    param($cmd,[string[]]$parts)
    "$cmd $($parts -join ' ')" | Add-Content $static
    & $cmd @parts *>> $static
    if ($LASTEXITCODE -ne 0) {Get-Content $static -Tail 40;throw "$cmd failed"}
    'PASS' | Add-Content $static
}
Check-Step cargo @('fmt','--all','--check')
Check-Step rustfmt @('--edition','2024','--check','packaging/icons.rs')
Check-Step cargo @('check','--all-targets','--locked')
Check-Step cargo @('clippy','--locked','--all-features','--all-targets','--','-D','warnings')
Check-Step cargo @('check','--no-default-features','--bin','everythingcli','--locked')
foreach ($f in Get-ChildItem ui -Filter '*.js') { Check-Step node @('--check',"ui/$($f.Name)") }
Check-Step node @('scripts/check-ui.mjs')
Check-Step node @('scripts/check-installer.mjs')
Check-Step node @('scripts/notices.mjs','--check')
Check-Step node @('--check','scripts/ui-unit.mjs')
foreach ($script in Get-ChildItem scripts,qa -Recurse -Filter '*.ps1' -File) {
    $issues = $null
    [void][System.Management.Automation.Language.Parser]::ParseFile($script.FullName,[ref]$null,[ref]$issues)
    if ($issues) { $issues | Add-Content $static; throw "PowerShell syntax: $script" }
    "PowerShell syntax: $($script.Name) PASS" | Add-Content $static
}
& "$PSScriptRoot\audit.ps1" | Tee-Object -FilePath $static -Append
node --test --test-reporter=spec scripts/ui-unit.mjs *> "$report\unit-ui.txt"
if ($LASTEXITCODE -ne 0) {Get-Content "$report\unit-ui.txt"; throw "UI unit tests failed"}
Get-Content "$report\unit-ui.txt" | Select-String 'tests |pass |fail '
cargo test --locked --all-targets --all-features -- --test-threads=1 *> "$report\unit.txt"
if ($LASTEXITCODE -ne 0) {Get-Content "$report\unit.txt" -Tail 45;throw "Unit tests failed"}
Get-Content "$report\unit.txt" | Select-String 'test result:'
