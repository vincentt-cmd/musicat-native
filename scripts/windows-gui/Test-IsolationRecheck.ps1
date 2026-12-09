# Checks that UI Automation actions ask for isolation again, for the handle's process, right
# before every action, and never trust a check that passed earlier. It needs no Musicat, no window
# and no isolated environment: Test-MusicatIsolation is replaced inside the module by a stand-in
# whose answer the test flips, and Invoke-MusicatAction drives stand-in UI Automation objects that
# count every lookup and every pattern call. Exits 1 when a check fails.
#   pwsh scripts/windows-gui/Test-IsolationRecheck.ps1
$ErrorActionPreference = 'Stop'
$module = Import-Module (Join-Path $PSScriptRoot 'MusicatGuiTest.psm1') -Force -PassThru

# The stand-in isolation check answers $global:MusicatIsoNow and counts its calls.
& $module {
    function script:Test-MusicatIsolation {
        param([int]$TargetProcessId)
        $global:MusicatIsoCalls++
        [pscustomobject]@{ Verified = [bool]$global:MusicatIsoNow; Detail = "stand-in isolation for pid ${TargetProcessId}: $($global:MusicatIsoNow)" }
    }
}

# Stand-in UI Automation objects: a root whose lookup can lose isolation, an element that offers
# every pattern, and a pattern that records each call it receives.
$pattern = [pscustomobject]@{}
$pattern | Add-Member ScriptMethod Invoke { $global:MusicatSent.Add('Invoke') }
$element = [pscustomobject]@{}
$element | Add-Member ScriptMethod TryGetCurrentPattern {
    param($id, [ref]$obj)
    if ($global:MusicatNoPattern) { return $false }
    $obj.Value = $pattern; $true
}
$root = [pscustomobject]@{}
$root | Add-Member ScriptMethod FindAll {
    param($scope, $cond)
    $global:MusicatFinds++
    if ($global:MusicatLoseOnFind) { $global:MusicatIsoNow = $false }
    $element
}
# A process id that owns no window, so the foreground guard only trips when a case asks for it.
$nobody = 0x7FFFFFF0
function New-Handle([bool]$Requested, [int]$ProcessId = $nobody) {
    # Connected while isolation verified: the cached result says true.
    [pscustomobject]@{ ProcessId = $ProcessId; Hwnd = [IntPtr]::Zero; Root = $root; IsolationRequested = $Requested; IsolationVerified = $true; IsolationDetail = 'verified at connect' }
}

$results = [System.Collections.Generic.List[object]]::new()
function Invoke-Case($name, [bool]$Requested, [bool]$IsoAtStart, [bool]$LoseOnFind, [scriptblock]$Expect, [int]$ProcessId = $nobody, [bool]$NoPattern = $false) {
    $global:MusicatNoPattern = $NoPattern
    $global:MusicatSent = [System.Collections.Generic.List[string]]::new()
    $global:MusicatFinds = 0; $global:MusicatIsoCalls = 0
    $global:MusicatIsoNow = $IsoAtStart; $global:MusicatLoseOnFind = $LoseOnFind
    $out = try { Invoke-MusicatAction -Test (New-Handle $Requested $ProcessId) -Name 'Songs' -Pattern Invoke -Verify { $true } -TimeoutSec 1 }
           catch { [pscustomobject]@{ Status = 'Threw'; Detail = $_.Exception.Message } }
    $state = [pscustomobject]@{ Status = $out.Status; Detail = $out.Detail; Sent = $global:MusicatSent.Count; Finds = $global:MusicatFinds; IsoCalls = $global:MusicatIsoCalls }
    $ok = [bool](& $Expect $state)
    $results.Add([pscustomobject]@{ Check = $name; Status = $(if ($ok) { 'Passed' } else { 'Failed' }); Detail = "$($state.Status), sent $($state.Sent), lookups $($state.Finds), isolation checks $($state.IsoCalls): $($state.Detail)" })
}

Invoke-Case 'without -IsolatedSession an action is Blocked even where isolation verifies' $false $true $false {
    param($s) $s.Status -eq 'Blocked' -and $s.Sent -eq 0 -and $s.Finds -eq 0 -and $s.IsoCalls -eq 0 }
Invoke-Case 'a handle verified at connect is refused once isolation no longer verifies' $true $false $false {
    param($s) $s.Status -eq 'Blocked' -and $s.Sent -eq 0 -and $s.Finds -eq 0 -and $s.IsoCalls -ge 1 }
Invoke-Case 'isolation lost while the control is found blocks the action before the call' $true $true $true {
    param($s) $s.Status -eq 'Blocked' -and $s.Sent -eq 0 -and $s.Finds -eq 1 -and $s.Detail -match 'verified isolated environment' }
Invoke-Case 'control: with isolation verifying throughout, the action is sent once' $true $true $false {
    param($s) $s.Status -eq 'Passed' -and $s.Sent -eq 1 }
Invoke-Case 'under verified isolation, a pattern the control lacks stops as Blocked with nothing sent' $true $true $false {
    param($s) $s.Status -eq 'Blocked' -and $s.Sent -eq 0 -and $s.Detail -match 'does not support' } $nobody $true

# The foreground guard asks the same fresh check: a cached true no longer exempts a handle whose
# process is in front. The process in front is read, never changed.
$front = Get-ForegroundProcessId
if ($front) {
    Invoke-Case 'foreground guard stops a once-isolated handle after isolation is lost' $true $false $false {
        param($s) $s.Status -eq 'Threw' -and $s.Detail -match '^SAFETY' -and $s.Sent -eq 0 } $front
    Invoke-Case 'control: foreground guard exempts a handle whose isolation verifies now' $true $true $false {
        param($s) $s.Status -eq 'Passed' -and $s.Sent -eq 1 } $front
} else {
    $results.Add([pscustomobject]@{ Check = 'foreground guard rechecks isolation'; Status = 'Unavailable'; Detail = 'no foreground window to stand in for Musicat' })
}

Remove-Variable -Scope Global MusicatSent, MusicatFinds, MusicatIsoCalls, MusicatIsoNow, MusicatLoseOnFind, MusicatNoPattern -ErrorAction SilentlyContinue
Remove-Module MusicatGuiTest
$results | Format-Table -AutoSize -Wrap | Out-String -Width 220
if ($results.Status -contains 'Failed') { exit 1 }
