[CmdletBinding()]
param([string]$OutputDirectory)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem

function Copy-ReleaseFile([string]$from, [string]$to, [string]$relativePath) {
    $source = Join-Path $from $relativePath
    $target = Join-Path $to $relativePath
    if (!(Test-Path -LiteralPath $source -PathType Leaf)) { throw "Missing release input: $source" }
    [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($target))
    Copy-Item -LiteralPath $source -Destination $target
}

function Get-ReleaseInventory([string]$root) {
    Get-ChildItem -LiteralPath $root -Recurse -File | Sort-Object FullName | ForEach-Object {
        [pscustomobject]@{
            path = $_.FullName.Substring($root.Length + 1).Replace('\', '/')
            bytes = $_.Length
            sha256 = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash
        }
    }
}

function Expand-VerifiedZip([string]$zip, [string]$original, [string]$destination) {
    [IO.Compression.ZipFile]::CreateFromDirectory($original, $zip)
    [IO.Compression.ZipFile]::ExtractToDirectory($zip, $destination)
    $before = @(Get-ReleaseInventory $original)
    $after = @(Get-ReleaseInventory $destination)
    if ($before.Count -eq 0 -or
        (ConvertTo-Json -InputObject $before -Compress) -cne (ConvertTo-Json -InputObject $after -Compress)) {
        throw "Archive verification failed: $zip"
    }
}

function Remove-ReleaseStage([string]$path, [string]$expectedParent) {
    $resolved = (Resolve-Path -LiteralPath $path).ProviderPath
    if ([IO.Path]::GetDirectoryName($resolved) -ne $expectedParent -or
        [IO.Path]::GetFileName($resolved) -notmatch '^\.starbond-stage-[0-9a-f]{32}$') {
        throw "Unexpected staging path: $resolved"
    }
    Remove-Item -LiteralPath $resolved -Recurse
}

if (!$OutputDirectory) {
    $releaseRoot = Join-Path (Split-Path -Parent $PSScriptRoot) '发布'
    $releaseName = 'StarbondMap-Windows-x64-' + (Get-Date -Format 'yyyyMMdd-HHmmss-fff')
    $OutputDirectory = Join-Path $releaseRoot $releaseName
}
$destination = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory)
$destination = $destination.TrimEnd('\', '/')
if (Test-Path -LiteralPath $destination) { throw "Release output already exists: $destination" }
$parent = [IO.Path]::GetDirectoryName($destination)
[void][IO.Directory]::CreateDirectory($parent)
$stage = Join-Path $parent ('.starbond-stage-' + [Guid]::NewGuid().ToString('N'))
$workParent = (Resolve-Path -LiteralPath ([IO.Path]::GetTempPath())).ProviderPath.TrimEnd('\', '/')
$work = Join-Path $workParent ('.starbond-stage-' + [Guid]::NewGuid().ToString('N'))
$source = Join-Path $work 'source'
$rebuilt = Join-Path $work 'rebuilt'
$runtime = Join-Path $work 'runtime'
$extracted = Join-Path $work 'extracted'
[void][IO.Directory]::CreateDirectory($stage)

try {
    $inputs = @(& (Join-Path $PSScriptRoot 'build.ps1') -ListInputs) + @('README.md', 'package-release.ps1')
    foreach ($relativePath in $inputs) { Copy-ReleaseFile $PSScriptRoot $source $relativePath }

    $sourceZip = Join-Path $stage 'StarbondMap-source.zip'
    Expand-VerifiedZip $sourceZip $source $rebuilt
    $buildLog = Join-Path $stage 'build-and-self-test.txt'
    'Source ZIP extracted and compared by SHA256. Building its extracted inputs with build.ps1 -SelfTest.' |
        Set-Content -LiteralPath $buildLog -Encoding UTF8
    & (Join-Path $rebuilt 'build.ps1') -SelfTest | Add-Content -LiteralPath $buildLog -Encoding UTF8
    Copy-ReleaseFile $rebuilt $runtime 'StarbondMap.exe'
    Copy-ReleaseFile $rebuilt $runtime 'README.md'

    $runtimeZip = Join-Path $stage 'StarbondMap-Windows-x64.zip'
    Expand-VerifiedZip $runtimeZip $runtime $extracted
    'Runtime ZIP extracted and compared by SHA256. Running its extracted executable with --self-test.' |
        Add-Content -LiteralPath $buildLog -Encoding UTF8
    $report = Join-Path $work 'runtime-self-test.txt'
    $testArgs = @{
        FilePath = Join-Path $extracted 'StarbondMap.exe'
        WorkingDirectory = $extracted
        ArgumentList = @('--self-test', ('"' + $report + '"'))
        WindowStyle = 'Hidden'
        Wait = $true
        PassThru = $true
    }
    $process = Start-Process @testArgs
    if (Test-Path -LiteralPath $report -PathType Leaf) {
        Get-Content -LiteralPath $report -Encoding UTF8 | Add-Content -LiteralPath $buildLog -Encoding UTF8
    }
    if ($process.ExitCode -ne 0 -or !(Test-Path -LiteralPath $report -PathType Leaf)) {
        throw "Packaged executable self-test failed with exit code $($process.ExitCode)."
    }
    'Build and both self-tests completed successfully.' | Add-Content -LiteralPath $buildLog -Encoding UTF8

    [ordered]@{
        generatedUtc = [DateTime]::UtcNow.ToString('o')
        source = @(Get-ReleaseInventory $source)
        runtime = @(Get-ReleaseInventory $runtime)
        artifacts = @(Get-ReleaseInventory $stage)
    } | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $stage 'SHA256.json') -Encoding UTF8
    [IO.Directory]::Move($stage, $destination)
    Write-Output $destination
}
catch {
    Write-Warning "Release was not published. Staging files: $stage"
    throw
}
finally {
    if (Test-Path -LiteralPath $work -PathType Container) { Remove-ReleaseStage $work $workParent }
}
