[CmdletBinding()]
param([switch]$SelfTest, [switch]$ListInputs)

$ErrorActionPreference = 'Stop'
$framework = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319'
$compiler = Join-Path $framework 'csc.exe'
$references = @(
    'System.Core.dll',
    'System.Drawing.dll',
    'System.IO.Compression.dll',
    'System.Windows.Forms.dll',
    'System.Web.Extensions.dll',
    'System.Xaml.dll',
    'WPF\WindowsBase.dll',
    'WPF\PresentationCore.dll'
)
$arguments = @('/nologo', '/target:winexe', '/platform:x64', '/langversion:5', '/optimize+', '/define:TRACE', '/codepage:65001',
    '/win32manifest:app.manifest', '/win32icon:AppIcon.ico', '/resource:AppIcon.ico,StarbondMap.AppIcon.ico', '/out:StarbondMap.exe')
$arguments += $references | ForEach-Object { '/reference:' + (Join-Path $framework $_) }
$sources = @('Program.cs', 'GameWindow.cs', 'Tracking.cs', 'Data.cs', 'ChipoCatalog.cs', 'ScannerProgress.cs',
    'ScreenText.cs', 'CatalogScanLayout.cs', 'CatalogScanRail.cs', 'MapControls.cs', 'MainWindow.cs',
    'MapTools.cs', 'LiveChipoRewards.cs', 'EncounterPane.cs', 'InformationPane.cs', 'RuntimeSetup.cs',
    'CatalogProgressRegression.cs', 'TileRetryRegression.cs', 'SelfTest.cs')

$mapDataPath = '地图数据\3217420'
$encounterPhotoPath = '奇遇地点资料\BV1Fq1WzNE6h\奇遇地点裁剪'
$encounterPhotoManifest = Join-Path $encounterPhotoPath '裁剪清单.json'
function Get-MapAssets {
    $data = Join-Path $PSScriptRoot $mapDataPath
    $required = @('chipo-catalog.json', 'chipo-area-roster.json', 'chipo-portraits.png', 'chipo-portraits.txt',
        'teleport-simple-blue.png', 'teleport-star-blue.png')
    foreach ($name in $required) {
        if (!(Test-Path -LiteralPath (Join-Path $data $name) -PathType Leaf)) { throw "Missing release asset $name" }
    }
    Get-ChildItem -LiteralPath $data -File |
        Where-Object { $_.Name -in $required -or $_.Name -match '^[0-9A-F]{64}\.bin$' } |
        Sort-Object Name
}

$photos = Get-Content -LiteralPath (Join-Path $PSScriptRoot $encounterPhotoManifest) -Raw -Encoding UTF8 | ConvertFrom-Json
if ($photos.mapId -ne 'tc-100000' -or $photos.sourcePackageVersion -ne '3217420' -or !$photos.points) {
    throw 'Invalid encounter photo manifest.'
}
$photoIds = @{}
foreach ($photo in $photos.points) {
    if ($photo.mapPointId -notmatch '^worldmap_100\.json:\d+$' -or $photoIds.ContainsKey($photo.mapPointId) -or
        $photo.file -notmatch '^新芽山谷/[A-Za-z0-9-]+\.jpg$' -or $photo.cropSHA256 -notmatch '^[0-9A-Fa-f]{64}$') {
        throw "Invalid encounter photo entry: $($photo.key)"
    }
    $photoIds.Add($photo.mapPointId, $true)
}

if ($ListInputs) {
    @('build.ps1', 'app.manifest', 'AppIcon.ico') + $sources
    Get-MapAssets | ForEach-Object { Join-Path $mapDataPath $_.Name }
    $encounterPhotoManifest
    $photos.points | ForEach-Object { Join-Path $encounterPhotoPath $_.file }
    return
}

