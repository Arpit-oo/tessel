//! Import an Omarchy theme from its git repository (Customise > "Import Omarchy theme").
//!
//! The deck sends `theme_import` with a URL; the host (which has the internet connection; the
//! tablet may not) reads the repository's file list, fetches `colors.toml` (else `alacritty.toml`)
//! and up to [`MAX_BACKGROUNDS`] pictures from `backgrounds/`, and saves the theme as
//! `themes/<slug>.toml` in the config dir, its pictures in `wallpapers/` like uploads. The config
//! reloads and every snapshot lists the theme; applying it is a normal preset tap
//! (`imported-<slug>`). Progress and errors go back to the asking session as `theme_status`.
//!
//! When GitHub's API limit is used up, or raw.githubusercontent.com is unreachable (some networks
//! block it), the repository archive from codeload.github.com is read instead.
//!
//! Only `https://` URLs on github.com, api.github.com, raw.githubusercontent.com,
//! codeload.github.com and gitlab.com are ever requested (redirects elsewhere are not followed);
//! every response is size-capped; nothing from the theme runs: TOML is parsed, pictures are
//! decoded and stored.
use crate::app::{AppState, Session};
use crate::protocol::{ServerMsg, ThemeState};
use crate::widgets::BoxFut;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tessel_core::omarchy::{label_from_slug, slug_from_repo, valid_slug, ImportedTheme, Palette, IMPORTED_PREFIX};

/// Pictures kept from a theme's `backgrounds/`.
pub const MAX_BACKGROUNDS: usize = 4;
/// Largest file list (GitHub's recursive tree JSON).
const MAX_TREE: usize = 4 * 1024 * 1024;
/// Largest `colors.toml` / `alacritty.toml`.
const MAX_TOML: usize = 256 * 1024;
/// Longest a whole import may take.
pub const DEADLINE: Duration = Duration::from_secs(150);
/// Hosts the importer may talk to.
pub const ALLOWED_HOSTS: [&str; 5] = ["github.com", "api.github.com", "raw.githubusercontent.com", "codeload.github.com", "gitlab.com"];
const IMAGE_EXTS: [&str; 4] = ["jpg", "jpeg", "png", "webp"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Forge {
    GitHub,
    GitLab,
}

/// A theme repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub forge: Forge,
    pub owner: String,
    pub repo: String,
}

/// `seg` with everything outside RFC 3986's unreserved set percent-encoded.
fn encode(seg: &str) -> String {
    seg.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn encode_path(path: &str) -> String {
    path.split('/').map(encode).collect::<Vec<_>>().join("/")
}

impl Source {
    fn host(&self) -> &'static str {
        match self.forge {
            Forge::GitHub => "github.com",
            Forge::GitLab => "gitlab.com",
        }
    }

    fn forge_name(&self) -> &'static str {
        match self.forge {
            Forge::GitHub => "GitHub",
            Forge::GitLab => "GitLab",
        }
    }

    /// `https://github.com/<owner>/<repo>`.
    pub fn url(&self) -> String {
        format!("https://{}/{}/{}", self.host(), self.owner, self.repo)
    }

    /// The repository's whole file list.
    pub fn tree_url(&self) -> String {
        match self.forge {
            Forge::GitHub => format!("https://api.github.com/repos/{}/{}/git/trees/HEAD?recursive=1", self.owner, self.repo),
            Forge::GitLab => format!(
                "https://gitlab.com/api/v4/projects/{}%2F{}/repository/tree?recursive=true&per_page=100",
                encode(&self.owner),
                encode(&self.repo)
            ),
        }
    }

    /// A file on the default branch.
    pub fn raw_url(&self, path: &str) -> String {
        match self.forge {
            Forge::GitHub => format!("https://raw.githubusercontent.com/{}/{}/HEAD/{}", self.owner, self.repo, encode_path(path)),
            Forge::GitLab => format!("https://gitlab.com/{}/{}/-/raw/HEAD/{}", self.owner, self.repo, encode_path(path)),
        }
    }

    /// The default branch as a `.tar.gz` (not counted against GitHub's API limit).
    pub fn archive_url(&self) -> String {
        match self.forge {
            Forge::GitHub => format!("https://codeload.github.com/{}/{}/tar.gz/HEAD", self.owner, self.repo),
            Forge::GitLab => format!("https://gitlab.com/{}/{}/-/archive/HEAD/{}-HEAD.tar.gz", self.owner, self.repo, self.repo),
        }
    }
}

