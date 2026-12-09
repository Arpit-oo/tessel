//! Wallpaper and card images: uploaded by a paired device, stored by content hash under
//! `<config>/wallpapers`, served back only with a valid token. The PC editor uses the same
//! handlers on the loopback listener, where the loopback guard stands in for the token.
use crate::app::AppState;
use axum::{
    body::Body,
    extract::{Path, Query, Request, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::Arc;

type Shared = Arc<AppState>;

/// Largest accepted upload.
pub const MAX_UPLOAD: usize = 15 * 1024 * 1024;

#[derive(Deserialize)]
pub struct TokenQuery {
    token: Option<String>,
}

#[derive(Serialize)]
struct UploadResp {
    file: String,
}

/// File extension for JPEG, PNG or WebP by magic bytes.
fn sniff(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if b.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("png")
    } else if b.len() >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

/// `<64 lowercase hex>.(jpg|png|webp)` and nothing else; returns the extension.
fn valid_name(name: &str) -> Option<&str> {
    let (stem, ext) = name.split_once('.')?;
    let hex_ok = stem.len() == 64 && stem.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c));
    (hex_ok && matches!(ext, "jpg" | "png" | "webp")).then_some(ext)
}

fn authorized(st: &AppState, q: &TokenQuery) -> bool {
    q.token.as_deref().and_then(|t| st.devices.verify(t)).is_some()
}

/// Read the body up to [`MAX_UPLOAD`]. `None` if it is larger. The rest of an oversized body is read
/// and dropped (up to a hard cap) so the client gets the 413 instead of a connection reset.
async fn read_limited(body: Body) -> Option<Vec<u8>> {
    use futures_util::StreamExt;
    let mut stream = body.into_data_stream();
    let mut buf = Vec::new();
    let mut seen = 0usize;
    while let Some(chunk) = stream.next().await {
        let Ok(chunk) = chunk else { return None };
        seen += chunk.len();
        if seen > MAX_UPLOAD * 2 {
            return None;
        }
        if seen <= MAX_UPLOAD {
            buf.extend_from_slice(&chunk);
        }
    }
    (seen <= MAX_UPLOAD).then_some(buf)
}

/// `POST /api/media?token=`: raw image bytes in, `{"file": "<sha256>.<ext>"}` out.
pub async fn upload(State(st): State<Shared>, Query(q): Query<TokenQuery>, req: Request) -> Response {
    if !authorized(&st, &q) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    store(st, req).await
}

/// `POST /api/media` on the loopback listener (PC editor): as [`upload`], no token.
pub async fn upload_local(State(st): State<Shared>, req: Request) -> Response {
    store(st, req).await
}

/// Write `bytes` (an image of type `ext`) as `<config>/wallpapers/<sha256>.<ext>` unless it is
/// already there; returns the file name.
fn write_media(config_dir: &std::path::Path, bytes: &[u8], ext: &str) -> std::io::Result<String> {
    let file = format!("{}.{ext}", hex::encode(Sha256::digest(bytes)));
    let dir = config_dir.join("wallpapers");
    let path = dir.join(&file);
    if !path.exists() {
        std::fs::create_dir_all(&dir)?;
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, &path)?;
    }
    Ok(file)
}

/// Store a picture fetched by the host itself (an imported theme's background): at most
/// [`MAX_UPLOAD`], JPEG / PNG / WebP by its bytes, and it must decode as that image. Blocking
/// (decodes the whole picture, one at a time); returns the file name.
pub fn store_fetched(config_dir: &std::path::Path, bytes: &[u8]) -> Result<String, String> {
    if bytes.len() > MAX_UPLOAD {
        return Err("larger than 15 MB".into());
    }
    let ext = sniff(bytes).ok_or("not a JPEG, PNG or WebP image")?;
    let format = match ext {
        "jpg" => image::ImageFormat::Jpeg,
        "png" => image::ImageFormat::Png,
        _ => image::ImageFormat::WebP,
    };
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    limits.max_alloc = Some(320 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().map_err(|e| format!("does not decode as an image ({e})"))?;
    write_media(config_dir, bytes, ext).map_err(|e| format!("could not save it ({e})"))
}

async fn store(st: Shared, req: Request) -> Response {
    let Some(bytes) = read_limited(req.into_body()).await else {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    };
    let Some(ext) = sniff(&bytes) else {
        return (StatusCode::UNSUPPORTED_MEDIA_TYPE, "only JPEG, PNG or WebP images").into_response();
    };
    let dir = st.config_dir.clone();
    let stored = tokio::task::spawn_blocking(move || write_media(&dir, &bytes, ext)).await;
    match stored {
        Ok(Ok(file)) => Json(UploadResp { file }).into_response(),
        other => {
            tracing::error!("could not store media: {other:?}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

/// `GET /media/<sha256>.<ext>?token=`
pub async fn serve(State(st): State<Shared>, Path(name): Path<String>, Query(q): Query<TokenQuery>) -> Response {
    if !authorized(&st, &q) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    send_file(&st, &name).await
}

/// `GET /media/<sha256>.<ext>` on the loopback listener (PC editor): as [`serve`], no token.
pub async fn serve_local(State(st): State<Shared>, Path(name): Path<String>) -> Response {
    send_file(&st, &name).await
}

async fn send_file(st: &AppState, name: &str) -> Response {
    let Some(ext) = valid_name(name) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mime = match ext {
        "jpg" => "image/jpeg",
        "png" => "image/png",
        _ => "image/webp",
    };
    match tokio::fs::read(st.config_dir.join("wallpapers").join(name)).await {
        Ok(bytes) => Response::builder()
            .header(header::CONTENT_TYPE, mime)
            .header(header::CACHE_CONTROL, "private, max-age=31536000, immutable")
            .body(Body::from(bytes))
            .unwrap(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}
