//! Sources de synchronisation (FR-085) : le dossier partagé et le téléphone (câble USB, Wi-Fi),
//! leur état, la dernière synchronisation, l'ajout, le retrait et « Synchroniser ».
//!
//! Les secrets (jeton du pont, phrase du dossier) vont au Gestionnaire d'identification de
//! Windows (D-011), jamais dans un fichier ; dans la version portable, en mémoire pour la séance
//! (D-057). Une source dont le secret manque (version portable relancée, entrée effacée du
//! Gestionnaire) reste déclarée : sa carte demande le code ou la phrase (`ressaisir`), sous le
//! même identifiant, registre et bases gardés. `adb forward` ne part que d'un clic sur son bouton.
//! Tout ce qui attend (réseau, dérivation de la phrase, `adb`) tourne sur un fil.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use egui::{Align2, Color32, Frame, RichText, ScrollArea, Stroke, Vec2};
use zeroize::Zeroizing;

use note36_core::dates::DateLocale;
use note36_core::magasin::{Magasin, maintenant_ms};
use note36_core::trousseau::Trousseau;
use note36_sync::mode_fichier::{DossierSync, FICHIER_EN_TETE};
use note36_sync::pont::{self, AdressePont, ClientPont, ErreurPont, PORT_PAR_DEFAUT};
use note36_sync::registre::{self, Source, TYPE_DOSSIER, TYPE_TELEPHONE};
use note36_sync::secrets::{self, Secrets};
use note36_sync::synchro_dossier::{CacheDossier, ouvrir_si_branche};

use super::execution::{Connexion, Contexte};
use super::fond::{BilanFond, Fond, Resume};
use super::indicateur::{self, Indicateur};
use super::{EcranSynchro, date_courte};
use crate::theme::Theme;

/// Les secrets partagés avec les fils.
pub type SecretsPartages = Arc<dyn Secrets + Send + Sync>;

/// Adresse préremplie pour le câble USB (après `adb forward`).
pub fn adresse_cable() -> String {
    format!("127.0.0.1:{PORT_PAR_DEFAUT}")
}

/// Pastille d'une source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EtatSource {
    /// Pas encore vérifiée.
    Inconnu,
    Verification,
    /// Verte.
    Connectee,
    /// Grise : téléphone injoignable, dossier absent (clé USB, lecteur réseau).
    NonBranchee,
    /// Rouge, avec la raison.
    Erreur(String),
    /// Orange : jeton ou phrase inconnus de cette séance (version portable relancée, D-057) ou
    /// jeton refusé par le téléphone, avec ce qu'il faut saisir ([`a_saisir`]).
    SecretASaisir(String),
}

impl EtatSource {
    pub fn libelle(&self) -> String {
        match self {
            EtatSource::Inconnu => "Non vérifiée".into(),
            EtatSource::Verification => "Vérification…".into(),
            EtatSource::Connectee => "Connectée".into(),
            EtatSource::NonBranchee => "Non branchée".into(),
            EtatSource::Erreur(raison) | EtatSource::SecretASaisir(raison) => raison.clone(),
        }
    }

    fn couleur(&self, theme: &Theme) -> Color32 {
        match self {
            EtatSource::Connectee => theme.succes,
            EtatSource::Erreur(_) => theme.erreur,
            EtatSource::SecretASaisir(_) => theme.avertissement,
            _ => theme.texte_attenue,
        }
    }
}

/// « Téléphone · câble USB », « Tablette · Wi-Fi » (nom saisi à l'ajout, FR-128),
/// « Dossier · OneDrive ».
pub fn libelle(source: &Source) -> String {
    if source.genre == TYPE_TELEPHONE {
        format!(
            "{} · {}",
            nom_distant(source),
            if par_cable(source) { "câble USB" } else { "Wi-Fi" }
        )
    } else {
        format!("Dossier · {}", nom_distant(source))
    }
}

/// Téléphone joint par le câble USB (adresse locale, après `adb forward`).
fn par_cable(source: &Source) -> bool {
    source
        .adresse
        .as_deref()
        .and_then(|a| AdressePont::analyser(a).ok())
        .is_some_and(|a| a.socket().ip().is_loopback())
}

/// Nom affiché dans l'écran de synchronisation et la barre d'état : le nom saisi à l'ajout
/// (FR-128), « Téléphone » s'il est vide ; le nom du dossier (« Dossier partagé » s'il est vide).
pub fn nom_distant(source: &Source) -> String {
    let defaut = if source.genre == TYPE_TELEPHONE {
        "Téléphone"
    } else {
        "Dossier partagé"
    };
    nom_ou(&source.nom, defaut)
}

/// Le secret de la source (jeton du pont, phrase du dossier) est-il connu de cette séance ?
pub fn secret_connu(secrets: &dyn Secrets, source: &Source) -> bool {
    let cle = if source.genre == TYPE_TELEPHONE {
        secrets::cle_jeton(&source.id)
    } else {
        secrets::cle_phrase(&source.id)
    };
    matches!(secrets.lire(&cle), Ok(Some(_)))
}

/// Jeton refusé par le téléphone (401) : son pont a été coupé puis rouvert.
pub const CODE_A_RESSAISIR: &str = "Code du téléphone à saisir de nouveau (accès rouvert)";

/// Ce que la carte d'une source sans secret demande (D-057).
pub fn a_saisir(source: &Source) -> String {
    if source.genre == TYPE_TELEPHONE {
        "Code du téléphone à saisir".into()
    } else {
        "Phrase du dossier à saisir".into()
    }
}

