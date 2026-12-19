# FR-079 — Mode fichier : format du dossier et chiffrement par phrase de synchronisation
- Priorité : P2
- Jalon : M4 · Crates : note36-sync · Dépend de : FR-003, FR-072
- Taille : M

## Besoin
Un dossier (OneDrive, Dropbox, clé USB) avec un fichier par élément, **tout chiffré par une phrase
de synchronisation** (cahier § 3, DÉCIDÉ).

## Critères d'acceptation
- [x] `36note-sync.json` en clair : `{format: 1, sel, iterations: 210000, check, creeLe}`, `check` =
      chiffré de `36note-sync-check-v1` (mêmes primitives que FR-003).
- [x] `elements/<id>.36e` = chiffré du JSON de l'`Item` ; `images/<id>.36i` = chiffré du contenu
      `.img` (déjà chiffré) ; `suppressions/<appareil>.36e` ; `appareils/<appareil>.36e` (nom de
      l'appareil, dernière synchro, empreintes connues).
- [x] Noms de fichiers = identifiants seulement : aucun titre ni texte en clair dans le dossier
      (test : recherche de chaque titre et texte des notes de test dans tous les octets du dossier
      → absent).
- [x] Écriture fichier par fichier, atomique (temporaire + renommage).
- [x] Mauvaise phrase → erreur `PhraseIncorrecte`, rien n'est écrit ; création d'un dossier :
      phrase demandée deux fois.
- [x] La phrase n'est jamais écrite en clair sur le disque (voir Question pour la mémoriser).

## Question au décisionnaire
Mémoriser la phrase de synchronisation (Gestionnaire d'identifiants Windows / DPAPI, par une crate
comme `keyring`) ou la redemander à chaque lancement ?

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-14 Dépile : livrée — module `note36-sync::mode_fichier` (`DossierSync`, `EnTete`,
  `AvisDeSuppression`, `RegistreAppareil`), 9 tests : en-tête et contrôle, création refusée sans
  rien écrire (phrase vide, saisies différentes, dossier déjà initialisé), mauvaise phrase sans
  aucun octet modifié, en-têtes refusés (format futur, itérations démesurées, JSON abîmé) et
  champ futur toléré, aller-retour des éléments (champs inconnus, note protégée), images,
  registres et avis, identifiants refusés (`../`, `/`, `\`, accents, espaces, > 100), fichier
  d'un autre dossier illisible, **aucun clair** (titres, textes, cellules, légende, clé d'image,
  nom d'appareil, phrase) ni dans les noms ni dans les octets du dossier. Dépendance ajoutée à
  la crate : `zeroize` (déjà dans l'espace de travail, D-013). Question : tranchée par D-011
  (phrase mémorisée dans le Gestionnaire d'identification par `keyring`) ; la mémorisation et
  son effacement depuis les paramètres sont laissés à FR-080/FR-085 (rien n'est mémorisé ici,
  la phrase n'est jamais écrite). Avis de suppression du PC (FR-074, pas encore fait) : seul le
  format du fichier est défini ici, l'intégration revient à FR-080. Commit « FR-079 : Mode
  fichier : format du dossier et chiffrement par phrase de synchronisation ».
- 2026-12-14 Review : ACCEPTÉE — rejoué sur 0f21dbd (clippy -D warnings et cargo test --workspace verts). En-tête en clair conforme (format, sel 16 octets, 210 000 itérations bornées à la lecture, contrôle `36note-sync-check-v1`), un fichier chiffré par élément, noms = identifiants filtrés, écriture atomique, mauvaise phrase sans aucune écriture, phrase jamais écrite, test d'absence de tout clair dans les octets du dossier. Défauts mineurs à reprendre avec FR-080 : (1) AES-GCM sans données associées et `lire_element(id)` ne vérifie pas que l'élément lu porte bien `id` : un fichier recopié sous un autre nom (ou une ancienne version remise en place) par le service de stockage passerait pour l'élément demandé — vérifier `item.id == id` (et de même pour les registres) ; (2) les temporaires `<id>-<uuid>.tmp` d'une écriture interrompue restent dans le dossier partagé (chiffrés, donc sans fuite) : les nettoyer à l'ouverture.
