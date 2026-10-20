/*
 * Pilote de navigateur pour le test de bout en bout du pont web de 36Note.
 *
 * Lancé par PontWebNavigateurTest, il ouvre un vrai Chromium sur le vrai serveur Kotlin, saisit
 * le code, ouvre une note et la modifie. Tout ce que les tests HTTP ne peuvent pas voir passe par
 * ici : préconnexions du navigateur, requêtes parallèles, politique de sécurité du contenu,
 * exécution du JavaScript, et surtout **ce que l'écran affiche réellement**.
 *
 * Sortie : des lignes « CLE: valeur » lues par le test.
 */
const { chromium } = require('playwright');

const port = process.argv[2];
const code = process.argv[3];
const texteAEcrire = process.argv[4] || 'écrit depuis le navigateur';
const fichierImage = process.argv[5] || null;
const base = 'http://127.0.0.1:' + port;

/*
 * Ce que « visible » veut dire, vu de l'utilisateur.
 *
 * ⚠️ On ne regarde JAMAIS `element.hidden` : c'est l'attribut que le code vient de poser
 * lui-même, pas ce que le navigateur affiche. Dans 36Messages, cette confusion a laissé passer
 * le défaut central du pont pendant six versions — l'attribut était bien posé, et l'écran ne
 * bougeait pas, parce qu'une règle de style de la page l'emportait sur celle du navigateur.
 * Les tests affirmaient le succès en relisant l'intention du code : une tautologie.
 */
const AIDE_VISIBILITE = () => {
  window.__visible = (id) => {
    const e = document.getElementById(id);
    if (!e) return false;
    const r = e.getBoundingClientRect();
    return getComputedStyle(e).display !== 'none' &&
      r.width > 0 && r.height > 0 && r.top < window.innerHeight && r.bottom > 0;
  };
};

