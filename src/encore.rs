//! Liaison avec EncoreTube (télécommande locale, port 47393) : j'aime, prochains titres, playlists, fondu.
use serde_json::Value;
use std::{io::{ErrorKind, Read, Write}, net::{SocketAddr, TcpStream}, sync::mpsc::{Receiver, RecvTimeoutError}, time::{Duration, Instant}};

pub fn run(rx: Receiver<Value>, send: impl Fn(Value), log: fn(&str)) {
    loop {
        if let Ok(s) = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], 47393)), Duration::from_millis(400)) {
            let mut seen = false;
            if talk(s, &rx, &mut |v| { if !seen { seen = true; log("EncoreTube : relié"); } send(v) }).is_none() { return; }
            if seen { send(Value::Null); log("EncoreTube : liaison fermée"); }
        }
        // Commandes tapées pendant l'absence : on les oublie
        let end = Instant::now() + Duration::from_secs(3);
        while let Some(left) = end.checked_duration_since(Instant::now()) { if let Err(RecvTimeoutError::Disconnected) = rx.recv_timeout(left) { return; } }
    }
}

/// None = Kestrel se ferme ; Some = liaison perdue
fn talk(mut s: TcpStream, rx: &Receiver<Value>, on: &mut dyn FnMut(Value)) -> Option<()> {
    let _ = s.set_write_timeout(Some(Duration::from_secs(1)));
    if s.write_all(b"encoretube-remote 1\n").is_err() || s.set_nonblocking(true).is_err() { return Some(()); }
    let (mut buf, mut alive) = (Vec::new(), Instant::now());
    loop {
        match rx.recv_timeout(Duration::from_millis(120)) {
            Ok(v) => if writeln!(s, "{v}").is_err() { return Some(()); },
            Err(RecvTimeoutError::Timeout) => {}
            Err(_) => return None,
        }
        let mut b = [0u8; 16384];
        loop {
            match s.read(&mut b) {
                Ok(0) => return Some(()),
                Ok(n) => { buf.extend_from_slice(&b[..n]); alive = Instant::now(); }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(_) => return Some(()),
            }
        }
        if buf.len() > 1 << 20 || alive.elapsed() > Duration::from_secs(15) { return Some(()); }
        while let Some(i) = buf.iter().position(|c| *c == b'\n') { let l: Vec<u8> = buf.drain(..=i).collect(); if let Ok(v) = serde_json::from_slice(&l) { on(v); } }
    }
}
