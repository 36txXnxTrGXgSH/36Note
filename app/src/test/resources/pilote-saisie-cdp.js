/*
 * Ce qui est tapé dans la page ne se perd pas, et une note reverrouillée n'y reste pas : dans un
 * vrai Chromium piloté par le protocole DevTools (CDP), comme pilote-styles-cdp.js. Lancé par
 * SaisieNavigateurTest sur le vrai serveur Kotlin, un scénario par lancement.
 *
 * Le scénario agit aussi sur le téléphone (couper le pont, modifier la note, reverrouiller…) : il
 * écrit « DEMANDE: … » et attend la réponse du test sur son entrée. Le texte est tapé par
 * `Input.insertText`, les questions de la page sont de vraies fenêtres du navigateur.
 *
 * Usage : node pilote-saisie-cdp.js <port> <code> <chromium> <scénario>. Sortie : « CLE: valeur ».
 */
'use strict';
const { spawn } = require('child_process');
const os = require('os');
const path = require('path');
const fs = require('fs');
const readline = require('readline');

const [port, code, chromium, scenario] = process.argv.slice(2);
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
/** Questions posées par la page, et ce qu'on y répondra (non par défaut ; un texte : ce qu'on y tape). */
const questions = [];
let reponses = [];
/** Nombre de réponses de `POST /api/note` à perdre en route : le téléphone a écrit, la page ne le sait pas. */
let aPerdre = 0;
/** Nombre de `GET /api/etat` qui n'atteindront pas le téléphone. */
let aCouper = 0;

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
  return false;
}
async function exiger(expr, ms) {
  if (!(await attendre(expr, ms))) throw new Error('Délai dépassé : ' + expr);
}

// ---------------------------------------------------------------- le téléphone

const entree = readline.createInterface({ input: process.stdin });
const arrivees = [];
entree.on('line', (l) => { const a = arrivees.shift(); if (a) a(l); });
/** Demande une action au téléphone ; rend sa réponse. */
function telephone(action) {
  return new Promise((ok) => { arrivees.push(ok); console.log('DEMANDE: ' + action); });
}
async function telephoneContient(texte, ms) {
  const fin = Date.now() + (ms || 15000);
  while (Date.now() < fin) {
    if ((await telephone('texte')).includes(texte)) return true;
    await pause(250);
  }
  return false;
}

// ---------------------------------------------------------------- la page

const dire = (cle, valeur) => console.log(cle + ': ' + JSON.stringify(valeur));
async function appairer(leCode) {
  await exiger(`document.readyState === 'complete' && !document.getElementById('appairage').hidden`, 15000);
  await evaluer(`(() => { document.getElementById('code').value = ${JSON.stringify(leCode)}; document.getElementById('connecter').click(); return true; })()`);
  await exiger(`!document.getElementById('application').hidden && document.querySelectorAll('#liste .ligne').length > 0`, 15000);
}
const cliquerLigne = (titre) => evaluer(`(() => {
  const l = Array.from(document.querySelectorAll('#liste .ligne')).find((x) => x.textContent.includes(${JSON.stringify(titre)}));
  if (!l) return false;
  l.click(); return true; })()`);
async function ouvrir(titre) {
  if (!(await cliquerLigne(titre))) throw new Error('Note absente de la liste : ' + titre);
  await exiger(`document.getElementById('titre').value === ${JSON.stringify(titre)} && !!document.querySelector('#word .page > p')`, 10000);
  await pause(200);
}
/** Curseur au bout du premier paragraphe. */
const auBout = () => evaluer(`(() => {
  const p = document.querySelector('#word .page > p');
  document.querySelector('#word .page').focus();
  const r = document.createRange(); r.selectNodeContents(p); r.collapse(false);
  const s = getSelection(); s.removeAllRanges(); s.addRange(r);
  return true; })()`);
const taper = (texte) => envoyer('Input.insertText', { text: texte });
async function ajouter(texte) { await auBout(); await taper(texte); }
/** Colle une petite photo à l'endroit du curseur. */
const collerPhoto = () => evaluer(`(async () => {
  const canevas = document.createElement('canvas'); canevas.width = 40; canevas.height = 30;
  canevas.getContext('2d').fillRect(0, 0, 40, 30);
  const blob = await new Promise((ok) => canevas.toBlob(ok, 'image/png'));
  const dt = new DataTransfer();
  dt.items.add(new File([blob], 'capture.png', { type: 'image/png' }));
  document.querySelector('#word .page').dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true }));
  return true;
})()`);
/** Le téléphone est en train de modifier la note : la page ne se modifie plus. */
const operationPartie = () => exiger(`!!occupe`, 15000);
/** Le premier paragraphe tel qu'on le voit ; vide si l'éditeur n'est pas à l'écran. */
const ecran = () => evaluer(`(() => {
  const p = document.querySelector('#word .page > p');
  return p && p.getClientRects().length ? p.textContent : ''; })()`);
