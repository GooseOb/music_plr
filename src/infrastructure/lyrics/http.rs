//! Shared response handling for the lyrics providers: a JSON/text GET that
//! treats `404` as "no record". The agents themselves live in [`crate::infrastructure::support::net`].

use anyhow::{Context, Result};

use crate::infrastructure::support::net;

/// GET `url` and deserialize the JSON body, treating `404` as "no record".
pub(super) fn get_json_opt<T: serde::de::DeserializeOwned>(
    url: &str,
    what: &str,
) -> Result<Option<T>> {
    let Some(mut body) =
        net::get_body(url, "application/json").with_context(|| format!("{what} request failed"))?
    else {
        return Ok(None);
    };
    body.read_json()
        .map(Some)
        .with_context(|| format!("{what} response was not valid JSON"))
}

/// GET `url` and read the body as text, treating `404` as "no record".
pub(super) fn get_text_opt(url: &str, what: &str) -> Result<Option<String>> {
    let Some(mut body) =
        net::get_body(url, "text/html").with_context(|| format!("{what} request failed"))?
    else {
        return Ok(None);
    };
    body.read_to_string()
        .map(Some)
        .with_context(|| format!("{what} response was not valid text"))
}
