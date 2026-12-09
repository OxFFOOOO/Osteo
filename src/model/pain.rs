//! La douleur notée pendant une séance (carte « Douleur »).
//!
//! Deux échelles, au choix du praticien :
//! - l'**EN** (échelle numérique, 0 à 10), au repos et en mouvement ;
//! - l'**EVS** (échelle verbale simple), cinq mots, pour les patients qui
//!   ne parviennent pas à chiffrer leur douleur.
//!
//! Un mot n'est **jamais** converti en chiffre : ce serait inventer une
//! précision que le patient n'a pas donnée. Les deux échelles se comparent
//! donc chacune avec elle-même, d'une séance à l'autre.
//!
//! S'y ajoute l'impression globale de changement (« depuis la dernière
//! séance, votre état est… »), en sept niveaux.
//!
//! Sources des seuils : intensité, Serlin 1995 (Pain 61:277) ; changement
//! important, Farrar 2001 (Pain 94:149) ; impression de changement, Hurst et
//! Bolton 2004 (JMPT 27:26) ; âge minimal de l'EN, von Baeyer 2009
//! (Pain 143:223).

use chrono::{NaiveDate, NaiveDateTime};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};

/// Le début de la ligne consignée dans l'anamnèse.
pub const LOG_PREFIX: &str = "Douleur : ";

/// La valeur la plus haute de l'EN.
pub const EN_MAX: u8 = 10;

/// L'échelle affichée dans la carte (un choix d'affichage, pas une donnée
/// clinique : les deux échelles peuvent être remplies).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scale {
    #[default]
    En,
    Evs,
}

/// Les deux lignes de l'EN.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnLine {
    Rest,
    Movement,
}

impl EnLine {
    pub const ALL: [EnLine; 2] = [EnLine::Rest, EnLine::Movement];

    pub fn label(self) -> &'static str {
        match self {
            EnLine::Rest => "Au repos",
            EnLine::Movement => "En mouvement",
        }
    }

    /// Le mot employé dans la ligne consignée.
    fn log_word(self) -> &'static str {
        match self {
            EnLine::Rest => "repos",
            EnLine::Movement => "mouvement",
        }
    }
}

/// Les cinq mots de l'EVS, du plus faible au plus fort.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verbal {
    Absente,
    Faible,
    Moderee,
    Intense,
    ExtremementIntense,
}

impl Verbal {
    pub const ALL: [Verbal; 5] = [
        Verbal::Absente,
        Verbal::Faible,
        Verbal::Moderee,
        Verbal::Intense,
        Verbal::ExtremementIntense,
    ];

    /// Le mot, en minuscules : il complète « Aujourd'hui, votre douleur
    /// est… ».
    pub fn label(self) -> &'static str {
        match self {
            Verbal::Absente => "absente",
            Verbal::Faible => "faible",
            Verbal::Moderee => "modérée",
            Verbal::Intense => "intense",
            Verbal::ExtremementIntense => "extrêmement intense",
        }
    }

    /// Le rang du mot dans la liste : sert seulement à compter des niveaux
    /// d'écart, jamais affiché comme une note.
    fn rank(self) -> i8 {
        Verbal::ALL.iter().position(|&v| v == self).unwrap_or(0) as i8
    }
}

/// L'impression globale de changement, de la meilleure à la pire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Change {
    TresNettementAmeliore,
    NettementAmeliore,
    LegerementAmeliore,
    Inchange,
    LegerementAggrave,
    NettementAggrave,
    TresNettementAggrave,
}

impl Change {
    pub const ALL: [Change; 7] = [
        Change::TresNettementAmeliore,
        Change::NettementAmeliore,
        Change::LegerementAmeliore,
        Change::Inchange,
        Change::LegerementAggrave,
        Change::NettementAggrave,
        Change::TresNettementAggrave,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Change::TresNettementAmeliore => "très nettement amélioré",
            Change::NettementAmeliore => "nettement amélioré",
            Change::LegerementAmeliore => "légèrement amélioré",
            Change::Inchange => "inchangé",
            Change::LegerementAggrave => "légèrement aggravé",
            Change::NettementAggrave => "nettement aggravé",
            Change::TresNettementAggrave => "très nettement aggravé",
        }
    }

    /// « Nettement amélioré » et au-delà : amélioration cliniquement
    /// importante (Hurst et Bolton 2004).
    pub fn important_improvement(self) -> bool {
        matches!(
            self,
            Change::TresNettementAmeliore | Change::NettementAmeliore
        )
    }
}

