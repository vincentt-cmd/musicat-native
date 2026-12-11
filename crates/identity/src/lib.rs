//! Signing in to a Musicat account in the system browser, and asking the Musicat API who signed
//! in.
//!
//! The sign-in is OpenID Connect's authorization code flow with PKCE (S256) against the Musicat
//! application in Authentik, as a public client: no secret ships in the app. Each attempt listens
//! on 127.0.0.1 on a free port, sends the browser to Authentik with a fresh `state` and verifier,
//! and takes the code only from the callback that carries that `state`. The access token is then
//! shown to the Musicat API's `GET /me`, which answers with the account.
//!
//! Nothing is kept on disk yet: the account lasts as long as the run.

mod api;
mod config;
mod loopback;
mod provider;

use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

use anyhow::{Context as _, Result, anyhow};
use reqwest::Client;
use tokio::sync::oneshot;

pub use config::{Config, ISSUER};

use loopback::Listener;
use provider::{Provider, Secrets};

/// How long one request to Authentik or the API may take.
const REQUEST_WAIT: Duration = Duration::from_secs(15);

/// Why a browser sign-in did not finish. It is found in the error's chain, so a caller can say
/// what happened while the chain keeps the details for the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The sign-in was cancelled in the app.
    Cancelled,
    /// The person turned the sign-in down in the browser.
    Declined,
    /// The browser did not come back in time.
    TimedOut,
    /// Authentik answered with an error of its own, or refused the code.
    Refused,
    /// Authentik or the Musicat API could not be reached, or could not answer.
    Unreachable,
    /// The Musicat API did not accept the access token, or answered for another account.
    Rejected,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Cancelled => "the browser sign-in was cancelled",
            Self::Declined => "the browser sign-in was declined",
            Self::TimedOut => "the browser did not come back in time",
            Self::Refused => "the Musicat sign-in service refused the sign-in",
            Self::Unreachable => "cannot reach Musicat",
            Self::Rejected => "the Musicat API did not accept the sign-in",
        })
    }
}

impl std::error::Error for Problem {}

impl Problem {
    /// The problem somewhere in `error`'s chain, if it has one.
    pub fn of(error: &anyhow::Error) -> Option<Self> {
        // anyhow finds a problem added as context, where walking the chain would not
        error.downcast_ref::<Self>().copied()
    }
}

/// The two lines the browser shows once it comes back, in the app's language.
#[derive(Clone, Debug)]
pub struct Pages {
    /// Shown when the browser brought a code back.
    pub done: String,
    /// Shown when Authentik sent the browser back with an error.
    pub failed: String,
}

/// A signed-in Musicat account, as the API and Authentik describe it.
#[derive(Clone)]
pub struct Account {
    /// The account's id in the Musicat API.
    pub id: String,
    /// The account's subject at the issuer.
    pub subject: String,
    pub name: Option<String>,
    pub username: Option<String>,
    pub email: Option<String>,
    access_token: String,
    expires_at: Option<SystemTime>,
}

/// Prints no field at all, so an account printed into a log never carries its id, name, email
/// or token.
impl std::fmt::Debug for Account {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Account").finish_non_exhaustive()
    }
}

impl Account {
    /// What the account is called where one name is shown: its name, its username, its email,
    /// or as a last resort its subject.
    pub fn label(&self) -> &str {
        [&self.name, &self.username, &self.email]
            .into_iter()
            .flatten()
            .map(|said| said.trim())
            .find(|said| !said.is_empty())
            .unwrap_or(&self.subject)
    }

    /// The access token for the Musicat API, while it lasts.
    pub fn access_token(&self) -> Option<&str> {
        let fresh = self
            .expires_at
            .is_none_or(|expires_at| SystemTime::now() < expires_at);
        fresh.then_some(self.access_token.as_str())
    }
}

/// One browser sign-in under way: the listener is bound and the address to open is ready. It
/// is dropped, and the port closed, as soon as it settles or is abandoned.
pub struct Attempt {
    config: Config,
    provider: Provider,
    listener: Listener,
    secrets: Secrets,
    url: String,
}