const HOW: &str = "Paste a theme's git URL, like https://github.com/owner/omarchy-name-theme";

fn valid_name(s: &str) -> bool {
    !s.is_empty() && s.len() <= 100 && !s.starts_with('.') && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

/// A theme repository from what the user pasted: `https://github.com/<owner>/<repo>` (with or
/// without the scheme, `www.`, a `.git` suffix, a trailing `/tree/...`), `git@github.com:o/r.git`,
/// `owner/repo` (GitHub), or the same on gitlab.com. Anything else is refused with a reason.
pub fn parse_source(input: &str) -> Result<Source, String> {
    let s = input.trim();
    if s.is_empty() {
        return Err(HOW.into());
    }
    let rest = if let Some(r) = s.strip_prefix("git@") {
        r.replacen(':', "/", 1)
    } else if let Some((scheme, r)) = s.split_once("://") {
        if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
            return Err(format!("Only https:// links can be imported. {HOW}"));
        }
        r.to_string()
    } else {
        s.to_string()
    };
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    let segs: Vec<&str> = rest.split('/').filter(|p| !p.is_empty()).collect();
    let (forge, path) = match segs.first().map(|h| h.to_ascii_lowercase()) {
        Some(h) if h == "github.com" || h == "www.github.com" => (Forge::GitHub, &segs[1..]),
        Some(h) if h == "gitlab.com" || h == "www.gitlab.com" => (Forge::GitLab, &segs[1..]),
        Some(h) if h.contains('.') || h.contains(':') => {
            return Err("Only themes on github.com or gitlab.com can be imported.".into());
        }
        // `owner/repo`: GitHub.
        Some(_) if segs.len() == 2 => (Forge::GitHub, &segs[..]),
        _ => return Err(HOW.into()),
    };
    let [owner, repo, ..] = path else {
        return Err(format!("That link doesn't name a repository. {HOW}"));
    };
    let repo = repo.strip_suffix(".git").unwrap_or(repo);
    if !valid_name(owner) || !valid_name(repo) {
        return Err(format!("That doesn't look like a repository name. {HOW}"));
    }
    Ok(Source { forge, owner: owner.to_string(), repo: repo.to_string() })
}

/// Whether the importer may request `url`: `https://` on one of [`ALLOWED_HOSTS`].
pub fn allowed(url: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|u| {
        u.scheme() == "https" && u.port().is_none() && u.host_str().is_some_and(|h| ALLOWED_HOSTS.contains(&h))
    })
}

#[derive(Debug, Clone, PartialEq)]
pub enum FetchError {
    NotFound,
    RateLimited,
    TooLarge,
    Status(u16),
    Net(String),
}

/// One GET, the body capped at `max` bytes. Behind a trait so tests never touch the network.
pub trait Fetch: Send + Sync {
    fn get<'a>(&'a self, url: &'a str, max: usize) -> BoxFut<'a, Result<Vec<u8>, FetchError>>;
}

/// The real fetcher: rustls, timeouts, only [`allowed`] URLs (redirects included).
pub struct Http {
    client: reqwest::Client,
}

