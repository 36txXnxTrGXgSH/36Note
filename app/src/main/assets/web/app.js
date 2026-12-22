'use strict';

/*
 * Page servie au navigateur par le pont web de 36Note.
 *
 * Trois règles tenues d'un bout à l'autre de ce fichier, chacune payée par une panne réelle dans
 * le pont de 36Messages :
 *
 * 1. **Le contenu des notes n'est jamais concaténé dans du HTML.** Tout passe par `textContent`
 *    ou par la création de nœuds. Un titre de note choisi par quelqu'un d'autre — une note reçue
 *    par import — ne doit pas pouvoir refermer un attribut et exécuter du script dans l'origine
 *    du pont : il y lirait le jeton et viderait le carnet.
 * 2. **Toute boucle a une poignée.** Un `setInterval` qu'on ne peut pas arrêter continue de
 *    tourner après l'invalidation du jeton, et remet l'écran d'appairage toutes les trois
 *    secondes — en effaçant le code que l'on vient de taper.
 * 3. **On vérifie le jeton avant d'entrer**, jamais après. Entrer d'abord et se faire éjecter
 *    ensuite était l'origine d'une panne restée trois versions.
 */

const CLE_JETON = '36note-jeton';
const CADENCE_MS = 5000;
const ENREGISTREMENT_MS = 900;

let jeton = null;
try {
  jeton = localStorage.getItem(CLE_JETON);
} catch (e) {
  // Navigation privée ou stockage refusé : on demandera le code, c'est tout.
}

/** Poignée de la boucle de rafraîchissement. Voir la règle 2 en tête de fichier. */
let boucle = null;

let arbre = [];
let dossierCourant = null;
let note = null;          // { id, titre, blocs, base }
let modifie = false;
let minuterie = null;

const $ = (id) => document.getElementById(id);

// ------------------------------------------------------------------ réseau

/**
 * Appel au pont.
 *
 * Le jeton voyage dans un en-tête, jamais dans un cookie : un cookie serait renvoyé
 * automatiquement sur une requête déclenchée par un autre site ouvert dans un onglet voisin.
 */
async function api(chemin, options) {
  const parametres = Object.assign({ headers: {} }, options || {});
  parametres.headers = Object.assign({ 'X-36-Jeton': jeton || '' }, parametres.headers);
  if (parametres.corps !== undefined) {
    parametres.headers['Content-Type'] = 'application/json';
    parametres.method = 'POST';
    parametres.body = JSON.stringify(parametres.corps);
    delete parametres.corps;
  }

  const reponse = await fetch(chemin, parametres);
  let donnees = {};
  try {
    donnees = await reponse.json();
  } catch (e) {
    // 204, ou réponse tronquée : `donnees` reste vide, le statut suffit à décider.
  }
  if (reponse.status === 401) {
    oublier('La session a expiré. Entrez le code affiché sur le téléphone.');
    throw new Error('session expirée');
  }
  if (!reponse.ok) {
    // Le message du serveur est affiché tel quel. Une erreur qui ment sur sa cause coûte des
    // heures : « Code incorrect » affiché alors que le vrai motif était un type de contenu
    // refusé a fait perdre deux jours dans 36Messages.
    throw new Error(donnees.erreur || ('Erreur ' + reponse.status));
  }
  return donnees;
}

// ------------------------------------------------------------------ appairage

async function appairer() {
  const champ = $('code');
  const code = champ.value.replace(/\D/g, '');
  const erreur = $('erreur-appairage');
  if (code.length !== 6) {
    erreur.textContent = 'Le code compte six chiffres.';
    return;
  }
  const bouton = $('connecter');
  bouton.disabled = true;
  erreur.textContent = 'Vérification…';
  try {
    const reponse = await fetch('/api/appairer', {
      method: 'POST',
      // `application/json` est ce qui protège réellement ce point d'entrée : un formulaire
      // hébergé sur un autre site ne sait pas poser ce type de contenu.
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ code: code, nom: navigator.platform || 'PC' })
    });
    const donnees = await reponse.json().catch(() => ({}));
    if (!reponse.ok) {
      erreur.textContent = donnees.erreur || ('Erreur ' + reponse.status);
      return;
    }
    jeton = donnees.jeton;
    try {
      localStorage.setItem(CLE_JETON, jeton);
    } catch (e) {
      // Sans stockage, il faudra retaper le code au prochain chargement. Ce n'est pas bloquant.
    }
    champ.value = '';
    erreur.textContent = '';
    await entrer();
  } catch (e) {
    erreur.textContent = "Le téléphone n'a pas répondu. Vérifiez qu'il est bien allumé et que "
      + "le pont est toujours ouvert.";
  } finally {
    bouton.disabled = false;
  }
}

/**
 * Ferme la session côté navigateur.
 *
 * ⚠️ **Ne touche pas au champ de saisie.** Une version de 36Messages le vidait ici ; la boucle de
 * rafraîchissement, jamais arrêtée, appelait cette fonction toutes les trois secondes et effaçait
 * le code au fur et à mesure qu'on le tapait. Au clic, le champ était vide et aucune requête ne
 * partait : « je mets le code et il ne se passe rien ».
 */
function oublier(message) {
  if (boucle) {
    clearInterval(boucle);
    boucle = null;
  }
  if (minuterie) {
    clearTimeout(minuterie);
    minuterie = null;
  }
  jeton = null;
  try {
    localStorage.removeItem(CLE_JETON);
  } catch (e) {
  }
  note = null;
  modifie = false;
  $('application').hidden = true;
  $('appairage').hidden = false;
  if (message) $('erreur-appairage').textContent = message;
}

function quitter() {
  oublier('');
  $('code').value = '';
  $('code').focus();
}

async function entrer() {
  $('appairage').hidden = true;
  $('application').hidden = false;
  await rafraichir();
  demarrerBoucle();
  $('recherche').focus();
}

function demarrerBoucle() {
  // Une seule boucle : deux appels en empileraient deux, et chaque rafraîchissement
  // compterait double.
  if (boucle) clearInterval(boucle);
  boucle = setInterval(() => {
    // La liste se rafraîchit ; l'éditeur ouvert n'est jamais écrasé par un sondage.
    rafraichir().catch(() => {});
  }, CADENCE_MS);
}

/**
 * Point d'entrée : on vérifie le jeton **avant** d'entrer dans l'application.
 *
 * Un jeton reste dans le stockage du navigateur alors que les jetons meurent avec le pont :
 * c'est l'état de tout PC qui s'est appairé une fois. Entrer sur la foi de sa seule présence,
 * puis se faire éjecter par la première requête, était toute l'origine d'une panne célèbre.
 */
async function ouverture() {
  if (!jeton) return;
  try {
    await api('/api/etat');
    await entrer();
  } catch (e) {
    // Jeton périmé : on reste sur l'écran d'appairage. `api` a déjà posé le message.
  }
}

// ------------------------------------------------------------------ arborescence

async function rafraichir() {
  const donnees = await api('/api/arbre');
  arbre = donnees.items || [];
  // Le dossier courant a pu disparaître (supprimé depuis le téléphone) : on remonte plutôt
  // que d'afficher une liste vide sans explication.
  if (dossierCourant && !arbre.some((it) => it.id === dossierCourant)) dossierCourant = null;
  dessinerFil();
  dessinerListe();
  dessinerEtat();
}

function element(balise, classe, texte) {
  const noeud = document.createElement(balise);
  if (classe) noeud.className = classe;
  // `textContent` et non `innerHTML` : c'est ici que se joue la règle 1.
  if (texte !== undefined && texte !== null) noeud.textContent = texte;
  return noeud;
}

function parents(id) {
  const chemin = [];
  let courant = arbre.find((it) => it.id === id);
  const vus = new Set();
  while (courant && !vus.has(courant.id)) {
    vus.add(courant.id);
    chemin.unshift(courant);
    courant = arbre.find((it) => it.id === courant.parent);
  }
  return chemin;
}

function dessinerFil() {
  const fil = $('fil');
  fil.textContent = '';
  const racine = element('button', null, 'Toutes les notes');
  racine.type = 'button';
  racine.addEventListener('click', () => ouvrirDossier(null));
  fil.appendChild(racine);
  parents(dossierCourant).forEach((item) => {
    fil.appendChild(element('span', 'separateur', '›'));
    const bouton = element('button', null, item.titre || 'Sans titre');
    bouton.type = 'button';
    bouton.addEventListener('click', () => ouvrirDossier(item.id));
    fil.appendChild(bouton);
  });
}

/*
 * Palette du téléphone, recopiée de `Theme.kt` — **dans le même ordre**, parce que c'est l'index
 * qui est enregistré dans les notes, pas la couleur.
 *
 * La version précédente n'en reprenait que les quatorze premières et ramenait les suivantes par
 * un modulo : une note en rose flashy s'affichait ici en gris neutre. Recopier la liste entière
 * coûte quatre lignes et dit la vérité.
 */
const TEINTES = [
  '#8E93A3', '#E57373', '#F06292', '#BA68C8', '#7986CB', '#64B5F6', '#4DD0E1',
  '#4DB6AC', '#81C784', '#DCE775', '#FFD54F', '#FFB74D', '#A1887F', '#90A4AE',
  '#FF1744', '#FF00A8', '#D500F9', '#7C4DFF', '#2979FF', '#00E5FF', '#1DE9B6',
  '#00E676', '#76FF03', '#C6FF00', '#FFEA00', '#FF9100', '#FF6D00', '#FF4081',
  '#FFFFFF'
];

function couleurDe(index) {
  return TEINTES[index] || TEINTES[0];
}

function dessinerListe() {
  const liste = $('liste');
  liste.textContent = '';

  const recherche = $('recherche').value.trim().toLowerCase();
  let visibles;
  if (recherche) {
    visibles = arbre.filter((it) => (it.titre || '').toLowerCase().includes(recherche));
  } else {
    visibles = arbre.filter((it) => (it.parent || null) === dossierCourant);
  }

  // Dossiers d'abord, épinglés en tête, puis par date d'activité — le même ordre que le
  // téléphone en tri « récent ».
  visibles.sort((a, b) => {
    if (a.type !== b.type) return a.type === 'dossier' ? -1 : 1;
    if (a.epingle !== b.epingle) return a.epingle ? -1 : 1;
    return (b.modifie || 0) - (a.modifie || 0);
  });

  if (!visibles.length) {
    const vide = element('li', 'mention', recherche ? 'Aucun titre ne correspond.' : 'Ce dossier est vide.');
    vide.style.padding = '10px';
    liste.appendChild(vide);
    return;
  }

  visibles.forEach((item) => {
    const ligne = element('li', 'ligne');
    if (item.verrouille) ligne.classList.add('verrouille');
    if (note && note.id === item.id) ligne.classList.add('active');
    ligne.style.borderLeftColor = couleurDe(item.couleur);

    ligne.appendChild(element('span', 'marqueur', item.type === 'dossier' ? '📁' : '📄'));

    const titre = element('span', 'titre', item.titre || 'Sans titre');
    ligne.appendChild(titre);

    if (item.epingle) ligne.appendChild(element('span', 'marqueur', '📌'));
    if (item.protege) ligne.appendChild(element('span', 'marqueur', item.verrouille ? '🔒' : '🔓'));

    if (item.type === 'dossier') {
      const detail = [];
      if (item.dossiers) detail.push(item.dossiers + ' dossier' + (item.dossiers > 1 ? 's' : ''));
      if (item.notes) detail.push(item.notes + ' note' + (item.notes > 1 ? 's' : ''));
      ligne.appendChild(element('span', 'detail', detail.join(' · ')));
    }

    ligne.addEventListener('click', () => {
      if (item.type === 'dossier') ouvrirDossier(item.id);
      else ouvrirNote(item);
    });
    liste.appendChild(ligne);
  });
}

