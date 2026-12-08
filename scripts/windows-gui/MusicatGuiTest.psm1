# Background-safe GUI test helpers for a Musicat (Sonora) test instance on Windows.
#
# Every action targets one test instance by process ID and window handle, through Windows UI
# Automation patterns and the debug build's own command line. Nothing here activates a window,
# moves the pointer, sends desktop-wide input or touches the clipboard, so the person at the
# desktop keeps working while a test runs. A control that UI Automation cannot drive is reported
# as Blocked and left for an isolated Windows VM or test session; there is no fallback.
#
# The normal desktop gets three things only: read-only UI Automation inspection, remote CLI
# commands sent over the instance pipe only after Windows confirms that the selected test process
# serves it, with their effect verified (Invoke-MusicatCli), and capture by window handle
# (Save-MusicatScreenshot). On the GPUI build tested on 2026-12-07, Invoke and Expand/Collapse
# made Musicat the foreground window, so UI Automation actions and automatic launch and shutdown
# run only in an isolated Windows environment that Test-MusicatIsolation verifies. Asking for one
# with -IsolatedSession is a request, never proof: when the check fails, the action is Blocked
# before anything is sent.
#
# Connect-MusicatTest also lints the calling script for desktop-input, focus, screen-copy and
# clipboard APIs (see $ForbiddenPatterns) and refuses to run when it finds one. That is a lint
# against accidents, not a security boundary.

Set-StrictMode -Version Latest
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing

if (-not ('MusicatGui.Native' -as [type])) {
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
namespace MusicatGui {
  // Read-only window queries, PrintWindow, and a launch that asks Windows not to activate the
  // new window. Deliberately no input, focus, z-order or clipboard calls.
  public static class Native {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] public static extern bool GetCursorPos(out POINT p);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
    [DllImport("kernel32.dll")] public static extern uint WTSGetActiveConsoleSessionId();
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool GetNamedPipeServerProcessId(IntPtr pipe, out uint pid);

    // The process id of the server end of this connected pipe, or 0 when Windows cannot say.
    public static uint ServerPidOf(Microsoft.Win32.SafeHandles.SafePipeHandle pipe) {
      bool added = false;
      try {
        pipe.DangerousAddRef(ref added);
        uint pid;
        return GetNamedPipeServerProcessId(pipe.DangerousGetHandle(), out pid) ? pid : 0;
      } finally { if (added) pipe.DangerousRelease(); }
    }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, System.Text.StringBuilder s, int n);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, System.Text.StringBuilder s, int n);
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);

    public static string ClassOf(IntPtr h) { var s = new System.Text.StringBuilder(256); GetClassNameW(h, s, 256); return s.ToString(); }
    public static string TitleOf(IntPtr h) { var s = new System.Text.StringBuilder(512); GetWindowTextW(h, s, 512); return s.ToString(); }

    // The visible top-level app window of pid, skipping the console window a debug build owns.
    public static IntPtr AppWindowOf(int pid) {
      IntPtr found = IntPtr.Zero;
      EnumWindows((h, l) => {
        uint p; GetWindowThreadProcessId(h, out p);
        if (p != pid || !IsWindowVisible(h)) return true;
        string c = ClassOf(h);
        if (c == "ConsoleWindowClass" || c == "PseudoConsoleWindow" || c.StartsWith("CASCADIA_")) return true;
        found = h; return false;
      }, IntPtr.Zero);
      return found;
    }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct STARTUPINFO {
      public int cb; public string lpReserved, lpDesktop, lpTitle;
      public int dwX, dwY, dwXSize, dwYSize, dwXCountChars, dwYCountChars, dwFillAttribute, dwFlags;
      public short wShowWindow, cbReserved2; public IntPtr lpReserved2, hStdInput, hStdOutput, hStdError;
    }
    [StructLayout(LayoutKind.Sequential)]
    struct PROCESS_INFORMATION { public IntPtr hProcess, hThread; public int dwProcessId, dwThreadId; }
    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern bool CreateProcessW(string app, System.Text.StringBuilder cmd, IntPtr pa, IntPtr ta,
      bool inherit, uint flags, IntPtr env, string cwd, ref STARTUPINFO si, out PROCESS_INFORMATION pi);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);

    // Starts exe with SW_SHOWNOACTIVATE as its first show command and returns its process id.
    public static int StartWithoutActivation(string exe, string cwd) {
      var si = new STARTUPINFO(); si.cb = Marshal.SizeOf(typeof(STARTUPINFO));
      si.dwFlags = 0x1; si.wShowWindow = 4;
      PROCESS_INFORMATION pi;
      var cmd = new System.Text.StringBuilder("\"" + exe + "\"");
      if (!CreateProcessW(exe, cmd, IntPtr.Zero, IntPtr.Zero, false, 0, IntPtr.Zero, cwd, ref si, out pi))
        throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
      CloseHandle(pi.hThread); CloseHandle(pi.hProcess);
      return pi.dwProcessId;
    }
  }
}
"@
}

