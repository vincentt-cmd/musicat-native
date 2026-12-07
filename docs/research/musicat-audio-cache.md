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

## 7. Owner decisions, December 7

| Decision | Effect on the design above |
|---|---|
| Automatic streaming cache and explicit downloads stay separate | Two backlog items (33, 34), two places in the vault, different rules |
| Account-scoped storage; investigate independent per-account keys | Section 8 |
| New online playback is authorized before cached audio is served | 5.1.2 stands |
| Cache entries never start offline playback | 5.1.4 stands |
| A provisional **30-day** offline authorization period for downloads | 5.2.3: the window is 30 days from the last successful authorization of that download |
| Signing out removes that account's cache and downloads, with confirmation | 5.2.5 changes: removal is the default, and the listener confirms it. Needs per-account removal (5.1.5) |
| Access is invalidated when revocation is observed | A refused authorization for an upload deletes its cache entry and its download at once, online or on the next check |
| Storage limits are configurable | The cache already has a switch and a size limit in settings (`keep_tracks`, `cache_gb`). Downloads have no limit today; a download limit becomes part of item 34 |

## 8. Investigation: independent per-account keys

Read from code: each entry's key is derived from the vault's single master key, the provider name
and the entry's random salt (`Shelf::key`). The account scope is not part of it. One vault exists
per app, created in `state::Playback` with `Vault::standard`, unlocked once from one keychain entry.

| Option | How | For | Against |
|---|---|---|---|
| A. Scope mixed into the key | Add the scope to the key's derivation | Entries of one account cannot be opened under another account's scope | Not independent: the same master key opens everything. Changes upstream code |
| B. One vault per Musicat account | A separate `Vault` for the Musicat provider with its own folders and its own keychain entry per account (e.g. `musicat-prototype://kept-tracks/<account id>`) | Truly independent keys. Sign-out can delete the account's key as well as its files, so a file that failed to delete is unreadable. No change to `vault.rs` | Sonora's storage settings, usage and "clear cache" act on the app vault, so they must also cover the Musicat one. Needs a check that the Musicat fetch can hold its own vault rather than the one in its playback config |
| C. Per-shelf keys in the vault | Let a shelf carry its own key, held in the keychain per account | Independent keys inside one vault, so settings and usage keep working | A larger upstream change |

Recommendation for the prototype: **B**, since it gives independent keys without diverging from
Sonora's vault code, and it makes sign-out removal a key deletion plus a folder removal. Open: how
the settings pages account for a second vault, and whether `PlaybackConfig` lets a provider supply
its own.

**Approved by the owner, December 7, subject to runtime validation:** option B, one vault per
Musicat account with its own keychain entry. Validation must show, in a test profile and never
with production credentials: two accounts on one machine cannot find or open each other's entries;
sign-out with confirmation removes the account's folder and keychain entry; a refused
authorization removes the entry; the storage settings report and limit both vaults.