function dessinerEtat() {
  const dossiers = arbre.filter((it) => it.type === 'dossier').length;
  const notes = arbre.length - dossiers;
  $('etat-lateral').textContent = dossiers + ' dossier(s) · ' + notes + ' note(s)';
}

async function ouvrirDossier(id) {
  await enregistrerSiBesoin();
  dossierCourant = id;
  note = null;
  selection = null;
  $('editeur').hidden = true;
  $('accueil').hidden = false;
  $('recherche').value = '';
  dessinerFil();
  dessinerListe();
}

// ------------------------------------------------------------------ éditeur

async function ouvrirNote(item) {
  await enregistrerSiBesoin();
  if (item.verrouille) {
    signaler('« ' + (item.titre || 'Sans titre') + ' » est protégée : ouvrez-la sur le téléphone '
      + 'pour la lire ici. Le mot de passe ne circule jamais sur le réseau.');
    return;
  }
  try {
    const donnees = await api('/api/note?id=' + encodeURIComponent(item.id));
    note = {
      id: donnees.id,
      titre: donnees.titre,
      blocs: donnees.blocs || [],
      base: donnees.modifie || 0,
      modifiable: donnees.modifiable !== false
    };
    modifie = false;
    $('accueil').hidden = true;
    $('editeur').hidden = false;
    selection = null;
    $('titre').value = note.titre || '';
    $('titre').readOnly = !note.modifiable;
    dessinerBlocs();
    dessinerListe();
    marquer(note.modifiable ? '' : 'Lecture seule (modification désactivée sur le téléphone)');
  } catch (e) {
    signaler(e.message);
  }
}

/** Identifiant d'un nouveau bloc. */
function identifiant() {
  // `crypto.randomUUID` n'existe que dans un contexte sécurisé, et le pont est en HTTP clair :
  // il serait `undefined` ici. Ce n'est qu'une étiquette pour retrouver un bloc d'un
  // enregistrement à l'autre, jamais un secret — `Math.random` convient.
  return 'web-' + Date.now().toString(36) + '-' + Math.random().toString(36).slice(2, 10);
}


const ETIQUETTES = {
  TEXT: 'Paragraphe',
  BULLET: 'Liste à puces',
  NUMBERED: 'Liste numérotée',
  TABLE: 'Tableau',
  IMAGE: 'Image'
};

/*
 * Détection des liens — le même jeu de motifs que `LinkText.kt` sur le téléphone.
 *
 * ⚠️ C'est une duplication assumée, et elle doit le rester consciemment : demander au serveur de
 * repérer les liens obligerait à un aller-retour à chaque frappe, pour un travail qui tient en
 * une expression régulière. Si l'un des deux côtés change, l'autre doit suivre — d'où ce
 * commentaire de part et d'autre.
 */
const LIENS = new RegExp(
  '((https?:\\/\\/|www\\.)[\\w\\-@:%._+~#=]{1,256}\\.[a-z]{2,10}\\b[\\w\\-@:%_+.~#?&/=()]*)' +
  '|([\\w.+-]+@[\\w-]+\\.[a-z]{2,10})' +
  // Numéro strict (1.13) : un seul séparateur entre deux chiffres, neuf chiffres au moins, jamais
  // collé à une barre oblique — sinon « 2018 - 01/2024 » devenait un numéro de téléphone.
  '|((?<![\\w/])\\+?\\d(?:[ .-]?\\d){8,14}(?![\\w/]))',
  'gi'
);

/** Adresse réellement ouverte au clic, comme `normalizeLink` sur le téléphone. */
function normaliserLien(brut) {
  const bas = brut.toLowerCase();
  if (bas.startsWith('http://') || bas.startsWith('https://')) return brut;
  if (brut.indexOf('@') >= 0 && brut.indexOf(' ') < 0) return 'mailto:' + brut;
  if (bas.startsWith('www.')) return 'https://' + brut;
  if (/^[+\d]/.test(brut)) return 'tel:' + brut.replace(/[^\d+]/g, '');
  return 'https://' + brut;
}

/**
 * Recale des portions mises en forme après une modification du texte — la même règle que
 * `TextStyles.remap` sur le téléphone : le texte commun au début et à la fin situe le changement,
 * et ce qui est tapé juste après une portion en hérite.
 *
 * ⚠️ Depuis la 1.15, c'est la page qui tient ses portions à jour, et elle le dit au téléphone
 * (`portionsAJour`). Avant, le téléphone recalait à l'enregistrement — ce qui aurait décalé une
 * seconde fois les portions que la vue Word écrit directement.
 */
function remapPortions(spans, ancien, nouveau) {
  if (!spans || !spans.length || ancien === nouveau) return spans || [];
  let prefixe = 0;
  const minimum = Math.min(ancien.length, nouveau.length);
  while (prefixe < minimum && ancien[prefixe] === nouveau[prefixe]) prefixe++;
  let suffixe = 0;
  while (suffixe < minimum - prefixe &&
    ancien[ancien.length - 1 - suffixe] === nouveau[nouveau.length - 1 - suffixe]) suffixe++;
  const finRetiree = ancien.length - suffixe;
  const delta = nouveau.length - ancien.length;
  const deplacer = (p) => (p < prefixe ? p : (p >= finRetiree ? p + delta : prefixe));
  return fusionnerPortions(spans.map((s) => {
    const debut = Math.max(0, Math.min(nouveau.length, deplacer(s.start)));
    const fin = Math.max(0, Math.min(nouveau.length, deplacer(s.end)));
    return fin > debut ? Object.assign({}, s, { start: debut, end: fin }) : null;
  }).filter(Boolean));
}

/** Les clés d'une portion que cette version connaît ; les autres viennent d'une version plus récente. */
const CLES_PORTION = ['start', 'end', 'colorIndex', 'sizeStep', 'bold', 'italic', 'underline', 'strike',
  'highlight', 'position', 'taillePt', 'code', 'mono', 'majuscules'];

/**
 * Champs inconnus d'un objet (portion, bloc…) : ceux qui ne sont pas dans [cles], ou `null`
 * s'il n'y en a pas. Ils font partie du style (D-040) : on ne sait pas les afficher, mais on ne
 * les perd pas.
 */
function champsInconnus(objet, cles) {
  let sortie = null;
  Object.keys(objet || {}).forEach((cle) => {
    if (cles.indexOf(cle) >= 0 || objet[cle] === undefined) return;
    if (!sortie) sortie = {};
    sortie[cle] = objet[cle];
  });
  return sortie;
}

/** Deux valeurs JSON égales, l'ordre des clés mis à part (comme l'égalité de `JsonObject`). */
function memeJson(a, b) {
  if (a === b) return true;
  if (a === null || b === null || typeof a !== 'object' || typeof b !== 'object') return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  const ka = Object.keys(a);
  const kb = Object.keys(b);
  return ka.length === kb.length && ka.every((k) => Object.prototype.hasOwnProperty.call(b, k) && memeJson(a[k], b[k]));
}

/** Mêmes attributs, bornes mises à part (comme `StyleSpan.memeStyleQue`), champs inconnus compris. */
function memeStyle(a, b) {
  return (a.colorIndex ?? null) === (b.colorIndex ?? null) && (a.sizeStep || 0) === (b.sizeStep || 0) &&
    !!a.bold === !!b.bold && !!a.italic === !!b.italic && !!a.underline === !!b.underline && !!a.strike === !!b.strike &&
    (a.highlight ?? null) === (b.highlight ?? null) && (a.position || 0) === (b.position || 0) &&
    (a.taillePt ?? null) === (b.taillePt ?? null) &&
    !!a.code === !!b.code && !!a.mono === !!b.mono && !!a.majuscules === !!b.majuscules &&
    memeJson(champsInconnus(a, CLES_PORTION) || {}, champsInconnus(b, CLES_PORTION) || {});
}

/** Portion sans effet : bornes vides, ou aucun attribut — un champ inconnu compte (D-040). */
function portionVide(s) {
  return s.end <= s.start || ((s.colorIndex === null || s.colorIndex === undefined) && !s.sizeStep &&
    !s.bold && !s.italic && !s.underline && !s.strike &&
    (s.highlight === null || s.highlight === undefined) && !s.position && !s.taillePt &&
    !s.code && !s.mono && !s.majuscules &&
    !champsInconnus(s, CLES_PORTION));
}

/**
 * Apparence d'un morceau de texte d'après sa mise en forme — partagée par la vue blocs et la
 * vue Word, pour qu'un même texte s'y affiche à l'identique.
 */
function appliquerApparence(el, st) {
  const surligne = st.highlight !== null && st.highlight !== undefined;
  // Texte surligné sans couleur choisie : sombre, comme dans Word, pour rester lisible en thème sombre.
  el.style.color = (st.colorIndex !== null && st.colorIndex !== undefined) ? couleurDe(st.colorIndex) : (surligne ? '#1b1d21' : '');
  let taille = '';
  if (st.taillePt) taille = st.taillePt + 'pt';
  else if (st.sizeStep) taille = facteurTaille(st.sizeStep) + 'em';
  if (st.position) taille = st.taillePt ? (st.taillePt * 0.7) + 'pt' : (0.7 * (st.sizeStep ? facteurTaille(st.sizeStep) : 1)) + 'em';
  el.style.fontSize = taille;
  el.style.verticalAlign = st.position === 1 ? 'super' : (st.position === -1 ? 'sub' : '');
  el.style.fontWeight = st.bold ? '700' : '';
  el.style.fontStyle = st.italic ? 'italic' : '';
  const traits = [];
  if (st.underline) traits.push('underline');
  if (st.strike) traits.push('line-through');
  el.style.textDecoration = traits.join(' ');
  // Surligneur : la teinte adoucie, comme sur le téléphone.
  el.style.backgroundColor = (st.highlight !== null && st.highlight !== undefined)
    ? 'color-mix(in srgb, ' + couleurDe(st.highlight) + ' 85%, transparent)' : '';
  /*
   * Menu « Styles » (1.27, D-061) : code en ligne = chasse fixe sur un fond gris arrondi (la
   * feuille teintée vers le texte, assez peu pour garder un contraste de 4,5:1) ; machine à
   * écrire = chasse fixe ; majuscules = à l'affichage seulement, le texte enregistré ne change pas.
   */
  el.style.fontFamily = (st.code || st.mono) ? "Consolas, 'Cascadia Mono', 'Courier New', monospace" : '';
  el.classList.toggle('code-en-ligne', !!st.code);
  el.style.textTransform = st.majuscules ? 'uppercase' : '';
}

