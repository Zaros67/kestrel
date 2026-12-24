//! Capteurs toutes les 2 secondes : charge et températures du processeur et de la carte graphique, ventilateurs, mémoire.
//! Mode ROG (silencieux, performances, turbo) : un seul nombre écrit dans le firmware, au même endroit qu'Armoury Crate.
//! Processeur et ventilateurs : pilote ASUS (ATKACPI), en lecture seule. Carte graphique : NVML (pilote NVIDIA).
//! Watts et fréquence du processeur : compteurs de Windows (PDH). Température du SSD : donnée par le disque lui-même.
use crate::{cfg::log, Emit};
use nvml_wrapper::{bitmasks::device::ThrottleReasons, enum_wrappers::device::{Clock, TemperatureSensor}, Nvml};
use serde_json::json;
use std::{sync::mpsc::{Receiver, RecvTimeoutError}, time::Duration};
use windows::{core::{w, PCWSTR}, Win32::{
    Foundation::{CloseHandle, FILETIME, GENERIC_READ, GENERIC_WRITE, HANDLE},
    Storage::FileSystem::{CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
    System::{IO::DeviceIoControl, Ioctl::IOCTL_STORAGE_QUERY_PROPERTY, Performance::{PdhAddEnglishCounterW, PdhCollectQueryData, PdhGetFormattedCounterValue, PdhOpenQueryW, PDH_FMT, PDH_FMT_COUNTERVALUE, PDH_HCOUNTER, PDH_HQUERY}, Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS}, SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX}, Threading::GetSystemTimes},
}};

const CPU_TEMP: u32 = 0x0012_0094;
const CPU_FAN: u32 = 0x0011_0013;
const GPU_FAN: u32 = 0x0011_0014;
const MODE: u32 = 0x0012_0075; // 0 performances, 1 turbo, 2 silencieux

struct Asus(HANDLE);
impl Asus {
    fn open() -> Option<Asus> {
        unsafe { CreateFileW(w!(r"\\.\ATKACPI"), (GENERIC_READ | GENERIC_WRITE).0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, None) }
            .map(Asus).map_err(|e| log(&format!("Capteurs ASUS indisponibles : {e}"))).ok()
    }
    fn call(&self, method: u32, id: u32, arg: u32) -> Option<u32> {
        let mut i = [0u8; 16];
        for (k, v) in [method, 8, id, arg].iter().enumerate() { i[k * 4..k * 4 + 4].copy_from_slice(&v.to_le_bytes()); }
        let (mut o, mut n) = ([0u8; 16], 0u32);
        unsafe { DeviceIoControl(self.0, 0x0022_240C, Some(i.as_ptr() as _), 16, Some(o.as_mut_ptr() as _), 16, Some(&mut n), None).ok()?; }
        Some(u32::from_le_bytes(o[..4].try_into().ok()?))
    }
    /// Méthode « DSTS » : lecture d'un état
    fn get(&self, id: u32) -> Option<u32> {
        let v = self.call(0x5354_5344, id, 0)?;
        // Bit 16 levé = capteur présent
        (v & 0x1_0000 != 0).then_some(v & 0xFFFF)
    }
    /// Méthode « DEVS » : écriture. Réservée au mode, avec ses trois valeurs d'usine
    fn set_mode(&self, m: u32) -> bool { m <= 2 && self.call(0x5356_4544, MODE, m) == Some(1) }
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

pub fn run(rx: Receiver<u32>, known: Option<u32>, emit: Emit) {
    let nv = Nvml::init().map_err(|e| log(&format!("Carte graphique : {e}"))).ok();
    let asus = Asus::open();
    let pdh = Pdh::open();
    let (mut ssd, mut turn) = (None, 0u32);
    let u = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
    let mut old = (0u64, 0u64);
    let mut told = false;
    let mut watch: Option<(std::time::Instant, Vec<u64>)> = None;
    // Le firmware ne dit pas toujours le mode en cours : « sure » passe à vrai quand une relecture l'a prouvé
    let (mut asked, mut sure): (Option<u32>, Option<bool>) = (known, None);
    let mode_ok = asus.as_ref().is_some_and(|a| a.get(MODE).is_some());
    loop {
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
        let read = a(&|x| x.get(MODE)).filter(|m| *m <= 2);
        if sure.is_none() && read.is_some_and(|m| m > 0) { sure = Some(true); }
        let mode = if sure == Some(true) { read } else { asked };
        let v = json!({"mode": mode, "mode_ok": mode_ok, "cpu": cpu, "gpu": gpu, "ssd": ssd, "ram": {"load": m.dwMemoryLoad, "used": m.ullTotalPhys - m.ullAvailPhys, "total": m.ullTotalPhys}});
        if !told { told = true; log(&format!("Capteurs, premier relevé : {v}")); }
        // Preuve d'un changement de mode : relevés juste avant, puis après 5, 30, 60 et 120 secondes
        let brief = format!("CPU {}% {}° {} tr/min · GPU {}% {}° {} tr/min, {} W sur {} W max", v["cpu"]["load"], v["cpu"]["temp"], v["cpu"]["fan"], v["gpu"]["load"], v["gpu"]["temp"], v["gpu"]["fan"], v["gpu"]["watt"], v["gpu"]["limit"]);
        if let Some((t, left)) = &mut watch {
            if left.first().is_some_and(|s| t.elapsed().as_secs() >= *s) { log(&format!("  après {} s : {brief}", left.remove(0))); }
            if left.is_empty() { watch = None; }
        }
        emit.send("stats", v);
        let m = match rx.recv_timeout(Duration::from_secs(2)) { Ok(m) => m, Err(RecvTimeoutError::Timeout) => continue, Err(_) => return };
        let mut p = SYSTEM_POWER_STATUS::default();
        if m == 1 && unsafe { GetSystemPowerStatus(&mut p) }.is_ok() && p.ACLineStatus == 0 { emit.toast("Turbo demande le chargeur branché"); continue; }
        let ok = asus.as_ref().is_some_and(|a| a.set_mode(m));
        std::thread::sleep(Duration::from_millis(400));
        let back = asus.as_ref().and_then(|a| a.get(MODE));
        let n = ["Performances", "Turbo", "Silencieux"].get(m as usize).unwrap_or(&"?");
        log(&format!("Mode ROG : {n} demandé, accepté {ok}, relu {back:?}\n  avant : {brief}"));
        watch = Some((std::time::Instant::now(), vec![5, 30, 60, 120]));
        if ok { asked = Some(m); if back != Some(m) { sure = Some(false); } else if m > 0 { sure = Some(true); } }
        else { emit.toast("Le PC a refusé ce mode"); }
    }
}

#[cfg(test)]
mod tests {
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
