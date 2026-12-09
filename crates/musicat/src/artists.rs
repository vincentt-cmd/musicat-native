use anyhow::Result;
use async_trait::async_trait;
use music::features::{ArtistDossier, ArtistLink, ArtistProfiles, Attributed, Enrichment};
use reqwest::StatusCode;
use serde::Deserialize;
use serde_json::Value;

use crate::client::{ARTIST, MusicatClient, checked};

/// The most links a profile shows.
const LINKS: usize = 8;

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
    /// Musicat names an artist by the name its songs credit, which the function resolves to the
    /// artist's stable id. A project without the function, or an artist none of the account's
    /// songs credit, has no profile.
    async fn artist_dossier(&self, artist_id: &str) -> Result<Option<ArtistDossier>> {
        let name = artist_id.strip_prefix(ARTIST).unwrap_or(artist_id);
        if name.trim().is_empty() {
            return Ok(None);
        }
        let response = self
            .function(
                "artists",
                serde_json::json!({ "action": "profile", "name": name }),
            )
            .await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let answer: Answer = checked(response, "artist profile").await?.json().await?;
        Ok(Some(answer.dossier()))
    }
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
