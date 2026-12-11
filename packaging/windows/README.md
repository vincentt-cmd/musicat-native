# Building the Musicat Windows installer

The installer is `Musicat-Setup.exe`: Inno Setup, with Musicat's own permanent identity (see `sonora.iss`; never change its `AppId`).

## Required configuration: the project, at compile time

A build only knows which Musicat project to sign in to if these two variables are set **while `cargo build` runs**. They are compiled into the executable (`option_env!` in `crates/musicat/src/auth.rs`):

| Variable | Value |
|---|---|
| `MUSICAT_SUPABASE_URL` | the project address, `https://<project-ref>.supabase.co` |
| `MUSICAT_SUPABASE_KEY` | the project's **publishable** key, `sb_publishable_…` (Supabase dashboard > Project Settings > API Keys) |

Without them, a session saved by another build still opens, but **a new sign-in fails** with "MUSICAT_SUPABASE_URL is not set". Setting them only when the installer is packaged, or when the app is launched, is too late. Nothing in the packaging step checks this: Inno Setup packages whatever executable it is given, so run the checks below before handing an installer out.

Only the publishable key may go in. It is public by design: every request names itself with it, and row-level security decides what it can reach. Never put the service-role key (`sb_secret_…` or a `service_role` JWT), a database password or connection string, or any account's email, password or tokens into the environment of a build. The app refuses an `sb_secret_` key. At run time, the same two variables in the environment override what was compiled in, for example to point a run at the local stack.

## Build (Windows, PowerShell, from the repository root)

Needs the Rust toolchain from `rust-toolchain.toml` and Inno Setup 6 (`winget install --id JRSoftware.InnoSetup -e --scope user`).

First build the executable, with the project compiled in:

```powershell
$env:MUSICAT_SUPABASE_URL = "https://<project-ref>.supabase.co"
$env:MUSICAT_SUPABASE_KEY = "sb_publishable_..."
cargo build --release --locked -p sonora
```

Then package it the way `ci.yml` and `release.yml` do: set the variables `sonora.iss` reads and run Inno Setup's `ISCC.exe` on it directly. `SONORA_ARCH` and `SONORA_SETUP` have no default; `SONORA_BUILD_METADATA` is optional (left unset, the installer carries no `sonora-build.json`).

```powershell
New-Item -ItemType Directory -Force dist | Out-Null
$env:SONORA_VERSION = "0.52.0"
$env:SONORA_EXE = (Resolve-Path "target\release\sonora.exe").Path
$env:SONORA_DIST = (Resolve-Path "dist").Path
$env:SONORA_ARCH = "x64compatible"
$env:SONORA_SETUP = "Musicat-Setup"
& "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" "packaging\windows\sonora.iss"
# -> dist\Musicat-Setup.exe
```

A per-user `winget` install puts `ISCC.exe` under `%LOCALAPPDATA%\Programs\Inno Setup 6`; a machine-wide one (as on CI) under `${env:ProgramFiles(x86)}\Inno Setup 6`.

The executable is still built as `target\release\sonora.exe`. The installer installs it as `musicat.exe`.

## Check before handing it out

- The executable carries the project: `Select-String -Path target\release\sonora.exe -Pattern "<project-ref>.supabase.co" -SimpleMatch -Quiet` returns `True`.
- It carries no secret: the same search for `sb_secret_` and `service_role` returns `False`.
- A fresh install, on a profile with no saved Musicat session, reaches the sign-in screen and signs in with only an email and a password.
- Record the installer's SHA-256 next to where it is shared.

## CI

`ci.yml` packages the installer only when the repository variable `MUSICAT_INSTALLER` is `true`; `release.yml` packages it in its `windows` job. Both run `ISCC.exe` directly and neither sets `MUSICAT_SUPABASE_URL` or `MUSICAT_SUPABASE_KEY` nor checks the executable for them. Before turning the CI installer on, give the Windows build step the same two values. The URL can be a repository variable; store the key as a repository variable or secret, but the publishable key only.