/// L'intensité d'une valeur de l'EN (Serlin 1995).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intensity {
    Aucune,
    Legere,
    Moderee,
    Severe,
}

impl Intensity {
    pub fn of(value: u8) -> Self {
        match value {
            0 => Intensity::Aucune,
            1..=4 => Intensity::Legere,
            5..=6 => Intensity::Moderee,
            _ => Intensity::Severe,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Intensity::Aucune => "aucune",
            Intensity::Legere => "légère",
            Intensity::Moderee => "modérée",
            Intensity::Severe => "sévère",
        }
    }
}

/// La douleur notée pendant une séance. Tout est facultatif.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PainRecord {
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub rest: Option<u8>,
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub movement: Option<u8>,
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub verbal: Option<Verbal>,
    #[serde(
        default,
        deserialize_with = "lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub change: Option<Change>,
    #[serde(default, deserialize_with = "lenient_or_default")]
    pub scale: Scale,
}

/// Une valeur illisible (code inconnu, nombre hors limites) devient `None`
/// au lieu de faire échouer toute la lecture.
fn lenient<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let value = Option::<serde_json::Value>::deserialize(d)?;
    Ok(value.and_then(|v| serde_json::from_value(v).ok()))
}

fn lenient_or_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned + Default,
{
    Ok(lenient(d)?.unwrap_or_default())
}

impl PainRecord {
    /// Rien de noté (l'onglet affiché ne compte pas).
    pub fn is_empty(&self) -> bool {
        self.rest.is_none()
            && self.movement.is_none()
            && self.verbal.is_none()
            && self.change.is_none()
    }

    /// L'échelle réellement employée : l'EVS si seuls des mots sont notés,
    /// sinon l'onglet affiché ou l'EN.
    pub fn scale_used(&self) -> Scale {
        let en = self.rest.is_some() || self.movement.is_some();
        match (en, self.verbal.is_some()) {
            (false, true) => Scale::Evs,
            (true, false) => Scale::En,
            _ => self.scale,
        }
    }

    pub fn en(&self, line: EnLine) -> Option<u8> {
        match line {
            EnLine::Rest => self.rest,
            EnLine::Movement => self.movement,
        }
    }

    /// Choisit une valeur ; la même une seconde fois l'efface. Une valeur
    /// au-delà de 10 est ignorée.
    pub fn toggle_en(&mut self, line: EnLine, value: u8) {
        if value > EN_MAX {
            return;
        }
        let slot = match line {
            EnLine::Rest => &mut self.rest,
            EnLine::Movement => &mut self.movement,
        };
        *slot = if *slot == Some(value) {
            None
        } else {
            Some(value)
        };
    }

    pub fn toggle_verbal(&mut self, verbal: Verbal) {
        self.verbal = if self.verbal == Some(verbal) {
            None
        } else {
            Some(verbal)
        };
    }

