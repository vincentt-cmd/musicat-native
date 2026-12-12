use std::net::IpAddr;
use std::time::Duration;

use anyhow::{Context as _, Result};
use reqwest::Url;

use crate::keep::Store;

/// The official Musicat application in Authentik, which every Musicat account signs in through.
pub const ISSUER: &str = "https://account.vinn.network/application/o/musicat/";

/// The environment variables that name the application's public client and the Musicat API. A
/// value set while the app runs wins over one the build carries.
const CLIENT_VAR: &str = "MUSICAT_CLIENT_ID";
const API_VAR: &str = "MUSICAT_API_URL";
const BUILT_CLIENT: Option<&str> = option_env!("MUSICAT_CLIENT_ID");
const BUILT_API: Option<&str> = option_env!("MUSICAT_API_URL");

/// Where the Musicat API runs during development, until a hosted one exists.
const LOCAL_API: &str = "http://127.0.0.1:3000";
/// How long the browser has to come back before the sign-in gives up.
const WAIT: Duration = Duration::from_secs(5 * 60);

/// Where a browser sign-in goes, which API it asks who signed in, and where the sign-in is
/// kept.
#[derive(Clone, Debug)]
pub struct Config {
    /// The application's issuer, with its trailing slash, exactly as its discovery document
    /// spells it.
    pub issuer: String,
    /// The application's public client id. It is not a secret.
    pub client_id: String,
    /// The Musicat API's base address with no trailing slash.
    pub api: String,
    /// How long the browser has to come back.
    pub wait: Duration,
    /// Where the sign-in is kept between runs: this instance's keychain entry.
    pub(crate) store: Store,
}

impl Config {
    /// The configuration this run signs in with, or `None` when no client id is set, which
    /// leaves browser sign-in off. An API address that would carry the access token in the clear
    /// to another machine is refused.
    pub fn configured() -> Result<Option<Self>> {
        let Some(client_id) = configured(CLIENT_VAR, BUILT_CLIENT) else {
            return Ok(None);
        };
        let api = configured(API_VAR, BUILT_API).unwrap_or_else(|| LOCAL_API.to_owned());
        let api = api_address(&api).with_context(|| format!("{API_VAR} is not usable"))?;
        Ok(Some(Self {
            issuer: ISSUER.to_owned(),
            client_id,
            api,
            wait: WAIT,
            store: Store::keychain(),
        }))
    }
}

/// One of the two values: the environment's when it sets one, and otherwise the build's.
fn configured(var: &str, built: Option<&str>) -> Option<String> {
    std::env::var(var)
        .ok()
        .or_else(|| built.map(str::to_owned))
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

/// The API's base address with no trailing slash. It must be https, or plain http to this
/// machine alone, since every request carries the access token.
pub(crate) fn api_address(typed: &str) -> Result<String> {
    let url = Url::parse(typed.trim()).context("cannot read the address")?;
    let local = url.host_str().is_some_and(|host| {
        host == "localhost"
            || host
                .trim_matches(['[', ']'])
                .parse::<IpAddr>()
                .is_ok_and(|ip| ip.is_loopback())
    });
    match url.scheme() {
        "https" => {}
        "http" if local => {}
        _ => anyhow::bail!("the address must be https, or http to this machine"),
    }
    anyhow::ensure!(
        url.query().is_none() && url.fragment().is_none(),
        "the address must not carry a query or a fragment"
    );
    Ok(url.as_str().trim_end_matches('/').to_owned())
}

#[cfg(test)]
mod tests {
    use super::api_address;

    #[test]
    fn the_token_never_travels_in_the_clear_to_another_machine() {
        assert_eq!(
            api_address("http://127.0.0.1:3000/").unwrap(),
            "http://127.0.0.1:3000"
        );
        assert_eq!(
            api_address("http://localhost:3000").unwrap(),
            "http://localhost:3000"
        );
        assert_eq!(
            api_address("https://api.example.com/v1/").unwrap(),
            "https://api.example.com/v1"
        );
        assert!(api_address("http://api.example.com").is_err());
        assert!(api_address("http://192.168.1.10:3000").is_err());
        assert!(api_address("ftp://127.0.0.1").is_err());
    }
}
