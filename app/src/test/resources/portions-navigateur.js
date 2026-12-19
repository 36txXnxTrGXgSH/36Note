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
  ...['ecrireDonnees', 'lireDonnees', 'styleVide', 'assembler'].map((n) => fonction(sourceWord, n)),
  'this.f = { portionVide, fusionnerPortions, remapPortions, memeStyle, memeJson, ecrireDonnees, lireDonnees, styleVide, assembler };'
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

if (echecs.length) {
  echecs.forEach((e) => console.log('ÉCHEC ' + e));
  process.exit(1);
}
console.log('OK ' + verifies);