const statut = () => evaluer(`document.getElementById('sauvegarde').textContent`);
const enregistre = (ms) => attendre(`document.getElementById('sauvegarde').textContent === 'Enregistré'`, ms);
/** Compose un mot lettre à lettre, comme un clavier de téléphone ou un accent de macOS. */
async function composer(mot) {
  for (let i = 1; i <= mot.length; i++) await envoyer('Input.imeSetComposition', { text: mot.slice(0, i), selectionStart: i, selectionEnd: i });
}
/** Le navigateur préviendrait-il si l'on fermait l'onglet ? */
const avertit = () => evaluer(`(() => { const e = new Event('beforeunload', { cancelable: true }); window.dispatchEvent(e); return e.defaultPrevented; })()`);
/** Le bandeau, jusqu'aux deux-points ; vide s'il n'est pas affiché. */
const bandeau = () => evaluer(`$('message').hidden ? '' : $('message').textContent.split(' :')[0]`);
const effacerBandeau = () => evaluer(`(() => { $('message').hidden = true; $('message').textContent = ''; return true; })()`);
const ouvrirLaCellule = (l, c) => evaluer(`(() => { ouvrirCellule(document.querySelector('#word table.tableau'), ${l}, ${c}); return true; })()`);
/** Recharge la page, sans attendre qu'elle ait joint le téléphone. */
async function recharger() {
  await evaluer(`window.ancienne = true`);
  await envoyer('Page.reload');
  await exiger(`!window.ancienne && document.readyState === 'complete' && typeof Word !== 'undefined'`, 15000);
}
const listeLa = (ms) => attendre(`!$('application').hidden && document.querySelectorAll('#liste .ligne').length > 0`, ms);
const cliquerRacine = () => evaluer(`(() => { document.querySelector('#fil button').click(); return true; })()`);
/** Tout ce que la page contient, affiché ou masqué : texte, champs, et la session mise à part. */
const partout = () => evaluer(`document.body.textContent + ' ' + Array.from(document.querySelectorAll('input, textarea')).map((i) => i.value).join(' ')`);

