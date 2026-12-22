//! Reprend les couleurs du PC : lit (sans jamais écrire) le dernier effet appliqué par Armoury Crate / Aura Sync.
use std::{sync::mpsc::{Receiver, RecvTimeoutError}, time::{Duration, SystemTime}};

const FILE: &str = r"LightingService\script\LastScript.xml";
pub type Rgb = [u8; 3];

fn cut<'a>(s: &'a str, tag: &str) -> Option<(&'a str, &'a str)> {
    let (_, r) = s.split_once(&format!("<{tag}>"))?;
    r.split_once(&format!("</{tag}>"))
}
fn num(s: &str, tag: &str) -> Option<f32> { cut(s, tag)?.0.trim().parse().ok() }

fn hsl(h: f32, s: f32, l: f32) -> Rgb {
    let h = if h > 1. { h / 360. } else { h } * 12.;
    [0., 8., 4.].map(|n| { let k = (n + h) % 12.; ((l - s * l.min(1. - l) * (k - 3.).min(9. - k).clamp(-1., 1.)) * 255.).round() as u8 })
}

/// Une couleur (uni) ou deux (dégradé). Rien si l'éclairage est éteint ou le fichier incomplet.
pub fn parse(x: &str) -> Option<Vec<Rgb>> {
    let mut v = vec![];
    if let Some((mut g, _)) = cut(x, "GradientPoint") {
        while let Some((p, rest)) = cut(g, "Point") {
            let c = |t| num(p, t).map(|n| n.clamp(0., 255.) as u8);
            v.push([c("r")?, c("g")?, c("b")?]);
            g = rest;
        }
    }
    if v.is_empty() { let (c, _) = cut(x, "initColor")?; v.push(hsl(num(c, "hue")?, num(c, "saturation")?, num(c, "lightness")?)); }
    let (a, b) = (v[0], *v.last()?);
    let lit = |c: Rgb| c.iter().max() > Some(&40);
    match (lit(a), lit(b)) { (false, false) => None, (true, false) => Some(vec![a]), (false, true) => Some(vec![b]), _ if a == b => Some(vec![a]), _ => Some(vec![a, b]) }
}

/// `on` dit si l'option est active ; le fichier n'est relu que s'il a changé
pub fn run(rx: Receiver<bool>, send: impl Fn(&[Rgb]), log: fn(&str)) {
    let path = std::path::PathBuf::from(std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| r"C:\Program Files (x86)".into())).join(FILE);
    let (mut on, mut seen, mut warned) = (false, None::<SystemTime>, false);
    loop {
        match if on { rx.recv_timeout(Duration::from_millis(1500)) } else { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) } {
            Ok(b) => { on = b; seen = None; warned = false; }
            Err(RecvTimeoutError::Timeout) => {}
            Err(_) => return,
        }
        if !on { continue; }
        let t = std::fs::metadata(&path).and_then(|m| m.modified());
        if t.is_ok() && t.as_ref().ok() == seen.as_ref() { continue; }
        match t.map_err(|e| e.to_string()).and_then(|t| std::fs::read_to_string(&path).map(|s| (t, s)).map_err(|e| e.to_string())) {
            Ok((t, s)) => if s.trim_end().ends_with("</root>") {
                seen = Some(t);
                match parse(&s) { Some(c) => { log(&format!("Couleurs du PC : {c:?}")); send(&c); } None => log("Couleurs du PC : éclairage éteint, accent inchangé") }
            },
            Err(e) => if !warned { warned = true; log(&format!("Couleurs du PC illisibles : {e}")); },
        }
    }
}
