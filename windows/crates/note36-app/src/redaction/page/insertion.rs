//! Images de la page (FR-063, FR-064) et des notes rapides (FR-136) : d'où elles viennent et
//! comment elles sont écrites. [`InsertionImages`] fait tout le travail pour une zone de
//! rédaction ; son propriétaire (l'éditeur de page, ou un onglet de note rapide :
//! `onglets::images_rapides`) l'appelle à chaque image et fait exécuter ses écritures.
//!
//! - **Sources** (bouton Image du ruban → sélecteur de fichiers ; Ctrl+V ou « Coller » quand le
//!   presse-papiers porte une image ou des fichiers et pas de texte ; fichiers déposés sur la
//!   page) : lecture et préparation (`image_page::preparer`) sur un fil à part, jamais sur le
//!   fil d'interface. Les images prêtes attendent dans une file.
//! - **Écriture** : comme le texte (FR-058), l'éditeur ne touche pas au disque lui-même.
//!   [`EditeurPage::a_poser_image`] rend une [`DemandeImage`] que le propriétaire fait exécuter
//!   sur le fil d'écriture ([`DemandeImage::executer`] : chiffrement sous une clé neuve, ou
//!   rotation sous le même identifiant et la même clé) et dont il rend l'issue à
//!   [`EditeurPage::image_faite`]. Le bloc IMAGE n'est posé qu'une fois le fichier écrit : une
//!   page enregistrée ne désigne jamais une image absente. Dans une note protégée, la clé de
//!   l'image n'existe que dans le bloc, donc dans le contenu chiffré.
//! - « Copier l'image » : lecture, déchiffrement et décodage sur un fil à part (FR-117) ; le
//!   fil d'interface ne fait que poser les pixels dans le presse-papiers.
//! - Rotation (FR-117) : elle part de la référence actuelle du bloc (rien n'est tourné si le
//!   bloc a disparu) ; une fois le fichier réécrit, chaque référence à l'image, dans la page et
//!   dans l'historique, suit le fichier (`Edition::suivre_fichier_image`), sans étape
//!   d'annulation.
//! - Un échec s'affiche quelques secondes dans un bandeau.
//! - « Coller » d'un menu de la zone (FR-137) : `Redaction::demander_collage_image`, pris ici à
//!   l'image suivante.

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use egui::{Event, Key, Rect, Ui};
use note36_core::modele::{ImageRef, TableData};

use super::EditeurPage;
use crate::redaction::Redaction;
use crate::redaction::image_page::{self, ImagePreparee, RefusImage};
use crate::redaction::image_vue::ActionImage;

/// Heure en millisecondes (étapes d'annulation).
fn maintenant_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Durée du bandeau d'une image refusée.
pub const DUREE_AVIS_IMAGE: Duration = Duration::from_secs(6);

/// Où poser une image une fois son fichier écrit.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Destination {
    /// Après le bloc du curseur (insertion ordinaire).
    #[default]
    Curseur,
    /// À la place de l'image `id` (« Remplacer l'image… », FR-146) : le bloc garde sa place,
    /// son alignement et sa légende ; l'ancien fichier reste sur le disque (Ctrl+Z le rend).
    Remplacer(String),
    /// À la fin de la cellule (`l`, `c`) du tableau `bloc` (FR-141).
    Cellule { bloc: String, l: usize, c: usize },
}

impl Destination {
    fn de(cellule: Option<(String, usize, usize)>) -> Self {
        cellule.map_or(Destination::Curseur, |(bloc, l, c)| Destination::Cellule {
            bloc,
            l,
            c,
        })
    }
}

/// Écriture d'image à faire sur le fil d'écriture.
#[derive(Clone, Debug, PartialEq)]
pub enum TravailImage {
    /// Nouvelle image : chiffrée sous une clé et un identifiant neufs.
    Poser(ImagePreparee, Destination),
    /// Rotation : fichier réécrit sous le même identifiant et la même clé.
    Pivoter { reference: ImageRef, quarts: i32 },
    /// Copie d'une image de cellules copiées puis collées (D-064) : un nouveau fichier, sous une
    /// clé et un identifiant neufs.
    Dupliquer(ImageRef),
}