/// Redonne son secret à une source déjà déclarée (bloquant : à appeler sur un fil) : nouvel
/// appairage avec le code à six chiffres (téléphone) ou phrase vérifiée sur le dossier. Le
/// secret est rangé sous le **même identifiant** : la source, son registre et ses bases restent
/// (retirer puis rajouter la source effacerait ses bases, FR-076). Rien n'est retenu en cas
/// d'échec. Rend le message à afficher.
pub fn ressaisir(secrets: &dyn Secrets, source: &Source, saisie: &str) -> Result<String, String> {
    match source.genre.as_str() {
        TYPE_TELEPHONE => {
            let code = saisie.trim();
            if code.len() != 6 || !code.bytes().all(|o| o.is_ascii_digit()) {
                return Err("Le code affiché sur le téléphone a six chiffres".into());
            }
            let texte = source.adresse.clone().unwrap_or_else(adresse_cable);
            let adresse = AdressePont::analyser(&texte).map_err(|e| e.to_string())?;
            let mut client = ClientPont::new(adresse);
            client.appairer(code).map_err(|e| e.to_string())?;
            let jeton = client.jeton().ok_or("le pont n’a pas donné de jeton")?;
            secrets
                .ecrire(&secrets::cle_jeton(&source.id), jeton)
                .map_err(|e| e.to_string())?;
        }
        TYPE_DOSSIER => {
            let chemin = source.chemin.as_deref().ok_or("chemin du dossier absent")?;
            if !Path::new(chemin).is_dir() {
                return Err(
                    "Le dossier n’est pas accessible (clé USB débranchée, lecteur réseau absent) : rien n’a été fait"
                        .into(),
                );
            }
            DossierSync::ouvrir(chemin, saisie).map_err(|e| e.to_string())?;
            secrets
                .ecrire(&secrets::cle_phrase(&source.id), saisie)
                .map_err(|e| e.to_string())?;
        }
        autre => return Err(format!("type de source inconnu : {autre}")),
    }
    Ok(format!("Source reconnectée : {}", libelle(source)))
}

/// Ouvre l'autre côté d'une source déclarée (bloquant : à appeler sur un fil).
pub fn connexion(magasin: &Magasin, secrets: &dyn Secrets, source: &Source) -> Result<Connexion, String> {
    match source.genre.as_str() {
        TYPE_TELEPHONE => {
            let texte = source.adresse.clone().unwrap_or_else(adresse_cable);
            let adresse = AdressePont::analyser(&texte).map_err(|e| e.to_string())?;
            let jeton = secrets
                .lire(&secrets::cle_jeton(&source.id))
                .map_err(|e| e.to_string())?
                .ok_or_else(|| ErreurPont::NonAppaire.to_string())?;
            Ok(Connexion::Telephone {
                client: Box::new(ClientPont::avec_jeton(adresse, &jeton)),
            })
        }
        TYPE_DOSSIER => {
            let chemin = source.chemin.as_deref().ok_or("chemin du dossier absent")?;
            let phrase = secrets
                .lire(&secrets::cle_phrase(&source.id))
                .map_err(|e| e.to_string())?
                .ok_or("phrase du dossier à saisir : « Saisir la phrase… » dans les sources")?;
            let dossier = ouvrir_si_branche(Path::new(chemin), &phrase)
                .map_err(|e| e.to_string())?
                .ok_or_else(|| {
                    "Le dossier n’est pas accessible (clé USB débranchée, lecteur réseau absent) : rien n’a été fait"
                        .to_owned()
                })?;
            let appareil = registre::identifiant_appareil(magasin).map_err(|e| e.to_string())?;
            Ok(Connexion::Dossier {
                dossier: Box::new(dossier),
                cache: CacheDossier::default(),
                appareil,
            })
        }
        autre => Err(format!("type de source inconnu : {autre}")),
    }
}

/// Vérifie une source (bloquant) : la pastille.
pub fn verifier(magasin: &Magasin, secrets: &dyn Secrets, source: &Source) -> EtatSource {
    verifier_avec_appareil(magasin, secrets, source).0
}

/// Vérifie une source (bloquant) : la pastille, et pour un téléphone joint le nom de l'appareil
/// rendu par le pont (`nomAppareil` de `/api/etat`), nettoyé et borné, qui distingue deux
/// sources de même nom (revue de FR-128). Indicatif : son absence ne change pas la pastille.
pub fn verifier_avec_appareil(
    magasin: &Magasin,
    secrets: &dyn Secrets,
    source: &Source,
) -> (EtatSource, Option<String>) {
    if source.genre == TYPE_DOSSIER && !source.chemin.as_deref().is_some_and(|c| Path::new(c).is_dir()) {
        return (EtatSource::NonBranchee, None);
    }
    if !secret_connu(secrets, source) {
        return (EtatSource::SecretASaisir(a_saisir(source)), None);
    }
    match connexion(magasin, secrets, source) {
        Err(raison) => (EtatSource::Erreur(raison), None),
        Ok(Connexion::Telephone { client }) => match client.etat_sync() {
            Ok(_) => {
                let appareil = client
                    .obtenir_json("/api/etat")
                    .ok()
                    .and_then(|etat| nom_appareil(&etat));
                (EtatSource::Connectee, appareil)
            }
            Err(ErreurPont::Injoignable(_)) => (EtatSource::NonBranchee, None),
            // Le pont coupé puis rouvert oublie ses jetons : seul un nouveau code reconnecte la
            // source, saisi sur sa carte. En erreur, il aurait fallu la retirer (bases perdues).
            Err(ErreurPont::JetonExpire) => (EtatSource::SecretASaisir(CODE_A_RESSAISIR.into()), None),
            Err(erreur) => (EtatSource::Erreur(erreur.to_string()), None),
        },
        Ok(_) => (EtatSource::Connectee, None),
    }
}

/// `nomAppareil` d'une réponse de `/api/etat`, nettoyé et borné ; `None` s'il manque ou est vide.
pub fn nom_appareil(etat: &serde_json::Value) -> Option<String> {
    let brut = etat.get("nomAppareil")?.as_str()?;
    Some(nom_ou(brut, "")).filter(|n| !n.is_empty())
}

/// Déclare le téléphone : appairage avec le code à six chiffres, jeton au Gestionnaire.
pub fn ajouter_telephone(
    magasin: &Magasin,
    secrets: &dyn Secrets,
    nom: &str,
    adresse: &str,
    code: &str,
) -> Result<Source, String> {
    let code = code.trim();
    if code.len() != 6 || !code.bytes().all(|o| o.is_ascii_digit()) {
        return Err("Le code affiché sur le téléphone a six chiffres".into());
    }
    let analysee = AdressePont::analyser(adresse).map_err(|e| e.to_string())?;
    let mut client = ClientPont::new(analysee);
    client.appairer(code).map_err(|e| e.to_string())?;
    let jeton = client.jeton().ok_or("le pont n’a pas donné de jeton")?.to_owned();
    let mut source = Source::nouvelle(TYPE_TELEPHONE, nom_ou(nom, "Téléphone"));
    source.adresse = Some(adresse.trim().to_owned());
    enregistrer(magasin, secrets, source, &secrets::cle_jeton, &jeton)
}