impl Default for Http {
    fn default() -> Self {
        let policy = reqwest::redirect::Policy::custom(|a| {
            if a.previous().len() >= 5 || !allowed(a.url().as_str()) {
                a.stop()
            } else {
                a.follow()
            }
        });
        let client = reqwest::Client::builder()
            .user_agent(format!("Tessel/{} (+https://github.com/Arpit-oo/tessel)", env!("CARGO_PKG_VERSION")))
            .https_only(true)
            .redirect(policy)
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(60))
            .build()
            .expect("http client");
        Http { client }
    }
}

impl Fetch for Http {
    fn get<'a>(&'a self, url: &'a str, max: usize) -> BoxFut<'a, Result<Vec<u8>, FetchError>> {
        Box::pin(async move {
            if !allowed(url) {
                return Err(FetchError::Net(format!("{url} is not an allowed address")));
            }
            let mut resp = self
                .client
                .get(url)
                .header("Accept", "application/vnd.github+json, application/json;q=0.9, */*;q=0.8")
                .send()
                .await
                .map_err(|e| FetchError::Net(e.without_url().to_string()))?;
            let status = resp.status().as_u16();
            if !resp.status().is_success() {
                let spent = resp.headers().get("x-ratelimit-remaining").and_then(|v| v.to_str().ok()) == Some("0");
                return Err(match status {
                    404 => FetchError::NotFound,
                    429 => FetchError::RateLimited,
                    403 if spent => FetchError::RateLimited,
                    s => FetchError::Status(s),
                });
            }
            if resp.content_length().is_some_and(|n| n > max as u64) {
                return Err(FetchError::TooLarge);
            }
            let mut body = Vec::new();
            while let Some(chunk) = resp.chunk().await.map_err(|e| FetchError::Net(e.without_url().to_string()))? {
                if body.len() + chunk.len() > max {
                    return Err(FetchError::TooLarge);
                }
                body.extend_from_slice(&chunk);
            }
            Ok(body)
        })
    }
}

/// A file in the repository (`size` when the forge tells it).
#[derive(Debug, Clone, PartialEq)]
struct Entry {
    path: String,
    size: Option<u64>,
}

fn parse_tree(forge: Forge, body: &[u8]) -> Result<Vec<Entry>, String> {
    let v: serde_json::Value = serde_json::from_slice(body).map_err(|_| "The repository's file list didn't make sense".to_string())?;
    let items = match forge {
        Forge::GitHub => v.get("tree").and_then(|t| t.as_array()),
        Forge::GitLab => v.as_array(),
    }
    .ok_or("The repository's file list didn't make sense")?;
    Ok(items
        .iter()
        .filter(|i| i.get("type").and_then(|t| t.as_str()) == Some("blob"))
        .filter_map(|i| {
            Some(Entry { path: i.get("path")?.as_str()?.to_string(), size: i.get("size").and_then(|s| s.as_u64()) })
        })
        .collect())
}

/// The shallowest file called `name` (the repository root first).
fn find<'a>(tree: &'a [Entry], name: &str) -> Option<&'a Entry> {
    tree.iter()
        .filter(|e| e.path == name || e.path.ends_with(&format!("/{name}")))
        .min_by_key(|e| (e.path.matches('/').count(), e.path.clone()))
}

/// Pictures in a top-level `backgrounds/` folder, in name order (numbers in order: 2 before 10).
fn backgrounds(tree: &[Entry]) -> Vec<&Entry> {
    let mut out: Vec<&Entry> = tree
        .iter()
        .filter(|e| e.path.starts_with("backgrounds/"))
        .filter(|e| {
            let ext = e.path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
            IMAGE_EXTS.contains(&ext.as_str())
        })
        .collect();
    let key = |p: &str| {
        let name = p.rsplit('/').next().unwrap_or(p).to_ascii_lowercase();
        let digits: String = name.chars().take_while(|c| c.is_ascii_digit()).collect();
        (digits.parse::<u64>().unwrap_or(u64::MAX), name)
    };
    out.sort_by_key(|e| key(&e.path));
    out
}

