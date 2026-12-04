use crate::cli::{Order, Sorting, TopRange};
use crate::i18n::I18n;
use serde::{Deserialize, Serialize};
use std::thread;
use std::time::Duration;

const DEFAULT_BASE_URL: &str = "https://wallhaven.cc/api/v1";
const DEFAULT_RETRY_AFTER_SECS: u64 = 2;
const MAX_RETRY_AFTER_SECS: u64 = 5;

fn parse_retry_after_secs(header: Option<&str>) -> u64 {
    header
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(DEFAULT_RETRY_AFTER_SECS)
        .clamp(1, MAX_RETRY_AFTER_SECS)
}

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
    base_url: String,
    #[cfg(test)]
    retry_wait_override: Option<Duration>,
}

impl WallhavenClient {
    pub fn new(api_key: Option<String>) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(10))
            .timeout_read(Duration::from_secs(60))
            .user_agent(concat!("wallhaven-dl/", env!("CARGO_PKG_VERSION")))
            .try_proxy_from_env(true)
            .build();
        Self {
            agent,
            api_key,
            base_url: DEFAULT_BASE_URL.to_string(),
            #[cfg(test)]
            retry_wait_override: None,
        }
    }

    #[cfg(test)]
    pub fn with_base_url(api_key: Option<String>, base_url: impl Into<String>) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(5))
            .timeout_read(Duration::from_secs(5))
            .build();
        Self {
            agent,
            api_key,
            base_url: base_url.into(),
            retry_wait_override: Some(Duration::from_millis(10)),
        }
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
        let endpoint = format!("{}/search", self.base_url);
        let mut req = self
            .agent
            .get(&endpoint)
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

    fn retry_wait(&self, retry_after_header: Option<&str>) -> Duration {
        #[cfg(test)]
        if let Some(override_wait) = self.retry_wait_override {
            return override_wait;
        }
        Duration::from_secs(parse_retry_after_secs(retry_after_header))
    }

    fn execute_with_retry(
        &self,
        build_req: impl Fn() -> ureq::Request,
    ) -> Result<ureq::Response, ApiError> {
        for attempt in 0..2 {
            match build_req().call() {
                Ok(r) => return Ok(r),
                Err(ureq::Error::Status(429, resp)) if attempt == 0 => {
                    let wait = self.retry_wait(resp.header("Retry-After"));
                    thread::sleep(wait);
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
        let url = format!("{}/w/{}", self.base_url, id);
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
    use std::io::{self, Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::time::Instant;

    const MOCK_IO_TIMEOUT: Duration = Duration::from_secs(3);

    fn accept_with_timeout(listener: &TcpListener, timeout: Duration) -> Option<TcpStream> {
        let deadline = Instant::now() + timeout;
        loop {
            match listener.accept() {
                Ok((stream, _)) => return Some(stream),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    if Instant::now() >= deadline {
                        return None;
                    }
                    thread::sleep(Duration::from_millis(5));
                }
                Err(_) => return None,
            }
        }
    }

    fn read_http_request(stream: &mut TcpStream, timeout: Duration) -> String {
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(timeout));
        let _ = stream.set_write_timeout(Some(timeout));
        let mut data = Vec::new();
        let mut chunk = [0u8; 1024];
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            match stream.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    data.extend_from_slice(&chunk[..n]);
                    if data.windows(4).any(|w| w == b"\r\n\r\n") || data.len() >= 16384 {
                        break;
                    }
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    break;
                }
                Err(_) => break,
            }
        }
        String::from_utf8_lossy(&data).into_owned()
    }

    fn spawn_mock_server(
        responses: Vec<(&'static str, String)>,
    ) -> (String, thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let base_url = format!("http://{}", addr);

        let handle = thread::spawn(move || {
            let mut captured = Vec::new();
            for (status, body) in responses {
                let Some(mut stream) = accept_with_timeout(&listener, MOCK_IO_TIMEOUT) else {
                    break;
                };
                captured.push(read_http_request(&mut stream, MOCK_IO_TIMEOUT));

                let reply = format!(
                    "HTTP/1.1 {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    status,
                    body.len(),
                    body
                );
                let _ = stream.write_all(reply.as_bytes());
                let _ = stream.flush();
            }
            captured
        });

        (base_url, handle)
    }

    #[test]
    fn parse_retry_after_secs_handles_missing_invalid_zero_in_range_and_over_max() {
        assert_eq!(parse_retry_after_secs(None), 2);
        assert_eq!(parse_retry_after_secs(Some("")), 2);
        assert_eq!(parse_retry_after_secs(Some("invalid")), 2);
        assert_eq!(parse_retry_after_secs(Some("-3")), 2);
        assert_eq!(parse_retry_after_secs(Some("0")), 1);
        assert_eq!(parse_retry_after_secs(Some("1")), 1);
        assert_eq!(parse_retry_after_secs(Some(" 3 ")), 3);
        assert_eq!(parse_retry_after_secs(Some("5")), 5);
        assert_eq!(parse_retry_after_secs(Some("6")), MAX_RETRY_AFTER_SECS);
        assert_eq!(parse_retry_after_secs(Some("120")), MAX_RETRY_AFTER_SECS);
    }

    #[test]
    fn search_sends_real_http_query_and_header_without_leaking_api_key() {
        let body = r##"{
            "data": [
                {
                    "id": "good1",
                    "resolution": "2560x1440",
                    "path": "https://w.wallhaven.cc/full/go/wallhaven-good1.png",
                    "colors": ["#1a1b26"]
                },
                {
                    "id": "",
                    "path": "https://w.wallhaven.cc/full/bad.png"
                },
                {
                    "id": "nopath",
                    "path": ""
                }
            ],
            "meta": {"current_page": 2, "last_page": 5, "total": 99, "seed": "s99"}
        }"##
        .to_string();

        let (base_url, handle) = spawn_mock_server(vec![("200 OK", body)]);
        let client = WallhavenClient::with_base_url(Some("super-secret-key".to_string()), base_url);
        let params = SearchParams {
            categories: "110".to_string(),
            purity: "100".to_string(),
            sorting: Sorting::Random,
            order: Some(Order::Asc),
            top_range: TopRange::W1,
            atleast: "1920x1080".to_string(),
            resolutions: Some("2560x1440".to_string()),
            ratios: "16x9".to_string(),
            page: 2,
            seed: Some("seed42".to_string()),
            query: Some("cyberpunk -furry".to_string()),
            color: Some("0066cc".to_string()),
            ai_art_filter: Some(true),
        };

        let resp = client.search(&params).expect("search should succeed");
        let requests = handle.join().unwrap();
        assert_eq!(requests.len(), 1);
        let raw_req = &requests[0];
        let req_line = raw_req.lines().next().unwrap_or("");

        // Verify wire request line has exact query parameters and NEVER leaks API key.
        assert!(req_line.starts_with("GET /search?"), "line: {}", req_line);
        assert!(!req_line.contains("apikey"));
        assert!(!req_line.contains("super-secret-key"));
        assert!(req_line.contains("resolutions=2560x1440"));
        assert!(!req_line.contains("atleast="));
        assert!(!req_line.contains("topRange=")); // omitted when sorting != toplist
        assert!(req_line.contains("order=asc"));
        assert!(req_line.contains("seed=seed42"));
        assert!(req_line.contains("colors=0066cc"));
        assert!(req_line.contains("ai_art_filter=1"));

        // Verify X-API-Key header is sent on the wire (case-insensitive header name).
        assert!(
            raw_req
                .lines()
                .any(|l| l.eq_ignore_ascii_case("x-api-key: super-secret-key")),
            "missing X-API-Key header in:\n{}",
            raw_req
        );

        // Malformed items with empty id/path must be filtered out.
        assert_eq!(resp.data.len(), 1);
        assert_eq!(resp.data[0].id, "good1");
        assert_eq!(resp.meta.last_page, 5);
    }

    #[test]
    fn toplist_includes_top_range_and_ai_art_zero_when_included() {
        let (base_url, handle) = spawn_mock_server(vec![("200 OK", r#"{"data":[]}"#.to_string())]);
        let client = WallhavenClient::with_base_url(None, base_url);
        let params = SearchParams {
            categories: "111".to_string(),
            purity: "100".to_string(),
            sorting: Sorting::Toplist,
            order: None,
            top_range: TopRange::Y1,
            atleast: "2560x1440".to_string(),
            resolutions: None,
            ratios: "16x9".to_string(),
            page: 1,
            seed: None,
            query: None,
            color: None,
            ai_art_filter: Some(false),
        };

        let _ = client.search(&params).unwrap();
        let reqs = handle.join().unwrap();
        let req_line = reqs[0].lines().next().unwrap_or("");
        assert!(req_line.contains("topRange=1y"));
        assert!(req_line.contains("atleast=2560x1440"));
        assert!(req_line.contains("ai_art_filter=0"));
    }

    #[test]
    fn get_wallpaper_and_http_error_mapping() {
        let single_ok = r#"{"data":{"id":"abc123","path":"https://w.wallhaven.cc/full/ab/wallhaven-abc123.jpg"}}"#.to_string();
        let (base_url, handle) = spawn_mock_server(vec![
            ("200 OK", single_ok),
            ("401 Unauthorized", "{}".to_string()),
            ("404 Not Found", "{}".to_string()),
        ]);
        let client = WallhavenClient::with_base_url(Some("key".to_string()), base_url);

        let item = client.get_wallpaper("abc123").expect("should load single");
        assert_eq!(item.id, "abc123");
        assert!(matches!(
            client.get_wallpaper("abc123"),
            Err(ApiError::Unauthorized)
        ));
        assert!(matches!(
            client.get_wallpaper("missing"),
            Err(ApiError::NotFound)
        ));

        let reqs = handle.join().unwrap();
        assert!(reqs[0].starts_with("GET /w/abc123 "));
    }

    #[test]
    fn retries_once_on_429_and_reports_rate_limited_on_repeated_429() {
        let ok_body = r#"{"data":[{"id":"ok1","path":"https://example.com/1.jpg"}]}"#.to_string();
        let (base_url, handle) = spawn_mock_server(vec![
            ("429 Too Many Requests", "{}".to_string()),
            ("200 OK", ok_body),
            ("429 Too Many Requests", "{}".to_string()),
            ("429 Too Many Requests", "{}".to_string()),
        ]);
        let client = WallhavenClient::with_base_url(None, base_url);
        let params = SearchParams {
            categories: "110".to_string(),
            purity: "100".to_string(),
            sorting: Sorting::Hot,
            order: None,
            top_range: TopRange::M1,
            atleast: "1920x1080".to_string(),
            resolutions: None,
            ratios: "16x9".to_string(),
            page: 1,
            seed: None,
            query: None,
            color: None,
            ai_art_filter: None,
        };

        let first = client.search(&params).expect("retry should succeed");
        assert_eq!(first.data.len(), 1);
        assert_eq!(first.data[0].id, "ok1");

        let second = client.search(&params);
        assert!(matches!(second, Err(ApiError::RateLimited)));

        let reqs = handle.join().unwrap();
        assert_eq!(reqs.len(), 4);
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
