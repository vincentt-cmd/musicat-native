# Lints GUI test scripts for APIs that are not background-safe: desktop-wide input, focus or
# foreground changes, screen copies and copy-paste. The list is $ForbiddenPatterns in MusicatGuiTest.psm1. Exits 1 and lists every finding.
#   pwsh scripts/windows-gui/Test-GuiSafety.ps1 path\to\tests [more paths]
param([Parameter(Mandatory, ValueFromRemainingArguments)][string[]]$Path)
Import-Module (Join-Path $PSScriptRoot 'MusicatGuiTest.psm1') -Force
$found = @(Test-GuiSafetyFile -Path $Path)
if ($found.Count) { $found; exit 1 }
'clean'