impl Attempt {
    /// Reads the issuer's endpoints, binds the listener and builds the address the browser
    /// opens. Nothing is shown to the person yet.
    pub async fn begin(config: Config) -> Result<Self> {
        let provider = Provider::discover(http()?, &config.issuer).await?;
        let listener = Listener::bind().await?;
        let secrets = Secrets::new()?;
        let url = provider
            .authorize_url(&config.client_id, listener.redirect_uri(), &secrets)
            .to_string();
        log::info!(
            "identity: waiting for the browser at {}",
            listener.redirect_uri()
        );
        Ok(Self {
            config,
            provider,
            listener,
            secrets,
            url,
        })
    }

    /// The address the system browser opens.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Waits for the browser to come back, exchanges the code and asks the API who signed in.
    /// The wait ends with [`Problem::TimedOut`] after the configured time, and with
    /// [`Problem::Cancelled`] as soon as `cancel` is sent or dropped.
    pub async fn finish(self, pages: Pages, cancel: oneshot::Receiver<()>) -> Result<Account> {
        let Self {
            config,
            provider,
            listener,
            secrets,
            url: _,
        } = self;
        let waited = tokio::select! {
            waited = tokio::time::timeout(
                config.wait,
                listener.code(&secrets.state, &config.issuer, &pages),
            ) => waited,
            _ = cancel => return Err(anyhow!(Problem::Cancelled)),
        };
        let code = waited
            .map_err(|_| anyhow!("no callback within {:?}", config.wait))
            .context(Problem::TimedOut)??;
        let redirect_uri = listener.redirect_uri().to_owned();
        // the port is of no more use once the code is in
        drop(listener);

        let http = http()?;
        let tokens = provider
            .exchange(
                http,
                &config.client_id,
                &redirect_uri,
                &code,
                &secrets.verifier,
            )
            .await?;
        let claims = provider.claims(http, &tokens.access_token).await?;
        let me = api::me(http, &config.api, &tokens.access_token).await?;
        if me.issuer != config.issuer || me.subject != claims.sub {
            return Err(
                anyhow!("the Musicat API answered for another account").context(Problem::Rejected)
            );
        }
        log::info!("identity: Musicat sign-in succeeded");
        Ok(Account {
            id: me.id,
            subject: claims.sub,
            name: claims.name,
            username: claims.preferred_username,
            email: claims.email,
            access_token: tokens.access_token,
            expires_at: tokens
                .expires_in
                .map(|seconds| SystemTime::now() + Duration::from_secs(seconds)),
        })
    }
}

