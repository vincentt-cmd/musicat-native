param(
    [string]$Version = "0.0.0",
    [string]$Executable = "target/release/sonora.exe",
    [string]$Output = "dist",
    [string]$Setup = "Musicat-Setup",
    [string]$Arch = "x64compatible",
    # The commit the executable was built from. Left out, it is the checkout's HEAD.
    [string]$Commit = ""
)

$ErrorActionPreference = "Stop"
$root = Resolve-Path (Join-Path $PSScriptRoot "../..")
$source = Resolve-Path (Join-Path $root $Executable)
$outputPath = Join-Path $root $Output

# Every build signs in to the official Musicat account and API, which crates/identity/src/config.rs
# holds as constants: no sign-in environment is needed to build. Read them from there and refuse an
# executable that does not carry all three, so an older binary or one from another checkout is not
# packaged. Overrides (MUSICAT_CLIENT_ID, MUSICAT_API_URL) are read at run time only.
$config = Get-Content -Raw (Join-Path $root "crates/identity/src/config.rs")
$official = foreach ($name in "ISSUER", "CLIENT_ID", "API") {
    if ($config -notmatch "pub const $name`: &str = `"([^`"]+)`";") {
        throw "cannot read $name from crates/identity/src/config.rs"
    }
    $Matches[1]
}
$binary = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($source.Path))
foreach ($value in $official) {
    if (-not $binary.Contains($value)) {
        throw "$Executable does not carry $value from crates/identity/src/config.rs: rebuild it from this checkout"
    }
}
# The sign-in this replaced compiled a Supabase project and key into the build; one that still
# does was built from older code or with the old environment set. A secret key must never ship.
if ($binary -match 'https://[a-z0-9]+\.supabase\.co') {
    throw "$Executable has a Supabase project compiled in: rebuild it from this checkout with MUSICAT_SUPABASE_URL and MUSICAT_SUPABASE_KEY unset"
}
if ($binary -match 'sb_secret_[A-Za-z0-9_-]{8,}') {
    throw "$Executable has a secret key compiled in: rebuild it without one"
}

New-Item -ItemType Directory -Force $outputPath | Out-Null

$iscc = @(
    (Join-Path ${env:ProgramFiles(x86)} "Inno Setup 6/ISCC.exe")
    (Join-Path $env:LOCALAPPDATA "Programs/Inno Setup 6/ISCC.exe")
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) {
    throw "Inno Setup 6 is not installed"
}

$env:SONORA_VERSION = $Version.TrimStart("v")
$env:SONORA_EXE = $source.Path
$env:SONORA_DIST = (Resolve-Path $outputPath).Path
# CI sets these per target; a local build gets the x64 installer.
if (-not $env:SONORA_SETUP) { $env:SONORA_SETUP = $Setup }
if (-not $env:SONORA_ARCH) { $env:SONORA_ARCH = $Arch }

# A local build names its commit in sonora-build.json, so Settings shows which build is
# installed even though every build carries the same version. CI writes its own metadata.
if (-not $env:SONORA_BUILD_METADATA) {
    if (-not $Commit) {
        $Commit = (git -C $root rev-parse HEAD).Trim()
        if ($LASTEXITCODE -ne 0) { throw "cannot read the commit of $root" }
        if (git -C $root status --porcelain) {
            Write-Warning "the checkout has uncommitted changes; the installer names $Commit anyway"
        }
    }
    $metadata = Join-Path $env:SONORA_DIST "sonora-build.json"
    [ordered]@{ version = $env:SONORA_VERSION; channel = "stable"; commit = $Commit } |
        ConvertTo-Json -Compress |
        Set-Content -Path $metadata -Encoding utf8NoBOM -NoNewline
    $env:SONORA_BUILD_METADATA = $metadata
}

& $iscc (Join-Path $PSScriptRoot "musicat.iss")
if ($LASTEXITCODE -ne 0) {
    throw "Inno Setup failed with exit code $LASTEXITCODE"
}
