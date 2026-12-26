'use strict';
const $ = id => document.getElementById(id);
const post = m => window.ipc && window.ipc.postMessage(JSON.stringify(m));
const el = (tag, cls, txt) => { const e = document.createElement(tag); if (cls) e.className = cls; if (txt != null) e.textContent = txt; return e; };
const NS = 'http://www.w3.org/2000/svg';
const ico = n => { const s = document.createElementNS(NS, 'svg'), u = document.createElementNS(NS, 'use'); u.setAttribute('href', '#' + n); s.append(u); return s; };
const setIco = (svg, n) => { const u = svg.firstElementChild; if (u.getAttribute('href') !== '#' + n) u.setAttribute('href', '#' + n); };
const setText = (e, t) => { if (e.textContent !== t) e.textContent = t; };
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));

let home = null, pc = null, audio = null, dc = { st: 'off' }, cfg = { tiles: [] }, media = null, apps = [], icons = {};

/* ---- échelle ---- */
function fit() { document.body.style.zoom = Math.min(innerWidth / 1920, innerHeight / 720); }
addEventListener('resize', fit); fit();

/* ---- curseurs : le doigt gagne sur les valeurs reçues ---- */
let held = 0; // doigts posés sur un curseur : la mise en page attend
function slider(track, vertical, max, onval) {
  const s = { v: 0, busy: 0, drag: false, set(v) { if (s.drag || Date.now() < s.busy) return; s.show(v); }, show(v) { s.v = v; track.style.setProperty('--v', clamp(v / max, 0, 1)); s.paint && s.paint(v); } };
  let last = 0, timer = 0, start = null;
  const send = () => { clearTimeout(timer); timer = 0; last = Date.now(); onval(s.v); };
  const move = e => {
    const d = vertical ? (start.y - e.clientY) / start.len : (e.clientX - start.x) / start.len;
    if (!s.drag) {
      // Le doigt part dans l'autre sens : c'est la liste qui défile, pas le volume
      const along = Math.abs(d * start.len), across = Math.abs(vertical ? e.clientX - start.x : e.clientY - start.y);
      if (across > 8 && across >= along) start.other = true;
      if (start.other || along < 8 || along <= across) return;
      s.drag = true;
    }
    const v = clamp(Math.round(start.v + d * max), 0, max);
    s.show(max === 200 && Math.abs(v - 100) <= 8 ? 100 : v); // aimant sur 100 % (volumes Discord)
    if (Date.now() - last > 45) send(); else if (!timer) timer = setTimeout(send, 45);
  };
  track.addEventListener('pointerdown', e => {
    const r = track.getBoundingClientRect();
    track.setPointerCapture(e.pointerId);
    // Glissement relatif : effleurer le curseur ne fait pas sauter le volume
    if (!start) held++;
    start = { x: e.clientX, y: e.clientY, v: s.v, len: vertical ? r.height * 38 / 41 : r.width * .9 };
  });
  track.addEventListener('pointermove', e => start && move(e));
  const end = e => {
    if (!start) return;
    if (!s.drag && e.type === 'pointerup' && !start.other) { // simple appui : pas de 5 vers le doigt
      const r = track.getBoundingClientRect();
      const at = (vertical ? (r.bottom - e.clientY) / r.height : (e.clientX - r.left) / r.width) * max;
      if (Math.abs(at - s.v) > max * .06) { s.show(clamp(s.v + (at > s.v ? 5 : -5), 0, max)); send(); }
    } else if (s.drag) { if (e.type === 'pointercancel') s.show(start.v); send(); }
    start = null; s.drag = false; s.busy = Date.now() + 700; held--; if (late) layout();
  };
  track.addEventListener('pointerup', end); track.addEventListener('pointercancel', end);
  return s;
}

/* ---- mise en page de la page 1 : la place suit le nombre de gens en vocal et de curseurs ---- */
let late = false, laid = '';
function layout() {
  // Jamais sous le doigt : on attend qu'il lâche le curseur
  if (held > 0) { late = true; return; } late = false;
  const voc = dc.st === 'ok' && !!dc.channel, n = voc ? dc.members.filter(m => !m.self).length : 0, apps = $('faders').querySelectorAll('.f').length;
  const key = [voc, n, apps].join(); if (key === laid) return; const first = !laid; laid = key;
  const W = 1802, PAD = 42, k = 2 + (apps || 1.9), wide = n > 4;
  let a = !voc ? 440 : wide ? 820 : 550, b = Math.min(PAD + k * 148, W - a - 440), c = W - a - b;
  // Place en trop : curseurs plus larges d'abord, puis lecture et tuiles, puis Discord
  if (c > 660) { const x = Math.min(c - 660, Math.max(0, PAD + k * 190 - b)); b += x; c -= x; }
  if (c > 760) { a += c - 760; c = 760; }
  const M = document.querySelector('main'), rows = wide ? 1 + Math.ceil(n / 2) : 2 + Math.max(n, 1);
  M.style.gridTemplateColumns = `${a}px ${b}px ${c}px`;
  M.style.setProperty('--sw', Math.max(104, Math.floor((b - PAD - 1) / k)) + 'px');
  $('dc').style.setProperty('--rh', clamp(Math.floor(372 / rows), 52, 76) + 'px'); $('dc').classList.toggle('wide', wide);
  if (first) requestAnimationFrame(() => requestAnimationFrame(() => M.classList.add('go')));
}

/* ---- Discord ---- */
const hrow = (parent, name, max, onval, cls, icon) => {
  const r = el('div', 'h ' + (cls || '')), nm = el('span', 'nm', name), t = el('div', 'trk'), pc = el('span', 'pc');
  t.append(el('i')); if (max === 200) t.append(el('s')); t.append(el('u'));
  if (icon) r.append(ico(icon)); r.append(nm, t, pc); parent.append(r);
  const s = slider(t, false, max, onval); s.paint = v => setText(pc, String(Math.round(v))); s.row = r; s.nm = nm; return s;
};
const dIn = hrow($('dcvols'), 'Ma voix', 100, v => post({ t: 'dc_in', v }), '', 'mic');
const dOut = hrow($('dcvols'), 'Les autres', 200, v => post({ t: 'dc_out', v }), '', 'cans');
const mem = new Map();
function face(tag, m) { const a = el(tag, 'av', m.avatar ? '' : m.name.slice(0, 1).toUpperCase()); if (m.avatar) a.style.backgroundImage = `url("${m.avatar}")`; return a; }
$('bmic').onclick = () => dc.st === 'ok' ? post({ t: 'dc_mute', v: !(dc.mute || dc.deaf) }) : openSet();
$('bdeaf').onclick = () => dc.st === 'ok' ? post({ t: 'dc_deaf', v: !dc.deaf }) : openSet();
$('leave').onclick = () => post({ t: 'dc_leave' });
function bigBtn(b, on, off, label, na) {
  b.classList.toggle('off', !na && off); b.classList.toggle('na', na);
  setIco(b.firstElementChild, off && !na ? on + '0' : on); setText(b.querySelector('em'), na ? 'Non relié' : off ? label : 'Actif');
}
let wasOk = null;
$('relink').onclick = () => { $('steps').hidden = false; $('relink').hidden = true; };
function drawDc() {
  const ok = dc.st === 'ok';
  bigBtn($('bmic'), 'mic', dc.mute || dc.deaf, 'Coupé', !ok); bigBtn($('bdeaf'), 'cans', dc.deaf, 'Coupé', !ok);
  $('relink').hidden = !ok; if (ok !== wasOk) { wasOk = ok; $('steps').hidden = ok; } $('dcvols').hidden = !ok; $('leave').hidden = !(ok && dc.channel);
  setText($('dcname'), ok && dc.channel ? dc.channel.name : 'Discord');
  if (ok) { dIn.set(dc.in); dOut.set(dc.out); }
  const box = $('members');
  const list = ok && dc.channel ? dc.members.filter(m => !m.self) : [];
  if (!list.length) {
    mem.clear(); box.textContent = '';
    const e = el('div', 'empty');
    const T = { ok: dc.channel ? ['Personne d’autre dans le salon', ''] : ['Pas dans un salon vocal', 'Les personnes et leur volume s’affichent ici.'],
      closed: ['Discord est fermé', 'Kestrel se reconnecte dès qu’il s’ouvre.'], linking: ['Accepte la demande dans Discord', 'Une fenêtre vient de s’ouvrir dans l’appli Discord.'],
      error: ['Discord a refusé la liaison', dc.msg || ''], off: ['Connexion à Discord', ''], setup: ['Relie Discord une fois', 'Ensuite, micro et casque répondent d’ici.'] }[dc.st];
    e.append(el('b', '', T[0])); if (T[1]) e.append(el('span', '', T[1]));
    if (dc.st === 'setup' || dc.st === 'error') { const b = el('button', 'cta', 'Relier Discord'); b.onclick = openSet; e.append(b); }
    box.append(e);
  } else {
    if (box.firstElementChild && box.firstElementChild.className === 'empty') box.textContent = '';
    const seen = new Set();
    for (const m of list) {
      seen.add(m.id);
      let s = mem.get(m.id);
      if (!s) {
        s = hrow(box, m.name, 200, v => post({ t: 'dc_user', id: m.id, v }), 'mem');
        s.av = face('button', m);
        s.av.setAttribute('aria-label', 'Couper ' + m.name);
        s.av.onclick = () => post({ t: 'dc_umute', id: m.id, v: !s.muted }); s.row.prepend(s.av); mem.set(m.id, s);
      }
      s.muted = m.mute; setText(s.nm, m.name); s.nm.classList.toggle('q', m.smute); s.row.classList.toggle('mu', m.mute); s.row.classList.toggle('sp', m.speaking); s.set(m.vol);
    }
    for (const [id, s] of mem) if (!seen.has(id)) { s.row.remove(); mem.delete(id); }
  }
  const h = $('dcst'); h.classList.toggle('bad', dc.st === 'error');
  setText(h, { ok: 'Relié' + (dc.user ? ' à ' + dc.user : '') + '.', closed: 'Discord est fermé.', linking: 'En attente de ton accord dans Discord…', error: dc.msg || 'Liaison refusée.', off: '', setup: 'Pas encore relié.' }[dc.st]);
  layout(); pill();
}
function pill() {
  const p = $('pill'), ok = dc.st === 'ok';
  const bad = ok && (dc.mute || dc.deaf) || !!(audio && audio.mic && audio.mic.m);
  p.classList.toggle('bad', bad);
  setText(p, ok && dc.deaf ? 'Casque coupé' : ok && dc.mute ? 'Micro coupé' : audio && audio.mic && audio.mic.m ? 'Micro Windows coupé' : ok && dc.channel ? 'En vocal' : 'En ligne'); corners();
}

