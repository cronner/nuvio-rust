use crate::{IntegrationError, Result, default_http_client};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use url::Url;

/// Public OpenSubtitles v3 Stremio service used as a subtitle fallback when
/// no installed subtitle addon returns results.
pub const OPEN_SUBTITLES_V3_BASE: &str = "https://opensubtitles-v3.strem.io";
const OPEN_SUBTITLES_ADDON_NAME: &str = "OpenSubtitles";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AddonManifest {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub logo_url: Option<String>,
    pub resources: Vec<AddonResource>,
    pub types: Vec<String>,
    pub id_prefixes: Vec<String>,
    pub catalogs: Vec<AddonCatalog>,
    pub behavior_hints: AddonBehaviorHints,
    pub transport_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AddonResource {
    pub name: String,
    pub types: Vec<String>,
    pub id_prefixes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AddonCatalog {
    pub r#type: String,
    pub id: String,
    pub name: String,
    pub extra: Vec<AddonExtraProperty>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AddonExtraProperty {
    pub name: String,
    pub is_required: bool,
    pub options: Vec<String>,
    pub options_limit: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct AddonBehaviorHints {
    pub configurable: bool,
    pub configuration_required: bool,
    pub adult: bool,
    pub p2p: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MetaPreview {
    pub id: String,
    pub r#type: String,
    pub name: String,
    pub poster: Option<String>,
    pub banner: Option<String>,
    pub logo: Option<String>,
    pub poster_shape: String,
    pub description: Option<String>,
    pub release_info: Option<String>,
    pub imdb_rating: Option<String>,
    pub genres: Vec<String>,
    pub runtime: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddonStreamResponse {
    #[serde(default)]
    pub streams: Vec<AddonStream>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddonStream {
    pub name: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub url: Option<String>,
    #[serde(rename = "infoHash")]
    pub info_hash: Option<String>,
    #[serde(rename = "fileIdx")]
    pub file_idx: Option<i32>,
    #[serde(default)]
    pub sources: Vec<String>,
    #[serde(rename = "behaviorHints")]
    pub behavior_hints: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddonSubtitle {
    pub id: String,
    pub url: String,
    pub lang: String,
    pub addon_name: Option<String>,
    /// Release or file hint shown next to the language (for example the
    /// OpenSubtitles release name) so equal-language tracks can be told apart.
    #[serde(default)]
    pub label: Option<String>,
}

fn encode_addon_path_segment(input: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(input.len());
    for &byte in input.as_bytes() {
        let ch = byte as char;
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | '~') {
            out.push(ch);
        } else {
            out.push('%');
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 0x0F) as usize] as char);
        }
    }
    out
}

/// Builds the Stremio `subtitles` extra path segment used by OpenSubtitles:
/// `videoHash=..&videoSize=..&filename=..`. Values are percent-encoded; the
/// `=`/`&` separators stay literal, like official Nuvio.
pub fn build_subtitle_extra(
    video_hash: Option<&str>,
    video_size: Option<u64>,
    filename: Option<&str>,
) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(hash) = video_hash.map(str::trim).filter(|h| !h.is_empty()) {
        parts.push(format!("videoHash={}", encode_addon_path_segment(hash)));
    }
    if let Some(size) = video_size.filter(|s| *s > 0) {
        parts.push(format!("videoSize={size}"));
    }
    if let Some(name) = filename.map(str::trim).filter(|f| !f.is_empty()) {
        parts.push(format!("filename={}", encode_addon_path_segment(name)));
    }
    (!parts.is_empty()).then(|| parts.join("&"))
}

/// OpenSubtitles v3 subtitle lookup URL (`tv` maps to `series`).
pub fn open_subtitles_url(media_type: &str, id: &str, extra: Option<&str>) -> String {
    let canonical_type = if media_type == "tv" { "series" } else { media_type };
    let encoded_id = encode_addon_path_segment(id);
    match extra.map(str::trim).filter(|s| !s.is_empty()) {
        Some(ex) => format!(
            "{OPEN_SUBTITLES_V3_BASE}/subtitles/{canonical_type}/{encoded_id}/{ex}.json"
        ),
        None => format!("{OPEN_SUBTITLES_V3_BASE}/subtitles/{canonical_type}/{encoded_id}.json"),
    }
}

impl AddonCatalog {
    pub fn supports_search(&self) -> bool {
        self.extra.iter().any(|p| p.name == "search")
            && self.extra.iter().all(|p| !p.is_required || p.name == "search")
    }
}

impl AddonManifest {
    pub fn parse(manifest_url: &str, payload: &str) -> Result<Self> {
        let root: Value = serde_json::from_str(payload)?;
        let obj = root
            .as_object()
            .ok_or_else(|| IntegrationError::Manifest("Manifest root must be an object".into()))?;

        let req_str = |key: &str| -> Result<String> {
            obj.get(key)
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .ok_or_else(|| IntegrationError::Manifest(format!("Missing required field: {key}")))
        };

        let opt_str = |key: &str| -> Option<String> {
            obj.get(key)
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };

        let default_types = str_list(obj.get("types"));
        let default_prefixes = str_list(obj.get("idPrefixes"));

        let resources = obj
            .get("resources")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| match item {
                        Value::String(name) => {
                            let n = name.trim();
                            if n.is_empty() {
                                None
                            } else {
                                Some(AddonResource {
                                    name: n.to_string(),
                                    types: default_types.clone(),
                                    id_prefixes: default_prefixes.clone(),
                                })
                            }
                        }
                        Value::Object(map) => {
                            let name = map.get("name")?.as_str()?.trim().to_string();
                            if name.is_empty() {
                                return None;
                            }
                            let types = {
                                let t = str_list(map.get("types"));
                                if t.is_empty() {
                                    default_types.clone()
                                } else {
                                    t
                                }
                            };
                            let id_prefixes = {
                                let p = str_list(map.get("idPrefixes"));
                                if p.is_empty() {
                                    default_prefixes.clone()
                                } else {
                                    p
                                }
                            };
                            Some(AddonResource {
                                name,
                                types,
                                id_prefixes,
                            })
                        }
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default();

        let catalogs = obj
            .get("catalogs")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| {
                        let cat = item.as_object()?;
                        let c_type = cat.get("type")?.as_str()?.to_string();
                        let id = cat.get("id")?.as_str()?.to_string();
                        let name = cat
                            .get("name")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or(&id)
                            .to_string();
                        let mut extra: Vec<AddonExtraProperty> = cat
                            .get("extra")
                            .and_then(|v| v.as_array())
                            .map(|extras| {
                                extras
                                    .iter()
                                    .filter_map(|e| {
                                        let eo = e.as_object()?;
                                        let ename = eo.get("name")?.as_str()?.trim().to_string();
                                        if ename.is_empty() {
                                            return None;
                                        }
                                        Some(AddonExtraProperty {
                                            name: ename,
                                            is_required: eo
                                                .get("isRequired")
                                                .and_then(|v| v.as_bool())
                                                .unwrap_or(false),
                                            options: str_list(eo.get("options")),
                                            options_limit: eo
                                                .get("optionsLimit")
                                                .and_then(|v| v.as_i64())
                                                .map(|v| v as i32),
                                        })
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();

                        // Fallback for Stremio v3 legacy manifest fields (`extraSupported`, `extraRequired`, `genres`).
                        let extra_required = str_list(cat.get("extraRequired"));
                        for supported in str_list(cat.get("extraSupported")) {
                            if !extra.iter().any(|p| p.name == supported) {
                                let options = if supported == "genre" {
                                    str_list(cat.get("genres"))
                                } else {
                                    Vec::new()
                                };
                                extra.push(AddonExtraProperty {
                                    is_required: extra_required.iter().any(|r| r == &supported),
                                    name: supported,
                                    options,
                                    options_limit: None,
                                });
                            }
                        }
                        for req in extra_required {
                            if !extra.iter().any(|p| p.name == req) {
                                extra.push(AddonExtraProperty {
                                    name: req,
                                    is_required: true,
                                    options: Vec::new(),
                                    options_limit: None,
                                });
                            }
                        }
                        if extra.iter().all(|p| p.name != "genre") {
                            let genres = str_list(cat.get("genres"));
                            if !genres.is_empty() {
                                extra.push(AddonExtraProperty {
                                    name: "genre".to_string(),
                                    is_required: false,
                                    options: genres,
                                    options_limit: None,
                                });
                            }
                        }

                        Some(AddonCatalog {
                            r#type: c_type,
                            id,
                            name,
                            extra,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        let hints_obj = obj.get("behaviorHints").and_then(|v| v.as_object());
        let behavior_hints = AddonBehaviorHints {
            configurable: hints_obj
                .and_then(|h| h.get("configurable"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            configuration_required: hints_obj
                .and_then(|h| h.get("configurationRequired"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            adult: hints_obj
                .and_then(|h| h.get("adult"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            p2p: hints_obj
                .and_then(|h| h.get("p2p"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
        };

        let logo_url = opt_str("logo")
            .or_else(|| opt_str("icon"))
            .map(|raw| resolve_against_manifest(manifest_url, &raw));

        Ok(Self {
            id: req_str("id")?,
            name: req_str("name")?,
            description: opt_str("description").unwrap_or_default(),
            version: req_str("version")?,
            logo_url,
            resources,
            types: default_types,
            id_prefixes: default_prefixes,
            catalogs,
            behavior_hints,
            transport_url: manifest_url.to_string(),
        })
    }

    pub fn supports_resource(&self, name: &str, media_type: &str, id: &str) -> bool {
        self.resources.iter().any(|r| {
            r.name == name
                && r.types.iter().any(|t| t == media_type)
                && (r.id_prefixes.is_empty() || r.id_prefixes.iter().any(|p| id.starts_with(p)))
        })
    }

    pub fn subtitles_resource_name(&self, media_type: &str, id: &str) -> Option<&str> {
        let canonical_type = if media_type == "tv" { "series" } else { media_type };
        self.resources
            .iter()
            .find(|r| {
                (r.name == "subtitles" || r.name == "subtitle")
                    && (r.types.is_empty()
                        || r.types
                            .iter()
                            .any(|t| t == media_type || t == canonical_type))
                    && (r.id_prefixes.is_empty() || r.id_prefixes.iter().any(|p| id.starts_with(p)))
            })
            .map(|r| r.name.as_str())
    }

    pub fn is_tracking_addon(&self) -> bool {
        self.resources
            .iter()
            .any(|r| r.name == "player" || r.name == "library")
    }

    pub fn base_transport_url(&self) -> String {
        self.transport_url
            .split('?')
            .next()
            .unwrap_or(&self.transport_url)
            .trim_end_matches("/manifest.json")
            .trim_end_matches('/')
            .to_string()
    }

    pub fn resource_url(
        &self,
        resource: &str,
        media_type: &str,
        id: &str,
        extra: Option<&str>,
    ) -> String {
        let base = self.base_transport_url();
        let query = self
            .transport_url
            .split_once('?')
            .map(|(_, q)| format!("?{q}"))
            .unwrap_or_default();
        let encoded_id = url::form_urlencoded::byte_serialize(id.as_bytes())
            .collect::<String>()
            .replace('+', "%20");
        match extra.filter(|s| !s.trim().is_empty()) {
            Some(ex) => format!("{base}/{resource}/{media_type}/{encoded_id}/{ex}.json{query}"),
            None => format!("{base}/{resource}/{media_type}/{encoded_id}.json{query}"),
        }
    }
}

#[derive(Clone)]
pub struct AddonClient {
    http: Client,
}

impl AddonClient {
    pub fn new() -> Result<Self> {
        Ok(Self {
            http: default_http_client()?,
        })
    }

    pub async fn fetch_manifest(&self, manifest_url: &str) -> Result<AddonManifest> {
        let resp = self.http.get(manifest_url).send().await?;
        let status = resp.status();
        let body = resp.text().await?;
        if !status.is_success() {
            return Err(IntegrationError::Api {
                status: status.as_u16(),
                body,
            });
        }
        AddonManifest::parse(manifest_url, &body)
    }

    pub async fn fetch_streams(
        &self,
        manifest: &AddonManifest,
        media_type: &str,
        id: &str,
    ) -> Result<Vec<AddonStream>> {
        let url = manifest.resource_url("stream", media_type, id, None);
        let resp = self.http.get(url).send().await?;
        let status = resp.status();
        let body = resp.text().await?;
        if !status.is_success() {
            return Err(IntegrationError::Api {
                status: status.as_u16(),
                body,
            });
        }
        let parsed: AddonStreamResponse = serde_json::from_str(&body)?;
        Ok(parsed.streams)
    }

    pub async fn fetch_catalog(
        &self,
        manifest: &AddonManifest,
        media_type: &str,
        catalog_id: &str,
        extra: Option<&str>,
        max_items: Option<usize>,
    ) -> Result<Vec<MetaPreview>> {
        let url = manifest.resource_url("catalog", media_type, catalog_id, extra);
        let resp = self.http.get(url).send().await?;
        let status = resp.status();
        let bytes = resp.bytes().await?;
        if !status.is_success() {
            return Err(IntegrationError::Api {
                status: status.as_u16(),
                body: String::from_utf8_lossy(&bytes).into_owned(),
            });
        }
        parse_catalog_metas(&bytes, media_type, max_items)
    }

    pub async fn fetch_meta(
        &self,
        manifest: &AddonManifest,
        media_type: &str,
        id: &str,
    ) -> Result<Value> {
        let url = manifest.resource_url("meta", media_type, id, None);
        let resp = self.http.get(url).send().await?;
        let status = resp.status();
        let body = resp.text().await?;
        if !status.is_success() {
            return Err(IntegrationError::Api {
                status: status.as_u16(),
                body,
            });
        }
        let root: Value = serde_json::from_str(&body)?;
        Ok(root.get("meta").cloned().unwrap_or(root))
    }

    pub async fn fetch_subtitles(
        &self,
        manifest: &AddonManifest,
        media_type: &str,
        id: &str,
        extra: Option<&str>,
    ) -> Result<Vec<AddonSubtitle>> {
        let Some(resource) = manifest.subtitles_resource_name(media_type, id) else {
            return Ok(Vec::new());
        };
        let canonical_type = if media_type == "tv" { "series" } else { media_type };
        let url = manifest.resource_url(resource, canonical_type, id, extra);
        self.fetch_subtitles_url(&url, &manifest.name).await
    }

    /// Queries the public OpenSubtitles v3 service without requiring a
    /// separate addon install. Used when installed subtitle addons return no
    /// subtitles.
    pub async fn fetch_opensubtitles(
        &self,
        media_type: &str,
        id: &str,
        extra: Option<&str>,
    ) -> Result<Vec<AddonSubtitle>> {
        let url = open_subtitles_url(media_type, id, extra);
        self.fetch_subtitles_url(&url, OPEN_SUBTITLES_ADDON_NAME)
            .await
    }

    async fn fetch_subtitles_url(
        &self,
        url: &str,
        addon_name: &str,
    ) -> Result<Vec<AddonSubtitle>> {
        let resp = self.http.get(url).send().await?;
        let status = resp.status();
        let body = resp.text().await?;
        if !status.is_success() {
            return Err(IntegrationError::Api {
                status: status.as_u16(),
                body,
            });
        }
        parse_subtitles_body(&body, addon_name)
    }

    pub async fn fetch_text(&self, url: &str) -> Result<String> {
        let resp = self.http.get(url).send().await?;
        let status = resp.status();
        let body = resp.text().await?;
        if !status.is_success() {
            return Err(IntegrationError::Api {
                status: status.as_u16(),
                body,
            });
        }
        Ok(body)
    }

    /// Fetches a subtitle file and decodes it as text. Subtitle files are often
    /// UTF-8 with a BOM, UTF-16, or Windows-1252, so plain `Response::text()`
    /// can garble the lines. Optional headers match the playing stream, since
    /// some hosts protect their subtitle URLs the same way.
    pub async fn fetch_subtitle_text_with_headers(
        &self,
        url: &str,
        headers: Option<&HashMap<String, String>>,
    ) -> Result<String> {
        let sanitized = sanitize_subtitle_headers(headers);
        let req = self.http.get(url);
        let req = if sanitized.is_empty() {
            req
        } else {
            with_headers(req, Some(&sanitized))
        };
        let resp = req.send().await?;
        let status = resp.status();
        let bytes = resp.bytes().await?;
        if !status.is_success() {
            return Err(IntegrationError::Api {
                status: status.as_u16(),
                body: String::from_utf8_lossy(&bytes).into_owned(),
            });
        }
        Ok(decode_subtitle_bytes(&bytes))
    }

    /// Computes the OpenSubtitles 64-bit hash via HTTP Range headers (head
    /// 64 KiB + tail 64 KiB + file size), sending the stream's request headers
    /// (proxy/debrid streams often need them for HEAD and Range).
    pub async fn compute_opensubtitles_hash_with_headers(
        &self,
        stream_url: &str,
        headers: Option<&HashMap<String, String>>,
    ) -> Option<(String, u64)> {
        if !(stream_url.starts_with("http://") || stream_url.starts_with("https://")) {
            return None;
        }
        let file_size = match self.stream_size_head(stream_url, headers).await {
            Some(size) => size,
            None => self.stream_size_range_probe(stream_url, headers).await?,
        };
        if file_size < 131_072 {
            return None;
        }

        let tail_start = file_size - 65_536;
        let tail_range = format!("bytes={tail_start}-{}", file_size - 1);
        let head_req = with_headers(self.http.get(stream_url), headers)
            .header(reqwest::header::RANGE, "bytes=0-65535");
        let tail_req = with_headers(self.http.get(stream_url), headers)
            .header(reqwest::header::RANGE, &tail_range);
        let (head_res, tail_res) = tokio::join!(head_req.send(), tail_req.send());
        let head_res = head_res.ok()?;
        let tail_res = tail_res.ok()?;
        if head_res.status() != reqwest::StatusCode::PARTIAL_CONTENT
            || tail_res.status() != reqwest::StatusCode::PARTIAL_CONTENT
        {
            return None;
        }
        let head_bytes = head_res.bytes().await.ok()?;
        let tail_bytes = tail_res.bytes().await.ok()?;
        opensubtitles_hash(file_size, &head_bytes, &tail_bytes).map(|hash| (hash, file_size))
    }

    async fn stream_size_head(
        &self,
        stream_url: &str,
        headers: Option<&HashMap<String, String>>,
    ) -> Option<u64> {
        let resp = with_headers(self.http.head(stream_url), headers)
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        if resp
            .headers()
            .get(reqwest::header::ACCEPT_RANGES)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("none"))
        {
            return None;
        }
        header_u64(resp.headers(), reqwest::header::CONTENT_LENGTH)
    }

    /// Some stream hosts reject HEAD; a one-byte Range GET exposes the total
    /// size through `Content-Range: bytes 0-0/<total>` instead.
    async fn stream_size_range_probe(
        &self,
        stream_url: &str,
        headers: Option<&HashMap<String, String>>,
    ) -> Option<u64> {
        let resp = with_headers(self.http.get(stream_url), headers)
            .header(reqwest::header::RANGE, "bytes=0-0")
            .send()
            .await
            .ok()?;
        if resp.status() == reqwest::StatusCode::PARTIAL_CONTENT {
            let value = resp
                .headers()
                .get(reqwest::header::CONTENT_RANGE)?
                .to_str()
                .ok()?;
            return value.rsplit('/').next()?.trim().parse::<u64>().ok();
        }
        if resp.status().is_success() {
            return header_u64(resp.headers(), reqwest::header::CONTENT_LENGTH);
        }
        None
    }
}

fn with_headers(
    req: reqwest::RequestBuilder,
    headers: Option<&HashMap<String, String>>,
) -> reqwest::RequestBuilder {
    let mut req = req;
    if let Some(map) = headers {
        for (key, value) in map {
            req = req.header(key, value);
        }
    }
    req
}

/// Drops empty header names/values and `Range` before a subtitle download,
/// matching the official playback-header cleanup. A stream's byte range must
/// not leak into a subtitle file request.
fn sanitize_subtitle_headers(
    headers: Option<&HashMap<String, String>>,
) -> HashMap<String, String> {
    let mut sanitized = HashMap::new();
    let Some(headers) = headers else {
        return sanitized;
    };
    for (raw_key, raw_value) in headers {
        let key = raw_key.trim();
        let value = raw_value.trim();
        if key.is_empty() || value.is_empty() || key.eq_ignore_ascii_case("range") {
            continue;
        }
        sanitized.insert(key.to_string(), value.to_string());
    }
    sanitized
}

fn header_u64(headers: &reqwest::header::HeaderMap, name: reqwest::header::HeaderName) -> Option<u64> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
}

fn opensubtitles_hash(file_size: u64, head: &[u8], tail: &[u8]) -> Option<String> {
    if head.len() < 65_536 || tail.len() < 65_536 {
        return None;
    }
    let mut hash: u64 = file_size;
    for &chunk in head[..65_536].as_chunks::<8>().0 {
        hash = hash.wrapping_add(u64::from_le_bytes(chunk));
    }
    for &chunk in tail[..65_536].as_chunks::<8>().0 {
        hash = hash.wrapping_add(u64::from_le_bytes(chunk));
    }
    Some(format!("{hash:016x}"))
}

fn subtitle_label(
    obj: &serde_json::Map<String, Value>,
    lang: &str,
    addon_name: &str,
) -> Option<String> {
    for key in ["label", "movieReleaseName", "subtitleFileName"] {
        let Some(value) = obj
            .get(key)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        if value.eq_ignore_ascii_case(lang) || value.eq_ignore_ascii_case(addon_name) {
            continue;
        }
        return Some(value.to_string());
    }
    None
}

fn parse_subtitles_body(body: &str, addon_name: &str) -> Result<Vec<AddonSubtitle>> {
    let root: Value = serde_json::from_str(body)?;
    let subs = root
        .get("subtitles")
        .and_then(|v| v.as_array())
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let mut out = Vec::new();
    for item in subs {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let Some(sub_url) = obj
            .get("url")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let id = obj
            .get("id")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(sub_url)
            .to_string();
        let lang = obj
            .get("lang")
            .or_else(|| obj.get("language"))
            .or_else(|| obj.get("languageCode"))
            .or_else(|| obj.get("locale"))
            .or_else(|| obj.get("label"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("und")
            .to_string();
        let label = subtitle_label(obj, &lang, addon_name);
        out.push(AddonSubtitle {
            id,
            url: sub_url.to_string(),
            lang,
            addon_name: Some(addon_name.to_string()),
            label,
        });
    }
    Ok(out)
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
struct RawCatalogResponse {
    metas: Vec<RawCatalogMeta>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
struct RawCatalogMeta {
    id: Option<String>,
    #[serde(rename = "type")]
    r#type: Option<String>,
    name: Option<String>,
    poster: Option<String>,
    banner: Option<String>,
    background: Option<String>,
    #[serde(rename = "landscapePoster")]
    landscape_poster: Option<String>,
    logo: Option<String>,
    #[serde(rename = "posterShape")]
    poster_shape: Option<String>,
    description: Option<String>,
    #[serde(rename = "releaseInfo")]
    release_info: Option<String>,
    released: Option<String>,
    #[serde(rename = "imdbRating", deserialize_with = "deserialize_rating")]
    imdb_rating: Option<String>,
    #[serde(deserialize_with = "deserialize_opt_str_list")]
    genres: Vec<String>,
    runtime: Option<String>,
}

fn deserialize_rating<'de, D>(deserializer: D) -> std::result::Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let val: Option<Value> = Option::deserialize(deserializer)?;
    Ok(match val {
        Some(Value::String(s)) => {
            let t = s.trim();
            (!t.is_empty()).then(|| t.to_string())
        }
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    })
}

fn deserialize_opt_str_list<'de, D>(deserializer: D) -> std::result::Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let val: Option<Vec<Value>> = Option::deserialize(deserializer)?;
    Ok(val
        .into_iter()
        .flatten()
        .filter_map(|v| match v {
            Value::String(s) => {
                let t = s.trim();
                (!t.is_empty()).then(|| t.to_string())
            }
            _ => None,
        })
        .collect())
}

fn clean_opt(v: Option<String>) -> Option<String> {
    v.and_then(|s| {
        let t = s.trim();
        if t.is_empty() {
            None
        } else if t.len() == s.len() {
            Some(s)
        } else {
            Some(t.to_string())
        }
    })
}

pub fn parse_catalog_metas(
    bytes: &[u8],
    default_media_type: &str,
    max_items: Option<usize>,
) -> Result<Vec<MetaPreview>> {
    let root: RawCatalogResponse = serde_json::from_slice(bytes)?;
    let cap = max_items
        .map(|m| m.min(root.metas.len()))
        .unwrap_or(root.metas.len());
    let mut items = Vec::with_capacity(cap);
    for meta in root.metas {
        if max_items.is_some_and(|m| items.len() >= m) {
            break;
        }
        let Some(id) = meta.id.filter(|s| !s.is_empty()) else {
            continue;
        };
        let Some(name) = meta.name.filter(|s| !s.is_empty()) else {
            continue;
        };
        let item_type = meta
            .r#type
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| default_media_type.to_string());
        let banner = clean_opt(meta.banner)
            .or_else(|| clean_opt(meta.background))
            .or_else(|| clean_opt(meta.landscape_poster));
        items.push(MetaPreview {
            id,
            r#type: item_type,
            name,
            poster: clean_opt(meta.poster),
            banner,
            logo: clean_opt(meta.logo),
            poster_shape: clean_opt(meta.poster_shape).unwrap_or_else(|| "poster".to_string()),
            description: clean_opt(meta.description),
            release_info: clean_opt(meta.release_info).or_else(|| clean_opt(meta.released)),
            imdb_rating: meta.imdb_rating,
            genres: meta.genres,
            runtime: clean_opt(meta.runtime),
        });
    }
    Ok(items)
}

fn str_list(val: Option<&Value>) -> Vec<String> {
    val.and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| item.as_str().map(str::trim).filter(|s| !s.is_empty()))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn resolve_against_manifest(manifest_url: &str, candidate: &str) -> String {
    if candidate.starts_with("http://") || candidate.starts_with("https://") {
        return candidate.to_string();
    }
    Url::parse(manifest_url)
        .and_then(|base| base.join(candidate))
        .map(|u| u.to_string())
        .unwrap_or_else(|_| candidate.to_string())
}

/// Decodes subtitle file bytes: UTF-8 (with or without BOM), UTF-16 with BOM,
/// or falls back to Windows-1252 for legacy Latin text files.
fn decode_subtitle_bytes(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes(*c))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => bytes.iter().map(|&b| cp1252_char(b)).collect(),
    }
}

fn cp1252_char(byte: u8) -> char {
    match byte {
        0x80 => '\u{20AC}',
        0x82 => '\u{201A}',
        0x83 => '\u{0192}',
        0x84 => '\u{201E}',
        0x85 => '\u{2026}',
        0x86 => '\u{2020}',
        0x87 => '\u{2021}',
        0x88 => '\u{02C6}',
        0x89 => '\u{2030}',
        0x8A => '\u{0160}',
        0x8B => '\u{2039}',
        0x8C => '\u{0152}',
        0x8E => '\u{017D}',
        0x91 => '\u{2018}',
        0x92 => '\u{2019}',
        0x93 => '\u{201C}',
        0x94 => '\u{201D}',
        0x95 => '\u{2022}',
        0x96 => '\u{2013}',
        0x97 => '\u{2014}',
        0x98 => '\u{02DC}',
        0x99 => '\u{2122}',
        0x9A => '\u{0161}',
        0x9B => '\u{203A}',
        0x9C => '\u{0153}',
        0x9E => '\u{017E}',
        0x9F => '\u{0178}',
        other => char::from(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subtitle_headers_drop_range_and_empty_values() {
        let input: HashMap<String, String> = [
            (" X-Test ", " secret "),
            ("Range", "bytes=0-1023"),
            ("range", "bytes=0-1"),
            ("X-Empty", "  "),
            ("", "value"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let out = sanitize_subtitle_headers(Some(&input));
        assert_eq!(out.len(), 1);
        assert_eq!(out.get("X-Test").map(String::as_str), Some("secret"));
        assert!(sanitize_subtitle_headers(None).is_empty());
    }

    #[test]
    fn parses_stremio_manifest_strings_and_objects() {
        let payload = r#"{
            "id": "org.nuvio.test",
            "name": "Test Addon",
            "version": "1.2.3",
            "types": ["movie", "series"],
            "idPrefixes": ["tt"],
            "resources": [
                "catalog",
                {"name": "stream", "types": ["movie"], "idPrefixes": ["tt"]}
            ],
            "catalogs": [{"type": "movie", "id": "top", "name": "Top Movies"}],
            "behaviorHints": {"p2p": true}
        }"#;
        let m = AddonManifest::parse("https://addon.example/manifest.json", payload).unwrap();
        assert!(m.supports_resource("stream", "movie", "tt123456"));
        assert!(!m.supports_resource("stream", "series", "tt123456"));
        assert!(m.behavior_hints.p2p);
        assert_eq!(m.catalogs.len(), 1);
    }

    #[test]
    fn parses_catalog_metas_fast_and_handles_types() {
        let payload = br#"{
            "metas": [
                {"id": "tt1", "name": "One", "imdbRating": 8.7, "genres": ["Drama", null, "Crime"], "background": "https://img/bg.jpg", "videos": [{"id": "skip"}]},
                {"id": "", "name": "Missing Id"},
                {"id": "tt2", "type": "series", "name": "Two", "imdbRating": "7.5", "released": "2026-11-27"}
            ]
        }"#;
        let all = parse_catalog_metas(payload, "movie", None).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].imdb_rating.as_deref(), Some("8.7"));
        assert_eq!(all[0].genres, vec!["Drama", "Crime"]);
        assert_eq!(all[0].banner.as_deref(), Some("https://img/bg.jpg"));
        assert_eq!(all[1].r#type, "series");
        assert_eq!(all[1].release_info.as_deref(), Some("2026-11-27"));

        let capped = parse_catalog_metas(payload, "movie", Some(1)).unwrap();
        assert_eq!(capped.len(), 1);
    }

    #[test]
    fn decodes_utf16_pairs_and_ignores_trailing_byte() {
        assert_eq!(
            decode_subtitle_bytes(&[0xFF, 0xFE, b'A', 0x00, 0xF8, 0x00, 0x99]),
            "Aø"
        );
        assert_eq!(
            decode_subtitle_bytes(&[0xFE, 0xFF, 0x00, b'A', 0x00, 0xE6, 0x99]),
            "Aæ"
        );
    }

    #[test]
    fn builds_opensubtitles_extra_and_url() {
        let extra = build_subtitle_extra(
            Some("0123456789abcdef"),
            Some(1234),
            Some("Min Film (2024).mkv"),
        );
        assert_eq!(
            extra.as_deref(),
            Some("videoHash=0123456789abcdef&videoSize=1234&filename=Min%20Film%20%282024%29.mkv")
        );
        assert_eq!(build_subtitle_extra(None, Some(0), Some("   ")), None);
        assert_eq!(
            open_subtitles_url("tv", "tt1:2:3", extra.as_deref()),
            "https://opensubtitles-v3.strem.io/subtitles/series/tt1%3A2%3A3/videoHash=0123456789abcdef&videoSize=1234&filename=Min%20Film%20%282024%29.mkv.json"
        );
        assert_eq!(
            open_subtitles_url("movie", "tt42", None),
            "https://opensubtitles-v3.strem.io/subtitles/movie/tt42.json"
        );
    }

    #[test]
    fn parses_subtitles_and_open_subtitles_labels() {
        let payload = r#"{"subtitles":[
            {"id":"1","url":"https://subs.example/a.srt","lang":"eng","movieReleaseName":"Dune.Part.Two.2024.1080p.WEB-DL"},
            {"id":"2","url":"https://subs.example/b.srt","lang":"dan","subtitleFileName":"Film.2024.DANiSH.srt","label":"dan"},
            {"url":"https://subs.example/c.srt"}
        ]}"#;
        let subs = parse_subtitles_body(payload, "OpenSubtitles").unwrap();
        assert_eq!(subs.len(), 3);
        assert_eq!(subs[0].lang, "eng");
        assert_eq!(subs[0].addon_name.as_deref(), Some("OpenSubtitles"));
        assert_eq!(subs[0].label.as_deref(), Some("Dune.Part.Two.2024.1080p.WEB-DL"));
        assert_eq!(subs[1].label.as_deref(), Some("Film.2024.DANiSH.srt"));
        assert_eq!(subs[2].lang, "und");
        assert_eq!(subs[2].label, None);
    }

    #[test]
    fn computes_opensubtitles_hash_from_chunks() {
        let zeros = vec![0u8; 65_536];
        assert_eq!(
            opensubtitles_hash(131_072, &zeros, &zeros).as_deref(),
            Some("0000000000020000")
        );
        assert_eq!(opensubtitles_hash(131_072, &zeros[..100], &zeros), None);
    }

    #[tokio::test]
    async fn computes_hash_with_headers_and_range_probe() {
        use std::sync::{Arc, Mutex};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let body: Vec<u8> = (0..=255u8).cycle().take(150_000).collect();
        let serving = body.clone();
        let seen: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let seen_server = seen.clone();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let data = serving.clone();
                let seen = seen_server.clone();
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let mut tmp = [0u8; 2048];
                    loop {
                        let Ok(n) = socket.read(&mut tmp).await else {
                            return;
                        };
                        if n == 0 {
                            break;
                        }
                        buf.extend_from_slice(&tmp[..n]);
                        if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                            break;
                        }
                    }
                    let req = String::from_utf8_lossy(&buf).into_owned();
                    seen.lock().unwrap().push(req.clone());
                    let first = req.lines().next().unwrap_or("");
                    let reply: Vec<u8> = if first.starts_with("HEAD ") {
                        b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec()
                    } else {
                        let range = req.lines().find_map(|line| {
                            let (key, value) = line.split_once(':')?;
                            key.eq_ignore_ascii_case("range")
                                .then(|| value.trim().to_string())
                        });
                        let spec = range
                            .as_deref()
                            .and_then(|r| r.strip_prefix("bytes="))
                            .unwrap_or("0-0");
                        let (a, b) = spec.split_once('-').unwrap_or(("0", "0"));
                        let start: usize = a.parse().unwrap_or(0);
                        let end: usize = b.parse().unwrap_or(start);
                        let end = end.min(data.len() - 1);
                        let slice = &data[start..=end];
                        let mut head = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{}\r\nConnection: close\r\n\r\n",
                            slice.len(),
                            data.len()
                        )
                        .into_bytes();
                        head.extend_from_slice(slice);
                        head
                    };
                    let _ = socket.write_all(&reply).await;
                    let _ = socket.shutdown().await;
                });
            }
        });

        let client = AddonClient::new().unwrap();
        let headers: HashMap<String, String> = [("X-Test", "secret")]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let (hash, size) = client
            .compute_opensubtitles_hash_with_headers(
                &format!("http://{addr}/video.mp4"),
                Some(&headers),
            )
            .await
            .expect("hash");
        server.abort();

        assert_eq!(size, 150_000);
        assert_eq!(
            Some(hash),
            opensubtitles_hash(150_000, &body[..65_536], &body[150_000 - 65_536..])
        );
        let requests = seen.lock().unwrap();
        assert!(requests.first().unwrap().starts_with("HEAD "));
        assert!(requests.iter().any(|r| r.to_ascii_lowercase().contains("range: bytes=0-0")));
        for req in requests.iter() {
            assert!(req.to_ascii_lowercase().contains("x-test: secret"), "{req}");
        }
    }
}