# Text a test script must not contain. Each entry is a regex and the reason it is refused.
$script:ForbiddenPatterns = [ordered]@{
    'SendKeys|SendWait'                          = 'desktop-wide keystrokes'
    'SendInput|keybd_event|mouse_event'          = 'desktop-wide input'
    'SetCursorPos|Cursor\]::Position'            = 'moves the pointer'
    'SetForegroundWindow|BringWindowToTop|SwitchToThisWindow|SetActiveWindow|AttachThreadInput|AllowSetForegroundWindow|AppActivate' = 'brings a window to the foreground'
    '\.SetFocus\s*\('                            = 'moves keyboard focus (UI Automation SetFocus activates the window)'
    '\bShowWindow\b|SetWindowPos|\.Activate\s*\(' = 'shows, raises or activates a window'
    'PostMessage|SendMessage'                    = 'window messages (input injection)'
    'CopyFromScreen|BitBlt|GetDC\s*\(\s*(0|\[IntPtr\]::Zero)' = 'screen copy instead of a capture by window handle'
    'Clipboard'                                  = 'the clipboard'
    'CloseMainWindow'                            = 'closing the window hides Musicat to the tray'
}
# The instance pipe's protocol version (crates/cli/src/wire.rs VERSION).
$script:WireVersion = 2
# Written before closing a connection the helper refuses. Musicat reads a connection that closes
# without a line as an empty launch handover and shows its window (single.rs serve, main.rs
# follow); this line is an envelope of protocol version 0, which it answers with a version
# failure and nothing else. Pinned by a test in crates/cli/src/wire.rs.
$script:AbandonLine = '{"v":0,"body":null}'
$script:Launched = @{}
# Patterns verified not to raise the Musicat window, which may run on the normal desktop. Empty
# until a GPUI build passes Test-BackgroundSafety.ps1 for a pattern; add it here only then.
$script:BackgroundSafePatterns = @()

function Test-GuiSafetyText {
    <# Returns one line per forbidden API that $Text names, or nothing when it is clean. #>
    param([Parameter(Mandatory)][AllowEmptyString()][string]$Text, [string]$Source = '<inline>')
    $lines = $Text -split "`r?`n"
    for ($i = 0; $i -lt $lines.Count; $i++) {
        foreach ($p in $script:ForbiddenPatterns.Keys) {
            if ($lines[$i] -match $p) { '{0}:{1}: {2} ({3})' -f $Source, ($i + 1), $Matches[0], $script:ForbiddenPatterns[$p] }
        }
    }
}

function Test-GuiSafetyFile {
    <# Lints script files for forbidden APIs. Returns the findings; empty means safe. #>
    param([Parameter(Mandatory)][string[]]$Path)
    foreach ($f in (Get-ChildItem -Path $Path -Recurse -File -Include *.ps1, *.psm1, *.psd1, *.cs)) {
        if ($f.FullName -eq $PSCommandPath) { continue }
        Test-GuiSafetyText -Text (Get-Content -Raw -LiteralPath $f.FullName) -Source $f.FullName
    }
}

