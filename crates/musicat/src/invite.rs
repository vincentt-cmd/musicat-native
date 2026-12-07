//! Joining Musicat with an invite code, the way Musicat Desktop's sign-in page does it: the
//! project's `media` function checks the code, claims it and makes a listener account with the
//! email, password and name given. The account can sign in at once, with no email to confirm.

use reqwest::StatusCode;
use reqwest::header::AUTHORIZATION;
use serde::Deserialize;

use crate::auth;
use crate::client::lost;

/// The shortest password the project takes for a new account.
pub const PASSWORD_MIN: usize = 8;
/// The longest name the project keeps for a new account.
pub const NAME_MAX: usize = 40;

/// Why an invite did not make an account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The project turned the invite down and said why in words meant for the person joining,
    /// such as a code that is wrong, used or expired, or an email that already has an account.
    Said(String),
    /// A field was left out before anything was sent.
    Missing,
    /// The password is shorter than [`PASSWORD_MIN`], caught before anything was sent.
    ShortPassword,
    /// This build knows no Musicat project to send the invite to.
    Unconfigured,
    /// The project could not be reached, or answered in a way that says nothing to a person.
    Failed(String),
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Said(words) | Self::Failed(words) => f.write_str(words),
            Self::Missing => f.write_str("a field of the invite is empty"),
            Self::ShortPassword => f.write_str("the password is too short"),
            Self::Unconfigured => f.write_str("this build knows no musicat project"),
        }
    }
}

impl std::error::Error for Refusal {}

/// What the invite as it would be sent looks like, or why it should not be sent yet: every field
/// filled in, the code in capitals, and a password of at least [`PASSWORD_MIN`] characters.
pub fn checked(
    code: &str,
    name: &str,
    email: &str,
    password: &str,
) -> Result<serde_json::Value, Refusal> {
    let code = code.trim().to_uppercase();
    let name: String = name.trim().chars().take(NAME_MAX).collect();
    let email = email.trim();
    if code.is_empty() || name.is_empty() || email.is_empty() || password.is_empty() {
        return Err(Refusal::Missing);
    }
    if password.chars().count() < PASSWORD_MIN {
        return Err(Refusal::ShortPassword);
    }
    Ok(serde_json::json!({
        "action": "redeem",
        "code": code,
        "email": email,
        "password": password,
        "name": name,
    }))
}

#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    error: Option<String>,
}

/// Makes a Musicat account with the invite `code`. On success the account exists and can sign
/// in with `email` and `password`.
pub async fn redeem(code: &str, name: &str, email: &str, password: &str) -> Result<(), Refusal> {
    let body = checked(code, name, email, password)?;
    let (server, key) = auth::project("").map_err(|_| Refusal::Unconfigured)?;
    let response = reqwest::Client::new()
        .post(format!("{server}/functions/v1/media"))
        .header("apikey", &key)
        .header(AUTHORIZATION, format!("Bearer {key}"))
        .json(&body)
        .send()
        .await
        .map_err(|error| Refusal::Failed(format!("{:#}", lost(error))))?;
    let status = response.status();
    log::info!("musicat: the invite answered {status}");
    if status.is_success() {
        return Ok(());
    }
    let said = response
        .json::<Answer>()
        .await
        .ok()
        .and_then(|answer| answer.error)
        .map(|words| words.trim().to_owned())
        .filter(|words| !words.is_empty());
    match (status, said) {
        (StatusCode::BAD_REQUEST, Some(words)) => Err(Refusal::Said(words)),
        (_, said) => {
            Err(Refusal::Failed(said.unwrap_or_else(|| {
                format!("musicat answered the invite with {status}")
            })))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_invite_goes_out_trimmed_with_the_code_in_capitals() {
        let body = checked(
            " abcde-fghjk ",
            "  Sam  ",
            " sam@example.com ",
            "long enough",
        )
        .unwrap();
        assert_eq!(body["action"], "redeem");
        assert_eq!(body["code"], "ABCDE-FGHJK");
        assert_eq!(body["name"], "Sam");
        assert_eq!(body["email"], "sam@example.com");
        assert_eq!(body["password"], "long enough");
    }

    #[test]
    fn a_name_is_cut_to_the_longest_the_project_keeps() {
        let long = "n".repeat(NAME_MAX + 10);
        let body = checked("CODE", &long, "a@b.c", "password").unwrap();
        assert_eq!(body["name"].as_str().unwrap().chars().count(), NAME_MAX);
    }

    #[test]
    fn an_empty_field_or_a_short_password_is_caught_before_sending() {
        assert_eq!(
            checked("", "Sam", "a@b.c", "password"),
            Err(Refusal::Missing)
        );
        assert_eq!(
            checked("CODE", " ", "a@b.c", "password"),
            Err(Refusal::Missing)
        );
        assert_eq!(checked("CODE", "Sam", "a@b.c", ""), Err(Refusal::Missing));
        assert_eq!(
            checked("CODE", "Sam", "a@b.c", "short"),
            Err(Refusal::ShortPassword)
        );
    }
}
