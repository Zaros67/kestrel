//! Réglages, journal et coffre du jeton Discord : tout vit à côté de l'exe.
use serde::{Deserialize, Serialize};
use std::{io::Write, path::PathBuf};

#[derive(Clone, Serialize, Deserialize)]
pub struct Tile {
    pub kind: String,
    pub name: String,
    pub val: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lab: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Cfg {
    pub tiles: Vec<Tile>,
    pub top: bool,
    pub meters: bool,
    pub discord_id: String,
    /// Nom Windows de l'écran ; vide = trouver le XG129C tout seul
    pub screen: String,
    /// Couleur d'accent « #RRGGBB »
    pub accent: String,
    /// Couleurs enregistrées
    pub colors: Vec<String>,
    pub color_icons: bool,
    /// Reprendre les couleurs RGB du PC (Armoury Crate)
    pub rgb: bool,
    /// Minutes sans appui avant la veille, 0 = jamais
    pub sleep: u32,
    pub home: crate::home::Cfg,
    /// Dernier mode ROG demandé, et l'heure de démarrage du PC à ce moment-là
    pub mode: Option<u32>,
    pub mode_boot: u64,
    /// Applis masquées dans le mixeur
    pub hidden: Vec<String>,
}

impl Default for Cfg {
    fn default() -> Self {
        let t = |k: &str, n: &str, v: &str| Tile { kind: k.into(), name: n.into(), val: v.into(), lab: None };
        Cfg {
            tiles: vec![
                t("sys", "Capture", "shot"), t("sys", "Bureau", "desktop"), t("sys", "Verrouiller", "lock"), t("sys", "Clip NVIDIA", "clip"),
                t("url", "Discord", "discord://-/"),
                t("url", "Steam", "steam://open/main"), t("sys", "Tâches", "taskmgr"),
            ],
            top: true, meters: true, discord_id: String::new(), screen: String::new(), accent: "#F7B145".into(), colors: vec![], color_icons: false, rgb: false, sleep: 3, home: Default::default(), mode: None, mode_boot: 0, hidden: vec![],
        }
    }
}

/// Heure de démarrage de Windows, en secondes
pub fn boot_time() -> u64 {
    let up = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() } / 1000;
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0).saturating_sub(up)
}

pub fn dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())).unwrap_or_default()
}

pub fn load() -> Cfg {
    let p = dir().join("config.json");
    match std::fs::read_to_string(&p) {
        Err(_) => Cfg::default(),
        Ok(s) => serde_json::from_str(&s).unwrap_or_else(|e| {
            // Fichier abîmé : on le garde de côté au lieu de l'écraser
            log(&format!("config.json illisible ({e}), copie dans config.abime.json"));
            let _ = std::fs::copy(&p, dir().join("config.abime.json"));
            Cfg::default()
        }),
    }
}

pub fn save(c: &Cfg) {
    let (p, tmp) = (dir().join("config.json"), dir().join("config.json.tmp"));
    let r = std::fs::write(&tmp, serde_json::to_string_pretty(c).unwrap_or_default()).and_then(|_| std::fs::rename(&tmp, &p));
    if let Err(e) = r { log(&format!("Réglages non enregistrés : {e}")); }
}

pub fn log(m: &str) {
    let p = dir().join("kestrel.log");
    if std::fs::metadata(&p).map(|m| m.len() > 512 * 1024).unwrap_or(false) { let _ = std::fs::remove_file(&p); }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        let _ = writeln!(f, "{:04}-{:02}-{:02} {:02}:{:02}:{:02} {m}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond);
    }
}

/// Jetons chiffrés par Windows (DPAPI) : illisible hors de cette session Windows
pub mod vault {
    use windows::Win32::{Foundation::{HLOCAL, LocalFree}, Security::Cryptography::*};
    const DISCORD: &str = "discord.bin";
    const HOME: &str = "maison.bin";
    pub fn get() -> Option<String> { read(DISCORD) }
    pub fn set(s: Option<&str>) { write(DISCORD, s) }
    pub fn home_get() -> Option<String> { read(HOME) }
    pub fn home_set(s: Option<&str>) { write(HOME, s) }
    unsafe fn take(b: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        let v = std::slice::from_raw_parts(b.pbData, b.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(b.pbData as _)));
        v
    }
    fn read(file: &str) -> Option<String> {
        let d = std::fs::read(super::dir().join(file)).ok()?;
        let i = CRYPT_INTEGER_BLOB { cbData: d.len() as u32, pbData: d.as_ptr() as *mut u8 };
        let mut o = CRYPT_INTEGER_BLOB::default();
        unsafe { CryptUnprotectData(&i, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut o).ok()?; String::from_utf8(take(o)).ok() }
    }
    fn write(file: &str, s: Option<&str>) {
        let Some(s) = s else { let _ = std::fs::remove_file(super::dir().join(file)); return };
        let i = CRYPT_INTEGER_BLOB { cbData: s.len() as u32, pbData: s.as_ptr() as *mut u8 };
        let mut o = CRYPT_INTEGER_BLOB::default();
        unsafe {
            if CryptProtectData(&i, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut o).is_ok() { let _ = std::fs::write(super::dir().join(file), take(o)); }
        }
    }
}