function Assert-CallerIsSafe {
    # Lints the full text of every script and inline command on the call stack, so a test that
    # names a forbidden API is refused before it touches Musicat.
    $seen = @{}
    foreach ($frame in Get-PSCallStack) {
        if ($frame.ScriptName -eq $PSCommandPath) { continue }
        $text = $null
        try { $text = $frame.Position.StartScriptPosition.GetFullScript() } catch {}
        if (-not $text -and $frame.ScriptName) { $text = Get-Content -Raw -LiteralPath $frame.ScriptName }
        if (-not $text -or $seen.ContainsKey($text)) { continue }
        $seen[$text] = $true
        $found = @(Test-GuiSafetyText -Text $text -Source ($frame.ScriptName ?? '<inline command>'))
        if ($found.Count) {
            throw "Refused: this test names APIs that are not background-safe. Use the MusicatGuiTest helpers instead.`n" + ($found -join "`n")
        }
    }
}

function Get-ForegroundProcessId {
    $pid_ = [uint32]0
    $null = [MusicatGui.Native]::GetWindowThreadProcessId([MusicatGui.Native]::GetForegroundWindow(), [ref]$pid_)
    [int]$pid_
}

function Assert-NotForeground {
    # Throws when the Musicat test instance has become the foreground window. Nothing here should
    # cause that, so it means the app raised itself in response to an action; the run stops.
    param($Test, [string]$After)
    if ($Test.IsolationVerified) { return }
    if ((Get-ForegroundProcessId) -eq $Test.ProcessId) {
        $fg = [MusicatGui.Native]::GetForegroundWindow()
        $which = if ($fg -eq $Test.Hwnd) { 'the Musicat app window' } else { "another Musicat window (class $([MusicatGui.Native]::ClassOf($fg)))" }
        throw "SAFETY: $which became the foreground window after '$After'. Stopping."
    }
}

function Test-MusicatIsolation {
    <#
    Verifies that this process runs in the isolated Windows environment configured for GUI
    actions, and that the target Musicat instance runs in the same session. The configuration is
    a JSON file named by $env:MUSICAT_GUI_ISOLATION, kept in the isolated environment itself:
      { "kind": "vm" | "sandbox" | "session", "computerName": "...", "userName": "..." }
    The file only says what to expect; each kind is checked against facts of the machine, so a
    file copied onto the normal desktop does not pass. Returns Verified and the reason.
    #>
    param([int]$TargetProcessId)
    $no = { param($why) [pscustomobject]@{ Verified = $false; Detail = "isolation not verified: $why" } }
    $path = $env:MUSICAT_GUI_ISOLATION
    if (-not $path) { return & $no 'no isolated environment is configured (MUSICAT_GUI_ISOLATION is unset)' }
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { return & $no "the configuration '$path' does not exist" }
    $repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
    if ((Resolve-Path -LiteralPath $path).Path.StartsWith($repo, [StringComparison]::OrdinalIgnoreCase)) {
        return & $no 'the configuration lives in the repository, not in the isolated environment'
    }
    try { $cfg = Get-Content -Raw -LiteralPath $path | ConvertFrom-Json } catch { return & $no 'the configuration is not valid JSON' }
    $field = { param($n) $f = $cfg.PSObject.Properties[$n]; if ($f) { [string]$f.Value } else { '' } }
    $kind = & $field 'kind'; $computer = & $field 'computerName'; $user = & $field 'userName'
    if (-not $computer -or -not $user) { return & $no 'the configuration needs computerName and userName' }
    if ($env:COMPUTERNAME -ne $computer) { return & $no "this computer is '$env:COMPUTERNAME', the configuration expects '$computer'" }
    if ($env:USERNAME -ne $user) { return & $no "this account is '$env:USERNAME', the configuration expects '$user'" }
    $mine = (Get-Process -Id $PID).SessionId
    switch ($kind) {
        'vm' {
            $cs = Get-CimInstance Win32_ComputerSystem
            $sig = "$($cs.Manufacturer) $($cs.Model)"
            if ($sig -notmatch 'Virtual Machine|VMware|VirtualBox|KVM|QEMU|Xen|Parallels') { return & $no "this machine reports '$sig', not a virtual machine" }
        }
        'sandbox' {
            if ($env:USERNAME -ne 'WDAGUtilityAccount') { return & $no 'this is not a Windows Sandbox account' }
        }
        'session' {
            $console = [MusicatGui.Native]::WTSGetActiveConsoleSessionId()
            if ($mine -eq $console) { return & $no "this runs in console session $console, the desktop in use" }
        }
        default { return & $no "unknown kind '$kind' (vm, sandbox or session)" }
    }
    if ($TargetProcessId) {
        $theirs = (Get-Process -Id $TargetProcessId -ErrorAction Stop).SessionId
        if ($theirs -ne $mine) { return & $no "Musicat pid $TargetProcessId runs in session $theirs, this test in session $mine" }
    }
    [pscustomobject]@{ Verified = $true; Detail = "isolated $kind '$computer' as '$user', session $mine" }
}

