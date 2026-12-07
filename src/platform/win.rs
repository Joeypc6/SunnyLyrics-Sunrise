//! Windows: System Media Transport Controls (the media flyout's session) and WinRT's HttpClient.

use super::{MediaError, NowPlaying, Response};
use std::cell::Cell;
use windows::Foundation::Uri;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager as Manager, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Web::Http::Filters::{HttpBaseProtocolFilter, HttpCacheReadBehavior, HttpCacheWriteBehavior, HttpCookieUsageBehavior};
use windows::Storage::Streams::UnicodeEncoding;
use windows::Web::Http::{HttpClient, HttpMethod, HttpRequestMessage, HttpStringContent};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::{HSTRING, RuntimeType};
use windows_future::{AsyncStatus, IAsyncOperation};
use std::time::{Duration, Instant};

thread_local! {
    /// The song whose art we read last, its palette and pixels, and how many reads are left (Spotify sets the art
    /// late).
    #[allow(clippy::type_complexity)]
    static ART: std::cell::RefCell<(String, Option<[u32; 3]>, Option<std::sync::Arc<Vec<u8>>>, u8)> = const { std::cell::RefCell::new((String::new(), None, None, 0)) };
    static COM: Cell<bool> = const { Cell::new(false) };
    static MANAGER: std::cell::RefCell<Option<Manager>> = const { std::cell::RefCell::new(None) };
}

/// Join the multithreaded apartment once per thread (WinRT's blocking `get` needs an MTA thread).
fn com() {
    COM.with(|c| {
        if !c.get() {
            // SAFETY: plain COM initialisation of this worker thread; a second call only returns S_FALSE.
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            c.set(true);
        }
    });
}

/// How long a call into the media session may take.
const MEDIA_LIMIT: Duration = Duration::from_secs(3);

fn soon() -> Instant {
    Instant::now() + MEDIA_LIMIT
}