const SCENARIOS = {
  /** Un mot tapé pendant que l'enregistrement précédent voyage. */
  async pendantEnvoi() {
    await ouvrir('Journal');
    await telephone('retard 2000');
    await ajouter(' un');
    await pause(1500);
    await ajouter(' deux');
    await pause(1500);
    await telephone('retard 0');
    await pause(4500);
    dire('ECRAN', await ecran());
    dire('STATUT', await statut());
    dire('TELEPHONE', await telephone('texte'));
  },

  /** Le Wi-Fi tombe pendant la frappe, on clique ailleurs, puis il revient sans qu'on touche à rien. */
  async liaisonCoupee() {
    await ouvrir('Journal');
    await telephone('couper');
    await ajouter(' tapé sans liaison');
    // Un poste met quelques secondes à constater que personne ne répond.
    await attendre(`$('sauvegarde').textContent === 'Non enregistré'`, 8000);
    await cliquerRacine();
    await pause(500);
    // Un nouvel essai est en route : l'avertissement ne clignote pas.
    dire('STATUT', await statut());
    for (let i = 0; i < 80 && !questions.length; i++) await pause(100);
    await pause(500);
    dire('QUESTIONS', questions.length);
    dire('ECRAN', await ecran());
    await telephone('retablir');
    dire('ARRIVE', await telephoneContient('tapé sans liaison', 15000));
    dire('STATUT_FIN', (await enregistre(5000)) ? 'Enregistré' : await statut());
  },

  /** Le téléphone a écrit, mais sa réponse s'est perdue : ce n'est pas un conflit. */
  async reponsePerdue() {
    await ouvrir('Journal');
    await envoyer('Fetch.enable', { patterns: [{ urlPattern: '*/api/note', requestStage: 'Response' }] });
    aPerdre = 1;
    await ajouter(' un');
    await pause(1800);
    await ajouter(' deux');
    dire('ARRIVE', await telephoneContient('un deux', 15000));
    dire('STATUT', (await enregistre(5000)) ? 'Enregistré' : await statut());
    dire('ECRAN', await ecran());
  },

  /** Les deux écrans ont écrit : rien n'est remplacé sans choix. */
  async conflit() {
    await ouvrir('Journal');
    await telephone('ecrire Version du téléphone');
    await ajouter(' version du PC');
    await pause(2000);
    dire('STATUT', await statut());
    // Une mise en forme demandée au téléphone relit la note : elle ne doit pas partir.
    await auBout();
    await evaluer(`(() => { selection = { blocId: note.blocs[0].id, debut: 0, fin: 3 }; return appliquerStyle(undefined, undefined, false, 'gras').then(() => true); })()`);
    dire('ECRAN_APRES_GRAS', await ecran());
    // Recliquer la note : on refuse tout, elle reste là.
    reponses = [false, false];
    await cliquerLigne('Journal');
    await pause(1200);
    dire('QUESTIONS', questions.length);
    dire('ECRAN_REFUS', await ecran());
    // On garde les deux.
    reponses = [true];
    await cliquerLigne('Journal');
    await pause(2500);
    dire('ECRAN_FIN', await ecran());
    dire('TELEPHONE', await telephone('texte'));
    dire('COPIE', await telephone('copie'));
  },

  /** Conflit, et on choisit d'abandonner ce qu'on a tapé. */
  async abandon() {
    await ouvrir('Journal');
    await telephone('ecrire Version du téléphone');
    await ajouter(' version du PC');
    await pause(2000);
    reponses = [false, true];
    await cliquerLigne('Journal');
    await pause(1500);
    dire('ECRAN', await ecran());
    await ajouter(' puis la suite');
    dire('ARRIVE', await telephoneContient('Version du téléphone puis la suite', 6000));
    dire('COPIE', await telephone('copie'));
  },

  /** Le pont est coupé puis rouvert : nouveau code, et la frappe est toujours là. */
  async sessionExpiree() {
    await ouvrir('Journal');
    await telephone('retard 1500');
    const nouveau = await telephone('revoquer');
    await ajouter(' avant');
    await exiger(`!document.getElementById('appairage').hidden`, 12000);
    dire('ECRAN_CODE', (await partout()).includes('avant'));
    await telephone('retard 0');
    await appairer(nouveau);
    await pause(2500);
    dire('ECRAN', await ecran());
    if (await ecran()) await ajouter(' après');
    await pause(2500);
    dire('STATUT', await statut());
    dire('TELEPHONE', await telephone('texte'));
  },

  /** Coffre reverrouillé, onglet caché : la note quitte la page, sans garder le pont ouvert. */
  async reverrouillee() {
    await ouvrir('Coffre à secrets');
    dire('AVANT', (await partout()).includes('SECRET'));
    await evaluer(`(() => { Object.defineProperty(document, 'hidden', { get: () => true }); Object.defineProperty(document, 'visibilityState', { get: () => 'hidden' }); document.dispatchEvent(new Event('visibilitychange')); return true; })()`);
    await pause(11000);
    dire('ACTIVITE_ONGLET_CACHE', Number(await telephone('activite')));
    await telephone('reverrouiller');
    await pause(6500);
    dire('APRES', (await partout()).includes('SECRET'));
    dire('MEMOIRE', await evaluer(`note === null`));
  },

  /** Pont coupé avec une note protégée à l'écran. */
  async pontCoupe() {
    await ouvrir('Coffre à secrets');
    await telephone('couper');
    await pause(23000);
    dire('APRES', (await partout()).includes('SECRET'));
  },

  /** Reverrouillée avant la fin de la frappe : masquée, pas jetée. */
  async reverrouilleeEnSaisie() {
    await ouvrir('Coffre à secrets');
    await telephone('reverrouiller');
    await ajouter(' et la suite');
    await pause(7500);
    dire('MASQUEE', !(await partout()).includes('SECRET'));
    dire('AVERTIT', await avertit());
    await telephone('rouvrir');
    dire('ARRIVE', await telephoneContient('SECRET et la suite', 12000));
    dire('ECRAN', await ecran());
  },

  /** Une photo part pendant qu'on tape : rien de ce qui s'affiche ne disparaît ensuite. */
  async photo() {
    await ouvrir('Journal');
    await telephone('retard-image 2500');
    await ajouter(' avant');
    await collerPhoto();
    await operationPartie();
    await taper(' pendant');
    const vu = await ecran();
    await exiger(`!!document.querySelector('#word figure img')`, 15000);
    await pause(800);
    dire('GARDE', (await ecran()).startsWith(vu));
    // Sans recliquer : le curseur est revenu où il était.
    await taper(' après');
    dire('ECRAN', await ecran());
    await pause(2000);
    dire('STATUT', await statut());
    dire('TELEPHONE', (await telephone('texte')) === (await ecran()));
    dire('IMAGE', await telephone('images'));
  },

  /** Une photo part, on tape, et on quitte la note sans attendre. */
  async photoQuittee() {
    await ouvrir('Journal');
    await telephone('retard-image 2500');
    await auBout();
    await collerPhoto();
    await operationPartie();
    await taper(' pendant');
    await evaluer(`(() => { document.activeElement.blur(); getSelection().removeAllRanges(); return true; })()`);
    await cliquerRacine();
    dire('ARRIVE', await telephoneContient('Début pendant', 20000));
    await pause(500);
    dire('QUITTEE', await evaluer(`note === null`));
    dire('QUESTIONS', questions.length);
  },

  /** Une photo part, on tape, et le coffre se referme avant la fin. */
  async photoReverrouillee() {
    await ouvrir('Coffre à secrets');
    await telephone('retard-image 2500');
    await auBout();
    await collerPhoto();
    await operationPartie();
    await taper(' pendant');
    await telephone('reverrouiller');
    await pause(7500);
    dire('MASQUEE', !(await partout()).includes('SECRET'));
    await telephone('rouvrir');
    dire('ARRIVE', await telephoneContient('SECRET pendant', 12000));
    dire('QUESTIONS', questions.length);
  },

  /** Note supprimée sur le téléphone pendant qu'on y écrit. */
  async supprimee() {
    await ouvrir('Journal');
    await telephone('supprimer');
    await ajouter(' à garder');
    await pause(6500);
    dire('STATUT', await statut());
    dire('ECRAN', await ecran());
    reponses = [true];
    await cliquerRacine();
    await pause(1500);
    dire('COPIE', await telephone('copie'));
  },

  /** Plus de place sur le téléphone, puis de nouveau. */
  async telephonePlein() {
    await ouvrir('Journal');
    await telephone('plein');
    await ajouter(' sans place');
    await pause(2500);
    dire('STATUT', await statut());
    await telephone('place');
    dire('STATUT_FIN', (await enregistre(15000)) ? 'Enregistré' : await statut());
    dire('TELEPHONE', await telephone('texte'));
  },

  /** Redimensionner une image ne fait pas croire à la page qu'elle connaît la version du téléphone. */
  async redimensionner() {
    await ouvrir('Journal');
    await telephone('ecrire Ajout du téléphone');
    await evaluer(`enregistrerTaille(note.blocs.find((b) => b.type === 'IMAGE') || note.blocs[0], 200).then(() => true)`);
    await ajouter(' depuis le PC');
    await pause(2000);
    dire('STATUT', await statut());
    dire('TELEPHONE', await telephone('texte'));
  },

  /** Le mot sélectionné passe dans la recherche (Ctrl+F), puis la note est reverrouillée. */
  async recherche() {
    await ouvrir('Coffre à secrets');
    await evaluer(`(() => {
      const page = document.querySelector('#word .page');
      page.focus();
      getSelection().selectAllChildren(page.querySelector('p'));
      page.dispatchEvent(new KeyboardEvent('keydown', { key: 'f', ctrlKey: true, bubbles: true, cancelable: true }));
      return true; })()`);
    dire('AVANT', await evaluer(`document.querySelector('.recherche-word input').value === 'SECRET'`));
    await telephone('reverrouiller');
    await pause(6500);
    dire('APRES', (await partout()).includes('SECRET'));
    await ouvrir('Journal');
    dire('PANNEAU', await evaluer(`document.querySelector('.recherche-word').getClientRects().length > 0`));
  },

  /** Des mots composés pendant l'envoi d'une photo, le dernier pas encore validé à la fin. */
  async composition() {
    await ouvrir('Journal');
    await telephone('retard-image 2500');
    await auBout();
    await collerPhoto();
    await operationPartie();
    await taper(' un ');
    await composer('mot');
    await taper('mot');
    await taper(' ');
    await composer('composé');
    await taper('composé');
    await taper(', le ');
    await composer('dernier');
    await exiger(`!occupe`, 8000);
    await pause(3500);
    dire('ECRAN', await ecran());
    dire('STATUT', await statut());
    dire('TELEPHONE', await telephone('texte'));
    dire('IMAGE', await telephone('images'));
  },

  /** Un accent composé dans le titre pendant une mise en forme. */
  async compositionTitre() {
    await ouvrir('Journal');
    await telephone('retard 2000 POST /api/style');
    await evaluer(`(() => {
      const t = $('titre'); t.focus(); t.setSelectionRange(t.value.length, t.value.length);
      selection = { blocId: note.blocs[0].id, debut: 0, fin: 3 };
      appliquerStyle(undefined, undefined, false, 'gras');
      return true; })()`);
    await operationPartie();
    await taper(' ');
    await composer('été');
    await taper('été');
    await exiger(`!occupe`, 8000);
    await pause(2500);
    dire('TITRE', await evaluer(`$('titre').value`));
    dire('STATUT', await statut());
    dire('NOTES', await telephone('combien Journal été'));
  },

  /** Une opération part au milieu d'un mot. */
  async compositionAvant() {
    await ouvrir('Journal');
    await telephone('retard 1500 POST /api/style');
    await ajouter(' ');
    await composer('mi');
    await evaluer(`(() => { selection = { blocId: note.blocs[0].id, debut: 0, fin: 3 }; appliquerStyle(undefined, undefined, false, 'gras'); return true; })()`);
    await operationPartie();
    await taper('-chemin');
    await exiger(`!occupe`, 8000);
    await pause(2500);
    dire('ECRAN', await ecran());
    dire('STATUT', await statut());
    dire('TELEPHONE', await telephone('texte'));
  },

  /** Ctrl+V pendant l'envoi d'une photo. */
  async collerPendant() {
    await ouvrir('Journal');
    await telephone('retard-image 2500');
    await envoyer('Runtime.evaluate', { userGesture: true, expression: `(() => {
      const z = document.createElement('textarea'); z.value = ' collé'; document.body.appendChild(z);
      z.select(); document.execCommand('copy'); z.remove(); })()` });
    await auBout();
    await collerPhoto();
    await operationPartie();
    await envoyer('Input.dispatchKeyEvent', { type: 'rawKeyDown', key: 'v', code: 'KeyV', windowsVirtualKeyCode: 86, modifiers: 2, commands: ['paste'] });
    await envoyer('Input.dispatchKeyEvent', { type: 'keyUp', key: 'v', code: 'KeyV', windowsVirtualKeyCode: 86, modifiers: 2 });
    await exiger(`!occupe`, 8000);
    await pause(2000);
    dire('TELEPHONE', await telephone('texte'));
    dire('IMAGE', await telephone('images'));
  },

  /** Une seconde photo collée avant la fin de la première : elle ne peut pas attendre, la page le dit. */
  async collerImagePendant() {
    await ouvrir('Journal');
    await telephone('retard-image 2500');
    await auBout();
    await collerPhoto();
    await operationPartie();
    await effacerBandeau();
    await evaluer(`(() => {
      const dt = new DataTransfer(); dt.items.add(new File(['x'], 'b.png', { type: 'image/png' }));
      document.activeElement.dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true }));
      return true; })()`);
    dire('MESSAGE', (await bandeau()) !== '');
    await exiger(`!occupe`, 8000);
    await pause(1500);
    dire('IMAGE', await telephone('images'));
  },

  /** Fermer l'onglet pendant qu'une photo part, avec ou sans frappe. */
  async fermerPendant() {
    await ouvrir('Journal');
    await telephone('retard-image 2500');
    await auBout();
    await collerPhoto();
    await operationPartie();
    dire('AVERTIT_ENVOI', await avertit());
    await taper(' une phrase');
    dire('AVERTIT_FRAPPE', await avertit());
    await telephoneContient('une phrase', 8000);
    await enregistre(5000);
    dire('AVERTIT_FIN', await avertit());
  },

  /** Gras dans une cellule, et l'on continue à taper. */
  async celluleGras() {
    await ouvrir('Inventaire');
    await telephone('retard 1500 POST /api/style');
    await ouvrirLaCellule(0, 0);
    await taper(' de');
    await evaluer(`(() => { appliquerStyle(undefined, undefined, false, 'gras'); return true; })()`);
    await operationPartie();
    await taper(' chevet');
    await exiger(`!occupe`, 8000);
    await pause(2000);
    dire('CELLULES', await telephone('cellules'));
    dire('QUESTIONS', questions.length);
    dire('FOCUS', await evaluer(`(() => { const td = document.activeElement.closest('td.cellule'); return td ? td.dataset.l + ':' + td.dataset.c : ''; })()`));
  },

  /** Une ligne s'insère au-dessus de la cellule où l'on tape. */
  async celluleDeplacee() {
    await ouvrir('Inventaire');
    await telephone('retard 1500 POST /api/tableau');
    await ouvrirLaCellule(1, 0);
    await evaluer(`(() => { operationTableau(note.blocs.find((b) => b.type === 'TABLE'), 'insererLigne', 0); return true; })()`);
    await operationPartie();
    await taper(' pliante');
    await exiger(`!occupe`, 8000);
    await pause(2000);
    dire('CELLULES', await telephone('cellules'));
    dire('QUESTIONS', questions.length);
  },

  /** Deux cellules collées depuis la cellule ouverte : c'est elles que la mise en forme vise ensuite. */
  async collerGrille() {
    await ouvrir('Inventaire');
    await ouvrirLaCellule(0, 0);
    await evaluer(`collerGrille(note.blocs.find((b) => b.type === 'TABLE'), 0, 0, [[{ texte: 'a' }, { texte: 'b' }]]).then(() => true)`);
    await pause(300);
    dire('CELLULES', await telephone('cellules'));
    dire('CHOISIES', await evaluer(`document.querySelectorAll('td.choisie').length`));
    dire('VISEES', await evaluer(`selection.cellules.length`));
  },

  /** Le conflit est déjà signalé : un geste qui n'aura pas lieu ne reste pas sans explication. */
  async conflitRappele() {
    await ouvrir('Journal');
    await telephone('ecrire Version du téléphone');
    await ajouter(' version du PC');
    await exiger(`$('sauvegarde').textContent === 'Non enregistré'`, 5000);
    await effacerBandeau();
    await evaluer(`(() => { selection = { blocId: note.blocs[0].id, debut: 0, fin: 3 }; return appliquerStyle(undefined, undefined, false, 'gras').then(() => true); })()`);
    dire('MESSAGE', await bandeau());
    await effacerBandeau();
    await evaluer(`copierMarkdown().then(() => true)`);
    dire('MESSAGE_COPIER', await bandeau());
  },

  /** Conflit, téléphone plein : la copie est faite en mémoire, elle ne se refait pas. */
  async conflitTelephonePlein() {
    await ouvrir('Journal');
    await telephone('ecrire Version du téléphone');
    await ajouter(' version du PC');
    await exiger(`$('sauvegarde').textContent === 'Non enregistré'`, 5000);
    await telephone('plein');
    for (let i = 0; i < 2; i++) {
      reponses = [true];
      await cliquerLigne('Journal');
      await pause(1500);
      if (i) continue;
      dire('PREVENU', (await evaluer(`$('message').textContent`)).includes('plus de place'));
      dire('ECRAN', await ecran());
    }
    dire('NOTES', await telephone('combien Journal'));
    dire('COPIE', await telephone('copie'));
    await telephone('place');
  },

  /** Téléphone plein : créer puis supprimer se font en mémoire, et la page suit. */
  async creerSupprimerPlein() {
    await ouvrir('Journal');
    await telephone('plein');
    reponses = ['Neuve'];
    await evaluer(`creer('note').then(() => true)`);
    dire('PREVENU', (await evaluer(`$('message').textContent`)).includes('plus de place'));
    dire('OUVERTE', await evaluer(`$('titre').value`));
    dire('NEUVES', await telephone('combien Neuve'));
    reponses = [true];
    await evaluer(`supprimerNote().then(() => true)`);
    dire('FERMEE', await evaluer(`note === null`));
    dire('RESTE', await telephone('combien Neuve'));
    await telephone('place');
  },

  /** La première liste met trop de temps à venir. */
  async ouvertureLente() {
    await telephone('retard 9500 GET /api/arbre');
    await recharger();
    await pause(8700);
    dire('MESSAGE', (await bandeau()) !== '');
    await telephone('retard 0 GET /api/arbre');
    dire('LISTE', await listeLa(12000));
  },

  /** La page se recharge, mais le téléphone ne répond plus à la requête suivante. */
  async ouvertureCoupee() {
    await envoyer('Fetch.enable', { patterns: [{ urlPattern: '*/api/etat' }] });
    aCouper = 1;
    await recharger();
    await pause(1000);
    dire('MESSAGE', (await evaluer(`$('erreur-appairage').textContent`)).includes('ne répond pas'));
    dire('LISTE', await listeLa(12000));
  },

  /** Une grosse arborescence met une quinzaine de secondes à arriver, sans s'interrompre. */
  async longueListe() {
    await telephone('garnir 400');
    await envoyer('Network.enable');
    await envoyer('Network.emulateNetworkConditions', { offline: false, latency: 0, downloadThroughput: 12000, uploadThroughput: -1 });
    await evaluer(`(() => { arbre = []; $('liste').textContent = ''; return true; })()`);
    dire('LISTE', await listeLa(40000));
  },

  /** Insécables à côté d'un lien et d'un mot en gras, et une espace tapée devant un mot en gras. */
  async insecablesStylees() {
    await ouvrir('Prix');
    await evaluer(`(() => {
      const t = document.querySelectorAll('#word .page > p')[2].querySelector('span').firstChild;
      document.querySelector('#word .page').focus();
      getSelection().collapse(t, t.length); return true; })()`);
    await taper(' ');
    await evaluer(`(() => {
      const p = document.querySelectorAll('#word .page > p')[2];
      getSelection().selectAllChildren(p); getSelection().collapseToEnd(); return true; })()`);
    await taper(' x');
    await enregistre(5000);
    dire('TELEPHONE', await telephone('blocs'));
  },

  /** Les insécables d'une note restent, et la frappe n'en ajoute pas. */
  async insecables() {
    await ouvrir('Prix');
    await evaluer(`(() => {
      const p = document.querySelectorAll('#word .page > p')[1];
      document.querySelector('#word .page').focus();
      const r = document.createRange(); r.selectNodeContents(p); r.collapse(false);
      const s = getSelection(); s.removeAllRanges(); s.addRange(r); return true; })()`);
    for (const c of [' ', ' ', 'x', ' ', 'y', ' ']) { await taper(c); await pause(30); }
    await enregistre(5000);
    dire('TELEPHONE', await telephone('blocs'));
  },
};

