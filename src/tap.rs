//! Repère les sessions qui ne jouent rien mais écoutent le mélange du PC (annulation d'écho de Discord, partage d'écran…).
//! Windows leur donne un niveau comme aux autres et ne dit pas ce qu'elles sont : on les reconnaît à ce qu'elles
//! suivent le son des autres applis et ne se taisent jamais tant qu'il y en a. Une voix, elle, a des silences.
const WINDOW: usize = 70; // environ 6 s de son

#[derive(Default, Clone)]
pub struct Tap { seen: Vec<(f32, f32)>, quiet: u32, pub on: bool }

impl Tap {
    /// « own » : niveau de la session ; « rest » : plus fort niveau des autres applis sur la même sortie. Vrai si le verdict change.
    pub fn feed(&mut self, own: f32, rest: f32) -> bool {
        if rest < 0.03 { return false; } // rien à comparer
        let was = self.on;
        if own < 0.002 {
            self.quiet += 1;
            // Un raté isolé arrive entre deux lectures ; plusieurs de suite, ce n'est pas une écoute
            if self.quiet >= 4 { self.seen.clear(); self.on = false; }
            return was != self.on;
        }
        self.quiet = 0;
        if self.on { return false; }
        self.seen.push((own, rest));
        if self.seen.len() >= WINDOW {
            self.on = corr(&self.seen) > 0.6;
            self.seen.drain(..WINDOW / 2);
        }
        was != self.on
    }
}

fn corr(s: &[(f32, f32)]) -> f32 {
    let n = s.len() as f32;
    let (a, b) = s.iter().fold((0., 0.), |t, x| (t.0 + x.0 / n, t.1 + x.1 / n));
    let (mut ab, mut aa, mut bb) = (0., 0., 0.);
    for (x, y) in s { let (x, y) = (x - a, y - b); ab += x * y; aa += x * x; bb += y * y; }
    if aa * bb <= 1e-12 { 0. } else { ab / (aa * bb).sqrt() }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct R(u64);
    impl R { fn f(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 % 10_000) as f32 / 10_000. } }
    fn music(r: &mut R, e: &mut f32) -> f32 { *e = (*e * 0.8 + r.f() * 0.2).clamp(0.1, 1.); (*e * (0.5 + 0.5 * r.f())).max(0.04) }
    /// Voix : phrases de 1 à 3 s séparées de pauses
    fn voice(r: &mut R, t: &mut i32) -> f32 { *t -= 1; if *t < -8 { *t = 12 + (r.f() * 24.) as i32; } if *t > 0 { 0.1 + 0.6 * r.f() } else { 0. } }

    #[test] fn ecoute_reconnue_meme_avec_voix_et_volume_baisse() {
        for seed in 1..200 { let (mut r, mut e, mut t, mut v) = (R(seed * 7919), 0.4, Tap::default(), 0);
            for _ in 0..400 { let m = music(&mut r, &mut e); let talk = voice(&mut r, &mut v) * 0.3; let late = 0.85 + 0.3 * r.f(); t.feed((m * late).max(talk) * 0.6, m); }
            assert!(t.on, "graine {seed}"); }
    }
    #[test] fn voix_jamais_prise_pour_une_ecoute() {
        for seed in 1..200 { let (mut r, mut e, mut t, mut v) = (R(seed * 7919), 0.4, Tap::default(), 0);
            for _ in 0..3000 { let m = music(&mut r, &mut e); t.feed(voice(&mut r, &mut v), m); assert!(!t.on, "graine {seed}"); } }
    }
    #[test] fn deux_musiques_differentes() {
        let mut bad = 0;
        for seed in 1..200 { let (mut r, mut a, mut b, mut t) = (R(seed * 7919), 0.4, 0.4, Tap::default());
            for _ in 0..2000 { let (x, y) = (music(&mut r, &mut a), music(&mut r, &mut b)); t.feed(x, y); } bad += t.on as i32; }
        assert!(bad <= 4, "{bad} erreurs sur 199");
    }
    #[test] fn se_corrige_si_la_session_se_tait() {
        let mut t = Tap { on: true, ..Default::default() }; for _ in 0..4 { t.feed(0., 0.5); } assert!(!t.on);
    }
    #[test] fn silence_general_ne_change_rien() { let mut t = Tap { on: true, ..Default::default() }; for _ in 0..500 { t.feed(0., 0.); } assert!(t.on); }
}
