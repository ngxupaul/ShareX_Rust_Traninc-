# Stage the pinned SkiaSharp native renderer and its redistribution notices.
# Pass the folder containing sharex.exe or the Rust reference test executable.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$OutputDirectory,
    [ValidateSet('x64','arm64','x86')][string]$Architecture = [System.Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture.ToString().ToLowerInvariant(),
    [string]$PackagePath
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$folder = (Resolve-Path -LiteralPath $OutputDirectory).ProviderPath
$version = '3.119.4'
$packageHash = '5A5698B1B4E1FDC9FFE9868DF6874DB5FA69F21A4DE76BA71A01A542E9B43391'
if (!$PackagePath) {
    $cache = New-Item -ItemType Directory -Force -Path (Join-Path $PSScriptRoot '..\target\traninc-native')
    $PackagePath = Join-Path $cache.FullName "skiasharp.nativeassets.win32.$version.nupkg"
    if (!(Test-Path -LiteralPath $PackagePath)) {
        $download = "$PackagePath.$([guid]::NewGuid()).download"
        $url = "https://api.nuget.org/v3-flatcontainer/skiasharp.nativeassets.win32/$version/skiasharp.nativeassets.win32.$version.nupkg"
        try {
            Invoke-WebRequest -Uri $url -OutFile $download
            if ((Get-FileHash -LiteralPath $download).Hash -ne $packageHash) {
                throw "Unexpected SkiaSharp package hash."
            }
            Move-Item -LiteralPath $download -Destination $PackagePath
        } finally {
            if (Test-Path -LiteralPath $download) { Remove-Item -LiteralPath $download }
        }
    }
}
$package = (Resolve-Path -LiteralPath $PackagePath).ProviderPath
if ((Get-FileHash -LiteralPath $package).Hash -ne $packageHash) {
    throw "Unexpected SkiaSharp package hash. Expected the NuGet package for version $version."
}
$archive = [System.IO.Compression.ZipFile]::OpenRead($package)
try {
    $files = [ordered]@{
        'SkiaSharp-LICENSE.txt' = 'LICENSE.txt'
        'SkiaSharp-THIRD-PARTY-NOTICES.txt' = 'THIRD-PARTY-NOTICES.txt'
        'libSkiaSharp.dll' = "runtimes/win-$Architecture/native/libSkiaSharp.dll"
    }
    foreach ($name in $files.Keys) {
        $entry = $archive.GetEntry($files[$name])
        if (!$entry) { throw "Missing $($files[$name]) in the SkiaSharp package." }
        $target = Join-Path $folder $name
        [System.IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $target, $true)
        Get-FileHash -LiteralPath $target
    }
} finally { $archive.Dispose() }

