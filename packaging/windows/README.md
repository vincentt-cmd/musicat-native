# Musicat Windows installer

The installer is `Musicat-Setup.exe`, built by Inno Setup from [`sonora.iss`](sonora.iss) with Musicat's own permanent identity (never change its `AppId`). The executable is built as `sonora.exe` and installed as `musicat.exe`.

## Packaging

The GitHub Actions workflows are the reference for packaging: each installs Inno Setup and runs `ISCC.exe` on `sonora.iss`, setting the `SONORA_*` variables it reads.

- [`ci.yml`](../../.github/workflows/ci.yml): the `install Inno Setup` and `build the Windows installer` steps of the `windows` job, which run only when the repository variable `MUSICAT_INSTALLER` is `true`.
- [`release.yml`](../../.github/workflows/release.yml): the `windows` job (when `MUSICAT_RELEASES` is `true`), which also signs the executable and the installer when a signing policy applies.

## Required configuration: the project, at compile time

The app reads `MUSICAT_SUPABASE_URL` (`https://<project-ref>.supabase.co`) and `MUSICAT_SUPABASE_KEY` (the project's **publishable** key, `sb_publishable_…`) from its environment when it runs, and otherwise uses the values compiled in when they were set while `cargo build` ran (`option_env!` in `crates/musicat/src/auth.rs`). Launching with them set is enough for that run, for example to point at the local stack, but a build to hand out must have them compiled in so that it signs in without anyone setting variables; without either, a new sign-in fails with "MUSICAT_SUPABASE_URL is not set". Setting them only while packaging does not embed them.

Only the publishable key may go in. Never put the service-role key (`sb_secret_…` or a `service_role` JWT), a database password or connection string, or any account credentials into a build's environment; the app refuses an `sb_secret_` key.

Neither workflow sets these variables or checks the executable for them, and Inno Setup packages whatever executable it is given. Before handing out an installer, check that:

- the executable contains the intended project's URL (`https://<project-ref>.supabase.co`) and its publishable key (`sb_publishable_…`), and contains neither `sb_secret_` nor `service_role`;
- a fresh install, on a profile with no saved Musicat session and with `MUSICAT_SUPABASE_URL` and `MUSICAT_SUPABASE_KEY` both unset (so they cannot mask what was compiled in), reaches the sign-in screen and signs in with only an email and a password;
- the installer's SHA-256 is recorded next to where it is shared.
