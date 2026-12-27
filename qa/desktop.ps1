#requires -Version 7.4
# EverythingCLI desktop smoke test. Use a fresh PowerShell process and a quiet desktop.
# All actions target an exact window or one of its UI Automation elements.
param(
    [Parameter(Mandatory)][string]$Folder,
    [Parameter(Mandatory)][ValidatePattern('^[0-9a-fA-F]{64}$')][string]$DesktopHash,
    [Parameter(Mandatory)][ValidatePattern('^[0-9a-fA-F]{64}$')][string]$CliHash,
    [Parameter(Mandatory)][ValidatePattern('^[0-9a-fA-F]{64}$')][string]$ExampleHash,
    [string]$QaRoot = $env:EVERYTHINGCLI_QA_ROOT
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
if (!$QaRoot) { $QaRoot = Join-Path ([IO.Path]::GetTempPath()) 'everythingcli-qa' }
$QaRoot = [IO.Path]::GetFullPath($QaRoot,(Get-Location).Path)
$key = $DesktopHash.Substring(0,12).ToUpper()
$repo = Split-Path -Parent $PSScriptRoot
$report = Join-Path $repo 'reports\qa'
$qa = Join-Path $QaRoot ('gui-' + [guid]::NewGuid().ToString('N').Substring(0,10))
$bin = Join-Path $qa 'bin'
$out = Join-Path $qa 'output'
$exe = Join-Path $bin 'everythingcli.exe'
$desktop = Join-Path $bin 'everythingcli-desktop.exe'
$label = Join-Path $bin 'examples\LabelDesk.exe'
$null = New-Item -ItemType Directory -Path $out,(Split-Path -Parent $label),$report -Force
$checksums = @{'everythingcli.exe'=$CliHash;'everythingcli-desktop.exe'=$DesktopHash;'examples\LabelDesk.exe'=$ExampleHash}
foreach ($rel in $checksums.Keys) {
    $copy = Join-Path $bin $rel
    Copy-Item -LiteralPath (Join-Path $Folder $rel) -Destination $copy
    if ((Get-FileHash -LiteralPath $copy).Hash -ne $checksums[$rel]) { throw 'Binary mismatch.' }
}
$old = $env:TEMP,$env:TMP,$env:EVERYTHINGCLI_HOME,$env:WEBVIEW2_USER_DATA_FOLDER
$env:TEMP = $env:TMP = $qa
$env:EVERYTHINGCLI_HOME = Join-Path $qa 'home'
$env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $qa 'webview'
$checks = [Collections.Generic.List[object]]::new()
$complete = $false
$ui = $null
$editor = $null
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes,System.Drawing
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class EverythingCliWindowQA {
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out Rect r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h,IntPtr insertAfter,int x,int y,int w,int d,uint flags);
  [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr h,int cmd);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr dlg, int id);
  [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h, uint msg, IntPtr wp, string lp);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,uint msg,IntPtr wp,IntPtr lp);
}
'@

