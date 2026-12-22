//! Lumières de la maison : liaison directe avec Home Assistant sur le réseau local (API WebSocket officielle).
//! Kestrel ne suit et ne commande que les lumières et ambiances listées dans config.json, ou celles que Home Assistant annonce si la liste est vide.
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::{collections::HashMap, net::{TcpStream, ToSocketAddrs}, sync::mpsc::{Receiver, RecvTimeoutError}, time::{Duration, Instant}};
use tungstenite::{Message, WebSocket};

#[derive(Clone, Serialize, Deserialize)]
pub struct Item { pub id: String, pub name: String, #[serde(default)] pub icon: String,
    /// Interrupteur propre à cette zone, quand la lumière de Home Assistant commande en fait toute la lampe
    #[serde(default, skip_serializing_if = "String::is_empty")] pub switch: String }
/// Listes vides : Kestrel propose de lui-même les lumières et ambiances de Home Assistant
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Cfg { pub url: String, pub lights: Vec<Item>, pub scenes: Vec<Item> }
impl Default for Cfg { fn default() -> Self { Cfg { url: "http://homeassistant.local:8123".into(), lights: vec![], scenes: vec![] } } }

pub enum Cmd { Link(String, String), Do(Value) }
pub struct Host { pub emit: Box<dyn Fn(Value) + Send>, pub log: fn(&str), pub token_get: fn() -> Option<String>, pub token_set: fn(Option<&str>) }

#[derive(Default, Clone)]
struct Light { state: String, attrs: Map<String, Value> }
enum End { Lost(String), Refused(String), Relink(String, String), Stop }

/// « http://192.168.1.10:8123 » vers « 192.168.1.10:8123 »
fn host(url: &str) -> Result<String, String> {
    let u = url.trim().trim_end_matches('/');
    if u.starts_with("https://") { return Err("Mets l’adresse locale, en http:// (ex. http://192.168.1.10:8123).".into()); }
    let h = u.strip_prefix("http://").unwrap_or(u).split('/').next().unwrap_or("");
    if h.is_empty() { return Err("Adresse vide.".into()); }
    Ok(if h.contains(':') { h.into() } else { format!("{h}:8123") })
}

pub fn run(rx: Receiver<Cmd>, mut cfg: Cfg, h: Host) {
    let mut refused: Option<String> = None;
    let mut told = false;
    loop {
        let token = (h.token_get)();
        if refused.is_some() || token.is_none() {
            (h.emit)(json!({"st": if refused.is_some() { "error" } else { "setup" }, "msg": refused}));
            match rx.recv() { Ok(Cmd::Link(u, t)) => { cfg.url = u; (h.token_set)(Some(&t)); refused = None; told = false; } Ok(_) => {} Err(_) => return }
            continue;
        }
        match session(&rx, &cfg, &token.unwrap_or_default(), &h) {
            End::Stop => return,
            End::Refused(m) => { (h.log)(&format!("Maison : {m}")); (h.token_set)(None); refused = Some(m); }
            End::Relink(u, t) => { cfg.url = u; (h.token_set)(Some(&t)); told = false; }
            End::Lost(m) => {
                if !told { told = true; (h.log)(&format!("Maison : injoignable, {m}")); }
                (h.emit)(json!({"st": "closed", "msg": m}));
                let end = Instant::now() + Duration::from_secs(5);
                while let Some(left) = end.checked_duration_since(Instant::now()) {
                    match rx.recv_timeout(left) { Ok(Cmd::Link(u, t)) => { cfg.url = u; (h.token_set)(Some(&t)); told = false; break; } Err(RecvTimeoutError::Disconnected) => return, _ => {} }
                }
            }
        }
    }
}

type Ws = WebSocket<TcpStream>;
fn put(ws: &mut Ws, v: Value) -> Result<(), End> { ws.send(Message::text(v.to_string())).map_err(|e| End::Lost(e.to_string())) }
/// Un message s'il y en a un ; None si rien n'est arrivé à temps
fn get(ws: &mut Ws) -> Result<Option<Value>, End> {
    match ws.read() {
        Ok(Message::Text(t)) => Ok(serde_json::from_str(&t).ok()),
        Ok(Message::Close(_)) => Err(End::Lost("liaison fermée".into())),
        Ok(_) => Ok(None),
        Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => Ok(None),
        Err(e) => Err(End::Lost(e.to_string())),
    }
}

fn session(rx: &Receiver<Cmd>, cfg: &Cfg, token: &str, h: &Host) -> End { match inner(rx, cfg, token, h) { Ok(()) => End::Stop, Err(e) => e } }

fn inner(rx: &Receiver<Cmd>, cfg: &Cfg, token: &str, h: &Host) -> Result<(), End> {
    let lost = |e: String| End::Lost(e);
    let addr = host(&cfg.url).map_err(End::Refused)?;
    let sock = addr.to_socket_addrs().ok().and_then(|mut a| a.next()).ok_or_else(|| lost("adresse introuvable".into()))?;
    let tcp = TcpStream::connect_timeout(&sock, Duration::from_secs(3)).map_err(|e| lost(e.to_string()))?;
    let _ = tcp.set_nodelay(true);
    let _ = tcp.set_write_timeout(Some(Duration::from_secs(3)));
    let _ = tcp.set_read_timeout(Some(Duration::from_secs(5)));
    let (mut ws, _) = tungstenite::client(format!("ws://{addr}/api/websocket"), tcp).map_err(|e| lost(e.to_string()))?;
    // Poignée de main : auth_required → auth → auth_ok
    let t0 = Instant::now();
    loop {
        if t0.elapsed() > Duration::from_secs(10) { return Err(lost("pas de réponse".into())); }
        let Some(v) = get(&mut ws)? else { continue };
        match v["type"].as_str().unwrap_or_default() {
            "auth_required" => put(&mut ws, json!({"type": "auth", "access_token": token}))?,
            "auth_ok" => break,
            "auth_invalid" => return Err(End::Refused("Home Assistant refuse ce jeton : crée-en un nouveau.".into())),
            _ => {}
        }
    }
    (h.log)("Maison : relié à Home Assistant");
    let _ = ws.get_mut().set_read_timeout(Some(Duration::from_millis(40)));
    let mut n = 1u64;
    let mut cfg = cfg.clone();
    if cfg.lights.is_empty() && cfg.scenes.is_empty() {
        put(&mut ws, json!({"id": n, "type": "get_states"}))?;
        let t0 = Instant::now();
        let all = loop { match get(&mut ws)? { Some(v) if v["id"] == n => break v, _ if t0.elapsed() > Duration::from_secs(10) => return Err(lost("pas de réponse".into())), _ => {} } };
        (cfg.lights, cfg.scenes) = (pick(&all, "light.", 12), pick(&all, "scene.", 9));
        (h.log)(&format!("Maison : {} lumières et {} ambiances trouvées", cfg.lights.len(), cfg.scenes.len()));
        n += 1;
    }
    let cfg = &cfg;
    // Sans liste, Home Assistant enverrait tous les appareils de la maison
    if !cfg.lights.is_empty() { put(&mut ws, json!({"id": n, "type": "subscribe_entities", "entity_ids": cfg.lights.iter().flat_map(|l| [&l.id, &l.switch]).filter(|i| !i.is_empty()).collect::<Vec<_>>()}))?; }
    let mut st: HashMap<String, Light> = HashMap::new();
    // Réglages en attente que la zone soit allumée : (lumière, interrupteur) → (ordre, depuis quand)
    let mut later: HashMap<String, (String, Call, Instant)> = HashMap::new();
    // Curseur d'un groupe parti d'éteint : toutes ses lampes suivent jusqu'au bout du geste
    let mut full: Option<Instant> = None;
    let (mut dirty, mut heard, mut ping) = (true, Instant::now(), Instant::now());
    loop {
        while let Some(v) = get(&mut ws)? {
            heard = Instant::now();
            match v["type"].as_str().unwrap_or_default() {
                "event" => { merge(&mut st, &v["event"]); dirty = true; }
                "result" if v["success"] == false => {
                    let m = v["error"]["message"].as_str().unwrap_or("erreur inconnue");
                    (h.log)(&format!("Maison : ordre refusé, {m}"));
                    (h.emit)(json!({"st": "toast", "msg": m}));
                    dirty = true; // remet les curseurs à leur vraie place
                }
                _ => {}
            }
        }
        if dirty { dirty = false; (h.emit)(view(cfg, &st)); }
        let due: Vec<String> = later.iter().filter(|(id, (sw, _, t))| (on(&st, sw) && on(&st, id)) || t.elapsed() > Duration::from_millis(2500)).map(|(id, _)| id.clone()).collect();
        for id in due { if let Some((_, call, _)) = later.remove(&id) { n += 1; put(&mut ws, call.json(n))?; } }
        if ping.elapsed() > Duration::from_secs(25) { ping = Instant::now(); n += 1; put(&mut ws, json!({"id": n, "type": "ping"}))?; }
        if heard.elapsed() > Duration::from_secs(70) { return Err(lost("plus de réponse".into())); }
        match rx.recv_timeout(Duration::from_millis(30)) {
            Ok(Cmd::Link(u, t)) => return Err(End::Relink(u, t)),
            Ok(Cmd::Do(v)) => for (id, sw, call) in order(cfg, &st, &v, &mut full) {
                if sw.is_empty() { if call.service == "turn_off" { later.clear(); } n += 1; put(&mut ws, call.json(n))?; } else { later.insert(id, (sw, call, Instant::now())); }
            },
            Err(RecvTimeoutError::Timeout) => {}
            Err(_) => return Ok(()),
        }
    }
}

/// Entités d'une famille dans la réponse de « get_states », par ordre alphabétique
fn pick(all: &Value, kind: &str, max: usize) -> Vec<Item> {
    let mut v: Vec<Item> = all["result"].as_array().into_iter().flatten().filter_map(|e| {
        let id = e["entity_id"].as_str().filter(|i| i.starts_with(kind))?;
        if kind == "light." && e["state"] == "unavailable" { return None; }
        Some(Item { id: id.into(), name: e["attributes"]["friendly_name"].as_str().unwrap_or(&id[kind.len()..]).into(), icon: String::new(), switch: String::new() })
    }).collect();
    v.sort_by_key(|i| i.name.to_lowercase());
    v.truncate(max);
    v
}

/// Format compact : a = ajoutés, c = changés (« + » nouveau, « - » attributs disparus), r = retirés
fn merge(st: &mut HashMap<String, Light>, e: &Value) {
    let set = |l: &mut Light, d: &Value| {
        if let Some(s) = d["s"].as_str() { l.state = s.into(); }
        if let Some(a) = d["a"].as_object() { for (k, v) in a { l.attrs.insert(k.clone(), v.clone()); } }
    };
    if let Some(a) = e["a"].as_object() { for (id, d) in a { let mut l = Light::default(); set(&mut l, d); st.insert(id.clone(), l); } }
    if let Some(c) = e["c"].as_object() {
        for (id, d) in c {
            let l = st.entry(id.clone()).or_default();
            set(l, &d["+"]);
            if let Some(gone) = d["-"]["a"].as_array() { for k in gone.iter().filter_map(|k| k.as_str()) { l.attrs.remove(k); } }
        }
    }
    if let Some(r) = e["r"].as_array() { for id in r.iter().filter_map(|i| i.as_str()) { st.remove(id); } }
}

fn pct(l: &Light) -> i64 { if l.state != "on" { 0 } else { l.attrs.get("brightness").and_then(|b| b.as_f64()).map(|b| ((b / 2.55).round() as i64).clamp(1, 100)).unwrap_or(100) } }

fn on(st: &HashMap<String, Light>, id: &str) -> bool { st.get(id).is_some_and(|l| l.state == "on") }
/// Vraiment allumée : pour une zone à interrupteur propre, la lampe ET la zone
fn lit(st: &HashMap<String, Light>, i: &Item) -> bool { on(st, &i.id) && (i.switch.is_empty() || on(st, &i.switch)) }
fn inside(st: &HashMap<String, Light>, id: &str) -> Vec<String> { st.get(id).and_then(|l| l.attrs.get("entity_id")).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default() }
/// Lumières listées qui font partie d'un groupe, directement ou parce que toutes leurs ampoules y sont
fn members<'a>(cfg: &'a Cfg, st: &HashMap<String, Light>, g: &str) -> Vec<&'a Item> {
    let all = inside(st, g);
    cfg.lights.iter().filter(|l| l.id != g && (all.contains(&l.id) || { let own = inside(st, &l.id); !own.is_empty() && own.iter().all(|x| all.contains(x)) })).collect()
}

