//! Les drapeaux psychosociaux d'une consultation (orange, jaune, bleu, noir)
//! et la courte liste de drapeaux rouges généraux, utilisée quand aucun
//! modèle à drapeaux rouges n'est appliqué.
//!
//! Le catalogue des signes est fixe (dans le code). Ce que l'on enregistre
//! avec la consultation, c'est seulement l'état de la revue (`FlagReview`) :
//! les codes des signes cochés et les couleurs marquées « Rien de notable ».
//! Les codes sont des textes stables (`"jaune.kinesio"`), jamais des
//! numéros : on peut ainsi reformuler un libellé ou réordonner la liste sans
//! abîmer les consultations déjà enregistrées.

use std::collections::BTreeSet;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use super::template;

/// Les quatre couleurs psychosociales. Le rouge est à part (voir
/// `RED_SIGNS`) : il relève de la sécurité, pas du pronostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FlagColor {
    Orange,
    Jaune,
    Bleu,
    Noir,
}

impl FlagColor {
    pub const ALL: [FlagColor; 4] = [
        FlagColor::Orange,
        FlagColor::Jaune,
        FlagColor::Bleu,
        FlagColor::Noir,
    ];

    /// Le code enregistré (stable).
    pub fn code(self) -> &'static str {
        match self {
            FlagColor::Orange => "orange",
            FlagColor::Jaune => "jaune",
            FlagColor::Bleu => "bleu",
            FlagColor::Noir => "noir",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            FlagColor::Orange => "Orange",
            FlagColor::Jaune => "Jaune",
            FlagColor::Bleu => "Bleu",
            FlagColor::Noir => "Noir",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            FlagColor::Orange => "trouble psychiatrique",
            FlagColor::Jaune => "croyances, émotions, comportements",
            FlagColor::Bleu => "perception du travail",
            FlagColor::Noir => "contexte social et administratif",
        }
    }

    /// La phrase d'aide : que faire si un signe est présent.
    pub fn hint(self) -> &'static str {
        match self {
            FlagColor::Orange => "Si présent : orienter vers le médecin ou un psychiatre.",
            FlagColor::Jaune => "À travailler en séance : éducation, exposition progressive.",
            FlagColor::Bleu => "Vécu du travail par le patient, fondé ou non.",
            FlagColor::Noir => "Freins extérieurs : rarement modifiables en séance.",
        }
    }

    /// Les signes de cette couleur, dans l'ordre d'affichage.
    pub fn signs(self) -> impl Iterator<Item = &'static FlagSign> {
        SIGNS.iter().filter(move |s| s.color == self)
    }
}

/// Un signe à rechercher.
#[derive(Debug, PartialEq, Eq)]
pub struct FlagSign {
    pub code: &'static str,
    pub color: FlagColor,
    pub label: &'static str,
    /// Libellé court, pour la ligne consignée et les raisons des
    /// recommandations (« peur du mouvement »).
    pub short: &'static str,
    /// Les questionnaires (codes du catalogue) que ce signe rend pertinents.
    pub questionnaires: &'static [&'static str],
}

/// Raccourci pour écrire le catalogue : une ligne par signe.
const fn sign(
    code: &'static str,
    color: FlagColor,
    label: &'static str,
    short: &'static str,
    questionnaires: &'static [&'static str],
) -> FlagSign {
    FlagSign {
        code,
        color,
        label,
        short,
        questionnaires,
    }
}

use FlagColor::{Bleu, Jaune, Noir, Orange};

