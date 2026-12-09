//! Now playing from the Windows media session (SMTC): `{title, artist, album, playing, pos_ms,
//! dur_ms, art, art_hash, palette}`. With no media session everything is null and `playing` false.
//!
//! `art` is a JPEG data URL capped at 512×512. The manager sends it to a session only when
//! `art_hash` changes for that tile; the client keeps the last art per hash.
use super::{BoxFut, ComTimeout, LogOnce, WidgetSource};
use base64::Engine;
use image::imageops::FilterType;
use image::DynamicImage;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex};
use tokio::sync::Notify;

/// Longest side of the art sent to devices.
pub const ART_MAX: u32 = 512;
const ART_QUALITY: u8 = 85;

/// What the media session reports. `art` is the raw thumbnail as the app supplied it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MediaInfo {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    pub pos_ms: u64,
    pub dur_ms: u64,
    pub art: Option<Arc<Vec<u8>>>,
}

/// The current media session. Real: [`Smtc`]; tests use a fake.
pub trait MediaSource: Send + Sync + 'static {
    /// `Ok(None)` when nothing is playing or paused anywhere.
    fn current(&self) -> BoxFut<'_, anyhow::Result<Option<MediaInfo>>>;
    /// Notified on track, play state or position jumps.
    fn changed(&self) -> Arc<Notify>;
}

/// Three dominant colours of an image as `#rrggbb`, most common first (k-means on a 32×32
/// sample). An image with fewer colours repeats them; undecodable bytes give neutral greys.
pub fn palette_from_image(bytes: &[u8]) -> [String; 3] {
    match image::load_from_memory(bytes) {
        Ok(img) => palette_of(&img),
        Err(_) => ["#808080", "#606060", "#404040"].map(String::from),
    }
}

fn palette_of(img: &DynamicImage) -> [String; 3] {
    let px: Vec<[f32; 3]> = img
        .resize_exact(32, 32, FilterType::Nearest)
        .to_rgb8()
        .pixels()
        .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32])
        .collect();
    let dist = |a: &[f32; 3], b: &[f32; 3]| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>();
    let nearest = |c: &[[f32; 3]], p: &[f32; 3]| {
        (0..c.len()).min_by(|&i, &j| dist(&c[i], p).total_cmp(&dist(&c[j], p))).unwrap()
    };
    // Deterministic farthest-point seeding.
    let mut cent = vec![px[0]];
    while cent.len() < 3 {
        let far = px
            .iter()
            .max_by(|a, b| dist(&cent[nearest(&cent, a)], a).total_cmp(&dist(&cent[nearest(&cent, b)], b)))
            .unwrap();
        cent.push(*far);
    }
    let mut counts = [0usize; 3];
    for _ in 0..10 {
        let mut sum = [[0f32; 3]; 3];
        counts = [0; 3];
        for p in &px {
            let k = nearest(&cent, p);
            counts[k] += 1;
            (0..3).for_each(|i| sum[k][i] += p[i]);
        }
        for k in 0..3 {
            if counts[k] > 0 {
                cent[k] = sum[k].map(|s| s / counts[k] as f32);
            }
        }
    }
    let mut order = [0, 1, 2];
    order.sort_by_key(|&k| std::cmp::Reverse(counts[k]));
    // An empty cluster duplicates a seed; show the biggest cluster's colour instead.
    order.map(|k| {
        let c = if counts[k] == 0 { cent[order[0]] } else { cent[k] };
        format!("#{:02x}{:02x}{:02x}", c[0].round() as u8, c[1].round() as u8, c[2].round() as u8)
    })
}

/// The current art as a JPEG, so the host can also serve it at `/art/<hash>` (a canvas can read
/// pixels from an HTTP image with CORS headers, not from every data URL path the client has).
#[derive(Clone, Default)]
pub struct ArtStore(Arc<Mutex<Option<(String, Arc<Vec<u8>>)>>>);

impl ArtStore {
    /// The JPEG for `hash`, if it is the current art.
    pub fn get(&self, hash: &str) -> Option<Arc<Vec<u8>>> {
        self.0.lock().unwrap().as_ref().filter(|(h, _)| h == hash).map(|(_, b)| b.clone())
    }
    fn set(&self, hash: &str, jpeg: Arc<Vec<u8>>) {
        *self.0.lock().unwrap() = Some((hash.to_string(), jpeg));
    }
}

/// Art ready to send.
#[derive(Debug, Clone)]
struct Art {
    hash: String,
    jpeg: Arc<Vec<u8>>,
    data_url: String,
    palette: [String; 3],
}

fn process_art(raw: &[u8]) -> anyhow::Result<Art> {
    let img = image::load_from_memory(raw)?;
    let img = if img.width() > ART_MAX || img.height() > ART_MAX {
        img.resize(ART_MAX, ART_MAX, FilterType::Triangle)
    } else {
        img
    };
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, ART_QUALITY).encode_image(&img.to_rgb8())?;
    Ok(Art {
        hash: hex::encode(&Sha256::digest(raw)[..8]),
        jpeg: Arc::new(jpeg.clone()),
        data_url: format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(&jpeg)),
        palette: palette_of(&img),
    })
}