/// Collage de cellules copiées dans 36Note avec leurs images (D-064) : il attend les copies de
/// leurs fichiers, puis se fait d'un coup (une étape d'annulation), comme sur Android.
#[derive(Clone, Debug, PartialEq)]
struct CollageCellules {
    bloc: String,
    l: usize,
    c: usize,
    source: TableData,
    /// Identifiants d'origine dont la copie est attendue.
    attendues: Vec<String>,
    /// Copies faites : identifiant d'origine → copie.
    copies: Vec<(String, ImageRef)>,
}

impl CollageCellules {
    /// La source avec ses copies à la place des originaux ; une image non copiée (fichier
    /// illisible) est laissée de côté, comme `mapNotNull` d'Android.
    fn source_copiee(&self) -> TableData {
        let mut source = self.source.clone();
        for liste in source.cell_images.values_mut() {
            *liste = liste
                .iter()
                .filter_map(|i| {
                    self.copies
                        .iter()
                        .find(|(origine, _)| *origine == i.id)
                        .map(|(_, copie)| copie.clone())
                })
                .collect();
        }
        source.cell_images.retain(|_, liste| !liste.is_empty());
        source
    }
}

/// Une écriture d'image demandée par [`EditeurPage::a_poser_image`].
#[derive(Clone, Debug, PartialEq)]
pub struct DemandeImage {
    /// Page qui l'a demandée.
    pub page: String,
    pub travail: TravailImage,
}

#[allow(dead_code)]
impl DemandeImage {
    /// Fait l'écriture (sur le fil d'écriture) dans le dossier des données `dossier`.
    pub fn executer(&self, dossier: &Path) -> Result<ImageRef, RefusImage> {
        match &self.travail {
            TravailImage::Poser(image, _) => image_page::enregistrer(dossier, image),
            TravailImage::Pivoter { reference, quarts } => {
                image_page::reecrire_pivotee(dossier, reference, *quarts)
            }
            TravailImage::Dupliquer(reference) => image_page::dupliquer(dossier, reference),
        }
    }
}

/// Message d'un fil de préparation.
enum Message {
    Prete(ImagePreparee, Destination),
    /// Pixels de « Copier l'image », lus, déchiffrés et décodés hors du fil d'interface
    /// (FR-117) ; mis dans le presse-papiers par le fil d'interface.
    Copie(egui::ColorImage),
    Refus(RefusImage),
    Fin,
}

/// Envoie `Fin` quand le fil se termine, même s'il panique.
struct Fin(Sender<Message>, egui::Context);

impl Drop for Fin {
    fn drop(&mut self) {
        let _ = self.0.send(Message::Fin);
        self.1.request_repaint();
    }
}

/// Reconnaît Ctrl+V au relâchement de V, le seul évènement que donne egui quand le presse-papiers
/// ne porte pas de texte (il garde l'appui pour lui).
#[derive(Default)]
struct CtrlV {
    /// Ctrl (seul) tenu à la dernière image.
    ctrl: bool,
    /// Instant où Ctrl a été levé.
    leve: Option<f64>,
    /// V enfoncé comme une lettre : son relâchement n'est pas un collage.
    v_tapee: bool,
}

/// Ctrl levé avant V compte encore ce temps-là, en secondes.
const CTRL_LEVE: f64 = 0.5;

impl CtrlV {
    /// Un Ctrl+V s'est-il terminé dans cette image ? Ctrl est souvent levé juste avant V. Un V
    /// relâché dont ni l'appui ni Ctrl n'ont été vus (Win+V, touche enfoncée ailleurs) ne colle
    /// rien.
    fn relache(&mut self, i: &egui::InputState) -> bool {
        let m = i.modifiers;
        if m.command && !m.shift && !m.alt {
            (self.ctrl, self.leve) = (true, None);
        } else if m.command {
            // Ctrl+Maj+V et AltGr+V sont autre chose.
            (self.ctrl, self.leve) = (false, None);
        } else if std::mem::take(&mut self.ctrl) {
            self.leve = Some(i.time);
        }
        let mut colle = false;
        for e in &i.events {
            let Event::Key {
                key: Key::V,
                pressed,
                modifiers,
                ..
            } = e
            else {
                continue;
            };
            if *pressed {
                self.v_tapee = true;
                continue;
            }
            let ctrl_juste_leve =
                !self.v_tapee && !modifiers.command && self.leve.is_some_and(|t| i.time - t <= CTRL_LEVE);
            colle |= !modifiers.shift && (modifiers.command || ctrl_juste_leve);
            self.v_tapee = false;
        }
        colle
    }
}

