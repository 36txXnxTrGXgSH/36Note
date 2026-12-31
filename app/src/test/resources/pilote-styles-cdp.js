/*
 * Menu « Styles » (1.27) dans un vrai Chromium, piloté par le protocole DevTools (CDP) — sans
 * Playwright : Node 22+ (WebSocket intégré) et un Chromium sans tête suffisent. Lancé par
 * StylesNavigateurTest sur le vrai serveur Kotlin ; vraies touches et vrais clics (Input.*).
 *
 * Vérifie : Tab dans un bloc de code (quatre espaces) ; « Effacer les styles » curseur replié
 * dans un bloc de code (tout le bloc, et UNE seule annulation remet tout) ; copie d'un texte en
 * majuscules d'affichage ; Surligneur et Petit dans une cellule (cochés, second appui retire).
 *
 * Usage : node pilote-styles-cdp.js <port> <code> <chromium>. Sortie : lignes « CLE: valeur ».
 */
'use strict';
const { spawn } = require('child_process');
const os = require('os');
const path = require('path');
const fs = require('fs');

const [port, code, chromium] = process.argv.slice(2);
const base = 'http://127.0.0.1:' + port;
const profil = fs.mkdtempSync(path.join(os.tmpdir(), 'cdp36-'));
const nav = spawn(chromium, ['--headless', '--remote-debugging-port=0', '--user-data-dir=' + profil,
  '--no-first-run', '--window-size=1280,900', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] });

function urlWs() {
  return new Promise((ok, ko) => {
    let tampon = '';
    nav.stderr.on('data', (d) => {
      tampon += d.toString();
      const m = tampon.match(/DevTools listening on (ws:\/\/\S+)/);
      if (m) ok(m[1]);
    });
    setTimeout(() => ko(new Error('Chromium muet')), 60000);
  });
}

