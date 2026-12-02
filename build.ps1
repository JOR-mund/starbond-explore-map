[CmdletBinding()]
param([switch]$SelfTest)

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
$arguments += @('Program.cs', 'GameWindow.cs', 'Tracking.cs', 'Data.cs', 'ChipoCatalog.cs', 'ScannerProgress.cs',
    'ScreenText.cs', 'CatalogScanLayout.cs', 'CatalogScanRail.cs', 'MapControls.cs', 'MainWindow.cs',
    'MapTools.cs', 'InformationPane.cs', 'RuntimeSetup.cs', 'SelfTest.cs')

function Write-MapBundle([string]$file) {
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName PresentationCore
    $data = Join-Path $PSScriptRoot '地图数据\3217420'
    $required = @('chipo-catalog.json', 'chipo-area-roster.json', 'chipo-portraits.png', 'chipo-portraits.txt',
        'teleport-simple-blue.png', 'teleport-star-blue.png')
    foreach ($name in $required) {
        if (!(Test-Path -LiteralPath (Join-Path $data $name) -PathType Leaf)) { throw "Missing release asset $name" }
    }
    $assets = Get-ChildItem -LiteralPath $data -File | Where-Object { $_.Name -in $required -or $_.Name -match '^[0-9A-F]{64}\.bin$' }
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

$mapBundle = Join-Path ([IO.Path]::GetTempPath()) ('starbond-map-bundle-' + [Guid]::NewGuid().ToString('N') + '.zip')
Push-Location -LiteralPath $PSScriptRoot
try {
    Write-MapBundle $mapBundle
    $arguments += '/resource:' + $mapBundle + ',StarbondMap.MapData.zip'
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
}
