#requires -Version 7.4
# Black-box checks with the installed 7-Zip CLI and a synthetic archive.
param(
    [Parameter(Mandatory)] [string]$Exe,
    [Parameter(Mandatory)] [ValidatePattern('^[0-9a-fA-F]{64}$')] [string]$ExpectedSha256,
    [string]$SevenZip = (Join-Path $env:ProgramFiles '7-Zip\7z.exe'),
    [string]$QaRoot = $env:EVERYTHINGCLI_QA_ROOT
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
if (!$QaRoot) { $QaRoot = Join-Path ([IO.Path]::GetTempPath()) 'everythingcli-qa' }
$QaRoot = [IO.Path]::GetFullPath($QaRoot,(Get-Location).Path)
$Exe = (Resolve-Path -LiteralPath $Exe).Path
$digest = (Get-FileHash -LiteralPath $Exe).Hash
if ($digest -ne $ExpectedSha256) { throw 'Binary does not match handoff.' }
if (-not (Test-Path -LiteralPath $SevenZip -PathType Leaf)) { throw '7z.exe unavailable.' }
$SevenZip = (Resolve-Path -LiteralPath $SevenZip).Path
$base = Join-Path $QaRoot ('cli-' + [guid]::NewGuid().ToString('N'))
$root = Join-Path $base '授权 目录'
$outside = $root + '-other'
$null = New-Item -ItemType Directory -Path $root,$outside
$report = Join-Path $PSScriptRoot '..\reports\qa'
$null = New-Item -ItemType Directory -Path $report -Force
$old = $env:EVERYTHINGCLI_HOME,$env:TEMP,$env:TMP
$env:EVERYTHINGCLI_HOME = Join-Path $base 'home'
$env:TEMP = $env:TMP = $base
$checks = [Collections.Generic.List[object]]::new()
$utf8 = [Text.UTF8Encoding]::new($false)

function Check([string]$Id, [bool]$Pass, [string]$Observed) {
    $state = if ($Pass) { 'PASS' } else { 'FAIL' }
    $checks.Add([pscustomobject]@{ Case = $Id; Result = $state; Observation = $Observed })
    Write-Host "$state $Id $Observed"
}

function Invoke-QACli([string]$Id, [string[]]$Argv, [string]$ErrorCode = '') {
    $raw = @(& $Exe --json @Argv)
    $rc = $LASTEXITCODE
    $r = $raw -join "`n" | ConvertFrom-Json
    $match = if ($ErrorCode) {
        ($rc -ne 0) -and ($r.ok -eq $false) -and ($r.error.code -ceq $ErrorCode)
    } else { ($rc -eq 0) -and ($r.ok -eq $true) }
    Check $Id ($match -and $raw.Count -eq 1) "exit=$rc ok=$($r.ok) $($r.error.code)"
    return $r
}

function Rpc([int]$Id, [string]$Method, [hashtable]$Payload) {
    $message = @{ jsonrpc = '2.0'; method = $Method; params = $Payload }
    if ($Id -gt 0) { $message.id = $Id }
    $server.StandardInput.WriteLine(($message | ConvertTo-Json -Depth 10 -Compress))
    if ($Id -eq 0) { return }
    $line = $server.StandardOutput.ReadLineAsync()
    if (-not $line.Wait(8000)) { throw "MCP timeout: $Method" }
    $response = $line.Result | ConvertFrom-Json
    if ($response.id -ne $Id -or $response.jsonrpc -ne '2.0') { throw 'MCP response mismatch.' }
    return $response
}

Push-Location -LiteralPath $base
try {
    $file = Join-Path $root '私有 测试.zip'
    $zip = [IO.Compression.ZipFile]::Open($file,[IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach ($entry in '报告.pdf','资料/report 2.pdf','ReadMe.txt') {
            $stream = $zip.CreateEntry($entry).Open()
            try { $stream.WriteByte(42) } finally { $stream.Dispose() }
        }
    } finally { $zip.Dispose() }
    $original = (Get-FileHash -LiteralPath $file).Hash
    $foreign = Join-Path $outside 'outside.zip'
    Copy-Item -LiteralPath $file -Destination $foreign
    $broken = Join-Path $root '损坏.zip'
    Set-Content -LiteralPath $broken -Value 'not a zip' -Encoding utf8NoBOM
    $expected = '报告.pdf;资料/report 2.pdf;ReadMe.txt'
    $d = Invoke-QACli 'C01 local doctor' @('doctor')
    Check 'C02 isolated, no model key' ($d.home -eq $env:EVERYTHINGCLI_HOME -and $d.mode -eq 'local' -and $d.apiKeyRequired -eq $false -and $d.apps -eq 0) "mode=$($d.mode), apiKeyRequired=$($d.apiKeyRequired), apps=$($d.apps)"
    $s = Invoke-QACli 'C03 empty scan' @('scan',$root)
    Check 'C04 no fake candidates' ($null -eq $s.recommended -and $s.candidates.Count -eq 0) "candidates=$($s.candidates.Count)"
    $null = Invoke-QACli 'C05 missing directory' @('scan',(Join-Path $base 'absent')) 'PATH_UNAVAILABLE'
    $s = Invoke-QACli 'C06 scan one EXE' @('scan',$SevenZip)
    Check 'C07 archive classification' ($s.candidates.Count -eq 1 -and $s.candidates[0].archive -and $s.candidates[0].path -eq $SevenZip) "kind=$($s.candidates[0].kind)"
    $null = Invoke-QACli 'C08 scan grants nothing' @('7zip','list',$file) 'APP_NOT_REGISTERED'
    $add = @('apps','add',$SevenZip,'--id','7zip','--archive-root',$root)
    $null = Invoke-QACli 'C09 reject no confirmation' $add 'CONFIRMATION_REQUIRED'
    $null = Invoke-QACli 'C10 reject reserved ID' @('apps','add',$SevenZip,'--id','mcp','--yes') 'INVALID_ARGUMENT'
    $null = Invoke-QACli 'C11 add' ($add + '--yes')
    $null = Invoke-QACli 'C12 reject duplicate ID' ($add + '--yes') 'ID_IN_USE'
    $list = Invoke-QACli 'C13 applications' @('apps','list')
    $desc = Invoke-QACli 'C14 authorized actions' @('apps','describe','7zip')
    Check 'C15 no implicit rights' ($list.apps.Count -eq 1 -and $desc.actions.Count -eq 1 -and $desc.actions[0].name -eq 'list' -and !$desc.launch -and !$desc.inspect) "apps=$($list.apps.Count) actions=$($desc.actions.Count)"
    $null = Invoke-QACli 'C16 cannot inspect' @('7zip','controls') 'ACTION_UNAVAILABLE'
    $null = Invoke-QACli 'C17 missing argument' @('7zip','list') 'INVALID_ARGUMENT'
    $items = Invoke-QACli 'C18 list real ZIP' @('7zip','list',$file)
    Check 'C19 Unicode paths and nested entries' ($items.count -eq 3 -and ($items.entries -join ';').Replace('\','/') -ceq $expected) "entries=$($items.count)"
    $null = Invoke-QACli 'C20 sibling prefix escape' @('7zip','list',$foreign) 'PATH_NOT_ALLOWED'
    $null = Invoke-QACli 'C21 parent traversal' @('7zip','list',"$root\..\授权 目录-other\outside.zip") 'PATH_NOT_ALLOWED'
    $null = Invoke-QACli 'C22 relative path' @('7zip','list','授权 目录\私有 测试.zip') 'PATH_NOT_ALLOWED'
    $null = Invoke-QACli 'C23 directory in place of archive' @('7zip','list',$root) 'PATH_NOT_ALLOWED'
    $null = Invoke-QACli 'C24 missing archive' @('7zip','list',(Join-Path $root 'missing.zip')) 'INPUT_UNAVAILABLE'
    $null = Invoke-QACli 'C25 corrupted archive' @('7zip','list',$broken) 'ARCHIVE_ERROR'
    $h = Invoke-QACli 'C26 history' @('history')
    $log = $h.history | ConvertTo-Json -Compress
    Check 'C27 history redacts arguments' ($h.history.Count -gt 1 -and $log -notmatch '私有|测试.zip|outside.zip|报告.pdf|授权 目录' -and $log.Contains('PATH_NOT_ALLOWED')) "records=$($h.history.Count)"
    $psi = [Diagnostics.ProcessStartInfo]::new($Exe)
    $psi.WorkingDirectory = $base
    $psi.ArgumentList.Add('mcp')
    $psi.UseShellExecute = $false
    $psi.RedirectStandardInput = $psi.RedirectStandardOutput = $true
    $psi.StandardInputEncoding = $psi.StandardOutputEncoding = $utf8
    $server = [Diagnostics.Process]::Start($psi)
    try {
        $init = Rpc 1 initialize @{protocolVersion='2025-03-26'; capabilities=@{}; clientInfo=@{name='qa'; version='1'}}
        Check 'M01 initialize' ($init.result.serverInfo.name -eq 'everythingcli' -and $init.result.protocolVersion -eq '2025-03-26') "protocol=$($init.result.protocolVersion)"
        Rpc 0 'notifications/initialized' @{}
        $tools = (Rpc 2 'tools/list' @{}).result.tools
        Check 'M02 discover only enabled actions' ($tools.Count -eq 1 -and $tools[0].name -eq '7zip__list' -and $tools[0].annotations.readOnlyHint -and $tools[0].inputSchema.required -contains 'archive') "tools=$($tools.Count)"
        $allowed = @{name='7zip__list'; arguments=@{archive=$file}}
        $ok = (Rpc 3 'tools/call' $allowed).result
        Check 'M03 list through MCP' ($ok.isError -eq $false -and ($ok.structuredContent.entries -join ';').Replace('\','/') -ceq $expected) "entries=$($ok.structuredContent.count)"
        $deny = (Rpc 4 'tools/call' @{name='7zip__list';arguments=@{archive=$foreign}}).result
        Check 'M04 MCP boundary' ($deny.isError -and $deny.structuredContent.error.code -eq 'PATH_NOT_ALLOWED') $deny.structuredContent.error.code
        $deny = (Rpc 5 'tools/call' @{name='7zip__list';arguments=@{}}).result
        Check 'M05 missing parameter' ($deny.isError -and $deny.structuredContent.error.code -eq 'INVALID_ARGUMENT') $deny.structuredContent.error.code
        $deny = (Rpc 6 'tools/call' @{name='7zip__controls';arguments=@{}}).result
        Check 'M06 ungranted' ($deny.isError -and $deny.structuredContent.error.code -eq 'ACTION_UNAVAILABLE') $deny.structuredContent.error.code
        $null = Invoke-QACli 'C28 removal requires consent' @('apps','remove','7zip') 'CONFIRMATION_REQUIRED'
        $null = Invoke-QACli 'C29 revoke' @('apps','remove','7zip','--yes')
        $tools = (Rpc 7 'tools/list' @{}).result.tools
        Check 'M07 same session after revoke' ($tools.Count -eq 0) "tools=$($tools.Count)"
        $deny = (Rpc 8 'tools/call' $allowed).result
        Check 'M08 stale invocation denied' ($deny.isError -and $deny.structuredContent.error.code -eq 'APP_NOT_REGISTERED') $deny.structuredContent.error.code
    } finally {
        $server.StandardInput.Close()
        $stopped = $server.WaitForExit(5000)
        Check 'M09 clean shutdown on EOF' ($stopped -and $server.ExitCode -eq 0) "stopped=$stopped"
        $server.Dispose()
    }
    $null = Invoke-QACli 'C30 post-revoke CLI call' @('7zip','list',$file) 'APP_NOT_REGISTERED'
    $remaining = Invoke-QACli 'C31 empty registry' @('apps','list')
    Check 'C32 no mutation, no extraction' ($remaining.apps.Count -eq 0 -and (Get-FileHash -LiteralPath $file).Hash -eq $original -and @(Get-ChildItem -LiteralPath $root -Force).Count -eq 2) "apps=$($remaining.apps.Count)"
} catch {
    Check 'FATAL' $false "line $($_.InvocationInfo.ScriptLineNumber) / $($_.Exception.GetType().Name)"
    throw
} finally {
    Pop-Location
    $env:EVERYTHINGCLI_HOME,$env:TEMP,$env:TMP = $old
    $failed = @($checks | Where-Object Result -eq FAIL).Count
    $json = [ordered]@{ sha256=$digest; executedAt=(Get-Date -Format o); passed=$checks.Count-$failed; failed=$failed; checks=$checks }
    $filename = 'cli-' + $digest.Substring(0,12) + '.json'
    $json | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $report $filename) -Encoding utf8NoBOM
    Write-Host "Report: reports/qa/$filename ; failed=$failed/$($checks.Count)"
}
if ($failed) { throw "$failed QA checks failed." }
