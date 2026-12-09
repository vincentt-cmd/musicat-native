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

# A build signs in only to the project compiled into it (option_env! in crates/musicat/src/auth.rs).
# One built without MUSICAT_SUPABASE_URL and MUSICAT_SUPABASE_KEY still opens a kept session, so
# the gap shows only at the next sign-in. Refuse to package it, and refuse a secret key.
$binary = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($source.Path))
if ($binary -notmatch 'https://[a-z0-9]+\.supabase\.co') {
    throw "$Executable has no Musicat project compiled in: set MUSICAT_SUPABASE_URL and MUSICAT_SUPABASE_KEY, then rebuild it (packaging/windows/README.md)"
}
if (-not $binary.Contains("sb_publishable_")) {
    throw "$Executable has no publishable key compiled in: set MUSICAT_SUPABASE_KEY to the project's sb_publishable_ key, then rebuild it"
}
if ($binary -match 'sb_secret_[A-Za-z0-9_-]{8,}') {
    throw "$Executable has a secret key compiled in: rebuild it with the publishable key only"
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

& $iscc (Join-Path $PSScriptRoot "sonora.iss")
if ($LASTEXITCODE -ne 0) {
    throw "Inno Setup failed with exit code $LASTEXITCODE"
}