/// The result of `op` if it comes by `deadline`; else it is cancelled and left behind, so that a hung media app can't
/// hold the thread (WinRT's own `join` waits for ever).
fn within<T: RuntimeType + 'static>(op: windows::core::Result<IAsyncOperation<T>>, deadline: Instant) -> Option<T> {
    let op = op.ok()?;
    while op.Status().ok()? == AsyncStatus::Started {
        if Instant::now() >= deadline {
            let _ = op.Cancel();
            return None;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    op.GetResults().ok()
}

/// WinRT DateTime (100 ns ticks since 1601-01-01) to Unix ms.
fn unix_ms(universal: i64) -> i64 {
    universal / 10_000 - 11_644_473_600_000
}

/// The session Windows calls current; for scripted tests, `SUNNYLYRICS_SOURCE` picks the session whose app id contains
/// it instead (so a test's silent player wins over music already playing on the PC).
fn pick_session(manager: &Manager) -> Option<windows::Media::Control::GlobalSystemMediaTransportControlsSession> {
    if let Some(needle) = std::env::var("SUNNYLYRICS_SOURCE").ok().filter(|s| !s.is_empty()) {
        let needle = needle.to_ascii_lowercase();
        let sessions = manager.GetSessions().ok()?;
        return sessions.into_iter().find(|s| s.SourceAppUserModelId().is_ok_and(|id| id.to_string_lossy().to_ascii_lowercase().contains(&needle)));
    }
    // A preferred app ("Music app"): its session, whichever Windows calls current; none when it isn't open.
    let pref = super::music_app();
    if pref != 0 {
        let sessions = manager.GetSessions().ok()?;
        let mine: Vec<_> = sessions.into_iter().filter(|s| s.SourceAppUserModelId().is_ok_and(|id| crate::logic::apps::app_matches(pref, &id.to_string_lossy()))).collect();
        // Of several (two browser windows), the one playing.
        let playing = |s: &windows::Media::Control::GlobalSystemMediaTransportControlsSession| {
            s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|st| st == windows::Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
        };
        return mine.iter().find(|s| playing(s)).or(mine.first()).cloned();
    }
    manager.GetCurrentSession().ok()
}

pub fn poll_media() -> Result<NowPlaying, MediaError> {
    com();
    let manager = MANAGER.with(|m| {
        let mut m = m.borrow_mut();
        if m.is_none() {
            *m = within(Manager::RequestAsync(), soon());
        }
        m.clone()
    });
    let Some(manager) = manager else { return Err(MediaError::Unsupported("media session manager unavailable")) };
    let session = pick_session(&manager).ok_or(MediaError::Nothing)?;
    let props = within(session.TryGetMediaPropertiesAsync(), soon()).ok_or(MediaError::Nothing)?;
    let title = props.Title().map(|s| s.to_string_lossy()).unwrap_or_default();
    if title.trim().is_empty() {
        return Err(MediaError::Nothing);
    }
    let art_key = format!("{title}|{}", props.Artist().map(|s| s.to_string_lossy()).unwrap_or_default());
    let (palette, art) = ART.with(|a| {
        let mut a = a.borrow_mut();
        if a.0 != art_key {
            *a = (art_key, None, None, 4);
        }
        if a.2.is_none() && a.3 > 0 {
            a.3 -= 1;
            if let Some(bgra) = art_pixels(&props) {
                a.1 = crate::logic::style::album_palette(&bgra);
                let mut rgba = bgra;
                for px in rgba.chunks_exact_mut(4) {
                    px.swap(0, 2);
                }
                a.2 = Some(std::sync::Arc::new(rgba));
            }
        }
        (a.1, a.2.clone())
    });
    let mut np = NowPlaying {
        palette,
        art,
        title,
        artist: props.Artist().map(|s| s.to_string_lossy()).unwrap_or_default(),
        album: props.AlbumTitle().map(|s| s.to_string_lossy()).unwrap_or_default(),
        app: session.SourceAppUserModelId().map(|s| s.to_string_lossy()).unwrap_or_default(),
        rate: 1.0,
        sampled_at: super::now_ms(),
        ..NowPlaying::default()
    };
    if let Ok(tl) = session.GetTimelineProperties() {
        let start = tl.StartTime().map_or(0, |t| t.Duration);
        let end = tl.EndTime().map_or(0, |t| t.Duration);
        np.duration_ms = ((end - start) / 10_000).max(0);
        np.position_ms = (tl.Position().map_or(0, |t| t.Duration) - start).max(0) / 10_000;
        if let Ok(at) = tl.LastUpdatedTime() {
            let at = unix_ms(at.UniversalTime);
            // Some apps never fill it in; then the position is as of now.
            if at > 0 && at <= np.sampled_at + 1000 {
                np.sampled_at = at;
            }
        }
    }
    if let Ok(info) = session.GetPlaybackInfo() {
        np.playing = info.PlaybackStatus().is_ok_and(|s| s == Status::Playing);
        if let Ok(r) = info.PlaybackRate().and_then(|r| r.Value())
            && r.is_finite()
            && r > 0.0
        {
            np.rate = r;
        }
    }
    Ok(np)
}

/// The album art, shrunk to `ART_SIZE` square, as BGRA (spec 06; the card's cover). Worker thread only.
fn art_pixels(props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties) -> Option<Vec<u8>> {
    use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode, ExifOrientationMode};
    let deadline = soon();
    let stream = within(props.Thumbnail().ok()?.OpenReadAsync(), deadline)?;
    let decoder = within(BitmapDecoder::CreateAsync(&stream), deadline)?;
    let t = BitmapTransform::new().ok()?;
    t.SetScaledWidth(super::ART_SIZE).ok()?;
    t.SetScaledHeight(super::ART_SIZE).ok()?;
    let data = within(
        decoder.GetPixelDataTransformedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Straight, &t, ExifOrientationMode::IgnoreExifOrientation, ColorManagementMode::DoNotColorManage),
        deadline,
    )?;
    let px = data.DetachPixelData().ok()?;
    (px.len() == (super::ART_SIZE * super::ART_SIZE * 4) as usize).then(|| px.to_vec())
}

