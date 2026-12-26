'use strict';
/* Intro « verrouillage de cible ». Intro.play({ac, onReveal, onDone}) ; vitesse (essais) ralentit tout.
   Une animation maîtresse sert d'horloge ; tout est en WAAPI (rien ne reste en style en ligne), le canvas suit la même horloge. */
window.Intro = (() => {
  const L = 1920, H = 720, E = 'cubic-bezier(.2,.75,.2,1)', IO = 'cubic-bezier(.65,0,.2,1)', IN = 'cubic-bezier(.6,0,.9,.4)';
  const T = { verrou: 1300, glisse: 1470, titre: 1720, sortie: 3920, ouvre: 4180, pose: 4880, fin: 5500 };
  const VX = 1500, VY = 360, R = 214;                 // viseur : centre et demi-côté
  const FW = 440, FH = FW * 62 / 72, M = 1.35;         // faucon à l'écran, marge du canvas (pièces éclatées)
  const TX = 150, TW = 1010, TH = 262;                          // bloc titre : gauche, largeur, demi-hauteur
  const NS = 'http://www.w3.org/2000/svg';
  const borne = v => Math.min(1, Math.max(0, v)), doux = v => 1 - Math.pow(1 - borne(v), 3);
  let actif = null;

  function el(p, cls, st, txt) { const e = document.createElement('div'); e.className = cls; Object.assign(e.style, st); if (txt) e.append(...[].concat(txt)); p.append(e); return e; }
  function svg(p, cls, w, h, html) { const s = document.createElementNS(NS, 'svg'); s.setAttribute('class', cls); s.setAttribute('width', w); s.setAttribute('height', h); s.innerHTML = html; p.append(s); return s; }
  const acc = s => { const i = document.createElement('i'); i.textContent = s; return i; };

  /* ---- faucon : 3D si disponible, sinon le logo de la page, pièces séparées ---- */
  let pieces = null;
  function dessine(cv, o) {
    const F = window.Faucon;
    if (F && F.ok !== false && F.draw) { F.draw(cv, o); return; }
    const c = cv.getContext('2d'), w = cv.width, h = cv.height;
    c.setTransform(1, 0, 0, 1, 0, 0); c.clearRect(0, 0, w, h);
    if (!pieces) {
      const d = q => { const e = document.querySelector(q); return e ? e.getAttribute('d') : ''; };
      pieces = d('.lg-body').split(/(?<=Z)/i).filter(s => s.trim()).map(s => {
        const n = s.match(/-?[\d.]+/g).map(Number), x = n.filter((_, i) => !(i % 2)), y = n.filter((_, i) => i % 2), m = a => a.reduce((p, v) => p + v, 0) / a.length;
        return [new Path2D(s), m(x) - 672, m(y) - 574];
      });
      pieces.oeil = new Path2D(d('.lg-eye'));
    }
    const k = Math.min(w / 1345, h / 1148) * (o.scale || 1), dy = o.yaw - (pose().yaw || 0);
    c.setTransform(k * Math.cos(dy), k * Math.sin(dy) * .12, 0, k, w / 2, h / 2); c.translate(-672, -574);
    c.fillStyle = '#EDEDED';
    for (const [p, x, y] of pieces) { c.save(); c.globalAlpha = o.light * (1 - o.part * .75); c.translate(x * o.part * .8, y * o.part * .8); c.fill(p); c.restore(); }
    c.globalAlpha = o.eye; c.fillStyle = o.ac; c.fill(pieces.oeil); c.globalAlpha = 1;
  }
  const pose = () => (window.Faucon && window.Faucon.pose) || { yaw: 0, pitch: 0, roll: 0 };

  function play(opt = {}) {
    if (actif) return;
    const v = opt.vitesse || 1, court = matchMedia('(prefers-reduced-motion: reduce)').matches;
    let ac = opt.ac || getComputedStyle(document.documentElement).getPropertyValue('--ac').trim() || '#F7B145';
    const anims = [], appel = f => { try { f && f(); } catch (e) { console.error(e); } };
    let raf = 0, garde = 0, maitre = null, revele = false, saute = false, fini = false;
    const calque = document.createElement('div'); calque.id = 'intro'; calque.style.setProperty('--ac', ac); calque.setAttribute('aria-hidden', 'true');
    actif = calque;
    const anime = (e, kf, t, d, easing = E, fill = 'both') => { const a = e.animate(kf, { delay: t, duration: d, easing, fill }); a.playbackRate = v; anims.push(a); return a; };
    const montre = () => { if (!revele) { revele = true; appel(opt.onReveal); } };
    function fin() {
      if (fini) return; fini = true;
      cancelAnimationFrame(raf); clearTimeout(garde);
      montre(); for (const a of anims) { a.onfinish = null; a.cancel(); }
      calque.remove(); actif = null; appel(opt.onDone);
    }
    const veille = ms => { clearTimeout(garde); garde = setTimeout(fin, ms); }; // filet : fenêtre cachée, animation perdue
    function fondu(d) { montre(); const a = calque.animate([{ opacity: 1 }, { opacity: 0 }], { duration: d, fill: 'both' }); anims.push(a); a.onfinish = fin; veille(d + 400); }
    function passe() {
      if (saute || fini) return; saute = true;
      if (!maitre || !revele) { fondu(240); return; }
      const k = Math.max(v, (T.fin - maitre.currentTime) / 240); // déjà ouvert : on accélère la fin au lieu de couper
      for (const a of anims) a.playbackRate = k;
      veille(800);
    }
    for (const n of ['pointerdown', 'pointerup', 'pointermove', 'click', 'mousedown', 'mouseup', 'touchstart', 'touchend', 'wheel', 'contextmenu'])
      calque.addEventListener(n, e => { e.stopPropagation(); if (e.cancelable) e.preventDefault(); if (n === 'pointerdown') passe(); }, { passive: false });

    /* ---- décor ---- */
    const fond = el(calque, 'fo'), scene = el(calque, '', { inset: 0 });
    document.body.append(calque); veille(3000);

    function monte() {
      const grille = el(scene, 'gr');
      const ctx = document.createElement('canvas').getContext('2d'); ctx.font = '600 1000px Tektur, sans-serif';
      const m = s => ctx.measureText(s), cap = m('Z').actualBoundingBoxAscent / 1000;
      const boite = s => { const b = m(s); return { g: b.actualBoundingBoxLeft / 1000, l: (b.actualBoundingBoxLeft + b.actualBoundingBoxRight) / 1000 }; };
      const N1 = 'BIENVENUE', N2 = 'KESTREL', b1 = boite(N1), b2 = boite(N2), s1 = TW / b1.l, s2 = TW / b2.l, h1 = s1 * cap, h2 = s2 * cap;
      const haut = VY - TH, bas = VY + TH, jeu = (bas - haut - 40 - 46 - h1 - h2) / 3, y1 = haut + 40 + jeu + h1, y2 = y1 + jeu + h2;

      /* titre : BIENVENUE se décode, KESTREL est taillé en deux lames qui s'enclenchent */
      const x0 = TX + b1.g * s1;
      const t1 = svg(scene, 'bt', L, H, [...N1].map((_, i) => `<text x="${x0 + m(N1.slice(0, i)).width * s1 / 1000}" y="${y1}" font-size="${s1}"></text>`).join(''));
      const lettres = [...t1.children]; lettres.forEach((e, i) => {
        e.textContent = N1[i]; const w = m(N1[i]).width; // brouillage : seulement des glyphes de largeur voisine, rien ne se chevauche
        e.jeu = [...'ABCDEFGHJKLNPRSTUVXYZ0123456789'].filter(g => { const q = m(g).width / w; return q < 1.03 && q > .85; }); if (!e.jeu.length) e.jeu = [N1[i]];
      });
      const ya = y2 - h2 * .33, yb = y2 - h2 * .6, pente = (yb - ya) / TW, G = 60;            // la coupe, de gauche à droite
      const a0 = ya - pente * G, b0 = yb + pente * G, g = TX - G, d = TX + TW + G;
      const zone = [`polygon(${g}px ${y2 - h2 - G}px,${d}px ${y2 - h2 - G}px,${d}px ${b0}px,${g}px ${a0}px)`, `polygon(${g}px ${a0}px,${d}px ${b0}px,${d}px ${y2 + G}px,${g}px ${y2 + G}px)`];
      const txt = `<text x="${TX + b2.g * s2}" y="${y2}" font-size="${s2}">${N2}</text>`;
      const lames = zone.map((z, i) => {
        const e = el(scene, '', { inset: 0 }), c = el(e, '', { inset: 0, clipPath: z, transform: `translateY(${i ? 2.5 : -2.5}px)` });
        svg(c, 'bt', L, H, txt); const r = el(c, 'ro', { inset: 0, clipPath: 'polygon(0 0,0 0,0 0,0 0)' }); svg(r, 'bt', L, H, txt); e.reflet = r; return e;
      });
      const ang = Math.atan2(yb - ya, TW);
      const lame = el(scene, 'la', { left: TX - 24 + 'px', top: ya + pente * -24 - 1.5 + 'px', width: Math.hypot(TW + 48, (TW + 48) * pente) + 'px', transform: `rotate(${ang}rad) scaleX(0)` });
      const entete = el(scene, 'mo', { left: TX + 'px', top: haut - 2 + 'px', color: 'var(--fg2,#CFCFCF)' }, [acc('[//]'), '\u00a0 Kestrel']);
      const filet = el(scene, 'li', { left: TX + 142 + 'px', top: haut + 8 + 'px', width: TW - 142 + 'px', transformOrigin: '0 0' });
      const socle = el(scene, 'li', { left: TX + 'px', top: bas - 30 + 'px', width: TW + 'px', transformOrigin: '0 0' });
      const trait = el(scene, 'ac', { left: TX + 'px', top: bas - 31 + 'px', width: '120px', height: '3px', transformOrigin: '0 0' });
      const pied = el(scene, 'mo', { left: TX + 'px', top: bas - 18 + 'px' }, '[//\u00a0 Cible verrouillée]');
      const pied2 = el(scene, 'mo', { right: L - TX - TW + 'px', top: bas - 18 + 'px' }, 'Interface prête \u2731');

      /* viseur */
      const vis = el(scene, 'vi'), anneaux = svg(vis, 'an', 600, 600, '');
      const cercle = svg(vis, 'an', 600, 600, '<circle cx="300" cy="300" r="196" pathLength="1" stroke-dasharray="1" stroke="rgba(255,255,255,.2)" transform="rotate(-90 300 300)"/>');
      anneaux.innerHTML = '<circle cx="300" cy="300" r="252" stroke="rgba(255,255,255,.24)" stroke-dasharray="3 11"/>';
      const onde = svg(vis, 'an', 600, 600, '<circle cx="300" cy="300" r="196" stroke="var(--ac)" stroke-width="2"/>'); onde.style.opacity = 0;
      const croix = [[0, -R], [R, 0], [0, R], [-R, 0]].map(([x, y]) => svg(vis, '', 18, 18, '<path d="M9 0V18M0 9H18" stroke="#8C8C8C"/>')).map((s, i) => { const [x, y] = [[0, -R], [R, 0], [0, R], [-R, 0]][i]; s.style.left = x - 9 + 'px'; s.style.top = y - 9 + 'px'; return s; });
      const coins = [[-1, -1, 0], [1, -1, 90], [1, 1, 180], [-1, 1, 270]].map(([sx, sy, r]) => {
        const e = el(vis, '', { left: sx * (R - 18) + 'px', top: sy * (R - 18) + 'px' }), c = el(e, 'co', { left: 0, top: 0, transform: `rotate(${r}deg)` });
        const b = document.createElement('b'); b.style.opacity = 0; c.append(b); return Object.assign(e, { sx, sy, rouge: b });
      });

      /* faucon : x et y séparés, le trajet final fait une courbe */
      const fx = el(scene, 'fx'), fy = el(fx, 'fy'), cv = document.createElement('canvas');
      const cw = FW * M, ch = FH * M; Object.assign(cv.style, { left: -cw / 2 + 'px', top: -ch / 2 + 'px', width: cw + 'px', height: ch + 'px' }); fy.append(cv);
      const place = `translateX(${VX}px)`, hauteur = `translateY(${VY}px) scale(1)`; fx.style.transform = place; fy.style.transform = hauteur;
      const ech = calque.getBoundingClientRect().width / L || 1, net = ech * (devicePixelRatio || 1);
      let larg = 0; const taille = (k, exact) => {
        if (exact) { Object.assign(cv.style, { left: -exact.l / 2 + 'px', top: -FH / 2 + 'px', width: exact.l + 'px', height: FH + 'px' }); cv.width = exact.c.width; cv.height = exact.c.height; larg = 0; return; }
        const w = Math.round(cw * net * k); if (w !== larg) { larg = w; cv.width = w; cv.height = Math.round(ch * net * k); } };
      taille(1);
      const P = pose(), base = { yaw: 0, pitch: 0, roll: 0, ...P, ac, eye: 1, light: 1, part: 0, scale: 1 / M };
      dessine(cv, { ...base, light: 0, eye: 0 }); // chauffe WebGL avant de lancer l'horloge
      return { grille, t1, lettres, N1, lames, lame, ang, entete, filet, socle, trait, pied, pied2, vis, anneaux, cercle, onde, croix, coins, fx, fy, cv, taille, base, ech, place, hauteur, haut, bas, y2, h2, pente };
    }

    /* ---- l'interface apparaît (éléments lus à cet instant : leur contenu a pu changer pendant l'intro) ---- */
    function ouvre(s) {
      const pn = document.querySelector('.pn'), logo = document.getElementById('logo'), r0 = calque.getBoundingClientRect();
      const boite = e => { const r = e.getBoundingClientRect(); return { x: (r.left - r0.left) / s.ech, y: (r.top - r0.top) / s.ech, w: r.width / s.ech, h: r.height / s.ech }; };
      const vu = b => b.w > 0 && b.h > 0 && b.x < L && b.x + b.w > 0 && b.y < H && b.y + b.h > 0;
      const l = logo ? boite(logo) : { x: 924, y: 47, w: 72, h: 62 }, D = T.pose - T.ouvre, o = T.ouvre;
      const vif = getComputedStyle(document.documentElement).getPropertyValue('--ac').trim(); // l'accent a pu arriver ou changer pendant l'intro
      if (vif && vif !== ac) { s.base.ac = ac = vif; calque.style.setProperty('--ac', ac); }
      const p = pn ? boite(pn) : { x: 24, y: 42, w: 1872, h: 642 }, my = p.y + p.h / 2;
      if (pn) { fond.style.opacity = 0; } else anime(fond, [{ opacity: 1 }, { opacity: 0 }], 0, D);
      const vite = (e, kf, t, d, c) => anime(e, kf, t, d, c), rend = a => { a.onfinish = () => a.cancel(); }; // t relatif à l'ouverture ; l'interface est rendue dès que son mouvement finit
      if (pn) {
        rend(vite(pn, [{ clipPath: 'inset(50% 50% 50% 50% round 18px)', easing: IO }, { clipPath: 'inset(50% 0% 50% 0% round 18px)', offset: .34, easing: E }, { clipPath: 'inset(0% 0% 0% 0% round 18px)' }], 0, 760, 'linear'));
        let i = 0;
        for (const c of pn.querySelectorAll('.cd')) if (vu(boite(c))) rend(vite(c, [{ opacity: 0, transform: 'translateY(14px)' }, {}], 480 + 80 * Math.min(i++, 5), 420));
      }
      // les deux bords du panneau s'écartent d'un trait d'accent
      for (const y of [p.y, p.y + p.h]) {
        const b = el(calque, 'bo', { top: 0 }); scene.before(b); const c = `translateY(${my}px)`;
        vite(b, [{ transform: c + ' scaleX(0)', opacity: 1, easing: IO }, { transform: c + ' scaleX(1)', opacity: 1, offset: .34, easing: E }, { transform: `translateY(${y}px) scaleX(1)`, opacity: 0 }], 0, 760, 'linear');
      }
      [...document.querySelectorAll('.x')].forEach((x, i) => rend(vite(x, [{ opacity: 0 }, {}], 420 + 60 * i, 420, 'ease-out')));
      if (logo) vite(logo, [{ opacity: 0 }, { opacity: 0 }], 0, T.fin - o);
      // vol du faucon jusqu'au logo
      const k = l.h / FH; s.boite = l.w / k;
      vite(s.fx, [{ transform: s.place }, { transform: `translateX(${l.x + l.w / 2}px)` }], 0, D, 'cubic-bezier(.45,0,.15,1)');
      vite(s.fy, [{ transform: s.hauteur }, { transform: `translateY(${l.y + l.h / 2}px) scale(${k})` }], 0, D, 'cubic-bezier(.5,0,.1,1)');
      if (!logo) vite(s.cv, [{ opacity: 1 }, { opacity: 0 }], T.fin - o - 200, 200);
      // les coins du viseur deviennent ceux du panneau
      for (const c of s.coins) vite(c, [{ transform: 'none', opacity: 1 }, { opacity: 1, offset: .6 }, { transform: `translate(${(c.sx < 0 ? p.x : p.x + p.w) - VX - c.sx * R}px,${(c.sy < 0 ? p.y : p.y + p.h) - VY - c.sy * R}px)`, opacity: 0 }], 0, 760, IO);
      s.k = k; s.logo = logo && logo.width ? logo : null;
    }

    // Un court instant sous un cache presque opaque : titre et interface sont déjà tracés quand leur tour vient (sinon à-coups au premier passage)
    function chauffe(suite) {
      const cache = el(calque, 'fo', { opacity: .998 }), tmp = [...document.querySelectorAll('.pn,.pn .cd,.x')].map(e => {
        const k = e.matches('.pn') ? { clipPath: 'inset(9% 0% 9% 0% round 18px)' } : { opacity: .5, transform: 'translateY(5.3px)' }; return e.animate([k, k], { duration: 1e4 }); // mêmes effets qu'à l'ouverture
      });
      fond.style.opacity = .998;
      const fait = () => { for (const a of tmp) a.cancel(); fond.style.opacity = ''; cache.remove(); if (!fini && !saute) try { suite(); } catch (e) { console.error(e); fin(); } };
      let n = 0, t0 = 0; const attend = t => { t0 = t0 || t; if (++n > 3 && t - t0 > 60) fait(); else raf = requestAnimationFrame(attend); };
      raf = requestAnimationFrame(attend);
      anims.push(...tmp);
    }

    /* ---- partition ---- */
    function lance(s) {
      const A = anime, cx = L / 2 - VX, frappe = (e, t, d) => A(e, [{ clipPath: 'inset(0 100% 0 0)' }, { clipPath: 'inset(0 0% 0 0)' }], t, d, `steps(${e.textContent.length})`);
      const efface = (e, t) => A(e, [{ opacity: 1 }, { opacity: 0 }], t, 200, 'ease-in', 'forwards');
      maitre = A(calque, [{ opacity: 1 }, { opacity: 1 }], 0, T.fin);
      // 1. acquisition
      A(s.grille, [{ clipPath: 'circle(0px at 960px 360px)' }, { clipPath: 'circle(1040px at 960px 360px)' }], 0, 1300, 'cubic-bezier(.3,.3,.2,1)');
      A(s.grille, [{ opacity: 1 }, { opacity: 0 }], T.ouvre + 100, 600, 'ease', 'forwards');
      for (const c of s.coins) {
        A(c, [{ transform: `translate(${c.sx * (900 - R)}px,${c.sy * (324 - R)}px)`, opacity: 0 }, { opacity: 1, offset: .2 }, { transform: `translate(${c.sx * 16}px,${c.sy * 16}px)`, opacity: 1 }], 100, 980, IO, 'backwards');
        A(c, [{ transform: `translate(${c.sx * 16}px,${c.sy * 16}px)` }, { transform: `translate(${-c.sx * 8}px,${-c.sy * 8}px)`, offset: .45 }, { transform: 'none' }], 1080, 420, 'ease-in-out', 'none');
        A(c.rouge, [{ opacity: 0 }, { opacity: 1, offset: .2 }, { opacity: 1, offset: .5 }, { opacity: 0 }], T.verrou - 60, 700, 'linear');
      }
      A(s.cercle.firstChild, [{ strokeDashoffset: 1 }, { strokeDashoffset: 0 }], 300, 900, IO);
      A(s.anneaux, [{ opacity: 0, transform: 'rotate(-50deg) scale(1.12)' }, { opacity: 1, transform: 'rotate(0deg) scale(1)' }], 250, 1050);
      A(s.anneaux, [{ transform: 'rotate(0deg)' }, { transform: 'rotate(18deg)' }], 1300, T.fin - 1300, 'linear', 'forwards');
      s.croix.forEach((c, i) => A(c, [{ opacity: 0, transform: 'scale(2) rotate(90deg)' }, { opacity: 1, transform: 'none' }], 700 + 60 * i, 420));
      A(s.onde, [{ opacity: 0, transform: 'scale(.92)' }, { opacity: .9, offset: .12 }, { opacity: 0, transform: 'scale(1.3)' }], T.verrou, 620);
      // lignes de visée et libellés, de part et d'autre
      for (const g of [0, 1]) {
        const e = el(scene, 'li', { left: (g ? 1236 : 120) + 'px', top: '360px', width: '564px', transformOrigin: g ? '100% 0' : '0 0' });
        A(e, [{ transform: 'scaleX(0)' }, { transform: 'scaleX(1)' }], 250, 700, IO); A(e, [{ transform: 'scaleX(1)' }, { transform: 'scaleX(0)' }], T.glisse - 90, 300, IO, 'forwards');
        const t = el(scene, 'mo', g ? { right: '120px', top: '330px' } : { left: '120px', top: '330px' }, g ? [acc('[//'), '\u00a0 Verrouillage', acc(']')] : [acc('[//'), '\u00a0 Acquisition de la cible', acc(']')]);
        frappe(t, g ? 820 : 420, g ? 340 : 520); efface(t, T.glisse - 110);
      }
      // 2. le viseur glisse à droite, le titre s'installe
      A(s.vis, [{ transform: `translateX(${cx}px)` }, { transform: 'none' }], T.glisse, 820, IO);
      A(s.fx, [{ transform: `translateX(${L / 2}px)` }, { transform: s.place }], T.glisse, 820, IO, 'backwards');
      const t = T.titre;
      frappe(s.entete, t + 60, 260); frappe(s.pied, t + 620, 340); frappe(s.pied2, t + 760, 260);
      for (const [e, dt] of [[s.filet, 120], [s.socle, 260]]) A(e, [{ transform: 'scaleX(0)' }, { transform: 'scaleX(1)' }], t + dt, 720);
      A(s.trait, [{ transform: 'scaleX(0)' }, { transform: 'scaleX(1)' }], t + 560, 460);
      const rot = `rotate(${s.ang}rad)`, large = TW + 48;
      A(s.lame, [{ transform: rot + ' scaleX(0)', easing: IO }, { transform: rot + ' scaleX(1)', offset: .42 }, { transform: rot + ' scaleX(1)', offset: .55, easing: IO }, { transform: `${rot} translateX(${large}px) scaleX(0)` }], t, 900, 'linear');
      const bande = x => `polygon(${x}px 0px,${x + 130}px 0px,${x - 60}px 720px,${x - 190}px 720px)`;
      s.lames.forEach((e, i) => {
        const dx = i ? 64 : -64, off = `translate(${dx}px,${dx * s.pente}px)`, B = 'inset(0px 700px 0px 0px)', plein = 'inset(0px 0px 0px 0px)';
        // lame du haut : vient de la gauche ; lame du bas : de la droite
        A(e, [{ transform: off, clipPath: i ? 'inset(0px 0px 0px 1190px)' : 'inset(0px 1790px 0px 0px)' }, { transform: 'none', clipPath: i ? 'inset(0px 0px 0px 0px)' : 'inset(0px 0px 0px 0px)' }], t + 240, 620, E, 'backwards');
        A(e.reflet, [{ clipPath: bande(TX - 180) }, { clipPath: bande(TX + TW + 260) }], t + 960, 1000, 'cubic-bezier(.45,.1,.55,.9)', 'none');
        const fx = i ? -90 : 90;
        A(e, [{ transform: 'none', opacity: 1, clipPath: plein }, { transform: `translate(${fx}px,${fx * s.pente}px)`, opacity: 0, clipPath: i ? 'inset(0px 1700px 0px 0px)' : 'inset(0px 700px 0px 1100px)' }], T.sortie, 260, IN, 'forwards');
      });
      // 3. sortie
      A(s.t1, [{ clipPath: 'inset(0px 0px 0px 0px)' }, { clipPath: 'inset(0px 700px 0px 1200px)' }], T.sortie - 40, 260, IN, 'forwards');
      for (const e of [s.entete, s.pied, s.pied2]) efface(e, T.sortie - 80);
      for (const e of [s.filet, s.socle, s.trait]) A(e, [{ transform: 'scaleX(1)' }, { transform: 'scaleX(0)' }], T.sortie - 40, 280, IN, 'forwards');
      for (const e of [...s.croix, s.cercle, s.anneaux]) A(e, [{ opacity: 1 }, { opacity: 0 }], T.sortie, 260, 'ease-in', 'forwards');

      /* ---- horloge du canvas et du décodage ---- */
      const n = s.lettres.length; let decode = false;
      const pas = () => {
        if (fini) return;
        try {
          const c = maitre.currentTime || 0;
          if (c >= T.fin) return fin();
          if (!revele && !saute && c >= T.ouvre) { ouvre(s); montre(); }
          if (!decode) { decode = c > t + 1000; for (let i = 0; i < n; i++) {
            const q = c - t - 60 - i * 48, e = s.lettres[i], ch = q < 0 ? '' : q > 210 ? s.N1[i] : e.jeu[(Math.floor(q / 52) * 5 + i * 7) % e.jeu.length];
            if (e.textContent !== ch) e.textContent = ch; const f = q > 300 ? '' : q > 210 ? 'var(--ac)' : '#4A4A4A'; if (e.style.fill !== f) e.style.fill = f;
          } }
          const o = { ...s.base }, a = doux((c - 180) / 1050), g = borne((c - T.glisse) / 820), vol = borne((c - T.ouvre) / (T.pose - T.ouvre)), h = borne((c - 2340) / 500) * (1 - borne((c - T.sortie + 100) / 400));
          o.part = 1 - a; o.light = borne((c - 180) / 650); o.eye = borne((c - T.verrou) / 160);
          o.yaw += (1 - a) * -1.3 + Math.sin(g * Math.PI) * .5 + h * Math.sin((c - 2340) / 520) * .1 - Math.sin(vol * vol * (3 - 2 * vol) * Math.PI) * .6;
          o.pitch += (1 - a) * .25;
          if (revele && s.k) { if (vol < 1) s.taille(vol > .55 ? Math.min(1, s.k * 2) : 1); else if (!s.pose && s.logo) { s.taille(0, { c: s.logo, l: s.boite }); o.scale = 1; } } // moins de pixels en rapetissant : pas de scintillement
          if (c > 170 && !(vol >= 1 && s.pose)) { dessine(s.cv, o); s.pose = vol >= 1; }
        } catch (e) { console.error(e); return fin(); }
        raf = requestAnimationFrame(pas);
      };
      pas(); if (!fini) veille(T.fin / v + 1500);
    }

    const police = document.fonts ? Promise.race([Promise.all([document.fonts.load('600 100px Tektur', 'BIENVENUE KESTREL'), document.fonts.load('400 16px JBM')]), new Promise(r => setTimeout(r, 500))]) : Promise.resolve();
    police.catch(() => {}).then(() => {
      if (fini || saute) return;
      const s = monte();
      if (!court) return chauffe(() => lance(s));
      dessine(s.cv, s.base); anime(scene, [{ opacity: 0 }, { opacity: 1 }], 0, 220, 'ease'); // mouvement réduit : simple fondu
      const a = anime(fond, [{ opacity: 1 }, { opacity: 1 }], 0, 800); a.onfinish = () => { if (!saute) fondu(260); };
    }).catch(e => { console.error(e); fin(); });
  }
  return { play };
})();