function Connect-MusicatTest {
    <#
    Attaches to the already-running Musicat test instance with this process id and returns the
    handle every other helper takes. -IsolatedSession asks for UI Automation actions; they are
    allowed only when Test-MusicatIsolation verifies the environment. Refuses when the calling
    script names a forbidden API.
    #>
    param([Parameter(Mandatory)][int]$ProcessId, [switch]$IsolatedSession)
    Assert-CallerIsSafe
    $proc = Get-Process -Id $ProcessId -ErrorAction Stop
    if ($proc.ProcessName -ne 'sonora') { throw "Pid $ProcessId is '$($proc.ProcessName)', not a Musicat (sonora) instance." }
    $isolation = if ($IsolatedSession) { Test-MusicatIsolation -TargetProcessId $ProcessId } else { [pscustomobject]@{ Verified = $false; Detail = 'normal desktop: -IsolatedSession was not requested' } }
    $hwnd = [MusicatGui.Native]::AppWindowOf($ProcessId)
    if ($hwnd -eq [IntPtr]::Zero) { throw "Musicat pid $ProcessId has no visible main window (hidden to the tray?). Not showing it." }
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
    [pscustomobject]@{
        PSTypeName = 'MusicatGui.Test'; ProcessId = $ProcessId; Hwnd = $hwnd; Root = $root
        Class = [MusicatGui.Native]::ClassOf($hwnd); ExePath = $proc.Path
        IsolationRequested = [bool]$IsolatedSession; IsolationVerified = $isolation.Verified; IsolationDetail = $isolation.Detail
    }
}

function Start-MusicatTest {
    <#
    Launches a test build and connects to it, only in a verified isolated environment. On the
    normal desktop it is Blocked: a debug build shares one instance pipe and one profile folder
    with the person's own Musicat, so a second launch hands over to their session and can raise
    it, and there is no way to quit without input. Start the test instance yourself and pass its
    -ProcessId to Connect-MusicatTest. Reads Musicat backend settings from -EnvFile into this
    process's environment for the child, never printing them.
    #>
    param([Parameter(Mandatory)][string]$ExePath, [string]$WorkingDirectory = (Split-Path $ExePath), [string]$EnvFile)
    Assert-CallerIsSafe
    $isolation = Test-MusicatIsolation
    if (-not $isolation.Verified) {
        throw "Blocked: automatic launch is disabled on the normal desktop ($($isolation.Detail)). Start the test instance yourself and connect with -ProcessId."
    }
    $running = @(Get-CimInstance Win32_Process -Filter "Name='sonora.exe'" | Where-Object { $_.ExecutablePath -like '*\debug\sonora.exe' })
    if ($running.Count) { throw "A debug Musicat instance is already running (pid $($running.ProcessId -join ', ')). Connect to it instead." }
    if ($EnvFile) {
        foreach ($line in Get-Content -LiteralPath $EnvFile) {
            if ($line -match '^VITE_MUSICAT_SUPABASE_URL=(.+)$') { $env:MUSICAT_SUPABASE_URL = $Matches[1].Trim() }
            if ($line -match '^VITE_MUSICAT_SUPABASE_KEY=(.+)$') { $env:MUSICAT_SUPABASE_KEY = $Matches[1].Trim() }
        }
    }
    $before = Get-ForegroundProcessId
    $id = [MusicatGui.Native]::StartWithoutActivation($ExePath, $WorkingDirectory)
    $script:Launched[$id] = $true
    $deadline = (Get-Date).AddSeconds(30)
    while ((Get-Date) -lt $deadline -and [MusicatGui.Native]::AppWindowOf($id) -eq [IntPtr]::Zero) { Start-Sleep -Milliseconds 250 }
    $test = Connect-MusicatTest -ProcessId $id -IsolatedSession
    if ((Get-ForegroundProcessId) -eq $id -and $before -ne $id) {
        Write-Warning "Musicat took the foreground at launch despite SW_SHOWNOACTIVATE."
    }
    $test
}

