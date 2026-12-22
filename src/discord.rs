//! Pilotage de l'appli Discord locale par son canal RPC officiel (tube nommé).
//! Aucun accès aux messages : seulement les réglages vocaux et le salon vocal en cours.
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{io::{self, Read, Write}, sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError}, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};

pub enum Cmd { Link(String), Mute(bool), Deaf(bool), In(f64), Out(f64), User(String, f64), UserMute(String, bool), Leave }

/// Ce que le module demande au reste de l'appli
pub struct Host {
    pub emit: Box<dyn Fn(&str, Value) + Send>,
    pub log: fn(&str),
    pub token_get: fn() -> Option<String>,
    pub token_set: fn(Option<&str>),
    pub token_url: String,
}

const SCOPES: [&str; 4] = ["identify", "rpc", "rpc.voice.read", "rpc.voice.write"];
const REDIRECT: &str = "http://localhost";
const CHANNEL_EVENTS: [&str; 5] = ["VOICE_STATE_CREATE", "VOICE_STATE_UPDATE", "VOICE_STATE_DELETE", "SPEAKING_START", "SPEAKING_STOP"];

/* ---------- tube ---------- */
#[cfg(windows)]
type Raw = std::fs::File;
#[cfg(unix)]
type Raw = std::os::unix::net::UnixStream;

struct Pipe { raw: Raw, buf: Vec<u8> }