/// What [`fetch_theme`] brought back.
pub struct Fetched {
    pub palette: Palette,
    /// `(path in the repository, bytes)`, in order.
    pub images: Vec<(String, Vec<u8>)>,
    /// Pictures left out, with why.
    pub skipped: Vec<String>,
}

fn net_error(src: &Source, e: FetchError, what: &str) -> String {
    let forge = src.forge_name();
    match e {
        FetchError::NotFound => format!(
            "Couldn't find {}/{} on {forge}. Check the link (private repositories can't be imported).",
            src.owner, src.repo
        ),
        FetchError::RateLimited => format!("{forge}'s rate limit for this PC is used up. Try again in an hour."),
        FetchError::TooLarge => format!("The theme's {what} is too large."),
        FetchError::Status(s) => format!("{forge} answered {s} while reading the {what}. Try again later."),
        FetchError::Net(m) => format!("Couldn't reach {forge} ({m}). Is the PC online?"),
    }
}

/// Largest repository archive (the fallback when the file list or raw files can't be had).
pub const MAX_ARCHIVE: usize = 100 * 1024 * 1024;

/// Files of a gzipped tar archive (GitHub / GitLab repository archives): each regular file's
/// path, with the archive's top folder (`<repo>-<sha>/`) taken off, and its size. Reads
/// `ustar` names (with `prefix`), GNU long names (`L`) and pax `path` records (`x`).
fn tar_walk(gz: &[u8], mut each: impl FnMut(&str, u64, &mut dyn std::io::Read) -> std::io::Result<bool>) -> Result<(), String> {
    use std::io::Read;
    let bad = |e: std::io::Error| format!("The theme's archive is damaged ({e})");
    if !gz.starts_with(&[0x1f, 0x8b]) {
        return Err("The theme's archive is damaged (not gzip)".into());
    }
    let mut r = flate2::read::GzDecoder::new(gz);
    let mut header = [0u8; 512];
    let mut long_name: Option<String> = None;
    let mut entries = 0usize;
    loop {
        if let Err(e) = r.read_exact(&mut header) {
            // Some writers leave out the closing zero blocks; an archive with nothing in it is
            // not a repository.
            return if e.kind() == std::io::ErrorKind::UnexpectedEof && entries > 0 { Ok(()) } else { Err(bad(e)) };
        }
        entries += 1;
        if header.iter().all(|&b| b == 0) {
            return Ok(());
        }
        let field = |a: usize, b: usize| {
            let s = &header[a..b];
            String::from_utf8_lossy(&s[..s.iter().position(|&c| c == 0).unwrap_or(s.len())]).into_owned()
        };
        let size = u64::from_str_radix(field(124, 136).trim(), 8).map_err(|_| "The theme's archive is damaged".to_string())?;
        let padded = size.div_ceil(512) * 512;
        let kind = header[156];
        {
        let mut body = (&mut r).take(size);
        match kind {
            b'L' | b'x' => {
                let mut meta = Vec::new();
                body.read_to_end(&mut meta).map_err(bad)?;
                let meta = String::from_utf8_lossy(&meta);
                long_name = if kind == b'L' {
                    Some(meta.trim_end_matches('\0').to_string())
                } else {
                    meta.lines().find_map(|l| l.split_once(" path=").map(|(_, p)| p.to_string())).or(long_name)
                };
            }
            b'0' | 0 => {
                let prefix = field(345, 500);
                let name = long_name.take().unwrap_or_else(|| if prefix.is_empty() { field(0, 100) } else { format!("{prefix}/{}", field(0, 100)) });
                let rel = name.split_once('/').map(|(_, p)| p).unwrap_or("");
                if !rel.is_empty() && !each(rel, size, &mut body).map_err(bad)? {
                    return Ok(());
                }
                std::io::copy(&mut body, &mut std::io::sink()).map_err(bad)?;
            }
            _ => {
                long_name = None;
                std::io::copy(&mut body, &mut std::io::sink()).map_err(bad)?;
            }
        }
        }
        std::io::copy(&mut (&mut r).take(padded - size), &mut std::io::sink()).map_err(bad)?;
    }
}

