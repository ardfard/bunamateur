use axum::{
    Json, Router,
    extract::Request,
    http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use bunamateur::{
    audio::{AudioConfig, AudioService},
    crypto::TokenCipher,
    db::{AppState, DEFAULT_DATABASE_URL, sanitize_database_url, spawn_wanikani_auto_sync_worker},
    email::{EmailConfig, build_email_sender},
    oauth::GoogleOAuthConfig,
    observability::{
        accepts_gzip, compute_weak_etag, gzip_compress, init_tracing, is_compressible_mime,
        matches_if_none_match, metrics_middleware, shutdown_signal, static_cache_control,
    },
    routes,
    security::{SecurityConfig, build_cors_layer},
};
use rust_embed::RustEmbed;
use serde_json::json;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

#[derive(RustEmbed)]
#[folder = "frontend/dist"]
struct FrontendAssets;

fn parse_bind_addr(host: &str, port: u16) -> anyhow::Result<SocketAddr> {
    let trimmed = host.trim();
    let unbracketed = trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(trimmed);
    let ip: IpAddr = if unbracketed.eq_ignore_ascii_case("localhost") {
        IpAddr::V4(Ipv4Addr::LOCALHOST)
    } else {
        unbracketed
            .parse()
            .map_err(|e| anyhow::anyhow!("Invalid HOST IP address '{}': {}", host, e))?
    };
    Ok(SocketAddr::new(ip, port))
}

async fn security_headers_middleware(cookie_secure: bool, req: Request, next: Next) -> Response {
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    if cookie_secure {
        headers.insert(
            header::STRICT_TRANSPORT_SECURITY,
            HeaderValue::from_static("max-age=31536000; includeSubDomains"),
        );
    }
    resp
}

fn build_asset_response(
    req_headers: &HeaderMap,
    path: &str,
    content_type: &str,
    bytes: Vec<u8>,
    is_head: bool,
) -> Response {
    let etag = compute_weak_etag(&bytes);
    let cache_control = static_cache_control(path);

    if matches_if_none_match(req_headers, &etag) {
        let mut resp = StatusCode::NOT_MODIFIED.into_response();
        let headers = resp.headers_mut();
        if let Ok(val) = HeaderValue::from_str(&etag) {
            headers.insert(header::ETAG, val);
        }
        headers.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static(cache_control),
        );
        headers.insert(header::VARY, HeaderValue::from_static("Accept-Encoding"));
        return resp;
    }

    let (body, is_gzipped) =
        if bytes.len() >= 512 && is_compressible_mime(content_type) && accepts_gzip(req_headers) {
            match gzip_compress(&bytes) {
                Some(compressed) => (compressed, true),
                None => (bytes, false),
            }
        } else {
            (bytes, false)
        };

    let body_len = body.len();
    let mut resp = if is_head {
        StatusCode::OK.into_response()
    } else {
        (StatusCode::OK, body).into_response()
    };
    let headers = resp.headers_mut();
    if is_head && let Ok(len) = HeaderValue::from_str(&body_len.to_string()) {
        headers.insert(header::CONTENT_LENGTH, len);
    }
    if let Ok(ct) = HeaderValue::from_str(content_type) {
        headers.insert(header::CONTENT_TYPE, ct);
    }
    if is_gzipped {
        headers.insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
    }
    if let Ok(val) = HeaderValue::from_str(&etag) {
        headers.insert(header::ETAG, val);
    }
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(cache_control),
    );
    headers.insert(header::VARY, HeaderValue::from_static("Accept-Encoding"));
    resp
}