fn view(cfg: &Cfg, st: &HashMap<String, Light>) -> Value {
    let val = |i: &Item| if lit(st, i) { st.get(&i.id).map(pct).unwrap_or(0) } else { 0 };
    let rgb = |i: &Item| st.get(&i.id).and_then(|l| l.attrs.get("rgb_color")).cloned();
    let lights: Vec<Value> = cfg.lights.iter().map(|i| {
        let ok = st.get(&i.id).is_some_and(|l| l.state == "on" || l.state == "off");
        let (m, base) = (members(cfg, st, &i.id), json!({"id": i.id, "name": i.name, "icon": i.icon, "ok": ok}));
        let mut o = base;
        if m.is_empty() { o["on"] = json!(lit(st, i)); o["v"] = json!(val(i)); o["rgb"] = json!(rgb(i)); } else {
            // Un groupe montre ce que font vraiment ses lampes
            let up: Vec<&&Item> = m.iter().filter(|x| lit(st, x)).collect();
            o["on"] = json!(!up.is_empty());
            o["v"] = json!(if up.is_empty() { 0 } else { up.iter().map(|x| val(x)).sum::<i64>() / up.len() as i64 });
            o["rgb"] = json!(up.first().and_then(|x| rgb(x)));
            o["n"] = json!([up.len(), m.len()]);
        }
        o
    }).collect();
    json!({"st": "ok", "lights": lights, "scenes": cfg.scenes})
}

