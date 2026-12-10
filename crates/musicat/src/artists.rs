use anyhow::{Context as _, Result};

use async_trait::async_trait;
use music::features::{
    ArtistDossier, ArtistLink, ArtistProfiles, Attributed, Enrichment, OutsideArtist,
};
use music::{Artist, ArtistCatalogue, ArtistRef, ItemId};
use reqwest::{Method, StatusCode};
use serde::Deserialize;
use serde_json::Value;

use crate::client::{ARTIST, MusicatClient, OUTSIDE, PART, PROFILE, Row, checked};

/// The most links a profile shows.
const LINKS: usize = 8;
/// The services whose artists Musicat keeps profiles of, by the app's kind for the service.
const SERVICES: [&str; 1] = ["youtube"];
/// The longest outside artist id and name an outside artist id carries.
const OUTSIDE_ID: usize = 64;
const OUTSIDE_NAME: usize = 300;

/// Which artist an artist id of this provider names, read back from the id it minted.
#[derive(Debug, PartialEq, Eq)]
enum Named<'a> {
    /// A Musicat artist profile, by its stable id.
    Profile(&'a str),
    /// An artist of another service, by that service's own id when it gave one, and its name.
    Outside {
        service: &'a str,
        id: &'a str,
        name: &'a str,
    },
    /// An artist by the name its tracks credit, on a project without artist profiles.
    Credited(&'a str),
}

/// An artist's profile as the `artists` function answers it. Every fact names its source, its
/// licence and who to credit; the owner's overrides win over the facts.
#[derive(Deserialize)]
struct Answer {
    id: String,
    name: String,
    #[serde(default)]
    enrichment: Option<Progress>,
    /// Which MusicBrainz artist the facts come from, and whether linking it was a best guess.
    /// A project from before best guesses leaves it out.
    #[serde(default, rename = "match")]
    matched: Option<Match>,
    #[serde(default)]
    facts: Vec<Fact>,
    #[serde(default)]
    overrides: Overrides,
    /// The artist's ids on other services. Only linked ones reach an account that is not the
    /// owner's.
    #[serde(default)]
    identities: Vec<Identity>,
}

#[derive(Deserialize)]
struct Identity {
    source: String,
    id: String,
    #[serde(default)]
    state: Option<String>,
    #[serde(default)]
    tentative: bool,
}

#[derive(Deserialize)]
struct Progress {
    #[serde(default)]
    state: Option<String>,
}

#[derive(Deserialize)]
struct Match {
    #[serde(default)]
    state: Option<String>,
}

#[derive(Deserialize)]
struct Fact {
    source: String,
    kind: String,
    #[serde(default)]
    value: Value,
    #[serde(default)]
    license: Option<String>,
    #[serde(default)]
    license_url: Option<String>,
    #[serde(default)]
    attribution: Option<String>,
    #[serde(default)]
    source_url: Option<String>,
    /// The fact came through a best-guess match of the artist.
    #[serde(default)]
    tentative: bool,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Overrides {
    biography: Option<Value>,
    image: Option<Value>,
}

#[async_trait]
impl ArtistProfiles for MusicatClient {
    /// A profile's stable id goes to the `artists` function as it is; an outside artist goes by
    /// its service and that service's id, which the function keeps as a provisional profile of
    /// its own, and one without that id has none; a credited name is resolved by the function. A project without the function, or
    /// an artist the account may not see, has no profile.
    async fn artist_dossier(&self, artist_id: &str) -> Result<Option<ArtistDossier>> {
        let body = match named(artist_id) {
            Named::Profile(id) => serde_json::json!({ "action": "profile", "artist": id }),
            // A credit without the service's id names no one artist, so it has no profile
            // rather than the profile of whoever else shares the name.
            Named::Outside { id: "", .. } => return Ok(None),
            Named::Outside { service, id, name } => serde_json::json!({
                "action": "profile",
                "source": service,
                "source_id": id,
                "name": name,
            }),
            Named::Credited(name) if name.trim().is_empty() => return Ok(None),
            Named::Credited(name) => serde_json::json!({ "action": "profile", "name": name }),
        };
        let response = self.function("artists", body).await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let answer: Answer = checked(response, "artist profile").await?.json().await?;
        Ok(Some(answer.dossier()))
    }

    /// Mints the id of an artist of a service Musicat keeps profiles for, keeping that
    /// service's own id for the artist beside the name.
    fn outside_artist(&self, service: &str, id: Option<&str>, name: &str) -> Option<ItemId> {
        outside_id(service, id, name)
    }

    fn outside_source(&self, artist_id: &ItemId) -> Option<OutsideArtist> {
        outside_of(artist_id)
    }

    fn links_outside(&self) -> bool {
        self.owner()
    }

    /// Goes through the project's owner call, which checks the owner again, turns down the
    /// service's artist on any other profile and keeps every other decision the owner made.
    async fn link_outside(&self, profile: &str, source: &OutsideArtist) -> Result<()> {
        if !SERVICES.contains(&source.service.as_str()) {
            anyhow::bail!("musicat keeps no profiles of {} artists", source.service);
        }
        let body = serde_json::json!({
            "p_artist": profile,
            "p_source": source.service,
            "p_source_id": source.id,
            "p_state": "linked",
        });
        let response = self
            .send(
                Method::POST,
                "rpc/artist_set_identity",
                &[],
                Some(body),
                None,
            )
            .await
            .context("cannot link the artist")?;
        checked(response, "artist link").await?;
        Ok(())
    }
}

impl MusicatClient {
    /// The artist page of `artist_id`. An artist of another service opens at once on the name
    /// its credit carries, without the library or the profile, and `artist_catalogue` fills it
    /// with the account's songs credited to the artist once the profile names them. A library
    /// artist opens on the songs the account may see credited to it, and on the profile's name
    /// and portrait when it has none of those songs, as one whose songs are not shared does.
    pub(crate) async fn artist_page(&self, artist_id: &str) -> Result<Artist> {
        if let Named::Outside { name, .. } = named(artist_id) {
            let name = name.trim();
            if name.is_empty() {
                anyhow::bail!("musicat has no artist {artist_id}");
            }
            return Ok(Artist {
                name: name.to_owned(),
                ..Artist::default()
            });
        }
        let rows = self.listing().await?;
        let theirs: Vec<Row> = match named(artist_id) {
            Named::Credited(name) => rows
                .iter()
                .filter(|row| row.album_artist() == name || row.artist() == Some(name))
                .cloned()
                .collect(),
            Named::Profile(id) => rows.iter().filter(|row| row.credits(id)).cloned().collect(),
            Named::Outside { .. } => Vec::new(),
        };
        let profile = match named(artist_id) {
            Named::Profile(_) if theirs.is_empty() => self.artist_dossier(artist_id).await?,
            _ => None,
        };
        let name = match named(artist_id) {
            Named::Credited(name) => Some(name.to_owned()),
            Named::Profile(id) => theirs
                .iter()
                .find_map(|row| row.credited_name(id))
                .map(str::to_owned),
            Named::Outside { .. } => None,
        }
        .or_else(|| profile.as_ref().map(|profile| profile.name.clone()));
        let Some(name) = name.filter(|name| !name.trim().is_empty()) else {
            anyhow::bail!("musicat has no artist {artist_id}, or none of its songs is shared");
        };
        if theirs.is_empty() && matches!(named(artist_id), Named::Credited(_)) {
            anyhow::bail!("musicat has no artist {artist_id}");
        }
        let portrait = profile
            .as_ref()
            .and_then(|profile| profile.portrait.as_ref())
            .map(|portrait| portrait.value.clone());
        Ok(Artist {
            name,
            cover_large: theirs.first().map(|row| self.cover(&row.id)).or(portrait),
            top_tracks: theirs.iter().map(|row| self.track_of(row)).collect(),
            albums: self.albums_of(&theirs),
            ..Artist::default()
        })
    }

    /// The account's songs credited to an artist of another service, once the profile names
    /// the artist. A credit saved without the service's id has no profile, so it reads neither
    /// the profile nor the library; a library artist's page is whole already.
    pub(crate) async fn artist_rest(&self, artist_id: &str) -> Result<ArtistCatalogue> {
        let Named::Outside { id, .. } = named(artist_id) else {
            return Ok(ArtistCatalogue::default());
        };
        if id.is_empty() {
            return Ok(ArtistCatalogue::default());
        }
        let Some(profile) = self.artist_dossier(artist_id).await? else {
            return Ok(ArtistCatalogue::default());
        };
        let rows = self.listing().await?;
        let theirs: Vec<Row> = rows
            .iter()
            .filter(|row| row.credits(&profile.id))
            .cloned()
            .collect();
        Ok(ArtistCatalogue {
            top_tracks: theirs.iter().map(|row| self.track_of(row)).collect(),
            albums: self.albums_of(&theirs),
            appears_on: Vec::new(),
        })
    }
}

/// The credit of an artist of another service, as a song of that service carries it into the
/// app: linked to the artist's Musicat profile when the service is one Musicat keeps profiles
/// for, and plain text otherwise.
pub(crate) fn outside_ref(service: &str, id: Option<&str>, name: &str) -> ArtistRef {
    ArtistRef {
        name: name.to_owned(),
        id: outside_id(service, id, name),
        channel: false,
    }
}

/// The id `service` gives the artist an outside artist id of this provider names, when the id
/// is one of that service's and carries one. It is all of the artist a playlist keeps beside the
/// name, so a reloaded credit opens the same artist and never one that only shares the name.
pub(crate) fn outside_source<'a>(artist: &'a ItemId, service: &str) -> Option<&'a str> {
    match named(artist.as_str()) {
        Named::Outside {
            service: of, id, ..
        } if of == service && !id.is_empty() => Some(id),
        _ => None,
    }
}