function Assert-ScreenQA([string]$Name,[bool]$Pass,[string]$Detail) {
    $checks.Add([pscustomobject]@{case=$Name;passed=$Pass;observed=$Detail})
    Write-Host "$Name $Pass $Detail"
    if (!$Pass) { throw "Desktop check failed: $Name" }
}
function Lower-QA($Process) {
    $Process.Refresh()
    $handle = $Process.MainWindowHandle
    if ($handle -ne 0 -and $Process.Path -in @($desktop,$label)) {
        # HWND_BOTTOM, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE.
        if ([EverythingCliWindowQA]::IsIconic($handle)) { $null = [EverythingCliWindowQA]::ShowWindowAsync($handle,4) }
        $null = [EverythingCliWindowQA]::SetWindowPos($handle,1,0,0,0,0,19)
    }
}
function Elements-QA {
    if ($ui.HasExited -or $ui.Path -ne $desktop -or $w.Current.ProcessId -ne $ui.Id) { throw 'Window mismatch.' }
    $w.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
}
function Find-QA([string]$Type,[string]$Name) {
    Elements-QA | Where-Object { $_.Current.ControlType.ProgrammaticName -eq "ControlType.$Type" -and $_.Current.Name -eq $Name }
}
function Press-QA([string]$Title) {
    $button = @(Find-QA 'Button' $Title)
    if ($button.Count -ne 1 -or !$button[0].Current.IsEnabled) { throw "No unique enabled button: $Title" }
    $button[0].GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Milliseconds 480
}
function Fill-QA([string]$Title,[string]$Value) {
    $edits = @(Find-QA 'Edit' $Title)
    if ($edits.Count -ne 1) { throw "No unique edit: $Title" }
    $pattern = $edits[0].GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
    $pattern.SetValue($Value)
    Start-Sleep -Milliseconds 120
    if ($pattern.Current.Value -cne $Value) { throw "Input not accepted: $Title" }
}
function Capture-QA([string]$Tag) {
    $h = $w.Current.NativeWindowHandle
    if ($ui.Path -ne $desktop -or $w.Current.ProcessId -ne $ui.Id -or $w.Current.ClassName -ne 'Window Class') { throw 'Capture scope mismatch.' }
    $rect = New-Object EverythingCliWindowQA+Rect
    if (![EverythingCliWindowQA]::GetWindowRect($h,[ref]$rect) -or [EverythingCliWindowQA]::IsIconic($h)) { throw 'Invalid screenshot size.' }
    $bmp = [Drawing.Bitmap]::new($rect.Right-$rect.Left,$rect.Bottom-$rect.Top)
    try {
        $g = [Drawing.Graphics]::FromImage($bmp)
        $dc = $g.GetHdc()
        try { $ok = [EverythingCliWindowQA]::PrintWindow($h,$dc,2) }
        finally { $g.ReleaseHdc($dc); $g.Dispose() }
        if (!$ok) { throw 'PrintWindow failed.' }
        $png = Join-Path $report "desktop-$key-$Tag.png"
        $bmp.Save($png,[Drawing.Imaging.ImageFormat]::Png)
        Write-Host "Screenshot: $png"
    } finally { $bmp.Dispose() }
}
function Pick-QA {
    $scope = [System.Windows.Automation.TreeScope]::Children
    $condition = [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ProcessIdProperty,$ui.Id)
    $dialog = @([System.Windows.Automation.AutomationElement]::RootElement.FindAll($scope,$condition) | Where-Object {$_.Current.ClassName -eq '#32770'})
    if ($dialog.Count -ne 1) { throw 'No unique process-owned picker.' }
    # Direct dialog children only. Never enumerate files, shell history or navigation.
    $fields = $dialog[0].FindAll($scope,[System.Windows.Automation.Condition]::TrueCondition)
    $box = @($fields | Where-Object { $_.Current.AutomationId -eq '1152' -and $_.Current.ClassName -eq 'Edit' })
    $yes = @($fields | Where-Object { $_.Current.AutomationId -eq '1' -and $_.Current.ClassName -eq 'Button' -and $_.Current.Name -match '选择文件夹|选择目录|Select Folder|选择|确定' })
    if ($yes.Count -ne 1 -or $box.Count -ne 1) { throw 'Unexpected picker layout.' }
    $inputControl = [System.Windows.Automation.AutomationElement]::FromHandle($box[0].Current.NativeWindowHandle)
    $acceptControl = [System.Windows.Automation.AutomationElement]::FromHandle($yes[0].Current.NativeWindowHandle)
    if ($inputControl.Current.ProcessId -ne $ui.Id -or $acceptControl.Current.ProcessId -ne $ui.Id) { throw 'Picker scope mismatch.' }
    # Some versions of the Windows shell expose the native picker controls
    # as bare Pane elements. Restrict the fallback to two verified child HWNDs.
    $hbox = [EverythingCliWindowQA]::GetDlgItem($dialog[0].Current.NativeWindowHandle,1152)
    $hyes = [EverythingCliWindowQA]::GetDlgItem($dialog[0].Current.NativeWindowHandle,1)
    if (!$hbox -or !$hyes -or $hbox -ne $inputControl.Current.NativeWindowHandle -or $hyes -ne $acceptControl.Current.NativeWindowHandle) { throw 'Unexpected picker handles.' }
    if (($inputControl.GetSupportedPatterns().ProgrammaticName -contains 'ValuePatternIdentifiers.Pattern') -and ($acceptControl.GetSupportedPatterns().ProgrammaticName -contains 'InvokePatternIdentifiers.Pattern')) {
        $inputControl.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue($out)
        Start-Sleep -Milliseconds 180
        $acceptControl.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    } else {
        if (![EverythingCliWindowQA]::SendMessage($hbox,12,0,$out).ToInt32()) { throw 'Could not set test directory.' }
        Start-Sleep -Milliseconds 180
        if (![EverythingCliWindowQA]::PostMessage($hyes,245,0,0)) { throw 'Could not confirm test directory.' }
    }
    Start-Sleep -Milliseconds 800
}

