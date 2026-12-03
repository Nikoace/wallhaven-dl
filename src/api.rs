use crate::cli::{Order, Sorting, TopRange};
use crate::i18n::I18n;
use serde::{Deserialize, Serialize};
use std::thread;
use std::time::Duration;

const SEARCH_ENDPOINT: &str = "https://wallhaven.cc/api/v1/search";
const WALLPAPER_ENDPOINT: &str = "https://wallhaven.cc/api/v1/w";
const MAX_RETRY_AFTER_SECS: u64 = 5;

#[derive(Serialize, Deserialize, Debug, Default, Clone)]
pub struct SearchResponse {
    #[serde(default)]
    pub data: Vec<WallpaperInfo>,
    #[serde(default)]
    pub meta: SearchMeta,
}

#[derive(Deserialize, Debug)]
struct SingleWallpaperResponse {
    data: WallpaperInfo,
}

#[derive(Serialize, Deserialize, Debug, Default, Clone)]
pub struct SearchMeta {
    #[serde(default)]
    pub current_page: u32,
    #[serde(default)]
    pub last_page: u32,
    #[serde(default)]
    pub total: u32,
    #[serde(default)]
    pub seed: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Default, Clone)]
pub struct ThumbsInfo {
    #[serde(default)]
    pub large: String,
    #[serde(default)]
    pub original: String,
}

#[derive(Serialize, Deserialize, Debug, Default, Clone)]
pub struct WallpaperInfo {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub purity: String,
    #[serde(default)]
    pub resolution: String,
    #[serde(default)]
    pub file_size: u64,
    #[serde(default)]
    pub file_type: String,
    #[serde(default)]
    pub favorites: u32,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub colors: Vec<String>,
    #[serde(default)]
    pub thumbs: ThumbsInfo,
}

impl WallpaperInfo {
    pub fn web_url(&self) -> String {
        if !self.url.is_empty() {
            self.url.clone()
        } else {
            format!("https://wallhaven.cc/w/{}", self.id)
        }
    }
}

#[derive(Debug, Clone)]
pub struct SearchParams {
    pub categories: String,
    pub purity: String,
    pub sorting: Sorting,
    pub order: Option<Order>,
    pub top_range: TopRange,
    pub atleast: String,
    pub resolutions: Option<String>,
    pub ratios: String,
    pub page: u32,
    pub seed: Option<String>,
    pub query: Option<String>,
    pub color: Option<String>,
    /// `Some(true)` -> `ai_art_filter=1` (hide AI art); `Some(false)` -> `ai_art_filter=0` (include AI art).
    pub ai_art_filter: Option<bool>,
}

#[derive(Debug)]
pub enum ApiError {
    Unauthorized,
    NotFound,
    RateLimited,
    HttpStatus(u16),
    Network(String),
    Decode(String),
}

impl ApiError {
    pub fn localized_message(&self, tr: &I18n) -> String {
        match self {
            Self::Unauthorized => tr.err_api_unauthorized.clone(),
            Self::NotFound => tr.err_api_not_found.clone(),
            Self::RateLimited => tr.err_api_rate_limited.clone(),
            Self::HttpStatus(code) => {
                let s = code.to_string();
                I18n::fmt(&tr.err_api_http, &[("status", &s)])
            }
            Self::Network(msg) => I18n::fmt(&tr.err_api_network, &[("err", msg)]),
            Self::Decode(msg) => I18n::fmt(&tr.err_api_decode, &[("err", msg)]),
        }
    }
}

pub struct WallhavenClient {
    agent: ureq::Agent,
    api_key: Option<String>,
}

