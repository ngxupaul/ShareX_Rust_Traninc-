# Run in PowerShell 7 on Windows. The probe uses synthetic local PNGs.
# Requires a second monitor at a different scaling setting for mixed-DPI coverage.
[CmdletBinding()]
param(
    [string]$Executable,
    [switch]$AllowSingleDpi,
    [switch]$InventoryOnly,
    [switch]$StartOnHigherDpi,
    [switch]$CSharpReference
)
$ErrorActionPreference = 'Stop'
if ($CSharpReference -and !$Executable -and !$InventoryOnly) {
    throw 'Pass the built C# ShareX executable with -Executable.'
}
if (!$Executable) {
    $portableExe = Join-Path $PSScriptRoot 'sharex.exe'
    $Executable = if (Test-Path -LiteralPath $portableExe) { $portableExe } else {
        Join-Path $PSScriptRoot '..\target\release\sharex.exe'
    }
}
Add-Type -AssemblyName System.Drawing
if (!('TranincDpiProbe' -as [type])) {
$references = @([Drawing.Bitmap].Assembly.Location)
if ($PSVersionTable.PSVersion.Major -ge 7) {
    $references += @(Get-ChildItem "$PSHOME\ref\*.dll" -ErrorAction SilentlyContinue | Select-Object -ExpandProperty FullName)
    $references += @(Get-ChildItem "$PSHOME\System.Private.Windows.*.dll" -ErrorAction SilentlyContinue | Select-Object -ExpandProperty FullName)
}
Add-Type -ReferencedAssemblies $references @'
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Text;

public static class TranincDpiProbe {
    [StructLayout(LayoutKind.Sequential)]
    public struct Rect {
        public int Left, Top, Right, Bottom;
        public int Width { get { return Right - Left; } }
        public int Height { get { return Bottom - Top; } }
        public override string ToString() { return string.Format("({0}, {1}) {2}x{3}", Left, Top, Width, Height); }
    }
    [StructLayout(LayoutKind.Sequential)]
    struct MonitorInfo { public uint Size; public Rect Frame, Work; public uint Flags; }

    public sealed class Screen {
        public IntPtr Monitor;
        public Rect Work;
        public uint Dpi;
        public override string ToString() { return string.Format("{0} at {1} DPI", Work, Dpi); }
    }

    delegate bool MonitorCallback(IntPtr monitor, IntPtr dc, IntPtr rect, IntPtr param);
    delegate bool WindowCallback(IntPtr hwnd, IntPtr param);
    [DllImport("user32")] static extern bool EnumDisplayMonitors(IntPtr dc, IntPtr rect, MonitorCallback callback, IntPtr param);
    [DllImport("user32", CharSet=CharSet.Unicode)] static extern bool GetMonitorInfo(IntPtr monitor, ref MonitorInfo info);
    [DllImport("user32", CharSet=CharSet.Unicode)] static extern IntPtr CreateWindowEx(
        uint exStyle, string wndClass, string title, uint style, int x, int y, int w, int h,
        IntPtr parent, IntPtr menu, IntPtr instance, IntPtr param);
    [DllImport("user32")] static extern bool DestroyWindow(IntPtr hwnd);
    [DllImport("user32")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32")] public static extern IntPtr MonitorFromWindow(IntPtr hwnd, uint flags);
    [DllImport("user32")] public static extern uint GetDpiForWindow(IntPtr hwnd);
    [DllImport("user32")] public static extern bool IsZoomed(IntPtr hwnd);
    [DllImport("user32")] public static extern bool IsIconic(IntPtr hwnd);
    [DllImport("user32")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32")] static extern bool EnumWindows(WindowCallback callback, IntPtr param);
    [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr hwnd, StringBuilder text, int capacity);
    [DllImport("user32")] static extern bool GetWindowRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32")] static extern bool GetClientRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32")] static extern bool SetWindowPos(IntPtr hwnd, IntPtr insertAfter, int x, int y, int w, int h, uint flags);
    [DllImport("user32")] static extern bool ShowWindowAsync(IntPtr hwnd, int command);
    [DllImport("user32")] static extern bool PrintWindow(IntPtr hwnd, IntPtr dc, uint flags);
    [DllImport("user32")] static extern bool PostMessage(IntPtr hwnd, uint message, IntPtr wparam, IntPtr lparam);

    public static Screen[] Screens() {
        var screens = new List<Screen>();
        EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, (monitor, dc, rect, p) => {
            var info = new MonitorInfo { Size=(uint)Marshal.SizeOf(typeof(MonitorInfo)) };
            if (!GetMonitorInfo(monitor, ref info)) return true;
            // Measure each monitor using a real, hidden per-monitor-aware HWND.
            var sample = CreateWindowEx(0, "STATIC", "", 0x80000000,
                info.Work.Left+16, info.Work.Top+16, 80, 80,
                IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
            if (sample == IntPtr.Zero) return true;
            try {
                if (MonitorFromWindow(sample, 2)==monitor)
                    screens.Add(new Screen { Monitor=monitor, Work=info.Work, Dpi=GetDpiForWindow(sample) });
            } finally { DestroyWindow(sample); }
            return true;
        }, IntPtr.Zero);
        return screens.ToArray();
    }

    public static IntPtr Find(uint pid, string titleFragment) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((hwnd,p) => {
            uint owner;
            GetWindowThreadProcessId(hwnd, out owner);
            if (owner != pid) return true;
            var text = new StringBuilder(512);
            GetWindowText(hwnd, text, text.Capacity);
            if (text.ToString().IndexOf(titleFragment, StringComparison.OrdinalIgnoreCase)<0) return true;
            found=hwnd;
            return false;
        }, IntPtr.Zero);
        return found;
    }

    static void CheckOwner(uint pid, IntPtr hwnd) {
        uint owner;
        GetWindowThreadProcessId(hwnd, out owner);
        if (owner != pid) throw new InvalidOperationException("The isolated test window closed.");
    }
    public static Rect Bounds(IntPtr hwnd) {
        Rect rect;
        if (!GetWindowRect(hwnd,out rect)) throw new InvalidOperationException("The test window has no bounds.");
        return rect;
    }
    public static void Move(uint pid, IntPtr hwnd, int x, int y) {
        CheckOwner(pid, hwnd);
        if (!SetWindowPos(hwnd, IntPtr.Zero, x, y, 0, 0, 0x15))
            throw new InvalidOperationException("Could not move a test window.");
    }
    public static void Show(uint pid, IntPtr hwnd, int command) {
        CheckOwner(pid,hwnd);
        ShowWindowAsync(hwnd,command);
    }
    public static void ShowIfHidden(uint pid, IntPtr hwnd) {
        CheckOwner(pid,hwnd);
        if (!IsWindowVisible(hwnd)) ShowWindowAsync(hwnd, 4);
    }
    public static void NextTab(uint pid, IntPtr hwnd) {
        CheckOwner(pid,hwnd);
        PostMessage(hwnd, 256, (IntPtr)9, (IntPtr)1);
        PostMessage(hwnd, 257, (IntPtr)9, (IntPtr)1);
    }

    public static Rect ScanChart(uint pid, IntPtr hwnd, int rgb, string screenshot) {
        CheckOwner(pid,hwnd);
        Rect client;
        if (!GetClientRect(hwnd,out client) || client.Width<1 || client.Height<1)
            throw new InvalidOperationException("The test client area is unavailable.");
        using (var bmp = new Bitmap(client.Width,client.Height,PixelFormat.Format32bppArgb)) {
            using (var g = Graphics.FromImage(bmp)) {
                IntPtr dc=g.GetHdc();
                try {
                    if (!PrintWindow(hwnd,dc,3)) throw new InvalidOperationException("PrintWindow failed for the test editor.");
                } finally { g.ReleaseHdc(dc); }
            }
            bmp.Save(screenshot,ImageFormat.Png);
            var pixels=bmp.LockBits(new Rectangle(0,0,client.Width,client.Height),ImageLockMode.ReadOnly,PixelFormat.Format32bppArgb);
            try {
                var seen = new Rect { Left=client.Width, Top=client.Height };
                var row = new int[client.Width];
                // Ignore the tab strip, whose thumbnail has the same color.
                int canvasTop = (int)Math.Ceiling(52 * (GetDpiForWindow(hwnd) / 96.0));
                for (int y=canvasTop; y<client.Height; y++) {
                    Marshal.Copy(IntPtr.Add(pixels.Scan0,y*pixels.Stride),row,0,row.Length);
                    for (int x=0; x<row.Length; x++) {
                        if ((row[x]&0xffffff)!=rgb) continue;
                        seen.Left=Math.Min(seen.Left,x);
                        seen.Top=Math.Min(seen.Top,y);
                        seen.Right=Math.Max(seen.Right,x+1);
                        seen.Bottom=Math.Max(seen.Bottom,y+1);
                    }
                }
                return seen;
            } finally { bmp.UnlockBits(pixels); }
        }
    }
}
'@
}
$previous = [TranincDpiProbe]::SetThreadDpiAwarenessContext([IntPtr](-4))
if ($previous -eq [IntPtr]::Zero) { throw 'Could not enter per-monitor v2 DPI awareness.' }
$proc = $null
try {
    $screens = @([TranincDpiProbe]::Screens() | Where-Object Dpi -GT 0 | Sort-Object Dpi)
    if (!$screens.Count) { throw 'No active Windows monitors with measurable DPI.' }
    $screens | ForEach-Object { "Monitor $($_.ToString())" }
    if ($InventoryOnly) { return }
    $startScreen = if ($StartOnHigherDpi) { $screens[-1] } else { $screens[0] }
    $otherScreen = if ($StartOnHigherDpi) { $screens[0] } else { $screens[-1] }
    $mixed = $startScreen.Dpi -ne $otherScreen.Dpi
    if (!$mixed -and !$AllowSingleDpi) {
        throw 'No two active monitors have different DPI. Use -AllowSingleDpi for a same-monitor check.'
    }
    if (!$mixed) {
        'Single-DPI mode. The cross-monitor assertions will be skipped.'
        $otherScreen = $startScreen
    }
    if (!$startScreen.Work.Width -or !$otherScreen.Work.Width) { throw 'Invalid monitor work area.' }
    $sourceExe=(Resolve-Path -LiteralPath $Executable).ProviderPath
    $sourceDirectory=Split-Path $sourceExe
    if ($CSharpReference -and !(Test-Path -LiteralPath (Join-Path $sourceDirectory 'ShareX.dll'))) {
        throw 'The reference directory must contain the built ShareX.dll and its dependencies.'
    }
    $temp=New-Item -ItemType Directory -Path (Join-Path $env:TEMP ("TranincDpi-" + [guid]::NewGuid()))
    $profile=New-Item -ItemType Directory -Path (Join-Path $temp.FullName 'ShareX')
    $exe=Join-Path $temp.FullName ([IO.Path]::GetFileName($sourceExe))
    if ($CSharpReference) {
        # The managed executable needs the companion assemblies and runtimes.
        Get-ChildItem -LiteralPath $sourceDirectory | ForEach-Object {
            Copy-Item -LiteralPath $_.FullName -Destination $temp.FullName -Recurse
        }
    } else {
        Copy-Item -LiteralPath $sourceExe -Destination $exe
        $skia=Join-Path $sourceDirectory 'libSkiaSharp.dll'
        if (Test-Path -LiteralPath $skia) { Copy-Item -LiteralPath $skia -Destination $temp.FullName }
    }
    $openChart = if ($CSharpReference) { '-ImageEditor' } else { '-FileUpload' }
    @{
        Language='English'; ShowStartScreen=$false; AutoCheckUpdate=$false; ShowIconPackPrompt=$false
        ActionsToolbarRunAtStartup=$true; ActionsToolbarStickToEditor=$false; SilentRun=$true
        DisableUpload=$CSharpReference.IsPresent
        DefaultTaskSettings=@{
            AfterCaptureJob='AnnotateImage'; AfterUploadJob=0
            AdvancedSettings=@{ProcessImagesDuringFileUpload=$true}
            ToolsSettings=@{ImageEditorOptions=@{RememberWindowState=$true;IsWindowMaximized=$false
                WindowWidth=850;WindowHeight=570;ZoomToFitOnOpen=$false;AutoSizeWindow=$false}}
        }
    } | ConvertTo-Json -Depth 8 | Set-Content (Join-Path $profile.FullName 'ApplicationConfig.json')
    $colors = @(0xa717c3,0x17b383,0xc76a31)
    $widths = @(431,443,457)
    $heights = @(203,207,211)
    for ($i=0;$i -lt $colors.Length;$i++) {
        $bmp=[Drawing.Bitmap]::new($widths[$i],$heights[$i])
        $g=[Drawing.Graphics]::FromImage($bmp)
        try {
            $g.Clear([Drawing.Color]::FromArgb([int]($colors[$i] -bor 0xff000000)))
            $bmp.Save((Join-Path $temp.FullName "chart$i.png"),[Drawing.Imaging.ImageFormat]::Png)
        } finally { $g.Dispose(); $bmp.Dispose() }
    }
    function Start-ProbeCommand([string[]]$Arguments) {
        $flags=@('-portable')
        if (!$proc) { $flags += @('-nohotkeys','-silent') }
        Start-Process -FilePath $exe -ArgumentList ($flags + $Arguments) -WorkingDirectory $temp.FullName -WindowStyle Hidden -PassThru
    }
    function Wait-ProbeWindow([string]$TitleFragment) {
        for ($attempt=0;$attempt -lt 80;$attempt++) {
            if ($proc.HasExited) { throw "The isolated editor exited with status $($proc.ExitCode)." }
            $handle=[TranincDpiProbe]::Find($proc.Id,$TitleFragment)
            if ($handle -ne [IntPtr]::Zero) {
                [TranincDpiProbe]::ShowIfHidden($proc.Id,$handle)
                return $handle
            }
            Start-Sleep -Milliseconds 250
        }
        throw "No visible test window for '$TitleFragment'."
    }
    function Confirm-ProbeMonitor([IntPtr]$Handle,$Screen) {
        for ($attempt=0;$attempt -lt 30;$attempt++) {
            $dpi=[TranincDpiProbe]::GetDpiForWindow($Handle)
            $display=[TranincDpiProbe]::MonitorFromWindow($Handle,2)
            if ($display -eq $Screen.Monitor -and $dpi -eq $Screen.Dpi) { return }
            Start-Sleep -Milliseconds 200
        }
        throw "Expected $Screen, got DPI $dpi at $([TranincDpiProbe]::Bounds($Handle))."
    }
    function Confirm-ProbePixels([IntPtr]$Handle,[int]$Index,[string]$Label) {
        $sampleFile=Join-Path $temp.FullName "$Label.png"
        $rect=[TranincDpiProbe]::ScanChart($proc.Id,$Handle,$colors[$Index],$sampleFile)
        if ($rect.Width -ne $widths[$Index] -or $rect.Height -ne $heights[$Index]) {
            throw "Expected a $($widths[$Index])x$($heights[$Index]) chart in $Label; found $($rect.Width)x$($rect.Height)."
        }
        "$Label $($rect.Width)x$($rect.Height) physical pixels at $([TranincDpiProbe]::GetDpiForWindow($Handle)) DPI"
    }

    $proc=Start-ProbeCommand @()
    $bar=Wait-ProbeWindow 'ShareX - Actions toolbar'
    [TranincDpiProbe]::Move($proc.Id,$bar,$startScreen.Work.Left+30,$startScreen.Work.Top+35)
    Confirm-ProbeMonitor $bar $startScreen
    $sender=Start-ProbeCommand @($openChart,'chart0.png')
    $editor=Wait-ProbeWindow "$($widths[0])x$($heights[0])"
    Confirm-ProbeMonitor $editor $startScreen
    Start-Sleep -Milliseconds 800
    Confirm-ProbePixels $editor 0 'first'
    if ([TranincDpiProbe]::IsZoomed($editor)) { throw 'Expected a normal editor window.' }
    if (!$mixed) {
        [TranincDpiProbe]::Move($proc.Id,$editor,$startScreen.Work.Left+53,$startScreen.Work.Top+91)
        Start-Sleep -Milliseconds 600
    }
    $before=[TranincDpiProbe]::Bounds($editor)
    [TranincDpiProbe]::Move($proc.Id,$bar,$otherScreen.Work.Left+30,$otherScreen.Work.Top+35)
    Confirm-ProbeMonitor $bar $otherScreen
    $sender=Start-ProbeCommand @($openChart,'chart1.png')
    $reused=Wait-ProbeWindow "$($widths[1])x$($heights[1])"
    if ($reused -ne $editor) { throw 'The new task created another editor window.' }
    Confirm-ProbeMonitor $editor $otherScreen
    Start-Sleep -Milliseconds 800
    $after=[TranincDpiProbe]::Bounds($editor)
    if (!$mixed -and "$before" -ne "$after") { throw "The same-monitor capture moved the editor from $before to $after." }
    if ($mixed) {
        $expectedWidth=[Math]::Min($otherScreen.Work.Width,$before.Width*$otherScreen.Dpi/$startScreen.Dpi)
        $expectedHeight=[Math]::Min($otherScreen.Work.Height,$before.Height*$otherScreen.Dpi/$startScreen.Dpi)
        if ([Math]::Abs($after.Width-$expectedWidth) -gt 12 -or [Math]::Abs($after.Height-$expectedHeight) -gt 12) {
            throw "The restored frame did not keep its scaled size. Before $before, after $after."
        }
        $offsetX = (($after.Left+$after.Right)-($otherScreen.Work.Left+$otherScreen.Work.Right))/2
        $offsetY = (($after.Top+$after.Bottom)-($otherScreen.Work.Top+$otherScreen.Work.Bottom))/2
        # C# centers using client dimensions. Its decorated frame can be offset.
        if (!$CSharpReference -and ([Math]::Abs($offsetX) -gt 10 -or [Math]::Abs($offsetY) -gt 10)) {
            throw "The restored editor is not centered in the toolbar monitor's work area. Frame $after."
        }
        "Moved the original editor from $before to $after. Frame center offset ($offsetX, $offsetY) physical pixels."
    }
    Confirm-ProbePixels $editor 1 'second'
    [TranincDpiProbe]::NextTab($proc.Id,$editor)
    $revisited=Wait-ProbeWindow "$($widths[0])x$($heights[0])"
    if ($revisited -ne $editor) { throw 'The first tab did not return to the original window.' }
    Start-Sleep -Milliseconds 500
    Confirm-ProbePixels $editor 0 'first-after-tab-switch'

    [TranincDpiProbe]::Show($proc.Id,$editor,3)
    Start-Sleep -Milliseconds 700
    if (![TranincDpiProbe]::IsZoomed($editor)) { throw 'Could not maximize test editor.' }
    [TranincDpiProbe]::Move($proc.Id,$bar,$startScreen.Work.Left+30,$startScreen.Work.Top+35)
    Confirm-ProbeMonitor $bar $startScreen
    $sender=Start-ProbeCommand @($openChart,'chart2.png')
    $reused=Wait-ProbeWindow "$($widths[2])x$($heights[2])"
    if ($reused -ne $editor) { throw 'The maximized editor was replaced.' }
    Confirm-ProbeMonitor $editor $startScreen
    if (![TranincDpiProbe]::IsZoomed($editor)) { throw 'The reused editor lost its maximized state.' }
    Start-Sleep -Milliseconds 600
    Confirm-ProbePixels $editor 2 'maximized'

    [TranincDpiProbe]::Show($proc.Id,$editor,6)
    Start-Sleep -Milliseconds 700
    if (![TranincDpiProbe]::IsIconic($editor)) { throw 'Could not minimize the test editor.' }
    $sender=Start-ProbeCommand @($openChart,'chart1.png')
    $reused=Wait-ProbeWindow "$($widths[1])x$($heights[1])"
    if ($reused -ne $editor) { throw 'The minimized editor was replaced.' }
    for ($attempt=0;$attempt -lt 24 -and [TranincDpiProbe]::IsIconic($editor);$attempt++) {
        Start-Sleep -Milliseconds 250
    }
    if ([TranincDpiProbe]::IsIconic($editor) -or ![TranincDpiProbe]::IsZoomed($editor)) {
        throw 'The minimized editor did not restore to maximized.'
    }
    Confirm-ProbeMonitor $editor $startScreen
    Start-Sleep -Milliseconds 600
    Confirm-ProbePixels $editor 1 'restored-from-minimized'

    [TranincDpiProbe]::Move($proc.Id,$bar,$otherScreen.Work.Left+30,$otherScreen.Work.Top+35)
    Confirm-ProbeMonitor $bar $otherScreen
    [TranincDpiProbe]::Show($proc.Id,$bar,0)
    Start-Sleep -Milliseconds 600
    $sender=Start-ProbeCommand @($openChart,'chart2.png')
    $reused=Wait-ProbeWindow "$($widths[2])x$($heights[2])"
    if ($reused -ne $editor) { throw 'The hidden-toolbar test did not reuse the editor.' }
    Confirm-ProbeMonitor $editor $startScreen
    Start-Sleep -Milliseconds 600
    Confirm-ProbePixels $editor 2 'hidden-toolbar'
    "Passed on $($startScreen.Dpi) and $($otherScreen.Dpi) DPI. Mixed DPI checked = $mixed."
} finally {
    if ($proc -and !$proc.HasExited) {
        $sender=Start-ProbeCommand @('-ExitShareX')
        if (!$proc.WaitForExit(8000) -and $proc.Path -eq $exe) {
            Stop-Process -Id $proc.Id
            [void]$proc.WaitForExit(5000)
        }
    }
    if ($temp) { "Logs and synthetic screenshots in $($temp.FullName)" }
    if ($proc -and $proc.HasExited -and (Test-Path -LiteralPath $exe)) {
        Remove-Item -LiteralPath $exe
    }
    [void][TranincDpiProbe]::SetThreadDpiAwarenessContext($previous)
}

