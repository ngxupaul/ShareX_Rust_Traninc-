<#
.SYNOPSIS
Automated Gate G1 live scrolling capture probe for TRANINC Capture Rust on Windows.

.DESCRIPTION
Opens a real WinForms window with a sticky header and 80 uniquely numbered scrollable lines,
triggers `-ScrollingCapture` on an isolated portable copy of sharex.exe, verifies:
  1. The live non-activating picker (`TranincPickerHintRs`) appears WITHOUT stealing focus
     from the target window (Gate G1: zero spurious focus loss / browser reload).
  2. Clicking inside the scrollable control triggers live scrolling + TranincStitcher.
  3. The saved stitched PNG is taller than the viewport and cleanly exits via `-ExitShareX`.
#>
[CmdletBinding()]
param(
    [string]$Executable = ""
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

if ([string]::IsNullOrWhiteSpace($Executable)) {
    $portableExe = Join-Path $PSScriptRoot "..\target\TRANINC-P7-portable\sharex.exe"
    $Executable = if (Test-Path -LiteralPath $portableExe) { $portableExe } else {
        Join-Path $PSScriptRoot "..\target\release\sharex.exe"
    }
}
$sourceExe = (Resolve-Path -LiteralPath $Executable).ProviderPath
$sourceDir = Split-Path -Parent $sourceExe

Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing

if (-not ('TranincScrollProbeNative' -as [type])) {
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;

public static class TranincScrollProbeNative {
    [DllImport("user32.dll")]
    public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr FindWindow(string className, string windowName);
    [DllImport("user32.dll")]
    public static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")]
    public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")]
    public static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")]
    public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")]
    public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
    [DllImport("user32.dll")]
    public static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left, Top, Right, Bottom; }

    public static void LeftClick(int x, int y) {
        SetCursorPos(x, y);
        System.Threading.Thread.Sleep(80);
        mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero); // LEFTDOWN
        System.Threading.Thread.Sleep(50);
        mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero); // LEFTUP
    }
}
'@
}

$temp = Join-Path $env:TEMP ("TranincScrollG1-" + [guid]::NewGuid().ToString("N").Substring(0,8))
$profileDir = Join-Path $temp "ShareX"
$outDir = Join-Path $temp "out"
New-Item -ItemType Directory -Path $profileDir -Force | Out-Null
New-Item -ItemType Directory -Path $outDir -Force | Out-Null

$exe = Join-Path $temp "sharex.exe"
Copy-Item -LiteralPath $sourceExe -Destination $exe
$skia = Join-Path $sourceDir "libSkiaSharp.dll"
if (Test-Path -LiteralPath $skia) { Copy-Item -LiteralPath $skia -Destination $temp }
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
[System.IO.File]::WriteAllText((Join-Path $temp "Portable"), "", $utf8NoBom)

$cfg = @{
    Language = "English"
    ShowStartScreen = $false
    AutoCheckUpdate = $false
    ShowIconPackPrompt = $false
    ActionsToolbarRunAtStartup = $false
    SilentRun = $true
    UseCustomScreenshotsPath = $true
    CustomScreenshotsPath = $outDir
    SaveImageSubFolderPattern = ""
    DefaultTaskSettings = @{
        AfterCaptureJob = "SaveImageToFile"
        AfterUploadJob = 0
        CaptureSettings = @{
            ScrollingCaptureOptions = @{
                StartDelay = 200
                ScrollDelay = 150
                ScrollMethod = "MouseWheel"
                ScrollAmount = 2
                AutoScrollTop = $false
                AutoIgnoreBottomEdge = $true
                ShowRegion = $true
                HideWindow = $true
            }
        }
    }
} | ConvertTo-Json -Depth 10
[System.IO.File]::WriteAllText((Join-Path $profileDir "ApplicationConfig.json"), $cfg, $utf8NoBom)