Push-Location -LiteralPath $qa
try {
    $ui = Start-Process -FilePath $desktop -ArgumentList ('"{0}"' -f $label) -WorkingDirectory $qa -WindowStyle Hidden -PassThru
    Write-Host "Isolated QA: $qa ; desktop PID=$($ui.Id)"
    $w = $null
    for ($i=0; $i -lt 30; $i++) {
        Start-Sleep -Milliseconds 250
        $ui.Refresh()
        if (!$ui.MainWindowHandle) { continue }
        $candidate = [System.Windows.Automation.AutomationElement]::FromHandle($ui.MainWindowHandle)
        if ($candidate.Current.ClassName -eq 'Window Class') { $w = $candidate; break }
    }
    if (!$w) { throw 'No desktop window.' }
    Lower-QA $ui
    for ($i=0; $i -lt 15 -and !(Find-QA 'Button' '确认接入'); $i++) { Start-Sleep -Milliseconds 220 }
    $name = @(Find-QA 'Edit' '命令标识')
    Assert-ScreenQA 'G01 scan and sample identifier' ($name.Count -eq 1 -and $name[0].GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value -eq 'labels') 'labels'
    Capture-QA 'connect'
    $toggle = (Find-QA 'Button' '查看界面控件').GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern)
    if ($toggle.Current.ToggleState -eq [System.Windows.Automation.ToggleState]::Off) { $toggle.Toggle(); Start-Sleep -Milliseconds 300 }
    Press-QA '确认接入'
    $desc = & $exe --json apps describe labels | ConvertFrom-Json
    Assert-ScreenQA 'G02 GUI to CLI' ($desc.ok -and $desc.path -eq $label -and $desc.launch -and $desc.inspect -and $desc.actions.Count -eq 2) "actions=$($desc.actions.Count)"
    $run = @(Find-QA 'Button' '运行')
    if ($run.Count -ne 2) { throw 'Unexpected initial action count.' }
    $run[0].GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Milliseconds 760
    $instances = @(Get-Process -Name LabelDesk -ErrorAction SilentlyContinue | Where-Object {$_.Path -eq $label})
    Assert-ScreenQA 'G03 launch isolated editor' ($instances.Count -eq 1) "instances=$($instances.Count)"
    $editor = $instances[0]
    Lower-QA $editor
    Press-QA '开始示范'
    Assert-ScreenQA 'G04 three demo steps' (@(Find-QA 'Text' '执行顺序 · 3 / 24').Count -eq 1) '3 steps'
    Capture-QA 'teach'
    Press-QA '选择目录'
    Start-Sleep -Milliseconds 350
    Pick-QA
    Assert-ScreenQA 'G05 isolated directory' (@(Find-QA 'Text' $out).Count -eq 1) 'directory confirmed'
    Press-QA '试运行'
    $preview = Join-Path $out '试跑.png'
    Fill-QA '文本参数 · --text' '样品 A01'
    Fill-QA '新文件路径 · --out' $preview
    Press-QA '开始试运行'
    # Golden from the independently decoded, visually checked LabelDesk RC1 output.
    $golden = '9F0162D206607AC7856296CF2A154C9962EF23A8C901B0674DE62F2411E05E6E'
    # The editor writes asynchronously. Poll its result, never replay the action.
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $ready = $false
    do {
        if (Test-Path -LiteralPath $preview -PathType Leaf) {
            try {
                $ready = (Get-FileHash -LiteralPath $preview -ErrorAction Stop).Hash -eq $golden -and
                         @(Find-QA 'Button' '确认并授权').Count -eq 1
            } catch [IO.IOException] { $ready = $false }
        }
        if (!$ready) { Start-Sleep -Milliseconds 160 }
    } while (!$ready -and $timer.ElapsedMilliseconds -lt 10000)
    Assert-ScreenQA 'G06 preview matches approved image' $ready "sample A01, preview and confirmation ready=$ready, wait=$($timer.ElapsedMilliseconds)ms"
    $final = Join-Path $out '已授权.png'
    $deny = & $exe --json labels export-png --text '乙组 2026' --out $final | ConvertFrom-Json
    Assert-ScreenQA 'G07 no implicit publish' ($deny.error.code -eq 'ACTION_UNAVAILABLE' -and !(Test-Path -LiteralPath $final)) $deny.error.code
    Capture-QA 'verify'
    Press-QA '确认并授权'
    $result = & $exe --json labels export-png --text '乙组 2026' --out $final | ConvertFrom-Json
    $expected = '3DD9BC1482F4E72FB1C3E5B8EEE6055E0AC6609E1687C9F0125AF1BFA81BA554'
    Assert-ScreenQA 'G08 authorized replay' ($result.ok -and (Get-FileHash -LiteralPath $final).Hash -eq $expected) 'second sample'
    $desc = & $exe --json apps describe labels | ConvertFrom-Json
    Assert-ScreenQA 'G09 shared authorization' ($desc.ok -and $desc.actions.Count -eq 3 -and $desc.actions.name -contains 'export-png') '3 actions'
    $complete = $true
} catch {
    $checks.Add([pscustomobject]@{case='interrupted';passed=$false;observed="line $($_.InvocationInfo.ScriptLineNumber) / $($_.Exception.GetType().Name)"})
    throw
} finally {
    if ($complete) {
        foreach ($p in @($editor,$ui)) {
            if (!$p.HasExited -and $p.Path -in @($desktop,$label)) { $null = $p.CloseMainWindow(); $null = $p.WaitForExit(2500) }
        }
    }
    Pop-Location
    $env:TEMP,$env:TMP,$env:EVERYTHINGCLI_HOME,$env:WEBVIEW2_USER_DATA_FOLDER = $old
    $raw = [ordered]@{sha256=$checksums;executedAt=(Get-Date -Format o);complete=$complete;checks=$checks}
    $raw | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $report "desktop-$key.json") -Encoding utf8NoBOM
    Write-Host "Report: reports/qa/desktop-$key.json ; complete=$complete"
}
