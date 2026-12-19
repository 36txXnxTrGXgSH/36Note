//! Dates des éléments (epoch ms) : calendrier grégorien et fuseaux, sans dépendance.
//!
//! La bibliothèque standard ne connaît pas l'heure locale ; les fuseaux utiles sont donc décrits
//! ici. [`Fuseau::EuropeCentrale`] suit la règle de l'Union européenne en vigueur depuis 1996
//! (heure d'été du dernier dimanche de mars, 1 h UTC, au dernier dimanche d'octobre, 1 h UTC) :
//! c'est le fuseau `Europe/Paris` des vecteurs Android. [`Fuseau::Windows`] applique la règle
//! du fuseau réglé sur le poste (structure `TIME_ZONE_INFORMATION` de Windows, lue par
//! l'application) : c'est celui de l'affichage (FR-093).

const MS_PAR_JOUR: i64 = 86_400_000;
const MS_PAR_HEURE: i64 = 3_600_000;

/// Fuseau horaire d'affichage d'une date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Fuseau {
    /// Temps universel.
    Utc,
    /// Décalage fixe, en minutes, par rapport au temps universel.
    Decalage(i32),
    /// Heure d'Europe centrale (Paris, Bruxelles, Berlin…) : UTC+1, UTC+2 en été.
    #[default]
    EuropeCentrale,
    /// Règle du fuseau du poste Windows (`TIME_ZONE_INFORMATION`).
    Windows(RegleWindows),
}

/// Jour de bascule d'une règle Windows (`SYSTEMTIME` en forme « jour du mois », `wYear` = 0) :
/// la `semaine`-ième occurrence (1 à 5, 5 = la dernière) du `jour_semaine` (0 = dimanche) du
/// `mois`, à `heure`:`minute` en heure locale **d'avant** la bascule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BasculeWindows {
    pub mois: u32,
    pub semaine: u32,
    pub jour_semaine: u32,
    pub heure: u32,
    pub minute: u32,
}

impl BasculeWindows {
    /// Instant UTC (epoch ms) de la bascule pendant l'année `annee`, l'heure locale d'avant
    /// la bascule valant UTC − `biais_avant_min` minutes.
    fn instant(self, annee: i64, biais_avant_min: i32) -> i64 {
        let premier = jours_depuis_civil(annee, self.mois, 1);
        // Le 1970-01-01 était un jeudi : (jours + 4) mod 7 vaut 0 le dimanche.
        let decalage = (i64::from(self.jour_semaine) - (premier + 4)).rem_euclid(7);
        let mut jour = premier + decalage + 7 * (i64::from(self.semaine.clamp(1, 5)) - 1);
        while jour > premier && date_civile(jour).1 != self.mois {
            jour -= 7;
        }
        jour * MS_PAR_JOUR
            + i64::from(self.heure) * MS_PAR_HEURE
            + i64::from(self.minute) * 60_000
            + i64::from(biais_avant_min) * 60_000
    }
}

/// Règle d'un fuseau Windows : UTC = heure locale + `biais` + `biais_standard` (ou
/// `biais_ete` pendant l'heure d'été), en minutes. Sans bascules, pas d'heure d'été.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegleWindows {
    pub biais: i32,
    pub biais_standard: i32,
    pub biais_ete: i32,
    /// Début de l'heure standard (fin de l'heure d'été).
    pub debut_standard: Option<BasculeWindows>,
    /// Début de l'heure d'été.
    pub debut_ete: Option<BasculeWindows>,
}

impl RegleWindows {
    /// Décalage (heure locale − UTC) en millisecondes à l'instant `epoch_ms`.
    fn decalage_ms(self, epoch_ms: i64) -> i64 {
        let standard = self.biais + self.biais_standard;
        let ete = self.biais + self.biais_ete;
        let en_ete = match (self.debut_ete, self.debut_standard) {
            (Some(e), Some(s)) if e.mois != 0 && s.mois != 0 => {
                let (annee, _, _) = date_civile(epoch_ms.div_euclid(MS_PAR_JOUR));
                let debut = e.instant(annee, standard);
                let fin = s.instant(annee, ete);
                if debut < fin {
                    (debut..fin).contains(&epoch_ms)
                } else {
                    // Hémisphère sud : l'heure d'été chevauche le changement d'année.
                    epoch_ms >= debut || epoch_ms < fin
                }
            }
            _ => false,
        };
        -i64::from(if en_ete { ete } else { standard }) * 60_000
    }
}