function Stop-MusicatTest {
    <# Ends a test instance that Start-MusicatTest launched here, in a verified isolated environment. Refuses any other. #>
    param([Parameter(Mandatory)]$Test)
    if (-not (Test-MusicatIsolation -TargetProcessId $Test.ProcessId).Verified) {
        throw "Blocked: automatic shutdown is disabled on the normal desktop; leaving pid $($Test.ProcessId) running."
    }
    if (-not $script:Launched.ContainsKey($Test.ProcessId)) {
        throw "Pid $($Test.ProcessId) was not launched by Start-MusicatTest here; leaving it running."
    }
    Stop-Process -Id $Test.ProcessId
    $script:Launched.Remove($Test.ProcessId)
}

function Find-MusicatElement {
    <# Finds controls of the test window by name and optional control type ('Button', 'Edit', ...). #>
    param([Parameter(Mandatory)]$Test, [string]$Name, [string]$ControlType)
    $A = [System.Windows.Automation.AutomationElement]
    $conds = @()
    if ($Name) { $conds += New-Object System.Windows.Automation.PropertyCondition($A::NameProperty, $Name) }
    if ($ControlType) {
        $ct = [System.Windows.Automation.ControlType].GetField($ControlType).GetValue($null)
        $conds += New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, $ct)
    }
    $cond = switch ($conds.Count) {
        0 { [System.Windows.Automation.Condition]::TrueCondition }
        1 { $conds[0] }
        default { [System.Windows.Automation.AndCondition]::new([System.Windows.Automation.Condition[]]$conds) }
    }
    @($Test.Root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond))
}

function Invoke-MusicatAction {
    <#
    Drives one control through a UI Automation pattern, then polls -Verify (a script block given
    the test handle) until it returns $true. Returns Passed, Blocked (control missing, pattern
    unsupported, or no verified effect: needs an isolated session) — never a fallback.
    #>
    param(
        [Parameter(Mandatory)]$Test,
        [Parameter(Mandatory)][string]$Name,
        [string]$ControlType,
        [int]$Index = 0,
        [Parameter(Mandatory)][ValidateSet('Invoke', 'Value', 'Toggle', 'SelectionItem', 'Expand', 'Collapse', 'ScrollDown', 'ScrollUp')][string]$Pattern,
        [string]$Value,
        [Parameter(Mandatory)][scriptblock]$Verify,
        [double]$TimeoutSec = 5
    )
    $label = "$Pattern '$Name'" + $(if ($ControlType) { " [$ControlType]" } else { '' }) + $(if ($Index) { " #$Index" } else { '' })
    $result = { param($s, $d) [pscustomobject]@{ Action = $label; Status = $s; Detail = $d } }
    Assert-NotForeground $Test 'before the action'
    $els = @(Find-MusicatElement -Test $Test -Name $Name -ControlType $ControlType)
    if ($els.Count -le $Index) { return & $result 'Blocked' 'control not found in the test window' }
    $el = $els[$Index]
    $id = switch ($Pattern) {
        'Invoke' { [System.Windows.Automation.InvokePattern]::Pattern }
        'Value' { [System.Windows.Automation.ValuePattern]::Pattern }
        'Toggle' { [System.Windows.Automation.TogglePattern]::Pattern }
        'SelectionItem' { [System.Windows.Automation.SelectionItemPattern]::Pattern }
        { $_ -in 'Expand', 'Collapse' } { [System.Windows.Automation.ExpandCollapsePattern]::Pattern }
        { $_ -in 'ScrollDown', 'ScrollUp' } { [System.Windows.Automation.ScrollPattern]::Pattern }
    }
    $obj = $null
    if (-not $el.TryGetCurrentPattern($id, [ref]$obj)) {
        return & $result 'Blocked' "control does not support the UI Automation $Pattern pattern; needs an isolated session"
    }
    $kind = $Pattern -replace '^(Expand|Collapse)$', 'ExpandCollapse' -replace '^Scroll(Down|Up)$', 'Scroll'
    if (-not $Test.IsolationVerified -and $kind -notin $script:BackgroundSafePatterns) {
        return & $result 'Blocked' "UI Automation $kind can raise the Musicat window, so it runs only in a verified isolated environment; $($Test.IsolationDetail)"
    }
    try {
        switch ($Pattern) {
            'Invoke' { $obj.Invoke() }
            'Value' { $obj.SetValue($Value) }
            'Toggle' { $obj.Toggle() }
            'SelectionItem' { $obj.Select() }
            'Expand' { $obj.Expand() }
            'Collapse' { $obj.Collapse() }
            'ScrollDown' { $obj.ScrollVertical([System.Windows.Automation.ScrollAmount]::LargeIncrement) }
            'ScrollUp' { $obj.ScrollVertical([System.Windows.Automation.ScrollAmount]::LargeDecrement) }
        }
    } catch {
        Assert-NotForeground $Test $label
        return & $result 'Blocked' "the $Pattern call failed: $($_.Exception.Message); needs an isolated session"
    }
    $deadline = (Get-Date).AddSeconds($TimeoutSec)
    do {
        Start-Sleep -Milliseconds 200
        Assert-NotForeground $Test $label
        if (& $Verify $Test) { return & $result 'Passed' 'verified' }
    } while ((Get-Date) -lt $deadline)
    & $result 'Blocked' "the $Pattern call returned but the app state did not change as verified; not retried by other means; needs an isolated session"
}

