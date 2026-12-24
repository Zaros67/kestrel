#![windows_subsystem = "windows"]
//! Kestrel : panneau tactile pour le ROG Strix XG129C.
//! La fenêtre ne prend jamais le clavier (sauf dans les réglages) : le jeu garde la main.
mod audio;
mod cfg;
mod discord;
mod encore;
mod home;
mod media;
mod rgb;
mod shell;
mod stats;
mod tap;

use cfg::{log, Cfg, Tile};
use serde_json::{json, Value};
use std::{borrow::Cow, collections::BTreeMap, sync::{mpsc::{channel, Sender}, Arc}, time::{Duration, Instant}};
use tao::{
    dpi::{PhysicalPosition, PhysicalSize},
    event::{Event, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoop, EventLoopBuilder, EventLoopProxy},
    monitor::MonitorHandle,
    platform::windows::{WindowBuilderExtWindows, WindowExtWindows},
    window::{Window, WindowBuilder},
};
use tray_icon::{menu::{Menu, MenuEvent, MenuItem}, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use windows::Win32::{Foundation::{POINT, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND}, System::{Power::{PowerSettingRegisterNotification, DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, POWERBROADCAST_SETTING}, SystemServices::GUID_CONSOLE_DISPLAY_STATE, Threading::CreateMutexW}, UI::WindowsAndMessaging::{DEVICE_NOTIFY_CALLBACK, SetWindowPos, HWND_BOTTOM, HWND_NOTOPMOST, HWND_TOP, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, GetCursorPos, GetForegroundWindow, IsWindow, SetForegroundWindow}};
use wry::{http::Response, WebContext, WebViewBuilder};

pub enum Ev { Out(String, Value), In(String), Show, Quit, Lit(bool) }

#[derive(Clone)]
pub struct Emit(EventLoopProxy<Ev>);
impl Emit {
    pub fn send(&self, t: &str, v: Value) { let _ = self.0.send_event(Ev::Out(t.into(), v)); }
    pub fn toast(&self, m: &str) { self.send("toast", json!({"msg": m, "bad": true})); }
}

macro_rules! assets { ($($n:literal => $t:literal),* $(,)?) => { fn asset(p: &str) -> Option<(&'static [u8], &'static str)> { match p { $($n => Some((include_bytes!(concat!("../ui/", $n)), $t)),)* _ => None } } } }
assets! {
    "index.html" => "text/html; charset=utf-8", "app.css" => "text/css; charset=utf-8", "app.js" => "text/javascript; charset=utf-8",
    "fonts/inter-latin-400-normal.woff2" => "font/woff2", "fonts/inter-latin-500-normal.woff2" => "font/woff2",
    "fonts/tektur-latin-500-normal.woff2" => "font/woff2", "fonts/tektur-latin-600-normal.woff2" => "font/woff2",
    "fonts/jetbrains-mono-latin-400-normal.woff2" => "font/woff2", "fonts/jetbrains-mono-latin-500-normal.woff2" => "font/woff2",
}

fn mon_name(m: &MonitorHandle) -> String { m.name().unwrap_or_default() }

/// L'écran choisi, sinon le XG129C (1920×720), sinon le plus large en proportion
fn target(w: &Window, c: &Cfg) -> Option<MonitorHandle> {
    let all: Vec<_> = w.available_monitors().collect();
    let ratio = |m: &MonitorHandle| { let s = m.size(); s.width as f64 / s.height.max(1) as f64 };
    all.iter().find(|m| !c.screen.is_empty() && mon_name(m) == c.screen)
        .or_else(|| all.iter().find(|m| m.size() == PhysicalSize::new(1920, 720)))
        .or_else(|| all.iter().find(|m| ratio(m) > 2.5)).cloned()
}

fn place(w: &Window, c: &Cfg) {
    let (p, s) = match target(w, c) {
        Some(m) => (m.position(), m.size()),
        // XG129C débranché : petite fenêtre centrée sur l'écran principal
        None => { let Some(m) = w.primary_monitor() else { return }; let (mp, ms) = (m.position(), m.size()); let s = PhysicalSize::new(ms.width * 2 / 3, ms.width / 4); (PhysicalPosition::new(mp.x + (ms.width - s.width) as i32 / 2, mp.y + (ms.height.saturating_sub(s.height)) as i32 / 2), s) }
    };
    if w.outer_position().ok() != Some(p) { w.set_outer_position(p); }
    if w.inner_size() != s { w.set_inner_size(s); }
}

/// Windows 11 ajoute un liseré clair et des coins ronds à toute fenêtre : on les retire
fn flat(h: HWND) {
    use windows::Win32::Graphics::Dwm::*;
    let (corner, border) = (DWMWCP_DONOTROUND, DWMWA_COLOR_NONE);
    unsafe {
        let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &corner as *const _ as _, 4);
        let _ = DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR, &border as *const _ as _, 4);
    }
}