/// Every file in an archive.
fn archive_tree(gz: &[u8]) -> Result<Vec<Entry>, String> {
    let mut out = vec![];
    tar_walk(gz, |p, size, _| {
        out.push(Entry { path: p.to_string(), size: Some(size) });
        Ok(true)
    })?;
    Ok(out)
}

/// One file out of an archive, at most `max` bytes.
fn archive_file(gz: &[u8], path: &str, max: usize) -> Result<Vec<u8>, FetchError> {
    let mut found: Option<Result<Vec<u8>, FetchError>> = None;
    tar_walk(gz, |p, size, body| {
        if p != path {
            return Ok(true);
        }
        found = Some(if size > max as u64 {
            Err(FetchError::TooLarge)
        } else {
            let mut b = Vec::with_capacity(size as usize);
            body.read_to_end(&mut b)?;
            Ok(b)
        });
        Ok(false)
    })
    .map_err(FetchError::Net)?;
    found.unwrap_or(Err(FetchError::NotFound))
}

/// Where a theme's files come from: raw file URLs (after the forge's file list), or the whole
/// repository archive (out of API requests, or raw files unreachable from this network).
struct Repo {
    tree: Vec<Entry>,
    archive: Option<Arc<Vec<u8>>>,
}

impl Repo {
    async fn read(&self, fetch: &dyn Fetch, src: &Source, path: &str, max: usize) -> Result<Vec<u8>, FetchError> {
        match &self.archive {
            Some(gz) => {
                let (gz, path) = (gz.clone(), path.to_string());
                tokio::task::spawn_blocking(move || archive_file(&gz, &path, max))
                    .await
                    .unwrap_or_else(|e| Err(FetchError::Net(e.to_string())))
            }
            None => fetch.get(&src.raw_url(path), max).await,
        }
    }

    async fn from_archive(fetch: &dyn Fetch, src: &Source, progress: &(dyn Fn(String) + Send + Sync)) -> Result<Repo, String> {
        progress("Downloading the whole theme…".into());
        let gz = fetch.get(&src.archive_url(), MAX_ARCHIVE).await.map_err(|e| match e {
            FetchError::TooLarge => "The theme is over 100 MB; it can't be imported without GitHub's file list. Try again in an hour.".to_string(),
            e => net_error(src, e, "archive"),
        })?;
        let gz = Arc::new(gz);
        let g2 = gz.clone();
        let tree = tokio::task::spawn_blocking(move || archive_tree(&g2)).await.map_err(|e| e.to_string())??;
        Ok(Repo { tree, archive: Some(gz) })
    }
}

