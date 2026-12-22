//! Mixeur Windows (WASAPI) : volume général, micro, applis, choix de la sortie.
use crate::{cfg::log, shell, tap::Tap, Emit};
use serde_json::{json, Map, Value};
use std::{collections::HashMap, ffi::c_void, sync::mpsc::{Receiver, RecvTimeoutError, Sender}, time::{Duration, Instant}};
use windows::{
    core::{Interface, IUnknown, Result, GUID, HRESULT, PCWSTR, PWSTR},
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Foundation::CloseHandle,
        Media::Audio::{Endpoints::{IAudioEndpointVolume, IAudioMeterInformation}, *},
        System::{Com::{StructuredStorage::PropVariantToStringAlloc, *}, Threading::*},
    },
};

pub enum Cmd { Vol(String, f32), Mute(String, bool), Out(String), NextOut, ToggleMic, Meters(bool) }

struct End { vol: IAudioEndpointVolume, meter: Option<IAudioMeterInformation> }
/// « key » : sortie et numéro de session Windows, stables d'un balayage à l'autre
struct Ses { key: (usize, String), vol: ISimpleAudioVolume, meter: Option<IAudioMeterInformation>, ctl: IAudioSessionControl2 }
struct App { id: String, name: String, ses: Vec<Ses> }

unsafe fn wide(p: PWSTR) -> String { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as *const c_void)); s }
unsafe fn dev_name(d: &IMMDevice) -> String {
    (|| -> Result<String> { let v = d.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_Device_FriendlyName)?; Ok(wide(PropVariantToStringAlloc(&v)?)) })().unwrap_or_else(|_| "Sortie".into())
}
unsafe fn endpoint(e: &IMMDeviceEnumerator, flow: EDataFlow) -> Option<End> {
    let d = e.GetDefaultAudioEndpoint(flow, eConsole).ok()?;
    Some(End { vol: d.Activate(CLSCTX_ALL, None).ok()?, meter: d.Activate(CLSCTX_ALL, None).ok() })
}

/// Change la sortie par défaut (interface interne de Windows, la même qu'emploient SoundSwitch et EarTrumpet)
unsafe fn set_default(id: &str) -> Result<()> {
    const CLSID: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    const IID: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
    let u: IUnknown = CoCreateInstance(&CLSID, None, CLSCTX_ALL)?;
    let mut p: *mut c_void = std::ptr::null_mut();
    u.query(&IID, &mut p).ok()?;
    let _own = IUnknown::from_raw(p);
    let w: Vec<u16> = id.encode_utf16().chain([0]).collect();
    // 3 méthodes IUnknown + 10 méthodes avant SetDefaultEndpoint
    let f: unsafe extern "system" fn(*mut c_void, PCWSTR, ERole) -> HRESULT = std::mem::transmute(*(*(p as *const *const *const c_void)).add(13));
    for r in [eConsole, eMultimedia, eCommunications] { f(p, PCWSTR(w.as_ptr()), r).ok()?; }
    Ok(())
}

unsafe fn exe_of(pid: u32) -> Option<String> {
    let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
    let (mut b, mut n) = ([0u16; 1024], 1024u32);
    let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
    let _ = CloseHandle(h);
    r.ok()?;
    Some(String::from_utf16_lossy(&b[..n as usize]))
}

struct Mixer { en: IMMDeviceEnumerator, out: Option<End>, mic: Option<End>, outs: Vec<(String, String, bool)>, apps: Vec<App>, names: HashMap<String, String>, taps: HashMap<(usize, String), Tap>, shell: Sender<shell::Cmd> }

