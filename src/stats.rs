//! Capteurs toutes les 2 secondes : charge et températures du processeur et de la carte graphique, ventilateurs, mémoire.
//! Processeur et ventilateurs : pilote ASUS (ATKACPI), en lecture seule. Carte graphique : NVML (pilote NVIDIA).
//! Watts et fréquence du processeur : compteurs de Windows (PDH). Température du SSD : donnée par le disque lui-même.
//! Batterie de la souris ROG : dernière valeur écrite par Armoury Crate dans son journal, lue sans rien demander à la souris.
//! Réseau : débit reçu par les cartes réelles ; ping vers 1.1.1.1, seulement quand la page des graphiques est à l'écran.
use crate::{cfg::log, Emit};
use nvml_wrapper::{bitmasks::device::ThrottleReasons, enum_wrappers::device::{Clock, TemperatureSensor}, Nvml};
use serde_json::json;
use std::{sync::{atomic::{AtomicBool, Ordering}, mpsc::{Receiver, RecvTimeoutError}}, time::{Duration, Instant}};
use windows::{core::{w, PCWSTR}, Win32::{
    Foundation::{CloseHandle, FILETIME, GENERIC_READ, GENERIC_WRITE, HANDLE},
    NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, IcmpCreateFile, IcmpSendEcho, ICMP_ECHO_REPLY, MIB_IF_TABLE2},
    Storage::FileSystem::{CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
    System::{IO::DeviceIoControl, Ioctl::IOCTL_STORAGE_QUERY_PROPERTY, Performance::{PdhAddEnglishCounterW, PdhCollectQueryData, PdhGetFormattedCounterValue, PdhOpenQueryW, PDH_FMT, PDH_FMT_COUNTERVALUE, PDH_HCOUNTER, PDH_HQUERY}, SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX}, Threading::GetSystemTimes},
}};

const CPU_TEMP: u32 = 0x0012_0094;
const CPU_FAN: u32 = 0x0011_0013;
const GPU_FAN: u32 = 0x0011_0014;

struct Asus(HANDLE);
impl Asus {
    fn open() -> Option<Asus> {
        unsafe { CreateFileW(w!(r"\\.\ATKACPI"), (GENERIC_READ | GENERIC_WRITE).0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, None) }
            .map(Asus).map_err(|e| log(&format!("Capteurs ASUS indisponibles : {e}"))).ok()
    }
    /// Méthode « DSTS » : lecture d'un état
    fn get(&self, id: u32) -> Option<u32> {
        let mut i = [0u8; 16];
        for (k, v) in [0x5354_5344, 8, id, 0].iter().enumerate() { i[k * 4..k * 4 + 4].copy_from_slice(&v.to_le_bytes()); }
        let (mut o, mut n) = ([0u8; 16], 0u32);
        unsafe { DeviceIoControl(self.0, 0x0022_240C, Some(i.as_ptr() as _), 16, Some(o.as_mut_ptr() as _), 16, Some(&mut n), None).ok()?; }
        let v = u32::from_le_bytes(o[..4].try_into().ok()?);
        // Bit 16 levé = capteur présent
        (v & 0x1_0000 != 0).then_some(v & 0xFFFF)
    }
    fn fan(&self, id: u32) -> Option<u32> { self.get(id).filter(|v| *v <= 120).map(|v| v * 100) }
}

/// Compteurs de Windows : watts du processeur (RAPL, en mW), puis part et valeur de la fréquence de base
struct Pdh(PDH_HQUERY, [PDH_HCOUNTER; 3]);
impl Pdh {
    fn open() -> Option<Pdh> {
        let (mut q, mut c) = (PDH_HQUERY::default(), [PDH_HCOUNTER::default(); 3]);
        unsafe {
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut q) != 0 { return None; }
            for (c, p) in c.iter_mut().zip([w!(r"\Energy Meter(RAPL_Package0_PKG)\Power"), w!(r"\Processor Information(_Total)\% Processor Performance"), w!(r"\Processor Information(_Total)\Processor Frequency")]) {
                let e = PdhAddEnglishCounterW(q, p, 0, c);
                if e != 0 { log(&format!("Compteur du processeur indisponible : {e:#x}")); }
            }
            PdhCollectQueryData(q);
        }
        Some(Pdh(q, c))
    }
    /// Watts et MHz moyens depuis l'appel précédent
    fn read(&self) -> (Option<u32>, Option<u32>) {
        unsafe { PdhCollectQueryData(self.0); }
        let g = |c: PDH_HCOUNTER| {
            let mut v = PDH_FMT_COUNTERVALUE::default();
            // 0x8200 : nombre à virgule, sans plafond à 100 %
            (unsafe { PdhGetFormattedCounterValue(c, PDH_FMT(0x8200), None, &mut v) } == 0 && v.CStatus <= 1).then(|| unsafe { v.Anonymous.doubleValue })
        };
        let [w, perf, base] = self.1.map(g);
        (w.filter(|w| *w > 0.0).map(|w| (w / 1000.0).round() as u32), perf.zip(base).map(|(p, b)| (p * b / 100.0).round() as u32).filter(|m| *m > 0))
    }
}