/// Devant tout, ou derrière les autres fenêtres comme un fond d'écran ; « show » le ramène devant sans l'y fixer
fn layer(h: HWND, top: bool, show: bool) {
    let f = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    unsafe {
        if top { let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, f); return; }
        let _ = SetWindowPos(h, Some(HWND_NOTOPMOST), 0, 0, 0, 0, f);
        let _ = SetWindowPos(h, Some(if show { HWND_TOP } else { HWND_BOTTOM }), 0, 0, 0, 0, f);
    }
}

fn cfg_json(w: &Window, c: &Cfg) -> Value {
    let cur = target(w, c).map(|m| mon_name(&m));
    let screens: Vec<Value> = w.available_monitors().enumerate().map(|(i, m)| { let s = m.size(); json!({"id": mon_name(&m), "label": format!("Écran {} · {} × {}{}", i + 1, s.width, s.height, if s == PhysicalSize::new(1920, 720) { " · XG129C" } else { "" }), "on": Some(mon_name(&m)) == cur}) }).collect();
    let mut v = serde_json::to_value(c).unwrap_or_default();
    v["screens"] = json!(screens);
    v["boot"] = json!(shell::boot_get());
    v
}

/// Fenêtre cachée ou écrans éteints : WebView2 ne le devine pas, il faut lui dire de ne plus rien dessiner
fn render(v: &wry::WebView, au: &Sender<audio::Cmd>, on: bool, meters: bool) { let _ = v.set_visible(on); let _ = au.send(audio::Cmd::Meters(on && meters)); }

/// Appelé par Windows quand les écrans s'éteignent (0), s'allument (1) ou baissent (2)
unsafe extern "system" fn lit(ctx: *const std::ffi::c_void, _: u32, set: *const std::ffi::c_void) -> u32 {
    let _ = (*(ctx as *const EventLoopProxy<Ev>)).send_event(Ev::Lit((*(set as *const POWERBROADCAST_SETTING)).Data[0] != 0));
    0
}

/// Couleur « #RRGGBB »
fn is_hex(s: &str) -> bool { s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit()) }

/// La souris est-elle sur l'écran occupé par Kestrel ?
fn inside(w: &Window, q: POINT) -> bool {
    let (Ok(p), s) = (w.outer_position(), w.outer_size()) else { return false };
    (p.x..p.x + s.width as i32).contains(&q.x) && (p.y..p.y + s.height as i32).contains(&q.y)
}

fn icons(c: &Cfg, tx: &Sender<shell::Cmd>) { for t in c.tiles.iter().filter(|t| t.kind == "app") { let _ = tx.send(shell::Cmd::Icon(format!("tile:{}", t.val), t.val.clone())); } }

