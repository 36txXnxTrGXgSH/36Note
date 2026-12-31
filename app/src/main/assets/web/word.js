'use strict';

/*
 * Vue « Word » de l'éditeur (1.15).
 *
 * ## Le même contenu, une autre présentation
 * La note reste une liste de blocs (`note.blocs`) : paragraphes, listes, tableaux, images. Cette
 * vue les affiche comme UNE page continue et modifiable — un ruban d'outils façon Word, une marge
 * de numéros de ligne façon Notepad — puis relit la page en blocs à l'enregistrement. On passe
 * d'une vue à l'autre sans rien convertir : c'est ce qui permet aussi de les afficher côte à côte.
 *
 * ## Correspondance page ↔ blocs
 * - un paragraphe (bloc TEXT) = une suite de `<p data-bloc>` — une ligne du bloc par `<p>` ;
 * - une liste = un `<ul>` ou `<ol data-bloc>`, une ligne par `<li>` ;
 * - un tableau ou une image = une `<figure contenteditable="false">`, qui reprend tels quels les
 *   composants de la vue blocs (insertions « + », redimensionnement…).
 * La mise en forme vit sur des `<span class="f">` portant des attributs `data-*` (couleur, taille,
 * gras…), relus en portions à l'enregistrement. Rien n'est jamais inséré par `innerHTML`.
 *
 * ## Ce que le navigateur ne fait pas tout seul, et que cette vue reprend
 * - **Annuler / Rétablir** : la pile du navigateur ignore les modifications faites par script ;
 *   une pile propre prend des instantanés de la note.
 * - **Coller** : le collage natif apporterait du HTML étranger. On colle du texte, ou un tableau
 *   (Excel, page web) qui devient un vrai tableau.
 * - **Tableaux et images** : une sélection qui les engloberait les effacerait d'une frappe. C'est
 *   refusé ; ils se suppriment par leur ✕.
 *
 * ## Menu « Styles » (1.27, D-061)
 * Code en ligne, machine à écrire, majuscules : des attributs du morceau (`data-k`, `data-m`,
 * `data-u`), comme le gras. Chapeau et bloc de code : un style de paragraphe (`data-st` sur ses
 * lignes), posé par le téléphone (`/api/style`, `paragraphe`) avec les règles de `PageWord` —
 * rien n'en est recalculé ici. Un bloc de code s'affiche en chasse fixe, sans retour à la ligne
 * automatique ; Entrée y reste, sauf sur sa dernière ligne vide, qui en fait sortir.
 */