async fn static_handler(method: Method, uri: Uri, headers: HeaderMap) -> Response {
    let path = uri.path().trim_start_matches('/');

    // Defense-in-depth: never serve SPA index.html for unmatched /api paths
    if path == "api" || path.starts_with("api/") {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "Not found" }))).into_response();
    }

    if method != Method::GET && method != Method::HEAD {
        let mut resp = StatusCode::METHOD_NOT_ALLOWED.into_response();
        resp.headers_mut()
            .insert(header::ALLOW, HeaderValue::from_static("GET, HEAD"));
        return resp;
    }

    let is_head = method == Method::HEAD;

    // Try exact static asset first
    if !path.is_empty()
        && let Some(content) = FrontendAssets::get(path)
    {
        let mime = mime_guess::from_path(path).first_or_octet_stream();
        return build_asset_response(
            &headers,
            path,
            mime.as_ref(),
            content.data.into_owned(),
            is_head,
        );
    }

    // SPA fallback to index.html (never immutable-cached so new deploys take effect immediately)
    match FrontendAssets::get("index.html") {
        Some(content) => build_asset_response(
            &headers,
            "index.html",
            "text/html; charset=utf-8",
            content.data.into_owned(),
            is_head,
        ),
        None => (
            StatusCode::SERVICE_UNAVAILABLE,
            "Frontend assets not built yet. Run `cd frontend && bun run build` before `cargo build`.",
        )
            .into_response(),
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_tracing();

    let database_url =
        std::env::var("DATABASE_URL").unwrap_or_else(|_| DEFAULT_DATABASE_URL.to_string());
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8080);
    let host = std::env::var("HOST")
        .ok()
        .map(|h| h.trim().to_string())
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| "127.0.0.1".to_string());

    let cipher = TokenCipher::from_env()?;
    let security = SecurityConfig::from_env(&host)?;
    let email_config = EmailConfig::from_env()?;
    let mailer = build_email_sender(&email_config)?;
    let google_oauth = GoogleOAuthConfig::from_env(&email_config.app_public_url);
    let audio_service = AudioService::new(AudioConfig::from_env());
    let cors = build_cors_layer(&security)?;

    let state = AppState::connect_with_config(&database_url, cipher, security)
        .await?
        .with_mailer(mailer, email_config.app_public_url.clone())
        .with_google_oauth(google_oauth)
        .with_audio(audio_service);
    tracing::info!(
        "PostgreSQL database connected, migrated, and seeded ({})",
        sanitize_database_url(&database_url)
    );
    tracing::info!(
        allowed_origins = ?state.security.allowed_origins,
        cookie_secure = state.security.cookie_secure,
        session_ttl_days = state.security.session_ttl_days,
        email_provider = state.mailer.provider_name(),
        google_oauth_enabled = state.google_oauth.is_enabled(),
        audio_provider = state.audio.config().provider_name(),
        "Security, auth & media configuration active"
    );

    spawn_wanikani_auto_sync_worker(state.clone());

    let api = routes::api_router(&state);
    let ops = routes::ops_router();
    let metrics = state.metrics.clone();
    let cookie_secure = state.security.cookie_secure;
    let app = Router::new()
        .merge(ops)
        .nest("/api", api)
        .fallback(static_handler)
        .layer(middleware::from_fn(move |req, next| {
            metrics_middleware(metrics.clone(), req, next)
        }))
        .layer(cors)
        .layer(middleware::from_fn(move |req, next| {
            security_headers_middleware(cookie_secure, req, next)
        }))
        .with_state(state);

    let addr = parse_bind_addr(&host, port)?;
    tracing::info!("BunAmateur (文アマ) running at http://{}", addr);

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;
    tracing::info!("BunAmateur (文アマ) shutdown complete");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, routing::get};
    use tower::ServiceExt;

    #[test]
    fn parse_bind_addr_supports_ipv4_and_ipv6() {
        assert_eq!(
            parse_bind_addr("127.0.0.1", 8080).unwrap(),
            "127.0.0.1:8080".parse::<SocketAddr>().unwrap()
        );
        assert_eq!(
            parse_bind_addr("::1", 8080).unwrap(),
            "[::1]:8080".parse::<SocketAddr>().unwrap()
        );
        assert_eq!(
            parse_bind_addr("[::1]", 9000).unwrap(),
            "[::1]:9000".parse::<SocketAddr>().unwrap()
        );
        assert_eq!(
            parse_bind_addr("::", 8080).unwrap(),
            "[::]:8080".parse::<SocketAddr>().unwrap()
        );
        assert_eq!(
            parse_bind_addr("localhost", 8080).unwrap(),
            "127.0.0.1:8080".parse::<SocketAddr>().unwrap()
        );
        assert!(parse_bind_addr("not-an-ip", 8080).is_err());
    }

    #[tokio::test]
    async fn security_headers_middleware_sets_headers_and_conditional_hsts() {
        let app_insecure = Router::new()
            .route("/ping", get(|| async { StatusCode::OK }))
            .layer(middleware::from_fn(|req, next| {
                security_headers_middleware(false, req, next)
            }));

        let resp = app_insecure
            .oneshot(Request::builder().uri("/ping").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(
            resp.headers().get(header::X_CONTENT_TYPE_OPTIONS).unwrap(),
            "nosniff"
        );
        assert_eq!(resp.headers().get(header::X_FRAME_OPTIONS).unwrap(), "DENY");
        assert_eq!(
            resp.headers().get(header::REFERRER_POLICY).unwrap(),
            "no-referrer"
        );
        assert!(
            resp.headers()
                .get(header::STRICT_TRANSPORT_SECURITY)
                .is_none()
        );

        let app_secure = Router::new()
            .route("/ping", get(|| async { StatusCode::OK }))
            .layer(middleware::from_fn(|req, next| {
                security_headers_middleware(true, req, next)
            }));

        let resp = app_secure
            .oneshot(Request::builder().uri("/ping").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(
            resp.headers()
                .get(header::STRICT_TRANSPORT_SECURITY)
                .unwrap(),
            "max-age=31536000; includeSubDomains"
        );
    }

    #[tokio::test]
    async fn static_handler_rejects_non_get_head_and_never_serves_spa_for_api() {
        let app = Router::new().fallback(static_handler);

        // Non-GET/HEAD on SPA route -> 405
        let post_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/dashboard")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(post_resp.status(), StatusCode::METHOD_NOT_ALLOWED);
        assert_eq!(post_resp.headers().get(header::ALLOW).unwrap(), "GET, HEAD");

        // Unmatched /api/* -> 404 JSON (not index.html)
        let api_get = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/api/does-not-exist")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(api_get.status(), StatusCode::NOT_FOUND);
        assert_eq!(
            api_get.headers().get(header::CONTENT_TYPE).unwrap(),
            "application/json"
        );

        let api_post = app
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/does-not-exist")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(api_post.status(), StatusCode::NOT_FOUND);
    }
}