    pub fn toggle_change(&mut self, change: Change) {
        self.change = if self.change == Some(change) {
            None
        } else {
            Some(change)
        };
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// Relit le JSON ; absent ou illisible : rien de noté.
    pub fn from_json(json: Option<&str>) -> Self {
        let mut record: Self = json
            .and_then(|j| serde_json::from_str(j).ok())
            .unwrap_or_default();
        record.rest = record.rest.filter(|v| *v <= EN_MAX);
        record.movement = record.movement.filter(|v| *v <= EN_MAX);
        record
    }
}

/// La pastille d'en-tête : « EN 3 / 5 », « EVS intense », « EN 3 / – · EVS
/// modérée » ou « Non notée ».
pub fn summary(record: &PainRecord) -> String {
    let show = |v: Option<u8>| v.map_or("–".to_string(), |v| v.to_string());
    let mut parts = Vec::new();
    if record.rest.is_some() || record.movement.is_some() {
        parts.push(format!(
            "EN {} / {}",
            show(record.rest),
            show(record.movement)
        ));
    }
    if let Some(v) = record.verbal {
        parts.push(format!("EVS {}", v.label()));
    }
    if parts.is_empty() {
        "Non notée".to_string()
    } else {
        parts.join(" · ")
    }
}

/// La ligne à consigner dans l'anamnèse (voir
/// `specs/013-pain-card/contracts/log-line.md`) ; `None` si rien n'est noté.
pub fn log_line(record: &PainRecord) -> Option<String> {
    let en: Vec<String> = EnLine::ALL
        .iter()
        .filter_map(|&line| {
            record
                .en(line)
                .map(|v| format!("{} {v}/10", line.log_word()))
        })
        .collect();
    let mut measures = Vec::new();
    if !en.is_empty() {
        measures.push(format!("EN {}", en.join(", ")));
    }
    if let Some(v) = record.verbal {
        measures.push(format!("EVS {}", v.label()));
    }
    let change = record.change.map(Change::label);
    match (measures.is_empty(), change) {
        (true, None) => None,
        (true, Some(c)) => Some(format!("{LOG_PREFIX}impression de changement : {c}.")),
        (false, None) => Some(format!("{LOG_PREFIX}{}.", measures.join(" ; "))),
        (false, Some(c)) => Some(format!(
            "{LOG_PREFIX}{}. Impression de changement : {c}.",
            measures.join(" ; ")
        )),
    }
}

/// Le qualificatif d'une évolution de l'EN.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    AmeliorationNette,
    AggravationNette,
    PasDeChangementImportant,
}

impl Verdict {
    pub fn label(self) -> &'static str {
        match self {
            Verdict::AmeliorationNette => "amélioration nette",
            Verdict::AggravationNette => "aggravation nette",
            Verdict::PasDeChangementImportant => "pas de changement important",
        }
    }
}

/// L'évolution d'une ligne de l'EN entre deux séances.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnEvolution {
    /// Négatif : moins de douleur.
    pub delta: i8,
    pub verdict: Verdict,
}

/// Changement important : au moins 2 points ou 30 % de la valeur
/// précédente (Farrar 2001, établi pour l'amélioration et appliqué de même
/// à l'aggravation). Valeur précédente à 0 : seul le seuil des 2 points.
pub fn en_evolution(before: u8, now: u8) -> EnEvolution {
    let delta = now as i8 - before as i8;
    let gap = delta.unsigned_abs() as u32;
    let important = gap >= 2 || (before > 0 && gap * 10 >= 3 * before as u32);
    let verdict = match (important, delta < 0) {
        (false, _) => Verdict::PasDeChangementImportant,
        (true, true) => Verdict::AmeliorationNette,
        (true, false) => Verdict::AggravationNette,
    };
    EnEvolution { delta, verdict }
}

/// L'écart en niveaux entre deux mots de l'EVS (négatif : moins de
/// douleur). Aucun seuil d'importance : il n'en existe pas de validé.
pub fn verbal_evolution(before: Verbal, now: Verbal) -> i8 {
    now.rank() - before.rank()
}

/// « un niveau de moins », « 2 niveaux de plus », « même niveau ».
pub fn levels_text(delta: i8) -> String {
    let n = delta.unsigned_abs();
    let unit = if n == 1 {
        "un niveau".to_string()
    } else {
        format!("{n} niveaux")
    };
    match delta {
        0 => "même niveau".to_string(),
        d if d < 0 => format!("{unit} de moins"),
        _ => format!("{unit} de plus"),
    }
}

/// La douleur notée à la séance précédente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviousPain {
    pub date: NaiveDate,
    pub reason: String,
    pub pain: PainRecord,
}

/// Parmi les consultations du patient `(id, date, motif, douleur)`, la plus
/// récente jusqu'à `before` (inclus : deux séances le même instant restent
/// distinctes par leur id) dont la douleur est notée, hors la consultation
/// ouverte (`current`).
pub fn previous<'a, I>(
    consultations: I,
    current: Option<i64>,
    before: NaiveDateTime,
) -> Option<PreviousPain>
where
    I: IntoIterator<Item = (Option<i64>, NaiveDateTime, &'a str, &'a PainRecord)>,
{
    consultations
        .into_iter()
        .filter(|(id, date, _, pain)| {
            (current.is_none() || *id != current) && *date <= before && !pain.is_empty()
        })
        // À égalité de date, la plus récemment créée (id le plus grand).
        .max_by_key(|(id, date, _, _)| (*date, *id))
        .map(|(_, date, reason, pain)| PreviousPain {
            date: date.date(),
            reason: reason.to_string(),
            pain: pain.clone(),
        })
}