/// Température du SSD (premier disque), sans droits admin
fn ssd_temp() -> Option<i16> {
    let q = [52u32, 0, 0]; // StorageDeviceTemperatureProperty
    let (mut o, mut n) = ([0u8; 512], 0u32);
    unsafe {
        let h = CreateFileW(w!(r"\\.\PhysicalDrive0"), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, None).ok()?;
        let r = DeviceIoControl(h, IOCTL_STORAGE_QUERY_PROPERTY, Some(q.as_ptr() as _), 12, Some(o.as_mut_ptr() as _), 512, Some(&mut n), None);
        let _ = CloseHandle(h);
        r.ok()?;
    }
    // Nombre de sondes à l'octet 12, première température à l'octet 26
    (n >= 28 && u16::from_le_bytes([o[12], o[13]]) > 0).then(|| i16::from_le_bytes([o[26], o[27]])).filter(|t| (1..=120).contains(t))
}

const MOUSE_LOGS: &str = r"C:\ProgramData\ASUS\ARMOURY CRATE Diagnosis\MouseSDK";

/// Dernier `<power>` du texte (0 à 100 ; -1 = souris éteinte, ignoré) et l'horodatage de la ligne de journal qui le précède
fn last_power(log: &str) -> Option<(u8, &str)> {
    let mut at = "";
    let mut hit = None;
    for l in log.lines() {
        if l.len() >= 19 && l.as_bytes()[4] == b'-' && l.as_bytes()[13] == b':' && l.is_char_boundary(16) { at = &l[..16]; }
        if let Some(p) = l.trim().strip_prefix("<power>").and_then(|r| r.strip_suffix("</power>")).and_then(|n| n.parse::<u8>().ok()).filter(|p| *p <= 100) { hit = Some((p, at)); }
    }
    hit
}

/// Batterie de la souris d'après les trois journaux les plus récents d'Armoury Crate : pourcentage et « AAAA-MM-JJ HH:MM »
fn mouse_battery() -> Option<serde_json::Value> {
    let mut f: Vec<_> = std::fs::read_dir(MOUSE_LOGS).ok()?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "log")).collect();
    f.sort();
    f.iter().rev().take(3).find_map(|p| { let b = std::fs::read(p).ok()?; let s = String::from_utf8_lossy(&b); last_power(&s).map(|(p, at)| json!({"pct": p, "at": at})) })
}

/// Levé par la page tant que les graphiques sont à l'écran
pub static PING: AtomicBool = AtomicBool::new(false);

/// Octets reçus depuis le démarrage par les cartes réseau réelles en service
fn received() -> Option<u64> {
    let mut t: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    unsafe {
        if GetIfTable2(&mut t).is_err() || t.is_null() { return None; }
        let rows = std::slice::from_raw_parts((*t).Table.as_ptr(), (*t).NumEntries as usize);
        // Bit 0 : carte matérielle (les filtres et cartes virtuelles recomptent le même trafic) ; état 1 : en service
        let n = rows.iter().filter(|r| r.InterfaceAndOperStatusFlags._bitfield & 1 != 0 && r.OperStatus.0 == 1).map(|r| r.InOctets).sum();
        FreeMibTable(t as _);
        Some(n)
    }
}

/// Aller-retour jusqu'à 1.1.1.1 en millisecondes ; rien si pas de réponse en 800 ms
fn ping(h: HANDLE) -> Option<u32> {
    let (data, mut out) = ([0u8; 8], [0u8; 64]);
    let n = unsafe { IcmpSendEcho(h, u32::from_ne_bytes([1, 1, 1, 1]), data.as_ptr() as _, 8, None, out.as_mut_ptr() as _, 64, 800) };
    let r = unsafe { std::ptr::read_unaligned(out.as_ptr() as *const ICMP_ECHO_REPLY) };
    (n > 0 && r.Status == 0).then_some(r.RoundTripTime.max(1))
}