/// The outside artist `artist` names by its service's own id, and nothing for a credit that
/// carried only a name or for any other artist of this provider.
fn outside_of(artist: &ItemId) -> Option<OutsideArtist> {
    match named(artist.as_str()) {
        Named::Outside { service, id, .. } if !id.is_empty() => Some(OutsideArtist {
            service: service.to_owned(),
            id: id.to_owned(),
        }),
        _ => None,
    }
}

fn outside_id(service: &str, id: Option<&str>, name: &str) -> Option<ItemId> {
    let name = name.trim();
    let id = id.unwrap_or_default().trim();
    let fits = SERVICES.contains(&service)
        && !name.is_empty()
        && name.chars().count() <= OUTSIDE_NAME
        && !name.contains(PART)
        && id.len() <= OUTSIDE_ID
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    fits.then(|| ItemId::provider(format!("{OUTSIDE}{service}{PART}{id}{PART}{name}")))
}

/// Reads an artist id this provider minted.
fn named(artist_id: &str) -> Named<'_> {
    if let Some(id) = artist_id.strip_prefix(PROFILE) {
        return Named::Profile(id);
    }
    if let Some(rest) = artist_id.strip_prefix(OUTSIDE) {
        let mut parts = rest.splitn(3, PART);
        if let (Some(service), Some(id), Some(name)) = (parts.next(), parts.next(), parts.next()) {
            return Named::Outside { service, id, name };
        }
    }
    Named::Credited(artist_id.strip_prefix(ARTIST).unwrap_or(artist_id))
}