/** Trie, retire les portions vides, fusionne celles qui se touchent à l'identique. */
function fusionnerPortions(spans) {
  const triees = (spans || []).filter((s) => !portionVide(s)).sort((a, b) => a.start - b.start);
  const sortie = [];
  triees.forEach((s) => {
    const precedente = sortie[sortie.length - 1];
    if (precedente && precedente.end === s.start && memeStyle(precedente, s)) precedente.end = s.end;
    else sortie.push(Object.assign({}, s));
  });
  return sortie;
}

/** Cran de taille → facteur, identique à `sizeScaleFor` sur le téléphone. */
function facteurTaille(cran) {
  switch (Math.max(-2, Math.min(3, cran || 0))) {
    case -2: return 0.75;
    case -1: return 0.87;
    case 1: return 1.25;
    case 2: return 1.5;
    case 3: return 1.9;
    default: return 1;
  }
}

/**
 * Découpe un texte selon ses portions mises en forme.
 *
 * Le modèle garantit des portions triées et sans chevauchement (`TextStyles.normalize`), mais on
 * ne s'y fie pas : une note bricolée à la main pourrait en contenir d'autres, et un découpage
 * qui suppose l'ordre produirait alors du texte dupliqué ou perdu.
 */
function morceaux(texte, spans) {
  const portions = (spans || [])
    .filter((s) => s && s.end > s.start)
    .slice()
    .sort((a, b) => a.start - b.start);

  const sortie = [];
  let position = 0;
  portions.forEach((portion) => {
    const debut = Math.max(position, Math.min(portion.start, texte.length));
    const fin = Math.max(debut, Math.min(portion.end, texte.length));
    if (debut > position) sortie.push({ texte: texte.slice(position, debut), style: null });
    if (fin > debut) sortie.push({ texte: texte.slice(debut, fin), style: portion });
    position = Math.max(position, fin);
  });
  if (position < texte.length) sortie.push({ texte: texte.slice(position), style: null });
  return sortie;
}

/**
 * Construit l'affichage d'un texte : couleurs, tailles, et liens cliquables.
 *
 * ⚠️ Tout est bâti par le DOM, jamais par `innerHTML`. Un titre ou un texte venu d'une note
 * importée est un contenu que nous n'avons pas écrit ; concaténer du HTML autour serait la porte
 * ouverte à une injection s'exécutant dans l'origine du pont — c'est-à-dire capable de lire le
 * jeton et de vider le carnet. Les couleurs passent par `element.style`, que la politique de
 * sécurité autorise, contrairement à un attribut `style` écrit dans du balisage.
 */
function rendreTexte(texte, spans) {
  const fragment = document.createDocumentFragment();
  morceaux(texte, spans).forEach((morceau) => {
    const enveloppe = document.createElement('span');
    if (morceau.style) appliquerApparence(enveloppe, morceau.style);
    ajouterAvecLiens(enveloppe, morceau.texte);
    fragment.appendChild(enveloppe);
  });
  return fragment;
}

/** Pose un texte dans un nœud, en transformant les liens repérés en ancres cliquables. */
function ajouterAvecLiens(parent, texte) {
  LIENS.lastIndex = 0;
  let position = 0;
  let trouve;
  while ((trouve = LIENS.exec(texte)) !== null) {
    if (trouve.index > position) {
      parent.appendChild(document.createTextNode(texte.slice(position, trouve.index)));
    }
    const lien = document.createElement('a');
    lien.textContent = trouve[0];
    lien.href = normaliserLien(trouve[0]);
    // Une note peut venir d'ailleurs : le lien ne doit rien dire de la page d'où on l'ouvre,
    // ni pouvoir manipuler l'onglet du pont.
    lien.target = '_blank';
    lien.rel = 'noopener noreferrer nofollow';
    parent.appendChild(lien);
    position = trouve.index + trouve[0].length;
    if (trouve[0].length === 0) break;
  }
  if (position < texte.length) parent.appendChild(document.createTextNode(texte.slice(position)));
}

/** Dessine la note : la vue « Word » (word.js), seule vue d'édition depuis la 1.17. */
function dessinerBlocs() {
  if (typeof Word !== 'undefined') Word.dessiner();
}



/**
 * Un bloc de texte : affiché en lecture, éditable au clic.
 *
 * Deux états plutôt qu'un champ permanent, parce qu'un `textarea` ne sait afficher ni couleur,
 * ni taille, ni lien cliquable — il n'affiche qu'une police uniforme. Montrer le rendu par
 * défaut et ne basculer qu'au clic donne les deux : on voit la note telle qu'elle est sur le
 * téléphone, et on la corrige d'un clic.
 */
/** `text-align` d'un bloc, d'après son alignement (gauche par défaut). */
function alignementCss(bloc) {
  return { CENTRE: 'center', DROITE: 'right', JUSTIFIE: 'justify' }[bloc.alignement] || '';
}


/**
 * Demande au téléphone de modifier la structure d'un tableau, puis relit la note.
 *
 * Ce qui a été tapé est enregistré **d'abord** : sinon le téléphone insérerait une ligne dans
 * l'ancienne version du tableau, et la relecture effacerait la saisie en cours.
 */
async function operationTableau(bloc, operation, index) {
  if (!note || !note.modifiable) return;
  await enregistrerSiBesoin();
  try {
    await api('/api/tableau', {
      corps: { id: note.id, bloc: bloc.id, operation: operation, index: index }
    });
    await rechargerNote();
  } catch (e) {
    signaler(e.message);
  }
}

/** Dernière sélection connue, pour savoir sur quoi la barre de mise en forme doit agir. */
let selection = null;


/**
 * Une image de la note.
 *
 * ⚠️ Elle est chargée par `fetch`, pas par un `src` direct : un `<img src>` est une requête que
 * le navigateur émet lui-même, sans nos en-têtes — donc sans le jeton, donc refusée par 401. On
 * récupère les octets avec le jeton, puis on les affiche depuis un objet local (`blob:`), ce que
 * la politique de sécurité du pont autorise explicitement.
 */
function dessinerImage(bloc) {
  const enveloppe = element('div', 'image-bloc');
  const reference = bloc.image || {};
  const image = document.createElement('img');
  image.alt = bloc.text || 'Image de la note';
  // Taille propre au navigateur (1.22) : automatique, l'image entière — voir `largeurCss`.
  // L'image est dans un cadre à sa largeur : les poignées d'angle se posent sur les coins du cadre.
  const cadre = element('div', 'cadre-image');
  cadre.style.width = largeurCss(reference);
  // Image à gauche, au centre ou à droite, comme un paragraphe (1.17).
  if (bloc.alignement === 'CENTRE') { cadre.style.marginLeft = 'auto'; cadre.style.marginRight = 'auto'; }
  if (bloc.alignement === 'DROITE') cadre.style.marginLeft = 'auto';
  image.style.width = '100%';
  cadre.appendChild(image);
  enveloppe.appendChild(cadre);

  const etat = element('div', 'mention', 'Chargement de l’image…');
  enveloppe.appendChild(etat);

  fetch('/api/image?note=' + encodeURIComponent(note.id) + '&bloc=' + encodeURIComponent(bloc.id) +
    '&v=' + encodeURIComponent((reference.version || 0)), {
    headers: { 'X-36-Jeton': jeton || '' }
  }).then((reponse) => {
    if (!reponse.ok) throw new Error('statut ' + reponse.status);
    return reponse.blob();
  }).then((donnees) => {
    image.src = URL.createObjectURL(donnees);
    etat.remove();
  }).catch(() => {
    etat.textContent = 'Image introuvable sur le téléphone.';
  });

  if (note.modifiable) {
    poigneesDAngle(bloc, cadre, reference);
  }

  // Plus de champ « Légende » (1.17) : une légende déjà saisie reste dans la note, non affichée.
  return enveloppe;
}

/** Part de la hauteur de la fenêtre qu'une image peut occuper, comme `ImageRef.PART_HAUTEUR`. */
const PART_HAUTEUR_IMAGE = 0.75;
const LARGEUR_IMAGE_MIN = 48;

function rapportImage(reference) {
  return reference.width > 0 && reference.height > 0 ? reference.width / reference.height : 4 / 3;
}

/** Taille d'origine en pixels CSS (un pixel de l'image par pixel CSS, comme le navigateur à 100 %). */
function largeurOrigine(reference) {
  return reference.width > 0 ? reference.width : Infinity;
}

/**
 * Largeur CSS d'une image.
 *
 * Le navigateur a sa propre taille (`largeurPc`, 1.22), indépendante de celle du téléphone : les
 * deux écrans n'ont ni la même taille ni les mêmes proportions, et une taille commune était
 * forcément mauvaise d'un côté.
 *
 * - **Automatique** : l'image entière, adaptée à la fenêtre — la largeur de la page, sans
 *   dépasser les trois quarts de la hauteur de la fenêtre (`vh` : suit son redimensionnement) —
 *   et **jamais au-delà de sa taille d'origine** (1.23) : une petite image n'est pas étirée.
 * - **Choisie** : la largeur exacte, jusqu'à la taille d'origine même plus large que la page
 *   (le bloc défile alors de côté, voir `.image-bloc` dans app.css).
 */
function largeurCss(reference) {
  if (reference.largeurPc > 0) return reference.largeurPc + 'px';
  const parHauteur = (PART_HAUTEUR_IMAGE * 100 * rapportImage(reference)).toFixed(2) + 'vh';
  const origine = largeurOrigine(reference);
  return 'min(100%, ' + parHauteur + (isFinite(origine) ? ', ' + origine + 'px' : '') + ')';
}

/**
 * Redimensionnement par les quatre coins de l'image, comme dans Word (1.16).
 *
 * ## Pourquoi des événements de pointeur, et pas la souris
 * `pointerdown` / `pointermove` couvrent d'un coup la souris, le stylet et **le doigt**.
 *
 * ## Le coin opposé reste en place
 * Tirer un coin de droite élargit vers la droite ; tirer un coin de gauche élargit vers la
 * gauche. La largeur est celle qui sépare le pointeur du bord opposé, en pixels CSS — la taille
 * du navigateur seul (`largeurPc`, 1.22) —, jusqu'à la taille d'origine (1.23). Double-clic :
 * bascule entre la taille d'origine et l'automatique (adaptée à la fenêtre).
 *
 * ⚠️ Le suivi se fait sur `window`, pas sur la poignée : `setPointerCapture` échoue en silence
 * dans plusieurs situations et le geste s'arrêtait alors au premier centimètre (piège payé en 1.5).
 *
 * L'enregistrement n'a lieu qu'au relâchement : enregistrer à chaque pixel réécrirait — et
 * rechiffrerait, dans un coffre — la note des dizaines de fois par seconde.
 */
