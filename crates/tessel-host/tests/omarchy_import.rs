//! Omarchy theme import: URL parsing and the host allow-list, fetching through a fake fetcher (the
//! network is never touched), saving, applying by preset name, undo and delete.
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tessel_core::config::WallKind;
use tessel_host::app::AppState;
use tessel_host::edit::{self, EditOp};
use tessel_host::omarchy::{allowed, fetch_theme, parse_source, save, Fetch, FetchError, Forge, Source};
use tessel_host::protocol::Out;
use tessel_host::widgets::BoxFut;
use tokio::sync::Notify;

const OSAKA_ALACRITTY: &str = include_str!("../../tessel-core/tests/fixtures/omarchy/osaka-jade-alacritty.toml");
const TOKYO_COLORS: &str = include_str!("../../tessel-core/tests/fixtures/omarchy/tokyo-night-colors.toml");

#[derive(Default)]
struct Fake {
    files: Mutex<HashMap<String, Result<Vec<u8>, FetchError>>>,
    asked: Mutex<Vec<String>>,
    /// When set, the file list waits for this.
    gate: Option<Arc<Notify>>,
}

impl Fake {
    fn put(&self, url: &str, r: Result<Vec<u8>, FetchError>) {
        self.files.lock().unwrap().insert(url.into(), r);
    }
}

impl Fetch for Fake {
    fn get<'a>(&'a self, url: &'a str, max: usize) -> BoxFut<'a, Result<Vec<u8>, FetchError>> {
        Box::pin(async move {
            assert!(allowed(url), "asked for a URL outside the allow-list: {url}");
            self.asked.lock().unwrap().push(url.to_string());
            if url.contains("/git/trees/") {
                if let Some(g) = &self.gate {
                    g.notified().await;
                }
            }
            let r = self.files.lock().unwrap().get(url).cloned().unwrap_or(Err(FetchError::NotFound));
            match r {
                Ok(b) if b.len() > max => Err(FetchError::TooLarge),
                r => r,
            }
        })
    }
}

