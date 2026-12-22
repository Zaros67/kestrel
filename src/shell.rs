//! Tuiles : lancer une appli, ouvrir un site, taper un raccourci ; icônes et liste des applis installées.
use crate::{cfg::{log, Tile}, Emit};
use base64::Engine;
use serde_json::json;
use std::{ffi::c_void, sync::mpsc::Receiver};
use windows::{
    core::{Result, HSTRING, PCWSTR},
    Win32::{
        Foundation::{POINT, SIZE},
        Graphics::Gdi::*,
        Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW},
        System::{Com::*, Registry::*, Shutdown::LockWorkStation},
        UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::{SetCursorPos, AllowSetForegroundWindow, SW_SHOWNORMAL}},
    },
};

pub enum Cmd { Icon(String, String), Apps, Run(Tile), Shot(Tile, Option<POINT>) }

const APPS: &str = r"shell:AppsFolder\";

/// Nom lisible d'un exe (« FileDescription »), sinon le nom du fichier
pub fn exe_name(path: &str) -> String {
    let stem = path.rsplit('\\').next().unwrap_or(path).trim_end_matches(".exe").to_string();
    unsafe {
        let h = HSTRING::from(path);
        let n = GetFileVersionInfoSizeW(&h, None);
        if n == 0 { return stem; }
        let mut b = vec![0u8; n as usize];
        if GetFileVersionInfoW(&h, None, n, b.as_mut_ptr() as _).is_err() { return stem; }
        let (mut p, mut l): (*mut c_void, u32) = (std::ptr::null_mut(), 0);
        if !VerQueryValueW(b.as_ptr() as _, &HSTRING::from(r"\VarFileInfo\Translation"), &mut p, &mut l).as_bool() || l < 4 { return stem; }
        let t = std::slice::from_raw_parts(p as *const u16, 2);
        let q = HSTRING::from(format!(r"\StringFileInfo\{:04x}{:04x}\FileDescription", t[0], t[1]));
        if !VerQueryValueW(b.as_ptr() as _, &q, &mut p, &mut l).as_bool() || l < 2 { return stem; }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(p as *const u16, l as usize));
        let s = s.trim_end_matches('\0').trim();
        if s.is_empty() { stem } else { s.to_string() }
    }
}

/// Nom d'une appli à partir de l'identifiant donné par les contrôles multimédias
pub fn aumid_name(id: &str) -> String {
    let r: Result<String> = unsafe { (|| { let i: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(format!("{APPS}{id}")), None)?; name(&i, SIGDN_NORMALDISPLAY) })() };
    r.unwrap_or_else(|_| id.rsplit(['\\', '!']).next().unwrap_or(id).trim_end_matches(".exe").to_string())
}

unsafe fn name(i: &IShellItem, k: SIGDN) -> Result<String> {
    let p = i.GetDisplayName(k)?;
    let s = p.to_string().unwrap_or_default();
    CoTaskMemFree(Some(p.0 as *const c_void));
    Ok(s)
}