function poigneesDAngle(bloc, cadre, reference, options) {
  // Image de cellule (1.27, D-064) : son identifiant pour `/api/image-taille`, et sa largeur CSS.
  const image = options && options.image;
  const largeurDe = (options && options.largeurCss) || largeurCss;
  const place = () => (cadre.parentNode ? cadre.parentNode.clientWidth : 0);
  // Jusqu'à la taille d'origine ; à défaut de la connaître, la largeur de la page.
  const maximum = () => {
    const origine = largeurOrigine(reference);
    return isFinite(origine) ? Math.max(origine, LARGEUR_IMAGE_MIN) : place();
  };
  // Pourcentage de la taille d'origine, comme une visionneuse de photos.
  const pourcent = (px) => {
    const origine = largeurOrigine(reference);
    return isFinite(origine) ? Math.round(px / origine * 100) + ' %' : '';
  };
  let largeur = 0;
  const valeur = element('span', 'taille-valeur', '');
  cadre.appendChild(valeur);

  const appliquer = (largeurPc) => {
    reference.largeurPc = largeurPc;
    cadre.style.width = largeurDe(reference);
  };

  ['hg', 'hd', 'bg', 'bd'].forEach((coin) => {
    // Le coin bas-droit garde la classe historique `poignee-taille` : le pilote du test
    // navigateur la cherche.
    const poignee = element('span', 'coin coin-' + coin + (coin === 'bd' ? ' poignee-taille' : ''));
    poignee.title = 'Faire glisser pour redimensionner — double-clic : taille d’origine / adaptée à la fenêtre';
    const aGauche = coin === 'hg' || coin === 'bg';
    // Bord opposé au départ du geste. Dans une cellule, la colonne suit l'image : relire le bord
    // à chaque mouvement le ferait glisser sous le pointeur, et l'image fondait d'elle-même.
    let bordFixe = null;

    const deplacer = (evenement) => {
      const max = maximum();
      if (max <= 0) return;
      const boite = cadre.getBoundingClientRect();
      const gauche = bordFixe ? bordFixe.gauche : boite.left;
      const droite = bordFixe ? bordFixe.droite : boite.right;
      const largeurPx = aGauche ? droite - evenement.clientX : evenement.clientX - gauche;
      largeur = Math.round(Math.min(max, Math.max(Math.min(LARGEUR_IMAGE_MIN, max), largeurPx)));
      cadre.style.width = largeur + 'px';
      valeur.textContent = pourcent(largeur);
    };
    const terminer = () => {
      window.removeEventListener('pointermove', deplacer);
      window.removeEventListener('pointerup', terminer);
      window.removeEventListener('pointercancel', terminer);
      cadre.classList.remove('redim');
      appliquer(largeur);
      enregistrerTaille(bloc, largeur, image);
    };
    poignee.addEventListener('pointerdown', (evenement) => {
      evenement.preventDefault();
      evenement.stopPropagation();
      // Le geste part de la largeur réellement affichée.
      const depart = cadre.getBoundingClientRect();
      largeur = Math.round(depart.width);
      bordFixe = image ? { gauche: depart.left, droite: depart.right } : null;
      valeur.textContent = pourcent(largeur);
      cadre.classList.add('redim');
      window.addEventListener('pointermove', deplacer);
      window.addEventListener('pointerup', terminer);
      window.addEventListener('pointercancel', terminer);
    });
    poignee.addEventListener('dblclick', () => {
      // Automatique ↔ taille d'origine (la souris ne peut pas tirer au-delà de la fenêtre).
      const origine = largeurOrigine(reference);
      const largeurPc = reference.largeurPc > 0 || !isFinite(origine) ? 0 : Math.round(origine);
      appliquer(largeurPc);
      enregistrerTaille(bloc, largeurPc, image);
    });
    cadre.appendChild(poignee);
  });
}

async function enregistrerTaille(bloc, largeurPc, image) {
  if (!note || !note.modifiable) return;
  try {
    const corps = { id: note.id, bloc: bloc.id, largeurPc: largeurPc };
    if (image) corps.image = image;
    const reponse = await api('/api/image-taille', { corps: corps });
    // La copie locale suit, pour qu'un enregistrement ultérieur de la note ne réécrive
    // pas l'ancienne largeur par-dessus celle qu'on vient de poser (pour une image de cellule,
    // `poigneesDAngle` a déjà modifié la référence du tableau).
    if (bloc.image && !image) bloc.image.largeurPc = largeurPc;
    // Et la date de référence aussi : le téléphone vient de modifier la note, la page doit le
    // savoir sous peine de se voir refuser son prochain enregistrement en 409.
    if (reponse && reponse.modifie) note.base = reponse.modifie;
  } catch (e) {
    signaler(e.message);
  }
}

/** Au-delà, l'image est réencodée avant l'envoi, comme `ImageStore.OCTETS_MAX`. */
const OCTETS_MAX_WEB = 16 * 1024 * 1024;

/** Formats que le téléphone garde tels quels (`ImageStore.typeConserve`). */
const TYPES_CONSERVES = ['image/jpeg', 'image/png', 'image/webp', 'image/gif'];

/**
 * Prépare l'image à envoyer, en base64 — **le fichier d'origine, à sa résolution** (1.24).
 *
 * Jusqu'à la 1.23, toute image était ramenée ici à 2048 pixels de côté : une capture de
 * 3440 × 1440 arrivait en 2048 × 857, et sa « taille d'origine » dans la note n'était plus la
 * sienne. Désormais le fichier part tel quel, sauf s'il dépasse 16 Mo ou si son format n'est pas
 * affichable partout (HEIC, BMP…) : il est alors réencodé en JPEG, à pleine résolution d'abord,
 * puis réduit seulement si c'est indispensable pour passer sous le plafond.
 */
function reduireImage(fichier) {
  if (TYPES_CONSERVES.indexOf(fichier.type) >= 0 && fichier.size <= OCTETS_MAX_WEB) {
    return new Promise((resoudre, rejeter) => {
      const lecteur = new FileReader();
      lecteur.onload = () => {
        const url = String(lecteur.result || '');
        resoudre(url.slice(url.indexOf(',') + 1));
      };
      lecteur.onerror = () => rejeter(new Error('Lecture de l’image impossible.'));
      lecteur.readAsDataURL(fichier);
    });
  }
  return reencoderImage(fichier);
}

/**
 * Réencode en JPEG via un canevas. L'image intermédiaire passe par un objet local (`blob:`) et
 * non par une URL `data:` : la politique de sécurité du pont autorise le premier, pas le second.
 */
function reencoderImage(fichier) {
  return new Promise((resoudre, rejeter) => {
    const url = URL.createObjectURL(fichier);
    const image = new Image();
    image.onerror = () => {
      URL.revokeObjectURL(url);
      rejeter(new Error("Ce fichier n'est pas une image que le navigateur sait lire."));
    };
    image.onload = () => {
      URL.revokeObjectURL(url);
      try {
        let facteur = 1;
        for (let essai = 0; essai < 6; essai++) {
          const toile = document.createElement('canvas');
          toile.width = Math.max(1, Math.round(image.width * facteur));
          toile.height = Math.max(1, Math.round(image.height * facteur));
          toile.getContext('2d').drawImage(image, 0, 0, toile.width, toile.height);
          const encodee = toile.toDataURL('image/jpeg', 0.92);
          const base64 = encodee.slice(encodee.indexOf(',') + 1);
          // Taille réelle des octets : trois quarts du base64.
          if (base64.length * 3 / 4 <= OCTETS_MAX_WEB) {
            resoudre(base64);
            return;
          }
          facteur *= 0.75;
        }
        rejeter(new Error('Image trop volumineuse.'));
      } catch (e) {
        rejeter(new Error('Image trop grande pour être préparée par le navigateur.'));
      }
    };
    image.src = url;
  });
}


function largeur(bloc) {
  return (bloc.table && bloc.table.rows[0]) ? bloc.table.rows[0].length : 0;
}

/**
 * Un « + » posé à cheval sur une séparation du tableau.
 *
 * `mousedown` est neutralisé : sinon le clic retire le focus à la cellule en cours, ce qui
 * relance un dessin de la note pendant que le clic est traité — le bouton disparaîtrait sous
 * le pointeur. Le dessin est donc laissé à `operationTableau`, qui enregistre puis relit.
 */
function plusInsertion(classe, titre, action) {
  const b = element('button', 'plus-insertion ' + classe, '+');
  b.type = 'button';
  b.title = titre;
  b.setAttribute('aria-label', titre);
  b.addEventListener('mousedown', (e) => e.preventDefault());
  b.addEventListener('click', action);
  return b;
}

/*
 * ------------------------------------------------------------------ cellules
 *
 * Une cellule s'affiche RENDUE — couleurs, tailles, liens — et ne devient un champ de saisie
 * qu'au clic, comme un paragraphe. Un `<input>` ne sait afficher qu'une seule couleur : c'est
 * pour cela que les couleurs posées sur le téléphone n'apparaissaient pas ici.
 *
 * Glisser la souris d'une cellule à l'autre choisit un rectangle de cellules (Maj+clic
 * l'étend) ; la barre de mise en forme agit alors sur tout leur texte. Un clic simple ouvre la
 * cellule en saisie ; une portion de texte sélectionnée dans le champ se colore seule.
 */

/** Rectangle de cellules choisi à la souris : { blocId, ancre:{l,c}, bout:{l,c} }. */
let choixCellules = null;
/** Glissement en cours : { blocId, depart:{l,c}, bouge }. */
let glissement = null;

function spansCellule(bloc, l, c) {
  const portions = bloc.table && bloc.table.cellSpans;
  return (portions && portions[l + ':' + c]) || [];
}

function bornesChoix(choix) {
  return {
    l0: Math.min(choix.ancre.l, choix.bout.l), l1: Math.max(choix.ancre.l, choix.bout.l),
    c0: Math.min(choix.ancre.c, choix.bout.c), c1: Math.max(choix.ancre.c, choix.bout.c)
  };
}

function cellulesDuChoix(choix) {
  const b = bornesChoix(choix);
  const liste = [];
  for (let l = b.l0; l <= b.l1; l++) {
    for (let c = b.c0; c <= b.c1; c++) liste.push({ ligne: l, colonne: c });
  }
  return liste;
}