$prevDpi = [TranincScrollProbeNative]::SetThreadDpiAwarenessContext([IntPtr](-4))
# Build a real scrollable WinForms test window with a sticky header and 75 uniquely styled numbered rows.
$form = New-Object System.Windows.Forms.Form
$form.Text = "TRANINC Scroll G1 Test Target"
$form.StartPosition = [System.Windows.Forms.FormStartPosition]::Manual
$form.Location = New-Object System.Drawing.Point(160, 140)
$form.Size = New-Object System.Drawing.Size(640, 460)
$form.TopMost = $false

$header = New-Object System.Windows.Forms.Label
$header.Text = "  TRANINC STICKY HEADER  |  Gate G1 Live Scrolling Capture Test"
$header.Dock = [System.Windows.Forms.DockStyle]::Top
$header.Height = 46
$header.BackColor = [System.Drawing.Color]::FromArgb(30, 50, 80)
$header.ForeColor = [System.Drawing.Color]::White
$header.Font = New-Object System.Drawing.Font("Segoe UI", 11, [System.Drawing.FontStyle]::Bold)
$header.TextAlign = [System.Drawing.ContentAlignment]::MiddleLeft

$rtb = New-Object System.Windows.Forms.RichTextBox
$rtb.Dock = [System.Windows.Forms.DockStyle]::Fill
$rtb.ReadOnly = $true
$rtb.ScrollBars = [System.Windows.Forms.RichTextBoxScrollBars]::Vertical
$rtb.Font = New-Object System.Drawing.Font("Consolas", 11)
$rtb.BackColor = [System.Drawing.Color]::FromArgb(248, 249, 252)

$sb = New-Object System.Text.StringBuilder
for ($i = 1; $i -le 75; $i++) {
    $tag = ("{0:D3}" -f $i)
    $bar = ("#" * (8 + (($i * 7) % 23)))
    [void]$sb.AppendLine("LINE $tag | TRANINC QA Scroll Stitch Verification | $bar | Token-$($i * 97)")
}
$rtb.Text = $sb.ToString()
$rtb.SelectionStart = 0
$rtb.SelectionLength = 0

$form.Controls.Add($rtb)
$form.Controls.Add($header)

$script:deactivatedDuringPick = 0
$script:pickingPhase = $false
$form.add_Deactivate({
    if ($script:pickingPhase) {
        $script:deactivatedDuringPick++
    }
})

