// Champs inconnus des portions dans le navigateur (D-040), sans navigateur : les fonctions de
// `app.js` et de `word.js` sont extraites du fichier livré et exécutées dans Node.
// Usage : node portions-navigateur.js <app.js> <word.js> — affiche « OK n » ou les échecs.
'use strict';
const fs = require('fs');
const vm = require('vm');

const [appJs, wordJs] = process.argv.slice(2);
const sourceApp = fs.readFileSync(appJs, 'utf8');
const sourceWord = fs.readFileSync(wordJs, 'utf8');

/** Fin (exclue) du bloc ouvert à [debut] — chaînes et commentaires sautés. */
function finDuBloc(texte, debut, ouvrant, fermant) {
  let profondeur = 0;
  for (let i = debut; i < texte.length; i++) {
    const c = texte[i];
    if (c === '\'' || c === '"' || c === '`') {
      for (i++; i < texte.length && texte[i] !== c; i++) if (texte[i] === '\\') i++;
    } else if (c === '/' && texte[i + 1] === '/') {
      while (i < texte.length && texte[i] !== '\n') i++;
    } else if (c === '/' && texte[i + 1] === '*') {
      i = texte.indexOf('*/', i + 2) + 1;
    } else if (c === ouvrant) {
      profondeur++;
    } else if (c === fermant) {
      profondeur--;
      if (profondeur === 0) return i + 1;
    }
  }
  throw new Error('bloc non fermé');
}

function fonction(texte, nom) {
  const debut = texte.indexOf('function ' + nom + '(');
  if (debut < 0) throw new Error('fonction absente : ' + nom);
  const corps = texte.indexOf('{', texte.indexOf(')', debut));
  return texte.slice(debut, finDuBloc(texte, corps, '{', '}'));
}

function constante(texte, nom) {
  const debut = texte.indexOf('const ' + nom + ' =');
  if (debut < 0) throw new Error('constante absente : ' + nom);
  const crochet = texte.indexOf('[', debut);
  return texte.slice(debut, finDuBloc(texte, crochet, '[', ']')) + ';';
}

const code = [
  constante(sourceApp, 'CLES_PORTION'),
  ...['champsInconnus', 'memeJson', 'memeStyle', 'portionVide', 'fusionnerPortions', 'remapPortions']
    .map((n) => fonction(sourceApp, n)),
  constante(sourceWord, 'CLES_BLOC'),
  ...['ecrireDonnees', 'lireDonnees', 'styleVide', 'assembler', 'plagesDesCellules', 'couvertPar', 'etatDesCellules', 'texteCopie']
    .map((n) => fonction(sourceWord, n)),
  'const TEINTE_SURLIGNEUR = 10; const CRAN_PETIT = -1;',
  'this.f = { portionVide, fusionnerPortions, remapPortions, memeStyle, memeJson, ecrireDonnees, lireDonnees, styleVide, assembler,',
  '  plagesDesCellules, couvertPar, etatDesCellules, texteCopie };'
].join('\n');
const contexte = {};
vm.createContext(contexte);
vm.runInContext(code, contexte);
const f = contexte.f;

const echecs = [];
let verifies = 0;
function verifier(nom, obtenu, attendu) {
  verifies++;
  const a = JSON.stringify(obtenu);
  const b = JSON.stringify(attendu);
  if (a !== b) echecs.push(nom + ' : obtenu ' + a + ', attendu ' + b);
}
const POLICE = { police: 'Mono' };

// 1. Une portion qui ne porte qu'un champ inconnu n'est pas vide.
verifier('portion inconnue seule', f.portionVide(Object.assign({ start: 0, end: 3 }, POLICE)), false);
verifier('portion vraiment vide', f.portionVide({ start: 0, end: 3, bold: false, colorIndex: null }), true);
verifier('bornes vides', f.portionVide(Object.assign({ start: 3, end: 3 }, POLICE)), true);

// 2. Frappe après le bloc (cellule de tableau ou vue blocs : même `remapPortions`).
verifier('frappe : portion inconnue gardée',
  f.remapPortions([Object.assign({ start: 0, end: 3 }, POLICE)], 'abcdef', 'abcdefg'),
  [{ start: 0, end: 3, police: 'Mono' }]);
verifier('frappe en tête de cellule : portion décalée',
  f.remapPortions([Object.assign({ start: 0, end: 3, bold: true }, POLICE)], 'abc', 'xabc'),
  [{ start: 1, end: 4, bold: true, police: 'Mono' }]);