impl Answer {
    fn dossier(self) -> ArtistDossier {
        let guessed = self
            .matched
            .as_ref()
            .is_some_and(|matched| matched.state.as_deref() == Some("tentative"));
        let fact = |kind: &str| self.facts.iter().find(|fact| fact.kind == kind);
        let plain = |kind: &str| {
            fact(kind)
                .and_then(|fact| fact.value.get("value")?.as_str())
                .map(str::to_owned)
        };
        let biography = match text(self.overrides.biography.as_ref(), "text") {
            Some(text) => Some(own(text)),
            None => fact("biography").and_then(|fact| fact.attributed("text", guessed)),
        };
        let portrait = match text(self.overrides.image.as_ref(), "url").filter(|url| https(url)) {
            Some(url) => Some(own(url)),
            None => fact("image")
                .and_then(|fact| fact.attributed("url", guessed))
                .filter(|portrait| https(&portrait.value)),
        };
        // The kind, place, years and links shown are sourced facts like the rest.
        let tentative = self.facts.iter().any(|fact| {
            matches!(
                fact.kind.as_str(),
                "type" | "area" | "begin" | "end" | "link"
            ) && (guessed || fact.tentative)
        });
        let mut links: Vec<ArtistLink> = Vec::new();
        for fact in self.facts.iter().filter(|fact| fact.kind == "link") {
            let Some(url) = text(Some(&fact.value), "url").filter(|url| web(url)) else {
                continue;
            };
            if links.len() < LINKS && !links.iter().any(|link| link.url == url) {
                links.push(ArtistLink {
                    kind: text(Some(&fact.value), "kind").unwrap_or_default(),
                    url,
                });
            }
        }
        ArtistDossier {
            enrichment: self
                .enrichment
                .as_ref()
                .map_or(Enrichment::Unknown, |progress| {
                    match progress.state.as_deref() {
                        Some("queued") => Enrichment::Pending,
                        Some("retrying") => Enrichment::Retrying,
                        Some("done") => Enrichment::Done,
                        Some("missing" | "review" | "parked") => Enrichment::Missing,
                        Some("off" | "not_allowed") => Enrichment::Off,
                        _ => Enrichment::Unknown,
                    }
                }),
            kind: plain("type"),
            area: plain("area"),
            active: plain("begin").map(|begin| (begin, plain("end"))),
            biography,
            portrait,
            links,
            tentative,
            // a guessed or proposed link is never followed to another service's page
            sources: self
                .identities
                .iter()
                .filter(|identity| {
                    SERVICES.contains(&identity.source.as_str())
                        && identity.state.as_deref() == Some("linked")
                        && !identity.tentative
                        && !identity.id.is_empty()
                })
                .map(|identity| OutsideArtist {
                    service: identity.source.clone(),
                    id: identity.id.clone(),
                })
                .collect(),
            page: (!self.id.is_empty()).then(|| ItemId::provider(format!("{PROFILE}{}", self.id))),
            id: self.id,
            name: self.name,
        }
    }
}