/// Icône 64 px d'un exe ou d'une appli, en PNG base64
unsafe fn icon(path: &str) -> Result<String> {
    let f: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
    let bmp = f.GetImage(SIZE { cx: 64, cy: 64 }, SIIGBF_ICONONLY)?;
    let mut bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: 64, biHeight: -64, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    let mut px = vec![0u8; 64 * 64 * 4];
    let dc = GetDC(None);
    let n = GetDIBits(dc, bmp, 0, 64, Some(px.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
    ReleaseDC(None, dc);
    let _ = DeleteObject(bmp.into());
    if n == 0 { return Err(windows::core::Error::from_thread()); }
    // BGRA prémultiplié vers RGBA ; vieilles icônes sans transparence : opaques
    let opaque = px.chunks(4).all(|p| p[3] == 0);
    for p in px.chunks_mut(4) {
        p.swap(0, 2);
        if opaque { p[3] = 255; } else if p[3] > 0 { let a = p[3] as u32; for c in &mut p[..3] { *c = (*c as u32 * 255 / a).min(255) as u8; } }
    }
    let mut out = std::io::Cursor::new(vec![]);
    if let Some(im) = image::RgbaImage::from_raw(64, 64, px) { let _ = im.write_to(&mut out, image::ImageFormat::Png); }
    Ok(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(out.into_inner())))
}

/// Tout ce que montre le menu Démarrer, applis du Store comprises
unsafe fn apps() -> Result<Vec<(String, String)>> {
    let f: IShellItem = SHCreateItemFromParsingName(&HSTRING::from("shell:AppsFolder"), None)?;
    let e: IEnumShellItems = f.BindToHandler(None, &BHID_EnumItems)?;
    let mut v = vec![];
    loop {
        let mut it = [None];
        let mut n = 0;
        if e.Next(&mut it, Some(&mut n)).is_err() || n == 0 { break; }
        if let Some(i) = it[0].take() { if let (Ok(a), Ok(b)) = (name(&i, SIGDN_PARENTRELATIVEPARSING), name(&i, SIGDN_NORMALDISPLAY)) { v.push((format!("{APPS}{a}"), b)); } }
    }
    v.sort_by_key(|a| a.1.to_lowercase());
    Ok(v)
}

fn open(target: &str) -> bool { open_with(target, "") }

fn open_with(target: &str, args: &str) -> bool {
    let dir = std::path::Path::new(target).parent().filter(|p| p.is_absolute() && p.is_dir()).map(|p| HSTRING::from(p.as_os_str())).unwrap_or_default();
    unsafe {
        let _ = AllowSetForegroundWindow(u32::MAX);
        let d = if dir.is_empty() { PCWSTR::null() } else { PCWSTR(dir.as_ptr()) };
        ShellExecuteW(None, windows::core::w!("open"), &HSTRING::from(target), &HSTRING::from(args), d, SW_SHOWNORMAL).0 as isize > 32
    }
}
pub fn open_url(u: &str) { open(u); }

/// Touche physique (norme « KeyboardEvent.code ») vers code matériel ; le bool dit « touche étendue »
fn scan(code: &str) -> Option<(u16, bool)> {
    let row = |s: &str, base: u16| code.strip_prefix("Key").and_then(|k| s.find(k)).map(|i| base + i as u16);
    if code.len() == 4 { if let Some(s) = row("QWERTYUIOP", 0x10).or(row("ASDFGHJKL", 0x1E)).or(row("ZXCVBNM", 0x2C)) { return Some((s, false)); } }
    if let Some(d) = code.strip_prefix("Digit").and_then(|d| d.parse::<u16>().ok()) { return Some((if d == 0 { 0x0B } else { d + 1 }, false)); }
    if let Some(f) = code.strip_prefix('F').and_then(|d| d.parse::<u16>().ok()) { return match f { 1..=10 => Some((0x3A + f, false)), 11 | 12 => Some((0x4C + f, false)), 13..=23 => Some((0x57 + f, false)), 24 => Some((0x76, false)), _ => None }; }
    Some(match code {
        "Escape" => (0x01, false), "Minus" => (0x0C, false), "Equal" => (0x0D, false), "Backspace" => (0x0E, false), "Tab" => (0x0F, false), "BracketLeft" => (0x1A, false), "BracketRight" => (0x1B, false),
        "Enter" => (0x1C, false), "Semicolon" => (0x27, false), "Quote" => (0x28, false), "Backquote" => (0x29, false), "Backslash" => (0x2B, false), "IntlBackslash" => (0x56, false), "Comma" => (0x33, false), "Period" => (0x34, false),
        "Slash" => (0x35, false), "Space" => (0x39, false), "CapsLock" => (0x3A, false), "ScrollLock" => (0x46, false), "NumLock" => (0x45, true),
        "Numpad0" => (0x52, false), "Numpad1" => (0x4F, false), "Numpad2" => (0x50, false), "Numpad3" => (0x51, false), "Numpad4" => (0x4B, false), "Numpad5" => (0x4C, false), "Numpad6" => (0x4D, false), "Numpad7" => (0x47, false),
        "Numpad8" => (0x48, false), "Numpad9" => (0x49, false), "NumpadAdd" => (0x4E, false), "NumpadSubtract" => (0x4A, false), "NumpadMultiply" => (0x37, false), "NumpadDecimal" => (0x53, false),
        "NumpadDivide" => (0x35, true), "NumpadEnter" => (0x1C, true), "PrintScreen" => (0x37, true), "Insert" => (0x52, true), "Delete" => (0x53, true), "Home" => (0x47, true), "End" => (0x4F, true), "PageUp" => (0x49, true), "PageDown" => (0x51, true),
        "ArrowUp" => (0x48, true), "ArrowDown" => (0x50, true), "ArrowLeft" => (0x4B, true), "ArrowRight" => (0x4D, true),
        _ => return None,
    })
}

fn keys(combo: &str) -> bool {
    let mut seq = vec![];
    for k in combo.split('+') {
        seq.push(match k { "Ctrl" => (0x1D, false), "Shift" => (0x2A, false), "Alt" => (0x38, false), "Win" => (0x5B, true), c => match scan(c) { Some(s) => s, None => return false } });
    }
    let ev = |(s, x): (u16, bool), up: bool| {
        let mut f = KEYEVENTF_SCANCODE;
        if x { f |= KEYEVENTF_EXTENDEDKEY; }
        if up { f |= KEYEVENTF_KEYUP; }
        INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wScan: s, dwFlags: f, ..Default::default() } } }
    };
    let send = |v: &[INPUT]| unsafe { SendInput(v, std::mem::size_of::<INPUT>() as i32) } as usize == v.len();
    let down: Vec<INPUT> = seq.iter().map(|k| ev(*k, false)).collect();
    let up: Vec<INPUT> = seq.iter().rev().map(|k| ev(*k, true)).collect();
    let a = send(&down);
    // Une touche relâchée aussitôt n'est pas vue par certains jeux
    std::thread::sleep(std::time::Duration::from_millis(45));
    send(&up) && a
}