// 3. Fusion seulement si les champs inconnus sont égaux (ordre des clés indifférent).
verifier('pas de fusion si inconnus différents',
  f.fusionnerPortions([Object.assign({ start: 0, end: 3, bold: true }, POLICE), { start: 3, end: 6, bold: true }]),
  [{ start: 0, end: 3, bold: true, police: 'Mono' }, { start: 3, end: 6, bold: true }]);
verifier('fusion si inconnus égaux',
  f.fusionnerPortions([
    { start: 0, end: 3, bold: true, futur: { a: 1, b: [2] } },
    { start: 3, end: 6, futur: { b: [2], a: 1 }, bold: true }
  ]),
  [{ start: 0, end: 6, bold: true, futur: { a: 1, b: [2] } }]);
verifier('fusion sans inconnus inchangée',
  f.fusionnerPortions([{ start: 0, end: 3, bold: true }, { start: 3, end: 6, bold: true }]),
  [{ start: 0, end: 6, bold: true }]);
verifier('memeJson : valeurs différentes', f.memeJson({ a: 1 }, { a: '1' }), false);

// 4. Vue Word du navigateur : le morceau garde ses inconnus dans `data-x`, « Effacer » les laisse.
const morceau = { dataset: {} };
f.ecrireDonnees(morceau, Object.assign({ start: 0, end: 3, bold: true, colorIndex: 4 }, POLICE));
verifier('relu avec ses inconnus', f.lireDonnees(morceau).police, 'Mono');
verifier('relu avec ses attributs', [f.lireDonnees(morceau).bold, f.lireDonnees(morceau).colorIndex], [true, 4]);
['c', 't', 'g', 'i', 's', 'b', 'h', 'p', 'pt'].forEach((k) => { delete morceau.dataset[k]; });
verifier('effacer garde les inconnus', f.lireDonnees(morceau).police, 'Mono');
verifier('effacé mais pas vide', f.styleVide(f.lireDonnees(morceau)), false);
const nu = { dataset: {} };
f.ecrireDonnees(nu, { start: 0, end: 3, colorIndex: null });
verifier('sans inconnus, pas de data-x', nu.dataset.x, undefined);
verifier('morceau nu vide', f.styleVide(f.lireDonnees(nu)), true);
const piege = { dataset: { g: '1', x: JSON.stringify({ bold: false, police: 'Mono' }) } };
verifier('une clé connue l emporte', f.lireDonnees(piege).bold, true);
verifier('data-x illisible ignoré', f.lireDonnees({ dataset: { g: '1', x: '{' } }).bold, true);

// 5. Bloc recomposé : garde les inconnus du bloc d'origine ; un bloc neuf n'en a pas.
const ligne = { texte: 'abc', portions: [Object.assign({ start: 0, end: 3 }, POLICE)] };
const ancien = { id: 'b1', type: 'TEXT', text: 'ab', spans: [], champFutur: { v: 1 } };
const garde = f.assembler('TEXT', 'b1', [ligne], undefined, ancien);
verifier('bloc : inconnu gardé', garde.champFutur, { v: 1 });
verifier('bloc : texte et portions', [garde.text, garde.spans], ['abc', [{ start: 0, end: 3, police: 'Mono' }]]);
verifier('bloc neuf sans inconnus', f.assembler('TEXT', 'b2', [ligne], undefined, undefined).champFutur, undefined);

// 6. Menu « Styles » (1.27, D-061) : code, machine à écrire, majuscules, style de paragraphe.
verifier('portion de code non vide', f.portionVide({ start: 0, end: 3, code: true }), false);
verifier('portion mono non vide', f.portionVide({ start: 0, end: 3, mono: true }), false);
verifier('portion majuscules non vide', f.portionVide({ start: 0, end: 3, majuscules: true }), false);
verifier('code et mono ne fusionnent pas',
  f.fusionnerPortions([{ start: 0, end: 2, code: true }, { start: 2, end: 4, mono: true }]).length, 2);
verifier('deux portions de code fusionnent',
  f.fusionnerPortions([{ start: 0, end: 2, code: true }, { start: 2, end: 4, code: true }]), [{ start: 0, end: 4, code: true }]);