pub fn request(req: &super::Request) -> Result<Response, String> {
    com();
    let run = || -> windows::core::Result<Response> {
        let filter = HttpBaseProtocolFilter::new()?;
        // Nothing on disk: no WinINet cache reads or writes, no cookies (spec 01 "Cache").
        let cache = filter.CacheControl()?;
        cache.SetReadBehavior(HttpCacheReadBehavior::NoCache)?;
        cache.SetWriteBehavior(HttpCacheWriteBehavior::NoCache)?;
        filter.SetCookieUsageBehavior(HttpCookieUsageBehavior::NoCookies)?;
        let client = HttpClient::Create(&filter)?;
        let method = HttpMethod::Create(&HSTRING::from(req.method))?;
        let msg = HttpRequestMessage::Create(&method, &Uri::CreateUri(&HSTRING::from(req.url.as_str()))?)?;
        let headers = msg.Headers()?;
        for (k, v) in &req.headers {
            headers.TryAppendWithoutValidation(&HSTRING::from(k.as_str()), &HSTRING::from(v.as_str()))?;
        }
        match &req.body {
            Some((kind, body)) => {
                let content = HttpStringContent::CreateFromStringWithEncodingAndMediaType(&HSTRING::from(body.as_str()), UnicodeEncoding::Utf8, &HSTRING::from(kind.as_str()))?;
                msg.SetContent(&content)?;
            }
            // Spotify wants a Content-Length on bodiless PUTs: send an empty body.
            None if req.method != "GET" => {
                let content = HttpStringContent::CreateFromStringWithEncodingAndMediaType(&HSTRING::new(), UnicodeEncoding::Utf8, &HSTRING::from("application/json"))?;
                msg.SetContent(&content)?;
            }
            None => {}
        }
        let resp = client.SendRequestAsync(&msg)?.join()?;
        let status = resp.StatusCode()?.0 as u16;
        let retry_after = resp.Headers().and_then(|h| h.Lookup(&HSTRING::from("Retry-After"))).ok().and_then(|v| v.to_string_lossy().trim().parse().ok());
        let body = resp.Content()?.ReadAsStringAsync()?.join()?.to_string_lossy();
        let _ = client.Close();
        Ok(Response { status, body, retry_after })
    };
    run().map_err(|e| e.message().to_string())
}

/// Skip back, toggle play/pause or skip ahead in the current session. Worker thread only.
pub fn control(c: super::Control) {
    com();
    // One limit for the whole command: the next one is never held longer.
    let deadline = soon();
    let Some(manager) = within(Manager::RequestAsync(), deadline) else { return };
    let Some(session) = pick_session(&manager) else { return };
    let op = match c {
        super::Control::Previous => session.TrySkipPreviousAsync(),
        super::Control::PlayPause => session.TryTogglePlayPauseAsync(),
        super::Control::Next => session.TrySkipNextAsync(),
        super::Control::SeekBy(delta) => {
            let Ok(tl) = session.GetTimelineProperties() else { return };
            let start = tl.StartTime().map_or(0, |t| t.Duration);
            let end = tl.EndTime().map_or(0, |t| t.Duration);
            let mut pos = tl.Position().map_or(0, |t| t.Duration);
            // The timeline is as of LastUpdatedTime: move it to now while playing.
            if let (Ok(at), Ok(info)) = (tl.LastUpdatedTime(), session.GetPlaybackInfo())
                && info.PlaybackStatus().is_ok_and(|s| s == Status::Playing)
            {
                let at = unix_ms(at.UniversalTime);
                let now = super::now_ms();
                if at > 0 && at <= now {
                    pos += (now - at) * 10_000;
                }
            }
            let to = (pos + delta * 10_000).max(start);
            let to = if end > start { to.min(end - 10_000) } else { to };
            session.TryChangePlaybackPositionAsync(to)
        }
    };
    let _ = within(op, deadline);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t_sec_hung_media_call_is_abandoned() {
        com();
        let (release, held) = std::sync::mpsc::channel::<()>();
        let hung = IAsyncOperation::<bool>::spawn(move || {
            let _ = held.recv_timeout(Duration::from_secs(20));
            Ok(true)
        });
        let from = Instant::now();
        assert_eq!(within(Ok(hung), from + Duration::from_millis(200)), None);
        assert!(from.elapsed() >= Duration::from_millis(200) && from.elapsed() < Duration::from_secs(10));
        let _ = release.send(());
        assert_eq!(within(Ok(IAsyncOperation::ready(Ok(true))), soon()), Some(true));
    }
}