/// Images d'une zone de rédaction en préparation, prêtes ou en cours d'écriture.
pub struct InsertionImages {
    envoi: Sender<Message>,
    reception: Receiver<Message>,
    /// Fils de préparation en cours.
    en_preparation: usize,
    file: VecDeque<TravailImage>,
    en_vol: Option<TravailImage>,
    avis: Option<(String, Instant)>,
    /// Un refus vient d'être signalé ([`InsertionImages::prendre_refus`]).
    refus: bool,
    /// Image décodée à mettre dans le presse-papiers à la prochaine image egui.
    a_copier: Option<egui::ColorImage>,
    /// Collage de cellules qui attend les copies de ses images (D-064).
    collage: Option<CollageCellules>,
    ctrl_v: CtrlV,
    /// Travaux lancés par [`EditeurPage::lancer`] (essais : prouve qu'un geste passe par un
    /// fil à part).
    #[cfg(test)]
    pub lances: usize,
}

impl Default for InsertionImages {
    fn default() -> Self {
        let (envoi, reception) = mpsc::channel();
        InsertionImages {
            envoi,
            reception,
            en_preparation: 0,
            file: VecDeque::new(),
            en_vol: None,
            avis: None,
            refus: false,
            a_copier: None,
            collage: None,
            ctrl_v: CtrlV::default(),
            #[cfg(test)]
            lances: 0,
        }
    }
}

/// Fichier choisi pour « Remplacer l'image… » (FR-146).
#[cfg(not(test))]
fn choisir_un_fichier() -> Vec<PathBuf> {
    crate::dialogues::boite()
        .set_title("Remplacer l’image")
        .add_filter("Images", &["jpg", "jpeg", "png", "gif", "webp", "bmp"])
        .add_filter("Tous les fichiers", &["*"])
        .pick_file()
        .into_iter()
        .collect()
}

#[cfg(test)]
fn choisir_un_fichier() -> Vec<PathBuf> {
    FAUX_FICHIERS.with(|f| f.borrow_mut().drain(..).take(1).collect())
}

/// Fichiers d'images choisis dans le sélecteur.
#[cfg(not(test))]
fn choisir_fichiers() -> Vec<PathBuf> {
    crate::dialogues::boite()
        .set_title("Insérer des images")
        .add_filter("Images", &["jpg", "jpeg", "png", "gif", "webp", "bmp"])
        .add_filter("Tous les fichiers", &["*"])
        .pick_files()
        .unwrap_or_default()
}

/// Ce que porte le presse-papiers à défaut de texte.
#[derive(Clone, Debug)]
pub enum PressePapiers {
    /// Une image (capture d'écran…), en PNG.
    Image(Result<Vec<u8>, RefusImage>),
    /// Des fichiers copiés dans l'Explorateur.
    Fichiers(Vec<PathBuf>),
}

#[cfg(not(test))]
fn contenu_du_presse_papiers() -> Option<PressePapiers> {
    let mut presse = arboard::Clipboard::new().ok()?;
    if presse.get_text().is_ok_and(|t| !t.is_empty()) {
        return None;
    }
    if let Ok(image) = presse.get_image() {
        return Some(PressePapiers::Image(image_page::png_de_rgba(
            image.width,
            image.height,
            &image.bytes,
        )));
    }
    presse
        .get()
        .file_list()
        .ok()
        .filter(|l| !l.is_empty())
        .map(PressePapiers::Fichiers)
}

/// Titre de la boîte « Enregistrer l'image sous… » ; pour une note protégée, il dit que le
/// fichier sera en clair (revue de FR-137).
fn titre_enregistrement(protegee: bool) -> &'static str {
    if protegee {
        "Enregistrer l’image sous (note protégée\u{a0}: fichier en clair, lisible sans mot de passe)"
    } else {
        "Enregistrer l’image sous"
    }
}

/// Chemin choisi pour « Enregistrer l'image sous… ».
#[cfg(not(test))]
fn choisir_destination(extension: &'static str, protegee: bool) -> Option<PathBuf> {
    crate::dialogues::boite()
        .set_title(titre_enregistrement(protegee))
        .set_file_name(format!("image.{extension}"))
        .add_filter("Image", &[extension])
        .save_file()
}