verifier('code connu, pas inconnu', f.memeStyle({ code: true }, { code: true, start: 9 }), true);
const styles = { dataset: {} };
f.ecrireDonnees(styles, { start: 0, end: 3, code: true, mono: true, majuscules: true, colorIndex: null });
verifier('data-k, data-m, data-u', [styles.dataset.k, styles.dataset.m, styles.dataset.u, styles.dataset.x], ['1', '1', '1', undefined]);
const relus = f.lireDonnees(styles);
verifier('relu : code, mono, majuscules', [relus.code, relus.mono, relus.majuscules], [true, true, true]);
verifier('styles relus non vides', f.styleVide(relus), false);
['c', 't', 'g', 'i', 's', 'b', 'h', 'p', 'pt', 'k', 'm', 'u'].forEach((k) => { delete styles.dataset[k]; });
verifier('effacer retire ces styles', f.styleVide(f.lireDonnees(styles)), true);
const style = f.assembler('TEXT', 'c1', [{ texte: 'x', portions: [] }], undefined, { id: 'c1', type: 'TEXT', text: 'x', spans: [], style: 'code' }, 'code');
verifier('bloc : style de paragraphe relu, pas inconnu', [style.style, Object.keys(style).filter((k) => k === 'style').length], ['code', 1]);
verifier('bloc : style futur gardé tel quel',
  f.assembler('TEXT', 'f1', [{ texte: 'x', portions: [] }], undefined, undefined, 'encadre').style, 'encadre');
verifier('bloc sans style : pas de champ', 'style' in f.assembler('TEXT', 'n1', [{ texte: 'x', portions: [] }], undefined, undefined, undefined), false);

// 7. Menu « Styles » dans une cellule de tableau : coché d'après les portions de la cellule,
// pour que le second appui du Surligneur et de « Petit » les retire (comme `styleCellules`).
const tableau = {
  id: 't1', type: 'TABLE', table: {
    rows: [['jaune', 'petit texte'], ['', 'moitié']],
    cellSpans: { '0:0': [{ start: 0, end: 5, highlight: 10 }], '0:1': [{ start: 0, end: 11, sizeStep: -1 }], '1:1': [{ start: 0, end: 3, code: true }] }
  }
};
const etatCellule = (visee) => f.etatDesCellules(f.plagesDesCellules(tableau, visee));
verifier('cellule surlignée : cochée', etatCellule({ blocId: 't1', cellules: [{ ligne: 0, colonne: 0 }], debut: 2, fin: 2 }).surligneur, true);
verifier('cellule petite : cochée', etatCellule({ blocId: 't1', cellules: [{ ligne: 0, colonne: 1 }], debut: 0, fin: 0 }).petit, true);
verifier('deux cellules, une seule surlignée : pas cochée',
  etatCellule({ blocId: 't1', cellules: [{ ligne: 0, colonne: 0 }, { ligne: 0, colonne: 1 }], entiere: true }).surligneur, false);
verifier('cellule vide ignorée',
  etatCellule({ blocId: 't1', cellules: [{ ligne: 0, colonne: 0 }, { ligne: 1, colonne: 0 }], entiere: true }).surligneur, true);
verifier('sélection dans la partie en code : cochée', etatCellule({ blocId: 't1', cellules: [{ ligne: 1, colonne: 1 }], debut: 0, fin: 3 }).code, true);
verifier('toute la cellule, en partie en code : pas cochée', etatCellule({ blocId: 't1', cellules: [{ ligne: 1, colonne: 1 }], debut: 4, fin: 4 }).code, false);
verifier('sans cellule : rien de coché', f.etatDesCellules(f.plagesDesCellules(tableau, null)).surligneur, false);
verifier('couvert : trou au milieu', f.couvertPar([{ start: 0, end: 2, bold: true }, { start: 3, end: 5, bold: true }], 0, 5, (s) => s.bold), false);
verifier('couvert : portions jointives', f.couvertPar([{ start: 3, end: 5, bold: true }, { start: 0, end: 3, bold: true }], 0, 5, (s) => s.bold), true);

// 8. Copie d'un texte en majuscules d'affichage : une ligne par paragraphe, jamais un saut de
// ligne entre deux morceaux d'une même ligne.
const texteN = (t) => ({ nodeType: 3, nodeValue: t, textContent: t });
const el = (tag, t, enfants) => ({ nodeType: 1, tagName: tag, textContent: t, querySelectorAll: () => enfants || [] });
verifier('copie dans un paragraphe : morceaux bout à bout',
  f.texteCopie([texteN('ab'), el('SPAN', 'cd'), texteN('ef')]), 'abcdef');
verifier('copie de deux paragraphes', f.texteCopie([el('P', 'un'), el('P', 'deux')]), 'un\ndeux');
verifier('copie d une liste', f.texteCopie([el('UL', 'ab', [el('LI', 'a'), el('LI', 'b')]), el('P', 'c')]), 'a\nb\nc');
verifier('copie : tableau sauté', f.texteCopie([el('P', 'x'), el('FIGURE', 'cellules'), el('P', 'y')]), 'x\ny');

if (echecs.length) {
  echecs.forEach((e) => console.log('ÉCHEC ' + e));
  process.exit(1);
}
console.log('OK ' + verifies);