fn png(w: u32, h: u32, shade: u8) -> Vec<u8> {
    let img = image::RgbImage::from_pixel(w, h, image::Rgb([shade, 40, 60]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

fn jpeg(shade: u8) -> Vec<u8> {
    let img = image::RgbImage::from_pixel(8, 8, image::Rgb([shade, shade, 10]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Jpeg).unwrap();
    out.into_inner()
}

fn tree(entries: &[(&str, u64)]) -> Vec<u8> {
    let t: Vec<Value> = entries.iter().map(|(p, s)| json!({"path": p, "type": "blob", "size": s})).collect();
    let mut all = t;
    all.push(json!({"path": "backgrounds", "type": "tree"}));
    serde_json::to_vec(&json!({"sha": "x", "tree": all, "truncated": false})).unwrap()
}

const RAW: &str = "https://raw.githubusercontent.com/Justikun/omarchy-osaka-jade-theme/HEAD/";
const TREE: &str = "https://api.github.com/repos/Justikun/omarchy-osaka-jade-theme/git/trees/HEAD?recursive=1";

/// The osaka-jade repository as GitHub would serve it (alacritty.toml only, two JPEGs).
fn osaka(fake: &Fake) {
    fake.put(TREE, Ok(tree(&[("alacritty.toml", 481), ("backgrounds/osaka-jade-bg.jpg", 600), ("backgrounds/osaka-jade-bg-2.jpg", 600), ("preview.png", 9), ("README.md", 5)])));
    fake.put(&format!("{RAW}alacritty.toml"), Ok(OSAKA_ALACRITTY.as_bytes().to_vec()));
    fake.put(&format!("{RAW}backgrounds/osaka-jade-bg.jpg"), Ok(jpeg(30)));
    fake.put(&format!("{RAW}backgrounds/osaka-jade-bg-2.jpg"), Ok(jpeg(90)));
}

fn src(input: &str) -> Source {
    parse_source(input).unwrap()
}

#[test]
fn urls_parse_into_repositories() {
    let gh = |o: &str, r: &str| Source { forge: Forge::GitHub, owner: o.into(), repo: r.into() };
    for input in [
        "https://github.com/Justikun/omarchy-osaka-jade-theme",
        "https://github.com/Justikun/omarchy-osaka-jade-theme/",
        "https://github.com/Justikun/omarchy-osaka-jade-theme.git",
        "http://www.github.com/Justikun/omarchy-osaka-jade-theme/tree/main/backgrounds",
        "github.com/Justikun/omarchy-osaka-jade-theme?tab=readme",
        "  Justikun/omarchy-osaka-jade-theme  ",
        "git@github.com:Justikun/omarchy-osaka-jade-theme.git",
    ] {
        assert_eq!(parse_source(input), Ok(gh("Justikun", "omarchy-osaka-jade-theme")), "{input}");
    }
    let gl = parse_source("https://gitlab.com/someone/omarchy-x-theme").unwrap();
    assert_eq!((gl.forge, gl.owner.as_str(), gl.repo.as_str()), (Forge::GitLab, "someone", "omarchy-x-theme"));
    assert_eq!(gl.url(), "https://gitlab.com/someone/omarchy-x-theme");

    for (input, why) in [
        ("", "Paste"),
        ("https://bitbucket.org/a/b", "github.com or gitlab.com"),
        ("https://evil.example/github.com/a/b", "github.com or gitlab.com"),
        ("ftp://github.com/a/b", "https://"),
        ("file:///C:/themes/x", "https://"),
        ("https://github.com/onlyowner", "doesn't name a repository"),
        ("https://github.com/a/..", "repository name"),
        ("https://github.com/a/b c", "repository name"),
        ("just-words", "Paste"),
        ("127.0.0.1:8080/a/b", "github.com or gitlab.com"),
    ] {
        let e = parse_source(input).unwrap_err();
        assert!(e.contains(why), "{input:?}: {e}");
    }
}

#[test]
fn only_https_on_the_forges_is_allowed() {
    for ok in [
        "https://api.github.com/repos/a/b/git/trees/HEAD?recursive=1",
        "https://raw.githubusercontent.com/a/b/HEAD/colors.toml",
        "https://github.com/a/b",
        "https://gitlab.com/a/b/-/raw/HEAD/x.png",
        "https://codeload.github.com/a/b/tar.gz/HEAD",
    ] {
        assert!(allowed(ok), "{ok}");
    }
    for bad in [
        "http://raw.githubusercontent.com/a/b/HEAD/x",
        "https://raw.githubusercontent.com.evil.example/x",
        "https://objects.githubusercontent.com/x",
        "https://github.com:8443/a/b",
        "https://127.0.0.1/x",
        "not a url",
    ] {
        assert!(!allowed(bad), "{bad}");
    }
}

#[tokio::test]
async fn alacritty_only_theme_imports_with_its_backgrounds() {
    let fake = Fake::default();
    osaka(&fake);
    let s = src("https://github.com/Justikun/omarchy-osaka-jade-theme");
    let steps = Mutex::new(vec![]);
    let f = fetch_theme(&fake, &s, &|t| steps.lock().unwrap().push(t)).await.unwrap();
    assert_eq!(f.palette.colors["background"], "#111c18");
    assert_eq!(f.images.len(), 2);
    // Name order: "osaka-jade-bg-2.jpg" sorts before "osaka-jade-bg.jpg".
    assert_eq!(f.images[0].0, "backgrounds/osaka-jade-bg-2.jpg");
    let steps = steps.into_inner().unwrap();
    assert!(steps.iter().any(|t| t.contains("Downloading background 2 of 2")), "{steps:?}");
    // Never the preview, the README or anything else.
    let asked = fake.asked.lock().unwrap().clone();
    assert_eq!(asked.len(), 4, "{asked:?}");

    let dir = tempfile::tempdir().unwrap();
    let saved = save(dir.path(), &s, f).unwrap();
    assert_eq!(saved.name, "imported-osaka-jade");
    assert_eq!(saved.label, "Osaka Jade");
    assert_eq!(saved.backgrounds, 2);
    let cfg = tessel_core::load_dir(dir.path()).unwrap();
    let t = &cfg.themes["imported-osaka-jade"];
    assert_eq!(t.source, "https://github.com/Justikun/omarchy-osaka-jade-theme");
    assert_eq!(t.wallpaper.kind, Some(WallKind::Image));
    assert_eq!(t.wallpaper.image.as_ref(), t.backgrounds.first());
    for b in &t.backgrounds {
        assert!(dir.path().join("wallpapers").join(b).is_file(), "{b}");
        assert!(b.ends_with(".jpg") && b.len() == 68);
    }
}

#[tokio::test]
async fn colors_toml_wins_and_light_mode_file_counts() {
    let fake = Fake::default();
    let s = src("someone/omarchy-paperish-theme");
    let tree_url = "https://api.github.com/repos/someone/omarchy-paperish-theme/git/trees/HEAD?recursive=1";
    let raw = "https://raw.githubusercontent.com/someone/omarchy-paperish-theme/HEAD/";
    fake.put(tree_url, Ok(tree(&[("colors.toml", 10), ("alacritty.toml", 10), ("light.mode", 0)])));
    fake.put(&format!("{raw}colors.toml"), Ok(b"background = \"#f4f1ea\"\nforeground = \"#3b3b3b\"\naccent = \"#c0392b\"\n".to_vec()));
    let f = fetch_theme(&fake, &s, &|_| {}).await.unwrap();
    assert_eq!(f.palette.mode.as_deref(), Some("light"));
    assert_eq!(f.palette.colors["accent"], "#c0392b");
    assert!(f.images.is_empty());
    assert!(!fake.asked.lock().unwrap().iter().any(|u| u.ends_with("alacritty.toml")));

    // A colors.toml that doesn't parse falls back to alacritty.toml.
    let fake = Fake::default();
    fake.put(tree_url, Ok(tree(&[("colors.toml", 10), ("alacritty.toml", 10)])));
    fake.put(&format!("{raw}colors.toml"), Ok(b"this is = = not toml".to_vec()));
    fake.put(&format!("{raw}alacritty.toml"), Ok(OSAKA_ALACRITTY.as_bytes().to_vec()));
    let f = fetch_theme(&fake, &s, &|_| {}).await.unwrap();
    assert_eq!(f.palette.colors["foreground"], "#c1c497");
}

#[tokio::test]
async fn errors_say_what_went_wrong() {
    let s = src("a/omarchy-b-theme");
    let tree_url = "https://api.github.com/repos/a/omarchy-b-theme/git/trees/HEAD?recursive=1";
    let cases: [(Result<Vec<u8>, FetchError>, &str); 4] = [
        (Ok(tree(&[("README.md", 3), ("backgrounds/a.png", 3)])), "No colors.toml or alacritty.toml found"),
        (Err(FetchError::NotFound), "Couldn't find a/omarchy-b-theme on GitHub"),
        (Err(FetchError::Net("dns error".into())), "Is the PC online"),
        (Ok(b"<html>".to_vec()), "file list"),
    ];
    for (answer, want) in cases {
        let fake = Fake::default();
        fake.put(tree_url, answer);
        let e = fetch_theme(&fake, &s, &|_| {}).await.err().unwrap();
        assert!(e.contains(want), "{want}: {e}");
    }
}

/// A GitHub-style repository archive: a pax global header, a top folder `<repo>-<sha>/`, the
/// files (`long/` paths over 100 characters as GNU long-name entries).
fn targz(repo: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
    use std::io::Write;
    fn header(name: &str, size: usize, kind: u8) -> [u8; 512] {
        let mut h = [0u8; 512];
        h[..name.len().min(100)].copy_from_slice(&name.as_bytes()[..name.len().min(100)]);
        h[100..107].copy_from_slice(b"0000644");
        h[124..135].copy_from_slice(format!("{size:011o}").as_bytes());
        h[156] = kind;
        h[257..263].copy_from_slice(b"ustar\0");
        h[263..265].copy_from_slice(b"00");
        h[148..156].copy_from_slice(b"        ");
        let sum: u32 = h.iter().map(|&b| b as u32).sum();
        h[148..155].copy_from_slice(format!("{sum:06o}\0").as_bytes());
        h
    }
    let mut tar = Vec::new();
    let put = |name: &str, body: &[u8], kind: u8, tar: &mut Vec<u8>| {
        tar.extend_from_slice(&header(name, body.len(), kind));
        tar.extend_from_slice(body);
        tar.resize(tar.len().div_ceil(512) * 512, 0);
    };
    put("pax_global_header", b"52 comment=871a400517d207b10ac0dd7ef34862a12f3ebd26\n", b'g', &mut tar);
    put(&format!("{repo}-871a400/"), b"", b'5', &mut tar);
    for (p, body) in files {
        let full = format!("{repo}-871a400/{p}");
        if full.len() > 100 {
            put("././@LongLink", format!("{full}\0").as_bytes(), b'L', &mut tar);
        }
        put(&full, body, b'0', &mut tar);
    }
    tar.extend_from_slice(&[0u8; 1024]);
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gz.write_all(&tar).unwrap();
    gz.finish().unwrap()
}

const ARCHIVE: &str = "https://codeload.github.com/Justikun/omarchy-osaka-jade-theme/tar.gz/HEAD";

#[tokio::test]
async fn out_of_api_requests_the_archive_is_read() {
    // GitHub's API (the file list) is out of requests: everything comes out of the archive.
    let fake = Fake::default();
    fake.put(TREE, Err(FetchError::RateLimited));
    let long = format!("backgrounds/{}.png", "z".repeat(120));
    let (a, b) = (jpeg(30), png(4, 4, 9));
    fake.put(ARCHIVE, Ok(targz("omarchy-osaka-jade-theme", &[
        ("README.md", b"hi"),
        ("alacritty.toml", OSAKA_ALACRITTY.as_bytes()),
        ("backgrounds/1-osaka.jpg", &a),
        (&long, &b),
        ("light.mode", b""),
    ])));
    let s = src("Justikun/omarchy-osaka-jade-theme");
    let steps = Mutex::new(vec![]);
    let f = fetch_theme(&fake, &s, &|t| steps.lock().unwrap().push(t)).await.unwrap();
    assert_eq!(f.palette.colors["background"], "#111c18");
    assert_eq!(f.palette.mode.as_deref(), Some("light"), "light.mode in the archive");
    assert_eq!(f.images.len(), 2);
    assert_eq!(f.images[0], ("backgrounds/1-osaka.jpg".to_string(), a));
    assert_eq!(f.images[1], (long, b), "GNU long names are read");
    assert!(steps.lock().unwrap().iter().any(|t| t.contains("API limit")));
    // Only the file list and the archive were requested: nothing from the raw host.
    assert_eq!(fake.asked.lock().unwrap().clone(), [TREE, ARCHIVE]);
}

#[tokio::test]
async fn unreachable_raw_host_falls_back_to_the_archive() {
    // The file list works but raw.githubusercontent.com is blocked on this network.
    let fake = Fake::default();
    osaka(&fake);
    for k in ["alacritty.toml", "backgrounds/osaka-jade-bg.jpg", "backgrounds/osaka-jade-bg-2.jpg"] {
        fake.put(&format!("{RAW}{k}"), Err(FetchError::Net("connect timed out".into())));
    }
    let pic = jpeg(70);
    fake.put(ARCHIVE, Ok(targz("omarchy-osaka-jade-theme", &[
        ("alacritty.toml", OSAKA_ALACRITTY.as_bytes()),
        ("backgrounds/osaka-jade-bg.jpg", &pic),
    ])));
    let s = src("Justikun/omarchy-osaka-jade-theme");
    let f = fetch_theme(&fake, &s, &|_| {}).await.unwrap();
    assert_eq!(f.palette.colors["foreground"], "#c1c497");
    // The archive's own listing decides the backgrounds.
    assert_eq!(f.images, [("backgrounds/osaka-jade-bg.jpg".to_string(), pic)]);
    let asked = fake.asked.lock().unwrap().clone();
    assert_eq!(asked.iter().filter(|u| u.starts_with(RAW)).count(), 1, "one raw try, then the archive: {asked:?}");

    // Archive failures say so.
    for (answer, want) in [
        (Err(FetchError::TooLarge), "over 100 MB"),
        (Ok(b"not gzip".to_vec()), "damaged"),
        (Err(FetchError::RateLimited), "rate limit"),
    ] {
        let fake = Fake::default();
        fake.put(TREE, Err(FetchError::RateLimited));
        fake.put(ARCHIVE, answer);
        let e = fetch_theme(&fake, &s, &|_| {}).await.err().unwrap();
        assert!(e.contains(want), "{want}: {e}");
    }
}

#[tokio::test]
async fn big_broken_and_extra_backgrounds_are_skipped() {
    let fake = Fake::default();
    let s = src("a/omarchy-many-theme");
    let tree_url = "https://api.github.com/repos/a/omarchy-many-theme/git/trees/HEAD?recursive=1";
    let raw = "https://raw.githubusercontent.com/a/omarchy-many-theme/HEAD/";
    fake.put(tree_url, Ok(tree(&[
        ("colors.toml", 10),
        ("backgrounds/1.png", 100),
        ("backgrounds/2-huge.jpg", 40 * 1024 * 1024),
        ("backgrounds/3.png", 100),
        ("backgrounds/4-broken.png", 100),
        ("backgrounds/5.png", 100),
        ("backgrounds/6.png", 100),
        ("backgrounds/7.png", 100),
    ])));
    fake.put(&format!("{raw}colors.toml"), Ok(TOKYO_COLORS.as_bytes().to_vec()));
    fake.put(&format!("{raw}backgrounds/1.png"), Ok(png(6, 4, 10)));
    fake.put(&format!("{raw}backgrounds/3.png"), Ok(png(6, 4, 200)));
    // PNG magic, then garbage: sniffs as PNG but does not decode.
    let mut broken = png(6, 4, 99);
    broken.truncate(30);
    fake.put(&format!("{raw}backgrounds/4-broken.png"), Ok(broken));
    fake.put(&format!("{raw}backgrounds/5.png"), Ok(png(6, 4, 10))); // same bytes as 1.png
    let f = fetch_theme(&fake, &s, &|_| {}).await.unwrap();
    // At most four downloads; the huge one never fetched.
    assert_eq!(f.images.len(), 4);
    assert!(!fake.asked.lock().unwrap().iter().any(|u| u.contains("huge")));
    assert!(f.skipped.iter().any(|x| x.contains("2-huge.jpg")));
    let dir = tempfile::tempdir().unwrap();
    let saved = save(dir.path(), &s, f).unwrap();
    assert_eq!(saved.backgrounds, 2, "the broken one is dropped, the duplicate kept once");
    assert!(saved.skipped.iter().any(|x| x.contains("4-broken.png") && x.contains("decode")), "{:?}", saved.skipped);
}

#[tokio::test]
async fn reimport_updates_and_a_namesake_gets_its_own_slug() {
    let dir = tempfile::tempdir().unwrap();
    let mk = |owner: &str| {
        let fake = Fake::default();
        let s = src(&format!("{owner}/omarchy-osaka-jade-theme"));
        fake.put(&s.tree_url(), Ok(tree(&[("colors.toml", 10)])));
        fake.put(&s.raw_url("colors.toml"), Ok(TOKYO_COLORS.as_bytes().to_vec()));
        (fake, s)
    };
    let (fake, s) = mk("Justikun");
    let a = save(dir.path(), &s, fetch_theme(&fake, &s, &|_| {}).await.unwrap()).unwrap();
    let b = save(dir.path(), &s, fetch_theme(&fake, &s, &|_| {}).await.unwrap()).unwrap();
    assert_eq!((a.name.as_str(), b.name.as_str()), ("imported-osaka-jade", "imported-osaka-jade"));
    let (fake, s) = mk("someone-else");
    let c = save(dir.path(), &s, fetch_theme(&fake, &s, &|_| {}).await.unwrap()).unwrap();
    assert_eq!(c.name, "imported-osaka-jade-2");
    assert_eq!(tessel_core::load_dir(dir.path()).unwrap().themes.len(), 2);
}

/// `theme_status` messages a session received so far.
fn statuses(rx: &mut tokio::sync::mpsc::UnboundedReceiver<Out>) -> Vec<Value> {
    let mut out = vec![];
    while let Ok(m) = rx.try_recv() {
        if let Out::Text(t) = m {
            let v: Value = serde_json::from_str(&t).unwrap();
            if v["t"] == "theme_status" {
                out.push(v);
            }
        }
    }
    out
}

#[tokio::test]
async fn import_apply_undo_and_delete_end_to_end() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("tessel.toml"), "[theme]\npreset = \"ember\"\n").unwrap();
    let cfg = tessel_core::load_dir(dir.path()).unwrap();
    let st = AppState::new(dir.path().to_path_buf(), cfg, None).unwrap();
    let fake = Arc::new(Fake::default());
    osaka(&fake);
    st.omarchy.set_fetcher(fake.clone());
    let (tab, _) = st.devices.add("Tab").unwrap();
    let (sess, mut rx) = st.add_session(tab.clone());

    // A bad URL is answered at once.
    assert!(tessel_host::omarchy::start(&st, &sess, "https://example.com/a/b").is_none());
    let s = statuses(&mut rx);
    assert_eq!(s.last().unwrap()["state"], "error");

    tessel_host::omarchy::start(&st, &sess, "https://github.com/Justikun/omarchy-osaka-jade-theme").unwrap().await.unwrap();
    let s = statuses(&mut rx);
    assert!(s.iter().any(|m| m["state"] == "working"), "{s:?}");
    let done = s.last().unwrap();
    assert_eq!(done["state"], "done", "{s:?}");
    assert_eq!(done["name"], "imported-osaka-jade");
    assert!(done["text"].as_str().unwrap().contains("Osaka Jade with 2 backgrounds"));
    assert!(st.config.load().themes.contains_key("imported-osaka-jade"));

    // Applying is a normal preset op (validated, recorded, undoable).
    let op: EditOp = serde_json::from_value(json!({"op": "set_theme", "scope": "global", "preset": "imported-osaka-jade", "patch": {}})).unwrap();
    edit::apply(&st, &tab, st.config.load().rev, op).unwrap();
    let text = std::fs::read_to_string(dir.path().join("tessel.toml")).unwrap();
    assert!(text.contains("preset = \"imported-osaka-jade\""), "{text}");
    // It survives a restart: a fresh load from disk resolves the same look.
    let cfg = tessel_core::load_dir(dir.path()).unwrap();
    let nav = tessel_core::NavState::new("home");
    let snap = tessel_core::build_snapshot(&cfg, &nav, "Tab", 1, &[], 0);
    assert_eq!(snap.wallpaper.landscape.kind, WallKind::Image);
    assert_eq!(snap.themes[0].name, "imported-osaka-jade");

    // Picking another of its backgrounds is a wallpaper op at the same scope.
    let other = cfg.themes["imported-osaka-jade"].backgrounds[1].clone();
    let op: EditOp = serde_json::from_value(json!({"op": "set_wallpaper", "scope": "global", "patch": {"kind": "image", "image": other}})).unwrap();
    edit::apply(&st, &tab, st.config.load().rev, op).unwrap();

    // In use: refused.
    tessel_host::omarchy::delete(&st, &sess, "imported-osaka-jade");
    let s = statuses(&mut rx);
    let last = s.last().unwrap();
    assert_eq!(last["state"], "error");
    assert!(last["text"].as_str().unwrap().contains("in use"), "{last}");

    // Undo both: back to ember; now it can go.
    edit::undo(&st, &tab).unwrap();
    edit::undo(&st, &tab).unwrap();
    assert!(std::fs::read_to_string(dir.path().join("tessel.toml")).unwrap().contains("ember"));
    tessel_host::omarchy::delete(&st, &sess, "imported-osaka-jade");
    let s = statuses(&mut rx);
    assert_eq!(s.last().unwrap()["state"], "deleted", "{s:?}");
    assert!(!dir.path().join("themes/osaka-jade.toml").exists());
    assert!(st.config.load().themes.is_empty());
    // Names that aren't imported themes are refused.
    for bad in ["ember", "imported-../tessel", "imported-gone"] {
        tessel_host::omarchy::delete(&st, &sess, bad);
        assert_eq!(statuses(&mut rx).last().unwrap()["state"], "error", "{bad}");
    }
    assert!(dir.path().join("tessel.toml").exists());
}

#[tokio::test]
async fn one_import_at_a_time() {
    let dir = tempfile::tempdir().unwrap();
    let st = AppState::new(dir.path().to_path_buf(), Default::default(), None).unwrap();
    let gate = Arc::new(Notify::new());
    let fake = Arc::new(Fake { gate: Some(gate.clone()), ..Default::default() });
    osaka(&fake);
    st.omarchy.set_fetcher(fake.clone());
    let (tab, _) = st.devices.add("Tab").unwrap();
    let (sess, mut rx) = st.add_session(tab);
    let first = tessel_host::omarchy::start(&st, &sess, "Justikun/omarchy-osaka-jade-theme").unwrap();
    tokio::task::yield_now().await;
    assert!(tessel_host::omarchy::start(&st, &sess, "Justikun/omarchy-osaka-jade-theme").is_none());
    assert!(statuses(&mut rx).iter().any(|m| m["state"] == "error" && m["text"].as_str().unwrap().contains("Another theme")));
    gate.notify_one();
    first.await.unwrap();
    assert_eq!(statuses(&mut rx).last().unwrap()["state"], "done");
    // Free again afterwards.
    gate.notify_one();
    tessel_host::omarchy::start(&st, &sess, "Justikun/omarchy-osaka-jade-theme").unwrap().await.unwrap();
}