#[cfg(test)]
thread_local! {
    /// Sélecteur, presse-papiers et destination simulés des tests.
    pub static FAUX_FICHIERS: std::cell::RefCell<Vec<PathBuf>> = const { std::cell::RefCell::new(Vec::new()) };
    pub static FAUX_PRESSE_IMAGE: std::cell::RefCell<Option<PressePapiers>> =
        const { std::cell::RefCell::new(None) };
    pub static FAUSSE_DESTINATION: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
    /// Titre qu'aurait eu la boîte « Enregistrer l'image sous » (revue de FR-137).
    pub static DERNIER_TITRE: std::cell::RefCell<Option<&'static str>> = const { std::cell::RefCell::new(None) };
}

/// Simule le presse-papiers du prochain collage d'image (essais, jamais le vrai).
#[cfg(test)]
pub fn simuler_presse_papiers(contenu: Option<PressePapiers>) {
    FAUX_PRESSE_IMAGE.with(|f| *f.borrow_mut() = contenu);
}

/// Simule les fichiers du prochain sélecteur (essais, jamais une vraie boîte de dialogue).
#[cfg(test)]
pub fn simuler_fichiers_choisis(fichiers: Vec<PathBuf>) {
    FAUX_FICHIERS.with(|f| *f.borrow_mut() = fichiers);
}

#[cfg(test)]
fn choisir_fichiers() -> Vec<PathBuf> {
    FAUX_FICHIERS.with(|f| std::mem::take(&mut *f.borrow_mut()))
}

#[cfg(test)]
fn contenu_du_presse_papiers() -> Option<PressePapiers> {
    FAUX_PRESSE_IMAGE.with(|f| f.borrow_mut().take())
}

#[cfg(test)]
fn choisir_destination(_extension: &'static str, protegee: bool) -> Option<PathBuf> {
    DERNIER_TITRE.with(|t| *t.borrow_mut() = Some(titre_enregistrement(protegee)));
    FAUSSE_DESTINATION.with(|f| f.borrow_mut().take())
}

/// Extension d'un type d'image.
fn extension(mime: &str) -> &'static str {
    match mime {
        "image/png" => "png",
        "image/gif" => "gif",
        "image/webp" => "webp",
        _ => "jpg",
    }
}

/// Prépare chaque fichier ; les fichiers qui ne sont pas des images sont signalés.
fn preparer_fichiers(chemins: &[PathBuf], envoi: &Sender<Message>, destination: &Destination) {
    for chemin in chemins {
        let message = match image_page::preparer_fichier(chemin) {
            Ok(image) => Message::Prete(image, destination.clone()),
            Err(refus) => Message::Refus(refus),
        };
        let _ = envoi.send(message);
    }
}

impl InsertionImages {
    /// Lance `travail` hors du fil d'interface (sur place dans les tests) ; il envoie ses
    /// images puis `Fin`.
    fn lancer(&mut self, ctx: &egui::Context, travail: impl FnOnce(&Sender<Message>) + Send + 'static) {
        self.en_preparation += 1;
        #[cfg(test)]
        {
            self.lances += 1;
        }
        let envoi = self.envoi.clone();
        let fin = Fin(envoi.clone(), ctx.clone());
        let corps = move || {
            let _fin = fin;
            travail(&envoi);
        };
        #[cfg(not(test))]
        {
            let lance = std::thread::Builder::new()
                .name("36note-image".into())
                .spawn(corps);
            if lance.is_err() {
                self.en_preparation -= 1;
                self.signaler(&RefusImage::Fichier("fil de préparation impossible".into()));
            }
        }
        #[cfg(test)]
        corps();
    }

    /// Bouton Image du ruban : sélecteur de fichiers (plusieurs à la fois).
    pub fn choisir(&mut self, ctx: &egui::Context) {
        self.lancer(ctx, |envoi| {
            preparer_fichiers(&choisir_fichiers(), envoi, &Destination::Curseur);
        });
    }

    /// Ctrl+V ou « Coller » : une image ou des fichiers du presse-papiers, s'il n'y a pas de
    /// texte (le texte, lui, est collé par la zone d'écriture).
    pub fn coller(&mut self, ctx: &egui::Context) {
        self.coller_vers(ctx, Destination::Curseur);
    }