/// La mention à afficher selon l'âge du patient, en mois, à la date de la
/// séance (von Baeyer 2009 : EN fiable à partir d'environ 8 ans).
pub fn age_note(months: Option<u32>) -> Option<&'static str> {
    match months? {
        0..48 => Some("EN et EVS non adaptées avant 4 ans (grille d'observation non incluse)."),
        48..96 => Some("EN peu fiable avant 8 ans : préférer les mots."),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn en(rest: Option<u8>, movement: Option<u8>) -> PainRecord {
        PainRecord {
            rest,
            movement,
            ..PainRecord::default()
        }
    }

    #[test]
    fn intensite_selon_serlin() {
        let labels: Vec<&str> = [0, 1, 4, 5, 6, 7, 10]
            .map(|v| Intensity::of(v).label())
            .to_vec();
        assert_eq!(
            labels,
            [
                "aucune",
                "légère",
                "légère",
                "modérée",
                "modérée",
                "sévère",
                "sévère"
            ]
        );
    }

    #[test]
    fn un_second_clic_efface() {
        let mut p = PainRecord::default();
        p.toggle_en(EnLine::Rest, 3);
        assert_eq!(p.rest, Some(3));
        p.toggle_en(EnLine::Rest, 4);
        assert_eq!(p.rest, Some(4));
        p.toggle_en(EnLine::Rest, 4);
        assert_eq!(p.rest, None);
        p.toggle_en(EnLine::Movement, 11);
        assert_eq!(p.movement, None, "au-delà de 10 : ignoré");
        p.toggle_verbal(Verbal::Intense);
        p.toggle_verbal(Verbal::Intense);
        assert_eq!(p.verbal, None);
        p.toggle_change(Change::Inchange);
        assert_eq!(p.change, Some(Change::Inchange));
    }

    #[test]
    fn vide_meme_si_l_onglet_change() {
        let p = PainRecord {
            scale: Scale::Evs,
            ..PainRecord::default()
        };
        assert!(p.is_empty());
        assert!(!en(Some(0), None).is_empty(), "0 est une valeur notée");
    }

    #[test]
    fn aller_retour_json() {
        let p = PainRecord {
            rest: Some(3),
            movement: Some(0),
            verbal: Some(Verbal::ExtremementIntense),
            change: Some(Change::NettementAmeliore),
            scale: Scale::Evs,
        };
        assert_eq!(PainRecord::from_json(Some(&p.to_json())), p);
        assert!(p.to_json().contains("\"extremement_intense\""));
    }

    #[test]
    fn json_absent_abime_ou_inconnu() {
        assert!(PainRecord::from_json(None).is_empty());
        assert!(PainRecord::from_json(Some("pas du json")).is_empty());
        let p = PainRecord::from_json(Some(
            r#"{"rest":11,"movement":300,"verbal":"insupportable","change":"inchange","scale":"autre","futur":1}"#,
        ));
        assert_eq!(p.rest, None);
        assert_eq!(p.movement, None);
        assert_eq!(p.verbal, None);
        assert_eq!(p.change, Some(Change::Inchange));
        assert_eq!(p.scale, Scale::En);
    }

    // ── Ligne consignée : contracts/log-line.md ──

    #[test]
    fn lignes_du_contrat() {
        let cases = [
            (
                en(Some(3), Some(5)),
                "Douleur : EN repos 3/10, mouvement 5/10.",
            ),
            (en(None, Some(5)), "Douleur : EN mouvement 5/10."),
            (
                PainRecord {
                    verbal: Some(Verbal::Intense),
                    ..PainRecord::default()
                },
                "Douleur : EVS intense.",
            ),
            (
                PainRecord {
                    rest: Some(3),
                    verbal: Some(Verbal::Moderee),
                    ..PainRecord::default()
                },
                "Douleur : EN repos 3/10 ; EVS modérée.",
            ),
            (
                PainRecord {
                    movement: Some(4),
                    change: Some(Change::NettementAmeliore),
                    ..PainRecord::default()
                },
                "Douleur : EN mouvement 4/10. Impression de changement : nettement amélioré.",
            ),
            (
                PainRecord {
                    change: Some(Change::Inchange),
                    ..PainRecord::default()
                },
                "Douleur : impression de changement : inchangé.",
            ),
        ];
        for (record, line) in cases {
            assert_eq!(log_line(&record).as_deref(), Some(line));
            assert!(line.starts_with(LOG_PREFIX));
        }
        assert_eq!(log_line(&PainRecord::default()), None);
    }

    #[test]
    fn les_mots_ne_donnent_aucun_chiffre() {
        for v in Verbal::ALL {
            let p = PainRecord {
                verbal: Some(v),
                ..PainRecord::default()
            };
            let texts = [log_line(&p).unwrap(), summary(&p)];
            for t in texts {
                assert!(!t.chars().any(|c| c.is_ascii_digit()), "{t}");
            }
        }
    }

    #[test]
    fn pastille() {
        assert_eq!(summary(&PainRecord::default()), "Non notée");
        assert_eq!(summary(&en(Some(3), Some(5))), "EN 3 / 5");
        assert_eq!(summary(&en(None, Some(5))), "EN – / 5");
        let p = PainRecord {
            rest: Some(3),
            verbal: Some(Verbal::Moderee),
            ..PainRecord::default()
        };
        assert_eq!(summary(&p), "EN 3 / – · EVS modérée");
    }

    // ── Évolution ──

    #[test]
    fn seuils_de_farrar() {
        use Verdict::*;
        let cases = [
            (7, 4, -3, AmeliorationNette),
            (5, 4, -1, PasDeChangementImportant),
            (3, 2, -1, AmeliorationNette), // 33 %
            (0, 1, 1, PasDeChangementImportant),
            (0, 2, 2, AggravationNette),
            (1, 0, -1, AmeliorationNette), // 100 %
            (4, 6, 2, AggravationNette),
            (10, 9, -1, PasDeChangementImportant),
            (6, 6, 0, PasDeChangementImportant),
        ];
        for (before, now, delta, verdict) in cases {
            let e = en_evolution(before, now);
            assert_eq!((e.delta, e.verdict), (delta, verdict), "{before} → {now}");
        }
    }

    #[test]
    fn evolution_en_niveaux() {
        assert_eq!(verbal_evolution(Verbal::Intense, Verbal::Moderee), -1);
        assert_eq!(
            verbal_evolution(Verbal::Faible, Verbal::ExtremementIntense),
            3
        );
        assert_eq!(levels_text(-1), "un niveau de moins");
        assert_eq!(levels_text(2), "2 niveaux de plus");
        assert_eq!(levels_text(0), "même niveau");
    }

    #[test]
    fn seance_precedente() {
        let d = |day: u32| {
            NaiveDate::from_ymd_opt(2026, 10, day)
                .unwrap()
                .and_hms_opt(9, 0, 0)
                .unwrap()
        };
        let vide = PainRecord::default();
        let ancienne = en(None, Some(7));
        let recente = en(Some(2), None);
        let ouverte = en(Some(1), None);
        let future = en(Some(9), None);
        let list = vec![
            (Some(1), d(1), "Lombalgie", &ancienne),
            (Some(2), d(5), "Cervicalgie", &recente),
            (Some(3), d(8), "Bilan", &vide),
            (Some(4), d(10), "Lombalgie", &ouverte),
            (Some(5), d(20), "Lombalgie", &future),
        ];
        let p = previous(list.clone(), Some(4), d(10)).unwrap();
        assert_eq!(p.date, d(5).date());
        assert_eq!(p.reason, "Cervicalgie");
        assert_eq!(p.pain, recente);
        assert_eq!(previous(list, Some(1), d(1)), None);
    }

    #[test]
    fn mention_selon_l_age() {
        assert_eq!(age_note(None), None);
        assert!(age_note(Some(0)).unwrap().contains("4 ans"));
        assert!(age_note(Some(47)).unwrap().contains("4 ans"));
        assert!(age_note(Some(48)).unwrap().contains("8 ans"));
        assert!(age_note(Some(95)).unwrap().contains("8 ans"));
        assert_eq!(age_note(Some(96)), None);
    }

    #[test]
    fn impression_importante() {
        let important: Vec<bool> = Change::ALL.map(Change::important_improvement).to_vec();
        assert_eq!(important, [true, true, false, false, false, false, false]);
    }
}