pub struct NowPlaying {
    media: Arc<dyn MediaSource>,
    /// Last raw thumbnail and what it became (`None` if it didn't decode).
    art: Option<(Arc<Vec<u8>>, Option<Art>)>,
    store: ArtStore,
    log: LogOnce,
}

impl NowPlaying {
    pub fn new(media: Arc<dyn MediaSource>) -> Self {
        Self { media, art: None, store: ArtStore::default(), log: LogOnce::default() }
    }

    /// Publish the current art's JPEG into `store` (the host's `/art/<hash>` route reads it).
    pub fn with_store(mut self, store: ArtStore) -> Self {
        self.store = store;
        self
    }

    async fn art_for(&mut self, raw: Option<Arc<Vec<u8>>>) -> Option<Art> {
        let raw = raw?;
        if let Some((prev, art)) = &self.art {
            if Arc::ptr_eq(prev, &raw) || prev == &raw {
                return art.clone();
            }
        }
        let bytes = raw.clone();
        let art = match tokio::task::spawn_blocking(move || process_art(&bytes)).await {
            Ok(Ok(a)) => Some(a),
            Ok(Err(e)) => {
                tracing::debug!("album art not decodable: {e}");
                None
            }
            Err(_) => None,
        };
        if let Some(a) = &art {
            self.store.set(&a.hash, a.jpeg.clone());
        }
        self.art = Some((raw, art.clone()));
        art
    }
}

impl WidgetSource for NowPlaying {
    fn kind(&self) -> &'static str {
        "now_playing"
    }
    fn changed(&self) -> Option<Arc<Notify>> {
        Some(self.media.changed())
    }
    fn poll(&mut self) -> BoxFut<'_, Option<Value>> {
        Box::pin(async move {
            let info = match self.media.current().await {
                Ok(i) => {
                    self.log.ok();
                    i
                }
                // A hung media session reads as "nothing playing" until a call works again.
                Err(e) if e.is::<ComTimeout>() => None,
                Err(e) => {
                    self.log.fail("reading media session", e);
                    return None;
                }
            };
            let Some(i) = info else {
                return Some(json!({
                    "title": null, "artist": null, "album": null, "playing": false, "pos_ms": null,
                    "dur_ms": null, "art": null, "art_hash": null, "palette": null,
                }));
            };
            let art = self.art_for(i.art.clone()).await;
            Some(json!({
                "title": i.title,
                "artist": i.artist,
                "album": i.album,
                "playing": i.playing,
                "pos_ms": i.pos_ms,
                "dur_ms": i.dur_ms,
                "art": art.as_ref().map(|a| &a.data_url),
                "art_hash": art.as_ref().map(|a| &a.hash),
                "palette": art.as_ref().map(|a| &a.palette),
            }))
        })
    }
}

#[cfg(windows)]
pub use smtc::Smtc;

