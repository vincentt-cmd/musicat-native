# Upstream SoundCloud branch: review

December 7, 2026. Read-only review of `sonorahq/sonora` `feat/soundcloud`. Nothing was merged,
checked out or built.

## Facts

- **Position:** tip `ef324ccb`, December 6, 2026, 55 commits from one author dated December 2 to
  6. It branched from `937de766`, is 17 commits behind upstream `main` and has no pull request.
- **Size:** 122 files, +12,080 / −625.
  - A new `crates/soundcloud` crate (+5,545).
  - Shared crates: `views` (+3,031, chiefly a comments panel), `state` (+2,181: comments,
    reposts, a captcha challenge), `music` (+514: a features map, `challenge`, new models), small
    edits to most other providers, `Cargo.toml`, `Cargo.lock`, i18n.
  - `engine` and `sound` are used unchanged.
- **Access:** SoundCloud's private `api-v2`, the API its own web player uses.
  - A `client_id` is scraped from soundcloud.com's scripts; the code itself calls this "the
    brittle half".
  - Sign-in is required, through a webview. There is no anonymous mode.
  - It sends a fixed Safari user agent and handles DataDome refusals by opening a captcha window.
- **Streams:** HLS only.
  - Uploads are clear AAC or MP3 segments.
  - Label releases are encrypted and decrypted through the Widevine CDM.
  - Go+ previews are refused.
- **Search:** it implements `search`, `search_albums`, `search_playlists`, `search_artists` and a
  new `suggest`, and it adds a `Found.mixed` field.
- **Compatibility:** a trial merge into `musicat-welcome` conflicts in 11 files. The same 11
  conflict against plain upstream `main`, so none is caused by Musicat's code. Trait signatures
  have not drifted.

## Assessment

The branch is feature-complete but still changing daily: its last 15 commits are fixes and
reverts to suggestion ordering and artist credits. Merging it now would mean resolving 11
conflicts that upstream will later resolve its own way. Porting only the crate is not practical,
because it depends on about 600 lines of shared-crate changes. It also depends on a scraped key,
a private API, bot-detection handling and DRM, which makes it fragile and raises a terms
question. It cannot back a search for someone without a SoundCloud account.

## Recommendation

Leave SoundCloud out of the first unified search. Take it through an ordinary upstream sync if
upstream merges it, then adapt `crates/musicat` to `Found.mixed` and `suggest`. If SoundCloud is
wanted sooner, it fits design A in
[multi-provider-search.md](search/multi-provider-search.md) better: Musicat's backend would
reach SoundCloud through an access path whose terms have been checked.