$proc = $null
try {
    $form.Show()
    $rtb.Focus() | Out-Null
    [void][TranincScrollProbeNative]::SetForegroundWindow($form.Handle)
    [System.Windows.Forms.Application]::DoEvents()
    Start-Sleep -Milliseconds 300
    [System.Windows.Forms.Application]::DoEvents()

    $proc = Start-Process -FilePath $exe -ArgumentList @("-portable", "-nohotkeys", "-silent") -WorkingDirectory $temp -WindowStyle Hidden -PassThru
    Start-Sleep -Seconds 3
    if ($proc.HasExited) { throw "sharex.exe exited early with $($proc.ExitCode)" }

    # Ensure our target window is active right before triggering live scrolling capture.
    [void][TranincScrollProbeNative]::SetForegroundWindow($form.Handle)
    [System.Windows.Forms.Application]::DoEvents()
    Start-Sleep -Milliseconds 200
    $fgBefore = [TranincScrollProbeNative]::GetForegroundWindow()
    if ($fgBefore -ne $form.Handle) {
        Write-Warning "Target window did not own foreground before pick (fg=$fgBefore, target=$($form.Handle))"
    }

    $script:deactivatedDuringPick = 0
    $script:pickingPhase = $true
    $null = Start-Process -FilePath $exe -ArgumentList @("-portable", "-ScrollingCapture") -WorkingDirectory $temp -WindowStyle Hidden -PassThru

    # Wait up to 6s for the live picker hint window (`TranincPickerHintRs`) to appear.
    $hintHwnd = [IntPtr]::Zero
    for ($t = 0; $t -lt 60; $t++) {
        [System.Windows.Forms.Application]::DoEvents()
        $h = [TranincScrollProbeNative]::FindWindow("TranincPickerHintRs", $null)
        if ($h -ne [IntPtr]::Zero -and [TranincScrollProbeNative]::IsWindowVisible($h)) {
            $hintHwnd = $h
            break
        }
        Start-Sleep -Milliseconds 100
    }
    if ($hintHwnd -eq [IntPtr]::Zero) {
        throw "Live picker window TranincPickerHintRs did not appear."
    }

    # Pump events briefly and verify Gate G1: target window NEVER lost focus while picker is up!
    Start-Sleep -Milliseconds 300
    [System.Windows.Forms.Application]::DoEvents()
    $fgDuring = [TranincScrollProbeNative]::GetForegroundWindow()
    $script:pickingPhase = $false
    Write-Host "LivePickerVisible=True DeactivatedDuringPick=$($script:deactivatedDuringPick) ForegroundPreserved=$($fgDuring -eq $form.Handle)"
    if ($script:deactivatedDuringPick -ne 0) {
        throw "Gate G1 FAILED: target window lost focus $($script:deactivatedDuringPick) time(s) while live picker was open!"
    }

    # Click inside the scrollable RichTextBox control.
    $rect = New-Object TranincScrollProbeNative+RECT
    [void][TranincScrollProbeNative]::GetWindowRect($rtb.Handle, [ref]$rect)
    $cx = [int](($rect.Left + $rect.Right) / 2)
    $cy = [int](($rect.Top + $rect.Bottom) / 2)
    $rtbHeight = $rect.Bottom - $rect.Top
    Write-Host "Clicking scrollable control at ($cx, $cy) viewport=${rtbHeight}px"
    [TranincScrollProbeNative]::LeftClick($cx, $cy)

    # Pump WinForms events smoothly (~15ms) while sharex.exe scrolls & stitches (up to 25s).
    $savedFile = $null
    $deadline = (Get-Date).AddSeconds(25)
    while ((Get-Date) -lt $deadline) {
        [System.Windows.Forms.Application]::DoEvents()
        $found = Get-ChildItem -LiteralPath $outDir -Filter "*.png" -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($found -and $found.Length -gt 0) {
            Start-Sleep -Milliseconds 300
            [System.Windows.Forms.Application]::DoEvents()
            $savedFile = $found
            break
        }
        Start-Sleep -Milliseconds 15
    }
    $logFile = Get-ChildItem -LiteralPath (Join-Path $profileDir "Logs") -Filter "*.txt" -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if ($logFile) {
        Get-Content -LiteralPath $logFile.FullName | Select-String -Pattern "Scrolling|scroll|picker" | ForEach-Object { Write-Host "LOG: $_" }
    }
    if (-not $savedFile) {
        throw "No stitched PNG saved into $outDir within timeout."
    }

    $img = [System.Drawing.Image]::FromFile($savedFile.FullName)
    try {
        $iw = $img.Width
        $ih = $img.Height
    } finally {
        $img.Dispose()
    }
    $topLineAfter = $rtb.GetLineFromCharIndex($rtb.GetCharIndexFromPosition((New-Object System.Drawing.Point(5, 5))))
    Write-Host "TopLineAfterScroll=$topLineAfter"
    Write-Host "StitchedPNG=$($savedFile.Name) Dimensions=${iw}x${ih} ViewportHeight=${rtbHeight}"
    if ($ih -lt ($rtbHeight * 2)) {
        throw "Stitched image height ($ih) is too small compared to viewport ($rtbHeight) -- scrolling did not stitch full content."
    }

    & $exe -portable -ExitShareX
    if (-not $proc.WaitForExit(10000)) {
        $proc.Kill()
        throw "sharex.exe did not exit cleanly after scrolling capture."
    }
    Write-Host "CleanExit=True ExitCode=$($proc.ExitCode) GateG1=PASSED"
} finally {
    if ($form) { $form.Close(); $form.Dispose() }
    if ($prevDpi -ne [IntPtr]::Zero) { [void][TranincScrollProbeNative]::SetThreadDpiAwarenessContext($prevDpi) }
    if ($proc -and -not $proc.HasExited) {
        try { & $exe -portable -ExitShareX } catch {}
        if (-not $proc.WaitForExit(5000)) { try { $proc.Kill() } catch {} }
    }
    Start-Sleep -Milliseconds 300
    Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue
}
