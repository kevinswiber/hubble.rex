# Run with PowerShell 7. An optional local ZIP uses the same pins.
param([string]$Zip)
$ErrorActionPreference = 'Stop'
if (!$IsWindows) { throw 'Hubble requires Windows or the Mac installer' }
$target = switch ([Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString()) {
    'Arm64' { 'aarch64-pc-windows-msvc' }
    'X64' { 'x86_64-pc-windows-msvc' }
    default { throw "Unsupported Windows architecture: $_" }
}
$pin = (Get-Content -LiteralPath "$PSScriptRoot/$target.txt" -Raw).Trim()
if ($pin -cnotmatch '^(v[0-9][0-9A-Za-z.-]*) ([0-9a-f]{12}) ([0-9a-f]{64}) ([0-9a-f]{64})$') {
    throw 'Invalid Hubble release pin'
}
$tag, $revision, $archive, $digest = $Matches[1], $Matches[2], $Matches[3], $Matches[4]
$name = "hubble-hd-$revision-$target"
$dir = Join-Path $env:LOCALAPPDATA "rex/hubble/managed/$digest"
$exe = Join-Path $dir 'hubble-hd.exe'
function Assert-Hash($Path, $Expected) {
    if ((Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash -ne $Expected) {
        throw "SHA-256 mismatch for $Path"
    }
}
[IO.Directory]::CreateDirectory($dir) | Out-Null
if ((Get-Item -LiteralPath $dir).LinkType) { throw 'Unexpected linked directory' }
if (!(Test-Path -LiteralPath $exe)) {
    $tmp = Join-Path $dir ([guid]::NewGuid().ToString())
    New-Item -Path $tmp -ItemType Directory | Out-Null
    try {
        $file = Join-Path $tmp 'package.zip'
        if ($Zip) {
            Copy-Item -LiteralPath $Zip -Destination $file
        } else {
            $url = "https://github.com/kevinswiber/hubble.rex/releases/download/$tag/$name.zip"
            Invoke-WebRequest -Uri $url -OutFile $file -TimeoutSec 90
        }
        Assert-Hash $file $archive
        $stage = Join-Path $tmp 'hubble-hd.exe'
        $bundle = [IO.Compression.ZipFile]::OpenRead($file)
        try {
            $entry = $bundle.GetEntry("$name/bin/hubble-hd.exe")
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $stage)
        } finally { $bundle.Dispose() }
        Assert-Hash $stage $digest
        & $stage --help | Out-Null
        if ($LASTEXITCODE) { throw 'Hubble failed its startup check' }
        [IO.File]::Move($stage, $exe)
    } finally { Remove-Item -LiteralPath $tmp -Recurse -Force }
}
if ((Get-Item -LiteralPath $exe).LinkType) { throw 'Unexpected linked executable' }
Assert-Hash $exe $digest
$marker = Join-Path (Split-Path $dir) 'target'
$pending = "$marker.$([guid]::NewGuid())"
try {
    [IO.File]::WriteAllText($pending, $target)
    [IO.File]::Move($pending, $marker, $true)
} finally { [IO.File]::Delete($pending) }
Write-Output "Hubble $tag verified at $exe"