let ws; let n = 0; const attente = new Map(); let session = null;
const soucis = [];
function envoyer(methode, params, sansSession) {
  const id = ++n;
  const msg = { id, method: methode, params: params || {} };
  if (session && !sansSession) msg.sessionId = session;
  ws.send(JSON.stringify(msg));
  return new Promise((ok, ko) => attente.set(id, { ok, ko }));
}
async function evaluer(expr) {
  const r = await envoyer('Runtime.evaluate', { expression: expr, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error('JS : ' + JSON.stringify(r.exceptionDetails).slice(0, 400));
  return r.result.value;
}
const pause = (ms) => new Promise((ok) => setTimeout(ok, ms));
async function attendre(expr, ms) {
  // Délai allongé : il ne sert qu'en cas d'échec, ou sur un PC très occupé.
  const fin = Date.now() + 4 * (ms || 10000);
  while (Date.now() < fin) {
    try { if (await evaluer(expr)) return true; } catch (e) { /* page en cours */ }
    await pause(100);
  }
  throw new Error('Délai dépassé : ' + expr);
}
/** Mise en forme de la première cellule, une fois `voulue` ; telle quelle si elle ne le devient pas. */
async function portions(voulue) {
  const lire = () => evaluer(`((note.blocs.find((b) => b.type === 'TABLE').table.cellSpans || {})['0:0'] || [])`);
  const fin = Date.now() + 20000;
  let vues = await lire();
  while (!voulue(vues) && Date.now() < fin) {
    await pause(100);
    vues = await lire();
  }
  return vues;
}
async function touche(key, codeTouche, vk, modifiers, texte) {
  const type = texte ? 'keyDown' : 'rawKeyDown';
  await envoyer('Input.dispatchKeyEvent', { type, key, code: codeTouche, windowsVirtualKeyCode: vk, modifiers: modifiers || 0, text: texte });
  await envoyer('Input.dispatchKeyEvent', { type: 'keyUp', key, code: codeTouche, windowsVirtualKeyCode: vk, modifiers: modifiers || 0 });
}
async function clic(x, y) {
  await envoyer('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y });
  await envoyer('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: 'left', clickCount: 1 });
  await envoyer('Input.dispatchMouseEvent', { type: 'mouseReleased', x, y, button: 'left', clickCount: 1 });
}
/** Place le curseur dans la ligne `<p>` dont le texte vaut [texte], au décalage [d]. */
function curseurDans(texte, d) {
  return evaluer(`(() => {
    const p = Array.from(document.querySelectorAll('#word [contenteditable=true] > p')).find((x) => x.textContent === ${JSON.stringify(texte)});
    if (!p) return false;
    p.closest('[contenteditable=true]').focus();
    const w = document.createTreeWalker(p, NodeFilter.SHOW_TEXT);
    let reste = ${d}; let t; let noeud = null; let o = 0;
    while ((t = w.nextNode())) { if (reste <= t.nodeValue.length) { noeud = t; o = reste; break; } reste -= t.nodeValue.length; }
    const r = document.createRange(); r.setStart(noeud, o); r.collapse(true);
    const s = getSelection(); s.removeAllRanges(); s.addRange(r);
    document.dispatchEvent(new Event('selectionchange'));
    return true;
  })()`);
}
const enregistre = () => attendre(`document.getElementById('sauvegarde').textContent === 'Enregistré'`, 10000);
const lignes = () => evaluer(`JSON.stringify(Array.from(document.querySelectorAll('#word [contenteditable=true] > p')).map((p) => [p.textContent, p.dataset.st || '', p.dataset.bloc]))`);

(async () => {
  try {
    ws = new WebSocket(await urlWs());
    await new Promise((ok) => ws.addEventListener('open', ok));
    ws.addEventListener('message', (m) => {
      const msg = JSON.parse(m.data);
      if (msg.id && attente.has(msg.id)) {
        const a = attente.get(msg.id); attente.delete(msg.id);
        if (msg.error) a.ko(new Error(JSON.stringify(msg.error))); else a.ok(msg.result);
      } else if (msg.method === 'Runtime.exceptionThrown') {
        soucis.push('JS: ' + JSON.stringify(msg.params.exceptionDetails).slice(0, 300));
      } else if (msg.method === 'Runtime.consoleAPICalled' && msg.params.type === 'error') {
        soucis.push('CONSOLE: ' + JSON.stringify(msg.params.args).slice(0, 300));
      }
    });
    const { targetId } = await envoyer('Target.createTarget', { url: 'about:blank' }, true);
    session = (await envoyer('Target.attachToTarget', { targetId, flatten: true }, true)).sessionId;
    await envoyer('Runtime.enable');
    await envoyer('Page.enable');
    await envoyer('Page.navigate', { url: base + '/' });
    await attendre(`!!document.getElementById('code') && document.readyState === 'complete'`, 15000);
    await evaluer(`(() => { const c = document.getElementById('code'); c.value = ${JSON.stringify(code)}; c.dispatchEvent(new Event('input', { bubbles: true })); document.getElementById('connecter').click(); return true; })()`);
    await attendre(`document.querySelectorAll('#liste .ligne').length > 0`, 15000);
    await evaluer(`(() => { const l = Array.from(document.querySelectorAll('#liste .ligne')).find((x) => x.textContent.includes('Styles')); l.click(); return true; })()`);
    await attendre(`document.querySelectorAll('#word [contenteditable=true] > p').length > 0`, 10000);
    await pause(300);
    console.log('LIGNES0: ' + await lignes());

    // 1. Tab dans un bloc de code : quatre espaces.
    await curseurDans('fin', 3);
    await touche('Tab', 'Tab', 9, 0);
    await pause(200);
    console.log('TAB: ' + JSON.stringify(await evaluer(`Array.from(document.querySelectorAll('#word [contenteditable=true] > p')).map((p) => p.textContent).find((t) => t.startsWith('fin'))`)));
    await enregistre();

    // 2. Effacer les styles, curseur replié dans « deux » : tout le bloc de code perd son style.
    await curseurDans('deux', 1);
    await touche(' ', 'Space', 32, 2);
    await attendre(`!Array.from(document.querySelectorAll('#word [contenteditable=true] > p')).some((p) => p.textContent === 'deux' && p.dataset.st)`, 8000);
    await pause(400);
    console.log('EFFACE: ' + await lignes());
    console.log('GRAS_APRES: ' + await evaluer(`document.querySelectorAll('#word span.f[data-g]').length`));
    await enregistre().catch(() => {});
    // Une seule annulation remet le bloc de code ET le gras.
    await curseurDans('un', 0);
    await touche('z', 'KeyZ', 90, 2);
    await pause(400);
    console.log('ANNULE1: ' + await lignes());
    console.log('GRAS_ANNULE1: ' + await evaluer(`document.querySelectorAll('#word span.f[data-g]').length`));
    await pause(1500);
    await enregistre().catch(() => {});

    // 3. Copie d'un morceau en majuscules dans un paragraphe : texte enregistré, sans saut de ligne.
    const copie = await evaluer(`(() => {
      const p = Array.from(document.querySelectorAll('#word [contenteditable=true] > p')).find((x) => x.textContent === 'Normal ab cd');
      const w = document.createTreeWalker(p, NodeFilter.SHOW_TEXT); const ns = []; let t; while ((t = w.nextNode())) ns.push(t);
      const r = document.createRange(); r.setStart(ns[0], 3); r.setEnd(ns[ns.length - 1], ns[ns.length - 1].nodeValue.length);
      const s = getSelection(); s.removeAllRanges(); s.addRange(r);
      const dt = new DataTransfer();
      p.dispatchEvent(new ClipboardEvent('copy', { clipboardData: dt, bubbles: true, cancelable: true }));
      const affiche = p.querySelector('span[data-u]') ? getComputedStyle(p.querySelector('span[data-u]')).textTransform : '';
      return JSON.stringify([dt.getData('text/plain'), affiche]);
    })()`);
    console.log('COPIE: ' + copie);
    const copie2 = await evaluer(`(() => {
      const sp = document.querySelector('#word span[data-u]');
      const t = sp.firstChild; const r = document.createRange(); r.setStart(t, 0); r.setEnd(t, 1);
      const s = getSelection(); s.removeAllRanges(); s.addRange(r);
      const dt = new DataTransfer();
      sp.dispatchEvent(new ClipboardEvent('copy', { clipboardData: dt, bubbles: true, cancelable: true }));
      return dt.getData('text/plain');
    })()`);
    console.log('COPIE2: ' + JSON.stringify(copie2));

    // 4. Cellule surlignée : Ctrl+Maj+H la retire (second appui), menu coché avant.
    const pos = await evaluer(`(() => { const c = document.querySelector('#word td.cellule[data-l="0"][data-c="0"]'); c.scrollIntoView(); const b = c.getBoundingClientRect(); return [b.x + b.width / 2, b.y + b.height / 2]; })()`);
    await clic(pos[0], pos[1]);
    await attendre(`document.activeElement && document.activeElement.tagName === 'INPUT'`, 5000);
    await pause(200);
    // Le menu ouvert depuis la cellule : Surligneur coché.
    await evaluer(`(() => { const b = Array.from(document.querySelectorAll('#word .zone-styles > button')).find((x) => x.textContent.startsWith('Styles')); b.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true })); b.click(); return true; })()`);
    console.log('COCHE_CELLULE: ' + await evaluer(`JSON.stringify(Array.from(document.querySelectorAll('#word .entree-style.actif')).map((b) => b.dataset.style))`));
    console.log('FOCUS_CELLULE: ' + await evaluer(`document.activeElement.tagName + ':' + document.activeElement.value`));
    await evaluer(`(() => { document.querySelector('#word .menu-styles').hidden = true; return true; })()`);
    await touche('H', 'KeyH', 72, 10);
    console.log('CELLULE_SURLIGNEE: ' + JSON.stringify(await portions((p) => p.length === 0)));
    const recliquer = async () => {
      const q = await evaluer(`(() => { const c = document.querySelector('#word td.cellule[data-l="0"][data-c="0"]'); const b = c.getBoundingClientRect(); return [b.x + b.width / 2, b.y + b.height / 2]; })()`);
      await clic(q[0], q[1]);
      await attendre(`document.activeElement && document.activeElement.tagName === 'INPUT'`, 5000);
      await pause(200);
    };
    await recliquer();
    await touche('H', 'KeyH', 72, 10);
    console.log('CELLULE_RESURLIGNEE: ' + JSON.stringify(await portions((p) => p.some((x) => x.highlight === 10))));
    // Petit : posé puis retiré.
    await recliquer();
    await touche('?', 'Comma', 188, 10);
    console.log('CELLULE_PETIT: ' + JSON.stringify(await portions((p) => p.some((x) => x.sizeStep === -1))));
    await recliquer();
    await touche('?', 'Comma', 188, 10);
    console.log('CELLULE_PETIT2: ' + JSON.stringify(await portions((p) => p.every((x) => x.sizeStep !== -1))));

    await pause(1500);
    if (soucis.length) console.log('SOUCIS: ' + soucis.join(' | '));
    console.log('FIN: OK');
  } catch (e) {
    console.log('ERREUR: ' + e.message);
    if (soucis.length) console.log('SOUCIS: ' + soucis.join(' | '));
  } finally {
    try { ws && ws.close(); } catch (e) { /* rien */ }
    nav.kill();
    setTimeout(() => process.exit(0), 300);
  }
})();
