use flate2::read::GzDecoder;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, USER_AGENT};
use std::collections::HashMap;
use std::io::Read;
use std::time::Duration;

const LIMIT: usize = 32 * 1024 * 1024;
const DEFAULT_UA: &str = "VLC/3.0.0 LibVLC/3.0.0";

#[derive(serde::Serialize)]
pub struct LiveDocument {
    body: String,
    url: String,
}

pub async fn live_tv_document(
    url: String,
    headers: Option<HashMap<String, String>>,
) -> Result<LiveDocument, String> {
    let url = url::Url::parse(&url).map_err(|_| "Invalid provider URL.")?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("Use an HTTP or HTTPS URL.".into());
    }
    let mut header_map = HeaderMap::new();
    header_map.insert(USER_AGENT, HeaderValue::from_static(DEFAULT_UA));
    if let Some(custom_headers) = headers {
        for (k, v) in custom_headers {
            let k_trim = k.trim();
            let v_trim = v.trim();
            if k_trim.is_empty() || v_trim.contains(['\r', '\n']) {
                continue;
            }
            if let (Ok(name), Ok(val)) = (
                HeaderName::from_bytes(k_trim.as_bytes()),
                HeaderValue::from_str(v_trim),
            ) {
                header_map.insert(name, val);
            }
        }
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(45))
        .default_headers(header_map)
        .build()
        .map_err(|_| "Could not initialize provider connection.")?;
    let mut response = client
        .get(url)
        .send()
        .await
        .map_err(|_| "Provider connection failed.")?;
    if !response.status().is_success() {
        return Err(format!(
            "Provider returned HTTP {}.",
            response.status().as_u16()
        ));
    }
    let url = response.url().to_string();
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "Incomplete provider response.")?
    {
        if bytes.len() + chunk.len() > LIMIT {
            return Err("Provider document exceeds 32 MiB.".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    if bytes.starts_with(&[0x1f, 0x8b]) {
        let mut decoded = Vec::new();
        GzDecoder::new(bytes.as_slice())
            .take(LIMIT as u64 + 1)
            .read_to_end(&mut decoded)
            .map_err(|_| "Invalid compressed guide.")?;
        if decoded.len() > LIMIT {
            return Err("Decoded guide exceeds 32 MiB.".into());
        }
        bytes = decoded;
    }
    Ok(LiveDocument {
        body: String::from_utf8_lossy(&bytes).into_owned(),
        url,
    })
}