function ConvertTo-MusicatRequest {
    <#
    Builds the instance-pipe request body for a CLI command, as the JSON that crates/cli/src/wire.rs
    reads, and says whether it changes app state. Returns $null for a command this helper does not
    speak; those are not sent at all. The shapes are pinned by a test in wire.rs.
    #>
    param([Parameter(Mandatory)][string]$Command, [string[]]$Arguments = @())
    $arg = if ($Arguments.Count) { $Arguments[0] } else { $null }
    if ($Arguments.Count -gt 1) { return $null }
    $onOff = { param($v) if ($v -in 'on', 'off', 'toggle') { '"' + $v + '"' } }
    $body = switch ($Command) {
        'current' { if ($null -eq $arg) { '"current-track"' } }
        'play' { if ($null -eq $arg) { '"play"' } }
        'pause' { if ($null -eq $arg) { '"pause"' } }
        'toggle' { if ($null -eq $arg) { '"toggle"' } }
        'next' { if ($null -eq $arg) { '"next"' } }
        'prev' { if ($null -eq $arg) { '"previous"' } }
        'seek' { if ($arg -match '^\d{1,3}$' -and [int]$arg -le 100) { '{"seek":' + [int]$arg + '}' } }
        'volume' {
            if ($null -eq $arg) { '{"volume":null}' }
            elseif ($arg -match '^\d{1,3}$' -and [int]$arg -le 100) { '{"volume":{"to":' + [int]$arg + '}}' }
            elseif ($arg -match '^[+-]\d{1,3}$' -and [math]::Abs([int]$arg) -le 100) { '{"volume":{"by":' + [int]$arg + '}}' }
        }
        { $_ -in 'mute', 'shuffle' } {
            if ($null -eq $arg) { '{"' + $Command + '":null}' }
            elseif ($v = & $onOff $arg) { '{"' + $Command + '":' + $v + '}' }
        }
        'repeat' {
            if ($null -eq $arg) { '{"repeat":null}' }
            elseif ($arg -in 'off', 'all', 'one') { '{"repeat":"' + $arg + '"}' }
        }
    }
    if (-not $body) { return $null }
    [pscustomobject]@{ Body = '{"playback":' + $body + '}'; Changes = ($null -ne $arg -or $Command -in 'play', 'pause', 'toggle', 'next', 'prev') }
}

