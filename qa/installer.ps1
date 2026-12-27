#requires -Version 7.4
# Only an independently pinned QA SANDBOX build may be tested here.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Installer,
    [Parameter(Mandatory)][ValidatePattern('^[0-9A-Fa-f]{64}$')][string]$ExpectedSha256,
    [ValidatePattern('^[0-9A-Fa-f]{64}$')][string]$ExpectedManifestSha256,
    [string]$ExpectedVersion = '0.2.0',
    [string]$QaRoot = $env:EVERYTHINGCLI_QA_ROOT,
    [ValidateRange(10,300)][int]$TimeoutSeconds = 60
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
if (!$IsWindows) { throw 'A Windows sandbox is required.' }
if (!$QaRoot -or $QaRoot -notmatch '^[A-Za-z]:[\\/]' -or $QaRoot -match '["\r\n]') {
    throw 'Supply an absolute local -QaRoot or EVERYTHINGCLI_QA_ROOT.'
}
$QaRoot = [IO.Path]::GetFullPath($QaRoot)
if ($QaRoot -eq [IO.Path]::GetPathRoot($QaRoot)) { throw 'Use a dedicated QA directory, not a volume root.' }
$Installer = (Resolve-Path -LiteralPath $Installer).Path
$label = 'everythingcli QA SANDBOX'
$marker = "everythingcli-installer-v1`r`n"
$key = $ExpectedSha256.Substring(0,12).ToUpperInvariant()
$run = 'nsis-' + [guid]::NewGuid().ToString('N').Substring(0,12)
$workspace = Join-Path $QaRoot $run
$install = Join-Path $workspace '测试 安装'
$retained = Join-Path $workspace '保留数据'
$foreign = Join-Path $workspace '未标记 目录'
$state = Join-Path $workspace '独立 配置'
$temp = Join-Path $workspace 'temp'
$web = Join-Path $workspace 'webview'
$flag = Join-Path $install 'installed.flag'
$uninstaller = Join-Path $install 'Uninstall.exe'
$manifest = Join-Path $install 'SHA256SUMS.txt'
$cli = Join-Path $install 'everythingcli.exe'
$example = Join-Path $install 'examples\LabelDesk.exe'
$stateCanary = Join-Path $state '用户数据.txt'
$extra = '自建 文件\保留.txt'
$reportDir = Join-Path $PSScriptRoot '..\reports\qa'
$results = [Collections.Generic.List[object]]::new()
$events = [Collections.Generic.List[object]]::new()
$evidence = [ordered]@{ installerSha256=$ExpectedSha256; run=$run; startedAt=(Get-Date -Format o) }

