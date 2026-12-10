# Verifies that Invoke-MusicatCli sends a request only to the selected test process, without any
# Musicat instance and without touching the desktop. Disposable pwsh processes serve uniquely
# named pipes and log everything they receive, so each case can assert what was, or was not, sent.
# Like Musicat, they treat a connection closed without a line as an empty launch handover, which
# would show the window, so a refused connection must end with the inert abandon line instead.
#   pwsh scripts/windows-gui/Test-CliPipeTargeting.ps1 [-OutDir dir]
param([string]$OutDir = (Join-Path $env:TEMP 'musicat-pipe-targeting'))

$ErrorActionPreference = 'Stop'
Import-Module (Join-Path $PSScriptRoot 'MusicatGuiTest.psm1') -Force
New-Item -ItemType Directory -Force $OutDir | Out-Null
$results = [System.Collections.Generic.List[object]]::new()
function Add-Result($check, $ok, $detail) { $results.Add([pscustomobject]@{ Check = $check; Status = $(if ($ok) { 'Passed' } else { 'Failed' }); Detail = $detail }) }

$server = Join-Path $OutDir 'pipe-server.ps1'
@'
param([string]$Name, [string]$Log, [string]$Mode, [string]$Signal)
function Note($what) { Add-Content -LiteralPath $Log $what }
$utf8 = [System.Text.UTF8Encoding]::new($false)
$s = [System.IO.Pipes.NamedPipeServerStream]::new($Name, 'InOut', 1, 'Byte', 'Asynchronous')
Note "listening pid=$PID"
$wait = $s.WaitForConnectionAsync()
if (-not $wait.Wait(20000)) { Note 'no connection'; exit }
Note 'connected'
if ($Mode -eq 'drop') {
    $deadline = (Get-Date).AddSeconds(20)
    while (-not (Test-Path -LiteralPath $Signal) -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 50 }
    $s.Disconnect(); $s.Dispose(); Note 'dropped'; exit
}
$reader = [System.IO.StreamReader]::new($s, $utf8, $false, 4096, $true)
$line = $reader.ReadLineAsync()
if (-not $line.Wait(20000)) { Note 'timeout'; exit }
# Like Musicat's serve: a close without a line is an empty launch handover, which shows the window.
if ($null -eq $line.Result) { Note 'empty handover (Musicat would show its window)'; exit }
if ($line.Result -match '^\{"v":0,') { Note 'received abandon'; $reply = '{"v":2,"body":{"failed":{"version":2}}}' }
else {
    Note "received $($line.Result)"
    $reply = if ($line.Result -match '"volume":null') { '{"v":2,"body":{"value":{"volume":41}}}' } else { '{"v":2,"body":"done"}' }
}
$bytes = $utf8.GetBytes($reply + "`n"); $s.Write($bytes, 0, $bytes.Length); $s.Flush()
$rest = $reader.ReadToEndAsync(); $null = $rest.Wait(5000)
if ($rest.IsCompleted -and $rest.Result) { Note "received more: $($rest.Result)" }
Note 'closed'
'@ | Set-Content -LiteralPath $server

# Starts one disposable pipe server and waits until it listens.
function Start-PipeServer([string]$Mode = 'reply') {
    $name = "musicat-gui-pipetest-$([guid]::NewGuid().ToString('N'))"
    $log = Join-Path $OutDir "$name.log"; $signal = Join-Path $OutDir "$name.drop"
    $p = Start-Process pwsh -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile', '-NonInteractive', '-File', "`"$server`"", $name, "`"$log`"", $Mode, "`"$signal`""
    $deadline = (Get-Date).AddSeconds(20)
    while ((Get-Date) -lt $deadline -and -not ((Test-Path $log) -and (Select-String -LiteralPath $log -Pattern 'listening' -Quiet))) { Start-Sleep -Milliseconds 100 }
    [pscustomobject]@{ Name = $name; Log = $log; Signal = $signal; Process = $p }
}
function Read-ServerLog($s) { $null = $s.Process.WaitForExit(15000); @(Get-Content -LiteralPath $s.Log) }
function Test-NothingReceived($lines) { -not ($lines -match '^received \{') -and -not ($lines -match '^received more') -and -not ($lines -match '^empty handover') }
function Test-Abandoned($lines) { (Test-NothingReceived $lines) -and ($lines -contains 'received abandon') }
# A test handle like Connect-MusicatTest's, pointing at a disposable process instead of Musicat.
function New-FakeTest([int]$ProcessId) {
    [pscustomobject]@{ ProcessId = $ProcessId; Hwnd = [IntPtr]::Zero; ExePath = 'C:\fake\debug\sonora.exe'; IsolationRequested = $false; IsolationVerified = $false; IsolationDetail = 'test' }
}
$setVolume = (ConvertTo-MusicatRequest -Command volume -Arguments '33').Body

# 1. Matching pid: the real GetNamedPipeServerProcessId lookup, then the request on that connection.
$s = Start-PipeServer
$r = Send-MusicatPipeRequest -PipeName $s.Name -ExpectedPid $s.Process.Id -Body $setVolume
$lines = Read-ServerLog $s
Add-Result 'matching server pid: request sent and answered' ($r.Status -eq 'Sent' -and $r.ServerPid -eq $s.Process.Id -and $r.Reply -eq 'done' -and ($lines -contains "received {""v"":2,""body"":$setVolume}")) "$($r.Status), server pid $($r.ServerPid) = $($s.Process.Id); server log: $($lines -join ' | ')"