/// Déclare un dossier partagé : créé s'il est neuf (phrase deux fois), sinon rejoint avec sa
/// phrase. La phrase va au Gestionnaire.
pub fn ajouter_dossier(
    magasin: &Magasin,
    secrets: &dyn Secrets,
    nom: &str,
    chemin: &str,
    phrase: &str,
    confirmation: &str,
) -> Result<Source, String> {
    let racine = PathBuf::from(chemin.trim());
    if chemin.trim().is_empty() {
        return Err("Choisissez le dossier partagé".into());
    }
    if phrase != confirmation {
        return Err("Les deux phrases diffèrent".into());
    }
    if racine.join(FICHIER_EN_TETE).is_file() {
        DossierSync::ouvrir(&racine, phrase).map_err(|e| e.to_string())?;
    } else {
        DossierSync::creer(&racine, phrase, confirmation).map_err(|e| e.to_string())?;
    }
    let defaut = racine
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Dossier partagé".into());
    let mut source = Source::nouvelle(TYPE_DOSSIER, nom_ou(nom, &defaut));
    source.chemin = Some(racine.to_string_lossy().into_owned());
    enregistrer(magasin, secrets, source, &secrets::cle_phrase, phrase)
}

/// Longueur maximale (en caractères) du nom d'une source (revue de FR-128).
pub const LONGUEUR_NOM: usize = 40;

/// Nom saisi, nettoyé (caractères de contrôle ôtés, espaces de bord retirés) et borné à
/// [`LONGUEUR_NOM`] caractères ; `defaut` s'il est vide.
pub(super) fn nom_ou(nom: &str, defaut: &str) -> String {
    let propre: String = nom.chars().filter(|c| !c.is_control()).collect();
    let borne: String = propre.trim().chars().take(LONGUEUR_NOM).collect();
    let borne = borne.trim_end();
    if borne.is_empty() {
        defaut.to_owned()
    } else {
        borne.to_owned()
    }
}

fn enregistrer(
    magasin: &Magasin,
    secrets: &dyn Secrets,
    source: Source,
    cle: &dyn Fn(&str) -> String,
    secret: &str,
) -> Result<Source, String> {
    secrets
        .ecrire(&cle(&source.id), secret)
        .map_err(|e| e.to_string())?;
    if let Err(erreur) = registre::ajouter_source(magasin, source.clone()) {
        let _ = secrets::effacer_source(secrets, &source.id);
        return Err(erreur.to_string());
    }
    Ok(source)
}

/// Retire une source : registre et bases (FR-076), secrets, date de dernière synchro.
pub fn retirer(magasin: &Magasin, secrets: &dyn Secrets, id: &str) -> Result<(), String> {
    registre::retirer_source(magasin, id).map_err(|e| e.to_string())?;
    secrets::effacer_source(secrets, id).map_err(|e| e.to_string())?;
    registre::modifier_reglages(magasin, |r| {
        r.dernieres.remove(id);
    })
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// `adb forward tcp:8037 tcp:8037` (bloquant), sur le clic du bouton seulement.
pub fn rediriger_port() -> Result<String, String> {
    let adb = pont::trouver_adb(None).ok_or(
        "adb introuvable : installez les outils Android (platform-tools) et ajoutez leur dossier au PATH",
    )?;
    let sortie = pont::lancer_adb_forward(&adb, PORT_PAR_DEFAUT).map_err(|e| format!("adb : {e}"))?;
    if sortie.status.success() {
        Ok(format!("Port {PORT_PAR_DEFAUT} redirigé vers le téléphone"))
    } else {
        let message = String::from_utf8_lossy(&sortie.stderr).trim().to_owned();
        Err(if message.is_empty() {
            "adb a échoué : le téléphone est-il branché, en débogage USB autorisé ?".into()
        } else {
            format!("adb : {message}")
        })
    }
}

/// Heure locale d'une date du jour, sinon date et heure : « 09:40 », « 17/12/2026 09:40 ».
pub fn heure(ms: i64) -> String {
    let fuseau = crate::fuseau::du_poste();
    let date = DateLocale::depuis_epoch_ms(ms, fuseau);
    let aujourd_hui = DateLocale::depuis_epoch_ms(maintenant_ms(), fuseau);
    if (date.annee, date.mois, date.jour) == (aujourd_hui.annee, aujourd_hui.mois, aujourd_hui.jour) {
        format!("{:02}:{:02}", date.heure, date.minute)
    } else {
        date_courte(ms)
    }
}

/// Lance `f` sur un fil ; le résultat arrive dans le récepteur.
fn en_fond<T: Send + 'static>(ctx: &egui::Context, f: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (emetteur, recepteur) = channel();
    let ctx = ctx.clone();
    thread::spawn(move || {
        let _ = emetteur.send(f());
        ctx.request_repaint();
    });
    recepteur
}

/// Formulaire d'ajout en cours.
enum Ajout {
    Aucun,
    Telephone {
        nom: String,
        adresse: String,
        code: String,
    },
    Dossier {
        nom: String,
        chemin: String,
        phrase: Zeroizing<String>,
        confirmation: Zeroizing<String>,
    },
}

/// L'écran des sources, qui ouvre l'écran de synchronisation.
pub struct Synchronisation {
    magasin: Option<Arc<Magasin>>,
    secrets: SecretsPartages,
    /// Trousseau propre à la synchronisation (« Déverrouiller et comparer ») ; refermé avec
    /// l'écran.
    trousseau: Arc<Trousseau>,
    ouverte: bool,
    sources: Vec<Source>,
    etats: BTreeMap<String, EtatSource>,
    dernieres: BTreeMap<String, i64>,
    verifications: Vec<Receiver<(String, EtatSource, Option<String>)>>,
    /// Nom de l'appareil rendu par le pont à la dernière vérification, par source (téléphone).
    appareils: BTreeMap<String, String>,
    /// Renommage en cours : source et nom saisi ; `true` tant que le champ n'a pas reçu le focus.
    renommage: Option<(String, String, bool)>,
    ajout: Ajout,
    /// Saisie du code ou de la phrase d'une source déjà déclarée (D-057) : source et saisie.
    ressaisie: Option<(String, Zeroizing<String>)>,
    /// Ajout ou nouvelle saisie en cours ; `Ok` : message à afficher.
    en_cours: Option<Receiver<Result<String, String>>>,
    adb: Option<Receiver<Result<String, String>>>,
    message: Option<Result<String, String>>,
    a_retirer: Option<String>,
    /// Sélecteur de dossier natif (`rfd`, D-036) ouvert sur un fil.
    choix_dossier: Option<Receiver<Option<PathBuf>>>,
    /// Intervalle de la tâche de fond, en minutes (0 : jamais).
    intervalle: u32,
    /// Synchronisation en tâche de fond (FR-109).
    fond: Fond,
    ecran_ouvert: bool,
    pub ecran: EcranSynchro,
    /// Version portable : la fenêtre dit que jeton et phrase ne sont pas retenus (D-057).
    avis_portable: bool,
}

