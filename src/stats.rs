//! Capteurs toutes les 2 secondes : charge et températures du processeur et de la carte graphique, ventilateurs, mémoire.
//! Mode ROG (silencieux, performances, turbo) : un seul nombre écrit dans le firmware, au même endroit qu'Armoury Crate.
//! Processeur et ventilateurs : pilote ASUS (ATKACPI), en lecture seule. Carte graphique : NVML (pilote NVIDIA).
use crate::{cfg::log, Emit};
use nvml_wrapper::{enum_wrappers::device::TemperatureSensor, Nvml};
use serde_json::json;
use std::{sync::mpsc::{Receiver, RecvTimeoutError}, time::Duration};
use windows::{core::w, Win32::{
    Foundation::{FILETIME, GENERIC_READ, GENERIC_WRITE, HANDLE},
    Storage::FileSystem::{CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
    System::{IO::DeviceIoControl, Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS}, SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX}, Threading::GetSystemTimes},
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

pub fn run(rx: Receiver<u32>, known: Option<u32>, emit: Emit) {
    let nv = Nvml::init().map_err(|e| log(&format!("Carte graphique : {e}"))).ok();
    let asus = Asus::open();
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
        let cpu = json!({"load": load, "temp": a(&|x| x.get(CPU_TEMP).filter(|t| (1..=115).contains(t))), "fan": a(&|x| x.fan(CPU_FAN))});
        let gpu = nv.as_ref().and_then(|n| n.device_by_index(0).ok()).map(|d| {
            let mem = d.memory_info().ok();
            json!({"load": d.utilization_rates().ok().map(|r| r.gpu), "temp": d.temperature(TemperatureSensor::Gpu).ok(), "fan": a(&|x| x.fan(GPU_FAN)),
                "watt": d.power_usage().ok().map(|p| (p + 500) / 1000), "limit": d.enforced_power_limit().ok().map(|p| (p + 500) / 1000), "used": mem.as_ref().map(|m| m.used), "total": mem.as_ref().map(|m| m.total)})
        });
        let read = a(&|x| x.get(MODE)).filter(|m| *m <= 2);
        if sure.is_none() && read.is_some_and(|m| m > 0) { sure = Some(true); }
        let mode = if sure == Some(true) { read } else { asked };
        let v = json!({"mode": mode, "mode_ok": mode_ok, "cpu": cpu, "gpu": gpu, "ram": {"load": m.dwMemoryLoad, "used": m.ullTotalPhys - m.ullAvailPhys, "total": m.ullTotalPhys}});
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