impl Mixer {
    unsafe fn scan(&mut self) -> Result<()> {
        self.out = endpoint(&self.en, eRender);
        self.mic = endpoint(&self.en, eCapture);
        let def = self.en.GetDefaultAudioEndpoint(eRender, eConsole).and_then(|d| d.GetId()).map(|p| wide(p)).unwrap_or_default();
        let col = self.en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let (mut outs, mut found) = (vec![], Vec::<App>::new());
        for i in 0..col.GetCount()? {
            let d = col.Item(i)?;
            let id = wide(d.GetId()?);
            outs.push((id.clone(), dev_name(&d), id == def));
            // Discord ou un jeu peut jouer ailleurs que sur la sortie par défaut : on regarde partout
            let Ok(m) = d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
            let Ok(list) = m.GetSessionEnumerator() else { continue };
            for k in 0..list.GetCount().unwrap_or(0) { let _ = self.session(&list, i as usize, k, &mut found); }
        }
        self.outs = outs;
        // Garde l'ordre d'apparition : un curseur ne bouge jamais de place sous le doigt
        let mut next = vec![];
        for a in self.apps.drain(..) { if let Some(i) = found.iter().position(|f| f.id == a.id) { next.push(found.remove(i)); } }
        next.append(&mut found);
        self.apps = next;
        let live: std::collections::HashSet<_> = self.apps.iter().flat_map(|a| a.ses.iter().map(|s| &s.key)).collect();
        self.taps.retain(|k, _| live.contains(k));
        Ok(())
    }
    unsafe fn session(&mut self, list: &IAudioSessionEnumerator, dev: usize, k: i32, found: &mut Vec<App>) -> Result<()> {
        let ctl: IAudioSessionControl2 = list.GetSession(k)?.cast()?;
        if ctl.GetState()? == AudioSessionStateExpired { return Ok(()); }
        let (id, path) = if ctl.IsSystemSoundsSession().0 == 0 { ("app:windows".to_string(), String::new()) } else {
            let Some(p) = exe_of(ctl.GetProcessId()?) else { return Ok(()) };
            (format!("app:{}", p.rsplit('\\').next().unwrap_or(&p).to_lowercase()), p)
        };
        let mut key = (dev, ctl.GetSessionInstanceIdentifier().map(|p| wide(p)).unwrap_or_default());
        while found.iter().any(|a| a.ses.iter().any(|s| s.key == key)) { key.1.push('+'); }
        let s = Ses { key, vol: ctl.cast()?, meter: ctl.cast().ok(), ctl };
        if let Some(a) = found.iter_mut().find(|a| a.id == id) { a.ses.push(s); return Ok(()); }
        if !self.names.contains_key(&id) {
            let n = if path.is_empty() { "Windows".into() } else { let _ = self.shell.send(shell::Cmd::Icon(id.clone(), path.clone())); shell::exe_name(&path) };
            self.names.insert(id.clone(), n);
        }
        found.push(App { name: self.names[&id].clone(), id, ses: vec![s] });
        Ok(())
    }
    unsafe fn state(&self) -> Value {
        let ep = |e: &Option<End>| e.as_ref().and_then(|e| Some(json!({"v": (e.vol.GetMasterVolumeLevelScalar().ok()? * 100.).round(), "m": e.vol.GetMute().ok()?.as_bool()})));
        let apps: Vec<Value> = self.apps.iter().filter_map(|a| {
            let s = a.ses.iter().find(|s| s.ctl.GetState() == Ok(AudioSessionStateActive)).or(a.ses.first())?;
            Some(json!({"id": a.id, "name": a.name, "v": (s.vol.GetMasterVolume().ok()? * 100.).round(), "m": a.ses.iter().all(|s| s.vol.GetMute().map(|b| b.as_bool()).unwrap_or(false)),
                "active": a.ses.iter().any(|s| s.ctl.GetState() == Ok(AudioSessionStateActive))}))
        }).collect();
        json!({"outs": self.outs.iter().map(|o| json!({"id": o.0, "name": o.1, "def": o.2})).collect::<Vec<_>>(), "master": ep(&self.out), "mic": ep(&self.mic), "apps": apps})
    }
    unsafe fn peaks(&mut self) -> (Map<String, Value>, bool) {
        let mut m = Map::new();
        let mut any = false;
        let mut put = |k: &str, v: f32| { if v > 0.004 { any = true; m.insert(k.into(), json!((v.min(1.).sqrt() * 100.).round() / 100.)); } };
        for (k, e) in [("master", &self.out), ("mic", &self.mic)] { if let Some(t) = e.as_ref().and_then(|e| e.meter.as_ref()) { put(k, t.GetPeakValue().unwrap_or(0.)); } }
        let now: Vec<Vec<f32>> = self.apps.iter().map(|a| a.ses.iter().map(|s| s.meter.as_ref().and_then(|m| m.GetPeakValue().ok()).unwrap_or(0.)).collect()).collect();
        for (i, a) in self.apps.iter().enumerate() {
            let mut own = 0f32;
            for (s, v) in a.ses.iter().zip(&now[i]) {
                // Les autres applis sur la même sortie, sans celles qui ne font qu'écouter elles aussi
                let rest = self.apps.iter().zip(&now).enumerate().filter(|(j, _)| *j != i).flat_map(|(_, (b, w))| b.ses.iter().zip(w))
                    .filter(|(x, _)| x.key.0 == s.key.0 && !self.taps.get(&x.key).is_some_and(|t| t.on)).fold(0f32, |m, (_, w)| m.max(*w));
                let t = self.taps.entry(s.key.clone()).or_default();
                if t.feed(*v, rest) { log(&format!("Niveaux : {} {}", a.name, if t.on { "écoute le son du PC, cette écoute est ignorée" } else { "joue bien du son, niveau affiché" })); }
                if !t.on { own = own.max(*v); }
            }
            put(&a.id, own);
        }
        (m, any)
    }
    unsafe fn apply(&mut self, c: Cmd) -> Result<()> {
        let null = std::ptr::null();
        match c {
            Cmd::Vol(id, v) => {
                let v = (v / 100.).clamp(0., 1.);
                match id.as_str() {
                    "master" => if let Some(e) = &self.out { e.vol.SetMasterVolumeLevelScalar(v, null)?; if v > 0. { e.vol.SetMute(false, null)?; } },
                    "mic" => if let Some(e) = &self.mic { e.vol.SetMasterVolumeLevelScalar(v, null)?; },
                    _ => for s in self.apps.iter().filter(|a| a.id == id).flat_map(|a| &a.ses) { let _ = s.vol.SetMasterVolume(v, null); },
                }
            }
            Cmd::Mute(id, m) => match id.as_str() {
                "master" => if let Some(e) = &self.out { e.vol.SetMute(m, null)?; },
                "mic" => if let Some(e) = &self.mic { e.vol.SetMute(m, null)?; },
                _ => for s in self.apps.iter().filter(|a| a.id == id).flat_map(|a| &a.ses) { let _ = s.vol.SetMute(m, null); },
            },
            Cmd::ToggleMic => if let Some(e) = &self.mic { let m = e.vol.GetMute()?.as_bool(); e.vol.SetMute(!m, null)?; },
            Cmd::Out(id) => { if self.outs.iter().any(|o| o.0 == id) { set_default(&id)?; self.scan()?; } }
            Cmd::NextOut => if !self.outs.is_empty() { let i = self.outs.iter().position(|o| o.2).map_or(0, |i| (i + 1) % self.outs.len()); set_default(&self.outs[i].0.clone())?; self.scan()?; },
            Cmd::Meters(_) => {}
        }
        Ok(())
    }
}