/// Read the repository's file list, its palette and up to [`MAX_BACKGROUNDS`] pictures (each at
/// most [`crate::media::MAX_UPLOAD`]). `progress` hears each step.
///
/// Normally: the forge's file list (one API request), then each file from its raw URL. GitHub
/// allows 60 API requests an hour per address, and some networks block raw.githubusercontent.com;
/// in either case the repository archive (codeload.github.com, not rate-limited) is downloaded
/// instead, up to [`MAX_ARCHIVE`], and the same files are taken out of it.
pub async fn fetch_theme(fetch: &dyn Fetch, src: &Source, progress: &(dyn Fn(String) + Send + Sync)) -> Result<Fetched, String> {
    progress(format!("Reading {}/{}…", src.owner, src.repo));
    let mut repo = match fetch.get(&src.tree_url(), MAX_TREE).await {
        Ok(body) => Repo { tree: parse_tree(src.forge, &body)?, archive: None },
        Err(FetchError::RateLimited) => {
            progress(format!("{}'s API limit for this PC is used up: using the archive…", src.forge_name()));
            Repo::from_archive(fetch, src, progress).await?
        }
        Err(e) => return Err(net_error(src, e, "file list")),
    };

    let colors = find(&repo.tree, "colors.toml").map(|e| e.path.clone());
    let alacritty = find(&repo.tree, "alacritty.toml").map(|e| e.path.clone());
    if colors.is_none() && alacritty.is_none() {
        return Err(format!(
            "No colors.toml or alacritty.toml found in {}/{}. Is it an Omarchy theme?",
            src.owner, src.repo
        ));
    }
    progress("Reading colours…".into());
    let mut palette = None;
    let mut why = String::new();
    for (file, parse) in [
        (colors, Palette::from_colors_toml as fn(&str) -> Result<Palette, String>),
        (alacritty, Palette::from_alacritty_toml),
    ] {
        let Some(path) = file else { continue };
        let body = match repo.read(fetch, src, &path, MAX_TOML).await {
            Ok(b) => b,
            // Raw files unreachable from here (some networks block the raw host): the archive.
            Err(FetchError::Net(_)) if repo.archive.is_none() => {
                progress("Raw files are unreachable from this network: using the archive…".into());
                repo = Repo::from_archive(fetch, src, progress).await?;
                repo.read(fetch, src, &path, MAX_TOML).await.map_err(|e| net_error(src, e, "colours file"))?
            }
            Err(e) => return Err(net_error(src, e, "colours file")),
        };
        match parse(&String::from_utf8_lossy(&body)) {
            Ok(p) => {
                palette = Some(p);
                break;
            }
            Err(e) => why = e,
        }
    }
    let mut palette = palette.ok_or_else(|| format!("The theme's colours couldn't be read: {why}"))?;
    if palette.mode.is_none() && repo.tree.iter().any(|e| e.path == "light.mode") {
        palette.mode = Some("light".into());
    }

    let mut images = vec![];
    let mut skipped = vec![];
    let max = crate::media::MAX_UPLOAD;
    let picks: Vec<Entry> = backgrounds(&repo.tree)
        .into_iter()
        .filter(|e| {
            let big = e.size.is_some_and(|s| s > max as u64);
            if big {
                skipped.push(format!("{} (over 15 MB)", e.path));
            }
            !big
        })
        .take(MAX_BACKGROUNDS)
        .cloned()
        .collect();
    for (i, e) in picks.iter().enumerate() {
        progress(format!("Downloading background {} of {}…", i + 1, picks.len()));
        match repo.read(fetch, src, &e.path, max).await {
            Ok(b) => images.push((e.path.clone(), b)),
            Err(FetchError::TooLarge) => skipped.push(format!("{} (over 15 MB)", e.path)),
            Err(err) => skipped.push(format!("{} ({})", e.path, net_error(src, err, "picture"))),
        }
    }
    Ok(Fetched { palette, images, skipped })
}

/// A free slug for `src` under `themes/`: its own (re-importing the same repository updates it),
/// else `<slug>-2`, `-3`, ... when another repository already has that name.
fn slug_for(themes: &Path, src: &Source) -> Result<String, String> {
    let base = slug_from_repo(&src.repo).unwrap_or_else(|| "theme".into());
    for n in 1..100 {
        let slug = if n == 1 { base.clone() } else { format!("{}-{n}", base.chars().take(44).collect::<String>().trim_end_matches('-')) };
        let file = themes.join(format!("{slug}.toml"));
        let Ok(text) = std::fs::read_to_string(&file) else { return Ok(slug) };
        let same = toml::from_str::<ImportedTheme>(&text).is_ok_and(|t| t.source.eq_ignore_ascii_case(&src.url()));
        if same {
            return Ok(slug);
        }
    }
    Err("Too many themes with that name".into())
}

/// What [`save`] stored.
#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    /// Preset name (`imported-<slug>`).
    pub name: String,
    pub label: String,
    pub backgrounds: usize,
    pub skipped: Vec<String>,
}