const Word = (() => {
  let construit = false;
  let page = null;
  let gouttiere = null;
  let etat = null;
  let noteAffichee = null;

  // Pile d'annulation : instantanés { blocs (JSON), curseur }.
  let historique = [];
  let refaire = [];
  let stable = null;
  let saisieEnCours = false;
  let minuterieSaisie = null;

  const TAILLES_POINTS = [8, 9, 10, 11, 12, 14, 16, 18, 20, 24, 28, 36, 48, 72];
  const PREF_NUIT = '36note-word-nuit';
  const PREF_MONO = '36note-word-mono';

  function lirePref(cle, defaut) {
    try {
      const v = localStorage.getItem(cle);
      return v === null ? defaut : v;
    } catch (e) {
      return defaut;
    }
  }

  function ecrirePref(cle, valeur) {
    try {
      localStorage.setItem(cle, valeur);
    } catch (e) {
    }
  }

  // ---------------------------------------------------------------- mode

  /** Seule vue d'édition depuis la 1.17 : la vue par blocs a été retirée. */
  function mode() {
    return 'WORD';
  }

  // ---------------------------------------------------------------- construction

  function construire() {
    if (construit) return;
    construit = true;
    const racine = $('word');
    racine.appendChild(construireRuban());
    racine.appendChild(construireRecherche());

    const feuille = element('div', 'feuille');
    gouttiere = element('div', 'gouttiere');
    gouttiere.setAttribute('aria-hidden', 'true');
    page = element('div', 'page');
    page.setAttribute('role', 'textbox');
    page.setAttribute('aria-multiline', 'true');
    page.setAttribute('aria-label', 'Contenu de la note');
    page.spellcheck = true;
    feuille.appendChild(gouttiere);
    feuille.appendChild(page);
    racine.appendChild(feuille);

    etat = element('div', 'barre-etat');
    racine.appendChild(etat);

    racine.classList.toggle('nuit', lirePref(PREF_NUIT, '') === '1');
    racine.classList.toggle('jour', lirePref(PREF_NUIT, '') === '0');
    racine.classList.toggle('mono', lirePref(PREF_MONO, '1') === '1');
    majBoutonsAffichage();

    page.addEventListener('beforeinput', avantSaisie);
    page.addEventListener('input', apresSaisie);
    page.addEventListener('keydown', touche);
    page.addEventListener('paste', coller);
    page.addEventListener('copy', copier);
    page.addEventListener('cut', copier);
    page.addEventListener('click', clicLien);
    document.addEventListener('selectionchange', majLigneCourante);
    window.addEventListener('resize', () => planifierGouttiere());
    // Une image qui finit de se charger, ou qu'on redimensionne, change la hauteur de la page :
    // les numéros de ligne doivent suivre (ils restaient décalés en 1.15).
    if (typeof ResizeObserver !== 'undefined') new ResizeObserver(() => planifierGouttiere()).observe(page);
    page.addEventListener('load', () => planifierGouttiere(), true);

    // Entrée crée des paragraphes `<p>`, pas des `<div>` : ce sont eux qu'on relit en lignes.
    try {
      document.execCommand('defaultParagraphSeparator', false, 'p');
    } catch (e) {
    }
  }

  function bouton_(classe, libelle, titre, action) {
    const b = element('button', classe, libelle);
    b.type = 'button';
    b.title = titre;
    b.setAttribute('aria-label', titre);
    // Cliquer dans le ruban ne doit pas retirer la sélection de la page : c'est sur elle qu'on agit.
    b.addEventListener('mousedown', (e) => e.preventDefault());
    b.addEventListener('click', action);
    return b;
  }

  function groupe(titre, contenu) {
    const g = element('div', 'groupe');
    const corps = element('div', 'groupe-corps');
    contenu.forEach((c) => corps.appendChild(c));
    g.appendChild(corps);
    g.appendChild(element('div', 'groupe-titre', titre));
    return g;
  }

  function colonne(enfants, classe) {
    const c = element('div', 'colonne' + (classe ? ' ' + classe : ''));
    enfants.forEach((e) => c.appendChild(e));
    return c;
  }

  function rangee(enfants) {
    const r = element('div', 'rangee');
    enfants.forEach((e) => r.appendChild(e));
    return r;
  }

  function construireRuban() {
    const ruban = element('div', 'ruban');
    ruban.setAttribute('role', 'toolbar');
    ruban.setAttribute('aria-label', 'Ruban de mise en forme');

    ruban.appendChild(groupe('Presse-papiers', [
      bouton_('grand', '📋\nColler', 'Coller (Ctrl+V)', () => signaler(
        'Pour coller, utilisez Ctrl+V : le navigateur interdit à une page de lire le presse-papiers.')),
      colonne([
        bouton_('petit', '✂ Couper', 'Couper (Ctrl+X)', () => commandeNative('cut')),
        bouton_('petit', '⧉ Copier', 'Copier (Ctrl+C)', () => commandeNative('copy')),
        rangee([
          bouton_('petit', '↶', 'Annuler (Ctrl+Z)', annuler),
          bouton_('petit', '↷', 'Rétablir (Ctrl+Y)', retablir)
        ])
      ])
    ]));

    // Couleur du texte : un bouton et sa palette déroulante.
    const palette = element('div', 'palette-word');
    palette.hidden = true;
    TEINTES.forEach((teinte, index) => {
      const p = element('button', 'pastille');
      p.type = 'button';
      p.style.background = teinte;
      p.title = 'Couleur ' + (index + 1);
      p.addEventListener('mousedown', (e) => e.preventDefault());
      p.addEventListener('click', () => {
        palette.hidden = true;
        derniereCouleur = index;
        barreCouleur.style.background = teinte;
        mettreEnForme({ couleur: index });
      });
      palette.appendChild(p);
    });
    let derniereCouleur = 14;
    const boutonCouleur = bouton_('petit couleur', 'A', 'Couleur du texte', () => mettreEnForme({ couleur: derniereCouleur }));
    const barreCouleur = element('span', 'barre-couleur');
    barreCouleur.style.background = TEINTES[derniereCouleur];
    boutonCouleur.appendChild(barreCouleur);
    const deroulerCouleur = bouton_('petit fleche', '▾', 'Choisir la couleur', () => {
      palette.hidden = !palette.hidden;
    });
    const zoneCouleur = element('div', 'zone-couleur');
    zoneCouleur.appendChild(boutonCouleur);
    zoneCouleur.appendChild(deroulerCouleur);
    zoneCouleur.appendChild(palette);
    document.addEventListener('mousedown', (e) => {
      if (!palette.hidden && !zoneCouleur.contains(e.target)) palette.hidden = true;
    });

    // Taille en points, comme la liste de Word.
    const tailles = document.createElement('select');
    tailles.className = 'tailles';
    tailles.title = 'Taille du texte (points)';
    tailles.setAttribute('aria-label', 'Taille du texte en points');
    const vide = document.createElement('option');
    vide.value = '';
    vide.textContent = 'Taille';
    tailles.appendChild(vide);
    TAILLES_POINTS.forEach((pt) => {
      const o = document.createElement('option');
      o.value = String(pt);
      o.textContent = String(pt);
      tailles.appendChild(o);
    });
    // La liste prend le focus : on mémorise la sélection de la page avant, pour la lui rendre.
    let selectionAvantListe = null;
    tailles.addEventListener('mousedown', () => {
      const r = selectionDansPage();
      selectionAvantListe = r ? r.cloneRange() : null;
    });
    tailles.addEventListener('change', () => {
      const pt = Number(tailles.value);
      tailles.value = '';
      if (!pt) return;
      if (selectionAvantListe) {
        page.focus();
        const sel = window.getSelection();
        sel.removeAllRanges();
        sel.addRange(selectionAvantListe);
      }
      mettreEnForme({ taillePt: pt });
    });

    // Surligneur : un bouton et sa palette, comme la couleur du texte.
    const paletteSurligneur = element('div', 'palette-word');
    paletteSurligneur.hidden = true;
    let dernierSurligneur = 24;
    const boutonSurligneur = bouton_('petit couleur', '🖍', 'Surligneur', () => mettreEnForme({ surligneur: dernierSurligneur }));
    const barreSurligneur = element('span', 'barre-couleur');
    barreSurligneur.style.background = TEINTES[dernierSurligneur];
    boutonSurligneur.appendChild(barreSurligneur);
    const aucun = bouton_('petit', 'Aucun', 'Retirer le surligneur', () => {
      paletteSurligneur.hidden = true;
      mettreEnForme({ retirerSurligneur: true });
    });
    aucun.style.gridColumn = '1 / -1';
    paletteSurligneur.appendChild(aucun);
    TEINTES.forEach((teinte, index) => {
      const p = element('button', 'pastille');
      p.type = 'button';
      p.style.background = teinte;
      p.title = 'Surligneur ' + (index + 1);
      p.addEventListener('mousedown', (e) => e.preventDefault());
      p.addEventListener('click', () => {
        paletteSurligneur.hidden = true;
        dernierSurligneur = index;
        barreSurligneur.style.background = teinte;
        mettreEnForme({ surligneur: index });
      });
      paletteSurligneur.appendChild(p);
    });
    const zoneSurligneur = element('div', 'zone-couleur');
    zoneSurligneur.appendChild(boutonSurligneur);
    zoneSurligneur.appendChild(bouton_('petit fleche', '▾', 'Choisir le surligneur', () => {
      paletteSurligneur.hidden = !paletteSurligneur.hidden;
    }));
    zoneSurligneur.appendChild(paletteSurligneur);
    document.addEventListener('mousedown', (e) => {
      if (!paletteSurligneur.hidden && !zoneSurligneur.contains(e.target)) paletteSurligneur.hidden = true;
    });

    ruban.appendChild(groupe('Police', [
      colonne([
        rangee([
          tailles,
          bouton_('petit', 'A⁺', 'Agrandir le texte', () => mettreEnForme({ taille: 1 })),
          bouton_('petit', 'A⁻', 'Réduire le texte', () => mettreEnForme({ taille: -1 })),
          bouton_('petit', 'A⌫', 'Effacer toute la mise en forme', () => mettreEnForme({ effacer: true }))
        ]),
        rangee([
          bouton_('petit gras', 'G', 'Gras (Ctrl+B)', () => mettreEnForme({ basculer: 'gras' })),
          bouton_('petit italique', 'I', 'Italique (Ctrl+I)', () => mettreEnForme({ basculer: 'italique' })),
          bouton_('petit souligne', 'S', 'Souligné (Ctrl+U)', () => mettreEnForme({ basculer: 'souligne' })),
          bouton_('petit barre', 'ab', 'Barré', () => mettreEnForme({ basculer: 'barre' })),
          bouton_('petit', 'x₂', 'Indice', () => mettreEnForme({ basculer: 'indice' })),
          bouton_('petit', 'x²', 'Exposant', () => mettreEnForme({ basculer: 'exposant' })),
          zoneSurligneur,
          zoneCouleur
        ])
      ])
    ]));

    ruban.appendChild(groupe('Styles', [construireStyles()]));

    const marques = bouton_('petit', '¶', 'Afficher les marques de paragraphe', () => {
      page.classList.toggle('marques');
      marques.classList.toggle('actif', page.classList.contains('marques'));
    });
    ruban.appendChild(groupe('Paragraphe', [
      colonne([
        rangee([
          bouton_('petit', '• ≡', 'Liste à puces', () => basculerListe('BULLET')),
          bouton_('petit', '1. ≡', 'Liste numérotée', () => basculerListe('NUMBERED')),
          bouton_('petit', 'A↓Z', 'Trier les lignes du paragraphe', trierLignes),
          marques
        ]),
        rangee([
          bouton_('petit', '⯇≡', 'Aligner à gauche', () => aligner(null)),
          bouton_('petit', '≡', 'Centrer', () => aligner('CENTRE')),
          bouton_('petit', '≡⯈', 'Aligner à droite', () => aligner('DROITE')),
          bouton_('petit', '☰', 'Justifier', () => aligner('JUSTIFIE'))
        ])
      ])
    ]));

    ruban.appendChild(groupe('Édition', [
      colonne([
        bouton_('petit', '🔍 Rechercher', 'Rechercher (Ctrl+F)', () => ouvrirRecherche(false)),
        bouton_('petit', '⇄ Remplacer', 'Remplacer (Ctrl+H)', () => ouvrirRecherche(true)),
        bouton_('petit', '⬚ Sélectionner tout', 'Sélectionner tout (Ctrl+A)', toutSelectionner)
      ])
    ]));

    const fichier = document.createElement('input');
    fichier.type = 'file';
    fichier.accept = 'image/*';
    fichier.hidden = true;
    // Cellule visée au moment du clic (1.27) : l'image va dans la cellule, sinon sous le curseur.
    let celluleVisee = null;
    fichier.addEventListener('change', () => {
      const f = fichier.files && fichier.files[0];
      fichier.value = '';
      const cible = celluleVisee;
      celluleVisee = null;
      if (!f) return;
      if (cible) imageDansCellule(cible, f); else insererImage(f);
    });
    ruban.appendChild(groupe('Insertion', [
      bouton_('grand', '▦\nTableau', 'Insérer un tableau', () => insererBloc({
        id: identifiant(), type: 'TABLE', text: '', spans: [],
        table: { rows: [['', ''], ['', '']], headerRow: true, cellSpans: {} }
      })),
      bouton_('grand', '🖼\nImage', 'Insérer une image (dans la cellule choisie, s’il y en a une)', () => {
        celluleVisee = celluleCibleDImage();
        fichier.click();
      }),
      bouton_('grand', '🔗\nLien', 'Insérer un lien', insererLien),
      fichier
    ]));

    ruban.appendChild(groupe('Affichage', [
      colonne([
        bouton_('petit', '☾ Mode nuit', 'Mode nuit de la page', basculerNuit),
        bouton_('petit', '⌨ Chasse fixe', 'Police à chasse fixe (Notepad) ou proportionnelle (Word)', basculerMono)
      ])
    ]));
    return ruban;
  }

  // ---------------------------------------------------------------- menu « Styles » (1.27)

  /*
   * Les entrées du menu, dans l'ordre du PC (`menu_styles.rs`) et du téléphone (`MenuStyles`).
   * Chacune s'affiche dans son propre style ; elle est cochée quand le texte du curseur la porte.
   */
  const STYLES = [
    { cle: 'code', libelle: 'Code en ligne', raccourci: 'Ctrl+Maj+E', classe: 'apercu-code', action: { basculer: 'code' } },
    { cle: 'mono', libelle: 'Machine à écrire', raccourci: 'Ctrl+Maj+M', classe: 'apercu-mono', action: { basculer: 'mono' } },
    { cle: 'surligneur', libelle: 'Surligneur', raccourci: 'Ctrl+Maj+H', classe: 'apercu-surligneur', action: { styleSurligneur: true } },
    { cle: 'petit', libelle: 'Petit', raccourci: 'Ctrl+Maj+,', classe: 'apercu-petit', action: { stylePetit: true } },
    { cle: 'majuscules', libelle: 'Majuscules', raccourci: 'Ctrl+Maj+U', classe: 'apercu-majuscules', action: { basculer: 'majuscules' } },
    { cle: 'chapeau', libelle: 'Chapeau', raccourci: 'Ctrl+Maj+P', classe: 'apercu-chapeau', separe: true, paragraphe: 'chapeau' },
    { cle: 'blocCode', libelle: 'Bloc de code', raccourci: 'Ctrl+Maj+C', classe: 'apercu-bloc-code', paragraphe: 'code' },
    { cle: 'effacer', libelle: 'Effacer les styles', raccourci: 'Ctrl+Espace', classe: '', separe: true, effacerStyles: true }
  ];
  /** Teinte du surligneur du menu (jaune, `MenuStyles.TEINTE_SURLIGNEUR`) et cran de « Petit ». */
  const TEINTE_SURLIGNEUR = 10;
  const CRAN_PETIT = -1;

  let menuStyles = null;

  function construireStyles() {
    const zone = element('div', 'zone-couleur zone-styles');
    menuStyles = element('div', 'menu-styles');
    menuStyles.hidden = true;
    menuStyles.setAttribute('role', 'menu');
    STYLES.forEach((style) => {
      if (style.separe) menuStyles.appendChild(element('div', 'separateur-styles'));
      const entree = element('button', 'entree-style');
      entree.type = 'button';
      entree.setAttribute('role', 'menuitemcheckbox');
      entree.dataset.style = style.cle;
      entree.title = style.libelle + ' (' + style.raccourci + ')';
      entree.appendChild(element('span', 'coche', '✓'));
      // Le libellé dans son propre style : un aperçu de ce que l'entrée pose.
      const libelle = element('span', 'libelle');
      libelle.appendChild(element('span', style.classe, style.libelle));
      entree.appendChild(libelle);
      entree.appendChild(element('span', 'raccourci', style.raccourci));
      entree.addEventListener('mousedown', (e) => e.preventDefault());
      entree.addEventListener('click', () => {
        menuStyles.hidden = true;
        appliquerStyleMenu(style);
      });
      menuStyles.appendChild(entree);
    });
    const bouton = bouton_('petit', 'Styles ▾', 'Styles : code, machine à écrire, chapeau…', () => {
      if (menuStyles.hidden) majMenuStyles();
      menuStyles.hidden = !menuStyles.hidden;
    });
    bouton.setAttribute('aria-haspopup', 'menu');
    zone.appendChild(bouton);
    zone.appendChild(menuStyles);
    document.addEventListener('mousedown', (e) => {
      if (!menuStyles.hidden && !zone.contains(e.target)) menuStyles.hidden = true;
    });
    return zone;
  }

  /** Les morceaux mis en forme (ou non) sous la sélection, ou de la ligne du curseur. */
  function morceauxVises() {
    const r0 = selectionDansPage();
    if (!r0) return null;
    const r = r0.cloneRange();
    if (r.collapsed) {
      const ligne = ligneDe(r.startContainer);
      if (!ligne || ligne.tagName === 'FIGURE') return null;
      r.selectNodeContents(ligne);
    }
    const noeuds = [];
    const marcheur = document.createTreeWalker(page, NodeFilter.SHOW_TEXT);
    let n;
    while ((n = marcheur.nextNode())) {
      if (!n.nodeValue || !r.intersectsNode(n) || n.parentElement.closest('figure')) continue;
      if (n === r.startContainer && r.startOffset >= n.length) continue;
      if (n === r.endContainer && r.endOffset === 0) continue;
      noeuds.push(n);
    }
    return noeuds.map((x) => {
      const span = x.parentElement.closest('span.f');
      return span && page.contains(span) ? lireDonnees(span) : {};
    });
  }

  /**
   * La mise en forme vise-t-elle des cellules de tableau ? (Le champ d'une cellule a le focus, ou
   * des cellules sont choisies à la souris.) Elle passe alors par le téléphone (`appliquerStyle`).
   */
  function dansLesCellules() {
    const actif = document.activeElement;
    return !!((actif && actif.closest && actif.closest('figure')) ||
      (typeof choixCellules !== 'undefined' && choixCellules));
  }

  /**
   * Cellules visées par la mise en forme et leur plage, avec les règles de `WebApi.styleCellules`
   * et `TextStyles.cible` : plusieurs cellules (ou cellules entières) → tout leur texte ; une
   * cellule → la sélection du champ, sinon tout son texte. Une cellule vide ne compte pas.
   */
  function plagesDesCellules(bloc, visee) {
    if (!bloc || !bloc.table || !visee || !Array.isArray(visee.cellules)) return [];
    const entiere = !!visee.entiere || visee.cellules.length > 1;
    const plages = [];
    visee.cellules.forEach((c) => {
      const texte = ((bloc.table.rows || [])[c.ligne] || [])[c.colonne] || '';
      const portions = (bloc.table.cellSpans && bloc.table.cellSpans[c.ligne + ':' + c.colonne]) || [];
      let debut = 0;
      let fin = texte.length;
      if (!entiere) {
        const a = Math.max(0, Math.min(texte.length, visee.debut || 0));
        const b = Math.max(a, Math.min(texte.length, visee.fin || 0));
        if (b > a) { debut = a; fin = b; }
      }
      if (fin > debut) plages.push({ portions: portions, debut: debut, fin: fin });
    });
    return plages;
  }

  /**
   * Chaque caractère de [debut, fin) est-il couvert par une portion qui répond à [critere] ?
   * (`TextStyles.couvert` du téléphone.) Faux pour une plage vide.
   */
  function couvertPar(portions, debut, fin, critere) {
    if (fin <= debut) return false;
    let position = debut;
    (portions || []).filter((s) => critere(s) && s.end > debut && s.start < fin)
      .sort((a, b) => a.start - b.start)
      .forEach((s) => {
        if (s.start <= position) position = Math.max(position, s.end);
      });
    return position >= fin;
  }

  /** État du menu pour des plages de cellules ([plagesDesCellules]) : chaque plage entière. */
  function etatDesCellules(plages) {
    const tous = (critere) => plages.length > 0 && plages.every((p) => couvertPar(p.portions, p.debut, p.fin, critere));
    return {
      code: tous((s) => !!s.code),
      mono: tous((s) => !!s.mono),
      surligneur: tous((s) => s.highlight === TEINTE_SURLIGNEUR),
      petit: tous((s) => s.sizeStep === CRAN_PETIT && !s.taillePt),
      majuscules: tous((s) => !!s.majuscules),
      chapeau: false,
      blocCode: false,
      effacer: false
    };
  }

  /** Ce que le menu montre coché (comme `MenuStyles.etat` sur le téléphone). */
  function etatStyles() {
    // Dans un tableau, d'après les portions des cellules : le second appui du Surligneur et de
    // « Petit » les retire, comme dans un paragraphe.
    if (dansLesCellules()) {
      const visee = typeof selection !== 'undefined' ? selection : null;
      const bloc = visee && note ? note.blocs.find((b) => b.id === visee.blocId) : null;
      return etatDesCellules(plagesDesCellules(bloc, visee));
    }
    const vus = morceauxVises() || [];
    const tous = (critere) => vus.length > 0 && vus.every(critere);
    const ici = blocDuCurseur();
    const conteneur = ici && ici.id && !ici.figure ? page.querySelector('[data-bloc="' + CSS.escape(ici.id) + '"]') : null;
    const st = conteneur ? conteneur.dataset.st : undefined;
    return {
      code: tous((s) => !!s.code),
      mono: tous((s) => !!s.mono),
      surligneur: tous((s) => s.highlight === TEINTE_SURLIGNEUR),
      petit: tous((s) => s.sizeStep === CRAN_PETIT && !s.taillePt),
      majuscules: tous((s) => !!s.majuscules),
      chapeau: st === 'chapeau',
      blocCode: st === 'code',
      effacer: false
    };
  }

  function majMenuStyles() {
    if (!menuStyles) return;
    const e = etatStyles();
    menuStyles.querySelectorAll('.entree-style').forEach((b) => {
      const actif = !!e[b.dataset.style];
      b.classList.toggle('actif', actif);
      b.setAttribute('aria-checked', actif ? 'true' : 'false');
    });
  }

  /** Une entrée du menu « Styles », ou son raccourci. */
  function appliquerStyleMenu(style) {
    if (!note || !note.modifiable) return;
    if (style.paragraphe) {
      styleParagraphe(style.paragraphe);
      return;
    }
    if (style.effacerStyles) {
      /*
       * La mise en forme des caractères, puis le style de paragraphe, comme sur le PC — en UNE
       * étape d'annulation. Le style vise les lignes d'avant « Effacer » : sans sélection, tout
       * le bloc (la mise en forme, elle, sélectionne la ligne entière qu'elle vient d'effacer).
       */
      const ici = blocDuCurseur();
      const r = selectionDansPage();
      const avant = { ici: ici, replie: !r || r.collapsed, curseur: positionCurseur() };
      const sommet = historique[historique.length - 1];
      mettreEnForme({ effacer: true });
      // `mettreEnForme` a déjà empilé l'état d'avant : le style de paragraphe n'en ajoute pas.
      avant.sansHistorique = historique[historique.length - 1] !== sommet;
      const conteneur = ici && ici.id && !ici.figure ? page.querySelector('[data-bloc="' + CSS.escape(ici.id) + '"]') : null;
      if (conteneur && conteneur.dataset.st) styleParagraphe('aucun', avant);
      return;
    }
    const e = etatStyles();
    if (style.action.styleSurligneur) {
      mettreEnForme(e.surligneur ? { retirerSurligneur: true } : { surligneur: TEINTE_SURLIGNEUR });
    } else if (style.action.stylePetit) {
      mettreEnForme({ cran: e.petit ? 0 : CRAN_PETIT });
    } else {
      mettreEnForme(style.action);
    }
  }

  /** Décalages, dans le texte du bloc [bloc], du début et de la fin des lignes visées. */
  function bornesDesLignes(bloc, ici, replie) {
    const lignes = (bloc.text || '').split('\n');
    let debut = 0;
    for (let k = 0; k < ici.ligne && k < lignes.length; k++) debut += lignes[k].length + 1;
    if (replie) return { debut: debut, fin: debut };
    let fin = debut;
    for (let k = ici.ligne; k <= ici.ligneFin && k < lignes.length; k++) fin += lignes[k].length + (k < ici.ligneFin ? 1 : 0);
    return { debut: debut, fin: fin };
  }

  /**
   * Chapeau ou bloc de code (ou `aucun`) sur les lignes du curseur : c'est le téléphone qui
   * coupe, réunit et convertit (`PageWord.basculerStyle`), puis la page relit la note.
   *
   * [avant] (« Effacer les styles ») : le bloc, la sélection et le curseur d'avant la mise en
   * forme qui vient d'être effacée, et `sansHistorique` si elle a déjà empilé l'état d'avant.
   */
  async function styleParagraphe(valeur, avant) {
    if (!note || !note.modifiable) return;
    const o = avant || {};
    const ici = o.ici || blocDuCurseur();
    if (!ici || ici.figure || !ici.id) {
      signaler('Placez le curseur dans un paragraphe ou une liste.');
      return;
    }
    const r = selectionDansPage();
    const replie = o.replie !== undefined ? o.replie : (!r || r.collapsed);
    const curseur = o.curseur !== undefined ? o.curseur : positionCurseur();
    if (o.sansHistorique) {
      terminerSaisie();
      synchroniser();
    } else {
      avantCommande();
    }
    // Ce qui vient d'être tapé part d'abord : le téléphone doit voir le même texte.
    toucher();
    await confier('', async (cible) => {
      const bloc = cible.blocs.find((b) => b.id === ici.id);
      if (!bloc || bloc.type === 'TABLE' || bloc.type === 'IMAGE') return;
      const bornes = bornesDesLignes(bloc, ici, replie);
      await api('/api/style', {
        corps: { id: cible.id, bloc: bloc.id, debut: bornes.debut, fin: bornes.fin, paragraphe: valeur }
      });
      if (!(await rechargerNote(cible))) return;
      placerCurseur(curseur);
      stable = instantane();
    });
  }

  /** Les lignes du bloc de code du curseur, si le curseur y est. */
  function ligneDeCode() {
    const r = selectionDansPage();
    const ligne = r ? ligneDe(r.startContainer) : null;
    return ligne && ligne.tagName === 'P' && ligne.dataset.st === 'code' ? ligne : null;
  }

  /**
   * Entrée dans un bloc de code ou un chapeau (D-061, comme le PC) : dans le code, un saut de
   * ligne qui reste dans le bloc ; sur sa dernière ligne, vide, la sortie du bloc (la ligne vide
   * devient un paragraphe ordinaire après lui). Au bout d'un chapeau, la ligne suivante est un
   * paragraphe ordinaire. Rend vrai si la touche a été traitée ici.
   */
  function entreeStylee() {
    const r = selectionDansPage();
    if (!r || !r.collapsed) return false;
    const ligne = ligneDe(r.startContainer);
    if (!ligne || ligne.tagName !== 'P' || !ligne.dataset.st) return false;
    const id = ligne.dataset.bloc;
    const lignesDuBlocPage = Array.from(page.querySelectorAll(':scope > p')).filter((p) => p.dataset.bloc === id);
    const derniere = lignesDuBlocPage[lignesDuBlocPage.length - 1] === ligne;
    const auBout = decalageDans(ligne, r.startContainer, r.startOffset) >= ligne.textContent.length;
    if (ligne.dataset.st === 'code') {
      if (!(derniere && !ligne.textContent)) return false;
      // Dernière ligne vide du bloc de code : elle en sort, et devient un paragraphe à part.
      avantCommande();
      if (lignesDuBlocPage.length === 1) {
        delete ligne.dataset.st;
      } else {
        ligne.dataset.bloc = identifiant();
        delete ligne.dataset.st;
      }
      marquerCode();
      synchroniser();
      apresCommande();
      planifierGouttiere();
      return true;
    }
    if (ligne.dataset.st === 'chapeau' && auBout) {
      // Au bout d'une ligne de chapeau : un paragraphe ordinaire commence, qui emporte les
      // lignes suivantes du bloc (`PageWord.entreeDansStyle`).
      avantCommande();
      const p = document.createElement('p');
      p.dataset.bloc = identifiant();
      if (ligne.dataset.a) p.dataset.a = ligne.dataset.a;
      p.style.textAlign = ligne.style.textAlign;
      p.appendChild(document.createElement('br'));
      ligne.parentNode.insertBefore(p, ligne.nextSibling);
      lignesDuBlocPage.slice(lignesDuBlocPage.indexOf(ligne) + 1).forEach((suite) => {
        suite.dataset.bloc = p.dataset.bloc;
        delete suite.dataset.st;
      });
      const sel = window.getSelection();
      sel.setBaseAndExtent(p, 0, p, 0);
      synchroniser();
      apresCommande();
      planifierGouttiere();
      return true;
    }
    return false;
  }

  /** Bord arrondi en haut et en bas de chaque bloc de code. */
  function marquerCode() {
    if (!page) return;
    const lignes = Array.from(page.querySelectorAll(':scope > p'));
    lignes.forEach((p) => {
      const code = p.dataset.st === 'code';
      const avant = p.previousElementSibling;
      const apres = p.nextElementSibling;
      p.classList.toggle('w-code-debut', code && !(avant && avant.tagName === 'P' && avant.dataset.bloc === p.dataset.bloc));
      p.classList.toggle('w-code-fin', code && !(apres && apres.tagName === 'P' && apres.dataset.bloc === p.dataset.bloc));
    });
  }

  /**
   * Copier ou couper du texte en majuscules d'affichage : le presse-papiers reçoit le texte
   * enregistré, pas sa capitale (certains navigateurs copient le texte transformé).
   */
  function copier(e) {
    const r = selectionDansPage();
    if (!r || r.collapsed || !e.clipboardData) return;
    const fragment = r.cloneContents();
    // Une sélection prise dans un seul morceau en majuscules ne clone que son texte, sans le span.
    const enMajuscules = (n) => {
      const el = n && (n.nodeType === 1 ? n : n.parentElement);
      return !!(el && el.closest && el.closest('span[data-u]'));
    };
    if (!fragment.querySelector('span[data-u]') && !enMajuscules(r.startContainer) && !enMajuscules(r.endContainer)) return;
    e.preventDefault();
    e.clipboardData.setData('text/plain', texteCopie(Array.from(fragment.childNodes)));
    if (e.type === 'cut' && note && note.modifiable) document.execCommand('delete');
  }

  /**
   * Texte brut d'un morceau de page copié ([noeuds] : les enfants du fragment) : une ligne par
   * paragraphe ou élément de liste ; les morceaux d'une même ligne (sélection prise dans un seul
   * paragraphe : le fragment n'a alors que des `span` et du texte) sont mis bout à bout, sans
   * saut de ligne entre eux. Un tableau ou une image ne donne rien.
   */
  function texteCopie(noeuds) {
    const lignes = [];
    let enCours = null;
    noeuds.forEach((n) => {
      const balise = n.nodeType === 1 ? n.tagName : '';
      if (['P', 'DIV', 'UL', 'OL', 'LI', 'FIGURE'].indexOf(balise) < 0) {
        enCours = (enCours === null ? '' : enCours) + (n.nodeType === 3 ? n.nodeValue : (n.textContent || ''));
        return;
      }
      if (enCours !== null) {
        lignes.push(enCours);
        enCours = null;
      }
      if (balise === 'UL' || balise === 'OL') Array.from(n.querySelectorAll('li')).forEach((li) => lignes.push(li.textContent));
      else if (balise !== 'FIGURE') lignes.push(n.textContent);
    });
    if (enCours !== null) lignes.push(enCours);
    return lignes.join('\n');
  }

  function majBoutonsAffichage() {
    const racine = $('word');
    racine.querySelectorAll('.ruban button').forEach((b) => {
      if (b.textContent.indexOf('Mode nuit') >= 0) b.classList.toggle('actif', racine.classList.contains('nuit'));
      if (b.textContent.indexOf('Chasse fixe') >= 0) b.classList.toggle('actif', racine.classList.contains('mono'));
    });
  }

  function basculerNuit() {
    const racine = $('word');
    // Trois états effectifs : forcé nuit, forcé jour, ou comme le système. Le bouton alterne
    // entre nuit et jour à partir de ce qui est affiché.
    const sombre = racine.classList.contains('nuit') ||
      (!racine.classList.contains('jour') && window.matchMedia('(prefers-color-scheme: dark)').matches);
    racine.classList.toggle('nuit', !sombre);
    racine.classList.toggle('jour', sombre);
    ecrirePref(PREF_NUIT, sombre ? '0' : '1');
    majBoutonsAffichage();
  }

  function basculerMono() {
    const racine = $('word');
    racine.classList.toggle('mono');
    ecrirePref(PREF_MONO, racine.classList.contains('mono') ? '1' : '0');
    majBoutonsAffichage();
    planifierGouttiere();
  }

  // ---------------------------------------------------------------- rendu

  function ecrireDonnees(span, style) {
    if (style.colorIndex !== null && style.colorIndex !== undefined) span.dataset.c = String(style.colorIndex);
    if (style.sizeStep) span.dataset.t = String(style.sizeStep);
    if (style.bold) span.dataset.g = '1';
    if (style.italic) span.dataset.i = '1';
    if (style.underline) span.dataset.s = '1';
    if (style.strike) span.dataset.b = '1';
    if (style.highlight !== null && style.highlight !== undefined) span.dataset.h = String(style.highlight);
    if (style.position) span.dataset.p = String(style.position);
    if (style.taillePt) span.dataset.pt = String(style.taillePt);
    if (style.code) span.dataset.k = '1';
    if (style.mono) span.dataset.m = '1';
    if (style.majuscules) span.dataset.u = '1';
    // Champs d'une version plus récente : gardés tels quels sur le morceau (D-040), et donc
    // conservés par « Effacer », qui ne retire que les attributs ci-dessus.
    const inconnus = champsInconnus(style, CLES_PORTION);
    if (inconnus) span.dataset.x = JSON.stringify(inconnus);
  }

  function lireDonnees(span) {
    const d = span.dataset;
    const connus = {
      colorIndex: d.c !== undefined ? Number(d.c) : null,
      sizeStep: d.t ? Number(d.t) : 0,
      bold: d.g === '1',
      italic: d.i === '1',
      underline: d.s === '1',
      strike: d.b === '1',
      highlight: d.h !== undefined ? Number(d.h) : null,
      position: d.p ? Number(d.p) : 0,
      taillePt: d.pt ? Number(d.pt) : null,
      code: d.k === '1',
      mono: d.m === '1',
      majuscules: d.u === '1'
    };
    if (!d.x) return connus;
    let inconnus = null;
    try {
      inconnus = JSON.parse(d.x);
    } catch (e) {
      return connus;
    }
    // Une clé connue l'emporte toujours sur un champ inconnu du même nom.
    return Object.assign({}, inconnus, connus);
  }

  /** Apparence d'un morceau mis en forme, d'après ses attributs `data-*` (même rendu que la vue blocs). */
  function habiller(span) {
    appliquerApparence(span, lireDonnees(span));
  }

  function morceauxAvecLiens(texte) {
    const sortie = [];
    LIENS.lastIndex = 0;
    let position = 0;
    let trouve;
    while ((trouve = LIENS.exec(texte)) !== null) {
      if (trouve.index > position) sortie.push({ texte: texte.slice(position, trouve.index) });
      sortie.push({ texte: trouve[0], lien: normaliserLien(trouve[0]) });
      position = trouve.index + trouve[0].length;
      if (trouve[0].length === 0) break;
    }
    if (position < texte.length) sortie.push({ texte: texte.slice(position) });
    return sortie;
  }

  /** Une ligne mise en forme, en `<span class="f">` à plat (aucune ancre imbriquée). */
  function rendreLigne(conteneur, texte, portions) {
    if (!texte) {
      conteneur.appendChild(document.createElement('br'));
      return;
    }
    morceaux(texte, portions).forEach((morceau) => {
      morceauxAvecLiens(morceau.texte).forEach((partie) => {
        const span = element('span', partie.lien ? 'f w-lien' : 'f', partie.texte);
        if (partie.lien) {
          span.dataset.href = partie.lien;
          span.title = 'Ctrl+clic pour ouvrir';
        }
        if (morceau.style) ecrireDonnees(span, morceau.style);
        habiller(span);
        conteneur.appendChild(span);
      });
    });
  }

  function portionsDeLigne(spans, debut, fin) {
    return (spans || []).map((s) => {
      const de = Math.max(s.start, debut);
      const a = Math.min(s.end, fin);
      return a > de ? Object.assign({}, s, { start: de - debut, end: a - debut }) : null;
    }).filter(Boolean);
  }

  /** Les lignes d'un bloc de texte ou d'une liste, chacune avec ses portions. */
  function lignesDuBloc(bloc) {
    const texte = bloc.text || '';
    const sortie = [];
    let debut = 0;
    texte.split('\n').forEach((ligne) => {
      sortie.push({ texte: ligne, portions: portionsDeLigne(bloc.spans, debut, debut + ligne.length) });
      debut += ligne.length + 1;
    });
    return sortie;
  }

  function espace() {
    const p = element('p', 'w-espace');
    p.appendChild(document.createElement('br'));
    return p;
  }

  function dessinerFigure(bloc) {
    const figure = element('figure', 'w-objet');
    figure.contentEditable = 'false';
    figure.dataset.bloc = bloc.id;
    figure.dataset.type = bloc.type;
    if (note.modifiable) {
      const outils = element('div', 'w-objet-outils');
      // Monter ou descendre l'objet par-dessus le tableau, l'image ou le paragraphe voisin (1.19).
      outils.appendChild(bouton_('petit', '▲', 'Monter', () => deplacerObjet(bloc.id, -1)));
      outils.appendChild(bouton_('petit', '▼', 'Descendre', () => deplacerObjet(bloc.id, 1)));
      if (bloc.type === 'TABLE') {
        outils.appendChild(bouton_('petit', '⧉ Copier', 'Copier les cellules choisies, ou tout le tableau (Ctrl+C)', () => copierTableau(bloc)));
        // Une image dans la cellule choisie, sous son texte (1.27) — ou Ctrl+V d'une image.
        outils.appendChild(bouton_('petit', '🖼 Image', 'Image dans la cellule choisie (ou Ctrl+V d’une image)', () => {
          const cible = celluleCibleDImage();
          if (!cible || cible.blocId !== bloc.id) {
            signaler('Choisissez d’abord une cellule de ce tableau.');
            return;
          }
          const choix = document.createElement('input');
          choix.type = 'file';
          choix.accept = 'image/*';
          choix.addEventListener('change', () => {
            const f = choix.files && choix.files[0];
            if (f) imageDansCellule(cible, f);
          });
          choix.click();
        }));
        outils.appendChild(bouton_('petit', '+ ligne', 'Ajouter une ligne', () => operationTableau(bloc, 'ajouterLigne', -1)));
        outils.appendChild(bouton_('petit', '+ colonne', 'Ajouter une colonne', () => operationTableau(bloc, 'ajouterColonne', -1)));
      }
      if (bloc.type === 'IMAGE') {
        [['⯇', 'Aligner l’image à gauche', null], ['≡', 'Centrer l’image', 'CENTRE'], ['⯈', 'Aligner l’image à droite', 'DROITE']]
          .forEach(([libelle, titre, valeur]) => outils.appendChild(bouton_('petit', libelle, titre, () => alignerObjet(bloc.id, valeur))));
        outils.appendChild(bouton_('petit', '↺', 'Pivoter à gauche', () => pivoterImage(bloc.id, -1)));
        outils.appendChild(bouton_('petit', '↻', 'Pivoter à droite', () => pivoterImage(bloc.id, 1)));
      }
      outils.appendChild(bouton_('petit', '✕', bloc.type === 'TABLE' ? 'Supprimer le tableau' : 'Supprimer l’image', () => supprimerObjet(bloc.id)));
      figure.appendChild(outils);
    }
    figure.appendChild(bloc.type === 'TABLE' ? dessinerTableau(bloc) : dessinerImage(bloc));
    return figure;
  }

  function dessiner() {
    if (!note) return;
    construire();
    const nouvelleNote = noteAffichee !== note.id;
    const curseur = nouvelleNote ? null : positionCurseur();
    libererImages();
    page.textContent = '';
    page.contentEditable = note.modifiable ? 'true' : 'false';

    const blocs = note.blocs.length ? note.blocs : [{ id: identifiant(), type: 'TEXT', text: '', spans: [] }];
    // La numérotation continue d'une liste numérotée à la suivante, comme dans Word (1.17).
    let numero = 0;
    blocs.forEach((bloc, index) => {
      if (bloc.type === 'TABLE' || bloc.type === 'IMAGE') {
        if (index === 0) page.appendChild(espace());
        page.appendChild(dessinerFigure(bloc));
        const suivant = blocs[index + 1];
        // Une ligne où écrire après un tableau ou une image, s'il n'y a pas déjà du texte.
        if (!suivant || suivant.type === 'TABLE' || suivant.type === 'IMAGE') page.appendChild(espace());
        return;
      }
      const lignes = lignesDuBloc(bloc);
      const aligne = alignementCss(bloc);
      if (bloc.type === 'BULLET' || bloc.type === 'NUMBERED') {
        const liste = element(bloc.type === 'NUMBERED' ? 'ol' : 'ul', 'w-liste');
        liste.dataset.bloc = bloc.id;
        if (bloc.type === 'NUMBERED') {
          liste.start = numero + 1;
          numero += lignes.length;
        }
        if (bloc.alignement) liste.dataset.a = bloc.alignement;
        if (bloc.style) liste.dataset.st = bloc.style;
        liste.style.textAlign = aligne;
        lignes.forEach((l) => {
          const li = document.createElement('li');
          rendreLigne(li, l.texte, l.portions);
          liste.appendChild(li);
        });
        page.appendChild(liste);
        return;
      }
      lignes.forEach((l) => {
        const p = document.createElement('p');
        p.dataset.bloc = bloc.id;
        if (bloc.alignement) p.dataset.a = bloc.alignement;
        if (bloc.style) p.dataset.st = bloc.style;
        p.style.textAlign = aligne;
        rendreLigne(p, l.texte, l.portions);
        page.appendChild(p);
      });
    });

    if (nouvelleNote) {
      noteAffichee = note.id;
      historique = [];
      refaire = [];
      saisieEnCours = false;
    }
    marquerCode();
    stable = instantane();
    if (curseur) placerCurseur(curseur);
    planifierGouttiere();
    majEtat();
  }

  /** Plus rien de la note dans la page, ni dans l'historique d'annulation. */
  function vider() {
    if (minuterieSaisie) clearTimeout(minuterieSaisie);
    minuterieSaisie = null;
    saisieEnCours = false;
    noteAffichee = null;
    historique = [];
    refaire = [];
    stable = null;
    ligneCourante = null;
    if (!page) return;
    page.textContent = '';
    gouttiere.textContent = '';
    etat.textContent = '';
    // Ctrl+F y a recopié le texte sélectionné.
    champRecherche.value = '';
    champRemplacement.value = '';
    compteur.textContent = '';
    panneauRecherche.hidden = true;
  }

  // ---------------------------------------------------------------- relecture

  function styleVide(s) {
    return s.colorIndex === null && !s.sizeStep && !s.bold && !s.italic && !s.underline && !s.strike &&
      s.highlight === null && !s.position && !s.taillePt && !s.code && !s.mono && !s.majuscules &&
      !champsInconnus(s, CLES_PORTION);
  }

  /** Texte et portions d'une ligne (`<p>` ou `<li>`). */
  function lireLigne(el) {
    let texte = '';
    const portions = [];
    const marcheur = document.createTreeWalker(el, NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT, {
      acceptNode: (n) => (n !== el && n.nodeType === 1 && (n.tagName === 'UL' || n.tagName === 'OL'))
        ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT
    });
    let n;
    let brFinal = false;
    while ((n = marcheur.nextNode())) {
      if (n.nodeType === 1) {
        if (n.tagName === 'BR') {
          texte += '\n';
          brFinal = true;
        }
        continue;
      }
      const t = n.nodeValue.replace(/[\u200b\ufeff]/g, '');
      if (!t) continue;
      brFinal = false;
      const span = n.parentElement && n.parentElement.closest('span.f');
      const style = span && el.contains(span) ? lireDonnees(span) : null;
      if (style && !styleVide(style)) {
        portions.push(Object.assign({ start: texte.length, end: texte.length + t.length }, style));
      }
      texte += t;
    }
    // Le `<br>` qui termine une ligne n'est là que pour lui donner une hauteur.
    if (brFinal && texte.endsWith('\n')) texte = texte.slice(0, -1);
    // Une espace insécable entre deux caractères (« 12 000 € ») appartient à la note, même au bord
    // d'un lien ou d'un mot en gras. En bout de ligne ou collée à une autre espace, c'est le
    // navigateur qui l'a mise pour l'afficher.
    texte = texte.replace(/\u00a0/g, (c, i, s) =>
      (/\S/.test(s[i - 1] || '') && /\S/.test(s[i + 1] || '') ? c : ' '));
    return { texte: texte, portions: portions };
  }

  /** Les clés d'un bloc que cette version connaît (`Block`). */
  const CLES_BLOC = ['id', 'type', 'text', 'table', 'spans', 'image', 'alignement', 'style'];

  /**
   * Bloc recomposé d'après ses lignes. [ancien] : le bloc de la note qui portait cet identifiant,
   * dont on garde les champs inconnus (D-040). Un paragraphe né d'une coupure a un nouvel
   * identifiant, donc pas d'ancien : il repart sans eux, comme `PageWord.couper`.
   */
  function assembler(type, id, lignes, alignement, ancien, style) {
    let texte = '';
    let spans = [];
    lignes.forEach((l, i) => {
      if (i) texte += '\n';
      const decalage = texte.length;
      spans = spans.concat(l.portions.map((p) => Object.assign({}, p, { start: p.start + decalage, end: p.end + decalage })));
      texte += l.texte;
    });
    const bloc = Object.assign({}, champsInconnus(ancien, CLES_BLOC),
      { id: id, type: type, text: texte, spans: fusionnerPortions(spans) });
    if (alignement) bloc.alignement = alignement;
    // Style de paragraphe (D-061) : celui des lignes ; une valeur inconnue reste telle quelle.
    if (style) bloc.style = style;
    return bloc;
  }

  /** La page relue en blocs. Les tableaux et images sont repris tels quels, par identifiant. */
  function lirePage() {
    const anciens = {};
    note.blocs.forEach((b) => { anciens[b.id] = b; });
    const blocs = [];
    const vus = new Set();
    let courant = null;   // { type, id, lignes, alignement }
    const pousser = () => {
      if (courant) blocs.push(assembler(courant.type, courant.id, courant.lignes, courant.alignement, anciens[courant.id], courant.style));
      courant = null;
    };

    Array.from(page.children).forEach((enfant) => {
      const nom = enfant.tagName;
      if (nom === 'FIGURE') {
        pousser();
        const bloc = anciens[enfant.dataset.bloc];
        if (bloc && !vus.has(bloc.id)) {
          blocs.push(bloc);
          vus.add(bloc.id);
        }
        return;
      }
      if (nom === 'UL' || nom === 'OL') {
        const type = nom === 'OL' ? 'NUMBERED' : 'BULLET';
        const lignes = Array.from(enfant.querySelectorAll('li')).map(lireLigne);
        let id = enfant.dataset.bloc;
        if (courant && courant.type === type && courant.id === id) {
          courant.lignes = courant.lignes.concat(lignes);
          return;
        }
        pousser();
        if (!id || vus.has(id)) {
          id = identifiant();
          enfant.dataset.bloc = id;
        }
        vus.add(id);
        courant = { type: type, id: id, lignes: lignes, alignement: enfant.dataset.a, style: enfant.dataset.st };
        return;
      }
      // Paragraphe (ou tout autre élément, relu comme tel).
      const ligne = lireLigne(enfant);
      let id = enfant.dataset.bloc;
      if (courant && courant.type === 'TEXT' && (!id || id === courant.id)) {
        courant.lignes.push(ligne);
        if (!id) enfant.dataset.bloc = courant.id;
        enfant.classList.remove('w-espace');
        return;
      }
      // Ligne d'appoint laissée vide après un tableau : ce n'est pas un paragraphe de la note.
      if (!id && enfant.classList.contains('w-espace') && !ligne.texte) {
        pousser();
        return;
      }
      pousser();
      if (!id || vus.has(id)) {
        id = identifiant();
        enfant.dataset.bloc = id;
      }
      enfant.classList.remove('w-espace');
      vus.add(id);
      courant = { type: 'TEXT', id: id, lignes: [ligne], alignement: enfant.dataset.a, style: enfant.dataset.st };
    });
    pousser();
    if (!blocs.length) blocs.push({ id: identifiant(), type: 'TEXT', text: '', spans: [] });
    return blocs;
  }

  /** Recopie la page dans `note.blocs`. Sans effet si la vue Word n'est pas affichée. */
  function synchroniser() {
    if (!page || !note || noteAffichee !== note.id || !note.modifiable) return;
    note.blocs = lirePage();
  }

  // ---------------------------------------------------------------- nettoyage

  function deballer(el) {
    while (el.firstChild) el.parentNode.insertBefore(el.firstChild, el);
    el.remove();
  }

  /**
   * Remet la page en forme après une frappe : le navigateur crée parfois des `<div>`, des `<b>`
   * ou des `<span style>` de son cru. Ce qui n'est ni ligne, ni liste, ni figure, ni morceau
   * mis en forme est déballé — son texte reste, à sa place.
   */
  function normaliser() {
    Array.from(page.childNodes).forEach((n) => {
      if (n.nodeType === 3) {
        if (!n.nodeValue) {
          n.remove();
          return;
        }
        const p = document.createElement('p');
        page.insertBefore(p, n);
        p.appendChild(n);
      } else if (n.nodeType === 1 && n.tagName === 'DIV') {
        const p = document.createElement('p');
        Object.keys(n.dataset).forEach((k) => { p.dataset[k] = n.dataset[k]; });
        page.insertBefore(p, n);
        while (n.firstChild) p.appendChild(n.firstChild);
        n.remove();
      } else if (n.nodeType === 1 && ['P', 'UL', 'OL', 'FIGURE'].indexOf(n.tagName) < 0) {
        const p = document.createElement('p');
        page.insertBefore(p, n);
        p.appendChild(n);
      }
    });
    page.querySelectorAll(':scope > p, :scope > ul li, :scope > ol li').forEach((ligne) => {
      ligne.querySelectorAll('*').forEach((e) => {
        if (!e.isConnected || !ligne.contains(e)) return;
        if (e.tagName === 'BR' || e.tagName === 'UL' || e.tagName === 'OL' || e.tagName === 'LI') return;
        if (e.tagName === 'SPAN' && e.classList.contains('f')) {
          // Un morceau mis en forme dans un autre : on le remonte à plat.
          const parent = e.parentElement && e.parentElement.closest('span.f');
          if (parent && ligne.contains(parent)) deballer(parent);
          return;
        }
        deballer(e);
      });
    });
    if (!page.firstChild) page.appendChild(espace());
    marquerCode();
    // Entrée recopie la classe de la ligne d'origine sur la nouvelle : un seul surlignage à la fois.
    page.querySelectorAll('.w-courante').forEach((l) => {
      if (l !== ligneCourante) l.classList.remove('w-courante');
    });
  }

  // ---------------------------------------------------------------- curseur

  function lignesDeLaPage() {
    return Array.from(page.querySelectorAll(':scope > p, :scope > ul > li, :scope > ol > li, :scope > figure'));
  }

  function ligneDe(noeud) {
    let n = noeud && (noeud.nodeType === 3 ? noeud.parentElement : noeud);
    while (n && n !== page) {
      if (n.parentElement === page && (n.tagName === 'P' || n.tagName === 'FIGURE' || n.tagName === 'DIV')) return n;
      if (n.tagName === 'LI' && n.parentElement && n.parentElement.parentElement === page) return n;
      n = n.parentElement;
    }
    return null;
  }

  function selectionDansPage() {
    const sel = window.getSelection();
    if (!sel || !sel.rangeCount || !page) return null;
    const r = sel.getRangeAt(0);
    return page.contains(r.startContainer) && page.contains(r.endContainer) ? r : null;
  }

  function decalageDans(ligne, noeud, decalage) {
    const r = document.createRange();
    r.selectNodeContents(ligne);
    try {
      r.setEnd(noeud, decalage);
    } catch (e) {
      return 0;
    }
    return r.toString().length;
  }

  function positionCurseur() {
    const r = selectionDansPage();
    if (!r) return null;
    const lignes = lignesDeLaPage();
    const debut = ligneDe(r.startContainer);
    const fin = ligneDe(r.endContainer);
    if (!debut) return null;
    return {
      ligne: lignes.indexOf(debut),
      decalage: decalageDans(debut, r.startContainer, r.startOffset),
      ligneFin: fin ? lignes.indexOf(fin) : lignes.indexOf(debut),
      decalageFin: fin ? decalageDans(fin, r.endContainer, r.endOffset) : 0
    };
  }

  function pointDans(ligne, decalage) {
    const marcheur = document.createTreeWalker(ligne, NodeFilter.SHOW_TEXT);
    let reste = decalage;
    let n;
    let dernier = null;
    while ((n = marcheur.nextNode())) {
      dernier = n;
      if (reste <= n.nodeValue.length) return { noeud: n, decalage: reste };
      reste -= n.nodeValue.length;
    }
    if (dernier) return { noeud: dernier, decalage: dernier.nodeValue.length };
    return { noeud: ligne, decalage: 0 };
  }

  function placerCurseur(pos) {
    if (!pos) return;
    const lignes = lignesDeLaPage();
    const a = lignes[Math.min(pos.ligne, lignes.length - 1)];
    const b = lignes[Math.min(pos.ligneFin, lignes.length - 1)] || a;
    if (!a || a.tagName === 'FIGURE') return;
    const debut = pointDans(a, pos.decalage);
    const fin = b && b.tagName !== 'FIGURE' ? pointDans(b, pos.decalageFin) : debut;
    const sel = window.getSelection();
    try {
      sel.setBaseAndExtent(debut.noeud, debut.decalage, fin.noeud, fin.decalage);
    } catch (e) {
    }
  }

  // ---------------------------------------------------------------- annuler / rétablir

  function instantane() {
    return { blocs: JSON.stringify(note.blocs), curseur: page ? positionCurseur() : null };
  }

  /** À appeler AVANT une commande : la note telle qu'elle était revient avec Ctrl+Z. */
  function avantCommande() {
    terminerSaisie();
    synchroniser();
    historique.push(instantane());
    if (historique.length > 200) historique.shift();
    refaire = [];
  }

  function apresCommande() {
    toucher();
    stable = instantane();
  }

  function terminerSaisie() {
    if (minuterieSaisie) clearTimeout(minuterieSaisie);
    minuterieSaisie = null;
    if (saisieEnCours) {
      saisieEnCours = false;
      synchroniser();
      stable = instantane();
    }
  }

  function restaurer(etatNote) {
    note.blocs = JSON.parse(etatNote.blocs);
    dessiner();
    placerCurseur(etatNote.curseur);
    toucher();
    stable = instantane();
  }

  function annuler() {
    terminerSaisie();
    const precedent = historique.pop();
    if (!precedent) {
      signaler('Rien à annuler.');
      return;
    }
    synchroniser();
    refaire.push(instantane());
    restaurer(precedent);
  }

  function retablir() {
    terminerSaisie();
    const suivant = refaire.pop();
    if (!suivant) return;
    synchroniser();
    historique.push(instantane());
    restaurer(suivant);
  }

  // ---------------------------------------------------------------- saisie

  function plageTouche(r, selecteur) {
    return Array.from(page.querySelectorAll(selecteur)).some((el) => r.intersectsNode(el));
  }

  function avantSaisie(e) {
    const type = e.inputType || '';
    if (type === 'historyUndo') { e.preventDefault(); annuler(); return; }
    if (type === 'historyRedo') { e.preventDefault(); retablir(); return; }
    // Les mises en forme du navigateur (Ctrl+B natif…) produiraient du HTML étranger.
    if (type.indexOf('format') === 0) { e.preventDefault(); return; }

    const r = selectionDansPage();
    if (r && (type.indexOf('delete') === 0 || type.indexOf('insert') === 0)) {
      // Une sélection qui englobe un tableau ou une image l'effacerait d'une frappe.
      if (!r.collapsed && plageTouche(r, ':scope > figure')) {
        e.preventDefault();
        signaler('La sélection contient un tableau ou une image : supprimez-les avec leur ✕.');
        return;
      }
      if (r.collapsed) {
        const ligne = ligneDe(r.startContainer);
        const d = ligne ? decalageDans(ligne, r.startContainer, r.startOffset) : -1;
        const voisinAvant = ligne && ligne.previousElementSibling;
        const voisinApres = ligne && ligne.nextElementSibling;
        if (type === 'deleteContentBackward' && d === 0 && voisinAvant && voisinAvant.tagName === 'FIGURE') {
          e.preventDefault();
          return;
        }
        if (type === 'deleteContentForward' && ligne && d === ligne.textContent.length &&
          voisinApres && voisinApres.tagName === 'FIGURE') {
          e.preventDefault();
          return;
        }
      }
    }

    // Début d'une rafale de frappe : l'état d'avant rejoint la pile d'annulation.
    if (!saisieEnCours) {
      if (stable) {
        historique.push(stable);
        if (historique.length > 200) historique.shift();
      }
      refaire = [];
      saisieEnCours = true;
    }
    if (minuterieSaisie) clearTimeout(minuterieSaisie);
    minuterieSaisie = setTimeout(terminerSaisie, 900);
  }

  function apresSaisie() {
    normaliser();
    toucher();
    planifierGouttiere();
    majEtat();
  }

  /**
   * Raccourcis du menu « Styles » (D-061), d'après la lettre produite. Ctrl+Maj+, se reconnaît
   * aussi à ce que donne Maj sur cette touche : « < » en QWERTY, « ? » en AZERTY.
   */
  const RACCOURCIS_STYLES = { e: 'code', m: 'mono', h: 'surligneur', u: 'majuscules', p: 'chapeau', c: 'blocCode' };

  function cleDeRaccourci(e) {
    if (e.shiftKey) {
      const lettre = RACCOURCIS_STYLES[(e.key || '').toLowerCase()];
      if (lettre) return lettre;
      return [',', '<', '?'].indexOf(e.key) >= 0 || e.code === 'Comma' ? 'petit' : null;
    }
    return e.code === 'Space' || e.key === ' ' ? 'effacer' : null;
  }

  function touche(e) {
    const ctrl = e.ctrlKey || e.metaKey;
    const t = e.key.toLowerCase();
    // Menu « Styles » : Ctrl+Maj+lettre (avant Ctrl+H, Ctrl+U… sans Maj), et Ctrl+Espace.
    if (ctrl && !e.altKey) {
      const cle = cleDeRaccourci(e);
      const style = cle && STYLES.find((s) => s.cle === cle);
      if (style) {
        e.preventDefault();
        e.stopPropagation();
        appliquerStyleMenu(style);
        return;
      }
    }
    if (e.key === 'Enter' && !e.shiftKey && !ctrl && !e.altKey && entreeStylee()) {
      e.preventDefault();
      return;
    }
    if (ctrl && !e.altKey) {
      if (t === 'z' && !e.shiftKey) { e.preventDefault(); annuler(); e.stopPropagation(); return; }
      if (t === 'y' || (t === 'z' && e.shiftKey)) { e.preventDefault(); retablir(); e.stopPropagation(); return; }
      const attribut = { b: 'gras', i: 'italique', u: 'souligne' }[t];
      if (attribut && !e.shiftKey) { e.preventDefault(); e.stopPropagation(); mettreEnForme({ basculer: attribut }); return; }
      if (t === 'f') { e.preventDefault(); ouvrirRecherche(false); return; }
      if (t === 'h') { e.preventDefault(); ouvrirRecherche(true); return; }
    }
    if (e.key === 'Tab' && !ctrl) {
      // Comme Notepad : une tabulation dans le texte, pas un saut vers le bouton suivant. Dans un
      // bloc de code (1.27), quatre espaces, comme sur le PC et le téléphone.
      e.preventDefault();
      document.execCommand('insertText', false, ligneDeCode() ? '    ' : '\t');
    }
  }

  function clicLien(e) {
    const lien = e.target && e.target.closest && e.target.closest('.w-lien');
    if (!lien || !(e.ctrlKey || e.metaKey)) return;
    e.preventDefault();
    window.open(lien.dataset.href, '_blank', 'noopener,noreferrer');
  }

  // ---------------------------------------------------------------- coller

  function coller(e) {
    // Un collage dans le champ d'une cellule (ou de tout objet) remonte jusqu'à la page : le champ
    // l'a déjà traité (grille ou image dans la cellule, `gererCollage`), sinon le navigateur y colle
    // le texte. Le reprendre ici ajoutait en plus un bloc image sous le curseur (1.27).
    const cible = e.target && e.target.closest ? e.target.closest('figure') : null;
    if (cible && page.contains(cible)) return;
    // Des cellules choisies : le collage va dans le tableau (grille ou image, 1.27), même si la
    // page a gardé le focus pendant le choix à la souris.
    if (note && note.modifiable && e.clipboardData && collerDansLeChoix(e)) return;
    e.preventDefault();
    if (!note || !note.modifiable || !e.clipboardData) return;
    // Dans un bloc de code, on colle du texte brut, tabulations comprises (jamais un tableau).
    const dansCode = !!ligneDeCode();
    const grille = dansCode ? null : grilleDepuisPressePapiers(e.clipboardData);
    if (grille && grille.length && !(grille.length === 1 && grille[0].length <= 1)) {
      // Un tableau copié dans Excel ou sur une page web devient un vrai tableau, forme et couleurs
      // comprises, inséré sous la ligne du curseur.
      const largeurMax = grille.reduce((m, l) => Math.max(m, l.length), 0);
      const cellSpans = {};
      const rows = grille.map((ligne, r) => {
        const cellules = [];
        for (let c = 0; c < largeurMax; c++) {
          const cellule = ligne[c] || { texte: '', couleur: null };
          cellules.push(cellule.texte);
          if (cellule.couleur !== null && cellule.couleur !== undefined && cellule.texte) {
            cellSpans[r + ':' + c] = [{ start: 0, end: cellule.texte.length, colorIndex: cellule.couleur, sizeStep: 0 }];
          }
        }
        return cellules;
      });
      insererBloc({ id: identifiant(), type: 'TABLE', text: '', spans: [], table: { rows: rows, headerRow: false, cellSpans: cellSpans } });
      signaler('Tableau collé : ' + rows.length + ' ligne(s) × ' + largeurMax + ' colonne(s).');
      return;
    }
    const texte = (e.clipboardData.getData('text/plain') || '').replace(/\r\n?/g, '\n');
    /*
     * Une image dans le presse-papiers (capture d'écran, « Copier l'image ») : insérée sous la
     * ligne du curseur, comme avec le bouton « Image » (1.20). Seulement s'il n'y a pas de texte :
     * Excel et Word joignent une image de ce qu'on copie, c'est alors le texte qu'on veut.
     */
    if (!texte.trim() && !dansCode) {
      const image = imageDuPressePapiers(e.clipboardData);
      if (image) {
        insererImage(image);
        return;
      }
    }
    if (!texte) return;
    texte.split('\n').forEach((ligne, i) => {
      if (i) document.execCommand('insertParagraph');
      if (ligne) document.execCommand('insertText', false, ligne);
    });
  }

  function imageDuPressePapiers(donnees) {
    const elements = Array.from(donnees.items || []);
    for (const element of elements) {
      if (element.kind === 'file' && /^image\//.test(element.type)) {
        const fichier = element.getAsFile();
        if (fichier) return fichier;
      }
    }
    return Array.from(donnees.files || []).find((f) => /^image\//.test(f.type)) || null;
  }

  function commandeNative(nom) {
    try {
      if (!document.execCommand(nom)) throw new Error();
    } catch (e) {
      signaler('Le navigateur a refusé : utilisez ' + (nom === 'cut' ? 'Ctrl+X' : 'Ctrl+C') + '.');
    }
  }

  // ---------------------------------------------------------------- mise en forme

  /** Les nœuds de texte de la plage, coupés à ses bornes. */
  function noeudsDeLaPlage(r) {
    if (r.startContainer.nodeType === 3 && r.startOffset > 0 && r.startOffset < r.startContainer.length) {
      const suite = r.startContainer.splitText(r.startOffset);
      r.setStart(suite, 0);
    }
    if (r.endContainer.nodeType === 3 && r.endOffset > 0 && r.endOffset < r.endContainer.length) {
      r.endContainer.splitText(r.endOffset);
    }
    const noeuds = [];
    const marcheur = document.createTreeWalker(page, NodeFilter.SHOW_TEXT);
    let n;
    while ((n = marcheur.nextNode())) {
      if (!n.nodeValue || !r.intersectsNode(n)) continue;
      if (n.parentElement.closest('figure')) continue;
      if (n === r.startContainer && r.startOffset >= n.length) continue;
      if (n === r.endContainer && r.endOffset === 0) continue;
      noeuds.push(n);
    }
    return noeuds;
  }

  /** Isole un nœud de texte dans son propre `<span class="f">` (en découpant son parent). */
  function isoler(noeud) {
    const parent = noeud.parentElement;
    if (!parent.classList.contains('f')) {
      const span = element('span', 'f');
      parent.insertBefore(span, noeud);
      span.appendChild(noeud);
      return span;
    }
    if (parent.childNodes.length === 1) return parent;
    if (noeud.previousSibling) {
      const avant = parent.cloneNode(false);
      while (parent.firstChild !== noeud) avant.appendChild(parent.firstChild);
      parent.parentNode.insertBefore(avant, parent);
    }
    if (noeud.nextSibling) {
      const apres = parent.cloneNode(false);
      while (noeud.nextSibling) apres.appendChild(noeud.nextSibling);
      parent.parentNode.insertBefore(apres, parent.nextSibling);
    }
    return parent;
  }

  const CLES = { gras: 'g', italique: 'i', souligne: 's', barre: 'b', code: 'k', mono: 'm', majuscules: 'u' };
  const POSITIONS = { exposant: '1', indice: '-1' };

  /**
   * Gras, couleur, taille… sur la sélection de la page, ou sur la ligne du curseur s'il n'y a
   * pas de sélection (comme dans la vue blocs, où l'on colore le paragraphe d'un geste).
   *
   * Sur des cellules de tableau, la mise en forme passe par le téléphone, comme dans la vue
   * blocs : c'est lui qui tient les portions des cellules.
   */
  function mettreEnForme(action) {
    if (!note || !note.modifiable) return;
    if (dansLesCellules()) {
      if (!selection) {
        signaler('Choisissez d’abord des cellules ou du texte.');
        return;
      }
      if (action.basculer) appliquerStyle(undefined, undefined, false, action.basculer);
      else if (action.surligneur !== undefined) appliquerStyle(undefined, undefined, false, undefined, { surligneur: action.surligneur });
      else if (action.retirerSurligneur) appliquerStyle(undefined, undefined, false, undefined, { retirerSurligneur: true });
      else if (action.taillePt !== undefined) appliquerStyle(undefined, undefined, false, undefined, { taillePt: action.taillePt });
      else if (action.couleur !== undefined) appliquerStyle(action.couleur, undefined, false);
      else if (action.taille) appliquerStyle(undefined, action.taille, false);
      else if (action.cran !== undefined) appliquerStyle(undefined, action.cran, false);
      else if (action.effacer) appliquerStyle(undefined, undefined, true);
      return;
    }

    let r = selectionDansPage();
    if (!r) {
      signaler('Placez le curseur dans le texte ou sélectionnez-en une partie.');
      return;
    }
    r = r.cloneRange();
    if (r.collapsed) {
      const ligne = ligneDe(r.startContainer);
      if (!ligne || ligne.tagName === 'FIGURE') return;
      r.selectNodeContents(ligne);
    }
    avantCommande();
    const noeuds = noeudsDeLaPlage(r);
    if (!noeuds.length) return;
    const spans = noeuds.map(isoler);

    if (action.basculer && POSITIONS[action.basculer]) {
      // Exposant / indice : une seule position à la fois, comme dans Word.
      const valeur = POSITIONS[action.basculer];
      const tous = spans.every((s) => s.dataset.p === valeur);
      spans.forEach((s) => {
        if (tous) delete s.dataset.p;
        else s.dataset.p = valeur;
      });
    } else if (action.basculer) {
      const cle = CLES[action.basculer];
      const tous = spans.every((s) => s.dataset[cle] === '1');
      spans.forEach((s) => {
        if (tous) delete s.dataset[cle];
        else s.dataset[cle] = '1';
      });
    } else if (action.surligneur !== undefined) {
      spans.forEach((s) => { s.dataset.h = String(action.surligneur); });
    } else if (action.retirerSurligneur) {
      spans.forEach((s) => { delete s.dataset.h; });
    } else if (action.taillePt !== undefined) {
      // Une taille en points remplace le cran A+/A− (comme sur le téléphone).
      spans.forEach((s) => {
        delete s.dataset.t;
        if (action.taillePt) s.dataset.pt = String(action.taillePt);
        else delete s.dataset.pt;
      });
    } else if (action.couleur !== undefined) {
      spans.forEach((s) => { s.dataset.c = String(action.couleur); });
    } else if (action.taille) {
      // A+ / A− : de taille en taille dans la liste des points si une taille en points est posée,
      // sinon de cran en cran.
      const pt = Number(spans[0].dataset.pt || 0);
      if (pt) {
        const i = TAILLES_POINTS.indexOf(pt);
        const suivante = TAILLES_POINTS[Math.max(0, Math.min(TAILLES_POINTS.length - 1, (i < 0 ? 4 : i) + action.taille))];
        spans.forEach((s) => { s.dataset.pt = String(suivante); });
      } else {
        const actuel = Number(spans[0].dataset.t || 0);
        const cran = Math.max(-2, Math.min(3, actuel + action.taille));
        spans.forEach((s) => {
          if (cran) s.dataset.t = String(cran);
          else delete s.dataset.t;
        });
      }
    } else if (action.effacer) {
      spans.forEach((s) => ['c', 't', 'g', 'i', 's', 'b', 'h', 'p', 'pt', 'k', 'm', 'u'].forEach((k) => { delete s.dataset[k]; }));
    } else if (action.cran !== undefined) {
      // « Petit » du menu Styles : le cran −1 (sans taille en points), ou le retour à la normale.
      spans.forEach((s) => {
        delete s.dataset.pt;
        if (action.cran) s.dataset.t = String(action.cran);
        else delete s.dataset.t;
      });
    }
    spans.forEach(habiller);

    const sel = window.getSelection();
    const premier = noeuds[0];
    const dernier = noeuds[noeuds.length - 1];
    sel.setBaseAndExtent(premier, 0, dernier, dernier.nodeValue.length);
    apresCommande();
    planifierGouttiere();
  }

  // ---------------------------------------------------------------- blocs : insérer, convertir

  /** Le bloc et la ligne (dans ce bloc) où se trouve le curseur. */
  function blocDuCurseur() {
    const r = selectionDansPage();
    const ligne = r ? ligneDe(r.startContainer) : null;
    if (!ligne) return null;
    const conteneur = ligne.tagName === 'LI' ? ligne.parentElement : ligne;
    const id = conteneur.dataset.bloc;
    let indexLigne = 0;
    if (ligne.tagName === 'LI') {
      indexLigne = Array.from(conteneur.querySelectorAll('li')).indexOf(ligne);
    } else if (id) {
      indexLigne = Array.from(page.querySelectorAll(':scope > p')).filter((p) => p.dataset.bloc === id).indexOf(ligne);
    }
    let indexLigneFin = indexLigne;
    const fin = ligneDe(r.endContainer);
    if (fin && fin !== ligne) {
      const conteneurFin = fin.tagName === 'LI' ? fin.parentElement : fin;
      if (conteneurFin.dataset.bloc === id) {
        indexLigneFin = fin.tagName === 'LI'
          ? Array.from(conteneur.querySelectorAll('li')).indexOf(fin)
          : Array.from(page.querySelectorAll(':scope > p')).filter((p) => p.dataset.bloc === id).indexOf(fin);
      }
    }
    return { id: id, ligne: Math.max(0, indexLigne), ligneFin: Math.max(indexLigne, indexLigneFin), figure: ligne.tagName === 'FIGURE' };
  }

  /** Découpe un bloc de texte en lignes [0, k) et [k, fin). */
  function couper(bloc, k) {
    const lignes = (bloc.text || '').split('\n');
    if (k <= 0 || k >= lignes.length) return k <= 0 ? [null, bloc] : [bloc, null];
    const texteAvant = lignes.slice(0, k).join('\n');
    const debutApres = texteAvant.length + 1;
    const avant = Object.assign({}, bloc, { text: texteAvant, spans: portionsDeLigne(bloc.spans, 0, texteAvant.length) });
    const apres = {
      id: identifiant(), type: bloc.type,
      text: (bloc.text || '').slice(debutApres),
      spans: portionsDeLigne(bloc.spans, debutApres, (bloc.text || '').length)
    };
    // Comme `PageWord.couper` : la seconde moitié garde l'alignement et le style du paragraphe.
    if (bloc.alignement) apres.alignement = bloc.alignement;
    if (bloc.style) apres.style = bloc.style;
    return [avant, apres];
  }

  /** Index de `note.blocs` juste après la ligne du curseur, en coupant le paragraphe si besoin. */
  function emplacementApresCurseur() {
    const ici = blocDuCurseur();
    if (!ici || !ici.id) return note.blocs.length;
    const i = note.blocs.findIndex((b) => b.id === ici.id);
    if (i < 0) return note.blocs.length;
    const bloc = note.blocs[i];
    if (bloc.type !== 'TEXT') return i + 1;
    const [avant, apres] = couper(bloc, ici.ligne + 1);
    note.blocs.splice(i, 1, ...[avant, apres].filter(Boolean));
    return i + 1;
  }

  function insererBloc(nouveau) {
    if (!note || !note.modifiable) return;
    avantCommande();
    const index = emplacementApresCurseur();
    note.blocs.splice(index, 0, nouveau);
    dessiner();
    apresCommande();
  }

  async function insererImage(fichier) {
    if (!note || !note.modifiable) return;
    const cible = note;
    avantCommande();
    const index = emplacementApresCurseur();
    const precedent = index > 0 ? note.blocs[index - 1].id : null;
    // La découpe du paragraphe doit être visible dans la page AVANT l'enregistrement : celui-ci
    // relit la page, et une page restée d'un seul tenant annulerait la découpe.
    dessiner();
    toucher();
    signaler('Préparation de l’image…');
    try {
      const donnees = await reduireImage(fichier);
      if (note !== cible) return;
      await confier('Envoi de l’image…', async () => {
        const reponse = await api('/api/image', { corps: { id: cible.id, donnees: donnees }, delai: 60000 });
        if (!(await rechargerNote(cible))) return;
        // Le téléphone a posé l'image en fin de note : on la ramène sous la ligne du curseur.
        const i = cible.blocs.findIndex((b) => b.id === reponse.bloc);
        if (i >= 0) {
          const [image] = cible.blocs.splice(i, 1);
          const p = cible.blocs.findIndex((b) => b.id === precedent);
          const place = precedent === null ? 0 : (p < 0 ? i : p + 1);
          cible.blocs.splice(place, 0, image);
          if (place !== i) {
            dessiner();
            toucher();
          }
        }
        stable = instantane();
        signaler('Image ajoutée.');
      });
    } catch (e) {
      signaler(e.message);
    }
  }

  function insererLien() {
    if (!note || !note.modifiable) return;
    const r = selectionDansPage();
    if (!r) {
      signaler('Placez d’abord le curseur dans le texte.');
      return;
    }
    const adresse = window.prompt('Adresse du lien', 'https://');
    if (!adresse || adresse === 'https://') return;
    const sel = window.getSelection();
    sel.removeAllRanges();
    sel.addRange(r);
    document.execCommand('insertText', false, adresse.trim());
  }

  function alignerObjet(id, valeur) {
    avantCommande();
    note.blocs = note.blocs.map((b) => {
      if (b.id !== id) return b;
      const copie = Object.assign({}, b);
      if (valeur) copie.alignement = valeur;
      else delete copie.alignement;
      return copie;
    });
    dessiner();
    apresCommande();
  }

  /** Rotation d'un quart de tour : le fichier est réécrit sur le téléphone, puis la note relue. */
  function pivoterImage(id, sens) {
    return confier('Rotation de l’image…', async (cible) => {
      await api('/api/image-pivoter', { corps: { id: cible.id, bloc: id, sens: sens }, delai: 60000 });
      await rechargerNote(cible);
    });
  }

  /*
   * Échange un tableau ou une image avec son voisin du dessus ou du dessous. Les lignes vides
   * sont sautées : elles séparent souvent deux objets, et l'échange avec une ligne vide ne
   * ferait rien de visible.
   */
  function deplacerObjet(id, sens) {
    if (!note || !note.modifiable) return;
    const i = note.blocs.findIndex((b) => b.id === id);
    if (i < 0) return;
    const vide = (b) => b.type === 'TEXT' && !(b.text || '').trim();
    let j = i + sens;
    while (j >= 0 && j < note.blocs.length && vide(note.blocs[j])) j += sens;
    if (j < 0 || j >= note.blocs.length) {
      signaler(sens < 0 ? 'Déjà en haut de la note.' : 'Déjà en bas de la note.');
      return;
    }
    avantCommande();
    const blocs = note.blocs.slice();
    const objet = blocs.splice(i, 1)[0];
    // Après le retrait, le voisin du dessous a reculé d'une place.
    const voisin = sens < 0 ? j : j - 1;
    blocs.splice(sens < 0 ? voisin : voisin + 1, 0, objet);
    note.blocs = blocs;
    dessiner();
    apresCommande();
    const figure = document.querySelector('#word figure[data-bloc="' + id + '"]');
    if (figure) figure.scrollIntoView({ block: 'nearest' });
  }

  function supprimerObjet(id) {
    avantCommande();
    note.blocs = note.blocs.filter((b) => b.id !== id);
    if (!note.blocs.length) note.blocs.push({ id: identifiant(), type: 'TEXT', text: '', spans: [] });
    dessiner();
    apresCommande();
  }

  /**
   * Puces ou numérotation sur les lignes du curseur. Comme dans Word : les lignes deviennent une
   * liste, ou redeviennent du texte si elles en étaient déjà une du même genre.
   */
  function basculerListe(type) {
    if (!note || !note.modifiable) return;
    const ici = blocDuCurseur();
    if (!ici || ici.figure) {
      signaler('Placez le curseur sur la ou les lignes à convertir.');
      return;
    }
    const curseur = positionCurseur();
    avantCommande();
    const i = note.blocs.findIndex((b) => b.id === ici.id);
    if (i < 0) return;
    const bloc = note.blocs[i];
    if (bloc.type !== 'TEXT' && bloc.type !== type) {
      note.blocs[i] = Object.assign({}, bloc, { type: type });
    } else {
      const versType = bloc.type === type ? 'TEXT' : type;
      const [avant, reste] = couper(bloc, ici.ligne);
      const [milieu, apres] = couper(reste, ici.ligneFin - ici.ligne + 1);
      if (milieu) {
        milieu.type = versType;
        if (avant) milieu.id = identifiant();
        // Une liste n'est pas un bloc de code : la conversion lui retire ce style (PageWord).
        if (versType !== 'TEXT' && milieu.style === 'code') delete milieu.style;
      }
      note.blocs.splice(i, 1, ...[avant, milieu, apres].filter(Boolean));
    }
    dessiner();
    placerCurseur(curseur);
    apresCommande();
  }

  /**
   * Aligne les lignes du curseur. Comme dans Word, c'est le paragraphe qui s'aligne : les lignes
   * visées deviennent un bloc à part si le reste du bloc garde son alignement.
   */
  function aligner(valeur) {
    if (!note || !note.modifiable) return;
    const ici = blocDuCurseur();
    if (!ici || ici.figure) {
      signaler('Placez le curseur dans le paragraphe à aligner.');
      return;
    }
    const curseur = positionCurseur();
    avantCommande();
    const i = note.blocs.findIndex((b) => b.id === ici.id);
    if (i < 0) return;
    const bloc = note.blocs[i];
    const toutes = (bloc.text || '').split('\n').length;
    const appliquer = (b) => {
      const copie = Object.assign({}, b);
      if (valeur) copie.alignement = valeur;
      else delete copie.alignement;
      return copie;
    };
    if (ici.ligne === 0 && ici.ligneFin >= toutes - 1) {
      note.blocs[i] = appliquer(bloc);
    } else {
      const [avant, reste] = couper(bloc, ici.ligne);
      const [milieu, apres] = couper(reste, ici.ligneFin - ici.ligne + 1);
      note.blocs.splice(i, 1, ...[avant, milieu && appliquer(milieu), apres].filter(Boolean));
    }
    dessiner();
    placerCurseur(curseur);
    apresCommande();
  }

  function trierLignes() {
    if (!note || !note.modifiable) return;
    const ici = blocDuCurseur();
    if (!ici || ici.figure) {
      signaler('Placez le curseur dans le paragraphe ou la liste à trier.');
      return;
    }
    avantCommande();
    const i = note.blocs.findIndex((b) => b.id === ici.id);
    if (i < 0) return;
    const bloc = note.blocs[i];
    const lignes = lignesDuBloc(bloc).sort((a, b) => a.texte.localeCompare(b.texte, 'fr', { numeric: true, sensitivity: 'base' }));
    note.blocs[i] = Object.assign({}, bloc, assembler(bloc.type, bloc.id, lignes, bloc.alignement));
    dessiner();
    apresCommande();
    signaler('Lignes triées (' + lignes.length + ').');
  }

  function toutSelectionner() {
    page.focus();
    const r = document.createRange();
    r.selectNodeContents(page);
    const sel = window.getSelection();
    sel.removeAllRanges();
    sel.addRange(r);
  }

  // ---------------------------------------------------------------- rechercher / remplacer

  let champRecherche = null;
  let champRemplacement = null;
  let panneauRecherche = null;
  let compteur = null;

  function construireRecherche() {
    panneauRecherche = element('div', 'recherche-word');
    panneauRecherche.hidden = true;
    champRecherche = document.createElement('input');
    champRecherche.placeholder = 'Rechercher';
    champRecherche.setAttribute('aria-label', 'Texte à rechercher');
    champRemplacement = document.createElement('input');
    champRemplacement.placeholder = 'Remplacer par';
    champRemplacement.setAttribute('aria-label', 'Texte de remplacement');
    compteur = element('span', 'mention');
    const fermer = bouton('✕', () => { panneauRecherche.hidden = true; });
    fermer.title = 'Fermer';
    champRecherche.addEventListener('keydown', (e) => {
      if (e.key === 'Enter') { e.preventDefault(); chercher(); }
      if (e.key === 'Escape') panneauRecherche.hidden = true;
    });
    champRecherche.addEventListener('input', compter);
    [champRecherche, bouton('Suivant', chercher), champRemplacement, bouton('Remplacer', remplacer),
      bouton('Tout remplacer', toutRemplacer), compteur, fermer].forEach((e) => panneauRecherche.appendChild(e));
    return panneauRecherche;
  }

  function ouvrirRecherche(avecRemplacement) {
    panneauRecherche.hidden = false;
    panneauRecherche.classList.toggle('sans-remplacement', !avecRemplacement);
    const r = selectionDansPage();
    if (r && !r.collapsed && r.toString().length < 80) champRecherche.value = r.toString();
    champRecherche.focus();
    champRecherche.select();
    compter();
  }

  function lignesDeTexte() {
    return lignesDeLaPage().filter((l) => l.tagName !== 'FIGURE');
  }

  function compter() {
    const q = champRecherche.value.toLowerCase();
    if (!q) {
      compteur.textContent = '';
      return;
    }
    let total = 0;
    lignesDeTexte().forEach((l) => {
      const t = l.textContent.toLowerCase();
      let i = t.indexOf(q);
      while (i >= 0) {
        total++;
        i = t.indexOf(q, i + q.length);
      }
    });
    compteur.textContent = total ? total + ' résultat(s)' : 'Aucun résultat';
  }

  function chercher() {
    const q = champRecherche.value.toLowerCase();
    if (!q) return false;
    const lignes = lignesDeTexte();
    const pos = positionCurseur();
    const toutes = lignesDeLaPage();
    let depart = 0;
    let decalage = 0;
    if (pos) {
      const ligneCourante = toutes[pos.ligneFin];
      depart = Math.max(0, lignes.indexOf(ligneCourante));
      decalage = pos.decalageFin;
    }
    for (let tour = 0; tour <= lignes.length; tour++) {
      const index = (depart + tour) % lignes.length;
      const ligne = lignes[index];
      const i = ligne.textContent.toLowerCase().indexOf(q, tour === 0 ? decalage : 0);
      if (i >= 0) {
        const a = pointDans(ligne, i);
        const b = pointDans(ligne, i + q.length);
        window.getSelection().setBaseAndExtent(a.noeud, a.decalage, b.noeud, b.decalage);
        ligne.scrollIntoView({ block: 'center' });
        return true;
      }
    }
    signaler('Aucun résultat.');
    return false;
  }

  function remplacer() {
    const q = champRecherche.value;
    const r = selectionDansPage();
    if (q && r && r.toString().toLowerCase() === q.toLowerCase()) {
      page.focus();
      const sel = window.getSelection();
      sel.removeAllRanges();
      sel.addRange(r);
      document.execCommand('insertText', false, champRemplacement.value);
      champRecherche.focus();
    }
    chercher();
    compter();
  }

  function toutRemplacer() {
    const q = champRecherche.value;
    if (!q || !note || !note.modifiable) return;
    avantCommande();
    const bas = q.toLowerCase();
    const par = champRemplacement.value;
    let total = 0;
    note.blocs = note.blocs.map((bloc) => {
      if (bloc.type === 'TABLE' || bloc.type === 'IMAGE') return bloc;
      let texte = bloc.text || '';
      let spans = bloc.spans || [];
      let i = texte.toLowerCase().indexOf(bas);
      while (i >= 0) {
        const nouveau = texte.slice(0, i) + par + texte.slice(i + q.length);
        spans = remapPortions(spans, texte, nouveau);
        texte = nouveau;
        total++;
        i = texte.toLowerCase().indexOf(bas, i + par.length);
      }
      return Object.assign({}, bloc, { text: texte, spans: spans });
    });
    dessiner();
    apresCommande();
    compter();
    signaler(total ? total + ' remplacement(s).' : 'Aucun résultat.');
  }

  // ---------------------------------------------------------------- gouttière, ligne courante, état

  let gouttierePlanifiee = false;

  function planifierGouttiere() {
    if (gouttierePlanifiee) return;
    gouttierePlanifiee = true;
    requestAnimationFrame(() => {
      gouttierePlanifiee = false;
      dessinerGouttiere();
    });
  }

  /** Numéros de ligne, alignés sur chaque ligne de la page, comme dans Notepad. */
  function dessinerGouttiere() {
    if (!page || !gouttiere || $('word').hidden) return;
    gouttiere.textContent = '';
    const base = gouttiere.getBoundingClientRect().top;
    lignesDeLaPage().forEach((ligne, i) => {
      const n = element('div', 'numero', String(i + 1));
      n.style.top = (ligne.getBoundingClientRect().top - base) + 'px';
      if (ligne.classList.contains('w-courante')) n.classList.add('courant');
      gouttiere.appendChild(n);
    });
  }

  let ligneCourante = null;

  function majLigneCourante() {
    if (!page || $('word').hidden) return;
    const r = selectionDansPage();
    const ligne = r ? ligneDe(r.startContainer) : null;
    if (ligne === ligneCourante) {
      majEtat();
      return;
    }
    if (ligneCourante) ligneCourante.classList.remove('w-courante');
    ligneCourante = ligne;
    if (ligne) ligne.classList.add('w-courante');
    planifierGouttiere();
    majEtat();
  }

  /** Barre d'état façon Notepad : position du curseur et nombre de caractères. */
  function majEtat() {
    if (!etat || !page) return;
    const pos = positionCurseur();
    const caracteres = lignesDeTexte().reduce((n, l) => n + l.textContent.length, 0);
    const morceaux_ = [];
    if (pos) morceaux_.push('Ligne ' + (pos.ligne + 1) + ', colonne ' + (pos.decalage + 1));
    morceaux_.push(caracteres + ' caractère(s)');
    morceaux_.push(lignesDeLaPage().length + ' ligne(s)');
    if (note && !note.modifiable) morceaux_.push('Lecture seule');
    etat.textContent = morceaux_.join('   ·   ');
  }

  // ---------------------------------------------------------------- branchement

  /** Une modification faite hors de la page (image de cellule retirée…), annulable par Ctrl+Z. */
  function commande(action) {
    if (!note || !note.modifiable) return;
    avantCommande();
    action();
    dessiner();
    apresCommande();
  }

  return {
    mode: mode,
    dessiner: dessiner,
    vider: vider,
    position: positionCurseur,
    placer: placerCurseur,
    synchroniser: synchroniser,
    commande: commande,
    // Avant une modification faite par le téléphone (image envoyée dans une cellule) : la note
    // d'avant revient avec Ctrl+Z. Puis, la note relue, la page repart de là.
    retenir: () => { if (note && note.modifiable) avantCommande(); },
    stabiliser: () => { if (note) stable = instantane(); }
  };
})();