    /// [`InsertionImages::coller`] vers `destination` (une cellule de tableau, FR-141).
    pub fn coller_vers(&mut self, ctx: &egui::Context, destination: Destination) {
        self.lancer(ctx, move |envoi| match contenu_du_presse_papiers() {
            Some(PressePapiers::Image(png)) => {
                let message = match png.and_then(|png| image_page::preparer(&png)) {
                    Ok(image) => Message::Prete(image, destination),
                    Err(refus) => Message::Refus(refus),
                };
                let _ = envoi.send(message);
            }
            Some(PressePapiers::Fichiers(fichiers)) => {
                preparer_fichiers(&fichiers, envoi, &destination);
            }
            None => {}
        });
    }

    /// Fichiers déposés sur la zone.
    pub fn deposer(&mut self, ctx: &egui::Context, chemins: Vec<PathBuf>) {
        self.deposer_vers(ctx, chemins, Destination::Curseur);
    }

    /// [`InsertionImages::deposer`] vers `destination` (une cellule de tableau, FR-141).
    fn deposer_vers(&mut self, ctx: &egui::Context, chemins: Vec<PathBuf>, destination: Destination) {
        if !chemins.is_empty() {
            self.lancer(ctx, move |envoi| {
                preparer_fichiers(&chemins, envoi, &destination);
            });
        }
    }

    /// Sources d'images de l'image egui en cours : Ctrl+V relâché quand `redaction` a le focus,
    /// « Coller » demandé par un menu de la zone, fichiers déposés sur `cadre`. Rend vrai si des
    /// fichiers sont survolés (la zone l'indique).
    pub fn sources(&mut self, ui: &Ui, cadre: Rect, redaction: &mut Redaction) -> bool {
        let (coller, deposes, survoles, sous) = ui.input(|i| {
            let coller = self.ctrl_v.relache(i);
            let dedans = i.pointer.hover_pos().is_none_or(|p| cadre.contains(p));
            let deposes: Vec<PathBuf> = if dedans {
                i.raw
                    .dropped_files
                    .iter()
                    .filter_map(|f| f.path.clone())
                    .collect()
            } else {
                Vec::new()
            };
            (
                coller,
                deposes,
                !i.raw.hovered_files.is_empty(),
                i.pointer.hover_pos(),
            )
        });
        let demande = redaction.prendre_collage_image();
        // Une cellule en saisie, une image de cellule ou des cellules choisies : l'image va
        // dans la cellule (FR-141).
        if (coller && (redaction.a_le_focus() || redaction.cellule_a_le_focus())) || demande {
            let destination = Destination::de(redaction.destination_image());
            self.coller_vers(ui.ctx(), destination);
        }
        if !deposes.is_empty() {
            let destination = Destination::de(sous.and_then(|p| redaction.cellule_a_l_ecran(p)));
            self.deposer_vers(ui.ctx(), deposes, destination);
        }
        survoles
    }