/// ShareX exécute l'ordre dans sa copie déjà ouverte, avec les réglages de l'utilisateur, sans montrer sa fenêtre
fn sharex(order: &str) -> bool {
    let p = format!(r"{}\ShareX\ShareX.exe", std::env::var("ProgramFiles").unwrap_or_default());
    open_with(if std::path::Path::new(&p).exists() { &p } else { "ShareX.exe" }, order)
}

fn run_tile(t: &Tile) -> bool {
    match (t.kind.as_str(), t.val.as_str()) {
        ("app" | "url", v) => open(v.trim_matches('"')),
        ("keys", v) => keys(v),
        ("sys", "shot") => keys("Win+Shift+KeyS"),
        ("sys", "desktop") => keys("Win+KeyD"),
        ("sys", "clip") => keys("Alt+F10"),
        ("sys", "taskmgr") => keys("Ctrl+Shift+Escape"),
        ("sys", "sx_screen") => sharex("-ActiveMonitor"),
        ("sys", "sx_zone") => sharex("-RectangleRegion"),
        ("sys", "sx_window") => sharex("-ActiveWindow"),
        ("sys", "sx_video") => sharex("-ScreenRecorder"),
        ("sys", "lock") => unsafe { LockWorkStation().is_ok() },
        _ => false,
    }
}

const RUN: windows::core::PCWSTR = windows::core::w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const VAL: windows::core::PCWSTR = windows::core::w!("Kestrel");
pub fn boot_get() -> bool { unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, VAL, RRF_RT_REG_SZ, None, None, None).is_ok() } }
pub fn boot_set(on: bool) {
    unsafe {
        let r = if on {
            let p = HSTRING::from(format!("\"{}\"", std::env::current_exe().unwrap_or_default().display()));
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN, VAL, REG_SZ.0, Some(p.as_ptr() as _), (p.len() as u32 + 1) * 2)
        } else { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, VAL) };
        if r.is_err() { log(&format!("Démarrage avec Windows : {r:?}")); }
    }
}

pub fn run(rx: Receiver<Cmd>, emit: Emit) {
    unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE); }
    let mut list = None;
    for c in rx {
        let c = match c {
            Cmd::Shot(t, back) => {
                // Windows place la souris sous le doigt juste après l'appui : attendre, puis la ramener
                std::thread::sleep(std::time::Duration::from_millis(150));
                if let Some(q) = back { let _ = unsafe { SetCursorPos(q.x, q.y) }; }
                Cmd::Run(t)
            }
            c => c,
        };
        match c {
            Cmd::Shot(..) => {}
            Cmd::Icon(id, path) => match unsafe { icon(&path) } { Ok(src) => emit.send("icon", json!({"id": id, "src": src})), Err(e) => log(&format!("Icône absente ({path}) : {e}")) },
            Cmd::Apps => {
                if list.is_none() { list = unsafe { apps() }.map_err(|e| log(&format!("Liste des applis : {e}"))).ok(); }
                emit.send("apps", json!(list.iter().flatten().map(|(i, n)| json!({"id": i, "name": n})).collect::<Vec<_>>()));
            }
            Cmd::Run(t) => if !run_tile(&t) { log(&format!("Tuile « {} » : échec ({})", t.name, t.val)); emit.toast(&format!("« {} » n’a pas pu être lancé", t.name)); },
        }
    }
}

