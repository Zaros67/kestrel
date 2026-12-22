//! Ce qui joue en ce moment (contrôles multimédias de Windows) : EncoreTube, Spotify, navigateur…
use crate::{cfg::log, shell, Emit};
use base64::Engine;
use serde_json::{json, Value};
use std::{sync::mpsc::{Receiver, RecvTimeoutError}, time::{Duration, SystemTime}};
use windows::{core::Result, Media::Control::*, Storage::Streams::DataReader, Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED}};
type Session = GlobalSystemMediaTransportControlsSession;
const PLAYING: GlobalSystemMediaTransportControlsSessionPlaybackStatus = GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;

fn playing(s: &Session) -> bool { s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).map(|p| p == PLAYING).unwrap_or(false) }

/// La session que Windows met en avant, sauf si elle est en pause pendant qu'une autre joue
fn pick(m: &GlobalSystemMediaTransportControlsSessionManager) -> Option<Session> {
    let cur = m.GetCurrentSession().ok();
    if cur.as_ref().is_some_and(playing) { return cur; }
    m.GetSessions().ok().and_then(|l| (0..l.Size().unwrap_or(0)).filter_map(|i| l.GetAt(i).ok()).find(playing)).or(cur)
}

/// YouTube fournit souvent des pochettes avec des bandes noires : on les coupe, puis on prend le carré central
fn square(im: image::DynamicImage) -> image::DynamicImage {
    let g = im.to_luma8();
    let (w, h) = g.dimensions();
    let dark = |y: u32| (0..w).map(|x| g.get_pixel(x, y)[0] as u32).sum::<u32>() < 12 * w;
    let top = (0..h / 4).take_while(|y| dark(*y)).count() as u32;
    let bot = (0..h / 4).take_while(|y| dark(h - 1 - *y)).count() as u32;
    let (hh, y0) = (h - top - bot, top);
    let s = w.min(hh);
    if s < 16 { return im; }
    im.crop_imm((w - s) / 2, y0 + (hh - s) / 2, s, s)
}

fn cover(p: &GlobalSystemMediaTransportControlsSessionMediaProperties) -> Result<String> {
    let s = p.Thumbnail()?.OpenReadAsync()?.join()?;
    let n = s.Size()?.min(4 << 20) as u32;
    let r = DataReader::CreateDataReader(&s)?;
    r.LoadAsync(n)?.join()?;
    let mut b = vec![0; r.UnconsumedBufferLength()? as usize];
    r.ReadBytes(&mut b)?;
    let Ok(im) = image::load_from_memory(&b) else { return Ok(String::new()) };
    let mut out = std::io::Cursor::new(vec![]);
    let _ = square(im).thumbnail(256, 256).to_rgb8().write_to(&mut out, image::ImageFormat::Jpeg);
    Ok(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(out.into_inner())))
}

pub fn run(rx: Receiver<String>, emit: Emit) {
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    let m = match GlobalSystemMediaTransportControlsSessionManager::RequestAsync().and_then(|a| a.join()) { Ok(m) => m, Err(e) => { log(&format!("Lecture : {e}")); return; } };
    let (mut last, mut key, mut art, mut tries, mut app) = (Value::Null, String::new(), String::new(), 0, (String::new(), String::new()));
    loop {
        let v = pick(&m).and_then(|s| (|| -> Result<Value> {
            let p = s.TryGetMediaPropertiesAsync()?.join()?;
            let (title, artist, src) = (p.Title()?.to_string(), p.Artist()?.to_string(), s.SourceAppUserModelId()?.to_string());
            let k = format!("{src}|{title}|{artist}");
            if k != key { key = k; art.clear(); tries = 0; }
            // La pochette arrive parfois après le titre
            if art.is_empty() && tries < 6 { tries += 1; art = cover(&p).unwrap_or_default(); }
            if app.0 != src { app = (src.clone(), shell::aumid_name(&src)); }
            let (t, on) = (s.GetTimelineProperties()?, playing(&s));
            let sec = |t: windows::Foundation::TimeSpan| t.Duration as f64 / 1e7;
            let dur = sec(t.EndTime()?) - sec(t.StartTime()?);
            let mut pos = sec(t.Position()?);
            if on {
                // LastUpdatedTime compte depuis 1601, par pas de 100 ns
                let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs_f64() + 11_644_473_600.;
                let age = now - t.LastUpdatedTime()?.UniversalTime as f64 / 1e7;
                if (0. ..86_400.).contains(&age) { pos += age; }
            }
            Ok(json!({"title": title, "artist": artist, "app": app.1, "playing": on, "cover": art, "dur": dur.max(0.).round(), "pos": pos.max(0.).round()}))
        })().ok()).unwrap_or(Value::Null);
        // La page avance la barre seule : on ne renvoie que ce qui change vraiment
        let moved = (v["pos"].as_f64().unwrap_or(0.) - last["pos"].as_f64().unwrap_or(0.) - if v["playing"] == true { 1. } else { 0. }).abs() > 2.5;
        let same = ["title", "artist", "app", "playing", "cover", "dur"].iter().all(|k| v[k] == last[k]) && v.is_null() == last.is_null();
        if !same || moved { emit.send("media", v.clone()); }
        last = v;
        match rx.recv_timeout(Duration::from_secs(1)) {
            Ok(c) => {
                let r = pick(&m).map(|s| match c.as_str() { "prev" => s.TrySkipPreviousAsync(), "next" => s.TrySkipNextAsync(), _ => s.TryTogglePlayPauseAsync() }.and_then(|a| a.join()));
                if !matches!(r, Some(Ok(true))) { emit.toast(if r.is_none() { "Rien en lecture" } else { "Ce lecteur n’accepte pas cette commande" }); }
                std::thread::sleep(Duration::from_millis(150));
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(_) => return,
        }
    }
}