/// Store the pictures (each must decode) and write `themes/<slug>.toml`. Blocking.
pub fn save(config_dir: &Path, src: &Source, f: Fetched) -> Result<Saved, String> {
    let mut files: Vec<String> = vec![];
    let mut skipped = f.skipped;
    for (path, bytes) in f.images {
        match crate::media::store_fetched(config_dir, &bytes) {
            Ok(file) if !files.contains(&file) => files.push(file),
            Ok(_) => {}
            Err(e) => skipped.push(format!("{path} ({e})")),
        }
    }
    let themes = config_dir.join("themes");
    std::fs::create_dir_all(&themes).map_err(|e| format!("Couldn't create the themes folder: {e}"))?;
    let slug = slug_for(&themes, src)?;
    let label = label_from_slug(&slug_from_repo(&src.repo).unwrap_or_else(|| slug.clone()));
    let n = files.len();
    let theme = ImportedTheme::new(label.clone(), src.url(), f.palette, files);
    let path = themes.join(format!("{slug}.toml"));
    let tmp = themes.join(format!("{slug}.toml.tmp"));
    std::fs::write(&tmp, theme.to_toml())
        .and_then(|()| std::fs::rename(&tmp, &path))
        .map_err(|e| format!("Couldn't save the theme: {e}"))?;
    Ok(Saved { name: format!("{IMPORTED_PREFIX}{slug}"), label, backgrounds: n, skipped })
}

/// The importer's state on [`AppState`]: one import at a time, and the fetcher (tests swap it).
pub struct Importer {
    busy: AtomicBool,
    fetch: RwLock<Arc<dyn Fetch>>,
}

impl Default for Importer {
    fn default() -> Self {
        Importer { busy: AtomicBool::new(false), fetch: RwLock::new(Arc::new(Http::default())) }
    }
}

impl Importer {
    /// Replace the fetcher (tests).
    pub fn set_fetcher(&self, f: Arc<dyn Fetch>) {
        *self.fetch.write().unwrap() = f;
    }
}

fn status(state: ThemeState, text: impl Into<String>, name: Option<String>) -> ServerMsg {
    ServerMsg::ThemeStatus { state, text: text.into(), name }
}

/// Clears the busy flag however the import ends.
struct Busy<'a>(&'a AtomicBool);
impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// `theme_import` from `sess`: check the URL, then fetch and save in the background, telling the
/// session how it goes. Returns the task (tests await it).
pub fn start(st: &Arc<AppState>, sess: &Arc<Session>, url: &str) -> Option<tokio::task::JoinHandle<()>> {
    let src = match parse_source(url) {
        Ok(s) => s,
        Err(e) => {
            sess.send(status(ThemeState::Error, e, None));
            return None;
        }
    };
    if st.omarchy.busy.swap(true, Ordering::SeqCst) {
        sess.send(status(ThemeState::Error, "Another theme is importing. Wait for it to finish.", None));
        return None;
    }
    tracing::info!("device {}: importing Omarchy theme {}", sess.device.0, src.url());
    let (st, sess) = (st.clone(), sess.clone());
    Some(tokio::spawn(async move {
        let _busy = Busy(&st.omarchy.busy);
        let fetch = st.omarchy.fetch.read().unwrap().clone();
        let s2 = sess.clone();
        let progress = move |t: String| s2.send(status(ThemeState::Working, t, None));
        let fetched = match tokio::time::timeout(DEADLINE, fetch_theme(fetch.as_ref(), &src, &progress)).await {
            Ok(Ok(f)) => f,
            Ok(Err(e)) => {
                tracing::info!("theme import {} failed: {e}", src.url());
                return sess.send(status(ThemeState::Error, e, None));
            }
            Err(_) => return sess.send(status(ThemeState::Error, "The import took too long. Try again later.", None)),
        };
        progress("Saving…".into());
        let dir = st.config_dir.clone();
        let src2 = src.clone();
        let saved = match tokio::task::spawn_blocking(move || save(&dir, &src2, fetched)).await {
            Ok(Ok(s)) => s,
            Ok(Err(e)) => return sess.send(status(ThemeState::Error, e, None)),
            Err(e) => return sess.send(status(ThemeState::Error, format!("The import failed ({e})."), None)),
        };
        crate::reload::reload_now(&st);
        if !st.config.load().themes.contains_key(&saved.name) {
            let why = st.last_error.lock().unwrap().as_ref().map(|b| b.text.clone()).unwrap_or_default();
            return sess.send(status(ThemeState::Error, format!("The theme was saved but didn't load: {why}"), None));
        }
        let pics = match saved.backgrounds {
            0 => "no backgrounds".to_string(),
            1 => "1 background".to_string(),
            n => format!("{n} backgrounds"),
        };
        let mut text = format!("Imported {} with {pics}. Tap it to apply.", saved.label);
        if !saved.skipped.is_empty() {
            text.push_str(&format!(" Skipped: {}.", saved.skipped.join(", ")));
        }
        tracing::info!("imported Omarchy theme {} as {}", src.url(), saved.name);
        sess.send(status(ThemeState::Done, text, Some(saved.name)));
    }))
}

