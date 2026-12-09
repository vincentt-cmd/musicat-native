//! What a track's id names: a song the signed-in provider keeps, a song of another service's
//! public catalog, a file of the music folder, or an internet radio station. Inside the app a track id is always this type, and only storage,
//! Sonora Sessions and JSON see its text form.

use std::fmt;
use std::path::{Path, PathBuf};

use crate::{LOCAL_TRACK_PREFIX, OUTSIDE_TRACK_PREFIX, STATION_PREFIX};

/// The id of a track, read once from its text form. The text of a provider's id is opaque and
/// kept as it came, so only the ids Sonora makes itself carry a prefix to tell them apart.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TrackId {
    /// A song of the signed-in provider, by the provider's own id.
    Provider(String),
    /// A song of another service's public catalog, played beside the signed-in account without
    /// an account there, so it plays only through that service and never reaches the signed-in
    /// account. Boxed, since it is rare and a track is kept small.
    Outside(Box<OutsideSong>),
    /// A file of the music folder.
    Local(PathBuf),
    /// An internet radio station, by the address its stream plays from.
    Station(String),
}

/// A song of an outside service's catalog: the service's kind, the same for each of its
/// accounts, and the service's own id for the song.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct OutsideSong {
    pub service: String,
    pub id: String,
}

/// An empty provider id, which names no song. It is what a stored record without an id reads as.
impl Default for TrackId {
    fn default() -> Self {
        Self::Provider(String::new())
    }
}

impl TrackId {
    /// The id the signed-in provider knows the song by, or `None` for a file or a station.
    pub fn provider(&self) -> Option<&str> {
        match self {
            Self::Provider(id) => Some(id),
            Self::Outside(_) | Self::Local(_) | Self::Station(_) => None,
        }
    }

    /// The provider's own id, or an error for a file or a station, which no provider plays.
    pub fn require_provider(&self) -> anyhow::Result<&str> {
        self.provider().ok_or_else(|| {
            anyhow::anyhow!("a file, a station or an outside song is no provider's song")
        })
    }

    /// The provider's own id, given up by value.
    pub fn into_provider(self) -> Option<String> {
        match self {
            Self::Provider(id) => Some(id),
            Self::Outside(_) | Self::Local(_) | Self::Station(_) => None,
        }
    }

    /// A song of an outside service's catalog, built from that service's kind and its own id.
    pub fn outside(service: impl Into<String>, id: impl Into<String>) -> Self {
        Self::Outside(Box::new(OutsideSong {
            service: service.into(),
            id: id.into(),
        }))
    }

    /// The kind of the outside service a song belongs to, `None` for any other id.
    pub fn service(&self) -> Option<&str> {
        match self {
            Self::Outside(song) => Some(&song.service),
            Self::Provider(_) | Self::Local(_) | Self::Station(_) => None,
        }
    }

    /// The id the outside service's own engine plays the song by: its own id, as a song of
    /// that provider. `None` for any id that is not an outside song.
    pub fn inside(&self) -> Option<Self> {
        match self {
            Self::Outside(song) => Some(Self::Provider(song.id.clone())),
            Self::Provider(_) | Self::Local(_) | Self::Station(_) => None,
        }
    }

    pub fn is_outside(&self) -> bool {
        matches!(self, Self::Outside(_))
    }

    pub fn local(&self) -> Option<&Path> {
        match self {
            Self::Local(path) => Some(path),
            Self::Provider(_) | Self::Outside(_) | Self::Station(_) => None,
        }
    }

    /// The address a station's stream plays from.
    pub fn station(&self) -> Option<&str> {
        match self {
            Self::Station(address) => Some(address),
            Self::Provider(_) | Self::Outside(_) | Self::Local(_) => None,
        }
    }

    pub fn is_local(&self) -> bool {
        matches!(self, Self::Local(_))
    }

    pub fn is_station(&self) -> bool {
        matches!(self, Self::Station(_))
    }