impl Synchronisation {
    pub fn new(secrets: SecretsPartages) -> Self {
        Synchronisation {
            magasin: None,
            secrets,
            trousseau: Arc::new(Trousseau::nouveau()),
            ouverte: false,
            sources: Vec::new(),
            etats: BTreeMap::new(),
            dernieres: BTreeMap::new(),
            verifications: Vec::new(),
            appareils: BTreeMap::new(),
            renommage: None,
            ajout: Ajout::Aucun,
            ressaisie: None,
            en_cours: None,
            adb: None,
            message: None,
            a_retirer: None,
            choix_dossier: None,
            intervalle: registre::INTERVALLE_PAR_DEFAUT,
            fond: Fond::default(),
            ecran_ouvert: false,
            ecran: EcranSynchro::default(),
            avis_portable: crate::portable::ACTIF,
        }
    }

    /// À chaque image, avant la barre d'outils : tâche de fond (au lancement puis toutes les
    /// N minutes) et état publié pour la barre (`indicateur`).
    pub fn tache_de_fond(&mut self, magasin: Option<&Arc<Magasin>>, ctx: &egui::Context, theme: &Theme) {
        let Some(magasin) = magasin else { return };
        if self.magasin.is_none() {
            self.magasin = Some(Arc::clone(magasin));
            self.charger_sources();
        }
        let libre = !self.ecran.ouverte();
        self.fond.suivre(magasin, &self.secrets, libre, ctx);
        if std::mem::take(&mut self.fond.fini) {
            for (id, bilan) in &self.fond.bilans {
                self.etats.insert(id.clone(), bilan.etat());
            }
            self.charger_sources();
        }
        indicateur::publier(ctx, self.indicateur(theme));
    }

    /// Résumé de toutes les sources.
    pub fn resume(&self) -> Resume {
        // Une source sans date de dernière synchro n'a jamais abouti (FR-128).
        let jamais = self.sources.iter().any(|s| !self.dernieres.contains_key(&s.id));
        Resume::de(
            self.sources.len(),
            self.fond.en_cours(),
            &self.fond.bilans,
            jamais,
        )
    }

    /// « Dernière synchro : téléphone 09:40 · OneDrive 09:41 ».
    pub fn dernieres_synchros(&self) -> String {
        let parties: Vec<String> = self
            .sources
            .iter()
            .map(|s| {
                let quand = self
                    .dernieres
                    .get(&s.id)
                    .map_or_else(|| "jamais".to_owned(), |ms| heure(*ms));
                format!("{} {quand}", nom_distant(s).to_lowercase())
            })
            .collect();
        format!("Dernière synchro : {}", parties.join(" · "))
    }

    fn indicateur(&self, theme: &Theme) -> Indicateur {
        let resume = self.resume();
        let pastille = match resume {
            Resume::Synchronise => theme.succes,
            Resume::EnCours => theme.accent,
            Resume::Conflits(_) | Resume::ARevoir(_) | Resume::SecretASaisir => theme.avertissement,
            Resume::Erreur => theme.erreur,
            Resume::SansSource | Resume::HorsLigne | Resume::JamaisSynchronise => theme.texte_attenue,
        };
        let infobulle = match resume {
            Resume::SansSource => "Ajouter le téléphone ou un dossier partagé".to_owned(),
            Resume::Conflits(_) | Resume::ARevoir(_) => {
                format!("{}\nCliquer pour passer en revue", self.dernieres_synchros())
            }
            _ => format!("{}\nCliquer pour les sources", self.dernieres_synchros()),
        };
        Indicateur {
            pastille,
            texte: resume.libelle(),
            infobulle,
        }
    }

    /// Clic sur l'état (barre d'outils, colonne) : l'écran des conflits de la première source
    /// qui attend l'utilisateur, sinon l'écran des sources.
    fn clic_sur_l_etat(&mut self, ctx: &egui::Context) {
        let Some(magasin) = self.magasin.clone() else {
            return;
        };
        let en_attente = self
            .sources
            .iter()
            .find(|s| self.fond.bilans.get(&s.id).is_some_and(|b| b.en_attente() > 0))
            .cloned();
        match en_attente {
            Some(source) if !self.fond.en_cours() => self.synchroniser(&source, ctx),
            _ => self.ouvrir(magasin, ctx),
        }
    }

    /// Colonne de la vue complète : état de chaque source et dernière synchro ; un clic ouvre
    /// l'écran des sources (ou des conflits). Repli sans colonne des portefeuilles.
    pub fn colonne(&mut self, ctx: &egui::Context, theme: &Theme) {
        if self.magasin.is_none() {
            return;
        }
        egui::SidePanel::left("colonne_synchronisation")
            .resizable(false)
            .default_width(220.0)
            .frame(Frame::NONE.fill(theme.fond_colonne).inner_margin(8.0))
            .show(ctx, |ui| {
                ui.label(RichText::new("Synchronisation").strong().color(theme.texte));
                self.etat_des_sources(ctx, ui, theme);
            });
    }

    /// État de chaque source et dernière synchro, dans `ui` (bas de la colonne des portefeuilles,
    /// FR-053) ; un clic ouvre l'écran des sources (ou des conflits).
    pub fn etat_des_sources(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, theme: &Theme) {
        if self.magasin.is_none() {
            return;
        }
        let mut clic = false;
        let resume = self.resume();
        let indicateur = self.indicateur(theme);
        let reponse = crate::icones::pastille_et_texte(
            ui,
            indicateur.pastille,
            RichText::new(resume.libelle()).color(indicateur.pastille),
        )
        .on_hover_text(indicateur.infobulle);
        clic |= reponse.clicked();
        ui.add_space(4.0);
        for source in &self.sources {
            let etat = self.etats.get(&source.id).cloned().unwrap_or(EtatSource::Inconnu);
            let derniere = self
                .dernieres
                .get(&source.id)
                .map_or_else(|| "jamais".to_owned(), |ms| heure(*ms));
            let reponse = crate::icones::pastille_et_texte(
                ui,
                etat.couleur(theme),
                RichText::new(libelle(source)).color(etat.couleur(theme)),
            )
            .on_hover_text(etat.libelle());
            ui.label(RichText::new(format!("   Dernière synchro : {derniere}")).color(theme.texte_attenue));
            clic |= reponse.clicked();
        }
        if self.sources.is_empty() && ui.link("Ajouter une source…").clicked() {
            clic = true;
        }
        if clic {
            self.clic_sur_l_etat(ctx);
        }
    }