(async () => {
  const options = {};
  if (process.env.CHROMIUM) options.executablePath = process.env.CHROMIUM;
  const navigateur = await chromium.launch(options);
  const page = await navigateur.newPage();
  const soucis = [];
  page.on('pageerror', (e) => soucis.push('JS: ' + e.message));
  page.on('console', (m) => { if (m.type() === 'error') soucis.push('CONSOLE: ' + m.text()); });
  page.on('requestfailed', (r) =>
    soucis.push('REQUETE: ' + r.url() + ' ' + (r.failure() && r.failure().errorText)));

  await page.addInitScript(AIDE_VISIBILITE);

  try {
    const debut = Date.now();
    await page.goto(base + '/', { waitUntil: 'load', timeout: 20000 });
    await page.fill('#code', code);
    await page.click('#connecter');

    /*
     * Le serveur impose une seconde d'attente par tentative ; au-delà de quinze, quelque chose
     * est bloqué — c'est précisément ce que « il ne se passe rien » veut dire.
     *
     * ⚠️ Le message « Vérification… » est explicitement exclu : la page le pose dans le même
     * élément que les erreurs, dès le clic. Une première version de ce pilote le prenait pour un
     * refus et concluait « RESULTAT: REFUSE Vérification… » alors que l'appairage était en cours
     * — un test qui échoue en annonçant une cause fausse coûte plus cher qu'un test absent.
     */
    await page.waitForFunction(
      () => {
        if (window.__visible('application')) return true;
        const message = document.getElementById('erreur-appairage').textContent;
        return message.length > 0 && !message.startsWith('Vérification');
      },
      { timeout: 15000 }
    );

    const etat = await page.evaluate(() => ({
      appaire: window.__visible('application') && !window.__visible('appairage'),
      erreur: document.getElementById('erreur-appairage').textContent
    }));
    if (!etat.appaire) {
      console.log('RESULTAT: REFUSE ' + etat.erreur);
      if (soucis.length) console.log('SOUCIS: ' + soucis.join(' | '));
      await navigateur.close();
      return;
    }
    console.log('RESULTAT: APPAIRE en ' + (Date.now() - debut) + ' ms');

    // La liste doit être peuplée et réellement affichée.
    await page.waitForFunction(() => document.querySelectorAll('#liste .ligne').length > 0,
      { timeout: 10000 });
    const lignes = await page.evaluate(() => document.querySelectorAll('#liste .ligne').length);
    console.log('LISTE: ' + lignes);

    // Ouvrir la première note (les dossiers passent devant : on cherche l'icône de note).
    await page.evaluate(() => {
      const cibles = Array.from(document.querySelectorAll('#liste .ligne'));
      const note = cibles.find((l) => l.textContent.includes('📄')) || cibles[0];
      note.click();
    });

    await page.waitForFunction(() => window.__visible('editeur'), { timeout: 10000 });
    console.log('EDITEUR: OUI');

    /*
     * Depuis la 1.4, un bloc s'affiche d'abord **rendu** — couleurs, tailles, liens cliquables —
     * et ne devient un champ de saisie qu'au clic. Le pilote fait donc ce que fait un humain :
     * il clique sur le rendu avant de taper. Aller droit au `textarea` masqué passerait à côté
     * de la bascule, c'est-à-dire à côté de ce qu'on veut justement vérifier.
     */
    const contenu = await page.evaluate(() => {
      const rendu = document.querySelector('#blocs .rendu');
      return rendu ? rendu.textContent : '(aucun rendu)';
    });
    console.log('TEXTE: ' + contenu);

    // Le lien doit être une vraie ancre, pas du texte : c'est la reconnaissance des URL.
    const lien = await page.evaluate(() => {
      const ancre = document.querySelector('#blocs .rendu a');
      return ancre ? ancre.getAttribute('href') : '(aucun)';
    });
    console.log('LIEN: ' + lien);

    /*
     * L'image doit être réellement décodée par le navigateur.
     *
     * `naturalWidth` est la seule mesure qui prouve la chaîne entière : requête partie avec le
     * jeton dans l'en-tête, octets déchiffrés par le téléphone, objet local accepté par la
     * politique de sécurité, décodage réussi. Constater la présence d'une balise `<img>` ne
     * prouverait rien — elle existe aussi quand le chargement échoue.
     */
    await page.waitForFunction(() => {
      const img = document.querySelector('#blocs .image-bloc img');
      return img && img.complete && img.naturalWidth > 0;
    }, { timeout: 10000 }).catch(() => {});
    const image = await page.evaluate(() => {
      const img = document.querySelector('#blocs .image-bloc img');
      return img ? img.naturalWidth + 'x' + img.naturalHeight : '(aucune)';
    });
    console.log('IMAGE: ' + image);

    /*
     * Envoi d'une image DEPUIS le navigateur.
     *
     * `setInputFiles` alimente le champ de fichier masqué exactement comme le ferait un
     * utilisateur passant par le sélecteur du système. Tout le reste est du vrai code : le
     * canevas réduit l'image, elle part en base64, le téléphone la décode, la chiffre et crée
     * le bloc, puis la page relit la note.
     */
    if (fichierImage) {
      await page.setInputFiles('#fichier-image', fichierImage);
      await page.waitForFunction(
        () => document.querySelectorAll('#blocs .image-bloc').length >= 2,
        { timeout: 20000 }
      ).catch(() => {});
      const combien = await page.evaluate(
        () => document.querySelectorAll('#blocs .image-bloc').length
      );
      console.log('ENVOI: ' + combien);
    }

    /*
     * Redimensionnement au doigt.
     *
     * La souris de Playwright produit de vrais événements de pointeur, ceux-là mêmes que la
     * poignée écoute — c'est donc le geste tactile qui est éprouvé, et pas seulement l'appel de
     * la fonction qui est derrière.
     */
    const poignee = await page.$('#blocs .poignee-taille');
    if (poignee) {
      // ⚠️ Sans ce défilement, la poignée peut se trouver sous la ligne de flottaison : les
      // coordonnées rendues par `boundingBox` sont alors hors du viewport, la souris n'atteint
      // jamais l'élément, et le geste paraît sans effet alors que le code est bon.
      await poignee.scrollIntoViewIfNeeded();
      const boite = await poignee.boundingBox();
      await page.mouse.move(boite.x + boite.width / 2, boite.y + boite.height / 2);
      await page.mouse.down();
      await page.mouse.move(boite.x - 140, boite.y + boite.height / 2, { steps: 12 });
      await page.mouse.up();
      await page.waitForTimeout(600);
      const largeur = await page.evaluate(
        () => document.querySelector('#blocs .taille-valeur').textContent
      );
      console.log('TAILLE: ' + largeur);
    }

    await page.click('#blocs .rendu');
    await page.waitForFunction(() => {
      const zone = document.querySelector('#blocs textarea');
      return zone && !zone.hidden;
    }, { timeout: 5000 });
    console.log('SAISIE: ouverte');

    // Modifier, puis attendre que la page annonce elle-même l'enregistrement.
    await page.fill('#blocs textarea', texteAEcrire);
    await page.waitForFunction(
      () => document.getElementById('sauvegarde').textContent === 'Enregistré',
      { timeout: 15000 }
    );
    console.log('ENREGISTRE: OUI');

    /*
     * Insertion ENTRE deux lignes, puis entre deux colonnes, par les « + » posés sur les
     * séparations. Le « + » sous la ligne « Alice » insère entre Alice et Bob ; celui entre les
     * deux colonnes insère une colonne au milieu. On vérifie ce que l'écran affiche.
     */
    const lignesAffichees = () => page.evaluate(() => Array.from(
      document.querySelectorAll('#blocs table.tableau tr:not(.outils)')
    ).map((tr) => Array.from(tr.querySelectorAll('input')).map((i) => i.value).join(',')));

    const plusLigne = await page.$('#blocs table.tableau button[data-ligne="2"]');
    if (plusLigne) {
      await plusLigne.scrollIntoViewIfNeeded();
      await plusLigne.click();
      await page.waitForFunction(
        () => document.querySelectorAll('#blocs table.tableau tr:not(.outils)').length === 4,
        { timeout: 10000 }
      ).catch(() => {});
      console.log('TABLEAU: ' + (await lignesAffichees()).map((l) => l.split(',')[0]).join('|'));

      const plusColonne = await page.$('#blocs table.tableau button[data-colonne="1"]');
      if (plusColonne) {
        await plusColonne.click();
        await page.waitForFunction(
          () => document.querySelectorAll('#blocs table.tableau tr:not(.outils)')[0]
            .querySelectorAll('input').length === 3,
          { timeout: 10000 }
        ).catch(() => {});
        console.log('COLONNES: ' + (await lignesAffichees())[0].split(',').join('|'));
      }
    } else {
      console.log('TABLEAU: aucun bouton +');
    }

    // Une note verrouillée doit rester fermée : on clique dessus et on vérifie que l'éditeur
    // n'affiche pas son contenu.
    const verrouillee = await page.evaluate(() => {
      const ligne = Array.from(document.querySelectorAll('#liste .ligne'))
        .find((l) => l.textContent.includes('🔒'));
      if (!ligne) return 'absente';
      ligne.click();
      return 'cliquée';
    });
    if (verrouillee === 'cliquée') {
      await page.waitForTimeout(1500);
      const fuite = await page.evaluate(() => document.body.innerText);
      console.log('COFFRE: ' + (fuite.includes('SECRET-DU-COFFRE') ? 'FUITE' : 'ferme'));
    } else {
      console.log('COFFRE: absente');
    }
  } catch (e) {
    console.log('RESULTAT: BLOQUE ' + e.message.split('\n')[0]);
  }
  if (soucis.length) console.log('SOUCIS: ' + soucis.join(' | '));
  await navigateur.close();
})();