impl Fact {
    /// The fact's `field` with its source and the credit its licence asks for, tentative when
    /// the fact or the artist's match says it is a best guess.
    fn attributed(&self, field: &str, guessed: bool) -> Option<Attributed> {
        Some(Attributed {
            value: text(Some(&self.value), field)?,
            source: source_name(&self.source).to_owned(),
            license: self.license.clone(),
            license_url: self.license_url.clone().filter(|url| web(url)),
            attribution: self.attribution.clone(),
            page: self.source_url.clone().filter(|url| web(url)),
            tentative: guessed || self.tentative,
            owner: false,
        })
    }
}

/// A correction the owner made, credited to Musicat itself.
fn own(value: String) -> Attributed {
    Attributed {
        value,
        owner: true,
        source: crate::NAME.to_owned(),
        ..Attributed::default()
    }
}

fn text(value: Option<&Value>, field: &str) -> Option<String> {
    let text = value?.get(field)?.as_str()?.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// An address a page may open in a browser.
fn web(url: &str) -> bool {
    url.len() <= 1000 && (url.starts_with("https://") || url.starts_with("http://"))
}

/// An address the app may load an image from.
fn https(url: &str) -> bool {
    url.len() <= 1000 && url.starts_with("https://")
}

fn source_name(source: &str) -> &str {
    match source {
        "wikipedia" => "Wikipedia",
        "commons" => "Wikimedia Commons",
        "wikidata" => "Wikidata",
        "musicbrainz" => "MusicBrainz",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only a credit that kept YouTube's own id names an artist to look up there, so a page
    /// never shows the YouTube artist of someone who merely shares the name.
    #[test]
    fn only_a_credit_with_the_services_id_names_an_outside_artist() {
        let kept = outside_id("youtube", Some("UCabc_-1"), "Daft Punk").unwrap();
        assert_eq!(
            outside_of(&kept),
            Some(OutsideArtist {
                service: "youtube".into(),
                id: "UCabc_-1".into(),
            })
        );
        let named_only = outside_id("youtube", None, "Daft Punk").unwrap();
        assert_eq!(outside_of(&named_only), None);
        assert_eq!(outside_of(&ItemId::provider(format!("{PROFILE}abc"))), None);
    }

    /// A profile leads to another service's page only through a link made for sure, never a
    /// guess or a candidate the owner has not decided.
    #[test]
    fn a_profile_names_only_its_sure_links_to_other_services() {
        let answer: Answer = serde_json::from_value(serde_json::json!({
            "id": "a", "name": "A",
            "identities": [
                { "source": "youtube", "id": "UCsure", "state": "linked", "tentative": false },
                { "source": "youtube", "id": "UCguess", "state": "linked", "tentative": true },
                { "source": "youtube", "id": "UCmaybe", "state": "candidate" },
                { "source": "musicbrainz", "id": "mbid", "state": "linked" }
            ]
        }))
        .unwrap();
        let dossier = answer.dossier();
        assert_eq!(
            dossier.sources,
            vec![OutsideArtist {
                service: "youtube".into(),
                id: "UCsure".into(),
            }]
        );
        // the page every way of opening the artist leads to is the profile's own
        assert_eq!(dossier.page, Some(ItemId::provider(format!("{PROFILE}a"))));
    }
}