/// Tous les signes psychosociaux (contenu de la maquette).
pub const SIGNS: [FlagSign; 18] = [
    sign(
        "orange.depression",
        Orange,
        "Symptômes dépressifs marqués, idées noires",
        "symptômes dépressifs",
        &["hads"],
    ),
    sign(
        "orange.anxiete",
        Orange,
        "Trouble anxieux, stress post-traumatique",
        "trouble anxieux",
        &["hads"],
    ),
    sign(
        "orange.addiction",
        Orange,
        "Addiction (alcool, médicaments, substances)",
        "addiction",
        &[],
    ),
    sign(
        "orange.personnalite",
        Orange,
        "Trouble de la personnalité connu",
        "trouble de la personnalité",
        &[],
    ),
    sign(
        "jaune.kinesio",
        Jaune,
        "Peur du mouvement, évitement",
        "peur du mouvement",
        &["tsk", "fabq"],
    ),
    sign(
        "jaune.catastrophisme",
        Jaune,
        "Catastrophisme (« ça ne guérira jamais »)",
        "catastrophisme",
        &["pcs"],
    ),
    sign(
        "jaune.lesion",
        Jaune,
        "Croit que douleur = lésion",
        "douleur = lésion",
        &["tsk"],
    ),
    sign(
        "jaune.passif",
        Jaune,
        "Attend uniquement un traitement passif",
        "attente passive",
        &[],
    ),
    sign(
        "jaune.humeur",
        Jaune,
        "Humeur basse, anxiété, retrait social",
        "humeur basse",
        &["hads"],
    ),
    sign(
        "jaune.sommeil",
        Jaune,
        "Sommeil perturbé par la douleur",
        "sommeil",
        &["csi"],
    ),
    sign(
        "bleu.nocif",
        Bleu,
        "Travail perçu comme nocif pour son dos",
        "travail nocif",
        &["fabq", "orebro"],
    ),
    sign(
        "bleu.soutien",
        Bleu,
        "Manque de soutien (collègues, hiérarchie)",
        "manque de soutien",
        &["orebro"],
    ),
    sign(
        "bleu.stress",
        Bleu,
        "Stress, pression au travail",
        "stress au travail",
        &["orebro"],
    ),
    sign(
        "bleu.reprise",
        Bleu,
        "Doute sur sa capacité à reprendre",
        "doute sur la reprise",
        &["orebro", "fabq"],
    ),
    sign(
        "noir.arret",
        Noir,
        "Arrêt de travail en cours ou prolongé",
        "arrêt de travail",
        &["orebro"],
    ),
    sign(
        "noir.litige",
        Noir,
        "Litige, indemnisation, expertise en cours",
        "litige",
        &[],
    ),
    sign(
        "noir.entourage",
        Noir,
        "Entourage surprotecteur ou conflictuel",
        "entourage",
        &[],
    ),
    sign(
        "noir.amenagement",
        Noir,
        "Aucun aménagement de poste possible",
        "pas d'aménagement",
        &[],
    ),
];

/// Un drapeau rouge général (sans modèle de consultation).
#[derive(Debug, PartialEq, Eq)]
pub struct RedSign {
    pub code: &'static str,
    pub label: &'static str,
}

/// La liste générale des signes d'alerte, quand aucun modèle à drapeaux
/// rouges n'est appliqué.
pub const RED_SIGNS: [RedSign; 5] = [
    RedSign {
        code: "rouge.poids",
        label: "Perte de poids inexpliquée",
    },
    RedSign {
        code: "rouge.cancer",
        label: "Antécédent de cancer",
    },
    RedSign {
        code: "rouge.fievre",
        label: "Fièvre, altération de l'état général",
    },
    RedSign {
        code: "rouge.neuro",
        label: "Déficit neurologique, troubles sphinctériens",
    },
    RedSign {
        code: "rouge.trauma",
        label: "Traumatisme important récent",
    },
];

/// La conduite à tenir quand un drapeau rouge général est coché.
/// Le code de la liste rouge générale dans `FlagReview::nothing`.
pub const RED_CODE: &str = "rouge";

pub const RED_HINT: &str = "Si un signe est présent : ne pas traiter et réorienter.";

/// Les libellés des signes rouges généraux cochés, dans l'ordre de la liste.
pub fn checked_red_labels(review: &FlagReview) -> impl Iterator<Item = &'static str> + '_ {
    RED_SIGNS
        .iter()
        .filter(|s| review.red.contains(s.code))
        .map(|s| s.label)
}

/// La ligne à consigner pour la liste rouge générale (sans modèle à
/// drapeaux), ou `None` tant qu'elle n'est pas examinée.
pub fn general_log_line(review: &FlagReview, date: NaiveDate) -> Option<String> {
    if review.red_state() == ColorState::Unexamined {
        return None;
    }
    let present: Vec<&str> = checked_red_labels(review).collect();
    Some(template::red_line(
        RED_SIGNS.len(),
        date,
        &present,
        template::red_alert(None, review),
    ))
}

/// Le signe psychosocial de ce code, s'il existe.
pub fn sign_by_code(code: &str) -> Option<&'static FlagSign> {
    SIGNS.iter().find(|s| s.code == code)
}

/// L'état d'une couleur dans la revue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorState {
    /// Pas encore regardée (« – »).
    Unexamined,
    /// Regardée, rien de notable (« 0 »).
    Nothing,
    /// Des signes cochés.
    Checked(usize),
}

/// La revue des drapeaux d'une consultation, enregistrée en JSON
/// (colonne `consultations.flags`).
///
/// Des `BTreeSet` (ensembles triés) : pas de doublon possible, et le JSON
/// produit est toujours dans le même ordre.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FlagReview {
    /// Codes des signes psychosociaux cochés.
    pub checked: BTreeSet<String>,
    /// Codes des couleurs marquées « Rien de notable » (dont `rouge` pour
    /// la liste rouge générale).
    pub nothing: BTreeSet<String>,
    /// Codes des drapeaux rouges généraux cochés.
    pub red: BTreeSet<String>,
}

