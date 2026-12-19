<#
.SYNOPSIS
Packages a TRANINC Capture Rust portable release bundle, verifies SHA-256 hashes inside the ZIP,
and emits a TRANINC latest.json update feed alongside the archive.

.DESCRIPTION
Works on Windows PowerShell 5.1 and PowerShell 7+. Never touches personal ShareX settings.
#>
[CmdletBinding()]
param(
    [string]$Label = "P2",
    [string]$Version = "",
    [string]$OutputRoot = "",
    [string]$FeedLocation = "",
    [string]$Notes = "",
    [switch]$SkipBuild
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem

$repoRoot = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($OutputRoot)) {
    $OutputRoot = Join-Path $repoRoot "target"
}

$utf8NoBom = New-Object System.Text.UTF8Encoding($false)

function Write-Utf8File([string]$Path, [string]$Text) {
    [System.IO.File]::WriteAllText($Path, $Text, $utf8NoBom)
}

function Get-FileSha256([string]$Path) {
    return (Get-FileHash -Path $Path -Algorithm SHA256).Hash.ToUpperInvariant()
}

if (-not $SkipBuild) {
    Write-Host "== Building release binaries (--locked --release)"
    & cargo build --manifest-path (Join-Path $repoRoot "Cargo.toml") --locked --release -p sharex -p sharex-trigger -p sharex-native-messaging-host
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build --release failed with exit code $LASTEXITCODE"
    }
}

$releaseDir = Join-Path $repoRoot "target\release"
$requiredBins = @("sharex.exe", "sharex-trigger.exe", "sharex-native-messaging-host.exe")
foreach ($bin in $requiredBins) {
    $p = Join-Path $releaseDir $bin
    if (-not (Test-Path -LiteralPath $p)) {
        throw "Missing release binary: $p"
    }
}

$commit = (& git -C $repoRoot rev-parse HEAD 2>$null)
if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrWhiteSpace($commit)) {
    $commit = "unknown"
} else {
    $commit = $commit.Trim()
}
$shortCommit = if ($commit.Length -ge 9) { $commit.Substring(0, 9) } else { $commit }
$today = (Get-Date).ToString("yyyy-MM-dd")

if ([string]::IsNullOrWhiteSpace($Version)) {
    $cargoToml = Get-Content -LiteralPath (Join-Path $repoRoot "Cargo.toml") -Raw
    if ($cargoToml -match '(?m)^version\s*=\s*"([^"]+)"') {
        $Version = $Matches[1]
    } else {
        $Version = "0.2.0"
    }
}

$bundleName = "TRANINC-$Label-portable"
$bundleDir = Join-Path $OutputRoot $bundleName
$zipPath = Join-Path $OutputRoot "$bundleName.zip"

if (Test-Path -LiteralPath $bundleDir) {
    Remove-Item -LiteralPath $bundleDir -Recurse -Force
}
if (Test-Path -LiteralPath $zipPath) {
    Remove-Item -LiteralPath $zipPath -Force
}
New-Item -ItemType Directory -Path $bundleDir -Force | Out-Null

Write-Host "== Staging binaries and native SkiaSharp"
foreach ($bin in $requiredBins) {
    Copy-Item -LiteralPath (Join-Path $releaseDir $bin) -Destination (Join-Path $bundleDir $bin) -Force
}

& (Join-Path $PSScriptRoot "Stage-TranincSkia.ps1") -OutputDirectory $bundleDir
if ($LASTEXITCODE -ne 0) {
    throw "Stage-TranincSkia.ps1 failed with exit code $LASTEXITCODE"
}

Copy-Item -LiteralPath (Join-Path $PSScriptRoot "Test-TranincMixedDpi.ps1") -Destination (Join-Path $bundleDir "Test-TranincMixedDpi.ps1") -Force

Write-Utf8File (Join-Path $bundleDir "Portable") ""
Write-Utf8File (Join-Path $bundleDir "Image Editor.cmd") "@echo off`r`nstart `"`" /D `"%~dp0`" `"%~dp0sharex.exe`" -portable -ImageEditor`r`n"
Write-Utf8File (Join-Path $bundleDir "VERSION.txt") "TRANINC Capture Rust $today, version $Version ($Label), commit $commit`n"

if (-not [string]::IsNullOrWhiteSpace($FeedLocation)) {
    $feedText = @(
        "# Where this TRANINC Capture looks for updates (an https address or a shared folder path of latest.json)."
        "# Delete this file to turn the update check off."
        $FeedLocation.Trim()
    ) -join "`n"
    Write-Utf8File (Join-Path $bundleDir "UpdateFeed.txt") ($feedText + "`n")
}

$readme = @"
TRANINC Capture Rust · $Label portable build ($today, v$Version)