pub fn run(rx: Receiver<()>, emit: Emit) {
    let nv = Nvml::init().map_err(|e| log(&format!("Carte graphique : {e}"))).ok();
    let asus = Asus::open();
    let pdh = Pdh::open();
    let (mut ssd, mut bat, mut turn) = (None, None, 0u32);
    let u = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
    let mut old = (0u64, 0u64);
    let mut told = false;
    let icmp = unsafe { IcmpCreateFile() }.ok();
    let mut seen: Option<(u64, Instant)> = None;
    loop {
        let start = Instant::now();
        let (mut i, mut k, mut us) = Default::default();
        let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        unsafe { let _ = GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut us)); let _ = GlobalMemoryStatusEx(&mut m); }
        let (idle, all) = (u(i), u(k) + u(us)); // le temps noyau contient déjà le temps inactif
        let (di, da) = (idle.saturating_sub(old.0), all.saturating_sub(old.1).max(1));
        let load = (old.1 > 0).then(|| 100 - (di * 100 / da).min(100));
        old = (idle, all);
        let a = |f: &dyn Fn(&Asus) -> Option<u32>| asus.as_ref().and_then(f);
        let (watt, mhz) = pdh.as_ref().map_or((None, None), Pdh::read);
        if turn % 5 == 0 { ssd = ssd_temp(); } // toutes les 10 secondes
        if turn % 150 == 0 { bat = mouse_battery(); } // toutes les 5 minutes
        turn = turn.wrapping_add(1);
        let cpu = json!({"load": load, "watt": watt, "mhz": mhz, "temp": a(&|x| x.get(CPU_TEMP).filter(|t| (1..=115).contains(t))), "fan": a(&|x| x.fan(CPU_FAN))});
        let gpu = nv.as_ref().and_then(|n| n.device_by_index(0).ok()).map(|d| {
            let mem = d.memory_info().ok();
            let brake = d.current_throttle_reasons().ok().and_then(|r| {
                if r.intersects(ThrottleReasons::SW_THERMAL_SLOWDOWN | ThrottleReasons::HW_THERMAL_SLOWDOWN) { Some("chaleur") }
                else if r.intersects(ThrottleReasons::SW_POWER_CAP | ThrottleReasons::HW_POWER_BRAKE_SLOWDOWN) { Some("puissance") } else { None }
            });
            json!({"mhz": d.clock_info(Clock::Graphics).ok(), "brake": brake, "load": d.utilization_rates().ok().map(|r| r.gpu), "temp": d.temperature(TemperatureSensor::Gpu).ok(), "fan": a(&|x| x.fan(GPU_FAN)),
                "watt": d.power_usage().ok().map(|p| (p + 500) / 1000), "limit": d.enforced_power_limit().ok().map(|p| (p + 500) / 1000), "used": mem.as_ref().map(|m| m.used), "total": mem.as_ref().map(|m| m.total)})
        });
        let now = received().map(|b| (b, Instant::now()));
        // Mégabits par seconde depuis le relevé précédent, au dixième
        let down = now.zip(seen).map(|((b, t), (b0, t0))| (b.saturating_sub(b0) as f64 * 8e-5 / t.duration_since(t0).as_secs_f64().max(0.1)).round() / 10.0);
        seen = now;
        let png = if PING.load(Ordering::Relaxed) { icmp.and_then(ping) } else { None };
        let v = json!({"bat": bat, "net": {"down": down, "ping": png}, "cpu": cpu, "gpu": gpu, "ssd": ssd, "ram": {"load": m.dwMemoryLoad, "used": m.ullTotalPhys - m.ullAvailPhys, "total": m.ullTotalPhys}});
        if !told { told = true; log(&format!("Capteurs, premier relevé : {v}")); }
        emit.send("stats", v);
        if rx.recv_timeout(Duration::from_secs(2).saturating_sub(start.elapsed())) != Err(RecvTimeoutError::Timeout) { return; }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn batterie() {
        let log = "2026-12-26 01:34:47,963 [x]-enter\n                <power>87</power>\n2026-12-26 02:00:00,000 [x]-y\n  <power>-1</power>\n";
        assert_eq!(super::last_power(log), Some((87, "2026-12-26 01:34")));
        assert_eq!(super::last_power("rien"), None);
        println!("souris : {:?}", super::mouse_battery());
    }
    /// Sur le vrai PC, en ligne : le compteur d'octets avance et 1.1.1.1 répond
    #[test]
    fn reseau() {
        let a = super::received().unwrap();
        let p = super::ping(unsafe { super::IcmpCreateFile() }.unwrap());
        println!("{a} octets reçus, ping {p:?} ms");
        assert!(a > 0 && (1..800).contains(&p.unwrap()) && super::received().unwrap() >= a);
    }
    /// Sur le vrai PC : les relevés existent et restent plausibles
    #[test]
    fn capteurs() {
        let p = super::Pdh::open().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(2));
        let (w, m) = p.read();
        println!("{w:?} W, {m:?} MHz, SSD {:?}", super::ssd_temp());
        assert!((1..300).contains(&w.unwrap()) && (300..7000).contains(&m.unwrap()) && super::ssd_temp().is_some());
    }
}