    /// Gestes de la zone sur une image (menus, Ctrl+C) qui demandent le disque. Sans fil
    /// d'écriture pour les images (`ecritures` faux), la rotation est refusée.
    pub fn gestes(
        &mut self,
        ctx: &egui::Context,
        dossier: &Path,
        redaction: &mut Redaction,
        ecritures: bool,
    ) {
        // La zone sait désormais qu'un propriétaire traite ses gestes (copie hors du fil
        // d'interface, FR-117).
        redaction.brancher_gestes_d_images();
        let protegee = redaction.note_protegee();
        match redaction.prendre_action_image() {
            Some(ActionImage::Copier(reference)) => {
                // Lecture, déchiffrement et décodage sur un fil à part : une grande image ne
                // fige pas l'interface (FR-117).
                let dossier = dossier.to_path_buf();
                self.lancer(ctx, move |envoi| {
                    let pixels = catch_unwind(AssertUnwindSafe(|| {
                        crate::images::lire_et_decoder(&dossier, &reference, crate::redaction::COTE_COPIE)
                    }));
                    let message = match pixels {
                        Ok(Ok(pixels)) => Message::Copie(pixels),
                        _ => Message::Refus(RefusImage::Illisible),
                    };
                    let _ = envoi.send(message);
                });
            }
            Some(ActionImage::Enregistrer(reference)) => {
                let dossier = dossier.to_path_buf();
                self.lancer(ctx, move |envoi| {
                    let Some(chemin) = choisir_destination(extension(&reference.mime), protegee) else {
                        return;
                    };
                    let issue = note36_core::images::lire(&dossier, &reference)
                        .map_err(|e| RefusImage::Stockage(e.to_string()))
                        .and_then(|octets| {
                            std::fs::write(&chemin, octets)
                                .map_err(|e| RefusImage::Fichier(e.kind().to_string()))
                        });
                    if let Err(refus) = issue {
                        let _ = envoi.send(Message::Refus(refus));
                    }
                });
            }
            // Sans fil d'écriture pour les images (insertion non branchée), la rotation
            // resterait en file pour toujours et la page « non écrite » (revue de FR-064).
            Some(ActionImage::Pivoter(..)) if !ecritures => {
                self.signaler(&RefusImage::Indisponible);
            }
            Some(ActionImage::Pivoter(reference, quarts)) => {
                self.file.push_back(TravailImage::Pivoter { reference, quarts });
            }
            // Cellules copiées avec leurs images (D-064) : sans fil d'écriture, le texte et les
            // mises en forme seulement (aucune image ne doit citer le fichier d'une autre).
            Some(ActionImage::CollerCellules {
                bloc,
                l,
                c,
                mut source,
            }) if !ecritures || source.cell_images.is_empty() => {
                source.cell_images.clear();
                if redaction.coller_cellules_copiees(&bloc, l, c, &source) {
                    redaction.edition.enregistrer(maintenant_ms(), false);
                }
            }
            Some(ActionImage::CollerCellules { bloc, l, c, source }) => {
                let originaux: Vec<ImageRef> = source.images_des_cellules().into_iter().cloned().collect();
                // Un collage plus récent remplace celui qui attendait encore (ses copies déjà
                // faites restent orphelines, le ménage des images les retire).
                self.file.retain(|t| !matches!(t, TravailImage::Dupliquer(_)));
                self.collage = Some(CollageCellules {
                    bloc,
                    l,
                    c,
                    source,
                    attendues: originaux.iter().map(|i| i.id.clone()).collect(),
                    copies: Vec::new(),
                });
                self.file
                    .extend(originaux.into_iter().map(TravailImage::Dupliquer));
            }
            Some(ActionImage::Remplacer(..)) if !ecritures => {
                self.signaler(&RefusImage::Indisponible);
            }
            // « Remplacer l'image… » (FR-146) : un fichier choisi, préparé hors du fil
            // d'interface, prend la place de l'image une fois écrit.
            Some(ActionImage::Remplacer(reference)) => {
                let destination = Destination::Remplacer(reference.id);
                self.lancer(ctx, move |envoi| {
                    preparer_fichiers(&choisir_un_fichier(), envoi, &destination);
                });
            }
            None => {}
        }
        self.relever();
        if let Some(pixels) = self.a_copier.take() {
            ctx.copy_image(pixels);
        }
    }

    /// Relève ce que les fils de préparation ont rendu.
    fn relever(&mut self) {
        while let Ok(message) = self.reception.try_recv() {
            match message {
                Message::Prete(image, destination) => {
                    self.file.push_back(TravailImage::Poser(image, destination));
                }
                Message::Refus(refus) => self.signaler(&refus),
                Message::Copie(pixels) => self.a_copier = Some(pixels),
                Message::Fin => self.en_preparation = self.en_preparation.saturating_sub(1),
            }
        }
    }

    fn signaler(&mut self, refus: &RefusImage) {
        self.avis = Some((refus.message(), Instant::now()));
        self.refus = true;
    }

    /// Une image a-t-elle été refusée (préparation ou écriture) depuis le dernier appel ?
    pub fn prendre_refus(&mut self) -> bool {
        std::mem::take(&mut self.refus)
    }

    /// Message d'image à montrer (bandeau), s'il est récent.
    pub fn avis(&self) -> Option<&str> {
        self.avis
            .as_ref()
            .filter(|(_, t)| t.elapsed() < DUREE_AVIS_IMAGE)
            .map(|(m, _)| m.as_str())
    }

    /// Des images sont-elles en préparation ou à écrire ?
    pub fn en_attente(&self) -> bool {
        self.en_preparation > 0 || !self.file.is_empty() || self.en_vol.is_some() || self.collage.is_some()
    }

