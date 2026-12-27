#requires -Version 7.4
# Only the LabelDesk example supplied with the candidate may be operated.
param(
    [Parameter(Mandatory)][string]$Folder,
    [Parameter(Mandatory)][ValidatePattern('^[0-9a-fA-F]{64}$')][string]$CliHash,
    [Parameter(Mandatory)][ValidatePattern('^[0-9a-fA-F]{64}$')][string]$ExampleHash,
    [string]$QaRoot = $env:EVERYTHINGCLI_QA_ROOT
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
if (!$QaRoot) { $QaRoot = Join-Path ([IO.Path]::GetTempPath()) 'everythingcli-qa' }
$QaRoot = [IO.Path]::GetFullPath($QaRoot,(Get-Location).Path)
$exe = (Resolve-Path -LiteralPath (Join-Path $Folder 'everythingcli.exe')).Path
$label = (Resolve-Path -LiteralPath (Join-Path $Folder 'examples\LabelDesk.exe')).Path
if ((Get-FileHash -LiteralPath $exe).Hash -ne $CliHash -or (Get-FileHash -LiteralPath $label).Hash -ne $ExampleHash) { throw 'Handoff hash mismatch.' }
$base = Join-Path $QaRoot ('labels-' + [guid]::NewGuid().ToString('N'))
$out = Join-Path $base '输出 目录'
$copy = Join-Path $base 'bin\examples\LabelDesk.exe'
$null = New-Item -ItemType Directory -Path $out,(Split-Path -Parent $copy)
Copy-Item -LiteralPath $label -Destination $copy
if ((Get-FileHash -LiteralPath $copy).Hash -ne $ExampleHash) { throw 'Isolated example hash mismatch.' }
$label = $copy
if (@(Get-Process -Name LabelDesk -ErrorAction SilentlyContinue | Where-Object {$_.Path -eq $label}).Count) { throw 'Existing LabelDesk at test path.' }
$report = Join-Path $PSScriptRoot '..\reports\qa'
$null = New-Item -ItemType Directory -Path $report -Force
$old = $env:EVERYTHINGCLI_HOME,$env:TEMP,$env:TMP
$env:EVERYTHINGCLI_HOME = Join-Path $base 'home'
$env:TEMP = $env:TMP = $base
$records = [Collections.Generic.List[object]]::new()
$proc = $null

function Assert-QA([string]$Title,[bool]$Success,[string]$Detail) {
    $records.Add([pscustomobject]@{ case=$Title; passed=$Success; observed=$Detail })
    Write-Host "$Title $Success $Detail"
    if (!$Success) { throw "Failed: $Title" }
}

function Test-App([string]$Case,[string[]]$Params,[string]$Code='') {
    $result = & $exe --json @Params | ConvertFrom-Json
    $rc = $LASTEXITCODE
    $pass = if ($Code) { $rc -ne 0 -and $result.ok -eq $false -and $result.error.code -eq $Code }
            else { $rc -eq 0 -and $result.ok -eq $true }
    Assert-QA $Case $pass "exit=$rc ok=$($result.ok) $($result.error.code)"
    return $result
}

function Verify-Image([string]$Case,[string]$File) {
    $img = [Drawing.Image]::FromFile($File)
    try {
        $ok = $img.Width -eq 1000 -and $img.Height -eq 320 -and $img.RawFormat.Guid -eq [Drawing.Imaging.ImageFormat]::Png.Guid
        $digest = (Get-FileHash -LiteralPath $File).Hash
        Assert-QA $Case $ok "$($img.Width)x$($img.Height) SHA256=$digest"
        return $digest
    } finally { $img.Dispose() }
}

Push-Location -LiteralPath $base
try {
    Add-Type -AssemblyName System.Drawing
    $blocked = Join-Path $out '拒绝.png'
    $first = Join-Path $out '样例 甲.png'
    $second = Join-Path $out '样例 乙.png'
    $deny = @('labels','export-png','--text','拒绝','--out',$blocked)
    $null = Test-App 'L01 minimal registration' @('apps','add',$label,'--id','labels','--launch','--inspect','--yes')
    $null = Test-App 'L02 no implicit export' $deny 'ACTION_UNAVAILABLE'
    $launch = Test-App 'L03 launch' @('labels','launch')
    $proc = Get-Process -Id $launch.pid
    if ($proc.Path -ne $label) { throw 'Unexpected process.' }
    $null = $proc.WaitForInputIdle(5000)
    $c = (Test-App 'L04 controls' @('labels','controls')).controls
    $text = @($c | Where-Object { $_.unique -and $_.writable -and $_.target.id -eq '101' })
    $path = @($c | Where-Object { $_.unique -and $_.writable -and $_.target.id -eq '102' })
    $button = @($c | Where-Object { $_.unique -and $_.clickable -and $_.target.id -eq '103' -and $_.label -eq '导出 PNG' })
    Assert-QA 'L05 distinct UIA targets' ($text.Count -eq 1 -and $path.Count -eq 1 -and $button.Count -eq 1) "IDs=101/102/103"
    $flow = @{name='export-png';title='导出 PNG';writeRoot=$out;format='png';steps=@(
        @{op='text';param='text';target=$text[0].target}
        @{op='output';target=$path[0].target}
        @{op='click';target=$button[0].target}
    )}
    $cfg = Join-Path $base 'flow.json'
    $argsFile = Join-Path $base 'params.json'
    $flow | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $cfg -Encoding utf8NoBOM
    $preview = Join-Path $out '试跑.png'
    @{text='试跑 01';out=$preview} | ConvertTo-Json | Set-Content -LiteralPath $argsFile -Encoding utf8NoBOM
    $trial = '' | & $exe --json apps teach labels $cfg --params $argsFile --yes 2>$null | ConvertFrom-Json
    Assert-QA 'L06 preview not published' ($trial.ok -and $trial.published -eq $false) "published=$($trial.published)"
    $previewDigest = Verify-Image 'L07 valid preview' $preview
    $null = Test-App 'L08 rejected preview still denied' $deny 'ACTION_UNAVAILABLE'
    $verified = Join-Path $out '确认.png'
    @{text='试跑 01';out=$verified} | ConvertTo-Json | Set-Content -LiteralPath $argsFile -Encoding utf8NoBOM
    $published = 'PUBLISH' | & $exe --json apps teach labels $cfg --params $argsFile --yes 2>$null | ConvertFrom-Json
    Assert-QA 'L09 publish after verification' ($published.ok -and (Get-FileHash -LiteralPath $verified).Hash -eq $previewDigest) "result matches preview"
    $actions = (Test-App 'L10 discover enabled action' @('apps','describe','labels')).actions
    $enabled = @($actions|Where-Object { $_.name -eq 'export-png' -and $_.overwrite -eq $false -and $_.writeRoot -eq $out })
    Assert-QA 'L11 scoped write, no overwrite' ($enabled.Count -eq 1) "matching=$($enabled.Count)"
    $null = Test-App 'L12 export A' @('labels','export-png','--text','样品 A01','--out',$first)
    $null = Test-App 'L13 export B' @('labels','export-png','--text','乙组 2026','--out',$second)
    $a = Verify-Image 'L14 PNG A' $first
    $b = Verify-Image 'L15 PNG B' $second
    Assert-QA 'L16 parameters change image' ($a -ne $b -and $a -ne $previewDigest -and $b -ne $previewDigest) 'three distinct images'
    $null = Test-App 'L17 deny replacement' @('labels','export-png','--text','改写','--out',$first) 'OUTPUT_EXISTS'
    $foreign = Join-Path $base '外部.png'
    $null = Test-App 'L18 deny outside root' @('labels','export-png','--text','越界','--out',$foreign) 'PATH_NOT_ALLOWED'
    $null = Test-App 'L19 missing text' @('labels','export-png','--out',$blocked) 'INVALID_ARGUMENT'
    $null = Test-App 'L20 wrong suffix' @('labels','export-png','--text','错误后缀','--out',(Join-Path $out 'sample.pdf')) 'INVALID_ARGUMENT'
    $null = Test-App 'L21 unpublish' @('apps','forget','labels','export-png','--yes')
    $null = Test-App 'L22 denied after forget' $deny 'ACTION_UNAVAILABLE'
    $null = Test-App 'L23 revoke' @('apps','remove','labels','--yes')
    $null = Test-App 'L24 denied after revoke' $deny 'APP_NOT_REGISTERED'
    $unchanged = (Get-FileHash -LiteralPath $first).Hash -eq $a -and (Get-FileHash -LiteralPath $second).Hash -eq $b
    Assert-QA 'L25 no extra writes' ($unchanged -and !(Test-Path -LiteralPath $foreign) -and @(Get-ChildItem -LiteralPath $out -Force).Count -eq 4) "images unchanged=$unchanged"
} finally {
    if ($proc -and !$proc.HasExited -and $proc.Path -eq $label) {
        $null = $proc.CloseMainWindow()
        $null = $proc.WaitForExit(3500)
    }
    Pop-Location
    $env:EVERYTHINGCLI_HOME,$env:TEMP,$env:TMP = $old
    $filename = 'labels-' + $CliHash.Substring(0,12).ToUpper() + '.json'
    $passed = @($records | Where-Object passed).Count
    [ordered]@{sha256=$CliHash;example=$ExampleHash;executedAt=(Get-Date -Format o);passed=$passed;expected=25;checks=$records} |
        ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $report $filename) -Encoding utf8NoBOM
    Write-Host "Report: reports/qa/$filename ; passed=$passed/25"
}
