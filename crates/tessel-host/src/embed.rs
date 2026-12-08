//! The web client, embedded from `client/dist` at build time (`build.rs` insists it exists).
//!
//! Served on the LAN listener with an SPA fallback to `index.html`. Hashed files under `assets/`
//! are cached forever; `index.html` is revalidated so a new build is picked up. Setting
//! `TESSEL_CLIENT_DIR` serves a client from disk instead (for iterating on the client).
use axum::{
    http::{header, StatusCode, Uri},
    response::{IntoResponse, Response},
    Router,
};
use rust_embed::{EmbeddedFile, RustEmbed};
use std::path::PathBuf;
use tower_http::compression::{Compression, CompressionLayer};
use tower_http::services::{ServeDir, ServeFile};

#[derive(RustEmbed)]
#[folder = "../../client/dist"]
struct Dist;

/// Env var naming a client directory to serve from disk instead of the embedded copy.
pub const CLIENT_DIR_ENV: &str = "TESSEL_CLIENT_DIR";

/// The `TESSEL_CLIENT_DIR` override, if set.
pub fn client_dir_override() -> Option<PathBuf> {
    std::env::var_os(CLIENT_DIR_ENV).filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn respond(path: &str, file: EmbeddedFile) -> Response {
    let cache = if path.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
    (
        [(header::CONTENT_TYPE, file.metadata.mimetype().to_string()), (header::CACHE_CONTROL, cache.to_string())],
        file.data,
    )
        .into_response()
}

/// An embedded file by path (no leading slash), if it exists.
pub fn file(path: &str) -> Option<Response> {
    Dist::get(path).map(|f| respond(path, f))
}

/// A client file by path (no leading slash): from `dir` when given, else embedded. Same cache
/// rules either way.
pub async fn client_file(dir: Option<&PathBuf>, path: &str) -> Option<Response> {
    let Some(dir) = dir else { return file(path) };
    // Only plain relative paths under `dir`.
    if path.split('/').any(|seg| seg.is_empty() || seg == "." || seg == ".." || seg.contains(['\\', ':'])) {
        return None;
    }
    let bytes = tokio::fs::read(dir.join(path)).await.ok()?;
    let mime = mime_guess::from_path(path).first_or_octet_stream().to_string();
    let cache = if path.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
    Some(([(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, cache.to_string())], bytes).into_response())
}

/// Embedded file names (for finding hashed asset names).
pub fn names() -> impl Iterator<Item = String> {
    Dist::iter().map(|n| n.into_owned())
}

/// Embedded client: exact file, else 404 for a missing `assets/` file, else `index.html`.
pub async fn serve(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    if let Some(r) = file(path) {
        return r;
    }
    if path.starts_with("assets/") {
        return StatusCode::NOT_FOUND.into_response();
    }
    file("index.html").unwrap_or_else(|| StatusCode::NOT_FOUND.into_response())
}

/// `router` plus the client as its fallback: from `dir` when given, else embedded. Compressed
/// (br/gzip) when the browser accepts it.
pub fn with_client(router: Router, dir: Option<&PathBuf>) -> Router {
    match dir {
        Some(dir) => {
            // Same rules as embedded: a missing asset is 404, anything else falls back to index.
            let assets = ServeDir::new(dir.join("assets"));
            let serve = ServeDir::new(dir).fallback(ServeFile::new(dir.join("index.html")));
            router.nest_service("/assets", Compression::new(assets)).fallback_service(Compression::new(serve))
        }
        None => router.fallback(axum::routing::get(serve).layer(CompressionLayer::new())),
    }
}