    /// Écriture d'image à faire pour la note ou la page `id`, une à la fois ; elle est « en
    /// vol » jusqu'à [`InsertionImages::faite`].
    pub fn a_poser(&mut self, id: &str, redaction: &Redaction) -> Option<DemandeImage> {
        self.relever();
        if self.en_vol.is_some() {
            return None;
        }
        let travail = loop {
            match self.file.pop_front()? {
                // FR-117 : la rotation part de la référence **actuelle** (une rotation
                // précédente l'a déjà mise à jour) ; bloc supprimé entre-temps → rien n'est
                // tourné, aucun fichier tourné sans sa référence.
                TravailImage::Pivoter { reference, quarts } => {
                    let actuelle = redaction
                        .edition
                        .ligne_de_l_image(&reference.id)
                        .and_then(|n| redaction.image_de(n).cloned())
                        .or_else(|| {
                            // Image d'une cellule de tableau (FR-141).
                            redaction
                                .edition
                                .image_de_cellule(&reference.id)
                                .map(|(.., i)| i.clone())
                        });
                    if let Some(reference) = actuelle {
                        break TravailImage::Pivoter { reference, quarts };
                    }
                }
                travail => break travail,
            }
        };
        self.en_vol = Some(travail.clone());
        Some(DemandeImage {
            page: id.to_owned(),
            travail,
        })
    }

    /// Issue d'une écriture demandée par [`InsertionImages::a_poser`] : la nouvelle image est
    /// posée après le bloc du curseur, à sa taille d'origine (une étape d'annulation, FR-138), la
    /// rotation met la référence à jour ; un échec s'affiche.
    pub fn faite(&mut self, redaction: &mut Redaction, issue: Result<ImageRef, RefusImage>) {
        let Some(travail) = self.en_vol.take() else {
            return;
        };
        let ms = maintenant_ms();
        match (travail, issue) {
            // Copie d'une image de cellules collées (D-064) : le collage se fait quand la
            // dernière est là ; une copie ratée laisse l'image de côté et se signale.
            (TravailImage::Dupliquer(origine), issue) => {
                if let Err(refus) = &issue {
                    self.signaler(refus);
                }
                let fini = self.collage.as_mut().is_some_and(|collage| {
                    if let Some(i) = collage.attendues.iter().position(|id| *id == origine.id) {
                        collage.attendues.remove(i);
                        if let Ok(copie) = issue {
                            collage.copies.push((origine.id, copie));
                        }
                    }
                    collage.attendues.is_empty()
                });
                if fini && let Some(collage) = self.collage.take() {
                    let source = collage.source_copiee();
                    if redaction.coller_cellules_copiees(&collage.bloc, collage.l, collage.c, &source) {
                        redaction.edition.enregistrer(ms, false);
                    }
                }
            }
            // FR-138 : une image insérée sur le PC arrive à sa taille d'origine.
            (TravailImage::Poser(_, Destination::Curseur), Ok(reference)) => {
                redaction.poser_image_neuve(reference);
                redaction.edition.enregistrer(ms, false);
            }
            // Dans une cellule de tableau (FR-141) ; tableau disparu entre-temps : rien.
            (TravailImage::Poser(_, Destination::Cellule { bloc, l, c }), Ok(reference)) => {
                if redaction.poser_image_cellule(&bloc, l, c, reference) {
                    redaction.edition.enregistrer(ms, false);
                }
            }
            // Image disparue entre-temps : rien n'est remplacé (le fichier neuf est orphelin).
            (TravailImage::Poser(_, Destination::Remplacer(id)), Ok(reference)) => {
                if redaction.remplacer_image(&id, reference) {
                    redaction.edition.enregistrer(ms, false);
                }
            }
            // Le fichier est tourné : chaque référence à l'image le suit, dans la page et dans
            // l'historique, sans étape d'annulation (FR-117) ; un bloc supprimé pendant la
            // rotation revient à jour si on annule sa suppression.
            (TravailImage::Pivoter { .. }, Ok(reference)) => {
                redaction.edition.suivre_fichier_image(&reference);
            }
            (_, Err(refus)) => self.signaler(&refus),
        }
    }