#[cfg(windows)]
mod smtc {
    use super::{MediaInfo, MediaSource};
    use crate::widgets::{BoxFut, ComWorker, COM_TIMEOUT};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use tokio::sync::Notify;
    use windows::core::Result;
    use windows::Foundation::TypedEventHandler;
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionMediaProperties as Props,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    };
    use windows::Storage::Streams::DataReader;

    /// Thumbnails bigger than this are skipped.
    const MAX_THUMB: u64 = 16 << 20;
    /// 100 ns ticks between 1601-01-01 (WinRT `DateTime`) and the Unix epoch.
    const EPOCH_DIFF_TICKS: i64 = 116_444_736_000_000_000;

    /// SMTC on a dedicated COM (MTA) thread; change events wake the source between polls.
    pub struct Smtc {
        worker: ComWorker<State>,
        changed: Arc<Notify>,
    }

    impl Smtc {
        pub fn new() -> anyhow::Result<Self> {
            let changed = Arc::new(Notify::new());
            let c = changed.clone();
            Ok(Self { worker: ComWorker::spawn("tessel-smtc", COM_TIMEOUT, move || State::new(c.clone()))?, changed })
        }
    }

    impl MediaSource for Smtc {
        fn current(&self) -> BoxFut<'_, anyhow::Result<Option<MediaInfo>>> {
            Box::pin(async move { Ok(self.worker.run(|s| s.query()).await??) })
        }
        fn changed(&self) -> Arc<Notify> {
            self.changed.clone()
        }
    }

    struct State {
        changed: Arc<Notify>,
        manager: Option<(Manager, i64)>,
        /// Session we have event handlers on: (session, props token, playback token, timeline token).
        watched: Option<(Session, i64, i64, i64)>,
        /// Set by MediaPropertiesChanged: re-read the thumbnail even if the title is the same.
        props_dirty: Arc<AtomicBool>,
        /// Thumbnail of the current track, keyed by title/artist/album.
        art: Option<(String, Option<Arc<Vec<u8>>>)>,
    }

    fn notify_handler<S: windows::core::RuntimeType + 'static, A: windows::core::RuntimeType + 'static>(
        n: &Arc<Notify>,
        dirty: Option<&Arc<AtomicBool>>,
    ) -> TypedEventHandler<S, A> {
        let (n, dirty) = (n.clone(), dirty.cloned());
        TypedEventHandler::new(move |_, _| {
            if let Some(d) = &dirty {
                d.store(true, Ordering::SeqCst);
            }
            n.notify_one();
            Ok(())
        })
    }

    impl State {
        fn new(changed: Arc<Notify>) -> Self {
            Self { changed, manager: None, watched: None, props_dirty: Arc::default(), art: None }
        }

        fn manager(&mut self) -> Result<Manager> {
            if self.manager.is_none() {
                let m = Manager::RequestAsync()?.join()?;
                let token = m.CurrentSessionChanged(&notify_handler(&self.changed, None))?;
                self.manager = Some((m, token));
            }
            Ok(self.manager.as_ref().unwrap().0.clone())
        }

        fn watch(&mut self, s: &Session) -> Result<()> {
            if self.watched.as_ref().is_some_and(|w| &w.0 == s) {
                return Ok(());
            }
            self.unwatch();
            tracing::debug!("watching media session {:?}", s.SourceAppUserModelId());
            let p = s.MediaPropertiesChanged(&notify_handler(&self.changed, Some(&self.props_dirty)))?;
            let b = s.PlaybackInfoChanged(&notify_handler(&self.changed, None))?;
            let t = s.TimelinePropertiesChanged(&notify_handler(&self.changed, None))?;
            self.watched = Some((s.clone(), p, b, t));
            self.art = None;
            Ok(())
        }

        fn unwatch(&mut self) {
            if let Some((s, p, b, t)) = self.watched.take() {
                let _ = s.RemoveMediaPropertiesChanged(p);
                let _ = s.RemovePlaybackInfoChanged(b);
                let _ = s.RemoveTimelinePropertiesChanged(t);
            }
        }

        fn query(&mut self) -> Result<Option<MediaInfo>> {
            let mgr = self.manager()?;
            let Ok(session) = mgr.GetCurrentSession() else {
                self.unwatch();
                return Ok(None); // no media session at all
            };
            self.watch(&session)?;
            let props = session.TryGetMediaPropertiesAsync()?.join()?;
            let (title, artist, album) =
                (props.Title()?.to_string_lossy(), props.Artist()?.to_string_lossy(), props.AlbumTitle()?.to_string_lossy());
            let playing = session.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing;
            let tl = session.GetTimelineProperties()?;
            let start = tl.StartTime()?.Duration;
            let dur = (tl.EndTime()?.Duration - start).max(0);
            let mut pos = (tl.Position()?.Duration - start).max(0);
            // Apps report position only now and then; extrapolate while playing.
            let updated = tl.LastUpdatedTime()?.UniversalTime;
            if playing && updated > 0 {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_nanos() as i64 / 100)
                    + EPOCH_DIFF_TICKS;
                let since = now - updated;
                if since > 0 && since < 24 * 3600 * 10_000_000 {
                    pos += since;
                }
            }
            if dur > 0 {
                pos = pos.min(dur);
            }

            let key = format!("{title}\u{1}{artist}\u{1}{album}");
            let dirty = self.props_dirty.swap(false, Ordering::SeqCst);
            let fresh = matches!(&self.art, Some((k, Some(_))) if *k == key) && !dirty;
            if !fresh {
                self.art = Some((key, read_thumbnail(&props).ok().flatten()));
            }
            Ok(Some(MediaInfo {
                title,
                artist,
                album,
                playing,
                pos_ms: (pos / 10_000) as u64,
                dur_ms: (dur / 10_000) as u64,
                art: self.art.as_ref().and_then(|a| a.1.clone()),
            }))
        }
    }

    impl Drop for State {
        fn drop(&mut self) {
            self.unwatch();
            if let Some((m, t)) = self.manager.take() {
                let _ = m.RemoveCurrentSessionChanged(t);
            }
        }
    }

    fn read_thumbnail(props: &Props) -> Result<Option<Arc<Vec<u8>>>> {
        let Ok(r) = props.Thumbnail() else { return Ok(None) };
        let stream = r.OpenReadAsync()?.join()?;
        let size = stream.Size()?;
        if size == 0 || size > MAX_THUMB {
            return Ok(None);
        }
        let reader = DataReader::CreateDataReader(&stream)?;
        let got = reader.LoadAsync(size as u32)?.join()?;
        let mut buf = vec![0u8; got as usize];
        reader.ReadBytes(&mut buf)?;
        Ok(Some(Arc::new(buf)))
    }
}