function Send-MusicatPipeRequest {
    <#
    Sends one request over the named pipe and returns the reply, but only after Windows reports
    that the server end of this very connection is $ExpectedPid. The check and the request share
    one connection, so a reconnect to another server cannot slip between them. When the server
    pid differs, cannot be read, or the connection drops before the request is written, the result
    is Blocked and no request is sent; a refused connection that is still open gets the inert
    $AbandonLine, so the server does not take the empty close for a launch handover and raise its
    window. -ServerPidOf replaces the pid lookup in tests.
    #>
    param([Parameter(Mandatory)][string]$PipeName, [Parameter(Mandatory)][int]$ExpectedPid,
        [Parameter(Mandatory)][string]$Body, [int]$TimeoutMs = 3000, [scriptblock]$ServerPidOf)
    $result = { param($status, $detail, $server, $reply) [pscustomobject]@{ Status = $status; Detail = $detail; ServerPid = $server; Reply = $reply } }
    $abandon = { param($status, $detail, $server)
        try {
            $line = [System.Text.Encoding]::UTF8.GetBytes($script:AbandonLine + "`n")
            $pipe.Write($line, 0, $line.Length); $pipe.Flush()
            $answer = [System.IO.StreamReader]::new($pipe, [System.Text.Encoding]::UTF8, $false, 1024, $true).ReadLineAsync()
            $null = $answer.Wait(1000)
        } catch { $detail += '; the inert closing line could not be written' }
        & $result $status $detail $server $null
    }
    $pipe = [System.IO.Pipes.NamedPipeClientStream]::new('.', $PipeName, [System.IO.Pipes.PipeDirection]::InOut)
    try {
        try { $pipe.Connect($TimeoutMs) } catch { return & $result 'Blocked' "cannot connect to pipe '$PipeName': $($_.Exception.Message); nothing sent" 0 $null }
        $server = try { if ($ServerPidOf) { [int](& $ServerPidOf $pipe) } else { [int][MusicatGui.Native]::ServerPidOf($pipe.SafePipeHandle) } } catch { 0 }
        if (-not $server) { return & $abandon 'Blocked' "the server pid of pipe '$PipeName' could not be verified; nothing sent" 0 }
        if ($server -ne $ExpectedPid) { return & $abandon 'Blocked' "pipe '$PipeName' is served by pid $server, not the selected test pid $ExpectedPid; nothing sent" $server }
        if (-not $pipe.IsConnected) { return & $result 'Blocked' "the connection dropped after the pid check; nothing sent" $server $null }
        $bytes = [System.Text.Encoding]::UTF8.GetBytes('{"v":' + $script:WireVersion + ',"body":' + $Body + "}`n")
        try { $pipe.Write($bytes, 0, $bytes.Length); $pipe.Flush() }
        catch { return & $result 'Blocked' "the connection dropped before the request was written: $($_.Exception.Message)" $server $null }
        $reader = [System.IO.StreamReader]::new($pipe, [System.Text.Encoding]::UTF8, $false, 4096, $true)
        $read = $reader.ReadLineAsync()
        if (-not $read.Wait($TimeoutMs) -or $null -eq $read.Result) { return & $result 'Failed' 'the request was sent but no reply came' $server $null }
        $reply = try { $read.Result | ConvertFrom-Json -Depth 20 } catch { $null }
        if ($null -eq $reply -or $reply.v -ne $script:WireVersion) { return & $result 'Failed' "unexpected reply: $($read.Result)" $server $null }
        & $result 'Sent' 'verified server pid, request sent and answered' $server $reply.body
    } finally { $pipe.Dispose() }
}