/* ---- libellés des coins ---- */
function corners() {
  const s = (cfg.screens || []).find(s => s.on);
  setText($('xtr'), `[//  Kestrel · ${Z.on ? 'veille' : 'panneau tactile'}]`);
  // Batterie de la souris : dernière valeur notée par Armoury Crate, avec son heure (ou son jour si ce n'est pas aujourd'hui)
  const b = sens && sens.bat, d = new Date(), day = b && b.at.slice(0, 10) === `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
  const bat = b ? `   [//  Souris ${b.pct} % · ${day ? b.at.slice(11) : b.at.slice(8, 10) + '/' + b.at.slice(5, 7)}]` : '';
  setText($('xbl'), Z.on ? '[//  Toucher pour réveiller]' : (s ? `[//  ${s.label}]` : '') + bat);
  setText($('xbr'), Z.on ? (dc.st === 'ok' && dc.channel ? 'En vocal ✱' : 'Hors vocal ✱') : `Page ${page + 1} sur 2 ✱`);
}

/* ---- mixeur ---- */
const faders = new Map();
function fader(id, parent, name, icon) {
  const f = el('div', 'f'), nm = el('div', 'nm', name), pc = el('div', 'pc'), vt = el('div', 'vt'), b = el('button', 'mt0');
  vt.append(el('i'), el('u')); b.append(ico(icon)); b.setAttribute('aria-label', 'Couper ' + name);
  f.append(pc, vt, nm, b); parent.append(f);
  const s = slider(vt, true, 100, v => post({ t: 'vol', id, v })); s.paint = v => setText(pc, String(Math.round(v)));
  s.el = f; s.b = b;
  b.onclick = () => {
    if (!editing) return post({ t: 'mute', id, v: !s.m });
    if (!id.startsWith('app:')) return;
    const h = cfg.hidden; h.includes(id) ? h.splice(h.indexOf(id), 1) : h.push(id);
    post({ t: 'hidden', v: h }); drawAudio();
  };
  s.upd = d => {
    s.m = d.m; f.classList.toggle('mu', d.m); const app = id.startsWith('app:'), hid = (cfg.hidden || []).includes(id); f.classList.toggle('hid', hid);
    // Icône de l'appli quand tout va bien ; haut-parleur ou micro barré quand c'est coupé
    const n = editing && app ? hid ? 'plus' : 'x' : d.m ? (icon === 'mic' ? 'mic0' : 'spk0') : app && icons[id] ? '' : icon, key = n || icons[id];
    if (s.key !== key) { s.key = key; if (n) b.replaceChildren(ico(n)); else { const i = el('img'); i.src = key; i.alt = ''; b.replaceChildren(i); } }
    s.set(d.v);
  };
  faders.set(id, s); return s;
}
function drawAudio() {
  if (!audio) return;
  const shown = audio.apps.filter(a => editing || !(cfg.hidden || []).includes(a.id));
  $('faders').classList.toggle('edit', editing); setText($('mixt'), editing ? '× pour masquer' : 'Mixeur');
  const F = $('fixed'), A = $('faders'), seen = new Set();
  const put = (id, d, parent, name, ic) => { if (!d) return; seen.add(id); (faders.get(id) || fader(id, parent, name, ic)).upd(d); };
  put('master', audio.master, F, 'Général', 'spk'); put('mic', audio.mic, F, 'Micro', 'mic');
  for (const a of shown) { put(a.id, a, A, a.name, 'app'); const s = faders.get(a.id); s.el.classList.toggle('idle', !a.active); }
  for (const [id, s] of faders) if (!seen.has(id)) { s.el.remove(); faders.delete(id); }
  let e = A.querySelector('.empty');
  if (!shown.length && !e) { e = el('div', 'empty'); e.append(el('b', '', 'Aucune appli n’émet de son'), el('span', '', 'Chacune apparaît ici dès qu’elle en joue.')); A.append(e); } else if (shown.length && e) e.remove();
  const cur = audio.outs.find(o => o.def); setText($('outname'), cur ? cur.name : 'Aucune sortie');
  const L = $('outlist'); L.textContent = '';
  for (const o of audio.outs) { const b = el('button', o.def ? 'on' : '', o.name); b.onclick = () => { post({ t: 'out', id: o.id }); $('outs').hidden = true; }; L.append(b); }
  layout(); pill();
}
$('outbtn').onclick = () => { $('outs').hidden = false; };

/* ---- lecture ---- */
document.querySelectorAll('[data-m]').forEach(b => b.onclick = () => post({ t: 'media', v: b.dataset.m }));
let mAt = 0;
function drawMedia() {
  setText($('mtitle'), media ? media.title || 'Sans titre' : 'Rien en lecture'); setText($('martist'), media ? media.artist : 'Lance un titre, il s’affiche ici');
  setText($('msrc'), media ? media.app : ''); $('ppi').setAttribute('href', media && media.playing ? '#pause' : '#play');
  const c = $('cover'), url = media && media.cover ? `url("${media.cover}")` : '';
  if (c.dataset.u !== url) { c.dataset.u = url; c.style.backgroundImage = url; c.classList.toggle('has', !!url); }
  mAt = Date.now(); prog();
}
function prog() { const p = media && media.dur > 0 ? (media.pos + (media.playing ? (Date.now() - mAt) / 1000 : 0)) / media.dur : 0; $('mprog').style.width = clamp(p, 0, 1) * 100 + '%'; }

/* ---- tuiles ---- */
const SYS = [['shot', 'Capture', 'shot'], ['sx_screen', 'ShareX : écran', 'shot'], ['sx_zone', 'ShareX : zone', 'shot'], ['sx_window', 'ShareX : fenêtre', 'shot'], ['sx_video', 'ShareX : vidéo', 'clip'], ['desktop', 'Bureau', 'desk'], ['lock', 'Verrouiller', 'lock'], ['clip', 'Clip NVIDIA', 'clip'], ['taskmgr', 'Tâches', 'app'], ['mic', 'Micro Windows', 'mic'], ['nextout', 'Sortie suivante', 'cans'], ['lights', 'Lumières', 'bulb']];
const haItem = id => home && home.st === 'ok' ? home.lights.find(l => l.id === id) || home.scenes.find(l => l.id === id) : null;
const tIcon = t => t.kind === 'ha' ? (haItem(t.val) || { icon: 'bulb' }).icon || 'bulb' : t.kind === 'sys' ? (SYS.find(s => s[0] === t.val) || [0, 0, 'app'])[2] : { url: 'web', keys: 'keys' }[t.kind] || 'app';
let editing = false, cur = -1, kind = 'app', val = '', lab = '';
function drawTiles() {
  const G = $('tiles'), n = cfg.tiles.length + (editing || !cfg.tiles.length ? 1 : 0); G.style.setProperty('--n', n <= 4 ? 2 : n <= 6 ? 3 : 4); G.textContent = ''; G.classList.toggle('edit', editing); $('edit').classList.toggle('on', editing); setText($('edit'), editing ? 'Terminé' : 'Modifier');
  cfg.tiles.forEach((t, i) => {
    const b = el('button', 't'), k = 'tile:' + t.val;
    if (t.kind === 'app' && icons[k]) { const im = el('img'); im.src = icons[k]; im.alt = ''; b.append(im); } else b.append(ico(tIcon(t)));
    b.append(el('span', '', t.name)); b.onclick = () => editing ? openTile(i) : runTile(t, i);
    const lit = t.kind === 'ha' ? haItem(t.val) : t.kind === 'sys' && t.val === 'lights' && home && home.st === 'ok' ? home.lights.find(l => l.on) : null;
    if (lit && lit.on) b.style.color = lightCol(lit);
    if (editing) {
      const r = el('span', 'rm'); r.append(ico('x')); r.setAttribute('aria-label', 'Retirer ' + t.name);
      r.onclick = e => { e.stopPropagation(); removeTile(i); }; b.append(r);
    }
    G.append(b);
  });
  if (editing || !cfg.tiles.length) { const b = el('button', 't'); b.append(ico('plus'), el('span', '', 'Ajouter')); b.onclick = () => openTile(-1); G.append(b); }
}
$('edit').onclick = () => { editing = !editing; drawTiles(); drawAudio(); };
function openTile(i) {
  cur = i; const t = cfg.tiles[i] || { kind: 'app', name: '', val: '' };
  kind = t.kind; val = t.val; lab = t.lab || t.val; $('tname').value = t.name; $('tfind').value = ''; $('tdel').hidden = i < 0; $('tleft').hidden = i < 1; $('ed').hidden = false;
  post({ t: 'focus', v: true }); post({ t: 'apps' }); drawEd();
}
function drawEd() {
  document.querySelectorAll('#kind button').forEach(b => b.classList.toggle('on', b.dataset.k === kind));
  const v = $('tval'); v.hidden = kind === 'sys' || kind === 'ha'; v.readOnly = kind === 'keys'; v.value = kind === 'keys' ? lab : val;
  v.placeholder = { app: 'Chemin, ou choisis à droite', url: 'https://…', keys: 'Appuie sur ton raccourci', sys: '' }[kind];
  setText($('thint'), { app: 'Choisis une appli dans la liste, ou colle le chemin d’un .exe.', url: 'S’ouvre dans ton navigateur habituel.', keys: 'Touche ce champ, puis tape la combinaison sur ton clavier.', sys: 'Choisis une action dans la liste.', ha: home && home.st === 'ok' ? 'Une lumière s’allume ou s’éteint d’un appui, une ambiance se lance.' : 'Relie d’abord Home Assistant : ajoute la tuile Système « Lumières » et touche-la.' }[kind]);
  drawList();
}
function drawList() {
  const L = $('tlist'), q = $('tfind').value.toLowerCase(); L.textContent = '';
  $('tfind').hidden = kind !== 'app';
  const rows = kind === 'app' ? apps.filter(a => a.name.toLowerCase().includes(q)).map(a => [a.id, a.name]) : kind === 'sys' ? SYS : kind === 'ha' && home && home.st === 'ok' ? [...home.lights.map(l => [l.id, l.name]), ...home.scenes.map(l => [l.id, 'Ambiance ' + l.name])] : [];
  for (const [id, name] of rows) { const b = el('button', id === val ? 'on' : '', name); b.onclick = () => { val = id; $('tname').value = name.slice(0, 24); $('tval').value = id; drawList(); }; L.append(b); }
}
$('tfind').oninput = drawList; $('tval').oninput = e => { val = e.target.value; };
$('tval').onkeydown = e => {
  if (kind !== 'keys') return; e.preventDefault(); if (e.repeat) return;
  const k = e.code; if (/^(Control|Shift|Alt|Meta|OS)/.test(k)) return;
  const mods = [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift', e.metaKey && 'Win'].filter(Boolean);
  // On garde la touche physique (AZERTY compris) et on affiche la lettre lue
  val = [...mods, k].join('+'); lab = [...mods, e.key.length === 1 && e.key !== ' ' ? e.key.toUpperCase() : k].join(' + '); $('tval').value = lab;
};
document.querySelectorAll('#kind button').forEach(b => b.onclick = () => { if (kind !== b.dataset.k) val = lab = ''; kind = b.dataset.k; drawEd(); });
const saveTiles = () => { post({ t: 'tiles', v: cfg.tiles }); drawTiles(); closeSheets(); };
$('tsave').onclick = () => {
  const n = $('tname').value.trim(), v = val.trim();
  if (!v) return toast('Choisis d’abord ce que la tuile lance', true);
  if (kind === 'url' && !/^[a-z][a-z0-9+.-]*:/i.test(v)) val = 'https://' + v;
  const t = { kind, name: n || (kind === 'keys' ? lab : v).slice(0, 24), val: val.trim() }; if (kind === 'keys') t.lab = lab; if (cur < 0) cfg.tiles.push(t); else cfg.tiles[cur] = t; saveTiles();
};
function removeTile(i) {
  const [t] = cfg.tiles.splice(i, 1); post({ t: 'tiles', v: cfg.tiles }); drawTiles();
  toast(`« ${t.name} » retirée`, false, () => { cfg.tiles.splice(i, 0, t); post({ t: 'tiles', v: cfg.tiles }); drawTiles(); });
}
$('tdel').onclick = () => { closeSheets(); removeTile(cur); };
$('tleft').onclick = () => { cfg.tiles.splice(cur - 1, 0, cfg.tiles.splice(cur, 1)[0]); saveTiles(); };

/* ---- réglages ---- */
function openSet() { $('set').hidden = false; post({ t: 'focus', v: true }); }
function closeSheets() { document.querySelectorAll('.sheet').forEach(s => s.hidden = true); if (document.activeElement) document.activeElement.blur(); post({ t: 'focus', v: false }); }
document.querySelectorAll('.sheet').forEach(s => { s.querySelector('.cl').onclick = closeSheets; s.addEventListener('click', e => e.target === s && closeSheets()); });
$('openset').onclick = openSet; $('devp').onclick = () => post({ t: 'devportal' });
$('link').onclick = () => { const v = $('cid').value.trim(); /^\d{15,22}$/.test(v) ? post({ t: 'dc_link', id: v }) : toast('Le Client ID est une suite de 17 à 20 chiffres', true); };
for (const k of ['top', 'boot', 'color_icons']) $(k).onchange = e => post({ t: 'opt', k, v: e.target.checked });
$('rgbsync').onchange = e => { cfg.rgb = e.target.checked; document.body.classList.toggle('pc', cfg.rgb); post({ t: 'opt', k: 'rgb', v: cfg.rgb }); };
// Choisir une couleur soi-même arrête de suivre le PC
const own = c => { if (cfg.rgb) { cfg.rgb = false; $('rgbsync').checked = false; document.body.classList.remove('pc'); post({ t: 'opt', k: 'rgb', v: false }); } post({ t: 'accent', v: c }); };
$('pinb').onclick = () => { cfg.top = !cfg.top; pinUi(); post({ t: 'opt', k: 'top', v: cfg.top }); toast(cfg.top ? 'Kestrel reste devant' : 'Kestrel passe derrière : pose une fenêtre dessus'); };
const pinUi = () => { const p = $('pinb'); p.classList.toggle('on', cfg.top); setIco(p.firstElementChild, cfg.top ? 'pin' : 'pin0'); p.setAttribute('aria-label', cfg.top ? 'Laisser passer les autres fenêtres devant' : 'Garder Kestrel devant'); $('top').checked = cfg.top; };
$('hide').onclick = () => { closeSheets(); post({ t: 'hide' }); }; $('quit').onclick = () => post({ t: 'quit' });
function drawCfg() {
  pinUi();
  $('top').checked = cfg.top; $('boot').checked = cfg.boot; $('color_icons').checked = cfg.color_icons; $('rgbsync').checked = !!cfg.rgb; document.body.classList.toggle('color', !!cfg.color_icons); cfg.hidden = cfg.hidden || []; document.body.classList.toggle('pc', !!cfg.rgb); if (!picking) cfg.rgb && pc ? setAccent(pc[0], pc[1]) : setAccent(cfg.accent || '#F7B145');
  if (document.activeElement !== $('cid')) $('cid').value = cfg.discord_id || '';
  const S = $('screens'); S.textContent = '';
  for (const s of cfg.screens || []) { const b = el('button', s.on ? 'on' : '', s.label); b.onclick = () => post({ t: 'screen', v: s.id }); S.append(b); }
  Z.opts(); drawTiles(); drawAudio(); corners();
}

/* ---- couleur d'accent : angle = teinte, distance au centre = saturation ---- */
let hsv = [0, 0, 1], picking = false, accent2 = '';
const RGB = [...$('rgb').querySelectorAll('input')];
for (const e of RGB) {
  e.oninput = () => {
    e.dataset.ch = 1;
    e.value = e.value.replace(/\D/g, ''); if (+e.value > 255) e.value = '255';
    if (RGB.some(x => x.value === '')) return;
    setAccent('#' + RGB.map(x => (+x.value).toString(16).padStart(2, '0')).join('').toUpperCase());
  };
  e.onfocus = () => e.select();
  e.onkeydown = k => { if (k.key === 'Enter') e.blur(); };
  // Champ laissé vide : on remet la valeur en cours
  e.onblur = () => { const ch = e.dataset.ch; delete e.dataset.ch; paintAccent(cfg.accent, ch ? cfg.accent : accent2); if (!ch) return; own(cfg.accent); if (hsv[2] < .35) toast('Couleur très sombre : les curseurs se verront mal', true); };
}
/* Mes couleurs : + enregistre la couleur en cours ; toucher celle qui est active (×) la retire */
let mineKey = '';
function drawMine() {
  const G = $('mine'), L = cfg.colors || [], c = cfg.accent, key = L.join() + '|' + c;
  if (key === mineKey) return; mineKey = key; G.textContent = '';
  const save = l => { cfg.colors = l; post({ t: 'colors', v: l }); drawMine(); };
  L.forEach((x, i) => {
    const b = el('button', x === c ? 'on' : ''); b.style.backgroundColor = x;
    b.setAttribute('aria-label', (x === c ? 'Retirer ' : 'Utiliser ') + x);
    if (x === c) { b.append(ico('x')); b.style.color = document.documentElement.style.getPropertyValue('--on'); }
    b.onclick = () => { if (x !== cfg.accent) { setAccent(x); own(x); return; } const old = L.slice(); save(L.filter((_, k) => k !== i)); toast('Couleur retirée', false, () => save(old)); };
    G.append(b);
  });
  if (L.length < 6 && !L.includes(c)) { const b = el('button', 'add' + (L.length ? '' : ' wide')); b.append(ico('plus')); if (!L.length) b.append(el('span', '', 'Enregistrer cette couleur')); b.setAttribute('aria-label', 'Enregistrer cette couleur'); b.onclick = () => save([...L, cfg.accent]); G.append(b); }
}
const hex = ([h, s, v]) => '#' + [5, 3, 1].map(n => { const k = (n + h / 60) % 6; return Math.round(255 * (v - v * s * Math.max(0, Math.min(k, 4 - k, 1)))).toString(16).padStart(2, '0'); }).join('').toUpperCase();
function toHsv(c) {
  const [r, g, b] = [1, 3, 5].map(i => parseInt(c.slice(i, i + 2), 16) / 255), v = Math.max(r, g, b), d = v - Math.min(r, g, b);
  const h = !d ? 0 : v === r ? ((g - b) / d + 6) % 6 : v === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return [h * 60, v ? d / v : 0, v];
}
function paintAccent(c, c2 = c) {
  const l = [1, 3, 5].map(i => { const x = parseInt(c.slice(i, i + 2), 16) / 255; return x <= .04045 ? x / 12.92 : ((x + .055) / 1.055) ** 2.4; });
  const R = document.documentElement.style; R.setProperty('--ac', c); R.setProperty('--ac2', c2); accent2 = c2; R.setProperty('--on', .2126 * l[0] + .7152 * l[1] + .0722 * l[2] > .18 ? '#0A0A0A' : '#FFFFFF');
  // Accent rouge : « coupé » passe en blanc plein, sinon il se confondrait avec l'accent
  const [h, sat] = toHsv(c); R.setProperty('--off', sat > .45 && (h < 24 || h > 336) ? '#EDEDED' : '#FF4D4D'); logo(); Z.paint();
  const a = hsv[0] * Math.PI / 180, d = $('wdot').style; d.left = 50 + 50 * hsv[1] * Math.sin(a) + '%'; d.top = 50 - 50 * hsv[1] * Math.cos(a) + '%';
  [...$('sws').children].forEach(b => b.classList.toggle('on', b.dataset.c === c)); cfg.accent = c;
  RGB.forEach((e, i) => { if (e !== document.activeElement) e.value = parseInt(c.slice(1 + i * 2, 3 + i * 2), 16); });
  drawMine();
}
function setAccent(c, c2 = c) { hsv = toHsv(c); paintAccent(c, c2); lum.set(hsv[2] * 100 - 50); }
const lum = (() => { const t = el('div', 'trk'); t.append(el('i'), el('u')); $('lum').append(el('span', '', 'Éclat'), t); return slider(t, false, 50, v => { hsv[2] = (v + 50) / 100; paintAccent(hex(hsv)); own(cfg.accent); }); })();
{
  const W = $('wheel');
  const at = e => { const r = W.getBoundingClientRect(), x = (e.clientX - r.left) / r.width * 2 - 1, y = (e.clientY - r.top) / r.height * 2 - 1; hsv[0] = (Math.atan2(x, -y) * 180 / Math.PI + 360) % 360; hsv[1] = Math.min(1, Math.hypot(x, y)); paintAccent(hex(hsv)); };
  W.onpointerdown = e => { W.setPointerCapture(e.pointerId); picking = true; at(e); }; W.onpointermove = e => picking && at(e);
  W.onpointerup = W.onpointercancel = () => { if (picking) { picking = false; own(cfg.accent); } };
  for (const [c, n] of [['#F7B145', 'Ambre'], ['#FF6A3D', 'Orange'], ['#4ADE80', 'Vert'], ['#38BDF8', 'Bleu'], ['#A78BFA', 'Violet'], ['#F472B6', 'Rose']]) { const b = el('button'); b.dataset.c = c; b.style.backgroundColor = c; b.setAttribute('aria-label', n); b.onclick = () => { setAccent(c); own(c); }; $('sws').append(b); }
}

/* ---- faucon 3D de l'en-tête : une seule image, redessinée quand l'accent change ---- */
let inked = '';
const pose = () => ({ ...Faucon.pose, ac: cfg.accent || '#F7B145' });
function logo() { if (inked === cfg.accent) return; inked = cfg.accent; Faucon.draw($('logo'), pose()); }

/* ---- veille : horloge et faucon en matrice de points ---- */
const Z = (() => {
  const N = 64, C = 8, cv = $('zdots'), g = cv.getContext('2d'), sg = $('zsec').getContext('2d');
  const calm = matchMedia('(prefers-reduced-motion:reduce)').matches, T = calm ? 1 : 900, TURN = calm ? 1 : 1500;
  const dist = Float32Array.from({ length: N * N }, (_, i) => Math.hypot(i % N - 31.5, (i / N | 0) - 31.5) / 44.6);
  const ease = k => k * k * (3 - 2 * k);
  let on = false, t0 = 0, raf = 0, idle = Date.now(), minute = -1;

  // Sans WebGL, Faucon.draw dessine le logo à plat : on lit cette image à la place du relief
  const flat = el('canvas'); flat.width = flat.height = N;
  function relief(o) {
    if (Faucon.ok) return Faucon.shade(N, o);
    Faucon.draw(flat, o); const d = flat.getContext('2d').getImageData(0, 0, N, N).data, l = new Float32Array(N * N), e = new Uint8Array(N * N);
    for (let i = 0; i < l.length; i++) { l[i] = d[i * 4 + 3] / 255; e[i] = d[i * 4 + 3] > 99 && Math.max(Math.abs(d[i * 4] - d[i * 4 + 1]), Math.abs(d[i * 4] - d[i * 4 + 2])) > 60 ? 1 : 0; }
    return { l, e };
  }
  function draw() {
    // Le faucon pivote jusqu'à sa pose pendant que les points gagnent les bords, puis plus rien ne bouge
    const p = clamp((performance.now() - t0) / TURN, 0, 1), q = 1 - (1 - p) ** 3, o = pose(), { l, e } = relief({ ...o, yaw: (o.yaw || 0) - (1 - q) * 1.5 });
    g.clearRect(0, 0, N * C, N * C);
    for (const eye of [0, 1]) {
      g.fillStyle = eye ? o.ac : '#EDEDED'; g.beginPath();
      for (let i = 0; i < N * N; i++) {
        if (e[i] !== eye) continue;
        const k = p < 1 ? ease(clamp(p * 1.8 - dist[i] * .8, 0, 1)) : 1, r = clamp(.65 + (eye ? 3.3 : l[i] > .02 ? (.3 + .7 * l[i]) * 3.3 : 0) * k, .65, 3.9);
        const x = (i % N) * C + 4, y = (i / N | 0) * C + 4; g.moveTo(x + r, y); g.arc(x, y, r, 0, 6.3);
      }
      g.fill();
    }
    raf = on && p < 1 ? requestAnimationFrame(draw) : 0;
  }

  function tick() {
    if (!on) { if (cfg.sleep && Date.now() - idle > cfg.sleep * 6e4 && !editing && [...document.querySelectorAll('.sheet')].every(s => s.hidden)) show(); return; }
    const d = new Date(), s = d.getSeconds();
    sg.clearRect(0, 0, 1204, 16);
    const [A, B] = [cfg.accent || '#F7B145', accent2 || cfg.accent || '#F7B145'].map(c => [1, 3, 5].map(i => parseInt(c.slice(i, i + 2), 16)));
    for (let i = 0; i < 60; i++) { sg.fillStyle = i <= s ? `rgb(${A.map((a, k) => a + (B[k] - a) * i / 59 | 0)})` : '#333'; sg.beginPath(); sg.arc(6 + i * 20.2, 8, i <= s ? 5 : 3, 0, 6.3); sg.fill(); }
    if (d.getMinutes() === minute) return; minute = d.getMinutes();
    const [a, b] = [String(d.getHours()).padStart(2, '0'), String(minute).padStart(2, '0')], c = $('zclock'); c.textContent = '';
    c.append(el('span', '', a[0]), el('span', '', a[1]), el('i', '', ':'), el('span', '', b[0]), el('span', '', b[1]));
    const day = d.toLocaleDateString('fr-FR', { weekday: 'long', day: 'numeric', month: 'long' }); setText($('zdate'), day[0].toUpperCase() + day.slice(1));
  }
  // Les autres personnes du salon : 8 ronds au plus, le dernier compte celles qui ne tiennent pas
  let crowd = '';
  function who(list) {
    const k = JSON.stringify(list.map(m => [m.id, m.name, m.avatar])), box = $('zwho');
    if (k !== crowd) {
      crowd = k; box.textContent = ''; const n = list.length > 8 ? 7 : 8;
      for (const m of list.slice(0, n)) { const a = face('span', m); a.ids = [m.id]; box.append(a); }
      if (list.length > n) { const a = el('span', 'av', '+' + (list.length - n)); a.ids = list.slice(n).map(m => m.id); box.append(a); }
    }
    talk();
  }
  // Contour sans transition : une seule image dessinée quand quelqu'un commence ou arrête de parler
  function talk() { if (!on) return; for (const a of $('zwho').children) a.classList.toggle('sp', dc.members.some(m => m.speaking && a.ids.includes(m.id))); }
  function info() {
    if (!on) return;
    const m = $('zmedia'); const voc = dc.st === 'ok' && dc.channel; setText(m.firstElementChild, media ? media.title || 'Sans titre' : voc ? voc.name : ''); setText(m.lastElementChild, media ? media.artist + (media.playing ? '' : media.artist ? ' · en pause' : 'En pause') : voc ? (n => n ? `En vocal avec ${n} personne${n > 1 ? 's' : ''}` : 'Seul dans le salon')(dc.members.filter(m => !m.self).length) : '');
    const T = $('ztemps'); T.textContent = '';
    if (sens) for (const [k, n] of [['cpu', 'CPU'], ['gpu', 'GPU']]) if (sens[k] && sens[k].temp != null) { const s = el('span', '', n); s.append(el('b', sens[k].temp >= HOT[k] ? 'hot' : '', sens[k].temp + '°')); T.append(s); }
    const v = dc.st === 'ok' && !!dc.channel; $('zvoice').hidden = !v; who(v ? dc.members.filter(m => !m.self) : []);
    if (v) for (const [id, n, o] of [['zmic', 'mic', dc.mute || dc.deaf], ['zdeaf', 'cans', dc.deaf]]) { $(id).classList.toggle('off', o); setIco($(id).firstElementChild, n + (o ? '0' : '')); $(id).setAttribute('aria-label', (o ? 'Rendre ' : 'Couper ') + (n === 'mic' ? 'le micro' : 'le casque')); }
  }
  /* Passage fluide : l'heure et le faucon de l'en-tête deviennent ceux de la veille, le reste s'efface et arrive en cascade.
     Le même jeu d'animations se lit à l'endroit, à l'envers, ou se retourne en route ; il disparaît une fois fini. */
  let anims = [];
  const E = 'cubic-bezier(.3,.7,.1,1)';
  function build() {
    const z = document.body.style.zoom || 1, box = e => { const b = e.getBoundingClientRect(); return { x: b.x / z, y: b.y / z, w: b.width / z, h: b.height / z }; };
    const A = (e, frames, at, len, easing = E) => { if (!e) return; const a = e.animate(frames, calm ? { duration: 1, fill: 'both' } : { delay: at, duration: len, endDelay: T - at - len, fill: 'both', easing }); anims.push(a); };
    // Du petit élément vers sa grande version, même centre
    const grow = (small, big, ratio) => {
      const a = box(small), b = box(big), k = ratio(a, b);
      A(small, [{ opacity: 1 }, { opacity: 0, offset: .02 }, { opacity: 0 }], 0, 200, 'linear');
      A(big, [{ transform: `translate(${a.x + a.w / 2 - (b.x + b.w * k / 2)}px,${a.y + a.h / 2 - (b.y + b.h * k / 2)}px) scale(${k})` }, { transform: 'none' }], 0, 780, 'cubic-bezier(.5,.05,.1,1)');
    };
    grow($('clock'), $('zclock'), () => 44 / 372); grow($('logo'), cv, (a, b) => a.h / b.h);
    const out = [...document.querySelectorAll(page ? '.graph .cd' : 'main .cd')];
    [$('pill'), $('tabs'), $('stats'), $('pinb'), $('openset')].forEach(e => A(e, [{ opacity: 1 }, { opacity: 0 }], 0, 220, 'ease-out'));
    out.forEach((e, i) => A(e, [{ opacity: 1, transform: 'none' }, { opacity: 0, transform: 'translateY(16px) scale(.985)' }], Math.min(i * 30, 150), 300, 'ease-in'));
    A(document.querySelector('.aim'), [{ opacity: 0, transform: 'scale(1.18)' }, { opacity: 1, transform: 'none' }], 260, 600);
    [document.querySelector('.zd'), $('zsec'), document.querySelector('.zb')].forEach((e, i) => A(e, [{ opacity: 0, transform: 'translateY(18px)' }, { opacity: 1, transform: 'none' }], 340 + i * 90, 380));
    const mine = anims; Promise.all(anims.map(a => a.finished)).then(() => { if (mine === anims) settle(); }, () => {});
  }
  function settle() {
    document.body.classList.toggle('zzz', on); if (!on) $('zz').hidden = true;
    const old = anims; anims = []; old.forEach(a => a.cancel());
  }
  function flow() {
    document.body.classList.toggle('zon', on);
    if (anims.length) { // retourné en route
      const mine = anims = anims.slice(); mine.forEach(a => { a.playbackRate = on ? 1 : -1.25; a.play(); });
      Promise.all(mine.map(a => a.finished)).then(() => { if (mine === anims) settle(); }, () => {});
    } else { document.body.classList.remove('zzz'); build(); if (!on) anims.forEach(a => { a.currentTime = calm ? 1 : T; a.playbackRate = -1.25; }); }
    corners(); if (!calm) ['xtr', 'xbl', 'xbr'].forEach(i => $(i).animate([{ opacity: 0 }, { opacity: 1 }], 400));
  }
  function show() {
    if (on) return; on = true; minute = -1; t0 = performance.now(); $('zz').hidden = false; tick(); info(); cancelAnimationFrame(raf); draw(); flow(); net();
  }
  function hide() { if (!on) return; on = false; idle = Date.now(); if (page) drawGraphs(); flow(); net(); }
  const paint = () => { if (on && !raf) draw(); };
  addEventListener('pointerdown', () => { idle = Date.now(); }, true);
  addEventListener('keydown', () => { idle = Date.now(); }, true);
  $('clock').onclick = show;
  // En veille, un appui n'importe où réveille, sans rien actionner dessous
  addEventListener('click', e => { if (on && !e.target.closest('#zvoice')) { e.stopPropagation(); hide(); } }, true);
  $('zmic').onclick = e => { e.stopPropagation(); $('bmic').click(); }; $('zdeaf').onclick = e => { e.stopPropagation(); $('bdeaf').click(); };
  document.querySelectorAll('#sleep button').forEach(b => b.onclick = () => { cfg.sleep = +b.dataset.v; post({ t: 'sleep', v: cfg.sleep }); opts(); });
  const opts = () => document.querySelectorAll('#sleep button').forEach(b => b.classList.toggle('on', +b.dataset.v === cfg.sleep));
  return { tick, info, talk, opts, paint, show, get on() { return on; } };
})();

let tt; function toast(m, bad, undo) { const t = $('toast'), u = $('undo'); t.firstElementChild.textContent = m; u.hidden = !undo; u.onclick = () => { t.hidden = true; undo(); }; t.className = 'm' + (bad ? ' bad' : ''); t.hidden = false; clearTimeout(tt); tt = setTimeout(() => t.hidden = true, 4000); }

/* ---- horloge ---- */
function tick() { Z.tick(); setText($('clock'), new Date().toLocaleTimeString('fr-FR', { hour: '2-digit', minute: '2-digit' })); if (media && media.playing) prog(); }
setInterval(tick, 1000); tick();

/* ---- EncoreTube ---- */
let et = null, fadeHold = 0;
const eq = v => post({ t: 'et', v });
const etHere = () => !!et && (!media || /encoretube/i.test(media.app));
const fadeS = slider((() => { const t = el('div', 'trk'); t.append(el('i'), el('u')); $('etfs').append(t); return t; })(), false, 24, v => { fadeHold = Date.now() + 1500; eq({ t: 'crossfade', v: v / 2 }); });
fadeS.paint = v => { const b = $('etfade').firstElementChild; b.textContent = v ? (v / 2).toLocaleString('fr-FR') : 'Non'; if (v) b.append(el('small', '', 's')); };
$('like').onclick = () => { if (!et || !et.id) return; if (!et.account) return toast('Connecte ton compte dans EncoreTube', true); et.liked = !et.liked; eq({ t: 'like', id: et.id, on: et.liked }); drawEt(); };
$('etopen').onclick = () => { $('etsheet').hidden = false; drawEt(true); };
// Volume propre à EncoreTube, indépendant de celui du mixeur ; absent avant EncoreTube 1.0.8
let volHold = 0;
const volS = slider((() => { const t = el('div', 'trk'); t.append(el('i'), el('u')); $('etv').append(t, el('span', 'pc')); return t; })(), false, 100, v => { volHold = Date.now() + 1200; eq({ t: 'volume', v }); });
volS.paint = v => { setText($('etv').lastElementChild, String(v)); $('etvi').setAttribute('href', v ? '#spk' : '#spk0'); };
const mmss = d => d ? (d / 60 | 0) + ':' + String(d % 60 | 0).padStart(2, '0') : '';
let etKey = '';
function drawEt(force) {
  const on = etHere(); $('mb').classList.toggle('etm', on);
  const vol = on && et.volume != null; $('etv').hidden = !vol; if (vol && Date.now() > volHold) volS.set(et.volume);
  const nx = on && et.next && et.next[0]; $('mnext').hidden = !nx; if (nx) setText($('mnext'), 'À suivre · ' + nx.title);
  $('like').classList.toggle('on', on && et.liked); $('like').setAttribute('aria-pressed', on && et.liked);
  if (!et) { if (!$('etsheet').hidden) { $('etsheet').hidden = true; toast('EncoreTube est fermé'); } return; }
  if ($('etsheet').hidden) return;
  if (Date.now() > fadeHold) fadeS.set(Math.round(et.crossfade * 2));
  setText($('etnote'), et.loading ? 'Ouverture de ' + et.loading + '…' : '');
  const key = JSON.stringify([et.next, et.playlists, et.loading]); if (key === etKey && !force) return; etKey = key;
  const N = $('etnext'), P = $('etpl'); N.textContent = P.textContent = '';
  for (const t of et.next) { const b = el('button'); b.append(el('b', '', t.title), el('em', '', mmss(t.dur)), el('span', '', t.artist)); b.onclick = () => eq({ t: 'jump', i: t.i, id: t.id }); N.append(b); }
  if (!et.next.length) N.append(el('p', 'hint', 'La file est vide. Lance une playlist.'));
  for (const p of [...(et.account ? [{ name: 'Titres likés', url: 'LM' }] : []), ...et.playlists]) {
    const r = el('div', 'etp' + (et.loading === p.name ? ' on' : '')), a = el('button'), s = el('button'); a.append(el('b', '', p.name)); s.append(ico('mix'));
    s.setAttribute('aria-label', 'Lire ' + p.name + ' en aléatoire'); a.onclick = () => eq({ t: 'playlist', url: p.url }); s.onclick = () => eq({ t: 'playlist', url: p.url, shuffle: true }); r.append(a, s); P.append(r);
  }
}

/* ---- lumières (Home Assistant) ---- */
const ha = v => post({ t: 'home', v });
const lightCol = l => l.rgb ? `rgb(${l.rgb.map(x => Math.max(x, 28))})` : '#FFD9A0';
let target = null, rows = new Map();
function runTile(t, i) {
  if (t.kind === 'sys' && t.val === 'lights') return openHome();
  if (t.kind !== 'ha') return post({ t: 'run', i });
  if (!home || home.st !== 'ok') return openHome();
  ha({ do: t.val.startsWith('scene.') ? 'scene' : 'toggle', id: t.val });
}
function openHome() { $('home').hidden = false; if (!home || home.st !== 'ok') { $('hurl').value = $('hurl').value || (cfg.home && cfg.home.url) || ''; post({ t: 'focus', v: true }); } drawHome(); }
function drawHome() {
  if ($('home').hidden) return;
  const ok = !!home && home.st === 'ok', away = !!home && home.st === 'closed'; $('homeok').hidden = !ok; $('homeset').hidden = ok;
  setText($('homest'), ok ? '' : away ? 'Home Assistant ne répond pas' : '');
  if (!ok) { setText($('hmsg'), home && home.st === 'error' ? home.msg : away ? 'Nouvel essai toutes les 5 secondes' : 'Relie Home Assistant une fois'); return; }
  const L = $('hlights'), seen = new Set();
  if (!home.lights.some(l => l.id === target)) target = home.lights[0] && home.lights[0].id;
  for (const l of home.lights) {
    seen.add(l.id); let r = rows.get(l.id);
    if (!r) {
      const e = el('div', 'lt'), tg = el('button', 'tg'), nb = el('button', 'nb'), t = el('div', 'trk'), pc = el('span', 'pc');
      tg.append(ico(l.icon || 'bulb')); tg.setAttribute('aria-label', 'Allumer ou éteindre ' + l.name); nb.append(el('b', '', l.name), el('span')); t.append(el('i'), el('u')); e.append(tg, nb, t, pc); L.append(e);
      // Les lampes Wi-Fi sont lentes : on espace les ordres pendant le glissement
      let wait = 0, last = null; const push = v => { last = v; if (wait) return; ha({ do: 'bri', id: l.id, v }); last = null; wait = setTimeout(() => { wait = 0; if (last != null) push(last); }, 260); };
      r = slider(t, false, 100, v => { e.classList.toggle('on', v > 0); push(v); }); r.paint = v => setText(pc, v ? v + '%' : '--'); r.el = e; r.nb = nb; rows.set(l.id, r);
      tg.onclick = () => ha({ do: 'toggle', id: l.id }); nb.onclick = () => { target = l.id; drawHome(); };
    }
    r.el.classList.toggle('on', l.on); r.el.classList.toggle('gone', !l.ok); r.el.classList.toggle('sel', l.id === target); r.el.style.setProperty('--c', l.on ? lightCol(l) : 'var(--mut)');
    setText(r.nb.lastElementChild, !l.ok ? 'Injoignable' : !l.on ? 'Éteint' : l.n && l.n[0] < l.n[1] ? `${l.n[0]} sur ${l.n[1]} allumée${l.n[0] > 1 ? 's' : ''}` : 'Allumé'); r.set(l.v); r.el.classList.toggle('part', !!l.n && l.on && l.n[0] < l.n[1]);
  }
  for (const [id, r] of rows) if (!seen.has(id)) { r.el.remove(); rows.delete(id); }
  setText($('htarget'), 'Couleur · ' + (home.lights.find(l => l.id === target) || {}).name);
  const S = $('hscenes'); if (S.childElementCount) return;
  const hit = b => { b.classList.add('hit'); setTimeout(() => b.classList.remove('hit'), 900); };
  for (const s of home.scenes) { const b = el('button'); b.append(ico(s.icon || 'bulb'), el('span', '', s.name)); b.onclick = () => { hit(b); ha({ do: 'scene', id: s.id }); }; S.append(b); }
  if (home.lights.length) { const b = el('button', 'pw'); b.append(ico('power'), el('span', '', 'Éteindre')); b.onclick = () => { const g = home.lights.find(l => l.n); for (const l of g ? [g] : home.lights.filter(l => l.on)) ha({ do: 'off', id: l.id }); }; S.append(b); }
  for (const [n, css, v] of [['Blanc très chaud', '#FFB46B', 2200], ['Blanc chaud', '#FFD6A5', 2900], ['Blanc neutre', '#FFF0DC', 4000], ['Blanc froid', '#DCE8FF', 6500], ['Rouge', '#FF1E1E'], ['Orange', '#FF6A00'], ['Vert', '#1EE05A'], ['Cyan', '#00D5E0'], ['Bleu', '#1E5BFF'], ['Violet', '#8A2BFF'], ['Rose', '#FF2FA8'], ['Couleur de Kestrel', 'var(--ac)']]) {
    const b = el('button'); b.style.backgroundColor = css; b.setAttribute('aria-label', n);
    b.onclick = () => ha(v ? { do: 'white', id: target, v } : { do: 'rgb', id: target, v: [1, 3, 5].map(i => parseInt((css[0] === '#' ? css : cfg.accent || '#F7B145').slice(i, i + 2), 16)) }); $('hcolors').append(b);
  }
}
$('hprof').onclick = () => post({ t: 'home_profile' });
$('hlink').onclick = () => { const url = $('hurl').value.trim(), token = $('htok').value.trim(); if (!url || token.length < 40) return toast('Il faut l’adresse et le jeton complet', true); $('htok').value = ''; setText($('hmsg'), 'Connexion…'); post({ t: 'home_link', url, token }); };

/* ---- capteurs ---- */
const HOT = { cpu: 95, gpu: 87 }, hist = { cpu: [], gpu: [], ram: [] };
const go = b => (b / 2 ** 30).toFixed(1).replace('.', ',') + ' Go', rpm = n => n == null ? 'indisponible' : n ? n.toLocaleString('fr-FR') + ' tr/min' : 'à l’arrêt';
let sens = null;
function drawStats(d) {
  sens = d;
  for (const k in hist) { const o = d[k]; if (!o) continue; hist[k].push(k === 'ram' ? o.load : o.temp); if (hist[k].length > 60) hist[k].shift(); }
  const S = $('stats'); S.textContent = '';
  for (const [k, n] of [['cpu', 'CPU'], ['gpu', 'GPU'], ['ram', 'RAM']]) {
    const o = d[k]; if (!o) continue; const s = el('span', '', n);
    if (o.temp != null) s.append(el('b', o.temp >= HOT[k] ? 'hot' : '', o.temp + '°'));
    if (k === 'ram') s.append(el('b', '', o.load + '%'));
    S.append(s);
  }
  if (!$('sens').hidden) drawSens();
  corners(); graphs(d);
  Z.info();
}
function drawSens() {
  const G = $('sensors'); G.textContent = ''; if (!sens) return;
  const col = (k, title, val, unit, rows) => {
    const c = el('div'), t = el('div', 'tp' + (sens[k].temp >= HOT[k] ? ' hot' : ''), val == null ? '--' : String(val)); t.append(el('small', '', unit));
    const g = document.createElementNS(NS, 'svg'), p = document.createElementNS(NS, 'polyline'); g.setAttribute('viewBox', '0 0 59 100'); g.setAttribute('preserveAspectRatio', 'none');
    const h = hist[k]; p.setAttribute('points', h.map((v, i) => v == null ? '' : `${59 - h.length + 1 + i},${98 - clamp(v, 0, 100) * .96}`).join(' ')); g.append(p);
    const l = el('dl'); for (const [a, b] of rows) l.append(el('dt', '', a), el('dd', '', b));
    c.append(el('h3', '', title), t, g, l); G.append(c);
  };
  const pc = v => v == null ? '--' : v + ' %', { cpu, gpu, ram } = sens;
  col('cpu', 'Processeur', cpu.temp, '°C', [['Charge', pc(cpu.load)], ['Ventilateur', rpm(cpu.fan)]]);
  if (gpu) col('gpu', 'Carte graphique', gpu.temp, '°C', [['Charge', pc(gpu.load)], ['Ventilateur', rpm(gpu.fan)], ['Puissance', gpu.watt == null ? '--' : gpu.watt + ' W' + (gpu.limit ? ' / ' + gpu.limit + ' max' : '')], ['Mémoire vidéo', gpu.total ? go(gpu.used) + ' / ' + go(gpu.total) : '--']]);
  col('ram', 'Mémoire', ram.load, '%', [['Utilisée', go(ram.used)], ['Totale', go(ram.total)]]);
}
/* ---- deuxième page : graphiques des 5 dernières minutes, un relevé toutes les 2 secondes ---- */
const GN = 150, GB = 6, ghz = v => (v / 1000).toFixed(2).replace('.', ','), mil = v => v.toLocaleString('fr-FR');
// titre, unité, bas et haut de l'échelle, repères, courbes : [nom, couleur, valeur, texte, seuil rouge]
const GDEF = [
  ['Températures', '°C', 30, 105, [40, 60, 80, 100], [['CPU', '--ac', d => d.cpu.temp, String, HOT.cpu], ['GPU', '--fg', d => d.gpu && d.gpu.temp, String, HOT.gpu]]],
  ['Utilisation', '%', 0, 100, [25, 50, 75], [['CPU', '--ac', d => d.cpu.load, String], ['GPU', '--fg', d => d.gpu && d.gpu.load, String]]],
  ['Puissance', 'W', 0, 180, [50, 100, 150], [['CPU', '--ac', d => d.cpu.watt, String], ['GPU', '--fg', d => d.gpu && d.gpu.watt, String]]],
  ['SSD', '°C', 20, 90, 0, [['', '', d => d.ssd, String, 80]]],
  ['Ventilo CPU', 'tr/min', 0, 7000, 0, [['', '', d => d.cpu.fan, mil]]],
  ['Ventilo GPU', 'tr/min', 0, 7000, 0, [['', '', d => d.gpu && d.gpu.fan, mil]]],
  ['Fréq. CPU', 'GHz', 0, 5500, 0, [['', '', d => d.cpu.mhz, ghz]]],
  ['Fréq. GPU', 'GHz', 0, 3200, 0, [['', '', d => d.gpu && d.gpu.mhz, ghz]]],
  ['Mémoire', '%', 0, 100, 0, [['', '', d => d.ram.load, String]]],
  ['Vidéo', '%', 0, 100, 0, [['', '', d => d.gpu && d.gpu.total ? Math.round(d.gpu.used * 100 / d.gpu.total) : null, String]]],
  ['Ping', 'ms', 0, 150, 0, [['', '', d => d.net && d.net.ping, String, 100]]],
  ['Débit', 'Mb/s', 0, 0, 0, [['', '', d => d.net && d.net.down, v => v < 10 ? v.toFixed(1).replace('.', ',') : String(Math.round(v))]]]
].map(([title, unit, lo, hi, marks, lines], i) => {
  const big = i < 3, G = $('graph'); if (!i) G.append(el('div', 'gl'), el('div', 'gs'));
  const c = el('div', 'cd'), h = el('h1'), note = el('em'), V = el('div', 'gv'), p = el('div', 'gp'), s = document.createElementNS(NS, 'svg');
  s.setAttribute('viewBox', big ? `0 0 ${GN - 1} 100` : `0 0 ${GN / GB * 10 - 2} 100`); s.setAttribute('preserveAspectRatio', 'none');
  h.append(el('u', '', `[${String(i + 1).padStart(2, '0')}]`), el('span', '', title)); if (big) h.append(el('i'), note);
  for (const m of marks || []) { const u = el('u', '', String(m)); u.style.top = 100 - (m - lo) * 100 / (hi - lo) + '%'; p.append(u); }
  const shape = css => { const e = document.createElementNS(NS, 'path'); e.style.cssText = css; s.append(e); return e; };
  const L = lines.map(([name, col, get, fmt, hot], k) => {
    const v = el('b'), w = el('div'); if (big) { const n = el('span', '', name); n.style.setProperty('--k', `var(${col})`); w.append(n); } w.append(v); V.append(w);
    return { get, fmt, hot, v, h: [], area: big && !k && shape('fill:var(--ac);fill-opacity:.08'), path: shape(big ? `fill:none;stroke:var(${col});stroke-width:2;stroke-linejoin:round` : 'fill:rgba(237,237,237,.45)'), now: !big && shape('fill:var(--ac)') };
  });
  if (big) s.append(L[0].path);
  p.append(s); c.append(h, V, p); G.children[big ? 0 : 1].append(c); return { unit, lo, hi, L, note, big };
});
let seq = 0; // relevés reçus : garde les barres en place, seule la dernière bouge
function graphs(d) {
  seq++; for (const g of GDEF) for (const l of g.L) { const v = l.get(d); l.h.push(v == null ? null : v); if (l.h.length > GN) l.h.shift(); }
  if (!$('graph').hidden && !Z.on) drawGraphs();
}
function drawGraphs() {
  if (!sens) return;
  for (const g of GDEF) for (const l of g.L) {
    if (g.unit === 'Mb/s') g.hi = Math.max(10, ...l.h); // l'échelle du débit suit le plus haut relevé
    const n = l.h.length, v = l.h[n - 1], pct = v => clamp((v - g.lo) * 100 / (g.hi - g.lo), 0, 100);
    l.v.textContent = v == null ? '--' : l.fmt(v); if (v != null) l.v.append(el('small', '', g.unit)); l.v.classList.toggle('hot', !!l.hot && v >= l.hot);
    if (g.big) {
      let s = '', a = '', x0 = -1; const close = i => { if (x0 >= 0) a += `L${i},100L${x0},100Z`; x0 = -1; };
      l.h.forEach((v, i) => { const x = GN - n + i; if (v == null) return close(x - 1); const pt = `${x0 < 0 ? 'M' : 'L'}${x},${(100 - pct(v)).toFixed(1)}`; if (x0 < 0) x0 = x; s += pt; a += pt; }); close(GN - 1);
      l.path.setAttribute('d', s); if (l.area) l.area.setAttribute('d', a);
    } else {
      // Barres de 12 secondes ; la dernière, en cours, porte l'accent
      const last = Math.floor((seq - 1) / GB), B = new Map(); l.h.forEach((v, i) => { if (v == null) return; const k = Math.floor((seq - n + i) / GB), b = B.get(k) || [0, 0]; b[0] += v; b[1]++; B.set(k, b); });
      let s = ''; l.now.setAttribute('d', ''); for (const [k, [t, c]] of B) { const x = (GN / GB - 1 - last + k) * 10, y = 100 - Math.max(2, pct(t / c)); if (x < 0) continue; const d = `M${x},100V${y.toFixed(1)}h8V100Z`; if (k === last) l.now.setAttribute('d', d); else s += d; }
      l.path.setAttribute('d', s);
    }
  }
  const b = sens.gpu && sens.gpu.brake, n = GDEF[2].note; setText(GDEF[0].note, '5 min'); setText(GDEF[1].note, '5 min');
  setText(n, b === 'chaleur' ? 'GPU bridé par la chaleur' : b ? 'GPU à sa limite' : '5 min'); n.classList.toggle('hot', b === 'chaleur');
}
let page = 0, swipe = null, swiped = 0;
// Le ping n'est mesuré que si la page des graphiques est à l'écran
const net = () => post({ t: 'net', v: page === 1 && !Z.on && !document.hidden });
document.addEventListener('visibilitychange', net);
function goPage(p) {
  p = clamp(p, 0, 1); if (p === page) return;
  const [a, b] = [document.querySelector('main'), $('graph')], n = p ? b : a; page = p; a.hidden = !!p; b.hidden = !p;
  n.classList.remove('inl', 'inr'); n.classList.add(p ? 'inr' : 'inl'); [...$('tabs').children].forEach((x, i) => x.classList.toggle('on', i === p)); if (p) drawGraphs(); corners(); net();
}
[...$('tabs').children].forEach((b, i) => b.onclick = () => goPage(i));
const bar = document.querySelector('.bar');
bar.addEventListener('pointerdown', e => { swipe = { x: e.clientX, y: e.clientY }; });
addEventListener('pointerup', e => {
  if (!swipe) return; const x = e.clientX - swipe.x, y = e.clientY - swipe.y; swipe = null;
  if (Math.abs(x) > 60 && Math.abs(x) > 2 * Math.abs(y)) { swiped = Date.now(); goPage(page + (x < 0 ? 1 : -1)); }
});
addEventListener('pointercancel', () => { swipe = null; });
// Un glissement parti d'un bouton de la barre (onglets, réglages) ne doit pas l'actionner
bar.addEventListener('click', e => { if (Date.now() - swiped < 400) { e.stopPropagation(); e.preventDefault(); } }, true);
$('stats').onclick = () => { $('sens').hidden = false; drawSens(); };

/* ---- messages du moteur ---- */
const H = {
  audio: d => { audio = d; drawAudio(); }, discord: d => { const a = dc; dc = d; drawDc(); Z.info(); moves(a, d); }, media: d => { media = d; drawMedia(); drawEt(); Z.info(); }, cfg: d => { cfg = d; drawCfg(); hello(); },
  speak: d => { const s = mem.get(d.id); if (s) s.row.classList.toggle('sp', d.on); const m = (dc.members || []).find(m => m.id === d.id); if (m) m.speaking = d.on; Z.talk(); },
  icon: d => { icons[d.id] = d.src; if (d.id.startsWith('tile:')) drawTiles(); else drawAudio(); },
  apps: d => { apps = d; if (!$('ed').hidden) drawList(); }, toast: d => toast(d.msg, d.bad),
  pc: d => { pc = d; if (cfg.rgb && !picking) setAccent(d[0], d[1]); },
  et: d => { const n = et && et.note; et = d; if (d && d.note && d.note !== n) toast('EncoreTube : ' + d.note, true); drawEt(); },
  home: d => {
    if (d.st === 'toast') return toast('Home Assistant : ' + d.msg, true);
    const was = home && home.st; home = d; if (was !== 'ok' && d.st === 'ok' && !$('home').hidden) post({ t: 'focus', v: false });
    drawHome(); if (!editing) drawTiles();
  },
  stats: drawStats
};
// Quelqu'un rejoint ou quitte le salon où l'on est déjà : un message bref
function moves(a, d) {
  if (a.st !== 'ok' || d.st !== 'ok' || !a.channel || !d.channel || a.channel.id !== d.channel.id || !a.members.some(m => m.self)) return;
  const diff = (x, y) => x.filter(m => !m.self && !y.some(o => o.id === m.id)).map(m => m.name).join(', '), inn = diff(d.members, a.members), out = diff(a.members, d.members);
  if (inn) toast(inn + ' a rejoint ' + d.channel.name); else if (out) toast(out + ' a quitté ' + d.channel.name);
}
window.K = (t, d) => H[t](d);
// L'intro part une fois l'accent connu, le temps que les premiers messages remplissent la page
let met = false;
function hello() { if (met) return; met = true; setTimeout(() => { if (window.Intro) Intro.play({ ac: cfg.accent }); document.body.classList.remove('boot'); }, 120); }
addEventListener('contextmenu', e => e.preventDefault());
// Après chaque appui, le moteur rend le clavier à la fenêtre d'avant (le jeu)
addEventListener('pointerup', () => { if (![...document.querySelectorAll('#set,#ed,#home')].some(s => !s.hidden)) post({ t: 'touch' }); });
drawDc(); post({ t: 'ready' });
