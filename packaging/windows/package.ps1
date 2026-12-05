[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [string]$BuildDirectory,
    [string]$InnoCompiler
)

$ErrorActionPreference = 'Stop'
$build = (Resolve-Path -LiteralPath $BuildDirectory).Path
$version = (Get-Content -LiteralPath (Join-Path $build 'musea-version.txt') -Raw).Trim()
if ($version -notmatch '\A(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\z') {
    throw "Invalid Musea version: $version"
}

if (!$InnoCompiler) {
    $InnoCompiler = (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
    if (!$InnoCompiler) {
        $InnoCompiler = Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6/ISCC.exe'
    }
}
$compiler = (Resolve-Path -LiteralPath $InnoCompiler).Path
$output = (New-Item -ItemType Directory -Force -Path (Join-Path $build 'dist')).FullName
$work = (New-Item -ItemType Directory -Path (Join-Path $build "package-$([Guid]::NewGuid())")).FullName
$stage = Join-Path $work 'stage'
$packageOutput = Join-Path $work 'output'
$filename = "Musea-$version-windows-x64-setup.exe"

try {
    & cmake --install $build --config Release --prefix $stage
    if ($LASTEXITCODE) { throw "CMake installation failed with exit code $LASTEXITCODE" }
    foreach ($file in @('Musea.exe', 'Qt6Core.dll', 'msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll')) {
        if (!(Test-Path -LiteralPath (Join-Path $stage "bin/$file") -PathType Leaf)) {
            throw "Required Release file missing from installation: bin/$file"
        }
    }
    & $compiler "/DAppVersion=$version" "/DStageDir=$stage" "/O$packageOutput" (Join-Path $PSScriptRoot 'musea.iss')
    if ($LASTEXITCODE) { throw "Inno Setup compilation failed with exit code $LASTEXITCODE" }
    $installer = Join-Path $output $filename
    Move-Item -LiteralPath (Join-Path $packageOutput $filename) -Destination $installer -Force
    Write-Output "Installer: $installer"
} finally {
    $root = $build.TrimEnd([IO.Path]::DirectorySeparatorChar) + [IO.Path]::DirectorySeparatorChar
    $resolvedWork = (Resolve-Path -LiteralPath $work).Path
    if ($resolvedWork.StartsWith($root, [StringComparison]::OrdinalIgnoreCase)) {
        Remove-Item -LiteralPath $resolvedWork -Recurse -Force
    }
}