(async () => {
  const garde = setTimeout(() => { console.log('ERREUR: scénario trop long'); nav.kill(); process.exit(0); }, 80000);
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
      } else if (msg.method === 'Page.javascriptDialogOpening') {
        questions.push(msg.params.message);
        const reponse = reponses.length ? reponses.shift() : false;
        envoyer('Page.handleJavaScriptDialog', typeof reponse === 'string' ? { accept: true, promptText: reponse } : { accept: reponse });
      } else if (msg.method === 'Fetch.requestPaused') {
        const post = msg.params.request.method === 'POST';
        const perdue = (post ? aPerdre : aCouper) > 0;
        if (perdue && post) aPerdre--;
        else if (perdue) aCouper--;
        envoyer(perdue ? 'Fetch.failRequest' : 'Fetch.continueRequest',
          perdue ? { requestId: msg.params.requestId, errorReason: 'ConnectionReset' } : { requestId: msg.params.requestId });
      }
    });
    const { targetId } = await envoyer('Target.createTarget', { url: 'about:blank' }, true);
    session = (await envoyer('Target.attachToTarget', { targetId, flatten: true }, true)).sessionId;
    await envoyer('Runtime.enable');
    await envoyer('Page.enable');
    await envoyer('Page.navigate', { url: base + '/' });
    await exiger(`!!document.getElementById('code') && typeof Word !== 'undefined'`, 15000);
    await appairer(code);
    await SCENARIOS[scenario]();
    if (questions.length) dire('TEXTE_QUESTIONS', questions);
    if (soucis.length) console.log('SOUCIS: ' + soucis.join(' | '));
    console.log('FIN: OK');
  } catch (e) {
    console.log('ERREUR: ' + e.message);
    if (soucis.length) console.log('SOUCIS: ' + soucis.join(' | '));
  } finally {
    clearTimeout(garde);
    try { ws && ws.close(); } catch (e) { /* rien */ }
    nav.kill();
    setTimeout(() => {
      try { fs.rmSync(profil, { recursive: true, force: true }); } catch (e) { /* le navigateur finit */ }
      process.exit(0);
    }, 500);
  }
})();