    /// Relit sources, dates et intervalle (sans vérifier les sources).
    fn charger_sources(&mut self) {
        let Some(magasin) = self.magasin.clone() else {
            return;
        };
        if let Ok(sources) = registre::lire_sources(&magasin) {
            self.sources = sources;
        }
        let reglages = registre::lire_reglages(&magasin).unwrap_or_default();
        self.dernieres = reglages.dernieres;
        self.intervalle = reglages.intervalle_minutes;
    }

    /// « Synchroniser » de la barre de titre (FR-128) : avec une seule source connectée,
    /// l'analyse part directement ; sinon (aucune, plusieurs, ou débranchée) l'écran des sources,
    /// toujours accessible aussi par le menu et la colonne. Une analyse déjà ouverte reste telle
    /// quelle (elle est devant).
    pub fn synchroniser_maintenant(&mut self, magasin: Arc<Magasin>, ctx: &egui::Context) {
        if self.ecran.ouverte() {
            return;
        }
        self.magasin = Some(Arc::clone(&magasin));
        self.charger_sources();
        match self.source_a_synchroniser() {
            Some(source) if !self.fond.en_cours() => self.synchroniser(&source, ctx),
            _ => self.ouvrir(magasin, ctx),
        }
    }

    /// La source que « Synchroniser » vise sans demander : la seule connectée, sinon la seule
    /// qui n'est pas connue débranchée ou en erreur (état pas encore vérifié).
    fn source_a_synchroniser(&self) -> Option<Source> {
        let etat = |s: &Source| self.etats.get(&s.id).cloned().unwrap_or(EtatSource::Inconnu);
        let seule = |liste: Vec<&Source>| match liste.as_slice() {
            [source] => Some((*source).clone()),
            _ => None,
        };
        let connectees: Vec<&Source> = self
            .sources
            .iter()
            .filter(|s| etat(s) == EtatSource::Connectee)
            .collect();
        if !connectees.is_empty() {
            return seule(connectees);
        }
        seule(
            self.sources
                .iter()
                .filter(|s| {
                    !matches!(
                        etat(s),
                        EtatSource::NonBranchee | EtatSource::Erreur(_) | EtatSource::SecretASaisir(_)
                    )
                })
                .collect(),
        )
    }

    /// Ouvre l'écran des sources (« Fichier › Synchroniser… ») et vérifie chaque source.
    pub fn ouvrir(&mut self, magasin: Arc<Magasin>, ctx: &egui::Context) {
        self.magasin = Some(magasin);
        self.ouverte = true;
        self.message = None;
        self.relire(ctx);
    }

    pub fn ouverte(&self) -> bool {
        self.ouverte || self.ecran.ouverte()
    }

    /// Fixe l'état vérifié d'une source (tests).
    #[cfg(test)]
    pub fn definir_etat(&mut self, id: &str, etat: EtatSource) {
        self.etats.insert(id.to_owned(), etat);
    }

    /// Version portable ou non, pour l'avis de la fenêtre (tests).
    #[cfg(test)]
    pub fn definir_portable(&mut self, portable: bool) {
        self.avis_portable = portable;
    }

    /// Comme le bouton « Saisir le code… » / « Saisir la phrase… » d'une carte (tests).
    #[cfg(test)]
    pub fn commencer_ressaisie(&mut self, id: &str) {
        self.ressaisie = Some((id.to_owned(), Zeroizing::default()));
    }

    /// L'écran des sources lui-même est ouvert (tests).
    #[cfg(test)]
    pub fn ouverte_sources(&self) -> bool {
        self.ouverte
    }

    /// Relit sources et dates, et relance les vérifications.
    fn relire(&mut self, ctx: &egui::Context) {
        let Some(magasin) = self.magasin.clone() else {
            return;
        };
        if let Err(erreur) = registre::lire_sources(&magasin) {
            self.message = Some(Err(erreur.to_string()));
        }
        self.charger_sources();
        self.verifications.clear();
        for source in self.sources.clone() {
            self.etats.insert(source.id.clone(), EtatSource::Verification);
            let (magasin, secrets) = (Arc::clone(&magasin), Arc::clone(&self.secrets));
            self.verifications.push(en_fond(ctx, move || {
                let (etat, appareil) = verifier_avec_appareil(&magasin, secrets.as_ref(), &source);
                (source.id, etat, appareil)
            }));
        }
    }

    fn synchroniser(&mut self, source: &Source, ctx: &egui::Context) {
        let Some(magasin) = self.magasin.clone() else {
            return;
        };
        let contexte = Contexte {
            magasin: Arc::clone(&magasin),
            trousseau: Arc::clone(&self.trousseau),
            source: source.id.clone(),
        };
        let (secrets, a_ouvrir) = (Arc::clone(&self.secrets), source.clone());
        self.ecran.ouvrir_source(
            contexte,
            move || connexion(&magasin, secrets.as_ref(), &a_ouvrir),
            &nom_distant(source),
            source.genre == TYPE_TELEPHONE,
            ctx,
        );
    }