/// The client every request goes through. It follows no redirects, so a bearer token never
/// lands anywhere the request did not name.
fn http() -> Result<&'static Client> {
    static CLIENT: OnceLock<std::result::Result<Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            Client::builder()
                .timeout(REQUEST_WAIT)
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|error| error.to_string())
        })
        .as_ref()
        .map_err(|error| anyhow!("cannot build the sign-in http client: {error}"))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use reqwest::Url;
    use tokio::io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader};
    use tokio::net::TcpListener;
    use tokio::sync::oneshot;

    use super::{Attempt, Config, Pages, Problem, provider};

    /// What the fake issuer learned from the authorization request, to check the exchange by.
    #[derive(Default)]
    struct Seen {
        challenge: Option<String>,
        exchanged: bool,
    }

    /// An issuer and a Musicat API on one loopback port: discovery, token, userinfo and `/me`.
    /// The token endpoint gives out the access token only for a verifier that matches the
    /// challenge the browser was sent with.
    async fn fake(seen: Arc<Mutex<Seen>>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let issuer = format!("{base}/application/o/musicat/");
        let served = base.clone();
        tokio::spawn(async move {
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let (base, issuer, seen) = (served.clone(), issuer.clone(), seen.clone());
                tokio::spawn(async move {
                    let mut reader = BufReader::new(&mut socket);
                    let mut first = String::new();
                    reader.read_line(&mut first).await.unwrap();
                    let mut headers = HashMap::new();
                    loop {
                        let mut line = String::new();
                        reader.read_line(&mut line).await.unwrap();
                        let Some((name, value)) = line.trim_end().split_once(": ") else {
                            break;
                        };
                        headers.insert(name.to_ascii_lowercase(), value.to_owned());
                    }
                    let length = headers
                        .get("content-length")
                        .map_or(0, |length| length.parse().unwrap());
                    let mut body = vec![0; length];
                    reader.read_exact(&mut body).await.unwrap();
                    let body = String::from_utf8(body).unwrap();
                    let bearer =
                        headers.get("authorization").map(String::as_str) == Some("Bearer access-1");
                    let path = first.split_whitespace().nth(1).unwrap().to_owned();
                    let (status, json) = match path.as_str() {
                        "/application/o/musicat/.well-known/openid-configuration" => (
                            "200 OK",
                            serde_json::json!({
                                "issuer": issuer,
                                "authorization_endpoint": format!("{base}/authorize/"),
                                "token_endpoint": format!("{base}/token/"),
                                "userinfo_endpoint": format!("{base}/userinfo/"),
                                "code_challenge_methods_supported": ["S256"],
                            }),
                        ),
                        "/token/" => {
                            let form: HashMap<String, String> =
                                Url::parse(&format!("http://x/?{body}"))
                                    .unwrap()
                                    .query_pairs()
                                    .into_owned()
                                    .collect();
                            let mut seen = seen.lock().unwrap();
                            let proved = seen.challenge.as_deref()
                                == Some(provider::challenge(&form["code_verifier"]).as_str());
                            match proved
                                && form["code"] == "code-1"
                                && form["client_id"] == "client-1"
                            {
                                true => {
                                    seen.exchanged = true;
                                    (
                                        "200 OK",
                                        serde_json::json!({
                                            "access_token": "access-1",
                                            "token_type": "Bearer",
                                            "expires_in": 300,
                                        }),
                                    )
                                }
                                false => (
                                    "400 Bad Request",
                                    serde_json::json!({ "error": "invalid_grant" }),
                                ),
                            }
                        }
                        "/userinfo/" if bearer => (
                            "200 OK",
                            serde_json::json!({ "sub": "subject-1", "name": "Ada", "email": "ada@example.com" }),
                        ),
                        "/me" if bearer => (
                            "200 OK",
                            serde_json::json!({
                                "id": "account-1",
                                "issuer": issuer,
                                "subject": "subject-1",
                                "created_at": "2026-12-11T00:00:00Z",
                            }),
                        ),
                        _ => ("401 Unauthorized", serde_json::json!({})),
                    };
                    let json = json.to_string();
                    let answer = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\n\
                         Content-Length: {}\r\nConnection: close\r\n\r\n{json}",
                        json.len()
                    );
                    socket.write_all(answer.as_bytes()).await.unwrap();
                });
            }
        });
        base
    }

    fn config(base: &str, wait: Duration) -> Config {
        let _ = rustls::crypto::ring::default_provider().install_default();
        Config {
            issuer: format!("{base}/application/o/musicat/"),
            client_id: "client-1".to_owned(),
            api: base.to_owned(),
            wait,
        }
    }

    fn pages() -> Pages {
        Pages {
            done: "done".to_owned(),
            failed: "failed".to_owned(),
        }
    }

    /// Plays the browser: reads the authorization request, notes its challenge for the issuer,
    /// and returns the redirect address and the state it was sent with.
    fn browse(attempt: &Attempt, seen: &Mutex<Seen>) -> (String, String) {
        let url = Url::parse(attempt.url()).unwrap();
        let query: HashMap<String, String> = url.query_pairs().into_owned().collect();
        assert_eq!(query["code_challenge_method"], "S256");
        assert_eq!(query["response_type"], "code");
        seen.lock().unwrap().challenge = Some(query["code_challenge"].clone());
        (query["redirect_uri"].clone(), query["state"].clone())
    }

    async fn visit(url: String) -> reqwest::StatusCode {
        reqwest::get(url).await.unwrap().status()
    }

    #[tokio::test]
    async fn a_callback_with_its_state_signs_in_and_any_other_is_ignored() {
        let seen = Arc::new(Mutex::new(Seen::default()));
        let base = fake(seen.clone()).await;
        let attempt = Attempt::begin(config(&base, Duration::from_secs(10)))
            .await
            .unwrap();
        let (redirect, state) = browse(&attempt, &seen);
        assert!(redirect.starts_with("http://127.0.0.1:") && redirect.ends_with("/callback"));

        let (_cancel, cancelled) = oneshot::channel();
        let finished = tokio::spawn(attempt.finish(pages(), cancelled));
        // a forged callback with another state is answered and changes nothing
        let forged = visit(format!("{redirect}?code=forged&state=not-{state}")).await;
        assert_eq!(forged, reqwest::StatusCode::NOT_FOUND);
        let real = visit(format!("{redirect}?code=code-1&state={state}")).await;
        assert_eq!(real, reqwest::StatusCode::OK);

        let account = finished.await.unwrap().unwrap();
        assert_eq!(account.id, "account-1");
        assert_eq!(account.label(), "Ada");
        assert_eq!(account.access_token(), Some("access-1"));
        assert!(seen.lock().unwrap().exchanged);
        // the listener is gone with the attempt
        assert!(reqwest::get(redirect).await.is_err());
    }

    #[test]
    fn a_printed_account_carries_nothing_that_identifies_it() {
        let account = super::Account {
            id: "account-1".to_owned(),
            subject: "subject-1".to_owned(),
            name: Some("Ada".to_owned()),
            username: Some("ada".to_owned()),
            email: Some("ada@example.com".to_owned()),
            access_token: "access-1".to_owned(),
            expires_at: None,
        };
        let printed = format!("{account:?}");
        for secret in [
            "account-1",
            "subject-1",
            "Ada",
            "ada@example.com",
            "access-1",
        ] {
            assert!(!printed.contains(secret), "{secret} was printed");
        }
    }

    #[tokio::test]
    async fn a_decline_in_the_browser_ends_the_attempt() {
        let seen = Arc::new(Mutex::new(Seen::default()));
        let base = fake(seen.clone()).await;
        let attempt = Attempt::begin(config(&base, Duration::from_secs(10)))
            .await
            .unwrap();
        let (redirect, state) = browse(&attempt, &seen);
        let (_cancel, cancelled) = oneshot::channel();
        let finished = tokio::spawn(attempt.finish(pages(), cancelled));
        visit(format!("{redirect}?error=access_denied&state={state}")).await;

        let error = finished.await.unwrap().unwrap_err();
        assert_eq!(Problem::of(&error), Some(Problem::Declined));
        assert!(!seen.lock().unwrap().exchanged);
    }

    #[tokio::test]
    async fn an_attempt_times_out_or_is_cancelled_and_frees_its_port() {
        let seen = Arc::new(Mutex::new(Seen::default()));
        let base = fake(seen.clone()).await;

        let attempt = Attempt::begin(config(&base, Duration::from_millis(200)))
            .await
            .unwrap();
        let (_cancel, cancelled) = oneshot::channel();
        let error = attempt.finish(pages(), cancelled).await.unwrap_err();
        assert_eq!(Problem::of(&error), Some(Problem::TimedOut));

        let attempt = Attempt::begin(config(&base, Duration::from_secs(10)))
            .await
            .unwrap();
        let (redirect, _) = browse(&attempt, &seen);
        let (cancel, cancelled) = oneshot::channel::<()>();
        let finished = tokio::spawn(attempt.finish(pages(), cancelled));
        drop(cancel);
        let error = finished.await.unwrap().unwrap_err();
        assert_eq!(Problem::of(&error), Some(Problem::Cancelled));
        assert!(reqwest::get(redirect).await.is_err());
    }
}