Open Image Editor.cmd to edit files, or sharex.exe for capture.
To avoid competing global shortcuts, exit older instances before capturing.

To dock the capture toolbar, open Output and enable:
  - "Stick this toolbar to the image editor header"
  - "Gắn thanh công cụ vào tiêu đề trình chỉnh sửa ảnh"
Close the editor to return the toolbar to its floating window.

Scrolling Capture (P2)
- Picks a window, child control, or dragged scrolling box live with thin click-through
  border overlays (never hides monitors or reloads web apps), with automatic fallback to
  the fullscreen region overlay if hooks cannot be installed.
- Press Esc or trigger the scrolling hotkey again at any time to stop and keep everything
  stitched so far.
- Robust TRANINC stitcher handles sticky headers, floating chat/action buttons, blinking
  animations/clocks, fixed sidebars, independent-scrolling panels (e.g. PDF thumbnails),
  blank PDF pages (rolling back trailing blanks), and automatic MouseWheel -> WM_VSCROLL
  -> DownArrow scroll fallbacks.
- Window-less mode (HideWindow, enabled by default) sends stitched results straight to the
  configured output (Image Editor by default) and notifies if capture ended early.

Tabbed Editor, Combine, Compare & Board Mode (P3–P5.9)
- Tabbed Image Editor: + to open files, Tab / Shift+Tab to switch, Ctrl+W / Ctrl+F4 /
  middle-click to close one tab, Save all / Discard all on window close.
- Board mode: press I, paste, or drop an image onto an open tab. Drag/resize with #D4537E
  snap guides, EN/VI label pills, and live resize readouts. Double-click a card for
  Canva-style picture crop, Shift+click or marquee for multi-select, Ctrl+G to group.
- Quick canvas expand: drag the eight #00BFFF handles (or Ctrl+drag an edge) off a board.
- Combine & Compare: live preview (180 ms), native SkiaSharp 3.119.4 captions & badges
  (keep libSkiaSharp.dll beside sharex.exe), F3/N to jump between difference regions at 100%.

Verification
Run .\Test-TranincMixedDpi.ps1 with PowerShell 7 to check mixed-DPI monitor moves.
"@
Write-Utf8File (Join-Path $bundleDir "Readme.txt") ($readme + "`n")

$huongDan = @"
TRANINC Capture (bản Rust) — Hướng dẫn nhanh
Phiên bản: $today (v$Version, gói $Label, commit $shortCommit), Windows 10/11 64-bit, không cần cài .NET.

1. CHẠY LẦN ĐẦU & DỮ LIỆU
- Giải nén cả thư mục vào nơi có quyền ghi (Desktop, D:\Tools...; tránh C:\Program Files).
- Chạy sharex.exe để mở thanh chụp nổi (nằm ở khay hệ thống), hoặc mở Image Editor.cmd để sửa ảnh.
- Thoát ShareX cũ / FastStone Capture trước khi dùng để tránh trùng phím tắt.
- Ảnh chụp mặc định lưu tại Pictures\TRANINC Capture\<ngày>\ (tên theo giờ chụp, tự tránh trùng tên).
- Upload lên mạng bị khóa cứng (kể cả gửi ảnh lên AI) để bảo vệ dữ liệu QA nội bộ.

2. PHÍM TẮT MẶC ĐỊNH (KIỂU FASTSTONE)
- Ctrl + PrintScreen hoặc Shift + PrintScreen : Chụp vùng / cửa sổ / khung đối tượng
- PrintScreen                                 : Chụp toàn màn hình
- Alt + PrintScreen                           : Chụp cửa sổ đang làm việc
- Ctrl + Alt + PrintScreen                    : Chụp cuộn trang dài

3. THANH CHỤP & CHỤP CUỘN
- Bấm nút Active window trên thanh chụp sẽ tự khôi phục cửa sổ ứng dụng bạn vừa dùng (không chụp nhầm thanh công cụ).
- Nút Output ở cuối thanh chọn đích sau khi chụp (mặc định: mở Editor + copy clipboard + lưu file).
- Chụp cuộn (Scrolling Capture): chọn cửa sổ, control con hoặc kéo khung trực tiếp trên trang mà không che màn hình hay làm trình duyệt tải lại dữ liệu. Nhấn Esc (hoặc bấm lại phím tắt chụp cuộn) để dừng bất cứ lúc nào và giữ toàn bộ phần đã ghép.