function Require-QA([bool]$Condition, [string]$Reason) {
    if (!$Condition) { throw $Reason }
}
function Complete-QA([string]$Case, [string]$Observation) {
    $results.Add([pscustomobject]@{case=$Case;passed=$true;observed=$Observation})
    Write-Host "PASS $Case $Observation"
}
function Hash-QA([string]$File) {
    (Get-FileHash -LiteralPath $File -Algorithm SHA256).Hash
}
function Check-PathQA([string]$Path) {
    # Check every existing component, including the user-supplied root.
    $current = [IO.Path]::GetFullPath($Path)
    while ($current) {
        if (Test-Path -LiteralPath $current) {
            $item = Get-Item -LiteralPath $current -Force
            Require-QA (!($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) 'Junctions and links are not accepted.'
        }
        $current = [IO.Path]::GetDirectoryName($current)
    }
}
function Check-BinaryQA([string]$Path, [string]$Hash) {
    Check-PathQA $Path
    Require-QA ((Hash-QA $Path) -eq $Hash) 'Binary SHA-256 mismatch.'
    $version = [Diagnostics.FileVersionInfo]::GetVersionInfo($Path)
    Require-QA ($version.FileDescription -ceq $label -and $version.ProductName -ceq $label) 'Not an identified QA sandbox binary.'
}
function Write-CanaryQA([string]$Path) {
    Check-PathQA $Path
    Require-QA (!(Test-Path -LiteralPath $Path)) 'Unexpected sentinel collision.'
    $null = [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($Path))
    [IO.File]::WriteAllText($Path,[guid]::NewGuid().ToString('N'))
    Hash-QA $Path
}
function Check-CanaryQA([string]$Path, [string]$Hash) {
    Check-PathQA $Path
    Require-QA ((Hash-QA $Path) -eq $Hash) 'User sentinel changed or missing.'
}
function Invoke-SandboxQA([string]$Destination, [switch]$Uninstall) {
    Check-PathQA $Destination
    Require-QA ($Destination -in @($install,$foreign) -and [IO.Path]::GetDirectoryName($Destination) -eq $workspace) 'Unexpected destination.'
    if ($Uninstall) {
        Require-QA ($Destination -eq $install -and [IO.File]::ReadAllText($flag) -ceq $marker) 'Unmarked uninstall target.'
        $program = $uninstaller
        $arguments = '/S'
        Check-BinaryQA $program $evidence.uninstallerSha256
    } else {
        $program = $Installer
        # NSIS interprets the unquoted tail after /D= as one installation path.
        $arguments = "/S /D=$Destination"
        Check-BinaryQA $program $ExpectedSha256
    }
    $p = Start-Process -FilePath $program -WorkingDirectory $workspace -ArgumentList $arguments -WindowStyle Hidden -PassThru
    try {
        Require-QA ($p.WaitForExit($TimeoutSeconds * 1000)) 'Installer timeout; no process was force-terminated.'
        $events.Add([pscustomobject]@{case=$stage;uninstall=[bool]$Uninstall;exit=$p.ExitCode})
        return $p.ExitCode
    } finally { $p.Dispose() }
}
function Read-PayloadQA {
    Check-PathQA $flag
    Check-PathQA $manifest
    Require-QA ([IO.File]::ReadAllText($flag) -ceq $marker) 'Unexpected installed.flag content.'
    $digest = Hash-QA $manifest
    if ($ExpectedManifestSha256) { Require-QA ($digest -eq $ExpectedManifestSha256) 'Published manifest mismatch.' }
    if ($evidence.manifestSha256) { Require-QA ($digest -eq $evidence.manifestSha256) 'Manifest changed on reinstall.' }
    $evidence.manifestSha256 = $digest
    $payload = @{}
    foreach ($line in [IO.File]::ReadAllLines($manifest)) {
        if ($line -cnotmatch '^([A-Fa-f0-9]{64})  (\S.*)$') { throw 'Malformed GNU SHA256SUMS line.' }
        $hash,$name = $Matches[1],$Matches[2]
        if ($name -match '[:\\]|(^|/)(\.{1,2}|)(/|$)|[ .](/|$)' -or [IO.Path]::IsPathRooted($name) -or
            $name -in @('installed.flag','Uninstall.exe','SHA256SUMS.txt') -or $payload.ContainsKey($name)) {
            throw 'Unexpected or duplicate payload path.'
        }
        $path = [IO.Path]::GetFullPath($name,$install)
        Require-QA ($path.StartsWith($install+'\',[StringComparison]::OrdinalIgnoreCase)) 'Payload outside the sandbox.'
        Check-PathQA $path
        Require-QA ((Hash-QA $path) -eq $hash) 'Installed file differs from manifest.'
        $payload[$name] = $hash
    }
    foreach ($name in 'everythingcli.exe','everythingcli-desktop.exe','examples/LabelDesk.exe') {
        Require-QA ($payload.ContainsKey($name)) 'Incomplete installed payload.'
    }
    Check-PathQA $uninstaller
    if (!$evidence.uninstallerSha256) { $evidence.uninstallerSha256 = Hash-QA $uninstaller }
    Check-BinaryQA $uninstaller $evidence.uninstallerSha256
    $evidence.payloadFiles = $payload.Count
    $evidence.cliSha256 = $payload['everythingcli.exe']
    foreach ($item in (Get-ChildItem -LiteralPath $install -Recurse -Force)) {
        Require-QA (!($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) 'Unexpected link in installed tree.'
        if (!$item.PSIsContainer) {
            $rel = [IO.Path]::GetRelativePath($install,$item.FullName).Replace('\','/')
            Require-QA ($payload.ContainsKey($rel) -or $rel -in @('installed.flag','Uninstall.exe','SHA256SUMS.txt',$extra.Replace('\','/'))) 'Unexpected installed file.'
        }
    }
    $active = @(Get-Process -Name everythingcli,everythingcli-desktop,LabelDesk -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -and $_.Path.StartsWith($install+'\',[StringComparison]::OrdinalIgnoreCase) })
    Require-QA (!$active.Count) 'Installed application unexpectedly started.'
    return $payload
}
function Run-CliQA([string[]]$Argv, [string]$ErrorCode='') {
    Require-QA ((Hash-QA $cli) -eq $evidence.cliSha256) 'Installed CLI changed.'
    $result = & $cli --json @Argv | ConvertFrom-Json
    $rc = $LASTEXITCODE
    if ($ErrorCode) {
        Require-QA ($rc -ne 0 -and $result.ok -eq $false -and $result.error.code -eq $ErrorCode) 'Expected rejected CLI request.'
    } else { Require-QA ($rc -eq 0 -and $result.ok -eq $true) 'Installed CLI request failed.' }
    return $result
}
function Check-StateQA {
    $app = Run-CliQA @('apps','describe','labels')
    Require-QA ($app.path -eq $example -and $app.launch -eq $true -and $app.available -eq $true) 'Registration not preserved.'
    Check-CanaryQA $stateCanary $evidence.stateCanarySha256
}
function Remove-PayloadQA([hashtable]$Payload, [string]$CanaryHash) {
    Require-QA ((Invoke-SandboxQA $install -Uninstall) -eq 0) 'Silent uninstall failed.'
    # A self-copying NSIS uninstaller can finish after the parent exits.
    $remaining = @($Payload.Keys) + @('Uninstall.exe','installed.flag','SHA256SUMS.txt')
    $deadline = [DateTime]::UtcNow.AddSeconds($TimeoutSeconds)
    do {
        Start-Sleep -Milliseconds 250
        $remaining = @($remaining | Where-Object { Test-Path -LiteralPath (Join-Path $install $_) })
    } while ($remaining.Count -and [DateTime]::UtcNow -lt $deadline)
    Require-QA (!$remaining.Count) 'Product files remain after uninstall.'
    Check-CanaryQA $stateCanary $evidence.stateCanarySha256
    Check-CanaryQA (Join-Path $install $extra) $CanaryHash
    $left = @(Get-ChildItem -LiteralPath $install -Force -Recurse)
    Require-QA (!@($left | Where-Object { $_.Attributes -band [IO.FileAttributes]::ReparsePoint }).Count) 'Unexpected link after uninstall.'
    Require-QA (@($left | Where-Object { !$_.PSIsContainer }).Count -eq 1) 'Uninstall left extra files.'
}

$stage = 'W01'
$old = $env:TEMP,$env:TMP,$env:EVERYTHINGCLI_HOME,$env:WEBVIEW2_USER_DATA_FOLDER
$null = [IO.Directory]::CreateDirectory($reportDir)
try {
    Check-BinaryQA $Installer $ExpectedSha256
    Check-PathQA $workspace
    Require-QA (!(Test-Path -LiteralPath $workspace)) 'QA directory collision.'
    foreach ($dir in $temp,$web,$state) { $null = [IO.Directory]::CreateDirectory($dir) }
    $env:TEMP = $env:TMP = $temp
    $env:EVERYTHINGCLI_HOME = $state
    $env:WEBVIEW2_USER_DATA_FOLDER = $web
    $evidence.stateCanarySha256 = Write-CanaryQA $stateCanary
    Complete-QA $stage 'Sandbox metadata, pinned installer hash and fresh isolated state.'

    $stage = 'W02'
    Require-QA ((Invoke-SandboxQA $install) -eq 0) 'Silent install failed.'
    $payload = Read-PayloadQA
    Complete-QA $stage "Clean install: $($payload.Count) payload hashes, marker and uninstaller."

    $stage = 'W03'
    $doctor = Run-CliQA @('doctor')
    Require-QA ($doctor.home -eq $state -and $doctor.mode -eq 'local' -and $doctor.apps -eq 0 -and $doctor.version -eq $ExpectedVersion) 'Unexpected installed CLI identity or state.'
    $evidence.version = $doctor.version
    $null = Run-CliQA @('apps','add',$example,'--id','labels','--launch','--yes')
    $evidence.firstCanarySha256 = Write-CanaryQA (Join-Path $install $extra)
    Check-StateQA
    Complete-QA $stage 'Isolated doctor, sample registration and two user canaries.'

    $stage = 'W04'
    Require-QA ((Invoke-SandboxQA $install) -eq 0) 'Repeat installation failed.'
    $payload = Read-PayloadQA
    Check-StateQA
    Check-CanaryQA (Join-Path $install $extra) $evidence.firstCanarySha256
    Complete-QA $stage 'Repeat install retained registration and user data.'

    $stage = 'W05'
    Remove-PayloadQA $payload $evidence.firstCanarySha256
    Complete-QA $stage 'Silent uninstall removed package files only.'

    $stage = 'W06'
    # Keep the first canary intact but free the original path for a clean install.
    Check-PathQA $install
    Require-QA ((Resolve-Path -LiteralPath $install).Path -eq $install -and [IO.Path]::GetDirectoryName($install) -eq $workspace -and
                [IO.Path]::GetDirectoryName($retained) -eq $workspace -and !(Test-Path -LiteralPath $retained)) 'Unexpected retained-data path.'
    Rename-Item -LiteralPath $install -NewName '保留数据'
    Check-CanaryQA (Join-Path $retained $extra) $evidence.firstCanarySha256
    Require-QA ((Invoke-SandboxQA $install) -eq 0) 'Clean reinstall failed.'
    $payload = Read-PayloadQA
    Check-StateQA
    $null = Run-CliQA @('apps','remove','labels','--yes')
    $null = Run-CliQA @('apps','describe','labels') 'APP_NOT_REGISTERED'
    $evidence.secondCanarySha256 = Write-CanaryQA (Join-Path $install $extra)
    Remove-PayloadQA $payload $evidence.secondCanarySha256
    Complete-QA $stage 'Same-path reinstall recovered user state; revocation and uninstall passed.'

    $stage = 'W07'
    $foreignFile = Join-Path $foreign '已有文件.txt'
    $evidence.foreignCanarySha256 = Write-CanaryQA $foreignFile
    $refused = Invoke-SandboxQA $foreign
    Check-CanaryQA $foreignFile $evidence.foreignCanarySha256
    Require-QA ($refused -eq 2 -and @(Get-ChildItem -LiteralPath $foreign -Force).Count -eq 1) 'Unmarked non-empty directory was not rejected intact.'
    Check-CanaryQA $stateCanary $evidence.stateCanarySha256
    Check-CanaryQA (Join-Path $retained $extra) $evidence.firstCanarySha256
    Check-CanaryQA (Join-Path $install $extra) $evidence.secondCanarySha256
    Complete-QA $stage 'Unmarked non-empty directory rejected with exit=2; all canaries intact.'

    $stage = 'W08'
    # A lookalike marker with the right filename, byte count and line ending
    # must not turn the untouched W07 test directory into an upgrade target.
    $fakeFlag = Join-Path $foreign 'installed.flag'
    Check-PathQA $fakeFlag
    Require-QA (!(Test-Path -LiteralPath $fakeFlag)) 'Unexpected marker in W07 directory.'
    [IO.File]::WriteAllText($fakeFlag,"everythingcli-installer-v0`r`n",[Text.UTF8Encoding]::new($false))
    $evidence.invalidMarkerSha256 = Hash-QA $fakeFlag
    $refusedMarker = Invoke-SandboxQA $foreign
    Check-CanaryQA $fakeFlag $evidence.invalidMarkerSha256
    Check-CanaryQA $foreignFile $evidence.foreignCanarySha256
    Require-QA ($refused -eq 2 -and $refusedMarker -eq 2 -and @(Get-ChildItem -LiteralPath $foreign -Force).Count -eq 2) 'Invalid marker allowed installation or altered the test directory.'
    Check-CanaryQA $stateCanary $evidence.stateCanarySha256
    Check-CanaryQA (Join-Path $retained $extra) $evidence.firstCanarySha256
    Check-CanaryQA (Join-Path $install $extra) $evidence.secondCanarySha256
    Complete-QA $stage 'Invalid marker rejected with exit=2; marker and all original files unchanged.'
} catch {
    $results.Add([pscustomobject]@{case=$stage;passed=$false;observed="line $($_.InvocationInfo.ScriptLineNumber) / $($_.Exception.GetType().Name)"})
    throw
} finally {
    $env:TEMP,$env:TMP,$env:EVERYTHINGCLI_HOME,$env:WEBVIEW2_USER_DATA_FOLDER = $old
    $evidence.events = $events
    $evidence.checks = $results
    $evidence.passed = @($results | Where-Object passed).Count
    $evidence.expected = 8
    $evidence | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $reportDir "installer-$key.json") -Encoding utf8NoBOM
    Write-Host "Report: reports/qa/installer-$key.json ; passed=$($evidence.passed)/$($evidence.expected)"
}