    /// Relève les travaux finis (vérifications, ajout, adb).
    fn relever(&mut self, ctx: &egui::Context) {
        self.verifications.retain(|r| match r.try_recv() {
            Ok((id, etat, appareil)) => {
                match appareil {
                    Some(nom) => self.appareils.insert(id.clone(), nom),
                    None => self.appareils.remove(&id),
                };
                // Code ou phrase saisis depuis le passage de la tâche de fond : son « à saisir »
                // ne vaut plus (résumé de la barre, D-057).
                if !matches!(etat, EtatSource::SecretASaisir(_))
                    && matches!(self.fond.bilans.get(&id), Some(BilanFond::SecretASaisir(_)))
                {
                    self.fond.bilans.remove(&id);
                }
                self.etats.insert(id, etat);
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(_) => false,
        });
        if let Some(r) = &self.en_cours
            && let Ok(resultat) = r.try_recv()
        {
            self.en_cours = None;
            match resultat {
                Ok(message) => {
                    self.message = Some(Ok(message));
                    self.ajout = Ajout::Aucun;
                    self.ressaisie = None;
                    self.relire(ctx);
                }
                Err(erreur) => self.message = Some(Err(erreur)),
            }
        }
        if let Some(r) = &self.adb
            && let Ok(resultat) = r.try_recv()
        {
            self.adb = None;
            self.message = Some(resultat);
        }
        if let Some(r) = &self.choix_dossier
            && let Ok(choix) = r.try_recv()
        {
            self.choix_dossier = None;
            if let (Some(dossier), Ajout::Dossier { chemin, .. }) = (choix, &mut self.ajout) {
                *chemin = dossier.to_string_lossy().into_owned();
            }
        }
        if self.ecran.vient_de_finir() {
            // Ce qui attendait l'utilisateur pour cette source vient d'être tranché.
            if let Some(source) = self.ecran.source() {
                self.fond.bilans.remove(&source);
            }
            self.relire(ctx);
        }
    }

    /// Dessine l'écran des sources puis celui de la synchronisation.
    pub fn afficher(&mut self, ctx: &egui::Context, theme: &Theme) {
        if indicateur::prendre_clic(ctx) {
            self.clic_sur_l_etat(ctx);
        }
        if self.ecran_ouvert && !self.ecran.ouverte() {
            // Écran des conflits refermé : le coffre ouvert pour comparer l'est aussi.
            self.trousseau = Arc::new(Trousseau::nouveau());
        }
        self.ecran_ouvert = self.ecran.ouverte();
        if !self.ouverte() {
            return;
        }
        self.relever(ctx);
        if self.ouverte {
            let mut ouverte = true;
            let mut action = None;
            egui::Window::new("Sources de synchronisation")
                .id(egui::Id::new("sources_synchronisation"))
                .open(&mut ouverte)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .default_width(560.0)
                .frame(
                    Frame::window(&ctx.style())
                        .fill(theme.fond_panneau)
                        .stroke(Stroke::new(1.0_f32, theme.bordure)),
                )
                .show(ctx, |ui| action = self.contenu(ui, theme));
            if !ouverte {
                self.fermer();
            }
            match action {
                Some(ActionSources::Synchroniser(source)) => self.synchroniser(&source, ctx),
                Some(ActionSources::Retirer(id)) => {
                    if let Some(magasin) = self.magasin.clone() {
                        self.message = match retirer(&magasin, self.secrets.as_ref(), &id) {
                            Ok(()) => Some(Ok("Source retirée".into())),
                            Err(erreur) => Some(Err(erreur)),
                        };
                    }
                    self.a_retirer = None;
                    self.relire(ctx);
                }
                Some(ActionSources::Renommer(id, saisie)) => self.renommer(&id, &saisie, ctx),
                Some(ActionSources::Ajouter) => self.lancer_ajout(ctx),
                Some(ActionSources::Ressaisir(source, saisie)) => {
                    let secrets = Arc::clone(&self.secrets);
                    self.message = None;
                    self.en_cours = Some(en_fond(ctx, move || {
                        ressaisir(secrets.as_ref(), &source, &saisie)
                    }));
                }
                Some(ActionSources::Adb) => self.adb = Some(en_fond(ctx, rediriger_port)),
                Some(ActionSources::Verifier) => self.relire(ctx),
                Some(ActionSources::Parcourir) => {
                    self.choix_dossier = Some(en_fond(ctx, || {
                        crate::dialogues::boite()
                            .set_title("Dossier partagé de 36Note")
                            .pick_folder()
                    }));
                }
                Some(ActionSources::Intervalle(minutes)) => {
                    if let Some(magasin) = &self.magasin
                        && let Err(erreur) =
                            registre::modifier_reglages(magasin, |r| r.intervalle_minutes = minutes)
                    {
                        self.message = Some(Err(erreur.to_string()));
                    }
                    self.fond.replanifier(minutes);
                }
                None => {}
            }
        }
        self.ecran.afficher(ctx, theme);
    }

    /// Ferme l'écran des sources seulement : une analyse lancée depuis lui continue (FR-128).
    /// Le coffre ouvert pour comparer est refermé avec l'écran de synchronisation.
    pub fn fermer(&mut self) {
        self.ouverte = false;
        self.ajout = Ajout::Aucun;
        self.ressaisie = None;
        self.a_retirer = None;
        self.renommage = None;
        if !self.ecran.ouverte() {
            self.trousseau = Arc::new(Trousseau::nouveau());
        }
    }

    /// Comme le bouton « Renommer » d'une carte : ouvre le champ en place, prérempli du nom
    /// actuel (tests).
    #[cfg(test)]
    pub fn commencer_renommage(&mut self, id: &str) {
        if let Some(source) = self.sources.iter().find(|s| s.id == id) {
            self.renommage = Some((id.to_owned(), source.nom.clone(), true));
            self.a_retirer = None;
        }
    }

    /// Enregistre le nom saisi (nettoyé, borné ; vide → « Téléphone » ou « Dossier partagé »)
    /// dans la liste des sources, sans toucher au jeton, à la phrase ni au registre.
    fn renommer(&mut self, id: &str, saisie: &str, ctx: &egui::Context) {
        self.renommage = None;
        let (Some(magasin), Some(source)) = (
            self.magasin.clone(),
            self.sources.iter().find(|s| s.id == id).cloned(),
        ) else {
            return;
        };
        let defaut = if source.genre == TYPE_TELEPHONE {
            "Téléphone"
        } else {
            "Dossier partagé"
        };
        let nom = nom_ou(saisie, defaut);
        self.message = match registre::renommer_source(&magasin, id, &nom) {
            Ok(true) => Some(Ok(format!("Source renommée : {nom}"))),
            Ok(false) => Some(Err("Cette source n’est plus déclarée".into())),
            Err(erreur) => Some(Err(erreur.to_string())),
        };
        // Relit la liste sans relancer les vérifications (pastilles et appareils gardés).
        self.charger_sources();
        ctx.request_repaint();
    }

    /// Renommage en cours (tests).
    #[cfg(test)]
    pub fn renommage_en_cours(&self) -> bool {
        self.renommage.is_some()
    }

    fn lancer_ajout(&mut self, ctx: &egui::Context) {
        let Some(magasin) = self.magasin.clone() else {
            return;
        };
        let secrets = Arc::clone(&self.secrets);
        self.message = None;
        self.en_cours = match &self.ajout {
            Ajout::Aucun => None,
            Ajout::Telephone { nom, adresse, code } => {
                let (nom, adresse, code) = (nom.clone(), adresse.clone(), code.clone());
                Some(en_fond(ctx, move || {
                    ajouter_telephone(&magasin, secrets.as_ref(), &nom, &adresse, &code).map(ajoutee)
                }))
            }
            Ajout::Dossier {
                nom,
                chemin,
                phrase,
                confirmation,
            } => {
                let (nom, chemin) = (nom.clone(), chemin.clone());
                let (phrase, confirmation) = (phrase.clone(), confirmation.clone());
                Some(en_fond(ctx, move || {
                    ajouter_dossier(&magasin, secrets.as_ref(), &nom, &chemin, &phrase, &confirmation)
                        .map(ajoutee)
                }))
            }
        };
    }

    fn contenu(&mut self, ui: &mut egui::Ui, theme: &Theme) -> Option<ActionSources> {
        let mut action = None;
        if self.avis_portable {
            ui.label(RichText::new(crate::portable::AVIS_SECRETS).color(theme.avertissement));
            ui.add_space(6.0);
        }
        if self.sources.is_empty() {
            ui.label(
                RichText::new("Aucune source : ajoutez le téléphone ou un dossier partagé.")
                    .color(theme.texte_secondaire),
            );
        }
        let mut renommage = self.renommage.take();
        let mut ressaisie = self.ressaisie.take();
        let (occupe, adb_libre) = (self.en_cours.is_some(), self.adb.is_none());
        ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
            for source in &self.sources {
                let etat = self.etats.get(&source.id).cloned().unwrap_or(EtatSource::Inconnu);
                Frame::group(ui.style())
                    .stroke(Stroke::new(1.0_f32, theme.bordure))
                    .show(ui, |ui| {
                        ui.set_min_width(500.0);
                        ui.horizontal(|ui| {
                            crate::icones::pastille(ui, etat.couleur(theme));
                            ui.label(RichText::new(libelle(source)).strong().color(theme.texte));
                            ui.label(RichText::new(etat.libelle()).color(etat.couleur(theme)));
                        });
                        // Deux sources de même nom se distinguent par l'appareil (revue FR-128).
                        if let Some(appareil) = self.appareils.get(&source.id) {
                            ui.label(RichText::new(appareil.as_str()).color(theme.texte_attenue));
                        }
                        if let Some((id, saisie, focus)) = &mut renommage
                            && *id == source.id
                        {
                            match champ_renommage(ui, saisie, focus) {
                                Some(true) => {
                                    action = Some(ActionSources::Renommer(id.clone(), saisie.clone()));
                                }
                                Some(false) => renommage = None,
                                None => {}
                            }
                        }
                        let derniere = self
                            .dernieres
                            .get(&source.id)
                            .map_or_else(|| "jamais".to_owned(), |ms| date_courte(*ms));
                        ui.label(
                            RichText::new(format!("Dernière synchro : {derniere}"))
                                .color(theme.texte_attenue),
                        );
                        // Jeton ou phrase inconnus de cette séance (D-057) : saisis ici, pour
                        // la même source.
                        let a_saisir = matches!(etat, EtatSource::SecretASaisir(_));
                        let telephone = source.genre == TYPE_TELEPHONE;
                        let mut fermer_saisie = false;
                        if let Some((id, saisie)) = &mut ressaisie
                            && *id == source.id
                        {
                            let mut valider = false;
                            ui.horizontal(|ui| {
                                ui.label(if telephone { "Code à 6 chiffres" } else { "Phrase" });
                                let champ = egui::TextEdit::singleline(&mut **saisie).desired_width(180.0);
                                let champ = if telephone {
                                    champ.char_limit(6)
                                } else {
                                    champ.password(true)
                                };
                                let reponse = ui.add(champ);
                                valider |=
                                    reponse.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                valider |= ui.add_enabled(!occupe, egui::Button::new("Valider")).clicked();
                                fermer_saisie = ui.button("Annuler").clicked();
                            });
                            if telephone {
                                ui.label(
                                    RichText::new(
                                        "Ouvrez le pont dans 36Note sur le téléphone et saisissez le code \
                                         affiché.",
                                    )
                                    .color(theme.texte_secondaire),
                                );
                                if par_cable(source)
                                    && ui
                                        .add_enabled(
                                            adb_libre,
                                            egui::Button::new("Rediriger le port (adb forward)"),
                                        )
                                        .clicked()
                                {
                                    action = Some(ActionSources::Adb);
                                }
                            }
                            if valider && !occupe {
                                action = Some(ActionSources::Ressaisir(source.clone(), saisie.clone()));
                            }
                        }
                        if fermer_saisie {
                            ressaisie = None;
                        }
                        ui.horizontal(|ui| {
                            let libre = !self.fond.en_cours();
                            if ui
                                .add_enabled(libre && !a_saisir, egui::Button::new("Synchroniser"))
                                .on_disabled_hover_text(if a_saisir {
                                    "Saisissez d’abord le code ou la phrase"
                                } else {
                                    "Synchronisation en tâche de fond en cours"
                                })
                                .clicked()
                            {
                                action = Some(ActionSources::Synchroniser(source.clone()));
                            }
                            let saisie_ouverte = ressaisie.as_ref().is_some_and(|(id, _)| *id == source.id);
                            if a_saisir
                                && !saisie_ouverte
                                && ui
                                    .button(if telephone {
                                        "Saisir le code…"
                                    } else {
                                        "Saisir la phrase…"
                                    })
                                    .clicked()
                            {
                                ressaisie = Some((source.id.clone(), Zeroizing::default()));
                            }
                            if self.a_retirer.as_deref() == Some(source.id.as_str()) {
                                ui.label(RichText::new("Retirer cette source ?").color(theme.avertissement));
                                if ui.button("Oui, retirer").clicked() {
                                    action = Some(ActionSources::Retirer(source.id.clone()));
                                }
                                if ui.button("Annuler").clicked() {
                                    self.a_retirer = None;
                                }
                            } else {
                                if ui.button("Renommer").clicked() {
                                    renommage = Some((source.id.clone(), source.nom.clone(), true));
                                }
                                if ui.button("Retirer").clicked() {
                                    self.a_retirer = Some(source.id.clone());
                                }
                            }
                        });
                    });
            }
        });
        // Un renommage validé est enregistré par l'action ; sinon le champ reste ouvert.
        if !matches!(action, Some(ActionSources::Renommer(..))) {
            self.renommage = renommage;
        }
        // La saisie reste ouverte jusqu'à sa réussite (refermée par `relever`).
        self.ressaisie = ressaisie;
        ui.add_space(8.0);
        let choix_en_cours = self.choix_dossier.is_some();
        let intervalle = self.intervalle;
        match &mut self.ajout {
            Ajout::Aucun => {
                ui.horizontal(|ui| {
                    if ui.button("Ajouter le téléphone").clicked() {
                        self.ajout = Ajout::Telephone {
                            nom: "Téléphone".into(),
                            adresse: adresse_cable(),
                            code: String::new(),
                        };
                    }
                    if ui.button("Ajouter un dossier partagé").clicked() {
                        self.ajout = Ajout::Dossier {
                            nom: String::new(),
                            chemin: String::new(),
                            phrase: Zeroizing::default(),
                            confirmation: Zeroizing::default(),
                        };
                    }
                    if ui.button("Vérifier").clicked() {
                        action = Some(ActionSources::Verifier);
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Synchroniser en tâche de fond toutes les");
                    let mut minutes = intervalle;
                    if ui
                        .add(egui::DragValue::new(&mut minutes).range(0..=240))
                        .on_hover_text("0 : seulement au lancement et à la demande")
                        .changed()
                    {
                        action = Some(ActionSources::Intervalle(minutes));
                    }
                    ui.label("minutes");
                });
            }
            Ajout::Telephone { nom, adresse, code } => {
                ui.label(RichText::new("Ajouter le téléphone").strong().color(theme.texte));
                egui::Grid::new("ajout_telephone").num_columns(2).show(ui, |ui| {
                    ui.label("Nom");
                    ui.add(egui::TextEdit::singleline(nom).char_limit(LONGUEUR_NOM));
                    ui.end_row();
                    ui.label("Adresse");
                    ui.text_edit_singleline(adresse);
                    ui.end_row();
                    ui.label("Code à 6 chiffres");
                    ui.add(egui::TextEdit::singleline(code).char_limit(6));
                    ui.end_row();
                });
                ui.label(
                    RichText::new(
                        "Câble USB : 1. activez le débogage USB du téléphone ; 2. branchez-le et \
                         autorisez ce PC ; 3. ouvrez le pont dans 36Note sur le téléphone ; \
                         4. cliquez « Rediriger le port » ; 5. saisissez le code affiché. \
                         Wi-Fi : saisissez l’adresse affichée par le pont.",
                    )
                    .color(theme.texte_secondaire),
                );
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            self.adb.is_none(),
                            egui::Button::new("Rediriger le port (adb forward)"),
                        )
                        .clicked()
                    {
                        action = Some(ActionSources::Adb);
                    }
                    if ui
                        .add_enabled(!occupe, egui::Button::new("Tester la connexion et ajouter"))
                        .clicked()
                    {
                        action = Some(ActionSources::Ajouter);
                    }
                    if ui.button("Annuler").clicked() {
                        self.ajout = Ajout::Aucun;
                    }
                });
            }
            Ajout::Dossier {
                nom,
                chemin,
                phrase,
                confirmation,
            } => {
                ui.label(
                    RichText::new("Ajouter un dossier partagé")
                        .strong()
                        .color(theme.texte),
                );
                egui::Grid::new("ajout_dossier").num_columns(2).show(ui, |ui| {
                    ui.label("Dossier");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(chemin)
                                .hint_text("chemin du dossier (OneDrive, clé USB…)"),
                        );
                        if ui
                            .add_enabled(!choix_en_cours, egui::Button::new("Parcourir…"))
                            .clicked()
                        {
                            action = Some(ActionSources::Parcourir);
                        }
                    });
                    ui.end_row();
                    ui.label("Nom affiché");
                    ui.add(
                        egui::TextEdit::singleline(nom)
                            .hint_text("nom du dossier")
                            .char_limit(LONGUEUR_NOM),
                    );
                    ui.end_row();
                    ui.label("Phrase");
                    ui.add(egui::TextEdit::singleline(&mut **phrase).password(true));
                    ui.end_row();
                    ui.label("Phrase, encore");
                    ui.add(egui::TextEdit::singleline(&mut **confirmation).password(true));
                    ui.end_row();
                });
                ui.label(
                    RichText::new(
                        "Sans cette phrase, le contenu du dossier est illisible, y compris pour \
                         vous : notez-la. Un dossier déjà utilisé se rejoint avec sa phrase.",
                    )
                    .color(theme.avertissement),
                );
                ui.horizontal(|ui| {
                    if ui.add_enabled(!occupe, egui::Button::new("Ajouter")).clicked() {
                        action = Some(ActionSources::Ajouter);
                    }
                    if ui.button("Annuler").clicked() {
                        self.ajout = Ajout::Aucun;
                    }
                });
            }
        }
        if occupe || self.adb.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Un instant…");
            });
        }
        match &self.message {
            Some(Ok(texte)) => {
                ui.label(RichText::new(texte.as_str()).color(theme.succes));
            }
            Some(Err(texte)) => {
                ui.label(RichText::new(texte.as_str()).color(theme.erreur));
            }
            None => {}
        }
        action
    }
}