/** Surligne les cellules choisies dans le tableau affiché. */
function marquerChoix(tableau, blocId) {
  tableau.querySelectorAll('td.cellule').forEach((td) => td.classList.remove('choisie'));
  if (!choixCellules || choixCellules.blocId !== blocId) return;
  const b = bornesChoix(choixCellules);
  tableau.querySelectorAll('td.cellule').forEach((td) => {
    const l = Number(td.dataset.l);
    const c = Number(td.dataset.c);
    if (l >= b.l0 && l <= b.l1 && c >= b.c0 && c <= b.c1) td.classList.add('choisie');
  });
}

function oublierChoix() {
  if (!choixCellules) return;
  const blocId = choixCellules.blocId;
  choixCellules = null;
  document.querySelectorAll('table.tableau').forEach((t) => marquerChoix(t, blocId));
  if (selection && selection.entiere) {
    selection = null;
  }
}

/** La barre de mise en forme agit désormais sur les cellules choisies. */
function choixVersSelection() {
  if (!choixCellules) return;
  selection = { blocId: choixCellules.blocId, cellules: cellulesDuChoix(choixCellules), entiere: true };
}

function remplirRendu(rendu, bloc, l, c) {
  rendu.textContent = '';
  const texte = (bloc.table.rows[l] || [])[c] || '';
  if (texte) rendu.appendChild(rendreTexte(texte, spansCellule(bloc, l, c)));
  else rendu.appendChild(document.createTextNode('\u00a0'));
}

/** Ouvre une cellule en saisie, curseur à la fin. */
function ouvrirCellule(tableau, l, c) {
  const td = tableau.querySelector('td.cellule[data-l="' + l + '"][data-c="' + c + '"]');
  if (!td) return;
  const rendu = td.querySelector('.cellule-rendu');
  const champ = td.querySelector('input');
  rendu.hidden = true;
  champ.hidden = false;
  champ.focus();
  const fin = champ.value.length;
  champ.setSelectionRange(fin, fin);
}

/*
 * Collage d'un tableau copié dans Excel ou sur une page web.
 *
 * Le navigateur offre deux versions de ce qui a été copié : du HTML (un vrai `<table>`, avec
 * les couleurs) et du texte brut (cellules séparées par des tabulations). Le HTML est lu de
 * préférence ; il est analysé par `DOMParser`, dont le document est **inerte** — ni script
 * exécuté, ni image chargée — et rien n'en est jamais inséré dans la page.
 */
function grilleDepuisPressePapiers(donnees) {
  const html = donnees.getData('text/html');
  if (html && /<table/i.test(html)) {
    const grille = grilleHtml(html);
    if (grille && grille.length) return grille;
  }
  const texte = donnees.getData('text/plain');
  if (!texte || texte.indexOf('\t') < 0) return null;
  return grilleTexte(texte);
}

function grilleHtml(html) {
  /*
   * ⚠️ Les styles sont retirés AVANT l'analyse.
   *
   * Même dans un document inerte, le navigateur tente d'appliquer les `<style>` et les attributs
   * `style` — et la politique de sécurité du pont (`style-src 'self'`) les bloque en remplissant
   * la console d'erreurs. On lit donc la feuille de style dans le texte brut, et les attributs
   * `style` sont renommés en `data-36-style`, simples données que personne n'applique.
   */
  const classes = couleursDesClasses(html);
  const nettoye = html
    .replace(/<style[\s\S]*?<\/style\s*>/gi, '')
    .replace(/(<[^>]*?\s)style(\s*=)/gi, '$1data-36-style$2');
  const doc = new DOMParser().parseFromString(nettoye, 'text/html');
  const table = doc.querySelector('table');
  if (!table) return null;
  const grille = [];
  Array.from(table.rows).forEach((tr, r) => {
    if (!grille[r]) grille[r] = [];
    let c = 0;
    Array.from(tr.cells).forEach((td) => {
      while (grille[r][c] !== undefined) c++;
      grille[r][c] = { texte: texteDeCellule(td), couleur: couleurDeCellule(td, classes) };
      // Cellules fusionnées : la forme d'origine est gardée, les cases couvertes restent vides.
      const hauteur = Math.min(Math.max(1, td.rowSpan || 1), 50);
      const largeur = Math.min(Math.max(1, td.colSpan || 1), 50);
      for (let dr = 0; dr < hauteur; dr++) {
        if (!grille[r + dr]) grille[r + dr] = [];
        for (let dc = 0; dc < largeur; dc++) {
          if (dr === 0 && dc === 0) continue;
          if (grille[r + dr][c + dc] === undefined) grille[r + dr][c + dc] = { texte: '', couleur: null };
        }
      }
      c += largeur;
    });
  });
  const largeurMax = grille.reduce((m, ligne) => Math.max(m, ligne ? ligne.length : 0), 0);
  return grille.map((ligne) => {
    const pleine = [];
    for (let c = 0; c < largeurMax; c++) pleine.push((ligne && ligne[c]) || { texte: '', couleur: null });
    return pleine;
  });
}

function texteDeCellule(td) {
  td.querySelectorAll('br').forEach((br) => br.replaceWith('\u0001'));
  return (td.textContent || '')
    .replace(/\s+/g, ' ')
    .split('\u0001').map((morceau) => morceau.trim()).join('\n')
    .trim();
}

/** Couleurs des classes d'une feuille de style collée (Excel écrit `.xl65 { color: red }`). */
function couleursDesClasses(html) {
  const carte = {};
  const feuilles = /<style[^>]*>([\s\S]*?)<\/style\s*>/gi;
  let feuille;
  while ((feuille = feuilles.exec(html)) !== null) {
    const regle = /\.([\w-]+)\s*\{([^}]*)\}/g;
    let trouve;
    while ((trouve = regle.exec(feuille[1])) !== null) {
      const couleur = couleurDeclaree(trouve[2]);
      if (couleur) carte[trouve[1]] = couleur;
    }
  }
  return carte;
}

function couleurDeclaree(declarations) {
  const trouve = /(?:^|[;\s{])color\s*:\s*([^;"]+)/i.exec(declarations || '');
  return trouve ? trouve[1].trim() : null;
}

function couleurDeCellule(td, classes) {
  const noeuds = [td].concat(Array.from(td.querySelectorAll('*')));
  for (const noeud of noeuds) {
    let css = couleurDeclaree(noeud.getAttribute('data-36-style'));
    if (!css && noeud.tagName === 'FONT') css = noeud.getAttribute('color');
    if (!css) {
      for (const nom of Array.from(noeud.classList || [])) {
        if (classes[nom]) { css = classes[nom]; break; }
      }
    }
    if (css) return indexPalette(css);
  }
  return null;
}

let pinceau = null;

/**
 * Teinte de la palette la plus proche d'une couleur CSS. Le noir, le blanc et les gris très
 * sombres ou très clairs sont la couleur « normale » du texte : aucune teinte n'est posée, sinon
 * un tableau Excel ordinaire deviendrait illisible en thème sombre.
 */
function indexPalette(css) {
  if (!pinceau) pinceau = document.createElement('canvas').getContext('2d');
  if (!pinceau) return null;
  pinceau.fillStyle = '#010203';
  pinceau.fillStyle = css;
  const valeur = pinceau.fillStyle;
  if (valeur === '#010203') return null;  // couleur non reconnue (« windowtext »…)
  const rgb = rvb(valeur);
  if (!rgb) return null;
  const ecart = Math.max(rgb[0], rgb[1], rgb[2]) - Math.min(rgb[0], rgb[1], rgb[2]);
  const lumiere = (rgb[0] + rgb[1] + rgb[2]) / 3;
  if (ecart < 40 && (lumiere < 80 || lumiere > 225)) return null;
  let meilleur = null;
  let distance = Infinity;
  TEINTES.forEach((teinte, index) => {
    const t = rvb(teinte);
    const d = (t[0] - rgb[0]) ** 2 + (t[1] - rgb[1]) ** 2 + (t[2] - rgb[2]) ** 2;
    if (d < distance) { distance = d; meilleur = index; }
  });
  return meilleur;
}

function rvb(valeur) {
  let m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})/i.exec(valeur);
  if (m) return [parseInt(m[1], 16), parseInt(m[2], 16), parseInt(m[3], 16)];
  m = /rgba?\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)/i.exec(valeur);
  return m ? [Number(m[1]), Number(m[2]), Number(m[3])] : null;
}

/** Texte tabulé (Excel, Google Sheets), guillemets compris pour les cellules multilignes. */
function grilleTexte(brut) {
  const texte = brut.replace(/\r\n?/g, '\n').replace(/\n$/, '');
  const lignes = [];
  let ligne = [];
  let champ = '';
  let guillemets = false;
  for (let i = 0; i < texte.length; i++) {
    const car = texte[i];
    if (guillemets) {
      if (car === '"') {
        if (texte[i + 1] === '"') { champ += '"'; i++; } else guillemets = false;
      } else champ += car;
    } else if (car === '"' && champ === '') guillemets = true;
    else if (car === '\t') { ligne.push(champ); champ = ''; }
    else if (car === '\n') { ligne.push(champ); lignes.push(ligne); ligne = []; champ = ''; }
    else champ += car;
  }
  ligne.push(champ);
  lignes.push(ligne);
  return lignes.map((l) => l.map((t) => ({ texte: t, couleur: null })));
}

/**
 * Colle une grille à partir de la cellule visée. Une seule cellule copiée reste un collage
 * ordinaire dans le champ ; dès qu'il y a plusieurs cellules, chacune garde sa place.
 */
function gererCollage(evenement, bloc, l, c) {
  if (!note || !note.modifiable || !evenement.clipboardData) return;
  const grille = grilleDepuisPressePapiers(evenement.clipboardData);
  if (!grille || !grille.length || (grille.length === 1 && grille[0].length <= 1)) {
    // Une image seule (capture d'écran, « Copier l'image ») va dans la cellule (1.27). Pas s'il y
    // a du texte : Excel et Word joignent une image de ce qu'on copie, c'est le texte qu'on veut.
    const texte = evenement.clipboardData.getData('text/plain') || '';
    const image = texte.trim() ? null : fichierImageDuPressePapiers(evenement.clipboardData);
    if (image) {
      evenement.preventDefault();
      envoyerImageCellule(bloc, l, c, image);
    }
    return;
  }
  evenement.preventDefault();
  collerGrille(bloc, l, c, grille);
}

async function collerGrille(bloc, l, c, grille) {
  try {
    await enregistrerSiBesoin();
    const reponse = await api('/api/coller', {
      corps: { id: note.id, bloc: bloc.id, ligne: l, colonne: c, cellules: grille }
    });
    const hauteur = grille.length;
    const largeurCollee = grille.reduce((m, ligne) => Math.max(m, ligne.length), 0);
    choixCellules = { blocId: bloc.id, ancre: { l: l, c: c }, bout: { l: l + hauteur - 1, c: c + largeurCollee - 1 } };
    choixVersSelection();
    await rechargerNote();
    signaler('Collé : ' + hauteur + ' ligne(s) × ' + largeurCollee + ' colonne(s)' +
      (reponse && reponse.lignes ? ' — tableau de ' + reponse.lignes + ' × ' + reponse.colonnes : ''));
  } catch (e) {
    signaler(e.message);
  }
}