fn main() {
    std::panic::set_hook(Box::new(|i| log(&format!("PLANTAGE : {i}"))));
    unsafe {
        let m = CreateMutexW(None, false, windows::core::w!("Local\\KestrelPanneau"));
        if m.is_err() || GetLastError() == ERROR_ALREADY_EXISTS { return; }
    }
    log(concat!("Kestrel ", env!("CARGO_PKG_VERSION"), " démarre"));
    let mut c = cfg::load();
    let el: EventLoop<Ev> = EventLoopBuilder::with_user_event().build();
    let emit = Emit(el.create_proxy());
    let win = WindowBuilder::new().with_title("Kestrel").with_decorations(false).with_resizable(false).with_always_on_top(c.top).with_focusable(false).with_focused(false).with_skip_taskbar(true).with_visible(false).with_undecorated_shadow(false)
        .with_background_color((5, 5, 5, 255)).build(&el).expect("fenêtre");
    flat(HWND(win.hwnd() as _));
    place(&win, &c);

    // La page est embarquée dans l'exe ; toute autre adresse est refusée
    let mut ctx = WebContext::new(Some(cfg::dir().join("donnees")));
    let p = el.create_proxy();
    let view = WebViewBuilder::new_with_web_context(&mut ctx)
        .with_background_color((5, 5, 5, 255)).with_focused(false).with_devtools(false).with_hotkeys_zoom(false)
        .with_custom_protocol("kestrel".into(), |_, r| match asset(r.uri().path().trim_start_matches('/')) {
            Some((b, t)) => Response::builder().header("Content-Type", t).body(Cow::Borrowed(b)).unwrap(),
            None => Response::builder().status(404).body(Cow::Borrowed(&b""[..])).unwrap(),
        })
        .with_navigation_handler(|u| u.starts_with("kestrel://localhost/") || u.starts_with("http://kestrel.localhost/"))
        .with_ipc_handler(move |r| { let _ = p.send_event(Ev::In(r.into_body())); })
        .with_url("kestrel://localhost/index.html").build(&win);
    let view = match view { Ok(v) => v, Err(e) => { log(&format!("WebView2 : {e}")); return; } };
    win.set_visible(true);
    layer(HWND(win.hwnd() as _), c.top, false);

    let (sh, rx) = channel();
    { let e = emit.clone(); std::thread::spawn(move || shell::run(rx, e)); }
    let (au, rx) = channel();
    { let (e, s, m) = (emit.clone(), sh.clone(), c.meters); std::thread::spawn(move || audio::run(rx, s, m, e)); }
    let (me, rx) = channel();
    { let e = emit.clone(); std::thread::spawn(move || media::run(rx, e)); }
    let (et, rx) = channel();
    { let e = emit.clone(); std::thread::spawn(move || encore::run(rx, move |v| e.send("et", v), log)); }
    let (ho, rx) = channel();
    {
        let (e, hc) = (emit.clone(), c.home.clone());
        let h = home::Host { emit: Box::new(move |v| e.send("home", v)), log, token_get: cfg::vault::home_get, token_set: cfg::vault::home_set };
        std::thread::spawn(move || home::run(rx, hc, h));
    }
    let (led, rx) = channel();
    { let e = emit.clone(); std::thread::spawn(move || rgb::run(rx, move |c| e.send("pc", json!(c.iter().map(|c| format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])).collect::<Vec<_>>())), log)); }
    if c.rgb { let _ = led.send(true); }
    let (st, rx) = channel();
    { let e = emit.clone(); // Le mode retenu ne vaut que si le PC n'a pas redémarré : au démarrage, Armoury Crate remet le sien
      let known = c.mode.filter(|_| c.mode_boot.abs_diff(cfg::boot_time()) < 120);
      std::thread::spawn(move || stats::run(rx, known, e)); }
    let (dc, rx) = channel();
    {
        let (e, id) = (emit.clone(), c.discord_id.clone());
        let h = discord::Host { emit: Box::new(move |t, v| e.send(t, v)), log, token_get: cfg::vault::get, token_set: cfg::vault::set, token_url: "https://discord.com/api/oauth2/token".into() };
        std::thread::spawn(move || discord::run(rx, id, h));
    }
    icons(&c, &sh);

    // Zone de notification
    let menu = Menu::new();
    let (m_show, m_quit) = (MenuItem::new("Afficher Kestrel", true, None), MenuItem::new("Quitter", true, None));
    let _ = menu.append_items(&[&m_show, &m_quit]);
    let ico = image::load_from_memory(include_bytes!("../assets/tray.png")).expect("icône").to_rgba8();
    let (iw, ih) = ico.dimensions();
    let tray = TrayIconBuilder::new().with_tooltip("Kestrel").with_menu(Box::new(menu)).with_menu_on_left_click(false).with_icon(tray_icon::Icon::from_rgba(ico.into_raw(), iw, ih).expect("icône")).build();
    if let Err(e) = &tray { log(&format!("Zone de notification : {e}")); }
    let (p, quit) = (el.create_proxy(), m_quit.id().clone());
    MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| { let _ = p.send_event(if e.id == quit { Ev::Quit } else { Ev::Show }); })));
    let p = el.create_proxy();
    TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e { let _ = p.send_event(Ev::Show); }));

    // Gardés jusqu'à la fin du programme : Windows s'en sert à chaque changement
    let sub = Box::leak(Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS { Callback: Some(lit), Context: Box::into_raw(Box::new(el.create_proxy())) as _ }));
    let mut reg = std::ptr::null_mut();
    let e = unsafe { PowerSettingRegisterNotification(&GUID_CONSOLE_DISPLAY_STATE, DEVICE_NOTIFY_CALLBACK, HANDLE(sub as *mut _ as _), &mut reg) };
    if e.is_err() { log(&format!("Extinction des écrans non suivie : {e:?}")); }
    let mut awake = true;

    let me_hwnd = HWND(win.hwnd() as _);
    let (mut ready, mut typing, mut front, mut check) = (false, false, HWND::default(), Instant::now());
    let mut mouse = None; // dernière position de la souris hors de Kestrel
    let mut cache: BTreeMap<String, Value> = BTreeMap::new();
    let run_js = move |v: &wry::WebView, t: &str, d: &Value| { let _ = v.evaluate_script(&format!("K({},{d})", json!(t))); };

    el.run(move |ev, _, flow| {
        let _keep = (&tray, &ctx);
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(200));
        match ev {
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                let f = unsafe { GetForegroundWindow() };
                if !f.is_invalid() && f != me_hwnd { front = f; }
                let mut q = Default::default();
                if unsafe { GetCursorPos(&mut q) }.is_ok() && !inside(&win, q) { mouse = Some(q); }
                // Écran branché, débranché ou réglé autrement : on se replace
                if check.elapsed() > Duration::from_secs(3) { check = Instant::now(); if win.is_visible() { place(&win, &c); } }
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => { win.set_visible(false); render(&view, &au, false, c.meters); }
            Event::UserEvent(Ev::Lit(b)) => if b != awake { awake = b; render(&view, &au, b && win.is_visible(), c.meters); },
            Event::UserEvent(Ev::Show) => { win.set_visible(true); render(&view, &au, awake, c.meters); place(&win, &c); layer(me_hwnd, c.top, true); }
            Event::UserEvent(Ev::Quit) => { log("Kestrel s’arrête"); *flow = ControlFlow::Exit; }
            Event::UserEvent(Ev::Out(t, d)) => {
                if t == "stats" { if let Some(m) = d["mode"].as_u64().map(|m| m as u32) { if c.mode != Some(m) || c.mode_boot.abs_diff(cfg::boot_time()) >= 120 { c.mode = Some(m); c.mode_boot = cfg::boot_time(); cfg::save(&c); } } }
                if ready { run_js(&view, &t, &d); }
                match t.as_str() { "home" if d["st"] == "toast" => {} "home" | "audio" | "media" | "discord" | "stats" | "pc" | "et" => { cache.insert(t, d); } "icon" => { cache.insert(format!("icon {}", d["id"]), d); } _ => {} }
            }
            Event::UserEvent(Ev::In(s)) => {
                let m: Value = serde_json::from_str(&s).unwrap_or_default();
                let (v, id) = (&m["v"], m["id"].as_str().unwrap_or_default().to_string());
                let (n, b, s) = (v.as_f64().unwrap_or(0.), v.as_bool().unwrap_or(false), v.as_str().unwrap_or_default().to_string());
                let refresh = |c: &Cfg| run_js(&view, "cfg", &cfg_json(&win, c));
                match m["t"].as_str().unwrap_or_default() {
                    "ready" => { ready = true; refresh(&c); for (k, d) in &cache { run_js(&view, k.split(' ').next().unwrap_or(k), d); } }
                    "touch" => if !typing && unsafe { GetForegroundWindow() } == me_hwnd && unsafe { IsWindow(Some(front)) }.as_bool() { let _ = unsafe { SetForegroundWindow(front) }; },
                    "focus" => { if typing != b { typing = b; win.set_focusable(b); if b { win.set_focus(); let _ = view.focus(); } else if unsafe { IsWindow(Some(front)) }.as_bool() { let _ = unsafe { SetForegroundWindow(front) }; } if !b && !c.top { layer(me_hwnd, false, false); } } if b { refresh(&c); } }
                    "mode" => { let _ = st.send(n as u32); }
                    "hidden" => { if let Ok(h) = serde_json::from_value(v.clone()) { c.hidden = h; cfg::save(&c); } }
                    "accent" => if is_hex(&s) { c.accent = s; cfg::save(&c); },
                    "et" => { let _ = et.send(v.clone()); }
                    "home" => { let _ = ho.send(home::Cmd::Do(v.clone())); }
                    "home_link" => { let (u, t) = (m["url"].as_str().unwrap_or_default().trim().to_string(), m["token"].as_str().unwrap_or_default().trim().to_string()); if !u.is_empty() && !t.is_empty() { c.home.url = u.clone(); cfg::save(&c); let _ = ho.send(home::Cmd::Link(u, t)); } }
                    "home_profile" => { let u = c.home.url.trim_end_matches('/'); if u.starts_with("http") { shell::open_url(&format!("{u}/profile/security")); } }
                    "sleep" => { c.sleep = (n as u32).min(60); cfg::save(&c); }
                    "colors" => if let Ok(l) = serde_json::from_value::<Vec<String>>(v.clone()) { c.colors = l.into_iter().filter(|x| is_hex(x)).take(6).collect(); cfg::save(&c); },
                    "vol" => { let _ = au.send(audio::Cmd::Vol(id, n as f32)); }
                    "mute" => { let _ = au.send(audio::Cmd::Mute(id, b)); }
                    "out" => { let _ = au.send(audio::Cmd::Out(id)); }
                    "media" => { let _ = me.send(s); }
                    "dc_mute" => { let _ = dc.send(discord::Cmd::Mute(b)); }
                    "dc_deaf" => { let _ = dc.send(discord::Cmd::Deaf(b)); }
                    "dc_in" => { let _ = dc.send(discord::Cmd::In(n)); }
                    "dc_out" => { let _ = dc.send(discord::Cmd::Out(n)); }
                    "dc_user" => { let _ = dc.send(discord::Cmd::User(id, n)); }
                    "dc_umute" => { let _ = dc.send(discord::Cmd::UserMute(id, b)); }
                    "dc_leave" => { let _ = dc.send(discord::Cmd::Leave); }
                    "dc_link" => { c.discord_id = id.clone(); cfg::save(&c); let _ = dc.send(discord::Cmd::Link(id)); }
                    "devportal" => shell::open_url("https://discord.com/developers/applications"),
                    "apps" => { let _ = sh.send(shell::Cmd::Apps); }
                    "run" => if let Some(t) = m["i"].as_u64().and_then(|i| c.tiles.get(i as usize)) {
                        match (t.kind.as_str(), t.val.as_str()) {
                            // Toucher le panneau y amène la souris, et ShareX capture l'écran où elle se trouve : on la remet où elle était
                            ("sys", x) if x.starts_with("sx_") => {
                                let back = mouse.or_else(|| win.primary_monitor().map(|m| POINT { x: m.position().x + m.size().width as i32 / 2, y: m.position().y + m.size().height as i32 / 2 }));
                                let _ = sh.send(shell::Cmd::Shot(t.clone(), back));
                            }
                            ("sys", "mic") => { let _ = au.send(audio::Cmd::ToggleMic); } ("sys", "nextout") => { let _ = au.send(audio::Cmd::NextOut); } _ => { let _ = sh.send(shell::Cmd::Run(t.clone())); } }
                    },
                    "tiles" => if let Ok(t) = serde_json::from_value::<Vec<Tile>>(v.clone()) { c.tiles = t; cfg::save(&c); icons(&c, &sh); },
                    "opt" => { match m["k"].as_str() { Some("top") => { c.top = b; layer(me_hwnd, b, false); } Some("meters") => { c.meters = b; let _ = au.send(audio::Cmd::Meters(b)); } Some("rgb") => { c.rgb = b; let _ = led.send(b); } Some("color_icons") => c.color_icons = b, Some("boot") => shell::boot_set(b), _ => {} } cfg::save(&c); refresh(&c); }
                    "screen" => { c.screen = s; cfg::save(&c); place(&win, &c); refresh(&c); }
                    "hide" => { win.set_visible(false); render(&view, &au, false, c.meters); }
                    "quit" => { log("Kestrel s’arrête"); *flow = ControlFlow::Exit; }
                    _ => {}
                }
            }
            _ => {}
        }
    });
}