    /// Whether it plays through the engine of local files rather than the provider's: a file on
    /// disk or a station. Neither can be handed to another device.
    pub fn plays_locally(&self) -> bool {
        matches!(self, Self::Local(_) | Self::Station(_))
    }
}

/// The text form storage, Sessions and the provider calls read back with [`TrackId::from`]. It
/// spells a station's address out, so a log names a station some other way.
impl fmt::Display for TrackId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Provider(id) => f.write_str(id),
            Self::Outside(song) => write!(f, "{OUTSIDE_TRACK_PREFIX}{}:{}", song.service, song.id),
            Self::Local(path) => write!(f, "{LOCAL_TRACK_PREFIX}{}", path.display()),
            Self::Station(address) => write!(f, "{STATION_PREFIX}{address}"),
        }
    }
}

/// Compares with the text form without spelling it out, for an id that comes in as text.
impl PartialEq<str> for TrackId {
    fn eq(&self, text: &str) -> bool {
        match self {
            Self::Provider(id) => id == text,
            Self::Outside(song) => {
                text.strip_prefix(OUTSIDE_TRACK_PREFIX)
                    .and_then(|rest| rest.split_once(':'))
                    == Some((song.service.as_str(), song.id.as_str()))
            }
            Self::Local(path) => text
                .strip_prefix(LOCAL_TRACK_PREFIX)
                .is_some_and(|text| path.as_os_str() == text),
            Self::Station(address) => text.strip_prefix(STATION_PREFIX) == Some(address),
        }
    }
}

impl From<&str> for TrackId {
    fn from(id: &str) -> Self {
        if let Some(address) = id.strip_prefix(STATION_PREFIX) {
            return Self::Station(address.to_owned());
        }
        if let Some(path) = id.strip_prefix(LOCAL_TRACK_PREFIX) {
            return Self::Local(PathBuf::from(path));
        }
        // a service's kind never holds a colon, so the first one ends it
        if let Some((service, song)) = id
            .strip_prefix(OUTSIDE_TRACK_PREFIX)
            .and_then(|rest| rest.split_once(':'))
            .filter(|(service, song)| !service.is_empty() && !song.is_empty())
        {
            return Self::outside(service, song);
        }
        Self::Provider(id.to_owned())
    }
}

impl From<String> for TrackId {
    fn from(id: String) -> Self {
        match id.starts_with(STATION_PREFIX)
            || id.starts_with(LOCAL_TRACK_PREFIX)
            || id.starts_with(OUTSIDE_TRACK_PREFIX)
        {
            true => Self::from(id.as_str()),
            false => Self::Provider(id),
        }
    }
}

impl From<&String> for TrackId {
    fn from(id: &String) -> Self {
        Self::from(id.as_str())
    }
}

impl serde::Serialize for TrackId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> serde::Deserialize<'de> for TrackId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(Self::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A saved queue keeps an outside song as text, and reading it back must give the same
    /// service and the exact id, never a song of the signed-in account.
    #[test]
    fn an_outside_song_reads_back_as_itself() {
        let song = TrackId::outside("youtube", "dQw4w9WgXcQ");
        let text = song.to_string();
        assert_eq!(text, "outside:youtube:dQw4w9WgXcQ");
        assert_eq!(TrackId::from(text.as_str()), song);
        assert_eq!(TrackId::from(text.clone()), song);
        assert!(song == *text.as_str());
        assert_eq!(song.provider(), None);
        assert!(!song.plays_locally());
        assert_eq!(
            song.inside(),
            Some(TrackId::Provider("dQw4w9WgXcQ".to_owned()))
        );
    }

    #[test]
    fn a_malformed_outside_id_stays_opaque() {
        for text in [
            "outside:",
            "outside:youtube",
            "outside::abc",
            "outside:youtube:",
        ] {
            assert_eq!(TrackId::from(text), TrackId::Provider(text.to_owned()));
        }
    }
}