impl Pipe {
    #[cfg(windows)]
    fn open() -> Option<Pipe> {
        (0..10).find_map(|n| std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\?\pipe\discord-ipc-{n}")).ok()).map(|raw| Pipe { raw, buf: vec![] })
    }
    #[cfg(unix)]
    fn open() -> Option<Pipe> {
        let raw = Raw::connect(format!("{}/discord-ipc-0", std::env::var("XDG_RUNTIME_DIR").ok()?)).ok()?;
        raw.set_read_timeout(Some(Duration::from_millis(5))).ok()?;
        Some(Pipe { raw, buf: vec![] })
    }
    /// Lit ce qui est déjà arrivé, sans jamais bloquer (une lecture en attente bloquerait aussi l'écriture)
    #[cfg(windows)]
    fn fill(&mut self) -> io::Result<()> {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::{Foundation::HANDLE, System::Pipes::PeekNamedPipe};
        loop {
            let mut n = 0u32;
            unsafe { PeekNamedPipe(HANDLE(self.raw.as_raw_handle()), None, 0, None, Some(&mut n), None) }.map_err(|e| io::Error::other(e.to_string()))?;
            if n == 0 { return Ok(()); }
            let mut b = vec![0; n as usize];
            let r = self.raw.read(&mut b)?;
            if r == 0 { return Err(io::ErrorKind::UnexpectedEof.into()); }
            self.buf.extend_from_slice(&b[..r]);
        }
    }
    #[cfg(unix)]
    fn fill(&mut self) -> io::Result<()> {
        let mut b = [0; 65536];
        match self.raw.read(&mut b) {
            Ok(0) => Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => { self.buf.extend_from_slice(&b[..n]); Ok(()) }
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => Ok(()),
            Err(e) => Err(e),
        }
    }
    fn send(&mut self, op: u32, v: &[u8]) -> io::Result<()> {
        let mut f = Vec::with_capacity(8 + v.len());
        f.extend_from_slice(&op.to_le_bytes());
        f.extend_from_slice(&(v.len() as u32).to_le_bytes());
        f.extend_from_slice(v);
        self.raw.write_all(&f)
    }
    fn frame(&mut self) -> io::Result<Option<(u32, Vec<u8>)>> {
        if self.buf.len() < 8 { return Ok(None); }
        let n = |i: usize| u32::from_le_bytes(self.buf[i..i + 4].try_into().unwrap());
        let (op, len) = (n(0), n(4) as usize);
        if len > 32 << 20 { return Err(io::ErrorKind::InvalidData.into()); }
        if self.buf.len() < 8 + len { return Ok(None); }
        let body = self.buf[8..8 + len].to_vec();
        self.buf.drain(..8 + len);
        Ok(Some((op, body)))
    }
}

/* ---------- état ---------- */
#[derive(Default)]
struct S { user: String, uid: String, mute: bool, deaf: bool, vin: f64, vout: f64, chan: Option<(String, String)>, members: Vec<Member> }
#[derive(Clone)]
struct Member { id: String, name: String, avatar: String, vol: f64, mute: bool, smute: bool, speaking: bool }

fn member(v: &Value) -> Option<Member> {
    let (u, vs) = (&v["user"], &v["voice_state"]);
    let id = u["id"].as_str()?.to_string();
    let b = |k: &str| vs[k].as_bool().unwrap_or(false);
    let name = [&v["nick"], &u["global_name"], &u["username"]].iter().find_map(|x| x.as_str().filter(|s| !s.is_empty())).unwrap_or("?").to_string();
    let avatar = u["avatar"].as_str().filter(|a| a.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')).map(|a| format!("https://cdn.discordapp.com/avatars/{id}/{a}.webp?size=64")).unwrap_or_default();
    Some(Member { id, name, avatar, vol: v["volume"].as_f64().unwrap_or(100.), mute: v["mute"].as_bool().unwrap_or(false), smute: b("self_mute") || b("self_deaf") || b("mute") || b("deaf"), speaking: false })
}

fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }

struct Link { pipe: Pipe, s: S, n: u64, id: String, verifier: String, dirty: bool, refreshed: bool, ready: bool }
enum End { Lost, Refused(String), Relink(String), Stop }
impl From<io::Error> for End { fn from(_: io::Error) -> Self { End::Lost } }

pub fn run(rx: Receiver<Cmd>, mut id: String, h: Host) {
    let mut ask = false; // la fenêtre d'accord ne s'ouvre que si l'utilisateur a appuyé sur « Relier »
    let mut refused: Option<String> = None;
    let mut last = "";
    loop {
        let st = if id.is_empty() || (!ask && refused.is_none() && (h.token_get)().is_none()) { "setup" } else if refused.is_some() { "error" } else { "" };
        if !st.is_empty() {
            (h.emit)("discord", json!({"st": st, "msg": refused}));
            last = st;
            match rx.recv() { Ok(Cmd::Link(i)) => { id = i; ask = true; refused = None; (h.token_set)(None); } Ok(_) => {} Err(_) => return }
            continue;
        }
        let Some(pipe) = Pipe::open() else {
            if last != "closed" { (h.emit)("discord", json!({"st": "closed"})); last = "closed"; }
            match rx.recv_timeout(Duration::from_secs(3)) {
                Ok(Cmd::Link(i)) => { id = i; ask = true; (h.token_set)(None); }
                Err(RecvTimeoutError::Disconnected) => return,
                _ => {}
            }
            continue;
        };
        last = "";
        let mut l = Link { pipe, s: S::default(), n: 0, id: id.clone(), verifier: String::new(), dirty: false, refreshed: false, ready: false };
        match l.session(&rx, &h, ask) {
            End::Lost => { (h.log)("Discord : liaison perdue, nouvelle tentative"); if l.ready { ask = false; } std::thread::sleep(Duration::from_secs(2)); }
            End::Refused(m) => { (h.log)(&format!("Discord : {m}")); ask = false; refused = Some(m); }
            End::Relink(i) => { id = i; ask = true; refused = None; (h.token_set)(None); }
            End::Stop => return,
        }
    }
}

impl Link {
    fn cmd(&mut self, cmd: &str, evt: Option<&str>, args: Value) -> io::Result<()> {
        self.n += 1;
        let mut m = json!({"cmd": cmd, "args": args, "nonce": self.n.to_string()});
        if let Some(e) = evt { m["evt"] = e.into(); }
        self.pipe.send(1, m.to_string().as_bytes())
    }

    fn session(&mut self, rx: &Receiver<Cmd>, h: &Host, ask: bool) -> End {
        match self.inner(rx, h, ask) { Ok(()) => End::Stop, Err(e) => e }
    }