pub fn run(rx: Receiver<Cmd>, shell: Sender<shell::Cmd>, mut meters: bool, emit: Emit) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let en: IMMDeviceEnumerator = match CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) { Ok(e) => e, Err(e) => { log(&format!("Audio indisponible : {e}")); return; } };
        let mut m = Mixer { en, out: None, mic: None, outs: vec![], apps: vec![], names: HashMap::new(), taps: HashMap::new(), shell };
        let (mut last, mut scan, mut poll, mut loud) = (Value::Null, Instant::now() - Duration::from_secs(9), Instant::now() - Duration::from_secs(9), false);
        let mut warned = false;
        loop {
            if scan.elapsed() > Duration::from_millis(1500) {
                if let Err(e) = m.scan() { if !warned { warned = true; log(&format!("Audio : lecture des sorties, {e}")); } }
                scan = Instant::now();
            }
            if poll.elapsed() > Duration::from_millis(230) { poll = Instant::now(); let s = m.state(); if s != last { emit.send("audio", s.clone()); last = s; } }
            if meters { let (p, any) = m.peaks(); if any || loud { emit.send("peaks", Value::Object(p)); } loud = any; }
            let mut next = rx.recv_timeout(Duration::from_millis(if meters { 85 } else { 230 }));
            loop {
                match next {
                    Ok(Cmd::Meters(b)) => { meters = b; emit.send("peaks", json!({})); }
                    Ok(c) => { if let Err(e) = m.apply(c) { log(&format!("Audio : réglage refusé, {e}")); emit.toast("Windows a refusé ce réglage audio"); } poll = Instant::now() - Duration::from_secs(9); }
                    Err(RecvTimeoutError::Disconnected) => return,
                    Err(_) => break,
                }
                next = rx.try_recv().map_err(|_| RecvTimeoutError::Timeout);
            }
        }
    }
}