# 2. Mismatched pid: the server is another process than the selected one.
$s = Start-PipeServer
$r = Send-MusicatPipeRequest -PipeName $s.Name -ExpectedPid $PID -Body $setVolume
$lines = Read-ServerLog $s
Add-Result 'mismatched server pid: Blocked, no request, no empty handover' ($r.Status -eq 'Blocked' -and $r.ServerPid -eq $s.Process.Id -and (Test-Abandoned $lines)) "$($r.Detail); server log: $($lines -join ' | ')"

# 3. Unverifiable: the pid lookup answers nothing, then fails outright.
foreach ($case in @(@{ Label = 'no pid'; Lookup = { 0 } }, @{ Label = 'lookup error'; Lookup = { throw 'lookup failed' } })) {
    $s = Start-PipeServer
    $r = Send-MusicatPipeRequest -PipeName $s.Name -ExpectedPid $s.Process.Id -Body $setVolume -ServerPidOf $case.Lookup
    $lines = Read-ServerLog $s
    Add-Result "unverifiable server pid ($($case.Label)): Blocked, no request, no empty handover" ($r.Status -eq 'Blocked' -and (Test-Abandoned $lines)) "$($r.Detail); server log: $($lines -join ' | ')"
}

# 4. The connection drops after the pid matched and before the request is written.
$s = Start-PipeServer -Mode drop
$dropper = { param($pipe) New-Item -ItemType File $s.Signal -Force | Out-Null
    $deadline = (Get-Date).AddSeconds(15)
    while ((Get-Date) -lt $deadline -and -not (Select-String -LiteralPath $s.Log -Pattern 'dropped' -Quiet)) { Start-Sleep -Milliseconds 50 }
    $s.Process.Id }.GetNewClosure()
$r = Send-MusicatPipeRequest -PipeName $s.Name -ExpectedPid $s.Process.Id -Body $setVolume -ServerPidOf $dropper
$lines = Read-ServerLog $s
Add-Result 'connection dropped before sending: Blocked, nothing sent' ($r.Status -eq 'Blocked' -and (Test-NothingReceived $lines)) "$($r.Detail); server log: $($lines -join ' | ')"

# 5. No server on the pipe at all.
$r = Send-MusicatPipeRequest -PipeName "musicat-gui-pipetest-absent-$([guid]::NewGuid().ToString('N'))" -ExpectedPid 4 -Body $setVolume -TimeoutMs 500
Add-Result 'no pipe server: Blocked' ($r.Status -eq 'Blocked') $r.Detail

# 6. Invoke-MusicatCli end to end against disposable servers.
$s = Start-PipeServer
$r = Invoke-MusicatCli -Test (New-FakeTest $s.Process.Id) -Command volume -PipeName $s.Name
$lines = Read-ServerLog $s
Add-Result 'Invoke-MusicatCli read from the selected pid' ($r.Status -eq 'Passed' -and $r.Value -eq 41) "$($r.Status) value $($r.Value); server log: $($lines -join ' | ')"
$s = Start-PipeServer
$r = Invoke-MusicatCli -Test (New-FakeTest $PID) -Command volume -Arguments '33' -PipeName $s.Name -Verify { $true }
$lines = Read-ServerLog $s
Add-Result 'Invoke-MusicatCli change for another pid: Blocked, no request, no empty handover' ($r.Status -eq 'Blocked' -and (Test-Abandoned $lines)) "$($r.Detail); server log: $($lines -join ' | ')"
$r = Invoke-MusicatCli -Test (New-FakeTest $PID) -Command queue -Arguments 'clear' -PipeName 'unused'
Add-Result 'Invoke-MusicatCli command outside the pipe client: Blocked, not sent' ($r.Status -eq 'Blocked') $r.Detail
$refused = try { Invoke-MusicatCli -Test (New-FakeTest $PID) -Command volume -Arguments '33' -PipeName 'unused'; 'ran' } catch { 'refused' }
Add-Result 'Invoke-MusicatCli change without -Verify: refused' ($refused -eq 'refused') $refused

# 7. quit: the line it writes, and never to the person's own Musicat.
$q = ConvertTo-MusicatRequest -Command quit
Add-Result 'quit is the bare "quit" body and changes state' ($q.Body -eq '"quit"' -and $q.Changes) "$($q.Body) changes=$($q.Changes)"
$r = Invoke-MusicatCli -Test (New-FakeTest $PID) -Command quit -PipeName (Get-MusicatPipeName -Instance default) -Verify { $true }
Add-Result "quit to the person's own pipe: Blocked, not sent" ($r.Status -eq 'Blocked' -and $r.ServerPid -eq 0) $r.Detail

$results | Format-Table -AutoSize -Wrap | Out-String -Width 220
$results | ConvertTo-Json | Set-Content (Join-Path $OutDir 'results.json')
if ($results.Status -contains 'Failed') { exit 1 }
