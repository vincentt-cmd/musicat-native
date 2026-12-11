# Musicat

Musicat is a desktop music player for Windows, macOS, and Linux. Follow along with synced lyrics or download albums and playlists for offline listening.

![Musicat’s album view showing Sonder’s Too Late To Die Young](.github/screenshots/musicat-album.png)

## Run locally

- **Windows** — Install Rust with rustup and the **Desktop development with C++** workload in Visual Studio Build Tools. Open Developer PowerShell.
- **macOS** — Install Xcode and Rust with rustup.
- **Linux** — From the repository root, run `nix develop` to load the toolchain and native dependencies.

For a build with sign-in, set the [project configuration](packaging/windows/README.md#required-configuration-the-project-at-compile-time) before compiling.

From the repository root, build and launch Musicat with:

```sh
cargo run --locked --release --package sonora
```

## License

Musicat is based on [Sonora](https://github.com/sonorahq/sonora), Copyright (C) 2026 Sonora Contributors, and is licensed under the [GNU General Public License, version 3 or later](COPYING). Bundled fonts, icons, and dependencies keep their own licenses, listed in [third-party notices](docs/THIRD-PARTY.md).
