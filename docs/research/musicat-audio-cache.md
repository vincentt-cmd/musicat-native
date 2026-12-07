# Musicat audio cache and offline downloads on Sonora's vault

December 7, 2026. An investigation, not a decision. Read from code on `musicat-release-safety`
(#11) unless marked otherwise. Nothing was built or run. It supports two separate proposed backlog
items: an audio cache and explicit offline downloads.

## 1. What Musicat does today

The Musicat provider keeps no audio. Its fetch does not override `engine::Fetch::shelf`, which
defaults to `None`, and reads the response through `Recording::through`, which keeps nothing
(`crates/musicat/src/playback.rs`). The only copy is the progressive download's spool, an unlinked
temporary file that goes with the track (`crates/sound/src/stream.rs`). Every play fetches from
R2 again, and nothing plays offline.

## 2. What the vault provides

`crates/music/src/vault.rs`, with the key handling in `crates/state/src/vault.rs`:

| Property | What the code does |
|---|---|
| Places | A **cache** of what played, under one size limit, and **downloads** the listener asked for, in the data folder, kept until removed |
| Encryption | Each entry sealed with ChaCha20-Poly1305 in 64 KiB chunks. Each chunk's nonce carries its index and whether it is last, so a truncated, reordered or swapped entry fails to open rather than playing wrong |
| Master key | One per OS user and app profile, in the OS keychain under `musicat-prototype://kept-tracks`, or in an owner-only key file where no keychain exists. HKDF-SHA256 derives everything else from it |
| File names | HMAC of provider, track id, scope and variant, under a per-provider key derived from the master. The folder does not reveal which tracks it holds |
| Provider separation | `vault.shelf(provider)`: the provider's name enters every derived name, so one provider cannot find another's entries |
| Account scope | `Shelf::within(scope)`: the scope enters the file-name HMAC only. Jellyfin and Plex pass their account identity. Spotify, Apple Music and Deezer pass none |
| Eviction | Cache: least recently played first, once over the limit, also when the limit is lowered. One track may take at most a fixed fraction of the limit. A sweep removes half-written entries after a crash. Downloads are never evicted |
| Offline | `Fetch::plays_offline` defaults to true. A download plays with no network unless the provider says each play must be licensed |
| Removal | `forget()` clears the whole cache. `forget_downloads()` removes every download of every provider. There is no removal per scope |

## 3. Account isolation: what the encryption does and does not give

**The encryption does not isolate accounts.** It keeps entries unreadable to other programs and to
anyone without the OS user's keychain. Every Musicat account signed in under the same OS user
shares one master key. The account scope changes only the file name an entry is looked up under,
not the key that seals it. So:

- With no scope, two Musicat accounts on one machine would find each other's entries for the same
  upload id. A listener could then play, from the cache, an upload that their own account may not
  play.
- With `within(<account id>)`, an account's lookups miss the other account's entries. That is
  isolation **by addressing**: the entries still sit on disk, and anything running as that OS user
  with the master key can open them.

The persisted catalogue listing in `cache.sqlite` has the same property: it is keyed by provider,
not by account (record 0008). Any account-switch handling should cover both.

**Sign-out**: the downloads entity clears its lists on `SessionEvent::SignedOut`
(`crates/state/src/downloads.rs`, `clear`). The files stay. The cache is not touched. Not checked:
what the downloads page shows when another account signs in afterwards.

## 4. Permission revocation

Sonora's providers check the shelf **before** the network: Jellyfin's `load` returns a recalled
entry and asks its server nothing (`crates/jellyfin/src/playback.rs`). A Musicat cache built the
same way would play an upload after it was unshared, or after the account was removed, without
the `media` function ever being asked. That contradicts record 0002 (every play is authorized for
that account) and the synthesis's revocation rule.

An offline download can never be recalled from a device that stays disconnected. That limit has
to be stated, not hidden (local-first-sync report, section 7).

## 5. Proposed design constraints

These are proposals for the two backlog items. Neither is built.

### 5.1 Audio cache (online plays only)

1. Shelf `vault.shelf("musicat").within(<account id>)`.
2. **Authorize first, then use the bytes.** Each play asks `media` for the upload as today. Only
   once authorized does the fetch use a cached entry instead of downloading. A refusal plays
   nothing, cached or not. This keeps revocation effective whenever the device is online.
3. The cache entry's variant names the asset: lossless or converted copy, and an asset revision
   or content hash if `media` can return one. **Open:** whether it can. Without it, a file replaced
   under the same upload id would play stale bytes from the cache.
4. A cached track never plays offline. That is what downloads are for. The fetch reports
   `plays_offline` false for cache-only entries.
5. On sign-out, the signed-out account's cache entries go. Today that means clearing the whole
   cache, since the vault has no removal per scope. A per-scope removal is a small addition to
   `vault.rs`, which should be offered upstream rather than kept as a fork-only change.
6. Eviction as Sonora does it: least recently played, within the listener's cache size setting.

### 5.2 Explicit offline downloads

1. The listener chooses what to download. Nothing downloads as a side effect of playing.
2. Same shelf and scope as the cache, in the downloads place.
3. An offline lease: a download plays offline for a window measured from the account's last
   successful authorization of it. The window is an **owner decision** (the synthesis lists it).
4. When online, playing or syncing a download re-authorizes it. A refusal deletes it.
5. Sign-out asks whether to keep or remove the account's downloads. Removal needs the per-scope
   removal from 5.1.
6. The settings and download pages state plainly that a disconnected device keeps playing its
   downloads until the lease ends.

## 6. Open questions

- Can `media` return an asset revision or content hash for the variant key (5.1.3)?
- The offline lease window (5.2.3), an owner decision.
- Whether signing out keeps downloads by default (5.2.5).
- What the downloads page shows after another account signs in on the same machine.