/// `theme_delete` from `sess`: remove `themes/<slug>.toml` unless a scope uses it. Its pictures
/// stay in `wallpapers/` (a wallpaper may still show one).
pub fn delete(st: &AppState, sess: &Session, name: &str) {
    let res = crate::edit::locked(|| -> Result<String, String> {
        let slug = name.strip_prefix(IMPORTED_PREFIX).filter(|s| valid_slug(s)).ok_or("That isn't an imported theme")?;
        let cfg = st.config.load();
        let label = cfg.themes.get(name).map(|t| t.label.clone()).ok_or("That theme is already gone")?;
        if cfg.preset_in_use(name) {
            return Err(format!("{label} is in use. Pick another look first, then delete it."));
        }
        let path = st.config_dir.join("themes").join(format!("{slug}.toml"));
        std::fs::remove_file(&path).map_err(|e| format!("Couldn't delete it: {e}"))?;
        crate::reload::reload_now(st);
        Ok(label)
    });
    sess.send(match res {
        Ok(label) => status(ThemeState::Deleted, format!("Deleted {label}"), Some(name.to_string())),
        Err(e) => status(ThemeState::Error, e, Some(name.to_string())),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_background_order_and_shallowest_palette() {
        let e = |p: &str| Entry { path: p.into(), size: Some(1) };
        let tree = vec![e("backgrounds/10-b.webp"), e("backgrounds/2-a.webp"), e("backgrounds/notes.txt"), e("preview.png"), e("x/colors.toml"), e("colors.toml")];
        let names: Vec<&str> = backgrounds(&tree).iter().map(|e| e.path.as_str()).collect();
        assert_eq!(names, ["backgrounds/2-a.webp", "backgrounds/10-b.webp"]);
        assert_eq!(find(&tree, "colors.toml").unwrap().path, "colors.toml");
        assert!(find(&tree, "alacritty.toml").is_none());
    }

    #[test]
    fn raw_urls_encode_paths() {
        let s = Source { forge: Forge::GitHub, owner: "o".into(), repo: "r".into() };
        assert_eq!(s.raw_url("backgrounds/my pic.jpg"), "https://raw.githubusercontent.com/o/r/HEAD/backgrounds/my%20pic.jpg");
        let g = Source { forge: Forge::GitLab, owner: "o".into(), repo: "r".into() };
        assert_eq!(g.tree_url(), "https://gitlab.com/api/v4/projects/o%2Fr/repository/tree?recursive=true&per_page=100");
        assert!(allowed(&g.raw_url("a.png")) && allowed(&s.tree_url()));
    }
}