    fn inner(&mut self, rx: &Receiver<Cmd>, h: &Host, ask: bool) -> Result<(), End> {
        self.pipe.send(0, json!({"v": 1, "client_id": self.id}).to_string().as_bytes())?;
        let started = Instant::now();
        loop {
            self.pipe.fill()?;
            while let Some((op, body)) = self.pipe.frame()? {
                match op {
                    1 => { let v: Value = serde_json::from_slice(&body).unwrap_or_default(); self.handle(&v, h, ask)?; }
                    2 => {
                        let v: Value = serde_json::from_slice(&body).unwrap_or_default();
                        if v["code"] == 4000 { return Err(End::Refused("Ce Client ID n’existe pas : recopie-le depuis le portail.".into())); }
                        return Err(End::Lost);
                    }
                    3 => self.pipe.send(4, &body)?,
                    _ => {}
                }
            }
            if !self.ready && !ask && started.elapsed() > Duration::from_secs(20) { return Err(End::Lost); }
            // Les réglages glissés au doigt arrivent en rafale : on ne garde que la fin
            let mut wait = Some(Duration::from_millis(20));
            loop {
                let c = match wait.take() {
                    Some(d) => match rx.recv_timeout(d) { Ok(c) => c, Err(RecvTimeoutError::Timeout) => break, Err(_) => return Ok(()) },
                    None => match rx.try_recv() { Ok(c) => c, Err(TryRecvError::Empty) => break, Err(_) => return Ok(()) },
                };
                if let Cmd::Link(i) = c { return Err(End::Relink(i)); }
                if self.ready { self.command(c)?; }
            }
            if self.dirty { self.dirty = false; self.push(h); }
        }
    }

    fn command(&mut self, c: Cmd) -> io::Result<()> {
        self.dirty = true;
        match c {
            Cmd::Link(_) => Ok(()),
            // Rendre le micro rend aussi le son, comme dans Discord
            Cmd::Mute(false) => { self.s.mute = false; self.s.deaf = false; self.cmd("SET_VOICE_SETTINGS", None, json!({"mute": false, "deaf": false})) }
            Cmd::Mute(true) => { self.s.mute = true; self.cmd("SET_VOICE_SETTINGS", None, json!({"mute": true})) }
            Cmd::Deaf(v) => { self.s.deaf = v; self.cmd("SET_VOICE_SETTINGS", None, json!({"deaf": v})) }
            Cmd::In(v) => { self.s.vin = v; self.cmd("SET_VOICE_SETTINGS", None, json!({"input": {"volume": v.clamp(0., 100.)}})) }
            Cmd::Out(v) => { self.s.vout = v; self.cmd("SET_VOICE_SETTINGS", None, json!({"output": {"volume": v.clamp(0., 200.)}})) }
            Cmd::User(id, v) => { if let Some(m) = self.s.members.iter_mut().find(|m| m.id == id) { m.vol = v; } self.cmd("SET_USER_VOICE_SETTINGS", None, json!({"user_id": id, "volume": v.clamp(0., 200.).round() as i64})) }
            Cmd::UserMute(id, v) => { if let Some(m) = self.s.members.iter_mut().find(|m| m.id == id) { m.mute = v; } self.cmd("SET_USER_VOICE_SETTINGS", None, json!({"user_id": id, "mute": v})) }
            Cmd::Leave => self.cmd("SELECT_VOICE_CHANNEL", None, json!({"channel_id": null})),
        }
    }

    fn push(&self, h: &Host) {
        if !self.ready { return; }
        let s = &self.s;
        let m: Vec<Value> = s.members.iter().map(|m| json!({"id": m.id, "name": m.name, "avatar": m.avatar, "vol": m.vol, "mute": m.mute, "smute": m.smute, "speaking": m.speaking, "self": m.id == s.uid})).collect();
        (h.emit)("discord", json!({"st": "ok", "user": s.user, "mute": s.mute, "deaf": s.deaf, "in": s.vin, "out": s.vout, "channel": s.chan.as_ref().map(|c| json!({"id": c.0, "name": c.1})), "members": m}));
    }