impl Fuseau {
    /// Décalage par rapport au temps universel, en millisecondes, à l'instant `epoch_ms`.
    pub fn decalage_ms(self, epoch_ms: i64) -> i64 {
        match self {
            Self::Utc => 0,
            Self::Decalage(minutes) => i64::from(minutes) * 60_000,
            Self::EuropeCentrale => {
                let (annee, _, _) = date_civile(epoch_ms.div_euclid(MS_PAR_JOUR));
                let debut = dernier_dimanche(annee, 3) * MS_PAR_JOUR + MS_PAR_HEURE;
                let fin = dernier_dimanche(annee, 10) * MS_PAR_JOUR + MS_PAR_HEURE;
                if (debut..fin).contains(&epoch_ms) {
                    2 * MS_PAR_HEURE
                } else {
                    MS_PAR_HEURE
                }
            }
            Self::Windows(regle) => regle.decalage_ms(epoch_ms),
        }
    }
}

/// Date et heure locales d'un instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateLocale {
    pub annee: i64,
    pub mois: u32,
    pub jour: u32,
    pub heure: u32,
    pub minute: u32,
    pub seconde: u32,
    pub milliseconde: u32,
}

impl DateLocale {
    /// L'instant `epoch_ms` vu dans `fuseau`.
    pub fn depuis_epoch_ms(epoch_ms: i64, fuseau: Fuseau) -> Self {
        let local = epoch_ms + fuseau.decalage_ms(epoch_ms);
        let (annee, mois, jour) = date_civile(local.div_euclid(MS_PAR_JOUR));
        let dans_le_jour = local.rem_euclid(MS_PAR_JOUR);
        let partie =
            |diviseur: i64, modulo: i64| u32::try_from((dans_le_jour / diviseur) % modulo).unwrap_or(0);
        Self {
            annee,
            mois,
            jour,
            heure: partie(MS_PAR_HEURE, 24),
            minute: partie(60_000, 60),
            seconde: partie(1000, 60),
            milliseconde: partie(1, 1000),
        }
    }

    /// `jj/MM/aaaa HH:mm`, comme `SimpleDateFormat("dd/MM/yyyy HH:mm", Locale.FRANCE)`.
    pub fn jour_et_heure(&self) -> String {
        format!(
            "{:02}/{:02}/{:04} {:02}:{:02}",
            self.jour, self.mois, self.annee, self.heure, self.minute
        )
    }
}

/// Jour, mois, année du calendrier grégorien pour `jours` depuis le 1970-01-01 (algorithme
/// `civil_from_days` de Howard Hinnant).
pub fn date_civile(jours: i64) -> (i64, u32, u32) {
    let z = jours + 719_468;
    let ere = z.div_euclid(146_097);
    let jour_de_l_ere = z.rem_euclid(146_097);
    let annee_de_l_ere =
        (jour_de_l_ere - jour_de_l_ere / 1460 + jour_de_l_ere / 36_524 - jour_de_l_ere / 146_096) / 365;
    let jour_de_l_annee = jour_de_l_ere - (365 * annee_de_l_ere + annee_de_l_ere / 4 - annee_de_l_ere / 100);
    let mp = (5 * jour_de_l_annee + 2) / 153;
    let jour = jour_de_l_annee - (153 * mp + 2) / 5 + 1;
    let mois = if mp < 10 { mp + 3 } else { mp - 9 };
    let annee = annee_de_l_ere + ere * 400 + i64::from(mois <= 2);
    (
        annee,
        u32::try_from(mois).unwrap_or(1),
        u32::try_from(jour).unwrap_or(1),
    )
}

/// Jours depuis le 1970-01-01 pour une date du calendrier grégorien (`days_from_civil`).
pub fn jours_depuis_civil(annee: i64, mois: u32, jour: u32) -> i64 {
    let (mois, jour) = (i64::from(mois), i64::from(jour));
    let annee = if mois <= 2 { annee - 1 } else { annee };
    let ere = annee.div_euclid(400);
    let annee_de_l_ere = annee.rem_euclid(400);
    let mp = if mois > 2 { mois - 3 } else { mois + 9 };
    let jour_de_l_annee = (153 * mp + 2) / 5 + jour - 1;
    let jour_de_l_ere = annee_de_l_ere * 365 + annee_de_l_ere / 4 - annee_de_l_ere / 100 + jour_de_l_annee;
    ere * 146_097 + jour_de_l_ere - 719_468
}

