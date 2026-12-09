@AGENTS.md

For lyrics-related work, read `docs/research/lyrics/provider-integrations.md` before planning or implementation. Follow the Musicat lyrics research instructions in AGENTS.md and update the research handoff when significant findings are verified.

## Testing Musicat on Windows: background-safe by default

The person at the desktop keeps using VS Code, a browser and other apps while tests run. These rules are the default for every Windows test, and `scripts/windows-gui/` enforces them.

- Run builds, unit tests and integration tests from the terminal (`cargo build`, `cargo test`, `cargo clippy`). They never need the desktop.
- On the normal desktop, never bring a test window to the foreground, move the pointer, send desktop-wide clicks, keystrokes or scroll events, or use the clipboard. That rules out SendKeys, SendInput, `mouse_event`, `SetCursorPos`, `SetForegroundWindow`, UI Automation `SetFocus`, Ctrl+Q and `CloseMainWindow`. There is no fallback to any of them.
- On the normal desktop a test may only do three things, all through `scripts/windows-gui/MusicatGuiTest.psm1`:
  - Inspect the UI read-only: `Find-MusicatElement`.
  - Run remote CLI commands with `Invoke-MusicatCli`. It never launches `sonora.exe`, because that executable connects to whichever process owns the shared pipe name. Instead it speaks the instance pipe itself:
    - It asks Windows for the server PID of the connection and sends the request on that same connection only when the PID is the selected test instance's. A different PID, one that cannot be read, or a dropped connection gives `Blocked` with nothing sent. Before closing a refused connection it writes the inert line `{"v":0,"body":null}`, because Musicat reads a connection closed without a line as a launch handover and shows its window.
    - It speaks only `current`, `play`, `pause`, `toggle`, `next`, `prev`, `seek N`, `volume`, `mute`, `shuffle`, `repeat` and `quit`. Every other command (queue, playlists, search, provider, like, lyrics) is `Blocked` and unsent.
    - A command that changes state needs `-Verify`.
    - `quit` closes the test instance the way its own Quit does, so it saves the queue and settings first; verify it with `{ param($t) -not (Get-Process -Id $t.ProcessId -ErrorAction SilentlyContinue) }`. It is `Blocked` for the person's own Musicat. Never close a test instance with `Stop-Process`, which loses whatever it has not saved.
    - The JSON lines it writes are pinned by `the_windows_test_helper_lines_hold` in `crates/cli/src/wire.rs`.
  - Capture by window handle: `Save-MusicatScreenshot`, which uses PrintWindow and reports `Unavailable` when it cannot produce a usable image. There is no other capture backend: no CopyFromScreen, no desktop screenshot, no raising the window.
- Connect to an already-running test instance with `Connect-MusicatTest -ProcessId <pid>`. It targets that instance's app window by handle, never the console window of a debug build. The helpers only attach: they never launch Musicat, and stop only a named test instance, through `quit`. Start the test instance yourself, with its own `MUSICAT_INSTANCE=<name>` (lowercase letters, digits and dashes), and pass the same name as `Connect-MusicatTest -Instance <name>`. A named instance has its own folders, instance pipe and vault keychain entry, starts signed out, and never touches the person's queue, settings, sign-ins or launch-at-login entry. A debug build without the variable is the `dev` instance, which every session shares, so pick a name per session. `MUSICAT_INSTANCE=default` is the person's own Musicat: never use it for a test.
- UI Automation actions (`Invoke-MusicatAction`) can bring Musicat to the foreground: on the GPUI build tested on 2026-12-07, Invoke and Expand/Collapse did. They run only in an isolated Windows environment that `Test-MusicatIsolation` verifies.
  - `-IsolatedSession` only asks for isolation. Without it every action is Blocked.
  - Isolation is checked again for the handle's PID immediately before every action, and the foreground guard asks the same fresh check. A check that passed at connect time, or for an earlier action, never allows a later one.
  - The environment is described by a JSON file named by `MUSICAT_GUI_ISOLATION`, kept in that environment: `{ "kind": "vm" | "sandbox" | "session", "computerName": "...", "userName": "..." }`.
  - Each kind is checked against the machine:
    - `vm`: a virtual machine model.
    - `sandbox`: the Windows Sandbox account.
    - `session`: not the active console session.
  - The test and Musicat must run in the same session.
  - When the check fails, the action is Blocked before anything is sent. Report the case as blocked and carry on with the other tests.
- `Connect-MusicatTest` lints the calling script and refuses one that names a forbidden API. It is a lint against accidents, not a security boundary. Lint new test scripts with `pwsh scripts/windows-gui/Test-GuiSafety.ps1 <paths>`. It exits 0 when clean, 1 with findings and 2 when it cannot lint (the module does not import, a path is missing or a file cannot be read).
- After changing the pipe client, run `pwsh scripts/windows-gui/Test-CliPipeTargeting.ps1`. It needs no Musicat: disposable pipe servers that treat an empty close the way Musicat does cover a matching PID, a mismatched one, an unverifiable one and a dropped connection.
- After changing the isolation checks, run `pwsh scripts/windows-gui/Test-IsolationRecheck.ps1`. It needs no Musicat and no isolated environment: it drives `Invoke-MusicatAction` against stand-in UI Automation objects and checks that a handle connected as isolated is refused, with nothing sent, once isolation stops verifying.
- After changing the helpers or moving GPUI, rerun `pwsh scripts/windows-gui/Test-BackgroundSafety.ps1 -ProcessId <pid>`. It puts a disposable window over Musicat and checks that the window keeps focus and receives no input, and that the screenshot shows Musicat only. It also checks that an isolation flag or a copied configuration cannot unlock UI actions. Only add a pattern to `$BackgroundSafePatterns` after it is shown, in an isolated environment, to leave Musicat in the background.