    fn settings(&mut self, d: &Value) {
        if let Some(b) = d["mute"].as_bool() { self.s.mute = b; }
        if let Some(b) = d["deaf"].as_bool() { self.s.deaf = b; }
        if let Some(v) = d["input"]["volume"].as_f64() { self.s.vin = v; }
        if let Some(v) = d["output"]["volume"].as_f64() { self.s.vout = v; }
        self.dirty = true;
    }

    fn channel(&mut self, d: &Value) -> io::Result<()> {
        let new = d["id"].as_str().map(String::from);
        let old = self.s.chan.as_ref().map(|c| c.0.clone());
        if old != new {
            for (evt_cmd, id) in [("UNSUBSCRIBE", &old), ("SUBSCRIBE", &new)] {
                if let Some(id) = id { for e in CHANNEL_EVENTS { self.cmd(evt_cmd, Some(e), json!({"channel_id": id}))?; } }
            }
        }
        self.s.members = d["voice_states"].as_array().map(|a| a.iter().filter_map(member).collect()).unwrap_or_default();
        self.s.chan = new.map(|i| (i, d["name"].as_str().filter(|s| !s.is_empty()).unwrap_or("Appel").to_string()));
        self.dirty = true;
        Ok(())
    }

    fn authenticate(&mut self, h: &Host, ask: bool) -> Result<(), End> {
        let t: Value = (h.token_get)().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        if t["client_id"] == self.id.as_str() {
            if t["expires"].as_u64().unwrap_or(0) > now() + 3600 { return Ok(self.cmd("AUTHENTICATE", None, json!({"access_token": t["access_token"]}))?); }
            return self.refresh(h, &t);
        }
        if !ask { (h.token_set)(None); return Err(End::Refused("Relie Discord à nouveau.".into())); }
        let mut r = [0u8; 48];
        getrandom::fill(&mut r).map_err(|_| End::Lost)?;
        self.verifier = B64.encode(r);
        let ch = B64.encode(Sha256::digest(self.verifier.as_bytes()));
        (h.emit)("discord", json!({"st": "linking"}));
        Ok(self.cmd("AUTHORIZE", None, json!({"client_id": self.id, "scopes": SCOPES, "code_challenge": ch, "code_challenge_method": "S256"}))?)
    }

    fn refresh(&mut self, h: &Host, t: &Value) -> Result<(), End> {
        self.refreshed = true;
        let r = t["refresh_token"].as_str().unwrap_or_default().to_string();
        self.token(h, &[("grant_type", "refresh_token"), ("refresh_token", &r)])
    }

    fn token(&mut self, h: &Host, form: &[(&str, &str)]) -> Result<(), End> {
        let mut f = vec![("client_id", self.id.as_str())];
        f.extend_from_slice(form);
        let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(Duration::from_secs(15))).build().into();
        let mut res = agent.post(&h.token_url).header("User-Agent", "Kestrel").send_form(f).map_err(|e| { (h.log)(&format!("Discord : jeton, {e}")); End::Lost })?;
        let (code, v) = (res.status().as_u16(), res.body_mut().read_json::<Value>().unwrap_or_default());
        let Some(a) = v["access_token"].as_str() else {
            if code >= 500 || code == 429 { return Err(End::Lost); }
            (h.token_set)(None);
            // On journalise le motif, jamais le jeton
            let why = v["error_description"].as_str().or(v["error"].as_str()).unwrap_or("réponse inattendue");
            (h.log)(&format!("Discord : jeton refusé, HTTP {code}, {why}"));
            return Err(End::Refused(match v["error"].as_str() {
                Some("invalid_client") | Some("unauthorized_client") => "Active « Public Client » dans la page OAuth2 du portail, enregistre, puis relie à nouveau.".into(),
                Some("invalid_request") | Some("invalid_grant") => format!("Vérifie la redirection {REDIRECT} dans la page OAuth2, puis relie à nouveau ({why})."),
                _ => format!("Discord répond : {why}"),
            }));
        };
        let exp = now() + v["expires_in"].as_u64().unwrap_or(604800);
        (h.token_set)(Some(&json!({"client_id": self.id, "access_token": a, "refresh_token": v["refresh_token"], "expires": exp}).to_string()));
        Ok(self.cmd("AUTHENTICATE", None, json!({"access_token": a}))?)
    }