/// Jour (depuis le 1970-01-01) du dernier dimanche du mois.
fn dernier_dimanche(annee: i64, mois: u32) -> i64 {
    let premier_du_suivant = if mois == 12 {
        jours_depuis_civil(annee + 1, 1, 1)
    } else {
        jours_depuis_civil(annee, mois + 1, 1)
    };
    let dernier = premier_du_suivant - 1;
    // Le 1970-01-01 était un jeudi : (jours + 4) mod 7 vaut 0 le dimanche.
    dernier - (dernier + 4).rem_euclid(7)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendrier() {
        assert_eq!(date_civile(0), (1970, 1, 1));
        assert_eq!(date_civile(11_016), (2000, 2, 29));
        assert_eq!(date_civile(20_800), (2026, 12, 13));
        assert_eq!(date_civile(-1), (1969, 12, 31));
        for jours in [-800_000, -1, 0, 59, 11_016, 20_800, 100_000] {
            let (a, m, j) = date_civile(jours);
            assert_eq!(jours_depuis_civil(a, m, j), jours);
        }
    }

    #[test]
    fn derniers_dimanches() {
        // 2025 : heure d'été du 30 mars au 26 octobre ; 2026 : du 29 mars au 25 octobre.
        assert_eq!(date_civile(dernier_dimanche(2025, 3)), (2025, 3, 30));
        assert_eq!(date_civile(dernier_dimanche(2025, 10)), (2025, 10, 26));
        assert_eq!(date_civile(dernier_dimanche(2026, 3)), (2026, 3, 29));
        assert_eq!(date_civile(dernier_dimanche(2026, 10)), (2026, 10, 25));
        assert_eq!(date_civile(dernier_dimanche(2024, 12)), (2024, 12, 29));
    }

    #[test]
    fn heure_d_europe_centrale() {
        let paris = |ms| DateLocale::depuis_epoch_ms(ms, Fuseau::EuropeCentrale).jour_et_heure();
        // 2025-01-15 13:00 UTC → 14:00 (hiver) ; 2025-07-15 09:00 UTC → 11:00 (été).
        assert_eq!(paris(1_736_946_000_000), "15/01/2025 14:00");
        assert_eq!(paris(1_752_570_000_000), "15/07/2025 11:00");
        // Bascules : 2025-03-30 00:59:59 UTC encore en hiver, 01:00 UTC en été.
        let bascule = jours_depuis_civil(2025, 3, 30) * MS_PAR_JOUR + MS_PAR_HEURE;
        assert_eq!(paris(bascule - 60_000), "30/03/2025 01:59");
        assert_eq!(paris(bascule), "30/03/2025 03:00");
        let retour = jours_depuis_civil(2025, 10, 26) * MS_PAR_JOUR + MS_PAR_HEURE;
        assert_eq!(paris(retour - 60_000), "26/10/2025 02:59");
        assert_eq!(paris(retour), "26/10/2025 02:00");
    }

    /// Règle Windows de « Romance Standard Time » (Paris) : mêmes heures qu'`EuropeCentrale`.
    fn regle_paris() -> RegleWindows {
        let bascule = |mois, heure| BasculeWindows {
            mois,
            semaine: 5,
            jour_semaine: 0,
            heure,
            minute: 0,
        };
        RegleWindows {
            biais: -60,
            biais_standard: 0,
            biais_ete: -60,
            debut_standard: Some(bascule(10, 3)),
            debut_ete: Some(bascule(3, 2)),
        }
    }

    #[test]
    fn regle_windows_de_paris_egale_l_europe_centrale() {
        let paris = Fuseau::Windows(regle_paris());
        // Tous les quarts d'heure autour des bascules de 2025 à 2027, et chaque jour à midi.
        for annee in 2025..=2027 {
            for jour in [dernier_dimanche(annee, 3), dernier_dimanche(annee, 10)] {
                let base = jour * MS_PAR_JOUR;
                for quart in -8..16 {
                    let t = base + quart * 15 * 60_000;
                    assert_eq!(
                        paris.decalage_ms(t),
                        Fuseau::EuropeCentrale.decalage_ms(t),
                        "{annee} {t}"
                    );
                }
            }
            let debut = jours_depuis_civil(annee, 1, 1);
            for j in 0..365 {
                let t = (debut + j) * MS_PAR_JOUR + 12 * MS_PAR_HEURE;
                assert_eq!(paris.decalage_ms(t), Fuseau::EuropeCentrale.decalage_ms(t));
            }
        }
    }

    #[test]
    fn regles_windows_d_ailleurs() {
        // New York : UTC−5, UTC−4 du 2e dimanche de mars (2 h) au 1er dimanche de novembre (2 h).
        let new_york = Fuseau::Windows(RegleWindows {
            biais: 300,
            biais_standard: 0,
            biais_ete: -60,
            debut_standard: Some(BasculeWindows {
                mois: 11,
                semaine: 1,
                jour_semaine: 0,
                heure: 2,
                minute: 0,
            }),
            debut_ete: Some(BasculeWindows {
                mois: 3,
                semaine: 2,
                jour_semaine: 0,
                heure: 2,
                minute: 0,
            }),
        });
        let heure = |ms| DateLocale::depuis_epoch_ms(ms, new_york).jour_et_heure();
        // 2026 : 8 mars 07:00 UTC et 1er novembre 06:00 UTC.
        let ete = jours_depuis_civil(2026, 3, 8) * MS_PAR_JOUR + 7 * MS_PAR_HEURE;
        assert_eq!(heure(ete - 60_000), "08/03/2026 01:59");
        assert_eq!(heure(ete), "08/03/2026 03:00");
        let hiver = jours_depuis_civil(2026, 11, 1) * MS_PAR_JOUR + 6 * MS_PAR_HEURE;
        assert_eq!(heure(hiver - 60_000), "01/11/2026 01:59");
        assert_eq!(heure(hiver), "01/11/2026 01:00");
        // Sydney : UTC+10, UTC+11 du 1er dimanche d'octobre au 1er dimanche d'avril (été austral).
        let sydney = Fuseau::Windows(RegleWindows {
            biais: -600,
            biais_standard: 0,
            biais_ete: -60,
            debut_standard: Some(BasculeWindows {
                mois: 4,
                semaine: 1,
                jour_semaine: 0,
                heure: 3,
                minute: 0,
            }),
            debut_ete: Some(BasculeWindows {
                mois: 10,
                semaine: 1,
                jour_semaine: 0,
                heure: 2,
                minute: 0,
            }),
        });
        let midi = |a, m, j| jours_depuis_civil(a, m, j) * MS_PAR_JOUR;
        assert_eq!(sydney.decalage_ms(midi(2026, 1, 15)), 11 * MS_PAR_HEURE);
        assert_eq!(sydney.decalage_ms(midi(2026, 7, 15)), 10 * MS_PAR_HEURE);
        assert_eq!(sydney.decalage_ms(midi(2026, 12, 15)), 11 * MS_PAR_HEURE);
        // Sans heure d'été (Tokyo) : décalage fixe.
        let tokyo = Fuseau::Windows(RegleWindows {
            biais: -540,
            biais_standard: 0,
            biais_ete: 0,
            debut_standard: None,
            debut_ete: None,
        });
        assert_eq!(tokyo.decalage_ms(midi(2026, 7, 15)), 9 * MS_PAR_HEURE);
    }

    #[test]
    fn autres_fuseaux() {
        let d = DateLocale::depuis_epoch_ms(1_765_631_130_042, Fuseau::Utc);
        assert_eq!(
            (
                d.annee,
                d.mois,
                d.jour,
                d.heure,
                d.minute,
                d.seconde,
                d.milliseconde
            ),
            (2025, 12, 13, 13, 5, 30, 42)
        );
        let d = DateLocale::depuis_epoch_ms(1_765_631_130_042, Fuseau::Decalage(-300));
        assert_eq!(d.jour_et_heure(), "13/12/2025 08:05");
        let d = DateLocale::depuis_epoch_ms(-1, Fuseau::Utc);
        assert_eq!(d.jour_et_heure(), "31/12/1969 23:59");
    }
}