4. TRÌNH CHỈNH SỬA NHIỀU TAB, BẢNG ẢNH, GHÉP & SO SÁNH
- Tab / Shift+Tab chuyển thẻ; Ctrl+W / Ctrl+F4 / chuột giữa đóng thẻ; đóng cửa sổ có nút Lưu tất cả.
- Bảng ảnh (Board mode): nhấn I, dán ảnh hoặc kéo thả ảnh vào thẻ đang mở; đặt Trái / Dưới / Phải / Đè lên. Kéo/co giãn có đường dẫn bắt dính màu hồng (#D4537E) kèm nhãn kích thước. Nhấp đúp ảnh để cắt kiểu Canva; Shift+bấm hoặc kéo khung chọn nhiều mục; Ctrl+G để nhóm.
- Ngoài bảng ảnh: kéo 8 tay nắm xanh (#00BFFF) hoặc Ctrl+kéo cạnh để nới/thu khung nhanh.
- Ghép ảnh (Combine) & So sánh (Compare): xem trước trực tiếp, giữ libSkiaSharp.dll cạnh sharex.exe để vẽ tiêu đề/số thứ tự chuẩn TRANINC; trong Compare nhấn F3/N để nhảy tới vùng khác biệt tiếp theo ở mức 100%.

5. CẬP NHẬT BẢN MỚI
- Nếu có tệp UpdateFeed.txt cạnh sharex.exe, ứng dụng sẽ tự kiểm tra latest.json, xác minh SHA-256 và cập nhật tại chỗ mà vẫn giữ nguyên thư mục cấu hình/lịch sử ShareX\.
- Khi cập nhật thủ công: thoát ShareX từ khay hệ thống, chép đè các tệp mới và giữ nguyên thư mục ShareX\.
"@
Write-Utf8File (Join-Path $bundleDir "HUONG-DAN.txt") ($huongDan + "`n")

Write-Host "== Creating ZIP archive: $zipPath"
$files = Get-ChildItem -LiteralPath $bundleDir -File -Recurse | Sort-Object FullName
$zip = [System.IO.Compression.ZipFile]::Open($zipPath, [System.IO.Compression.ZipArchiveMode]::Create)
try {
    foreach ($f in $files) {
        $rel = $f.FullName.Substring($bundleDir.Length).TrimStart('\', '/').Replace('\', '/')
        $entryName = "$bundleName/$rel"
        [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
            $zip,
            $f.FullName,
            $entryName,
            [System.IO.Compression.CompressionLevel]::Optimal
        ) | Out-Null
    }
} finally {
    $zip.Dispose()
}

Write-Host "== Verifying ZIP entries and SHA-256 hashes"
$verified = 0
$sha256Algo = [System.Security.Cryptography.SHA256]::Create()
$readZip = [System.IO.Compression.ZipFile]::OpenRead($zipPath)
try {
    foreach ($entry in $readZip.Entries) {
        if ($entry.FullName.Contains('\')) {
            throw "Backslash found in ZIP entry: $($entry.FullName)"
        }
        if ($entry.FullName -like "$bundleName/ShareX/*") {
            throw "Personal ShareX/ folder leaked into ZIP: $($entry.FullName)"
        }
        $rel = $entry.FullName.Substring($bundleName.Length + 1).Replace('/', '\')
        $diskPath = Join-Path $bundleDir $rel
        if (-not (Test-Path -LiteralPath $diskPath)) {
            throw "Extra ZIP entry missing on disk: $($entry.FullName)"
        }
        $diskHash = Get-FileSha256 $diskPath
        $stream = $entry.Open()
        try {
            $zipHash = ([BitConverter]::ToString($sha256Algo.ComputeHash($stream))).Replace('-', '').ToUpperInvariant()
        } finally {
            $stream.Dispose()
        }
        if ($diskHash -ne $zipHash) {
            throw "SHA-256 mismatch for $($entry.FullName): disk=$diskHash zip=$zipHash"
        }
        $verified++
    }
} finally {
    $readZip.Dispose()
    $sha256Algo.Dispose()
}

if ($verified -ne $files.Count) {
    throw "Entry count mismatch: verified=$verified expected=$($files.Count)"
}

$zipSha = (Get-FileSha256 $zipPath).ToLowerInvariant()
$exeSha = Get-FileSha256 (Join-Path $bundleDir "sharex.exe")

$feedObj = [ordered]@{
    version = $Version
    file    = "$bundleName.zip"
    sha256  = $zipSha
    commit  = $commit
    date    = $today
    notes   = $Notes
}
$feedPath = Join-Path $OutputRoot "$bundleName.latest.json"
Write-Utf8File $feedPath (($feedObj | ConvertTo-Json -Depth 4) + "`n")

$zipSizeMb = [Math]::Round(((Get-Item -LiteralPath $zipPath).Length / 1MB), 1)
Write-Host ""
Write-Host "Bundle:  $bundleDir ($verified/$($files.Count) files verified)"
Write-Host "ZIP:     $zipPath ($zipSizeMb MB, sha256=$zipSha)"
Write-Host "Feed:    $feedPath"
Write-Host "sharex:  SHA-256 $exeSha"
