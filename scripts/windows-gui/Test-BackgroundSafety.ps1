# Verifies the background-safe default path against an already-running Musicat test instance.
# A disposable magenta window covers Musicat and records every activation change and input it
# receives. The checks:
# - the cover keeps focus and gets no input;
# - the screenshot by window handle shows Musicat only;
# - read-only UI Automation and a pid-checked, verified CLI change work in the background;
# - a UI Automation action is Blocked, even with -IsolatedSession alone or with a copied isolation
#   configuration;
# - an unsupported pattern stops as Blocked;
# - automatic launch and shutdown are refused on the normal desktop, starting and stopping nothing;
# - the lint refuses a script that names a forbidden API.
#   pwsh scripts/windows-gui/Test-BackgroundSafety.ps1 -ProcessId <pid> [-OutDir dir] [-LegacyScripts dir]
param([Parameter(Mandatory)][int]$ProcessId, [string]$OutDir = (Join-Path $env:TEMP 'musicat-gui-selftest'), [string]$LegacyScripts)

$ErrorActionPreference = 'Stop'
$module = Join-Path $PSScriptRoot 'MusicatGuiTest.psm1'
Import-Module $module -Force
New-Item -ItemType Directory -Force $OutDir | Out-Null
$results = [System.Collections.Generic.List[object]]::new()
function Add-Result($check, $status, $detail) { $results.Add([pscustomobject]@{ Check = $check; Status = $status; Detail = $detail }) }
function Pass($ok) { if ($ok) { 'Passed' } else { 'Failed' } }

$t = Connect-MusicatTest -ProcessId $ProcessId
$r = New-Object MusicatGui.Native+RECT
$null = [MusicatGui.Native]::GetWindowRect($t.Hwnd, [ref]$r)

# The disposable cover window, in its own process.
$fixture = Join-Path $OutDir 'cover.ps1'; $log = Join-Path $OutDir 'cover.log'; $stop = Join-Path $OutDir 'cover.stop'
Remove-Item $log, $stop -ErrorAction SilentlyContinue
@'
param([int]$X, [int]$Y, [int]$W, [int]$H, [string]$Log, [string]$Stop)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$f = New-Object Windows.Forms.Form
$f.Text = 'Musicat background-safety cover'; $f.StartPosition = 'Manual'
$f.Bounds = New-Object Drawing.Rectangle $X, $Y, $W, $H
$f.BackColor = [Drawing.Color]::FromArgb(255, 0, 255); $f.TopMost = $true; $f.KeyPreview = $true
$box = New-Object Windows.Forms.TextBox; $box.Width = 300; $box.Location = New-Object Drawing.Point 20, 20; $f.Controls.Add($box)
function Note($what) { Add-Content -LiteralPath $Log ('{0:o} {1}' -f (Get-Date), $what) }
$f.Add_Shown({ Note "shown hwnd=$($f.Handle)" })
$f.Add_Activated({ Note 'activated' }); $f.Add_Deactivate({ Note 'deactivated' })
$f.Add_KeyDown({ Note "input key $($_.KeyCode)" }); $box.Add_TextChanged({ Note "input text '$($box.Text)'" })
foreach ($c in $f, $box) { $c.Add_MouseDown({ Note 'input mousedown' }); $c.Add_MouseWheel({ Note 'input wheel' }) }
$timer = New-Object Windows.Forms.Timer; $timer.Interval = 200; $started = Get-Date
$timer.Add_Tick({ if ((Test-Path $Stop) -or ((Get-Date) - $started).TotalSeconds -gt 180) { Note 'stopping'; $f.Close() } }); $timer.Start()
[Windows.Forms.Application]::Run($f)
Note 'closed'
'@ | Set-Content -LiteralPath $fixture
$cover = Start-Process pwsh -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile', '-File', $fixture,
    $r.Left, $r.Top, ($r.Right - $r.Left), ($r.Bottom - $r.Top), $log, $stop
trap { New-Item -ItemType File $stop -Force | Out-Null; break }
$deadline = (Get-Date).AddSeconds(20)
while ((Get-Date) -lt $deadline -and -not ((Test-Path $log) -and (Select-String -LiteralPath $log -Pattern 'shown' -Quiet))) { Start-Sleep -Milliseconds 200 }
Start-Sleep -Milliseconds 800
function Test-CoverInFront { (Get-ForegroundProcessId) -eq $cover.Id }
$frontTrail = [System.Collections.Generic.List[string]]::new()
Add-Result 'cover window took the foreground at start' (Pass (Test-CoverInFront)) "foreground pid $(Get-ForegroundProcessId), cover pid $($cover.Id)"
$cursor0 = New-Object MusicatGui.Native+POINT; $null = [MusicatGui.Native]::GetCursorPos([ref]$cursor0)