/// Message d'un ajout réussi.
fn ajoutee(source: Source) -> String {
    format!("Source ajoutée : {}", libelle(&source))
}

/// Champ de renommage en place : `Some(true)` validé (Entrée ou « Valider »), `Some(false)`
/// annulé (Échap ou « Annuler »), `None` en cours. `focus` : le champ prend le focus une fois.
fn champ_renommage(ui: &mut egui::Ui, saisie: &mut String, focus: &mut bool) -> Option<bool> {
    let mut issue = None;
    ui.horizontal(|ui| {
        let reponse = ui.add(
            egui::TextEdit::singleline(saisie)
                .id(egui::Id::new("renommer_source"))
                .char_limit(LONGUEUR_NOM)
                .desired_width(260.0),
        );
        if std::mem::take(focus) {
            reponse.request_focus();
        }
        let (entree, echap) =
            ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
        if echap {
            issue = Some(false);
        } else if reponse.lost_focus() && entree {
            issue = Some(true);
        }
        if ui.button("Valider").clicked() {
            issue = Some(true);
        }
        if ui.button("Annuler").clicked() {
            issue = Some(false);
        }
    });
    issue
}

/// Ce que l'écran des sources demande à cette image.
enum ActionSources {
    Synchroniser(Source),
    /// Source et nom saisi (pas encore nettoyé).
    Renommer(String, String),
    Retirer(String),
    Ajouter,
    /// Code ou phrase saisis pour une source déjà déclarée (D-057).
    Ressaisir(Source, Zeroizing<String>),
    Adb,
    Verifier,
    Parcourir,
    Intervalle(u32),
}
