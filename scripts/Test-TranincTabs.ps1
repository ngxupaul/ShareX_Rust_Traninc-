# Run with PowerShell 7 on Windows after building sharex in release mode.
# Only this isolated portable copy gets test files or keyboard messages.
param(
    [ValidateRange(1,10)][int]$Count = 5,
    [ValidateRange(1,10)][int]$Cycles = 1,
    [ValidateSet('Flat','Noise')][string]$Content = 'Flat',
    [switch]$KeepHidden,
    [switch]$Annotate
)
$ErrorActionPreference = 'Stop'
if ($Annotate -and $KeepHidden) { throw 'Annotation checks need a visible test editor.' }
$exe = Join-Path $PSScriptRoot '..\target\release\sharex.exe'
$folder = Join-Path $env:TEMP ("TranincTabs-" + [guid]::NewGuid())
$profileDir = New-Item -ItemType Directory -Path "$folder\ShareX"
Copy-Item -LiteralPath $exe -Destination $folder
'{"ShowStartScreen":false,"AutoCheckUpdate":false,"ShowIconPackPrompt":false,"ActionsToolbarRunAtStartup":false,"SilentRun":true}' |
    Set-Content "$profileDir\ApplicationConfig.json"
Add-Type -AssemblyName System.Drawing
if (!('TranincTestWindow' -as [type])) {
Add-Type @'
using System;
using System.Text;
using System.Runtime.InteropServices;
using System.Collections.Generic;
public class TranincTestWindow {
    delegate bool Callback(IntPtr hwnd,IntPtr param);
    [DllImport("user32")] static extern bool EnumWindows(Callback fn,IntPtr p);
    [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr h,out uint id);
    [DllImport("user32",CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h,StringBuilder s,int n);
    [DllImport("user32")] static extern bool PostMessage(IntPtr h,uint msg,IntPtr key,IntPtr param);
    [DllImport("user32")] static extern bool ShowWindowAsync(IntPtr h,int cmd);
    [DllImport("user32")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32")] static extern bool GetClientRect(IntPtr h, out Rect rect);
    [DllImport("user32")] static extern uint GetDpiForWindow(IntPtr h);
    [DllImport("user32")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    struct Rect { public int left,top,width,height; }
    static IntPtr editor;
    static void Send(uint pid,uint message,int flags=0,int x=0,int y=0) {
        uint owner;
        GetWindowThreadProcessId(editor,out owner);
        if (owner!=pid || !PostMessage(editor,message,(IntPtr)flags,(IntPtr)((y<<16)+x)))
            throw new Exception("Test editor no longer available.");
        System.Threading.Thread.Sleep(110);
    }
    public static void MarkOrSave(uint pid,bool save) {
        var previous=SetThreadDpiAwarenessContext((IntPtr)(-4));
        try {
            double dpi=GetDpiForWindow(editor)/96.0;
            Rect r;
            if (!GetClientRect(editor,out r) || r.width < 760*dpi || r.height < 430*dpi)
                throw new Exception("The editor is too small for this test.");
            // A rectangle near the middle, or the rightmost button on the close prompt.
            int x=r.width/2+(int)((save?305:-90)*dpi), y=r.height/2+(int)((save?17:-50)*dpi);
            if (save) { Send(pid,16); System.Threading.Thread.Sleep(850); }
            Send(pid,512,0,x,y);
            Send(pid,513,1,x,y);
            if (!save) {
                Send(pid,512,1,x+35,y+20);
                x+=175; y+=97;
                Send(pid,512,1,x,y);
            }
            Send(pid,514,0,x,y);
            System.Threading.Thread.Sleep(300);
        } finally { SetThreadDpiAwarenessContext(previous); }
    }
    public static bool Visible;
    public static string[] Editors(uint pid,bool next) {
        var titles=new List<string>();
        EnumWindows((h,p)=>{
            uint id;
            GetWindowThreadProcessId(h,out id);
            if(id!=pid) return true;
            var title=new StringBuilder(512);
            GetWindowText(h,title,512);
            if(!title.ToString().StartsWith("ShareX - Image Editor - "))return true;
            editor=h;
            titles.Add(title.ToString());
            Visible=IsWindowVisible(h);
            if(!next && !Visible) ShowWindowAsync(h,4);
            if(next){
                PostMessage(h,256,(IntPtr)9,(IntPtr)1);
                PostMessage(h,257,(IntPtr)9,(IntPtr)1);
            }
            return true;
        },IntPtr.Zero);
        return titles.ToArray();
    }
}
'@
}
$launch = @('-portable','-nohotkeys','-silent')
"Testing $Count image(s) with $Content content, hidden = $KeepHidden, annotated = $Annotate"
function Get-TabImageHash([string]$Path) {
    $bmp = [Drawing.Bitmap]::FromFile($Path)
    try {
        if($bmp.Width -ne 1920 -or $bmp.Height -ne 1080) { throw "Unexpected dimensions in $Path" }
        $region = [Drawing.Rectangle]::new(0,0,1920,1080)
        $locked = $bmp.LockBits($region,[Drawing.Imaging.ImageLockMode]::ReadOnly,[Drawing.Imaging.PixelFormat]::Format32bppArgb)
        try {
            $pixels = [byte[]]::new(1920 * 1080 * 4)
            [Runtime.InteropServices.Marshal]::Copy($locked.Scan0,$pixels,0,$pixels.Length)
            $sha = [Security.Cryptography.SHA256]::Create()
            try {
                ([BitConverter]::ToString($sha.ComputeHash($pixels))).Replace('-','')
            } finally { $sha.Dispose() }
        } finally { $bmp.UnlockBits($locked) }
    } finally { $bmp.Dispose() }
}
$original = @{}
foreach ($n in 1..$Count) {
    $bitmap = if ($Content -eq 'Noise') {
        [Drawing.Bitmap]::new(1920,1080,[Drawing.Imaging.PixelFormat]::Format24bppRgb)
    } else {
        [Drawing.Bitmap]::new(1920,1080)
    }
    try {
        if ($Content -eq 'Noise') {
            # Exercise the case where an inactive screenshot cannot benefit from LZ4.
            $region = [Drawing.Rectangle]::new(0,0,1920,1080)
            $locked = $bitmap.LockBits($region,[Drawing.Imaging.ImageLockMode]::WriteOnly,$bitmap.PixelFormat)
            try {
                $bytes = [byte[]]::new(1920 * 3)
                $random = [Random]::new($n)
                for ($row = 0; $row -lt 1080; $row++) {
                    $random.NextBytes($bytes)
                    $destination = [IntPtr]::Add($locked.Scan0,($row * $locked.Stride))
                    [Runtime.InteropServices.Marshal]::Copy($bytes,0,$destination,$bytes.Length)
                }
            } finally { $bitmap.UnlockBits($locked) }
        } else {
            $graphics = [Drawing.Graphics]::FromImage($bitmap)
            try {
                $graphics.Clear([Drawing.Color]::FromArgb(24,35,49))
                $graphics.FillRectangle([Drawing.Brushes]::SteelBlue,50*$n,160,320,460)
            } finally { $graphics.Dispose() }
        }
        $bitmap.Save("$folder\sample$n.png",[Drawing.Imaging.ImageFormat]::Png)
    } finally {
        $bitmap.Dispose()
    }
    $launch += @('-ImageEditor',"sample$n.png")
    if ($Annotate) { $original[$n] = Get-TabImageHash "$folder\sample$n.png" }
}
$proc = Start-Process -FilePath "$folder\sharex.exe" -WorkingDirectory $folder -ArgumentList $launch -PassThru -WindowStyle Hidden
try {
    Start-Sleep 6
    $proc.Refresh()
    if($proc.HasExited){throw "Exit code $($proc.ExitCode), logs in $folder"}
    $folder = Split-Path $proc.Path
    # Windows may queue graphics work for a window that never presents.
    # Show only the test editor without taking focus for the normal interactive measurement.
    if(!$KeepHidden) {
        for($n=0; $n -lt 30; $n++) {
            $titles = [TranincTestWindow]::Editors($proc.Id,$false)
            if($titles.Length -eq 1 -and [TranincTestWindow]::Visible){break}
            Start-Sleep -Milliseconds 300
        }
        if($titles.Length -ne 1 -or ![TranincTestWindow]::Visible){throw 'Test editor did not become visible'}
        Start-Sleep -Milliseconds 1500
        if ($Annotate) {
            foreach($n in 1..$Count) {
                [TranincTestWindow]::MarkOrSave($proc.Id,$false)
                [void][TranincTestWindow]::Editors($proc.Id,$true)
                Start-Sleep -Milliseconds 550
            }
        }
        $proc.Refresh()
    }
    "Before cycling tabs, working set {0:N1} MiB, private bytes {1:N1} MiB" -f ($proc.WorkingSet64/1MB),($proc.PrivateMemorySize64/1MB)
    foreach ($cycle in 1..$Cycles) {
        $seen = foreach ($i in 1..$Count) {
            $titles = [TranincTestWindow]::Editors($proc.Id,$true)
            if($titles.Length -ne 1){throw "Expected one editor window, got $($titles.Length)"}
            $titles[0]
            Start-Sleep -Milliseconds 550
        }
        $proc.Refresh()
        if($cycle -eq 1){$seen}
        "$Count image(s), cycle $cycle, working set {0:N1} MiB, private bytes {1:N1} MiB" -f ($proc.WorkingSet64/1MB),($proc.PrivateMemorySize64/1MB)
        if(@($seen | Sort-Object -Unique).Count -ne $Count){throw 'Tab did not cycle through all images'}
    }
    if ($Annotate) {
        [TranincTestWindow]::MarkOrSave($proc.Id,$true)
        for ($n=0; $n -lt 80; $n++) {
            Start-Sleep -Milliseconds 250
            if (![TranincTestWindow]::Editors($proc.Id,$false).Length) { break }
        }
        if ($n -eq 80) { throw 'Save all did not close the test editor.' }
        foreach ($n in 1..$Count) {
            if ($original[$n] -eq (Get-TabImageHash "$folder\sample$n.png")) { throw "Missing annotation in sample$n.png" }
        }
        "Verified changed RGBA pixels and original dimensions for $Count saved image(s)."
    }
} finally {
    if(!$proc.HasExited) {
        Start-Process -FilePath "$folder\sharex.exe" -WorkingDirectory $folder -ArgumentList '-portable','-ExitShareX' -WindowStyle Hidden
        if(!$proc.WaitForExit(12000)){Write-Warning "Test app still running with PID $($proc.Id)"}
    }
    "Logs in $folder\ShareX\Logs"
    if($proc.HasExited -and (Get-FileHash "$folder\sharex.exe").Hash -eq (Get-FileHash $exe).Hash) {
        Remove-Item -LiteralPath "$folder\sharex.exe"
    }
}
