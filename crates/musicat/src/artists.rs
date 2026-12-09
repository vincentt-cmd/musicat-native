use anyhow::Result;
use async_trait::async_trait;
use music::features::{ArtistDossier, ArtistLink, ArtistProfiles, Attributed, Enrichment};
use music::{Artist, ArtistRef, ItemId};
use reqwest::StatusCode;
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
    #[serde(default)]
    facts: Vec<Fact>,
    #[serde(default)]
    overrides: Overrides,
}

#[derive(Deserialize)]
struct Progress {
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
    attribution: Option<String>,
    #[serde(default)]
    source_url: Option<String>,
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
    /// its own; a credited name is resolved by the function. A project without the function, or
    /// an artist the account may not see, has no profile.
    async fn artist_dossier(&self, artist_id: &str) -> Result<Option<ArtistDossier>> {
        let body = match named(artist_id) {
            Named::Profile(id) => serde_json::json!({ "action": "profile", "artist": id }),
            Named::Outside { service, id, name } => serde_json::json!({
                "action": "profile",
                "source": service,
                "source_id": (!id.is_empty()).then_some(id),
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
}

impl MusicatClient {
    /// The artist page of `artist_id`: the songs the account may see credited to the artist,
    /// with the profile's name and portrait when the artist has none of those songs, as an
    /// artist of another service or one whose songs are not shared does.
    pub(crate) async fn artist_page(&self, artist_id: &str) -> Result<Artist> {
        let rows = self.listing().await?;
        let (profile, theirs): (Option<ArtistDossier>, Vec<Row>) = match named(artist_id) {
            Named::Credited(name) => (
                None,
                rows.iter()
                    .filter(|row| row.album_artist() == name || row.artist() == Some(name))
                    .cloned()
                    .collect(),
            ),
            Named::Profile(id) => (
                None,
                rows.iter().filter(|row| row.credits(id)).cloned().collect(),
            ),
            Named::Outside { .. } => {
                let profile = self
                    .artist_dossier(artist_id)
                    .await
                    .unwrap_or_else(|error| {
                        log::warn!("musicat: cannot read an outside artist's profile: {error:#}");
                        None
                    });
                let theirs = profile.as_ref().map_or_else(Vec::new, |profile| {
                    rows.iter()
                        .filter(|row| row.credits(&profile.id))
                        .cloned()
                        .collect()
                });
                (profile, theirs)
            }
        };
        if theirs.is_empty() && matches!(named(artist_id), Named::Credited(_)) {
            anyhow::bail!("musicat has no artist {artist_id}");
        }
        let profile = match (profile, theirs.is_empty(), named(artist_id)) {
            (None, true, Named::Profile(_)) => self.artist_dossier(artist_id).await?,
            (profile, _, _) => profile,
        };
        let name = match named(artist_id) {
            Named::Credited(name) => Some(name.to_owned()),
            Named::Profile(id) => theirs
                .iter()
                .find_map(|row| row.credited_name(id))
                .map(str::to_owned),
            Named::Outside { .. } => None,
        }
        .or_else(|| profile.as_ref().map(|profile| profile.name.clone()))
        .or_else(|| match named(artist_id) {
            Named::Outside { name, .. } => Some(name.to_owned()),
            _ => None,
        });
        let Some(name) = name.filter(|name| !name.trim().is_empty()) else {
            anyhow::bail!("musicat has no artist {artist_id}, or none of its songs is shared");
        };
        let portrait = profile
            .as_ref()
            .and_then(|profile| profile.portrait.as_ref())
            .map(|portrait| portrait.value.clone());
        Ok(Artist {
            name,
            cover_large: theirs.first().map(|row| self.cover(&row.id)).or(portrait),
            banner: None,
            biography: None,
            monthly_listeners: None,
            followers: None,
            top_tracks: theirs.iter().map(|row| self.track_of(row)).collect(),
            albums: self.albums_of(&theirs),
            upcoming_release: None,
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
        let fact = |kind: &str| self.facts.iter().find(|fact| fact.kind == kind);
        let plain = |kind: &str| {
            fact(kind)
                .and_then(|fact| fact.value.get("value")?.as_str())
                .map(str::to_owned)
        };
        let biography = match text(self.overrides.biography.as_ref(), "text") {
            Some(text) => Some(own(text)),
            None => fact("biography").and_then(|fact| fact.attributed("text")),
        };
        let portrait = match text(self.overrides.image.as_ref(), "url").filter(|url| https(url)) {
            Some(url) => Some(own(url)),
            None => fact("image")
                .and_then(|fact| fact.attributed("url"))
                .filter(|portrait| https(&portrait.value)),
        };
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
            id: self.id,
            name: self.name,
        }
    }
}

impl Fact {
    /// The fact's `field` with its source and the credit its licence asks for.
    fn attributed(&self, field: &str) -> Option<Attributed> {
        Some(Attributed {
            value: text(Some(&self.value), field)?,
            source: source_name(&self.source).to_owned(),
            license: self.license.clone(),
            attribution: self.attribution.clone(),
            page: self.source_url.clone().filter(|url| web(url)),
        })
    }
}

/// A correction the owner made, credited to Musicat itself.
fn own(value: String) -> Attributed {
    Attributed {
        value,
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
