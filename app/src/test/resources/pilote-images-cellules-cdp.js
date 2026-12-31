/*
 * Images dans les cellules (1.27, D-064) dans un vrai Chromium, piloté par le protocole DevTools
 * (CDP) sans Playwright, comme pilote-styles-cdp.js. Lancé par ImagesCellulesNavigateurTest sur
 * le vrai serveur Kotlin.
 *
 * Vérifie : Ctrl+V d'une image (dessinée ici, 400 × 300) dans une cellule ouverte ; son affichage
 * par `fetch` (objet blob:, jamais l'adresse de l'API dans `src`) ; le redimensionnement par le
 * coin (vrais mouvements de souris → `largeurPc`) ; la croix qui la retire, puis Ctrl+Z qui la
 * rend, et l'enregistrement de la page qui la garde.
 *
 * Usage : node pilote-images-cellules-cdp.js <port> <code> <chromium>. Sortie : « CLE: valeur ».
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
    await evaluer(`(() => { const l = Array.from(document.querySelectorAll('#liste .ligne')).find((x) => x.textContent.includes('Inventaire')); l.click(); return true; })()`);
    await attendre(`!!document.querySelector('#word td.cellule[data-l="1"][data-c="1"]')`, 10000);
    await pause(300);

    // 1. Ouvrir la cellule (1,1) d'un vrai clic, puis Ctrl+V d'une image seule.
    const centre = (l, c) => evaluer(`(() => { const e = document.querySelector('#word td.cellule[data-l="${l}"][data-c="${c}"]'); e.scrollIntoView({ block: 'center' }); const b = e.getBoundingClientRect(); return [b.x + b.width / 2, b.y + 12]; })()`);
    let p = await centre(1, 1);
    await clic(p[0], p[1]);
    await attendre(`document.activeElement && document.activeElement.tagName === 'INPUT'`, 5000);
    console.log('CHAMP: ' + await evaluer(`document.activeElement.closest('td').dataset.l + ':' + document.activeElement.closest('td').dataset.c`));
    await evaluer(`(async () => {
      const canevas = document.createElement('canvas'); canevas.width = 400; canevas.height = 300;
      const g = canevas.getContext('2d'); g.fillStyle = '#2a6'; g.fillRect(0, 0, 400, 300); g.fillStyle = '#fff'; g.fillRect(40, 40, 120, 90);
      const blob = await new Promise((ok) => canevas.toBlob(ok, 'image/png'));
      const dt = new DataTransfer();
      dt.items.add(new File([blob], 'capture.png', { type: 'image/png' }));
      document.activeElement.dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true }));
      return true;
    })()`);
    await attendre(`(() => { const i = document.querySelector('#word td.cellule[data-l="1"][data-c="1"] .image-cellule img'); return !!(i && i.complete && i.naturalWidth > 0); })()`, 15000);
    await pause(600);
    // Le collage dans la cellule ne pose pas, en plus, un bloc image sous le curseur de la page.
    console.log('BLOCS_IMAGE: ' + await evaluer(`note.blocs.filter((b) => b.type === 'IMAGE').length`));
    console.log('COLLEE: ' + await evaluer(`JSON.stringify(Object.keys(note.blocs.find((b) => b.type === 'TABLE').table.cellImages || {}))`));
    console.log('DIMENSIONS: ' + await evaluer(`(() => { const i = document.querySelector('#word .image-cellule img'); return i.naturalWidth + 'x' + i.naturalHeight; })()`));
    console.log('SOURCE: ' + await evaluer(`document.querySelector('#word .image-cellule img').getAttribute('src').slice(0, 5)`));
    console.log('LARGEUR_AUTO: ' + await evaluer(`Math.round(document.querySelector('#word .image-cellule').getBoundingClientRect().width)`));
    console.log('TEXTE_GARDE: ' + await evaluer(`JSON.stringify(note.blocs.find((b) => b.type === 'TABLE').table.rows[1][1])`));

    // 2. Coin bas-droit : vrais mouvements de souris, 120 px vers la gauche.
    const coin = await evaluer(`(() => { const c = document.querySelector('#word .image-cellule .coin-bd'); const b = c.getBoundingClientRect(); return [b.x + b.width / 2, b.y + b.height / 2]; })()`);
    await envoyer('Input.dispatchMouseEvent', { type: 'mouseMoved', x: coin[0], y: coin[1] });
    await envoyer('Input.dispatchMouseEvent', { type: 'mousePressed', x: coin[0], y: coin[1], button: 'left', clickCount: 1 });
    for (let i = 1; i <= 6; i++) {
      await envoyer('Input.dispatchMouseEvent', { type: 'mouseMoved', x: coin[0] - 20 * i, y: coin[1], button: 'left', buttons: 1 });
      await pause(30);
    }
    await envoyer('Input.dispatchMouseEvent', { type: 'mouseReleased', x: coin[0] - 120, y: coin[1], button: 'left', clickCount: 1 });
    await pause(1200);
    const taille = await evaluer(`note.blocs.find((b) => b.type === 'TABLE').table.cellImages['1:1'][0].largeurPc`);
    console.log('LARGEUR_PC: ' + taille);
    console.log('LARGEUR_AFFICHEE: ' + await evaluer(`Math.round(document.querySelector('#word .image-cellule').getBoundingClientRect().width)`));

    // 3. La croix retire l'image (dans la page) ; Ctrl+Z la rend — APRÈS l'enregistrement
    // automatique (0,9 s) : le téléphone a déjà retiré l'image, il doit la reprendre.
    const croix = await evaluer(`(() => { const c = document.querySelector('#word .image-cellule .retirer-image'); const b = c.getBoundingClientRect(); return [b.x + b.width / 2, b.y + b.height / 2]; })()`);
    await clic(croix[0], croix[1]);
    await pause(2000);
    console.log('RETIREE_TELEPHONE: ' + await evaluer(`fetch('/api/note?id=' + encodeURIComponent(note.id), { headers: { 'X-36-Jeton': jeton || '' } }).then((r) => r.json()).then((n) => JSON.stringify((n.blocs || []).filter((b) => b.table && b.table.cellImages).length))`));
    console.log('RETIREE: ' + await evaluer(`JSON.stringify([document.querySelectorAll('#word .image-cellule').length, 'cellImages' in note.blocs.find((b) => b.type === 'TABLE').table])`));
    await curseurDans('Avant le tableau', 3);
    await touche('z', 'KeyZ', 90, 2);
    await attendre(`(() => { const i = document.querySelector('#word td.cellule[data-l="1"][data-c="1"] .image-cellule img'); return !!(i && i.naturalWidth > 0); })()`, 10000);
    console.log('RENDUE: ' + await evaluer(`note.blocs.find((b) => b.type === 'TABLE').table.cellImages['1:1'][0].largeurPc`));
    // Une frappe ailleurs, pour que la page enregistre la note entière (lirePage).
    await curseurDans('Avant le tableau', 16);
    await touche('!', 'Digit1', 49, 0, '!');
    await pause(1500);
    await enregistre();
    console.log('PARAGRAPHE: ' + JSON.stringify(await evaluer(`note.blocs[0].text`)));

    await pause(500);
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
