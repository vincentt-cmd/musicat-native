# Lints GUI test scripts for APIs that are not background-safe: desktop-wide input, focus or
# foreground changes, screen copies and copy-paste. The list is $ForbiddenPatterns in
# MusicatGuiTest.psm1. Exits 0 when clean, 1 with every finding listed, and 2 when it cannot lint:
# the module does not import, a path does not exist, or a file cannot be read.
#   pwsh scripts/windows-gui/Test-GuiSafety.ps1 path\to\tests [more paths]
param([Parameter(Mandatory, ValueFromRemainingArguments)][string[]]$Path)
$ErrorActionPreference = 'Stop'
try {
    Import-Module (Join-Path $PSScriptRoot 'MusicatGuiTest.psm1') -Force
    $missing = @($Path | Where-Object { -not (Test-Path -LiteralPath $_) })
    if ($missing.Count) { throw "no such path: $($missing -join ', ')" }
    $found = @(Test-GuiSafetyFile -Path $Path)
} catch {
    [Console]::Error.WriteLine("cannot lint: $($_.Exception.Message)")
    exit 2
}
if ($found.Count) { $found; exit 1 }
'clean'