    fn handle(&mut self, v: &Value, h: &Host, ask: bool) -> Result<(), End> {
        let (cmd, evt, d) = (v["cmd"].as_str().unwrap_or(""), v["evt"].as_str().unwrap_or(""), &v["data"]);
        if evt == "ERROR" {
            let msg = d["message"].as_str().unwrap_or("erreur inconnue");
            (h.log)(&format!("Discord : {cmd} refusé ({}) {msg}", d["code"]));
            return match cmd {
                "AUTHORIZE" => Err(End::Refused(if msg.contains("invalid_scope") || msg.contains("scope") { format!("Discord refuse les droits demandés : utilise une application créée avec ton propre compte. ({msg})") } else { format!("Demande annulée ou refusée ({msg}).") })),
                "AUTHENTICATE" if !self.refreshed => { let t: Value = (h.token_get)().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default(); self.refresh(h, &t) }
                "AUTHENTICATE" => { (h.token_set)(None); Err(End::Refused("La liaison a expiré : relie Discord à nouveau.".into())) }
                "SET_VOICE_SETTINGS" => { (h.emit)("toast", json!({"msg": format!("Discord : {msg}"), "bad": true})); self.cmd("GET_VOICE_SETTINGS", None, json!({}))?; Ok(()) }
                "SET_USER_VOICE_SETTINGS" => { (h.emit)("toast", json!({"msg": format!("Discord : {msg}"), "bad": true})); self.cmd("GET_SELECTED_VOICE_CHANNEL", None, json!({}))?; Ok(()) }
                _ => Ok(()),
            };
        }
        match (cmd, evt) {
            ("DISPATCH", "READY") => self.authenticate(h, ask)?,
            ("AUTHORIZE", _) => { let (c, ver) = (d["code"].as_str().unwrap_or_default().to_string(), self.verifier.clone()); self.token(h, &[("grant_type", "authorization_code"), ("code", &c), ("redirect_uri", REDIRECT), ("code_verifier", &ver)])?; }
            ("AUTHENTICATE", _) => {
                let u = &d["user"];
                self.s.uid = u["id"].as_str().unwrap_or_default().into();
                self.s.user = u["global_name"].as_str().or(u["username"].as_str()).unwrap_or_default().into();
                self.ready = true;
                (h.log)("Discord : relié");
                self.cmd("SUBSCRIBE", Some("VOICE_SETTINGS_UPDATE"), json!({}))?;
                self.cmd("SUBSCRIBE", Some("VOICE_CHANNEL_SELECT"), json!({}))?;
                self.cmd("GET_VOICE_SETTINGS", None, json!({}))?;
                self.cmd("GET_SELECTED_VOICE_CHANNEL", None, json!({}))?;
            }
            ("GET_VOICE_SETTINGS", _) | ("DISPATCH", "VOICE_SETTINGS_UPDATE") => self.settings(d),
            ("GET_SELECTED_VOICE_CHANNEL", _) => self.channel(d)?,
            ("DISPATCH", "VOICE_CHANNEL_SELECT") => self.cmd("GET_SELECTED_VOICE_CHANNEL", None, json!({}))?,
            ("DISPATCH", "VOICE_STATE_CREATE" | "VOICE_STATE_UPDATE") => if let Some(mut m) = member(d) {
                match self.s.members.iter_mut().find(|x| x.id == m.id) { Some(x) => { m.speaking = x.speaking; *x = m; } None => self.s.members.push(m) }
                self.dirty = true;
            },
            ("DISPATCH", "VOICE_STATE_DELETE") => { let id = d["user"]["id"].as_str().unwrap_or_default(); self.s.members.retain(|m| m.id != id); self.dirty = true; }
            ("DISPATCH", "SPEAKING_START" | "SPEAKING_STOP") => {
                let (id, on) = (d["user_id"].as_str().unwrap_or_default(), evt == "SPEAKING_START");
                if let Some(m) = self.s.members.iter_mut().find(|m| m.id == id) { m.speaking = on; }
                (h.emit)("speak", json!({"id": id, "on": on}));
            }
            _ => {}
        }
        Ok(())
    }
}