#[derive(Debug)]
struct Call { domain: &'static str, service: &'static str, id: String, data: Value }
impl Call { fn json(&self, n: u64) -> Value { json!({"id": n, "type": "call_service", "domain": self.domain, "service": self.service, "target": {"entity_id": self.id}, "service_data": self.data}) } }

/// Traduit une demande du panneau en ordres ; rien ne part pour une entité absente de la liste.
/// Rend (lumière, interrupteur à attendre ou vide, ordre).
fn order(cfg: &Cfg, st: &HashMap<String, Light>, v: &Value, full: &mut Option<Instant>) -> Vec<(String, String, Call)> {
    let Some(id) = v["id"].as_str() else { return vec![] };
    let call = |domain, service, id: &str, data| (id.to_string(), String::new(), Call { domain, service, id: id.to_string(), data });
    let going = full.take().is_some_and(|t| t.elapsed() < Duration::from_secs(3));
    if v["do"] == "scene" { return if cfg.scenes.iter().any(|s| s.id == id) { vec![call("scene", "turn_on", id, json!({}))] } else { vec![] }; }
    let Some(it) = cfg.lights.iter().find(|l| l.id == id) else { return vec![] };
    let m = members(cfg, st, id);
    let up: Vec<&Item> = m.iter().copied().filter(|x| lit(st, x)).collect();
    let act = v["do"].as_str().unwrap_or_default();
    let off = act == "off" || (act == "bri" && v["v"].as_f64().is_some_and(|x| x < 0.5)) || (act == "toggle" && if m.is_empty() { lit(st, it) } else { !up.is_empty() });
    if off { return vec![if it.switch.is_empty() { call("light", "turn_off", id, json!({})) } else { call("switch", "turn_off", &it.switch, json!({})) }]; }
    if m.is_empty() { return one(st, it, v); }
    // Régler un groupe ne touche que les lampes déjà allumées ; s'il est éteint, tout s'allume
    if act != "toggle" && !up.is_empty() && !going { return up.iter().flat_map(|x| one(st, x, v)).collect(); }
    if act == "toggle" {
        let mut out = vec![call("light", "turn_on", id, json!({}))];
        out.extend(m.iter().filter(|x| !x.switch.is_empty()).map(|x| call("switch", "turn_on", &x.switch, json!({}))));
        return out;
    }
    *full = Some(Instant::now());
    m.iter().flat_map(|x| one(st, x, v)).collect()
}

