[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [string]$Destination,
    [string]$ArchiveDirectory,
    [string]$SevenZip = (Join-Path $env:ProgramFiles '7-Zip/7z.exe')
)

$ErrorActionPreference = 'Stop'
$extractor = (Resolve-Path -LiteralPath $SevenZip).Path
$qt = (New-Item -ItemType Directory -Force -Path $Destination).FullName
if (!$ArchiveDirectory) {
    $ArchiveDirectory = Join-Path (Split-Path -Parent $qt) 'qt-6.12.0-archives'
}
$archives = (New-Item -ItemType Directory -Force -Path $ArchiveDirectory).FullName
$baseUrl = 'https://download.qt.io/online/qtsdkrepository/windows_x86/desktop/qt6_6120/qt6_6120_msvc2022_64'
$hashes = [ordered]@{
    qtbase         = '219D1B86DEF3BE418E31D704572BC4ACC91B2EC373C65595C9FB12B42BF098DC'
    qtdeclarative  = '258146E9972FADBC1162CDA31C7D7ED7E627F5022B2A848F2EDB84D9C2CE27DB'
    qtmultimedia   = '2592ACD8FC6C86F91106EF4E7262AD3C0954248BE4FD4B74BBD1C2B1A1BA70B9'
    qtsvg          = 'DFCAD02224B71724E3314D0BC3FFC0B862DFA6E02BC4AADD39F1738F6C364C79'
    qttools        = '73328E361429378DF518F391EBE4D82C51E833F4D5A951692768AB5A5A1D7DA5'
    qttranslations = '328321E8879A3DC119775B4404D6E32EC2A361696E73F760540A732921507917'
}

foreach ($module in $hashes.Keys) {
    $archive = Join-Path $archives "$module.7z"
    if (!(Test-Path -LiteralPath $archive -PathType Leaf)) {
        $package = if ($module -eq 'qtmultimedia') { 'qt.qt6.6120.addons.qtmultimedia' } else { 'qt.qt6.6120' }
        $filename = "6.12.0-0-202609280346$module-Windows-Windows_11_24H2-MSVC2022-Windows-Windows_11_24H2-X86_64.7z"
        $download = "$archive.download"
        $url = "$baseUrl/$package.win64_msvc2022_64/$filename"
        & curl.exe --fail --location --silent --show-error --retry 3 --retry-all-errors --max-time 900 --output $download $url
        if ($LASTEXITCODE) { throw "Qt download failed: $module" }
        if ((Get-FileHash -LiteralPath $download -Algorithm SHA256).Hash -ne $hashes[$module]) {
            throw "Qt archive checksum mismatch: $module"
        }
        Move-Item -LiteralPath $download -Destination $archive
    } elseif ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $hashes[$module]) {
        throw "Qt archive checksum mismatch: $module"
    }
    & $extractor x -y -bso0 -bsp0 "-o$qt" $archive
    if ($LASTEXITCODE) { throw "Qt extraction failed: $module" }
}

if (!(Test-Path -LiteralPath (Join-Path $qt 'lib/cmake/Qt6/Qt6Config.cmake'))) {
    throw 'The Qt SDK is missing its CMake configuration.'
}
if ($env:GITHUB_ENV) { "QT_ROOT_DIR=$qt" >> $env:GITHUB_ENV }
if ($env:GITHUB_PATH) { (Join-Path $qt 'bin') >> $env:GITHUB_PATH }