/** Un fichier image du presse-papiers (capture d'écran, « Copier l'image »), ou `null`. */
function fichierImageDuPressePapiers(donnees) {
  const elements = Array.from(donnees.items || []);
  for (const element of elements) {
    if (element.kind === 'file' && /^image\//.test(element.type)) {
      const fichier = element.getAsFile();
      if (fichier) return fichier;
    }
  }
  return Array.from(donnees.files || []).find((f) => /^image\//.test(f.type)) || null;
}

/**
 * Collage avec des cellules choisies, appelé par la page Word avant son propre collage : la page
 * garde souvent le focus pendant qu'on choisit des cellules à la souris. Rend vrai si le collage
 * a été pris en charge (tableau ou image dans les cellules).
 */
function collerDansLeChoix(evenement) {
  if (!choixCellules || !note) return false;
  const bloc = note.blocs.find((b) => b.id === choixCellules.blocId);
  if (!bloc || !bloc.table) return false;
  const b = bornesChoix(choixCellules);
  gererCollage(evenement, bloc, b.l0, b.c0);
  return evenement.defaultPrevented;
}

/*
 * ------------------------------------------------------------------ images des cellules (1.27)
 *
 * Décision D-064, partagée avec 36Note pour Windows : `table.cellImages` = { "ligne:colonne" :
 * [ImageRef…] }, affichées sous le texte de la cellule, dans l'ordre. Une image naît par
 * `POST /api/image` (bloc, ligne, colonne) : le téléphone pose son fichier chiffré, sa clé, puis
 * la page relit la note. La retirer passe par la page (annulable), sa largeur par
 * `/api/image-taille` (`image`), comme pour un bloc image.
 */

function imagesCellule(bloc, l, c) {
  const images = bloc.table && bloc.table.cellImages;
  return (images && images[l + ':' + c]) || [];
}

/**
 * Largeur CSS d'une image de cellule. Automatique : la taille d'origine, bornée à la largeur
 * d'une colonne (la place du tableau partagée entre ses colonnes, mesurée sur `.tableau-boite`
 * en unités de conteneur — une largeur en % se calculerait d'après la colonne, elle-même
 * calculée d'après l'image) et aux trois quarts de la hauteur de la fenêtre. Choisie
 * (`largeurPc`) : la largeur exacte, la colonne s'élargit.
 */
function largeurCssCellule(reference, colonnes, modifiable) {
  if (reference.largeurPc > 0) return reference.largeurPc + 'px';
  const marges = modifiable ? 56 : 0;
  const colonne = 'max(' + LARGEUR_IMAGE_MIN + 'px, calc((100cqw - ' + marges + 'px) / ' + Math.max(1, colonnes) + ' - 24px))';
  const parHauteur = (PART_HAUTEUR_IMAGE * 100 * rapportImage(reference)).toFixed(2) + 'vh';
  const origine = largeurOrigine(reference);
  return 'min(' + colonne + ', ' + parHauteur + (isFinite(origine) ? ', ' + origine + 'px' : '') + ')';
}

/** Les images d'une cellule, chargées par `fetch` (jamais `<img src>` : le jeton ne suivrait pas). */
function dessinerImagesCellule(bloc, l, c, colonnes) {
  const images = imagesCellule(bloc, l, c);
  if (!images.length) return null;
  const boite = element('div', 'cellule-images');
  images.forEach((reference) => {
    const cadre = element('div', 'cadre-image image-cellule');
    cadre.dataset.image = reference.id;
    cadre.style.width = largeurCssCellule(reference, colonnes, note.modifiable);
    const image = document.createElement('img');
    image.alt = 'Image de la cellule';
    image.draggable = false;
    image.style.width = '100%';
    cadre.appendChild(image);
    // Ni choix de cellules ni ouverture du champ depuis l'image : ses coins et sa croix servent.
    cadre.addEventListener('mousedown', (e) => {
      e.stopPropagation();
      if (e.target === image) e.preventDefault();
    });
    fetch('/api/image?note=' + encodeURIComponent(note.id) + '&bloc=' + encodeURIComponent(bloc.id) +
      '&image=' + encodeURIComponent(reference.id) + '&v=' + encodeURIComponent(reference.version || 0), {
      headers: { 'X-36-Jeton': jeton || '' }
    }).then((reponse) => {
      if (!reponse.ok) throw new Error('statut ' + reponse.status);
      return reponse.blob();
    }).then((donnees) => {
      image.src = URL.createObjectURL(donnees);
    }).catch(() => {
      cadre.classList.add('introuvable');
      cadre.title = 'Image introuvable sur le téléphone.';
    });
    if (note.modifiable) {
      poigneesDAngle(bloc, cadre, reference, {
        image: reference.id,
        largeurCss: (r) => largeurCssCellule(r, colonnes, true)
      });
      const retirer = element('button', 'retirer-image', '✕');
      retirer.type = 'button';
      retirer.title = 'Retirer l’image de la cellule';
      retirer.setAttribute('aria-label', retirer.title);
      retirer.addEventListener('mousedown', (e) => { e.preventDefault(); e.stopPropagation(); });
      retirer.addEventListener('click', (e) => {
        e.stopPropagation();
        retirerImageCellule(bloc.id, reference.id);
      });
      cadre.appendChild(retirer);
    }
    boite.appendChild(cadre);
  });
  return boite;
}

/** Retire une image de sa cellule, dans la page (annulable par Ctrl+Z, enregistrée ensuite). */
function retirerImageCellule(blocId, imageId) {
  if (!note || !note.modifiable) return;
  const faire = () => {
    const bloc = note.blocs.find((b) => b.id === blocId);
    const images = bloc && bloc.table && bloc.table.cellImages;
    if (!images) return;
    Object.keys(images).forEach((cle) => {
      images[cle] = images[cle].filter((i) => i.id !== imageId);
      // Jamais de liste vide (D-064) : une cellule sans image n'a pas d'entrée.
      if (!images[cle].length) delete images[cle];
    });
    if (!Object.keys(images).length) delete bloc.table.cellImages;
  };
  if (typeof Word !== 'undefined' && Word.commande) {
    Word.commande(faire);
  } else {
    faire();
    dessinerBlocs();
    toucher();
  }
  signaler('Image retirée de la cellule.');
}

/**
 * Envoie une image dans une cellule : le téléphone la pose (fichier chiffré, sa clé), la page
 * relit la note. Le fichier d'origine part tel quel, comme pour un bloc image (1.24).
 */
async function envoyerImageCellule(bloc, l, c, fichier) {
  if (!note || !note.modifiable) return;
  try {
    if (typeof Word !== 'undefined' && Word.retenir) Word.retenir();
    await enregistrerSiBesoin();
    signaler('Préparation de l’image…');
    const donnees = await reduireImage(fichier);
    const reponse = await api('/api/image', {
      corps: { id: note.id, bloc: bloc.id, ligne: l, colonne: c, donnees: donnees }
    });
    if (reponse && reponse.modifie) note.base = reponse.modifie;
    await rechargerNote();
    if (typeof Word !== 'undefined' && Word.stabiliser) Word.stabiliser();
    signaler('Image ajoutée dans la cellule.');
  } catch (e) {
    signaler(e.message);
  }
}

/** Cellule où poser une image : celle du haut à gauche du choix, ou celle dont le champ est ouvert. */
function celluleCibleDImage() {
  if (!note) return null;
  if (choixCellules) {
    const b = bornesChoix(choixCellules);
    return { blocId: choixCellules.blocId, l: b.l0, c: b.c0 };
  }
  const actif = document.activeElement;
  const td = actif && actif.tagName === 'INPUT' && actif.closest && actif.closest('td.cellule');
  const figure = td && td.closest('figure[data-bloc]');
  if (!td || !figure) return null;
  return { blocId: figure.dataset.bloc, l: Number(td.dataset.l), c: Number(td.dataset.c) };
}

/** Bouton « 🖼 Image » d'un tableau, ou du ruban avec une cellule visée. */
function imageDansCellule(cible, fichier) {
  const bloc = note && note.blocs.find((b) => b.id === cible.blocId);
  if (!bloc || !bloc.table) return;
  envoyerImageCellule(bloc, cible.l, cible.c, fichier);
}

document.addEventListener('mouseup', (evenement) => {
  if (!glissement) return;
  const fini = glissement;
  glissement = null;
  if (!fini.bouge && !evenement.shiftKey) {
    // Un simple clic : la cellule s'ouvre en saisie.
    const td = evenement.target && evenement.target.closest && evenement.target.closest('td.cellule');
    const tableau = td && td.closest('table.tableau');
    oublierChoix();
    if (tableau) ouvrirCellule(tableau, fini.depart.l, fini.depart.c);
    return;
  }
  choixVersSelection();
});

// Cliquer ailleurs que dans un tableau ou sur la barre de mise en forme oublie le choix.
document.addEventListener('mousedown', (evenement) => {
  const cible = evenement.target;
  if (!choixCellules || !cible || !cible.closest) return;
  // Le ruban de la vue Word agit sur les cellules choisies, comme la barre de mise en forme : un
  // clic dessus ne doit pas les oublier (c'était la panne de la 1.15 : la couleur ne trouvait plus
  // aucune cellule à colorer).
  // Les outils d'un tableau (« ⧉ Copier »…) agissent eux aussi sur le choix (1.19).
  if (cible.closest('table.tableau') || cible.closest('#barre-style') || cible.closest('#word .ruban') ||
      cible.closest('.w-objet-outils')) return;
  oublierChoix();
});

// Ctrl+V avec des cellules choisies (aucun champ ouvert) : collage à partir du coin haut-gauche.
document.addEventListener('paste', (evenement) => {
  if (evenement.defaultPrevented || !choixCellules || !note) return;
  const actif = document.activeElement;
  if (actif && (actif.tagName === 'INPUT' || actif.tagName === 'TEXTAREA')) return;
  const bloc = note.blocs.find((b) => b.id === choixCellules.blocId);
  if (!bloc) return;
  const b = bornesChoix(choixCellules);
  gererCollage(evenement, bloc, b.l0, b.c0);
});

/*
 * ------------------------------------------------------------------ copier des cellules (1.19)
 *
 * Ctrl+C sur des cellules choisies — ou le bouton « ⧉ Copier » d'un tableau — met dans le
 * presse-papiers les deux formes qu'écrit Excel : du texte tabulé, que toute application sait
 * coller, et un `<table>` HTML qui garde couleurs et gras. Collé dans une note (ici ou sur le
 * téléphone), il redevient un tableau ; collé dans Excel ou Word aussi.
 */

/** Demande du bouton « ⧉ Copier » : { blocId, bornes }, lue par l'écouteur `copy`. */
let copieDemandee = null;

function echapperHtml(texte) {
  return String(texte).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}

/** Texte tabulé à la façon d'Excel : une cellule à tabulation, retour ou guillemet est entre guillemets. */
function texteTabule(lignes) {
  return lignes.map((ligne) => ligne.map((cellule) =>
    /[\t\n"]/.test(cellule) ? '"' + cellule.replace(/"/g, '""') + '"' : cellule).join('\t')).join('\n');
}

function htmlDesCellules(bloc, b) {
  const entete = bloc.table.headerRow;
  let html = '<table border="1" style="border-collapse:collapse">';
  for (let l = b.l0; l <= b.l1; l++) {
    html += '<tr>';
    for (let c = b.c0; c <= b.c1; c++) {
      const texte = (bloc.table.rows[l] || [])[c] || '';
      // La mise en forme retenue est celle qui couvre toute la cellule.
      const entieres = spansCellule(bloc, l, c).filter((s) => texte && s.start <= 0 && s.end >= texte.length);
      const teinte = entieres.map((s) => s.colorIndex).find((i) => i !== null && i !== undefined);
      const balise = entete && l === 0 ? 'th' : 'td';
      let contenu = echapperHtml(texte).replace(/\n/g, '<br>');
      if (entieres.some((s) => s.bold)) contenu = '<b>' + contenu + '</b>';
      if (entieres.some((s) => s.italic)) contenu = '<i>' + contenu + '</i>';
      if (entieres.some((s) => s.underline)) contenu = '<u>' + contenu + '</u>';
      if (entieres.some((s) => s.strike)) contenu = '<s>' + contenu + '</s>';
      html += '<' + balise + (teinte !== undefined && TEINTES[teinte] ? ' style="color:' + TEINTES[teinte] + '"' : '') + '>' +
        contenu + '</' + balise + '>';
    }
    html += '</tr>';
  }
  return html + '</table>';
}

function toutLeTableau(bloc) {
  return { l0: 0, c0: 0, l1: Math.max(0, bloc.table.rows.length - 1), c1: Math.max(0, largeur(bloc) - 1) };
}

/** Bouton « ⧉ Copier » d'un tableau : les cellules choisies dans ce tableau, sinon tout le tableau. */
function copierTableau(bloc) {
  const bornes = choixCellules && choixCellules.blocId === bloc.id ? bornesChoix(choixCellules) : toutLeTableau(bloc);
  copieDemandee = { blocId: bloc.id, bornes: bornes };
  let reussi = false;
  try {
    reussi = document.execCommand('copy');
  } catch (e) {
  }
  if (!reussi) {
    copieDemandee = null;
    signaler('Le navigateur a refusé la copie : choisissez les cellules puis Ctrl+C.');
  }
}

document.addEventListener('copy', (evenement) => {
  let cible = copieDemandee;
  copieDemandee = null;
  if (!cible) {
    if (evenement.defaultPrevented || !choixCellules || !note) return;
    // Une cellule ouverte en saisie : copie ordinaire de son texte sélectionné.
    const actif = document.activeElement;
    if (actif && (actif.tagName === 'INPUT' || actif.tagName === 'TEXTAREA')) return;
    cible = { blocId: choixCellules.blocId, bornes: bornesChoix(choixCellules) };
  }
  const bloc = note && note.blocs.find((b) => b.id === cible.blocId);
  if (!bloc || !bloc.table || !evenement.clipboardData) return;
  const b = cible.bornes;
  const lignes = [];
  for (let l = b.l0; l <= b.l1; l++) {
    const ligne = [];
    for (let c = b.c0; c <= b.c1; c++) ligne.push((bloc.table.rows[l] || [])[c] || '');
    lignes.push(ligne);
  }
  evenement.preventDefault();
  evenement.clipboardData.setData('text/plain', texteTabule(lignes));
  evenement.clipboardData.setData('text/html', htmlDesCellules(bloc, b));
  signaler('Copié : ' + lignes.length + ' ligne(s) × ' + (b.c1 - b.c0 + 1) + ' colonne(s).');
});

/*
 * Ctrl+C et Ctrl+A avec des cellules choisies (aucun champ ouvert).
 *
 * ⚠️ Ctrl+C est traité ici et non laissé au navigateur : sans texte sélectionné dans la page,
 * certains navigateurs ne déclenchent même pas l'événement `copy`. La copie est donc demandée
 * explicitement, pendant l'appui sur la touche — un geste de l'utilisateur, que la copie exige.
 */
document.addEventListener('keydown', (evenement) => {
  if (!(evenement.ctrlKey || evenement.metaKey) || !choixCellules || !note) return;
  const touche = evenement.key.toLowerCase();
  if (touche !== 'a' && touche !== 'c') return;
  const actif = document.activeElement;
  if (actif && (actif.tagName === 'INPUT' || actif.tagName === 'TEXTAREA')) return;
  const bloc = note.blocs.find((b) => b.id === choixCellules.blocId);
  if (!bloc || !bloc.table) return;
  evenement.preventDefault();
  if (touche === 'c') {
    copierTableau(bloc);
    return;
  }
  const tout = toutLeTableau(bloc);
  choixCellules = { blocId: bloc.id, ancre: { l: tout.l0, c: tout.c0 }, bout: { l: tout.l1, c: tout.c1 } };
  document.querySelectorAll('table.tableau').forEach((t) => marquerChoix(t, bloc.id));
  choixVersSelection();
});

function dessinerTableau(bloc) {
  const boite = element('div', 'tableau-boite');
  const table = element('table', 'tableau');
  const corps = document.createElement('tbody');
  const modifiable = note.modifiable;
  const lignes = bloc.table.rows || [];
  const colonnes = largeur(bloc);

  /*
   * Bandeau des colonnes : un ✕ par colonne, un « + » sur chaque séparation.
   *
   * Le « + » est porté par la case de GAUCHE et déborde sur la séparation. Il est positionné en
   * absolu, donc dessiné au-dessus de la case suivante et cliquable en entier — contrairement à
   * l'application, où ce qui déborde de son parent ne reçoit pas le toucher.
   */
  if (modifiable) {
    const outils = element('tr', 'outils');
    const coin = element('td', 'goutte');
    coin.appendChild(plusInsertion('gauche', 'Insérer une colonne au début',
      () => operationTableau(bloc, 'insererColonne', 0)));
    outils.appendChild(coin);
    for (let c = 0; c < colonnes; c++) {
      const td = element('td', 'outil-colonne');
      const supprimer = bouton('✕', () => operationTableau(bloc, 'supprimerColonne', c));
      supprimer.className = 'supprimer';
      supprimer.title = 'Supprimer la colonne ' + (c + 1);
      supprimer.disabled = colonnes <= 1;
      td.appendChild(supprimer);
      // Pas de « + » après la dernière colonne : « + colonne » fait déjà cet ajout.
      if (c < colonnes - 1) {
        const plus = plusInsertion('droite', 'Insérer une colonne ici',
          () => operationTableau(bloc, 'insererColonne', c + 1));
        plus.setAttribute('data-colonne', String(c + 1));
        td.appendChild(plus);
      }
      outils.appendChild(td);
    }
    outils.appendChild(element('td', 'fin'));
    corps.appendChild(outils);
  }

  lignes.forEach((ligne, indexLigne) => {
    const rangee = document.createElement('tr');
    if (bloc.table.headerRow && indexLigne === 0) rangee.className = 'entete';

    if (modifiable) {
      // Marge de gauche : le « + » est dessiné sur la séparation du BAS de la ligne.
      const goutte = element('td', 'goutte');
      if (indexLigne === 0 && !bloc.table.headerRow) {
        goutte.appendChild(plusInsertion('haut', 'Insérer une ligne au début',
          () => operationTableau(bloc, 'insererLigne', 0)));
      }
      if (indexLigne < lignes.length - 1) {
        const plus = plusInsertion('bas', 'Insérer une ligne ici',
          () => operationTableau(bloc, 'insererLigne', indexLigne + 1));
        plus.setAttribute('data-ligne', String(indexLigne + 1));
        goutte.appendChild(plus);
      }
      rangee.appendChild(goutte);
    }

    ligne.forEach((cellule, indexColonne) => {
      const case_ = element('td', 'cellule');
      case_.dataset.l = String(indexLigne);
      case_.dataset.c = String(indexColonne);
      const position = { l: indexLigne, c: indexColonne };

      const rendu = element('div', 'cellule-rendu');
      remplirRendu(rendu, bloc, indexLigne, indexColonne);
      const champ = document.createElement('input');
      champ.value = cellule;
      champ.readOnly = !note.modifiable;
      champ.hidden = true;

      case_.addEventListener('mousedown', (evenement) => {
        if (!modifiable || evenement.button !== 0) return;
        if (evenement.target === champ && !champ.hidden) return;   // sélection de texte dans le champ
        if (evenement.target.tagName === 'A') return;              // un lien s'ouvre
        evenement.preventDefault();
        if (evenement.shiftKey && choixCellules && choixCellules.blocId === bloc.id) {
          choixCellules.bout = position;
          marquerChoix(table, bloc.id);
          choixVersSelection();
          return;
        }
        glissement = { blocId: bloc.id, depart: position, bouge: false };
        choixCellules = { blocId: bloc.id, ancre: position, bout: position };
        marquerChoix(table, bloc.id);
      });
      case_.addEventListener('mouseenter', () => {
        if (!glissement || glissement.blocId !== bloc.id) return;
        if (choixCellules.bout.l === position.l && choixCellules.bout.c === position.c) return;
        glissement.bouge = true;
        choixCellules.bout = position;
        // Le champ ouvert se referme : on passe en choix de cellules.
        if (document.activeElement && document.activeElement.tagName === 'INPUT') document.activeElement.blur();
        marquerChoix(table, bloc.id);
      });

      const memoriser = () => {
        selection = {
          blocId: bloc.id,
          cellules: [{ ligne: indexLigne, colonne: indexColonne }],
          debut: champ.selectionStart,
          fin: champ.selectionEnd,
          entiere: false
        };
          };
      champ.addEventListener('input', () => {
        const cle = indexLigne + ':' + indexColonne;
        const portions = bloc.table.cellSpans && bloc.table.cellSpans[cle];
        if (portions && portions.length) {
          bloc.table.cellSpans[cle] = remapPortions(portions, bloc.table.rows[indexLigne][indexColonne] || '', champ.value);
        }
        bloc.table.rows[indexLigne][indexColonne] = champ.value;
        toucher();
      });
      champ.addEventListener('focus', memoriser);
      champ.addEventListener('select', memoriser);
      champ.addEventListener('keyup', memoriser);
      champ.addEventListener('mouseup', memoriser);
      champ.addEventListener('paste', (evenement) => gererCollage(evenement, bloc, indexLigne, indexColonne));
      champ.addEventListener('keydown', (evenement) => {
        if (evenement.key === 'Escape') champ.blur();
        if (evenement.key === 'Tab' || evenement.key === 'Enter') {
          evenement.preventDefault();
          let l = indexLigne;
          let c = indexColonne + (evenement.shiftKey ? -1 : 1);
          if (evenement.key === 'Enter') { l = indexLigne + (evenement.shiftKey ? -1 : 1); c = indexColonne; }
          if (c >= colonnes) { c = 0; l++; }
          if (c < 0) { c = colonnes - 1; l--; }
          if (l >= 0 && l < lignes.length) ouvrirCellule(table, l, c); else champ.blur();
        }
      });
      champ.addEventListener('blur', () => {
        // Retour au rendu, avec le texte frais ; les couleurs sont recalées par le téléphone à
        // l'enregistrement et reviennent exactes à la prochaine relecture.
        champ.hidden = true;
        rendu.hidden = false;
        remplirRendu(rendu, bloc, indexLigne, indexColonne);
        enregistrerSiBesoin();
      });

      case_.appendChild(rendu);
      case_.appendChild(champ);
      // Images de la cellule, sous son texte (1.27, D-064).
      const images = dessinerImagesCellule(bloc, indexLigne, indexColonne, colonnes);
      if (images) case_.appendChild(images);
      rangee.appendChild(case_);
    });

    if (modifiable) {
      const fin = element('td', 'fin');
      const supprimer = bouton('✕', () => operationTableau(bloc, 'supprimerLigne', indexLigne));
      supprimer.className = 'supprimer';
      supprimer.title = 'Supprimer la ligne ' + (indexLigne + 1);
      supprimer.disabled = lignes.length <= 1;
      fin.appendChild(supprimer);
      rangee.appendChild(fin);
    }
    corps.appendChild(rangee);
  });
  table.appendChild(corps);
  marquerChoix(table, bloc.id);
  boite.appendChild(table);
  return boite;
}

function bouton(texte, action) {
  const noeud = element('button', null, texte);
  noeud.type = 'button';
  noeud.addEventListener('click', action);
  return noeud;
}



// ------------------------------------------------------------------ enregistrement

function marquer(texte) {
  $('sauvegarde').textContent = texte;
}

function toucher() {
  if (!note || !note.modifiable) return;
  modifie = true;
  marquer('Modifié…');
  if (minuterie) clearTimeout(minuterie);
  minuterie = setTimeout(() => enregistrer(), ENREGISTREMENT_MS);
}

async function enregistrerSiBesoin() {
  if (modifie) await enregistrer();
}

async function enregistrer() {
  if (!note || !modifie) return;
  if (minuterie) {
    clearTimeout(minuterie);
    minuterie = null;
  }
  // La vue Word écrit dans sa page : son contenu rejoint `note.blocs` avant l'envoi.
  if (typeof Word !== 'undefined') Word.synchroniser();
  const cible = note;
  marquer('Enregistrement…');
  try {
    const reponse = await api('/api/note', {
      corps: {
        id: cible.id,
        titre: $('titre').value,
        // Date de modification connue à l'ouverture : le serveur refuse d'écraser une note que
        // le téléphone aurait modifiée entre temps.
        base: cible.base,
        blocs: cible.blocs,
        portionsAJour: true
      }
    });
    cible.base = reponse.modifie || cible.base;
    modifie = false;
    marquer('Enregistré');
    await rafraichir();
  } catch (e) {
    modifie = true;
    marquer('');
    signaler(e.message);
  }
}

// ------------------------------------------------------------------ actions

async function creer(type) {
  const titre = window.prompt(type === 'dossier' ? 'Nom du dossier' : 'Titre de la note', '');
  if (titre === null) return;
  try {
    const reponse = await api('/api/creer', {
      corps: { parent: dossierCourant || '', type: type, titre: titre.trim() }
    });
    await rafraichir();
    if (type === 'note') {
      const cree = arbre.find((it) => it.id === reponse.id);
      if (cree) await ouvrirNote(cree);
    }
  } catch (e) {
    signaler(e.message);
  }
}

async function supprimerNote() {
  if (!note) return;
  if (!window.confirm('Supprimer « ' + ($('titre').value || 'Sans titre') + ' » ? '
    + "Cette suppression est définitive et s'applique aussi sur le téléphone.")) return;
  const id = note.id;
  modifie = false;
  try {
    await api('/api/supprimer', { corps: { id: id } });
    note = null;
    $('editeur').hidden = true;
    $('accueil').hidden = false;
    await rafraichir();
  } catch (e) {
    signaler(e.message);
  }
}

async function copierMarkdown() {
  if (!note) return;
  await enregistrerSiBesoin();
  try {
    const donnees = await api('/api/markdown?id=' + encodeURIComponent(note.id));
    await copier(donnees.markdown || '');
  } catch (e) {
    signaler(e.message);
  }
}

/**
 * Copie dans le presse-papiers.
 *
 * `navigator.clipboard` n'existe **que dans un contexte sécurisé**, et le pont est en HTTP clair :
 * l'API moderne est donc absente ici. D'où le repli par `execCommand`, déprécié mais seul
 * disponible — et, s'il échoue aussi (politique du navigateur), la sélection du texte pour que
 * l'utilisateur fasse Ctrl+C lui-même plutôt que de rester devant un bouton sans effet.
 */
async function copier(texte) {
  if (navigator.clipboard && window.isSecureContext) {
    try {
      await navigator.clipboard.writeText(texte);
      signaler('Markdown copié.');
      return;
    } catch (e) {
    }
  }
  const zone = document.createElement('textarea');
  zone.value = texte;
  zone.style.position = 'fixed';
  zone.style.left = '-9999px';
  document.body.appendChild(zone);
  zone.select();
  let reussi = false;
  try {
    reussi = document.execCommand('copy');
  } catch (e) {
  }
  document.body.removeChild(zone);
  signaler(reussi ? 'Markdown copié.' : "Le navigateur a refusé la copie : le texte est prêt, faites Ctrl+C.");
}

/*
 * Barre de mise en forme.
 *
 * ## Le calcul des portions reste sur le téléphone
 * Découper les portions existantes, insérer la nouvelle, refusionner ce qui se touche : cette
 * algèbre est déjà écrite et testée en Kotlin (`TextStyles`), et partagée par l'éditeur du
 * téléphone et le widget. La refaire ici aurait donné deux implémentations d'une même règle,
 * qui divergent au premier cas limite — et un désaccord sur les bornes d'une portion se voit
 * tout de suite : la couleur se pose sur les mauvais caractères.
 *
 * Le navigateur envoie donc seulement quel bloc, quelle sélection, quelle couleur.
 */
async function appliquerStyle(couleur, taille, effacer, basculer, extra) {
  if (!note || !note.modifiable || !selection) return;
  const visee = selection;
  try {
    /*
     * ⚠️ Enregistrer d'abord.
     *
     * Un bloc ajouté dans la page, ou du texte tapé il y a moins d'une seconde, n'existe pas
     * encore sur le téléphone : la mise en forme visait un bloc inconnu, d'où « Bloc
     * introuvable ». L'enregistrement en attente part donc avant.
     */
    await enregistrerSiBesoin();
    if (!note.blocs.some((b) => b.id === visee.blocId)) {
      selection = null;
        signaler('Sélectionnez à nouveau le texte ou les cellules.');
      return;
    }
    await api('/api/style', {
      corps: {
        id: note.id,
        bloc: visee.blocId,
        debut: visee.debut || 0,
        fin: visee.fin || 0,
        cellules: visee.cellules || null,
        entiere: !!visee.entiere,
        couleur: couleur === undefined ? null : couleur,
        taille: taille === undefined ? null : taille,
        effacer: !!effacer,
        // Gras, italique, souligné, barré : le téléphone décide s'il faut poser ou retirer,
        // selon que la portion le porte déjà en entier — la règle des traitements de texte.
        basculer: basculer || null,
        surligneur: extra && extra.surligneur !== undefined ? extra.surligneur : null,
        retirerSurligneur: !!(extra && extra.retirerSurligneur),
        taillePt: extra && extra.taillePt !== undefined ? extra.taillePt : null
      }
    });
    // La note est relue depuis le téléphone : c'est lui qui vient de recalculer les portions,
    // et deviner le résultat ici ferait diverger l'affichage de ce qui est enregistré.
    await rechargerNote();
  } catch (e) {
    signaler(e.message);
  }
}

async function rechargerNote() {
  if (!note) return;
  const donnees = await api('/api/note?id=' + encodeURIComponent(note.id));
  note.blocs = donnees.blocs || [];
  note.base = donnees.modifie || note.base;
  modifie = false;
  dessinerBlocs();
  marquer('Enregistré');
}



let minuterieMessage = null;

function signaler(texte) {
  const bandeau = $('message');
  bandeau.textContent = texte;
  bandeau.hidden = false;
  if (minuterieMessage) clearTimeout(minuterieMessage);
  minuterieMessage = setTimeout(() => {
    bandeau.hidden = true;
  }, 6000);
}

// ------------------------------------------------------------------ branchements

$('connecter').addEventListener('click', appairer);
$('code').addEventListener('keydown', (evenement) => {
  if (evenement.key === 'Enter') appairer();
});
$('quitter').addEventListener('click', quitter);
$('recherche').addEventListener('input', dessinerListe);
$('nouvelle-note').addEventListener('click', () => creer('note'));
$('nouveau-dossier').addEventListener('click', () => creer('dossier'));
$('titre').addEventListener('input', toucher);
/*
 * Raccourcis Ctrl+B, Ctrl+I, Ctrl+U pendant la saisie ou sur des cellules choisies.
 * Sans eux, le navigateur ne ferait rien (un champ de saisie ne sait pas mettre en gras), et
 * Ctrl+U ouvrirait même le code source de la page dans certains navigateurs.
 */
document.addEventListener('keydown', (evenement) => {
  if (!(evenement.ctrlKey || evenement.metaKey) || evenement.altKey || evenement.shiftKey) return;
  const attribut = { b: 'gras', i: 'italique', u: 'souligne' }[evenement.key.toLowerCase()];
  if (!attribut || !note || !note.modifiable || !selection || evenement.defaultPrevented) return;
  evenement.preventDefault();
  appliquerStyle(undefined, undefined, false, attribut);
});
$('supprimer-note').addEventListener('click', supprimerNote);

// Ctrl+S : le réflexe de tout le monde. Sans cela, le navigateur propose d'enregistrer la page.
document.addEventListener('keydown', (evenement) => {
  if ((evenement.ctrlKey || evenement.metaKey) && evenement.key === 's') {
    evenement.preventDefault();
    enregistrer();
  }
});

// Fermer l'onglet avec une modification en attente ne doit pas la perdre en silence.
window.addEventListener('beforeunload', (evenement) => {
  if (!modifie) return;
  evenement.preventDefault();
  evenement.returnValue = '';
});

ouverture();
