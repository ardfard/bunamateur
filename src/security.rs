use anyhow::{Result, bail};
use axum::{
    Json,
    body::Body,
    extract::ConnectInfo,
    http::{HeaderMap, HeaderName, HeaderValue, Method, Request, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use serde_json::json;
use std::{
    collections::HashMap,
    net::{IpAddr, Ipv6Addr, SocketAddr},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tower_http::cors::{AllowOrigin, CorsLayer};

pub const DEFAULT_BODY_LIMIT_BYTES: usize = 64 * 1024; // 64 KiB
pub const AUTH_BODY_LIMIT_BYTES: usize = 16 * 1024; // 16 KiB
pub const READING_ANALYZE_BODY_LIMIT_BYTES: usize = 256 * 1024; // 256 KiB

#[derive(Debug, Clone)]
pub struct RateLimitRule {
    pub max_requests: u32,
    pub window: Duration,
}

#[derive(Debug, Clone)]
pub struct RateLimitConfig {
    pub auth: RateLimitRule,
    pub wanikani: RateLimitRule,
    pub general: RateLimitRule,
}

impl Default for RateLimitConfig {
    fn default() -> Self {
        Self {
            auth: RateLimitRule {
                max_requests: 10,
                window: Duration::from_secs(60),
            },
            wanikani: RateLimitRule {
                max_requests: 15,
                window: Duration::from_secs(60),
            },
            general: RateLimitRule {
                max_requests: 180,
                window: Duration::from_secs(60),
            },
        }
    }
}

type BucketKey = (RateLimitTier, String);

#[derive(Debug, Clone)]
pub struct SecurityConfig {
    pub allowed_origins: Vec<String>,
    pub cookie_secure: bool,
    pub session_ttl_days: i64,
    pub trust_proxy: bool,
    pub rate_limits: RateLimitConfig,
}

impl Default for SecurityConfig {
    fn default() -> Self {
        Self {
            allowed_origins: default_allowed_origins(),
            cookie_secure: false,
            session_ttl_days: 30,
            trust_proxy: false,
            rate_limits: RateLimitConfig::default(),
        }
    }
}

pub fn default_allowed_origins() -> Vec<String> {
    vec![
        "http://localhost:5173".to_string(),
        "http://127.0.0.1:5173".to_string(),
        "http://localhost:8080".to_string(),
        "http://127.0.0.1:8080".to_string(),
    ]
}

fn is_local_host(host: &str) -> bool {
    let trimmed = host.trim();
    let unbracketed = trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(trimmed);
    unbracketed.eq_ignore_ascii_case("localhost")
        || unbracketed
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

fn format_client_ip(ip: IpAddr) -> String {
    match ip {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                v4.to_string()
            } else {
                let s = v6.segments();
                let prefix = Ipv6Addr::new(s[0], s[1], s[2], s[3], 0, 0, 0, 0);
                format!("{prefix}/64")
            }
        }
    }
}

fn resolve_is_production(app_env: Option<&str>, rust_env: Option<&str>) -> bool {
    let resolved = app_env
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .or_else(|| rust_env.map(str::trim).filter(|v| !v.is_empty()));
    resolved
        .map(|v| v.eq_ignore_ascii_case("production"))
        .unwrap_or(false)
}

fn resolve_cookie_secure(
    cookie_secure_env: Option<&str>,
    is_production: bool,
    is_local_host: bool,
) -> bool {
    match cookie_secure_env.map(str::trim).filter(|v| !v.is_empty()) {
        Some(v) => matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes"),
        None => is_production || !is_local_host,
    }
}

impl SecurityConfig {
    pub fn from_env(host: &str) -> Result<Self> {
        Self::from_env_with(host, |k| std::env::var(k).ok())
    }

    fn from_env_with<F>(host: &str, get_env: F) -> Result<Self>
    where
        F: Fn(&str) -> Option<String>,
    {
        let allowed_origins = match get_env("ALLOWED_ORIGINS") {
            Some(raw) if !raw.trim().is_empty() => {
                let origins: Vec<String> = raw
                    .split(',')
                    .map(|s| s.trim().trim_end_matches('/').to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                if origins.is_empty() {
                    bail!("ALLOWED_ORIGINS must contain at least one explicit origin");
                }
                if origins.iter().any(|o| o == "*") {
                    bail!(
                        "ALLOWED_ORIGINS cannot contain '*' when credentialed session cookies are enabled"
                    );
                }
                origins
            }
            _ => default_allowed_origins(),
        };

        let is_local = is_local_host(host);
        let app_env = get_env("APP_ENV");
        let rust_env = get_env("RUST_ENV");
        let is_production = resolve_is_production(app_env.as_deref(), rust_env.as_deref());

        let cookie_secure_env = get_env("COOKIE_SECURE");
        let cookie_secure =
            resolve_cookie_secure(cookie_secure_env.as_deref(), is_production, is_local);

        let session_ttl_days = get_env("SESSION_TTL_DAYS")
            .and_then(|v| v.trim().parse::<i64>().ok())
            .map(|d| d.clamp(1, 365))
            .unwrap_or(30);

        let trust_proxy = get_env("TRUST_PROXY")
            .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
            .unwrap_or(false);

        Ok(Self {
            allowed_origins,
            cookie_secure,
            session_ttl_days,
            trust_proxy,
            rate_limits: RateLimitConfig::default(),
        })
    }
}

/// Builds a strict CORS layer restricted to configured `ALLOWED_ORIGINS` with credentials enabled.
pub fn build_cors_layer(config: &SecurityConfig) -> Result<CorsLayer> {
    let mut origins = Vec::with_capacity(config.allowed_origins.len());
    for origin in &config.allowed_origins {
        if origin == "*" {
            bail!("Wildcard '*' origin is not permitted with credentials");
        }
        let hv = HeaderValue::from_str(origin).map_err(|e| {
            anyhow::anyhow!("Invalid origin '{}' in ALLOWED_ORIGINS: {}", origin, e)
        })?;
        origins.push(hv);
    }

    Ok(CorsLayer::new()
        .allow_origin(AllowOrigin::list(origins))
        .allow_credentials(true)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            header::CONTENT_TYPE,
            header::ACCEPT,
            HeaderName::from_static("x-csrf-token"),
        ])
        .max_age(Duration::from_secs(3600)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RateLimitTier {
    Auth,
    WaniKani,
    General,
}

const RATE_LIMIT_PRUNE_INTERVAL: Duration = Duration::from_secs(15);
const RATE_LIMIT_PRUNE_THRESHOLD: usize = 10_000;
const RATE_LIMIT_MAX_BUCKETS: usize = 50_000;

#[derive(Debug, Clone)]
struct WindowEntry {
    count: u32,
    window_start: Instant,
}

struct BucketStore {
    entries: HashMap<(RateLimitTier, String), WindowEntry>,
    last_pruned: Instant,
}

#[derive(Debug, Clone)]
pub struct RateLimitDecision {
    pub allowed: bool,
    pub limit: u32,
    pub remaining: u32,
    pub retry_after_secs: u64,
}

/// In-memory fixed-window per-route rate limiter keyed by `(tier, client_ip)`.
#[derive(Clone)]
pub struct RateLimiter {
    config: RateLimitConfig,
    trust_proxy: bool,
    max_buckets: usize,
    prune_threshold: usize,
    prune_interval: Duration,
    buckets: Arc<Mutex<BucketStore>>,
}

impl RateLimiter {
    pub fn new(config: RateLimitConfig, trust_proxy: bool) -> Self {
        Self::with_limits(
            config,
            trust_proxy,
            RATE_LIMIT_MAX_BUCKETS,
            RATE_LIMIT_PRUNE_THRESHOLD,
            RATE_LIMIT_PRUNE_INTERVAL,
        )
    }

    fn with_limits(
        config: RateLimitConfig,
        trust_proxy: bool,
        max_buckets: usize,
        prune_threshold: usize,
        prune_interval: Duration,
    ) -> Self {
        Self {
            config,
            trust_proxy,
            max_buckets: max_buckets.max(1),
            prune_threshold,
            prune_interval,
            buckets: Arc::new(Mutex::new(BucketStore {
                entries: HashMap::new(),
                last_pruned: Instant::now(),
            })),
        }
    }

    fn rule_for(&self, tier: RateLimitTier) -> &RateLimitRule {
        match tier {
            RateLimitTier::Auth => &self.config.auth,
            RateLimitTier::WaniKani => &self.config.wanikani,
            RateLimitTier::General => &self.config.general,
        }
    }

    pub fn check(&self, tier: RateLimitTier, client_key: &str) -> RateLimitDecision {
        let rule = self.rule_for(tier);
        let now = Instant::now();
        let max_window = self
            .config
            .auth
            .window
            .max(self.config.wanikani.window)
            .max(self.config.general.window);

        let mut guard = self
            .buckets
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        // Time-throttled opportunistic pruning to avoid O(N^2) lockups under high cardinality
        if guard.entries.len() > self.prune_threshold
            && now.duration_since(guard.last_pruned) >= self.prune_interval
        {
            guard
                .entries
                .retain(|_, entry| now.duration_since(entry.window_start) < max_window);
            guard.last_pruned = now;
        }

        let key = (tier, client_key.to_string());
        if !guard.entries.contains_key(&key) && guard.entries.len() >= self.max_buckets {
            // Reclaim expired entries first
            guard
                .entries
                .retain(|_, entry| now.duration_since(entry.window_start) < max_window);
            guard.last_pruned = now;

            // If still at/over capacity, batch-evict the least-used entries first. Usage is
            // measured against each tier's own limit, and throttled entries in any tier go last,
            // so a throttled Auth brute-forcer (count 10) is never evicted before a busy but
            // unthrottled General client (count 100). Ties go to the oldest window_start.
            if guard.entries.len() >= self.max_buckets {
                // (bucket key, (throttled, utilization in basis points), window_start)
                let mut candidates: Vec<(BucketKey, (bool, u64), Instant)> = guard
                    .entries
                    .iter()
                    .map(|(k, v)| {
                        let max = self.rule_for(k.0).max_requests.max(1);
                        let throttled = v.count >= max;
                        let utilization_bps = u64::from(v.count) * 10_000 / u64::from(max);
                        (k.clone(), (throttled, utilization_bps), v.window_start)
                    })
                    .collect();
                let batch = (self.max_buckets / 10).max(1);
                let to_evict = (guard.entries.len() + 1)
                    .saturating_sub(self.max_buckets)
                    .max(batch)
                    .min(candidates.len());
                if to_evict > 0 {
                    let pivot = to_evict - 1;
                    candidates.select_nth_unstable_by_key(pivot, |(_, usage, ts)| (*usage, *ts));
                    for (evict_key, _, _) in candidates.into_iter().take(to_evict) {
                        guard.entries.remove(&evict_key);
                    }
                }
            }
        }

        let entry = guard.entries.entry(key).or_insert(WindowEntry {
            count: 0,
            window_start: now,
        });

        let elapsed = now.duration_since(entry.window_start);
        if elapsed >= rule.window {
            entry.count = 0;
            entry.window_start = now;
        }

        if entry.count >= rule.max_requests {
            let remaining_window = rule
                .window
                .saturating_sub(now.duration_since(entry.window_start));
            let retry_after_secs = remaining_window.as_secs().max(1);
            return RateLimitDecision {
                allowed: false,
                limit: rule.max_requests,
                remaining: 0,
                retry_after_secs,
            };
        }

        entry.count += 1;
        RateLimitDecision {
            allowed: true,
            limit: rule.max_requests,
            remaining: rule.max_requests.saturating_sub(entry.count),
            retry_after_secs: 0,
        }
    }

    pub fn extract_client_key(&self, headers: &HeaderMap, peer: Option<SocketAddr>) -> String {
        if self.trust_proxy {
            // Take the rightmost non-empty entry in X-Forwarded-For (appended by our trusted
            // reverse proxy) and require it to parse as a valid IP address so clients cannot
            // spoof leftmost entries or inject arbitrary strings.
            if let Some(rightmost) = headers
                .get_all("x-forwarded-for")
                .iter()
                .rev()
                .filter_map(|v| v.to_str().ok())
                .flat_map(|raw| raw.rsplit(','))
                .map(str::trim)
                .find(|s| !s.is_empty())
                && let Ok(ip) = rightmost.parse::<IpAddr>()
            {
                return format_client_ip(ip);
            }

            if let Some(real_ip) = headers.get("x-real-ip").and_then(|v| v.to_str().ok())
                && let Ok(ip) = real_ip.trim().parse::<IpAddr>()
            {
                return format_client_ip(ip);
            }
        }

        peer.map(|addr| format_client_ip(addr.ip()))
            .unwrap_or_else(|| "local".to_string())
    }
}

/// Axum middleware that enforces per-route rate limits and attaches `X-RateLimit-*` headers.
pub async fn rate_limit_middleware(
    limiter: RateLimiter,
    tier: RateLimitTier,
    req: Request<Body>,
    next: Next,
) -> Response {
    let peer = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ci| ci.0);
    let client_key = limiter.extract_client_key(req.headers(), peer);
    let decision = limiter.check(tier, &client_key);

    if !decision.allowed {
        let mut resp = (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({
                "error": "Too many requests. Please slow down and try again shortly."
            })),
        )
            .into_response();
        let headers = resp.headers_mut();
        if let Ok(v) = HeaderValue::from_str(&decision.retry_after_secs.to_string()) {
            headers.insert(header::RETRY_AFTER, v);
        }
        if let Ok(v) = HeaderValue::from_str(&decision.limit.to_string()) {
            headers.insert(HeaderName::from_static("x-ratelimit-limit"), v);
        }
        headers.insert(
            HeaderName::from_static("x-ratelimit-remaining"),
            HeaderValue::from_static("0"),
        );
        return resp;
    }

    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    if let Ok(v) = HeaderValue::from_str(&decision.limit.to_string()) {
        headers.insert(HeaderName::from_static("x-ratelimit-limit"), v);
    }
    if let Ok(v) = HeaderValue::from_str(&decision.remaining.to_string()) {
        headers.insert(HeaderName::from_static("x-ratelimit-remaining"), v);
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_limiter_blocks_after_limit_and_isolates_tiers() {
        let cfg = RateLimitConfig {
            auth: RateLimitRule {
                max_requests: 2,
                window: Duration::from_secs(60),
            },
            wanikani: RateLimitRule {
                max_requests: 3,
                window: Duration::from_secs(60),
            },
            general: RateLimitRule {
                max_requests: 5,
                window: Duration::from_secs(60),
            },
        };
        let limiter = RateLimiter::new(cfg, false);

        assert!(limiter.check(RateLimitTier::Auth, "1.2.3.4").allowed);
        assert!(limiter.check(RateLimitTier::Auth, "1.2.3.4").allowed);
        let blocked = limiter.check(RateLimitTier::Auth, "1.2.3.4");
        assert!(!blocked.allowed);
        assert!(blocked.retry_after_secs >= 1);

        // Different tier and different IP are unaffected
        assert!(limiter.check(RateLimitTier::General, "1.2.3.4").allowed);
        assert!(limiter.check(RateLimitTier::Auth, "5.6.7.8").allowed);
    }

    #[test]
    fn cors_rejects_wildcard_origin() {
        let cfg = SecurityConfig {
            allowed_origins: vec!["*".to_string()],
            ..SecurityConfig::default()
        };
        assert!(build_cors_layer(&cfg).is_err());
    }

    #[tokio::test]
    async fn middleware_enforces_cors_body_limit_and_rate_limit() {
        use axum::{Router, middleware, routing::post};
        use tower::ServiceExt;
        use tower_http::limit::RequestBodyLimitLayer;

        let cfg = SecurityConfig {
            allowed_origins: vec!["https://allowed.example".to_string()],
            rate_limits: RateLimitConfig {
                auth: RateLimitRule {
                    max_requests: 2,
                    window: Duration::from_secs(60),
                },
                ..RateLimitConfig::default()
            },
            ..SecurityConfig::default()
        };
        let cors = build_cors_layer(&cfg).unwrap();
        let limiter = RateLimiter::new(cfg.rate_limits.clone(), false);

        let app = Router::new()
            .route("/limited", post(|_body: String| async { StatusCode::OK }))
            .layer(axum::extract::DefaultBodyLimit::max(32))
            .layer(RequestBodyLimitLayer::new(32))
            .layer(middleware::from_fn(move |req, next| {
                rate_limit_middleware(limiter.clone(), RateLimitTier::Auth, req, next)
            }))
            .layer(cors);

        // Allowed CORS origin
        let ok_cors = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::OPTIONS)
                    .uri("/limited")
                    .header(header::ORIGIN, "https://allowed.example")
                    .header(header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            ok_cors
                .headers()
                .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .and_then(|v| v.to_str().ok()),
            Some("https://allowed.example")
        );

        // Disallowed CORS origin
        let bad_cors = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::OPTIONS)
                    .uri("/limited")
                    .header(header::ORIGIN, "https://evil.example")
                    .header(header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert!(
            bad_cors
                .headers()
                .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .is_none()
        );

        // Oversized body -> 413 Payload Too Large (counted as 1st request)
        let too_large = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/limited")
                    .body(Body::from("x".repeat(64)))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(too_large.status(), StatusCode::PAYLOAD_TOO_LARGE);

        // 2nd request succeeds
        let ok_req = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/limited")
                    .body(Body::from("ok"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ok_req.status(), StatusCode::OK);

        // 3rd request hits Auth tier rate limit -> 429 Too Many Requests
        let rate_limited = app
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/limited")
                    .body(Body::from("ok"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(rate_limited.status(), StatusCode::TOO_MANY_REQUESTS);
        assert!(rate_limited.headers().get(header::RETRY_AFTER).is_some());
    }

    #[test]
    fn extract_client_key_uses_rightmost_valid_xff_and_rejects_invalid_values() {
        let peer: SocketAddr = "10.0.0.5:43210".parse().unwrap();
        let trusted = RateLimiter::new(RateLimitConfig::default(), true);
        let untrusted = RateLimiter::new(RateLimitConfig::default(), false);

        // Rightmost XFF wins over client-spoofed leftmost IP
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-forwarded-for",
            HeaderValue::from_static("1.1.1.1, 198.51.100.7, 203.0.113.42"),
        );
        assert_eq!(
            trusted.extract_client_key(&headers, Some(peer)),
            "203.0.113.42"
        );
        // Untrusted proxy ignores XFF completely
        assert_eq!(
            untrusted.extract_client_key(&headers, Some(peer)),
            "10.0.0.5"
        );

        // Aggregates IPv6 addresses to their /64 prefix
        let mut ipv6_headers = HeaderMap::new();
        ipv6_headers.insert(
            "x-forwarded-for",
            HeaderValue::from_static("1.2.3.4, 2001:0db8::0001, "),
        );
        assert_eq!(
            trusted.extract_client_key(&ipv6_headers, Some(peer)),
            "2001:db8::/64"
        );

        // Invalid rightmost XFF does NOT fall back to spoofed leftmost XFF; falls back to peer
        let mut bad_xff = HeaderMap::new();
        bad_xff.insert(
            "x-forwarded-for",
            HeaderValue::from_static("1.2.3.4, not-a-valid-ip"),
        );
        assert_eq!(trusted.extract_client_key(&bad_xff, Some(peer)), "10.0.0.5");

        // Invalid XFF + valid X-Real-IP uses X-Real-IP
        bad_xff.insert("x-real-ip", HeaderValue::from_static("192.0.2.99"));
        assert_eq!(
            trusted.extract_client_key(&bad_xff, Some(peer)),
            "192.0.2.99"
        );

        // Invalid X-Real-IP also falls back to peer
        let mut bad_real = HeaderMap::new();
        bad_real.insert(
            "x-real-ip",
            HeaderValue::from_static("arbitrary-client-str"),
        );
        assert_eq!(
            trusted.extract_client_key(&bad_real, Some(peer)),
            "10.0.0.5"
        );
    }

    #[test]
    fn rate_limiter_enforces_bucket_cap_and_bounded_pruning() {
        let cfg = RateLimitConfig {
            auth: RateLimitRule {
                max_requests: 5,
                window: Duration::from_secs(60),
            },
            wanikani: RateLimitRule {
                max_requests: 5,
                window: Duration::from_secs(60),
            },
            general: RateLimitRule {
                max_requests: 5,
                window: Duration::from_secs(60),
            },
        };
        let max_buckets = 20;
        let limiter =
            RateLimiter::with_limits(cfg, false, max_buckets, 10, Duration::from_secs(15));

        for i in 0..100 {
            let key = format!("198.51.100.{i}");
            let decision = limiter.check(RateLimitTier::General, &key);
            assert!(decision.allowed);
            let len = limiter.buckets.lock().unwrap().entries.len();
            assert!(
                len <= max_buckets,
                "bucket count {len} exceeded hard cap {max_buckets}"
            );
        }
    }

    #[test]
    fn env_parsing_treats_blank_app_env_and_cookie_secure_as_unset() {
        let cfg = SecurityConfig::from_env_with("127.0.0.1", |k| match k {
            "APP_ENV" => Some("".to_string()),
            "RUST_ENV" => Some("production".to_string()),
            "COOKIE_SECURE" => Some("   ".to_string()),
            _ => None,
        })
        .unwrap();
        assert!(
            cfg.cookie_secure,
            "blank APP_ENV should fall back to RUST_ENV=production and blank COOKIE_SECURE should stay true"
        );

        // Explicit non-blank COOKIE_SECURE=false still overrides
        let explicit_false = SecurityConfig::from_env_with("127.0.0.1", |k| match k {
            "APP_ENV" => Some("   ".to_string()),
            "RUST_ENV" => Some("production".to_string()),
            "COOKIE_SECURE" => Some("false".to_string()),
            _ => None,
        })
        .unwrap();
        assert!(!explicit_false.cookie_secure);

        // Non-blank APP_ENV=development takes precedence over RUST_ENV=production
        let dev = SecurityConfig::from_env_with("127.0.0.1", |k| match k {
            "APP_ENV" => Some("development".to_string()),
            "RUST_ENV" => Some("production".to_string()),
            "COOKIE_SECURE" => Some("".to_string()),
            _ => None,
        })
        .unwrap();
        assert!(!dev.cookie_secure);
    }

    #[test]
    fn ipv6_keys_aggregate_to_slash_64_prefix_and_unmap_ipv4() {
        let trusted = RateLimiter::new(RateLimitConfig::default(), true);
        let untrusted = RateLimiter::new(RateLimitConfig::default(), false);

        // Two different interface IDs inside the same /64 collide to the same rate-limit key
        let mut h1 = HeaderMap::new();
        h1.insert(
            "x-forwarded-for",
            HeaderValue::from_static("2001:db8:85a3:0001:1111:2222:3333:4444"),
        );
        let mut h2 = HeaderMap::new();
        h2.insert(
            "x-forwarded-for",
            HeaderValue::from_static("2001:db8:85a3:0001:aaaa:bbbb:cccc:dddd"),
        );
        let key1 = trusted.extract_client_key(&h1, None);
        let key2 = trusted.extract_client_key(&h2, None);
        assert_eq!(key1, "2001:db8:85a3:1::/64");
        assert_eq!(key1, key2);

        // Distinct /64 stays separate
        let mut h3 = HeaderMap::new();
        h3.insert(
            "x-forwarded-for",
            HeaderValue::from_static("2001:db8:85a3:0002::1"),
        );
        assert_eq!(
            trusted.extract_client_key(&h3, None),
            "2001:db8:85a3:2::/64"
        );

        // Peer IPv6 also aggregates to /64; IPv4-mapped IPv6 unmaps to IPv4
        let v6_peer: SocketAddr = "[2001:db8:abcd:ef01::99]:54321".parse().unwrap();
        assert_eq!(
            untrusted.extract_client_key(&HeaderMap::new(), Some(v6_peer)),
            "2001:db8:abcd:ef01::/64"
        );
        let mapped_peer: SocketAddr = "[::ffff:203.0.113.5]:54321".parse().unwrap();
        assert_eq!(
            untrusted.extract_client_key(&HeaderMap::new(), Some(mapped_peer)),
            "203.0.113.5"
        );
    }

    #[test]
    fn rate_limiter_evicts_low_count_entries_before_actively_throttled_ips() {
        let cfg = RateLimitConfig {
            auth: RateLimitRule {
                max_requests: 3,
                window: Duration::from_secs(60),
            },
            ..RateLimitConfig::default()
        };
        let limiter = RateLimiter::with_limits(cfg, false, 10, 5, Duration::from_secs(15));

        // Exhaust the Auth tier for an abusive IP first (oldest window_start, highest count = 3)
        let abuser = "203.0.113.66";
        for _ in 0..3 {
            assert!(limiter.check(RateLimitTier::Auth, abuser).allowed);
        }
        assert!(!limiter.check(RateLimitTier::Auth, abuser).allowed);

        // Fill remaining capacity and trigger eviction with idle 1-request IPs
        for i in 0..15 {
            let idle_ip = format!("198.51.100.{i}");
            assert!(limiter.check(RateLimitTier::Auth, &idle_ip).allowed);
        }

        // The actively throttled abusive IP must still be tracked and blocked
        assert!(
            !limiter.check(RateLimitTier::Auth, abuser).allowed,
            "actively throttled IP must not be evicted before idle 1-request entries"
        );
    }

    #[test]
    fn rate_limiter_evicts_busy_general_entries_before_throttled_auth_entries() {
        let limiter = RateLimiter::with_limits(
            RateLimitConfig::default(),
            false,
            10,
            5,
            Duration::from_secs(15),
        );

        // Throttle an Auth client at its limit of 10 (a raw count below the General clients below).
        let abuser = "203.0.113.77";
        for _ in 0..10 {
            assert!(limiter.check(RateLimitTier::Auth, abuser).allowed);
        }
        assert!(!limiter.check(RateLimitTier::Auth, abuser).allowed);

        // Busy but unthrottled General clients with higher raw counts fill the remaining capacity.
        for i in 0..20 {
            let ip = format!("198.51.100.{i}");
            for _ in 0..50 {
                assert!(limiter.check(RateLimitTier::General, &ip).allowed);
            }
        }

        assert!(
            !limiter.check(RateLimitTier::Auth, abuser).allowed,
            "a throttled Auth entry must outlive unthrottled General entries under eviction"
        );
    }

    #[test]
    fn bracketed_ipv6_loopback_host_is_treated_as_local() {
        let bracketed = SecurityConfig::from_env_with("[::1]", |_| None).unwrap();
        assert!(
            !bracketed.cookie_secure,
            "HOST=[::1] in dev should be treated as local host so cookie_secure defaults to false"
        );

        let plain_v6 = SecurityConfig::from_env_with("::1", |_| None).unwrap();
        assert!(!plain_v6.cookie_secure);

        let public_host = SecurityConfig::from_env_with("0.0.0.0", |_| None).unwrap();
        assert!(public_host.cookie_secure);

        let bracketed_unspecified = SecurityConfig::from_env_with("[::]", |_| None).unwrap();
        assert!(bracketed_unspecified.cookie_secure);
    }
}
