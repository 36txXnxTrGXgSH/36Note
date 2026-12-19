# FR-016 — Export et import `.36note`
- Priorité : P1
- Jalon : M1 · Crates : note36-core · Dépend de : FR-006, FR-011
- Taille : M

## Besoin
Échanger des notes avec le téléphone par fichier, notes protégées et images comprises, sans jamais
déchiffrer quoi que ce soit (cahier § 1.4).

## Critères d'acceptation
- [x] `sous_arbre(&Item, &[Item])` comme `Exporter.subtree` : l'élément (parentId → null) et ses
      descendants ; si sa protection vient d'un dossier parent, ce porteur est inclus (parentId
      null) et l'élément lui est rattaché.
- [x] `exporter(items) -> String` : `Note36Document` indenté (comme `prettyPrint` de kotlinx,
      4 espaces), `exportedAt` = maintenant, `images` = contenus `.img` **chiffrés** des `imageIds`
      ; une image dont le fichier manque est simplement absente (pas d'échec).
- [x] `analyser_36note(contenu, parent_cible) -> Result<Vec<Item>>` : renumérote tous les ids,
      remappe `parentId` (sinon `parent_cible`), remappe `lockOwnerId` (porteur absent du fichier →
      l'élément lui-même), conserve les dates ; `installer_images(&doc)` repose les images sans
      écraser l'existant (FR-006).
- [x] Lecture refusée : fichier vide, > 16 Mio, ou octet nul dans les 4 premiers Kio (« ce n'est
      pas une note ») — tests.
- [x] `nom_de_fichier_sur(titre, extension)` comme `safeFileName` (lettres, chiffres, espace, `_`,
      `-` ; espaces → `_` ; 60 caractères ; « note » par défaut).
- [x] Test : `tests/vecteurs/android/document.json` importé → la note protégée se déchiffre avec le
      mot de passe des vecteurs après import, l'image est lisible.
- [x] Test : export Rust → import Rust → contenu équivalent (hors ids) ; l'export Rust est ajouté
      aux vecteurs `tests/vecteurs/rust/export.json` pour que FR-004 le relise côté Android.

## Notes techniques
- Référence : `data/exchange/Exporter.kt` (`toNote36`, `imagesPour`, `installerImages`, `subtree`,
  `parseNote36`, `readBytes`, `readText`, `safeFileName`).
- ⚠️ `.gitignore` ignore `*.36note` : les fichiers de test portent l'extension `.json`.
- La fusion avec les notes existantes est l'objet de FR-017.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-17 Dépile : livrée — module `note36-core::echange` : `sous_arbre`, `images_pour`,
  `exporter` / `document_36note` (4 espaces, tous champs, `exportedAt` = maintenant), `texte_importe`
  / `lire_fichier` (vide, > 16 Mio sans tout lire, octet nul dans les 4 premiers Kio),
  `lire_document`, `renumeroter` / `analyser_36note`, `installer_images` (bilan posées / déjà
  présentes / refusées, jamais d'écrasement), `nom_de_fichier_sur` (+ suffixe `_` des noms
  réservés de Windows). 11 tests : vecteur Android importé (coffre déchiffré, images lues),
  aller-retour Rust, réécriture du `.36note` d'Android **ligne pour ligne identique** (seul
  l'ordre des clés de `cellSpans` diffère, triées, D-017). Vecteur `tests/vecteurs/rust/export.json`
  (`examples/vecteurs.rs`) relu côté Android par `VecteursRustTest` (vert ; commit Android local
  b14fff3, ressource seule). Écarts assumés : lettres = `char::is_alphabetic` (au lieu de
  `\p{L}`) ; `installer_images` rend un bilan au lieu d'un nombre. Commit « FR-016 : Export et
  import .36note ».
- 2026-12-17 Review : ACCEPTÉE — portage fidèle d'`Exporter.kt` (sous-arbre avec porteur,
  `imagesPour`, mise en page 4 espaces, lecture bornée sans tout charger, octet nul, renumérotation
  et `lockOwnerId` comme `parseNote36`, `safeFileName`) ; rien n'est déchiffré ; `installer_images`
  passe par `reposer_chiffre` (jamais d'écrasement). Vecteur `export.json` identique dans le dépôt
  Android (b14fff3) et relu par `VecteursRustTest` (suite verte). Écarts acceptés par la coordination (
  `is_alphabetic`, bilan d'`installer_images`). Clippy et 665 tests du workspace verts.
  Mineur, comme Android : un identifiant en double dans le fichier donne deux éléments au même
  nouvel identifiant.