function Invoke-MusicatCli {
    <#
    Runs one remote command on the selected test instance over its instance pipe, without
    launching the sonora executable: the executable connects to whichever process owns the shared
    pipe name, so it cannot target a process. Each command is sent by Send-MusicatPipeRequest after
    the server pid on the same connection matches the test pid. A command that changes app state
    needs -Verify (a script block given the test handle), is polled until it holds, and returns
    Passed or Failed. Reads return Passed with the Value. Anything else is Blocked, unsent.
    #>
    param([Parameter(Mandatory)]$Test, [Parameter(Mandatory)][string]$Command, [string[]]$Arguments = @(),
        [scriptblock]$Verify, [double]$TimeoutSec = 5, [string]$PipeName)
    $label = "cli $Command $Arguments".Trim()
    $out = { param($status, $detail, $value, $server) [pscustomobject]@{ Action = $label; Status = $status; Detail = $detail; Value = $value; ServerPid = $server } }
    $request = ConvertTo-MusicatRequest -Command $Command -Arguments $Arguments
    if (-not $request) { return & $out 'Blocked' "'$label' is not a command the pid-checked pipe client speaks; nothing sent" $null 0 }
    if ($request.Changes -and -not $Verify) { throw "'$label' changes app state; pass -Verify to check the result." }
    if (-not $PipeName) { $PipeName = if ($Test.ExePath -like '*\debug\*') { 'musicat-prototype-dev.sock' } else { 'musicat-prototype.sock' } }
    Assert-NotForeground $Test "before $label"
    $sent = Send-MusicatPipeRequest -PipeName $PipeName -ExpectedPid $Test.ProcessId -Body $request.Body
    if ($sent.Status -ne 'Sent') { return & $out $sent.Status $sent.Detail $null $sent.ServerPid }
    $body = $sent.Reply
    if ($body -isnot [string] -and $body.PSObject.Properties['failed']) { return & $out 'Failed' "Musicat refused it: $($body.failed | ConvertTo-Json -Compress)" $null $sent.ServerPid }
    $value = if ($body -isnot [string] -and $body.PSObject.Properties['value']) { $body.value.PSObject.Properties | Select-Object -First 1 -ExpandProperty Value } else { $null }
    if (-not $request.Changes) { return & $out 'Passed' 'read' $value $sent.ServerPid }
    $deadline = (Get-Date).AddSeconds($TimeoutSec)
    do {
        Start-Sleep -Milliseconds 200
        Assert-NotForeground $Test $label
        if (& $Verify $Test) { return & $out 'Passed' 'verified' $value $sent.ServerPid }
    } while ((Get-Date) -lt $deadline)
    & $out 'Failed' 'the command was answered but the app state did not change as verified' $value $sent.ServerPid
}

function Save-MusicatScreenshot {
    <#
    Captures the test window by its handle with PrintWindow (PW_RENDERFULLCONTENT), which works
    while the window is covered and never touches the desktop. Validates that the image is not
    blank. When it is not usable the result is Unavailable and the caller carries on with the
    checks that do not need it.
    #>
    param([Parameter(Mandatory)]$Test, [Parameter(Mandatory)][string]$Path)
    $h = $Test.Hwnd
    if (-not [MusicatGui.Native]::IsWindowVisible($h)) { return [pscustomobject]@{ Status = 'Unavailable'; Method = $null; Detail = 'window hidden; not showing it' } }
    if ([MusicatGui.Native]::IsIconic($h)) { return [pscustomobject]@{ Status = 'Unavailable'; Method = $null; Detail = 'window minimized; not restoring it' } }
    $r = New-Object MusicatGui.Native+RECT
    $null = [MusicatGui.Native]::GetWindowRect($h, [ref]$r)
    $w = $r.Right - $r.Left; $hh = $r.Bottom - $r.Top
    $bmp = New-Object System.Drawing.Bitmap $w, $hh
    try {
        $g = [System.Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc()
        $ok = [MusicatGui.Native]::PrintWindow($h, $dc, 2)
        $g.ReleaseHdc($dc); $g.Dispose()
        $colors = @{}
        for ($y = 0; $y -lt $hh; $y += 9) { for ($x = 0; $x -lt $w; $x += 9) { $colors[$bmp.GetPixel($x, $y).ToArgb()] = 1 } }
        if ($ok -and $colors.Count -ge 16) {
            $bmp.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png)
            return [pscustomobject]@{ Status = 'Passed'; Method = 'PrintWindow'; Detail = "${w}x$hh, $($colors.Count) sampled colors"; Path = $Path }
        }
        $why = "PrintWindow returned $ok with $($colors.Count) sampled colors (blank)"
    } finally { $bmp.Dispose() }
    # No other capture backend: an unusable PrintWindow result is reported, never replaced by a
    # screen copy or by raising the window.
    [pscustomobject]@{ Status = 'Unavailable'; Method = $null; Detail = $why }
}

Export-ModuleMember -Function Connect-MusicatTest, Start-MusicatTest, Stop-MusicatTest, Find-MusicatElement,
    Invoke-MusicatAction, Invoke-MusicatCli, ConvertTo-MusicatRequest, Send-MusicatPipeRequest, Save-MusicatScreenshot, Test-MusicatIsolation, Test-GuiSafetyText, Test-GuiSafetyFile, Get-ForegroundProcessId