/// Allumer ou régler une seule lumière
fn one(st: &HashMap<String, Light>, it: &Item, v: &Value) -> Vec<(String, String, Call)> {
    let l = st.get(&it.id).cloned().unwrap_or_default();
    let modes: Vec<&str> = l.attrs.get("supported_color_modes").and_then(|m| m.as_array()).map(|m| m.iter().filter_map(|x| x.as_str()).collect()).unwrap_or_default();
    let data = match v["do"].as_str().unwrap_or_default() {
        "toggle" => None,
        "bri" => match v["v"].as_f64() { Some(p) => Some(json!({"brightness_pct": p.round().clamp(1., 100.) as i64})), None => return vec![] },
        "rgb" => match serde_json::from_value::<Vec<u8>>(v["v"].clone()) { Ok(c) if c.len() == 3 => Some(json!({"rgb_color": c})), _ => return vec![] },
        // Certaines lampes ont un vrai blanc mais pas de température ; ailleurs, Home Assistant convertit tout seul
        "white" => { let Some(k) = v["v"].as_i64() else { return vec![] }; Some(if modes.contains(&"white") && !modes.contains(&"color_temp") { json!({"white": l.attrs.get("brightness").and_then(|b| b.as_i64()).unwrap_or(255).clamp(1, 255)}) } else { json!({"color_temp_kelvin": k.clamp(2000, 6500)}) }) }
        _ => return vec![],
    };
    let light = |data| Call { domain: "light", service: "turn_on", id: it.id.clone(), data };
    if it.switch.is_empty() || lit(st, it) { return vec![(it.id.clone(), String::new(), light(data.unwrap_or(json!({}))))]; }
    // Zone éteinte : on l'allume par son interrupteur, le réglage suit dès qu'elle répond
    let mut out = vec![(it.switch.clone(), String::new(), Call { domain: "switch", service: "turn_on", id: it.switch.clone(), data: json!({}) })];
    // Interrupteur resté sur « allumé » alors que la lampe est coupée : c'est la lampe qu'il faut réveiller
    if on(st, &it.switch) { out.push((it.id.clone(), String::new(), light(json!({})))); }
    if let Some(d) = data { out.push((it.id.clone(), it.switch.clone(), light(d))); }
    out
}