impl FlagReview {
    /// Lit le JSON enregistré ; `None` s'il est illisible.
    pub fn from_json(json: &str) -> Option<Self> {
        serde_json::from_str(json).ok()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("FlagReview se sérialise toujours")
    }

    /// Rien n'a été examiné ni coché : on n'enregistre rien (`NULL`).
    pub fn is_empty(&self) -> bool {
        self.checked.is_empty() && self.nothing.is_empty() && self.red.is_empty()
    }

    /// Coche ou décoche un signe (psychosocial ou rouge général). Cocher un
    /// signe retire la mention « Rien de notable » de sa couleur.
    pub fn toggle(&mut self, code: &str, on: bool) {
        if code.starts_with("rouge.") {
            set(&mut self.red, code, on);
            if on {
                self.nothing.remove(RED_CODE);
            }
            return;
        }
        set(&mut self.checked, code, on);
        if on && let Some(sign) = sign_by_code(code) {
            self.nothing.remove(sign.color.code());
        }
    }

    /// Marque (ou démarque) une couleur « Rien de notable ». La marquer
    /// décoche les signes de cette couleur : les deux s'excluent.
    pub fn set_nothing(&mut self, color: FlagColor, on: bool) {
        set(&mut self.nothing, color.code(), on);
        if on {
            for sign in color.signs() {
                self.checked.remove(sign.code);
            }
        }
    }

    /// Marque (ou démarque) la liste rouge générale « Rien de notable » ; la
    /// marquer décoche ses signes.
    pub fn set_red_nothing(&mut self, on: bool) {
        set(&mut self.nothing, RED_CODE, on);
        if on {
            self.red.clear();
        }
    }

    /// L'état de la liste rouge générale.
    pub fn red_state(&self) -> ColorState {
        if !self.red.is_empty() {
            ColorState::Checked(self.red.len())
        } else if self.nothing.contains(RED_CODE) {
            ColorState::Nothing
        } else {
            ColorState::Unexamined
        }
    }

    pub fn is_checked(&self, code: &str) -> bool {
        self.checked.contains(code) || self.red.contains(code)
    }

    pub fn state(&self, color: FlagColor) -> ColorState {
        let n = color
            .signs()
            .filter(|s| self.checked.contains(s.code))
            .count();
        if n > 0 {
            ColorState::Checked(n)
        } else if self.nothing.contains(color.code()) {
            ColorState::Nothing
        } else {
            ColorState::Unexamined
        }
    }

    /// Le nombre de couleurs psychosociales examinées (0 à 4). Le rouge se
    /// compte à part (`red_state`), car un modèle peut le remplacer.
    pub fn examined(&self) -> usize {
        FlagColor::ALL
            .into_iter()
            .filter(|&c| self.state(c) != ColorState::Unexamined)
            .count()
    }

    /// Les signes psychosociaux cochés, dans l'ordre du catalogue.
    pub fn checked_signs(&self) -> impl Iterator<Item = &'static FlagSign> + '_ {
        SIGNS.iter().filter(|s| self.checked.contains(s.code))
    }
}

/// Ajoute ou retire `code` de l'ensemble.
fn set(set: &mut BTreeSet<String>, code: &str, on: bool) {
    if on {
        set.insert(code.to_string());
    } else {
        set.remove(code);
    }
}

/// Le début de la ligne consignée dans l'anamnèse (sert aussi à la
/// retrouver pour la remplacer).
pub const LOG_PREFIX: &str = "Drapeaux psychosociaux —";