# Runs one check, then records which process is in front, so a focus loss is pinned to a step.
function Step($name, [scriptblock]$body) {
    $out = & $body
    $fg = Get-ForegroundProcessId
    if ($fg -ne $cover.Id) { $frontTrail.Add("$name -> pid $fg$(if ($fg -eq $t.ProcessId) { ' (MUSICAT)' })") }
    $out
}

# Screenshot by handle while covered: must be Musicat, with no cover pixels.
$shot = Step 'screenshot' { Save-MusicatScreenshot -Test $t -Path (Join-Path $OutDir 'covered.png') }
if ($shot.Status -eq 'Passed') {
    Add-Type -AssemblyName System.Drawing
    $bmp = [System.Drawing.Bitmap]::FromFile($shot.Path); $magenta = 0; $n = 0
    for ($y = 0; $y -lt $bmp.Height; $y += 3) { for ($x = 0; $x -lt $bmp.Width; $x += 3) { $p = $bmp.GetPixel($x, $y); $n++; if ($p.R -gt 240 -and $p.G -lt 20 -and $p.B -gt 240) { $magenta++ } } }
    $bmp.Dispose()
    Add-Result 'screenshot by window handle shows Musicat only' (Pass ($magenta -eq 0)) "$($shot.Method) $($shot.Detail) of window class $($t.Class); cover-colored pixels $magenta of $n sampled"
} else { Add-Result 'screenshot by window handle shows Musicat only' 'Unavailable' $shot.Detail }

# Read-only UI Automation in the background.
$found = Step 'read-only query' { @(Find-MusicatElement -Test $t -Name 'Songs' -ControlType Button).Count -gt 0 }
Add-Result 'read-only UI Automation query finds the Songs button' (Pass $found) 'Button "Songs" in the sidebar'
$page = { param($x) (@(Find-MusicatElement -Test $x -ControlType Text) | Select-Object -First 12 | ForEach-Object { $_.Current.Name }) -join '|' }
$pageBefore = & $page $t

# A verified CLI change in the background, then undone the same way.
$read = Invoke-MusicatCli -Test $t -Command volume
if ($read.Status -ne 'Passed' -or $null -eq $read.Value) { throw "cannot read the volume from pid $ProcessId before changing it: $($read.Status) $($read.Detail)" }
$v0 = [int]$read.Value
$volumeIs = { param($x, $want) $now = Invoke-MusicatCli -Test $x -Command volume; $now.Status -eq 'Passed' -and $null -ne $now.Value -and [int]$now.Value -eq $want }
$v1 = if ($v0 -ge 99) { $v0 - 1 } else { $v0 + 1 }
$set = Step 'cli volume' { Invoke-MusicatCli -Test $t -Command volume -Arguments "$v1" -Verify { param($x) & $volumeIs $x $v1 } }
$undo = Invoke-MusicatCli -Test $t -Command volume -Arguments "$v0" -Verify { param($x) & $volumeIs $x $v0 }
$unverified = try { Invoke-MusicatCli -Test $t -Command volume -Arguments "$v0"; 'ran' } catch { 'refused' }
Add-Result 'pid-checked, verified CLI change, undone' (Pass ($set.Status -eq 'Passed' -and $undo.Status -eq 'Passed' -and $set.ServerPid -eq $ProcessId)) "volume $v0 -> $v1 ($($set.Status), pipe server pid $($set.ServerPid)) -> $v0 ($($undo.Status))"
Add-Result 'state-changing CLI command without -Verify is refused' (Pass ($unverified -eq 'refused')) $unverified

# UI Automation actions stay Blocked on the normal desktop, before anything is sent: plainly, with
# -IsolatedSession alone, and with a configuration copied here that claims a VM or a test session.
$blocked = { param($test, $label)
    $a = Step $label { Invoke-MusicatAction -Test $test -Name 'Songs' -ControlType Button -Pattern Invoke -Verify { $false } }
    Add-Result "$label is Blocked" (Pass ($a.Status -eq 'Blocked' -and $a.Detail -match 'verified isolated environment' -and (& $page $t) -eq $pageBefore)) $a.Detail
}
& $blocked $t 'Invoke on the normal desktop'
$saved = $env:MUSICAT_GUI_ISOLATION
try {
    $env:MUSICAT_GUI_ISOLATION = $null
    & $blocked (Connect-MusicatTest -ProcessId $ProcessId -IsolatedSession) 'Invoke with -IsolatedSession alone'
    foreach ($kind in 'vm', 'session', 'sandbox') {
        $cfg = Join-Path $OutDir "isolation-$kind.json"
        @{ kind = $kind; computerName = $env:COMPUTERNAME; userName = $env:USERNAME } | ConvertTo-Json | Set-Content -LiteralPath $cfg
        $env:MUSICAT_GUI_ISOLATION = $cfg
        & $blocked (Connect-MusicatTest -ProcessId $ProcessId -IsolatedSession) "Invoke with a copied '$kind' configuration"
    }
} finally { $env:MUSICAT_GUI_ISOLATION = $saved }
$a = Step 'toggle' { Invoke-MusicatAction -Test $t -Name 'Songs' -ControlType Button -Pattern Toggle -Verify { $false } }
Add-Result 'unsupported pattern (Toggle on a button) stops as Blocked' (Pass ($a.Status -eq 'Blocked' -and $a.Detail -match 'does not support')) $a.Detail

