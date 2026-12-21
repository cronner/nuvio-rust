use crate::{IntegrationError, Result, default_http_client};
use reqwest::{Client, Method};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::Mutex;
use tokio::time::{Duration, Instant, sleep_until};

const SIMKL_API_URL: &str = "https://api.simkl.com";
// Simkl spaces reads and account mutations separately across all active clients.
static NEXT_READ: Mutex<Option<Instant>> = Mutex::const_new(None);
static NEXT_WRITE: Mutex<Option<Instant>> = Mutex::const_new(None);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimklPinResponse {
    pub result: String,
    pub device_code: Option<String>,
    pub user_code: Option<String>,
    pub verification_uri: Option<String>,
    pub verification_url: Option<String>,
    pub expires_in: Option<u64>,
    pub interval: Option<u64>,
}

#[derive(Clone)]
pub struct SimklClient {
    http: Client,
    client_id: String,
}

impl SimklClient {
    pub fn new(client_id: impl Into<String>) -> Result<Self> {
        Ok(Self {
            http: default_http_client()?,
            client_id: client_id.into().trim().to_string(),
        })
    }

    pub async fn request(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        query: &[(&str, &str)],
        body: Option<&Value>,
    ) -> Result<Value> {
        let (limit, interval) = if method == Method::GET {
            (&NEXT_READ, Duration::from_millis(100))
        } else {
            (&NEXT_WRITE, Duration::from_secs(1))
        };
        let mut next_request = limit.lock().await;
        if let Some(time) = *next_request {
            sleep_until(time).await;
        }
        let mut req = self
            .http
            .request(method, format!("{SIMKL_API_URL}{path}"))
            // A doc do Simkl exige `app-name` em minúsculas ("short, lowercase
            // identifier") e aceita o client_id só na query — não nos dois lugares.
            .query(&[
                ("client_id", self.client_id.as_str()),
                ("app-name", "nuvio-desktop-rust"),
                ("app-version", env!("CARGO_PKG_VERSION")),
            ])
            .query(query);
        if let Some(token) = token {
            req = req.bearer_auth(token);
        }
        if let Some(body) = body {
            req = req.json(body);
        }
        let resp = req.send().await.map_err(reqwest::Error::without_url);
        *next_request = Some(Instant::now() + interval);
        drop(next_request);
        let resp = resp?;
        let status = resp.status();
        let bytes = resp.bytes().await?;
        if status.as_u16() == 409 && path == "/scrobble/stop" {
            return Ok(Value::Null);
        }
        if !status.is_success() {
            let text = String::from_utf8_lossy(&bytes);
            let trimmed = text.trim();
            // Scrobble tem um lock de 20s por usuário: um disparo duplicado
            // volta como HTTP 400 com `RATE_LIMIT` no corpo. É benigno (igual
            // ao 409 do /scrobble/stop), então não vira erro na UI.
            if status.as_u16() == 400
                && path.starts_with("/scrobble/")
                && trimmed.to_ascii_lowercase().contains("rate_limit")
            {
                return Ok(Value::Null);
            }
            // O corpo do Simkl traz `error`/`code`/`message` (ex.: max_items,
            // empty_field, unauthorized_client). Repassar isso é o que permite
            // diagnosticar o 400 em vez de mostrar só "Simkl".
            let body = if trimmed.is_empty() {
                format!("HTTP {}", status.as_u16())
            } else {
                trimmed.chars().take(400).collect::<String>()
            };
            return Err(IntegrationError::Api {
                status: status.as_u16(),
                body,
            });
        }
        if bytes.is_empty() {
            Ok(Value::Null)
        } else {
            Ok(serde_json::from_slice(&bytes)?)
        }
    }

    pub async fn request_pin(&self) -> Result<SimklPinResponse> {
        let value = self
            .request(Method::GET, "/oauth/pin", None, &[], None)
            .await?;
        Ok(serde_json::from_value(value)?)
    }

    pub async fn get_all_items(&self, access_token: &str) -> Result<Value> {
        // Phase 1 do guia de sync: `extended=full_anime_seasons` carrega
        // `seasons[].episodes[]` (com o mapeamento TVDB dos animes),
        // `episode_watched_at` adiciona os carimbos usados pelo histórico e
        // `episode_tvdb_id` permite casar episódios com a TVDB.
        const RICH: &[(&str, &str)] = &[
            ("extended", "full_anime_seasons"),
            ("episode_watched_at", "yes"),
            ("episode_tvdb_id", "yes"),
            ("include_all_episodes", "yes"),
        ];
        // `include_all_episodes=yes` sintetiza episódios de tudo que está
        // concluído/abandonado e, em bibliotecas grandes, estoura o limite de
        // episódios por resposta (`400 max_items`). `original` é a variante
        // leve documentada para esse caso.
        const LIGHTER: &[(&str, &str)] = &[
            ("extended", "full_anime_seasons"),
            ("episode_watched_at", "yes"),
            ("episode_tvdb_id", "yes"),
            ("include_all_episodes", "original"),
        ];
        // Último recurso: sem carregar listas de episódios, para a biblioteca
        // ainda sincronizar (e o usuário continuar vendo o que já assistiu).
        const MINIMAL: &[(&str, &str)] = &[
            ("extended", "full_anime_seasons"),
            ("episode_tvdb_id", "yes"),
        ];
        let mut last_error = None;
        for query in [RICH, LIGHTER, MINIMAL] {
            match self
                .request(Method::GET, "/sync/all-items", Some(access_token), query, None)
                .await
            {
                Ok(value) => return Ok(value),
                // 400 é determinístico em parâmetros, mas `max_items` é
                // resolvido pedindo menos dados; os outros tentam o mesmo.
                Err(err @ IntegrationError::Api { status: 400, .. }) => last_error = Some(err),
                Err(err) => return Err(err),
            }
        }
        Err(last_error.expect("at least one sync attempt was made"))
    }
}
