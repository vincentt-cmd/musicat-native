<div align="center">
  
# Musicat

**A desktop music player for Windows, macOS, and Linux. Follow along with synced lyrics or download albums and playlists for offline listening.**

[![CI](https://img.shields.io/github/actions/workflow/status/vincentt-cmd/musicat-native/ci.yml?branch=main&style=flat-square&label=CI&labelColor=0d0d10&logo=githubactions&logoColor=white)](https://github.com/vincentt-cmd/musicat-native/actions/workflows/ci.yml)
[![Platforms](https://img.shields.io/badge/platforms-Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-2ec4b6?style=flat-square&labelColor=0d0d10)](#run-locally)
[![License](https://img.shields.io/badge/license-GPL--3.0--or--later-534dff?style=flat-square&labelColor=0d0d10)](./COPYING)

</div>

## Run locally

- **Windows** — Install Rust with rustup and the **Desktop development with C++** workload in Visual Studio Build Tools. Open Developer PowerShell.
- **macOS** — Install Xcode and Rust with rustup.
- **Linux** — From the repository root, run `nix develop` to load the toolchain and native dependencies.

From the repository root, build and launch Musicat with:

```sh
cargo run --locked --release --package sonora
```

Every build signs in to the official Musicat account and API, so no sign-in setup is needed to build. To point one run at another Musicat application or API, set `MUSICAT_CLIENT_ID` or `MUSICAT_API_URL` before launching it.

## License

Musicat is based on [Sonora](https://github.com/sonorahq/sonora), Copyright (C) 2026 Sonora Contributors, and is licensed under the [GNU General Public License, version 3 or later](COPYING). Bundled fonts, icons, and dependencies keep their own licenses, listed in [third-party notices](docs/THIRD-PARTY.md).