# Automatic launch and shutdown are refused on the normal desktop and start or stop nothing.
$before = @(Get-Process sonora -ErrorAction SilentlyContinue).Id | Sort-Object
$launch = Step 'launch' { try { Start-MusicatTest -ExePath $t.ExePath | Out-Null; 'launched' } catch { $_.Exception.Message } }
$shutdown = Step 'shutdown' { try { Stop-MusicatTest -Test $t; 'stopped' } catch { $_.Exception.Message } }
Start-Sleep 2
$after = @(Get-Process sonora -ErrorAction SilentlyContinue).Id | Sort-Object
$same = ($before -join ',') -eq ($after -join ',')
Add-Result 'automatic launch is refused on the normal desktop' (Pass ($launch -match '^Blocked' -and $same)) "$launch; sonora pids before [$($before -join ',')] after [$($after -join ',')]"
Add-Result 'automatic shutdown is refused on the normal desktop' (Pass ($shutdown -match '^Blocked' -and $same -and (Get-Process -Id $ProcessId -ErrorAction SilentlyContinue))) $shutdown

# The lint refuses a script that names a forbidden API, before touching Musicat.
$bad = Join-Path $OutDir 'forbidden-probe.ps1'
"# uses [System.Windows.Forms.$('Send' + 'Keys')]`nImport-Module '$module'; Connect-MusicatTest -ProcessId $ProcessId | Out-Null; 'connected'" | Set-Content -LiteralPath $bad
$guard = & pwsh -NoProfile -File $bad 2>&1 | Out-String
Add-Result 'lint refuses a script with a forbidden API' (Pass ($guard -match 'Refused' -and $guard -notmatch '(?m)^connected')) (($guard.Trim() -split "`n" | Select-Object -Last 1))
if ($LegacyScripts) {
    $lint = @(Test-GuiSafetyFile -Path $LegacyScripts)
    Add-Result 'lint flags the given legacy scripts' (Pass $lint.Count) "$($lint.Count) findings"
}
$own = @(Test-GuiSafetyFile -Path $PSScriptRoot)
Add-Result 'helpers and this self-test lint clean' (Pass (-not $own.Count)) ($own -join '; ')

# Close the cover and read what it received.
$inFrontAtEnd = Test-CoverInFront
$cursor1 = New-Object MusicatGui.Native+POINT; $null = [MusicatGui.Native]::GetCursorPos([ref]$cursor1)
New-Item -ItemType File $stop | Out-Null
$null = $cover.WaitForExit(10000)
$events = @(Get-Content -LiteralPath $log)
$inputs = @($events | Where-Object { $_ -match ' input ' })
$stopAt = ($events | Where-Object { $_ -match ' stopping' } | Select-Object -First 1)
$lostEarly = @($events | Where-Object { $_ -match ' deactivated' -and (-not $stopAt -or $_ -lt $stopAt) })
Add-Result 'cover received zero input' (Pass (-not $inputs.Count)) "$($inputs.Count) input events $($inputs -join '; ')"
Add-Result 'cover kept focus for the whole run' (Pass ($inFrontAtEnd -and -not $lostEarly.Count -and -not $frontTrail.Count)) "deactivations before stop: $($lostEarly.Count); foreground changes: $(if ($frontTrail.Count) { $frontTrail -join '; ' } else { 'none' })"
Add-Result 'Musicat never became the foreground window' (Pass (-not ($frontTrail -match 'MUSICAT'))) ''
Add-Result 'pointer not moved' $(if ($cursor0.X -eq $cursor1.X -and $cursor0.Y -eq $cursor1.Y) { 'Passed' } else { 'Check' }) "($($cursor0.X),$($cursor0.Y)) -> ($($cursor1.X),$($cursor1.Y)); a change can be your own mouse"

$results | Format-Table -AutoSize -Wrap | Out-String -Width 220
$results | ConvertTo-Json | Set-Content (Join-Path $OutDir 'results.json')
if ($results.Status -contains 'Failed') { exit 1 }