    /// Fait sur place les écritures en attente (propriétaire sans fil d'écriture, essais) ;
    /// vrai s'il n'en reste aucune.
    pub fn poser_sur_place(&mut self, id: &str, redaction: &mut Redaction, dossier: &Path) -> bool {
        while let Some(demande) = self.a_poser(id, redaction) {
            let issue = demande.executer(dossier);
            self.faite(redaction, issue);
        }
        !self.en_attente()
    }
}

// Branché avec l'éditeur de page par la vue complète (FR-055).
#[allow(dead_code)]
impl EditeurPage {
    /// Bouton Image du ruban : sélecteur de fichiers (plusieurs à la fois).
    pub(super) fn choisir_images(&mut self, ctx: &egui::Context) {
        self.images.choisir(ctx);
    }

    /// Ctrl+V ou « Coller » : une image ou des fichiers du presse-papiers, s'il n'y a pas de
    /// texte (le texte, lui, est collé par la zone d'écriture).
    pub(super) fn coller_image(&mut self, ctx: &egui::Context) {
        self.images.coller(ctx);
    }

    /// Fichiers déposés sur la page.
    pub(super) fn deposer(&mut self, ctx: &egui::Context, chemins: Vec<PathBuf>) {
        self.images.deposer(ctx, chemins);
    }

    /// Sources d'images de l'image egui en cours (avant la zone d'écriture) : Ctrl+V relâché
    /// quand la zone a le focus, fichiers déposés sur `page`. Rend vrai si des fichiers sont
    /// survolés (la page l'indique).
    pub(super) fn sources_d_images(&mut self, ui: &Ui, page: egui::Rect) -> bool {
        if !self.images_possibles {
            // « Coller » d'un menu : rien à coller ici, la demande ne traîne pas.
            self.redaction.prendre_collage_image();
            return false;
        }
        self.images.sources(ui, page, &mut self.redaction)
    }

    /// Gestes de la zone sur une image (menu contextuel) qui demandent le disque.
    pub(super) fn gestes_d_images(&mut self, ctx: &egui::Context, dossier: &Path) {
        self.images
            .gestes(ctx, dossier, &mut self.redaction, self.images_possibles);
    }

    /// Message d'image à montrer (bandeau), s'il est récent.
    pub(super) fn avis_image(&self) -> Option<&str> {
        self.images.avis()
    }

    /// Des images sont-elles en préparation ou à écrire ?
    pub fn images_en_attente(&self) -> bool {
        self.images.en_attente()
    }

    /// Écriture d'image à faire, une à la fois ; elle est « en vol » jusqu'à
    /// [`EditeurPage::image_faite`].
    pub fn a_poser_image(&mut self) -> Option<DemandeImage> {
        self.images.a_poser(&self.id, &self.redaction)
    }

    /// Issue d'une écriture demandée par [`EditeurPage::a_poser_image`] (voir
    /// [`InsertionImages::faite`]).
    pub fn image_faite(&mut self, issue: Result<ImageRef, RefusImage>) {
        self.images.faite(&mut self.redaction, issue);
    }

    /// Fait sur place les écritures d'images en attente (propriétaire sans fil d'écriture,
    /// essais) ; vrai s'il n'en reste aucune.
    pub fn poser_images_sur_place(&mut self, dossier: &Path) -> bool {
        self.images
            .poser_sur_place(&self.id, &mut self.redaction, dossier)
    }
}

#[cfg(test)]
mod tests_revue {
    use super::*;

    /// Revue de FR-137 : la boîte « Enregistrer l'image sous » d'une note protégée dit que le
    /// fichier sera en clair (rien n'est écrit ici : aucune destination choisie).
    #[test]
    fn la_boite_d_une_note_protegee_previent() {
        let ctx = egui::Context::default();
        for protegee in [false, true] {
            let mut r = Redaction::new(note36_core::lignes::Document::depuis_blocs(Vec::new()));
            r.signaler_note_protegee(protegee);
            r.action_image = Some(ActionImage::Enregistrer(note36_core::modele::ImageRef::nouvelle(
                "img-inventee",
                "",
            )));
            DERNIER_TITRE.with(|t| *t.borrow_mut() = None);
            InsertionImages::default().gestes(&ctx, Path::new("."), &mut r, true);
            let titre = DERNIER_TITRE
                .with(|t| t.borrow_mut().take())
                .unwrap_or_else(|| panic!("boîte ouverte"));
            assert_eq!(titre.contains("en clair"), protegee, "{titre}");
        }
    }
}