/// La ligne qui résume la revue, à consigner dans l'anamnèse :
/// « Drapeaux psychosociaux — orange : rien de notable ; jaune : peur du
/// mouvement ; bleu : non examiné ; noir : arrêt de travail. »
pub fn log_line(review: &FlagReview) -> String {
    let parts: Vec<String> = FlagColor::ALL
        .into_iter()
        .map(|color| {
            let what = match review.state(color) {
                ColorState::Unexamined => "non examiné".to_string(),
                ColorState::Nothing => "rien de notable".to_string(),
                ColorState::Checked(_) => color
                    .signs()
                    .filter(|s| review.checked.contains(s.code))
                    .map(|s| s.short)
                    .collect::<Vec<_>>()
                    .join(", "),
            };
            format!("{} : {what}", color.code())
        })
        .collect();
    format!("{LOG_PREFIX} {}.", parts.join(" ; "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rouge_rien_de_notable_et_signes_s_excluent() {
        let mut r = FlagReview::default();
        assert_eq!(r.red_state(), ColorState::Unexamined);
        r.set_red_nothing(true);
        assert_eq!(r.red_state(), ColorState::Nothing);
        r.toggle(RED_SIGNS[0].code, true);
        assert_eq!(r.red_state(), ColorState::Checked(1));
        assert!(!r.nothing.contains(RED_CODE));
        r.set_red_nothing(true);
        assert_eq!(r.red_state(), ColorState::Nothing);
        assert!(r.red.is_empty());
        // Le JSON reste lisible par les versions précédentes.
        let back = FlagReview::from_json(&r.to_json()).unwrap();
        assert_eq!(back, r);
    }

    #[test]
    fn ligne_rouge_generale() {
        let jour = NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
        let mut r = FlagReview::default();
        assert_eq!(general_log_line(&r, jour), None);
        r.set_red_nothing(true);
        assert_eq!(
            general_log_line(&r, jour).unwrap(),
            "Drapeaux rouges recherchés (5) le 02/12/2026 : aucun."
        );
        r.toggle("rouge.cancer", true);
        r.toggle("rouge.poids", true);
        assert_eq!(
            general_log_line(&r, jour).unwrap(),
            "Drapeaux rouges recherchés (5) le 02/12/2026 : présents — \
             Perte de poids inexpliquée ; Antécédent de cancer. Avis médical avant de traiter."
        );
    }

    #[test]
    fn codes_uniques_et_bien_ranges() {
        let mut codes: Vec<&str> = SIGNS.iter().map(|s| s.code).collect();
        codes.extend(RED_SIGNS.iter().map(|s| s.code));
        let n = codes.len();
        codes.sort();
        codes.dedup();
        assert_eq!(codes.len(), n, "codes en double");
        // Le code commence par celui de sa couleur.
        for s in &SIGNS {
            assert!(s.code.starts_with(&format!("{}.", s.color.code())));
        }
        let counts: Vec<usize> = FlagColor::ALL.map(|c| c.signs().count()).to_vec();
        assert_eq!(counts, [4, 6, 4, 4]);
    }

    #[test]
    fn cocher_retire_rien_de_notable() {
        let mut r = FlagReview::default();
        r.set_nothing(Jaune, true);
        assert_eq!(r.state(Jaune), ColorState::Nothing);
        r.toggle("jaune.kinesio", true);
        assert_eq!(r.state(Jaune), ColorState::Checked(1));
        assert!(!r.nothing.contains("jaune"));
    }

    #[test]
    fn rien_de_notable_decoche_la_couleur_seulement() {
        let mut r = FlagReview::default();
        r.toggle("jaune.kinesio", true);
        r.toggle("jaune.sommeil", true);
        r.toggle("bleu.stress", true);
        assert_eq!(r.state(Jaune), ColorState::Checked(2));
        r.set_nothing(Jaune, true);
        assert_eq!(r.state(Jaune), ColorState::Nothing);
        assert_eq!(r.state(Bleu), ColorState::Checked(1));
        // Démarquer laisse la couleur non examinée.
        r.set_nothing(Jaune, false);
        assert_eq!(r.state(Jaune), ColorState::Unexamined);
    }

    #[test]
    fn compteur_sans_le_rouge() {
        let mut r = FlagReview::default();
        assert_eq!(r.examined(), 0);
        r.toggle("rouge.cancer", true);
        assert_eq!(r.examined(), 0);
        assert!(r.is_checked("rouge.cancer"));
        r.set_nothing(Orange, true);
        r.toggle("noir.arret", true);
        assert_eq!(r.examined(), 2);
        r.toggle("noir.arret", false);
        assert_eq!(r.examined(), 1);
    }

    #[test]
    fn ligne_consignee() {
        let mut r = FlagReview::default();
        r.set_nothing(Orange, true);
        r.toggle("jaune.sommeil", true);
        r.toggle("jaune.kinesio", true);
        r.toggle("noir.arret", true);
        assert_eq!(
            log_line(&r),
            "Drapeaux psychosociaux — orange : rien de notable ; \
             jaune : peur du mouvement, sommeil ; bleu : non examiné ; \
             noir : arrêt de travail."
        );
    }

    #[test]
    fn json_aller_retour_et_codes_inconnus_conserves() {
        let json = r#"{"checked":["jaune.kinesio","jaune.inconnu"],"nothing":["orange"]}"#;
        let r = FlagReview::from_json(json).unwrap();
        assert!(r.checked.contains("jaune.inconnu"));
        assert_eq!(r.state(Jaune), ColorState::Checked(1));
        assert_eq!(FlagReview::from_json(&r.to_json()), Some(r));
        assert_eq!(FlagReview::from_json("pas du json"), None);
        assert!(FlagReview::default().is_empty());
    }
}