impl WallhavenClient {
    pub fn new(api_key: Option<String>) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(10))
            .timeout_read(Duration::from_secs(60))
            .user_agent(concat!("wallhaven-dl/", env!("CARGO_PKG_VERSION")))
            .try_proxy_from_env(true)
            .build();
        Self { agent, api_key }
    }

    pub fn agent(&self) -> &ureq::Agent {
        &self.agent
    }

    fn apply_auth(&self, req: ureq::Request) -> ureq::Request {
        // Send API key via HTTP header rather than query string so URLs in logs/errors
        // can never leak credentials.
        if let Some(ref key) = self.api_key {
            req.set("X-API-Key", key)
        } else {
            req
        }
    }

    fn build_search_request(&self, params: &SearchParams) -> ureq::Request {
        let mut req = self
            .agent
            .get(SEARCH_ENDPOINT)
            .query("categories", &params.categories)
            .query("purity", &params.purity)
            .query("sorting", params.sorting.as_str())
            .query("ratios", &params.ratios)
            .query("page", &params.page.to_string());

        if let Some(ref resolutions) = params.resolutions {
            req = req.query("resolutions", resolutions);
        } else {
            req = req.query("atleast", &params.atleast);
        }

        if let Some(order) = params.order {
            req = req.query("order", order.as_str());
        }

        if params.sorting == Sorting::Toplist {
            req = req.query("topRange", params.top_range.as_str());
        }

        if let Some(ref seed) = params.seed {
            req = req.query("seed", seed);
        }

        if let Some(ref q) = params.query {
            req = req.query("q", q);
        }

        if let Some(ref color) = params.color {
            req = req.query("colors", color);
        }

        if let Some(filter_out_ai) = params.ai_art_filter {
            req = req.query("ai_art_filter", if filter_out_ai { "1" } else { "0" });
        }

        self.apply_auth(req)
    }

    fn execute_with_retry(
        &self,
        build_req: impl Fn() -> ureq::Request,
    ) -> Result<ureq::Response, ApiError> {
        for attempt in 0..2 {
            match build_req().call() {
                Ok(r) => return Ok(r),
                Err(ureq::Error::Status(429, resp)) if attempt == 0 => {
                    let wait_secs = resp
                        .header("Retry-After")
                        .and_then(|v| v.trim().parse::<u64>().ok())
                        .unwrap_or(2)
                        .clamp(1, MAX_RETRY_AFTER_SECS);
                    thread::sleep(Duration::from_secs(wait_secs));
                }
                Err(ureq::Error::Status(401, _)) => return Err(ApiError::Unauthorized),
                Err(ureq::Error::Status(404, _)) => return Err(ApiError::NotFound),
                Err(ureq::Error::Status(429, _)) => return Err(ApiError::RateLimited),
                Err(ureq::Error::Status(code, _)) => return Err(ApiError::HttpStatus(code)),
                Err(ureq::Error::Transport(t)) => return Err(ApiError::Network(t.to_string())),
            }
        }
        Err(ApiError::RateLimited)
    }

    pub fn search(&self, params: &SearchParams) -> Result<SearchResponse, ApiError> {
        let resp = self.execute_with_retry(|| self.build_search_request(params))?;
        let mut parsed: SearchResponse = serde_json::from_reader(resp.into_reader())
            .map_err(|e| ApiError::Decode(e.to_string()))?;

        // Drop malformed entries rather than letting an empty id/path poison the batch.
        parsed
            .data
            .retain(|w| !w.id.is_empty() && !w.path.is_empty());

        Ok(parsed)
    }

    pub fn get_wallpaper(&self, id: &str) -> Result<WallpaperInfo, ApiError> {
        let url = format!("{}/{}", WALLPAPER_ENDPOINT, id);
        let resp = self.execute_with_retry(|| self.apply_auth(self.agent.get(&url)))?;
        let parsed: SingleWallpaperResponse = serde_json::from_reader(resp.into_reader())
            .map_err(|e| ApiError::Decode(e.to_string()))?;

        if parsed.data.id.is_empty() || parsed.data.path.is_empty() {
            return Err(ApiError::Decode("missing wallpaper id or path".to_string()));
        }
        Ok(parsed.data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_request_sends_api_key_in_header_not_url() {
        let client = WallhavenClient::new(Some("super-secret-key".to_string()));
        let params = SearchParams {
            categories: "110".to_string(),
            purity: "100".to_string(),
            sorting: Sorting::Random,
            order: Some(Order::Desc),
            top_range: TopRange::M1,
            atleast: "1920x1080".to_string(),
            resolutions: None,
            ratios: "16x9".to_string(),
            page: 1,
            seed: Some("abc123".to_string()),
            query: Some("cyberpunk -furry".to_string()),
            color: Some("0066cc".to_string()),
            ai_art_filter: Some(true),
        };

        let req = client.build_search_request(&params);
        let url = req.url();
        assert!(!url.contains("apikey"));
        assert!(!url.contains("super-secret-key"));
        assert_eq!(req.header("X-API-Key"), Some("super-secret-key"));
    }

    #[test]
    fn deserializes_search_response_with_meta_and_colors() {
        let sample = r##"{
            "data": [{
                "id": "abc123",
                "url": "https://wallhaven.cc/w/abc123",
                "category": "anime",
                "purity": "sfw",
                "resolution": "2560x1440",
                "file_size": 1048576,
                "file_type": "image/png",
                "favorites": 42,
                "path": "https://w.wallhaven.cc/full/ab/wallhaven-abc123.png",
                "colors": ["#1a1b26", "#7aa2f7"],
                "thumbs": { "large": "https://th.wallhaven.cc/lg/ab/abc123.jpg" }
            }],
            "meta": {
                "current_page": 1,
                "last_page": 12,
                "total": 280,
                "seed": "XyZ123"
            }
        }"##;

        let resp: SearchResponse = serde_json::from_str(sample).unwrap();
        assert_eq!(resp.data.len(), 1);
        assert_eq!(resp.data[0].web_url(), "https://wallhaven.cc/w/abc123");
        assert_eq!(resp.data[0].colors, vec!["#1a1b26", "#7aa2f7"]);
        assert_eq!(resp.meta.current_page, 1);
        assert_eq!(resp.meta.last_page, 12);
        assert_eq!(resp.meta.total, 280);
        assert_eq!(resp.meta.seed.as_deref(), Some("XyZ123"));
    }
}