$arguments += $sources
function Write-MapBundle([string]$file) {
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName PresentationCore
    $assets = Get-MapAssets
    $stream = [IO.File]::Open($file, [IO.FileMode]::Create)
    try {
        $bundle = [IO.Compression.ZipArchive]::new($stream, [IO.Compression.ZipArchiveMode]::Create, $true)
        try {
            foreach ($asset in $assets) {
                $entry = $bundle.CreateEntry($asset.Name, [IO.Compression.CompressionLevel]::Optimal)
                $output = $entry.Open()
                try {
                    $bytes = [IO.File]::ReadAllBytes($asset.FullName)
                    $webp = $bytes.Length -ge 12 -and [Text.Encoding]::ASCII.GetString($bytes, 0, 4) -eq 'RIFF' -and
                        [Text.Encoding]::ASCII.GetString($bytes, 8, 4) -eq 'WEBP'
                    if ($webp) {
                        $sourceImage = [IO.MemoryStream]::new($bytes)
                        $png = [IO.MemoryStream]::new()
                        try {
                            $frame = [Windows.Media.Imaging.BitmapDecoder]::Create($sourceImage,
                                [Windows.Media.Imaging.BitmapCreateOptions]::PreservePixelFormat,
                                [Windows.Media.Imaging.BitmapCacheOption]::OnLoad).Frames[0]
                            $encoder = [Windows.Media.Imaging.PngBitmapEncoder]::new()
                            $encoder.Frames.Add($frame)
                            $encoder.Save($png)
                            $png.Position = 0
                            $png.CopyTo($output)
                        } finally { $png.Dispose(); $sourceImage.Dispose() }
                    } else {
                        $output.Write($bytes, 0, $bytes.Length)
                    }
                } finally { $output.Dispose() }
            }
        } finally { $bundle.Dispose() }
    } finally { $stream.Dispose() }
}

function Write-EncounterPhotoBundle([string]$file) {
    $stream = [IO.File]::Open($file, [IO.FileMode]::Create)
    $hash = [Security.Cryptography.SHA256]::Create()
    try {
        $bundle = [IO.Compression.ZipArchive]::new($stream, [IO.Compression.ZipArchiveMode]::Create, $true)
        try {
            foreach ($photo in $photos.points) {
                $asset = Join-Path (Join-Path $PSScriptRoot $encounterPhotoPath) $photo.file
                $bytes = [IO.File]::ReadAllBytes($asset)
                $checksum = [BitConverter]::ToString($hash.ComputeHash($bytes)).Replace('-', '')
                if ($checksum -ne $photo.cropSHA256) { throw "Encounter photo checksum mismatch: $($photo.file)" }
                $key = [BitConverter]::ToString($hash.ComputeHash([Text.Encoding]::UTF8.GetBytes($photo.mapPointId))).Replace('-', '')
                $entry = $bundle.CreateEntry($photos.mapId + '/' + $key + '.img', [IO.Compression.CompressionLevel]::NoCompression)
                $output = $entry.Open()
                try { $output.Write($bytes, 0, $bytes.Length) } finally { $output.Dispose() }
            }
        } finally { $bundle.Dispose() }
    } finally { $hash.Dispose(); $stream.Dispose() }
}

$mapBundle = Join-Path ([IO.Path]::GetTempPath()) ('starbond-map-bundle-' + [Guid]::NewGuid().ToString('N') + '.zip')
$photoBundle = Join-Path ([IO.Path]::GetTempPath()) ('starbond-photo-bundle-' + [Guid]::NewGuid().ToString('N') + '.zip')
Push-Location -LiteralPath $PSScriptRoot
try {
    Write-MapBundle $mapBundle
    Write-EncounterPhotoBundle $photoBundle
    $arguments += '/resource:' + $mapBundle + ',StarbondMap.MapData.zip'
    $arguments += '/resource:' + $photoBundle + ',StarbondMap.EncounterImages.zip'
    & $compiler @arguments
    if ($LASTEXITCODE -ne 0) { throw "The Windows compiler exited with code $LASTEXITCODE." }
    Write-Output (Join-Path $PSScriptRoot 'StarbondMap.exe')
    if ($SelfTest) {
        $report = Join-Path ([IO.Path]::GetTempPath()) ('starbond-map-test-' + [Guid]::NewGuid().ToString('N') + '.txt')
        try {
            $process = Start-Process -FilePath (Join-Path $PSScriptRoot 'StarbondMap.exe') -ArgumentList @('--self-test', ('"' + $report + '"')) -WindowStyle Hidden -Wait -PassThru
            if (Test-Path -LiteralPath $report) { Get-Content -LiteralPath $report -Encoding UTF8 }
            if ($process.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $report)) { throw "Self-test failed with exit code $($process.ExitCode)." }
        } finally {
            if (Test-Path -LiteralPath $report) { Remove-Item -LiteralPath $report }
        }
    }
} finally {
    Pop-Location
    if (Test-Path -LiteralPath $mapBundle) { Remove-Item -LiteralPath $mapBundle }
    if (Test-Path -LiteralPath $photoBundle) { Remove-Item -LiteralPath $photoBundle }
}
