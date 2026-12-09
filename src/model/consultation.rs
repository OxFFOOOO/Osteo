use chrono::{Local, NaiveDateTime, Timelike};

use super::clinical::ClinicalExam;
use super::flags::FlagReview;
use super::pain::PainRecord;
use super::template::AppliedTemplate;

/// Type de consultation (repris de LibreOsteo).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Normal,
    Continuation,
    Return,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Normal, Kind::Continuation, Kind::Return];

    pub fn code(self) -> &'static str {
        match self {
            Kind::Normal => "normal",
            Kind::Continuation => "continuation",
            Kind::Return => "return",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            // L'ancien type « Urgence » n'est plus proposé : les consultations
            // déjà enregistrées ainsi (souvent importées) se lisent en « Suivi ».
            "emergency" => Some(Kind::Continuation),
            _ => Self::ALL.into_iter().find(|k| k.code() == code),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Normal => "Première séance",
            Kind::Continuation => "Suivi",
            Kind::Return => "Retour",
        }
    }
}

/// Une consultation est en cours d'écriture, puis clôturée (en lecture seule).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    InProgress,
    Closed,
}

impl Status {
    pub fn code(self) -> &'static str {
        match self {
            Status::InProgress => "in_progress",
            Status::Closed => "closed",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "in_progress" => Some(Status::InProgress),
            "closed" => Some(Status::Closed),
            _ => None,
        }
    }
}

/// Les champs de texte libre d'une consultation.
///
/// Un `enum` plutôt que des chaînes : le compilateur vérifie qu'on n'oublie
/// aucun cas dans les `match`, et une faute de frappe est impossible.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextField {
    Anamnesis,
    GeneralState,
    Orl,
    Visceral,
    CardioPulmo,
    UroGyneco,
    Periphery,
    Examination,
    Diagnosis,
    Treatment,
    Conclusion,
}

impl TextField {
    /// Tous les champs. L'ordre sert d'index (`field as usize`).
    pub const ALL: [TextField; 11] = [
        TextField::Anamnesis,
        TextField::GeneralState,
        TextField::Orl,
        TextField::Visceral,
        TextField::CardioPulmo,
        TextField::UroGyneco,
        TextField::Periphery,
        TextField::Examination,
        TextField::Diagnosis,
        TextField::Treatment,
        TextField::Conclusion,
    ];

    /// Le questionnaire des sphères, affiché à la demande.
    pub const SPHERES: [TextField; 6] = [
        TextField::GeneralState,
        TextField::Orl,
        TextField::Visceral,
        TextField::CardioPulmo,
        TextField::UroGyneco,
        TextField::Periphery,
    ];

    /// Code stable du champ : nom de sa colonne dans la base, et clé des
    /// textes d'un modèle de consultation (enregistrés en JSON).
    pub fn code(self) -> &'static str {
        match self {
            TextField::Anamnesis => "anamnesis",
            TextField::GeneralState => "general_state",
            TextField::Orl => "orl",
            TextField::Visceral => "visceral",
            TextField::CardioPulmo => "cardio_pulmo",
            TextField::UroGyneco => "uro_gyneco",
            TextField::Periphery => "periphery",
            TextField::Examination => "examination",
            TextField::Diagnosis => "diagnosis",
            TextField::Treatment => "treatment",
            TextField::Conclusion => "conclusion",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TextField::Anamnesis => "Anamnèse",
            TextField::GeneralState => "État général",
            TextField::Orl => "Sphère ORL",
            TextField::Visceral => "Sphère viscérale",
            TextField::CardioPulmo => "Sphère cardio-pulmonaire",
            TextField::UroGyneco => "Sphère uro-gynécologique",
            TextField::Periphery => "Sphère périphérique",
            TextField::Examination => "Examen clinique",
            TextField::Diagnosis => "Diagnostic ostéopathique",
            TextField::Treatment => "Traitement",
            TextField::Conclusion => "Conclusion et conseils",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Consultation {
    pub id: Option<i64>,
    pub patient_id: i64,
    /// Le praticien qui a reçu le patient (absent sur les consultations
    /// antérieures à la gestion de plusieurs praticiens).
    pub practitioner_id: Option<i64>,
    /// Le cabinet où a eu lieu la séance.
    pub cabinet_id: Option<i64>,
    pub date: NaiveDateTime,
    pub kind: Kind,
    pub status: Status,
    /// Motif de consultation (« Lombalgie aiguë »).
    pub reason: String,
    /// Motif d'une séance volontairement non facturée. Vide : aucune
    /// décision (facturée, ou pas encore décidé). Non vide seulement pour
    /// une consultation clôturée sans facture en vigueur.
    pub not_billed_reason: String,
    /// Les textes libres, rangés dans l'ordre de `TextField::ALL`.
    texts: [String; TextField::ALL.len()],
    /// Le modèle appliqué à cette consultation, s'il y en a un : sa trace
    /// complète (drapeaux, textes insérés, réponses), indépendante du
    /// modèle lui-même, qui peut changer ou disparaître ensuite.
    pub template: Option<AppliedTemplate>,
    /// La revue des drapeaux psychosociaux (et rouges généraux).
    pub flags: FlagReview,
    /// Les tests cliniques notés pendant la séance.
    pub clinical: ClinicalExam,
    /// La douleur notée pendant la séance (carte « Douleur »).
    pub pain: PainRecord,
}

impl Consultation {
    /// Une nouvelle consultation, datée de maintenant.
    pub fn new(patient_id: i64) -> Self {
        Self {
            id: None,
            patient_id,
            practitioner_id: None,
            cabinet_id: None,
            // Précision à la seconde : inutile de stocker les nanosecondes.
            // (`with_nanosecond` vient du trait `Timelike`, importé en haut.)
            date: Local::now()
                .naive_local()
                .with_nanosecond(0)
                .unwrap_or_default(),
            kind: Kind::Normal,
            status: Status::InProgress,
            reason: String::new(),
            not_billed_reason: String::new(),
            texts: Default::default(),
            template: None,
            flags: FlagReview::default(),
            clinical: ClinicalExam::default(),
            pain: PainRecord::default(),
        }
    }

    pub fn text(&self, field: TextField) -> &str {
        &self.texts[field as usize]
    }

    pub fn set_text(&mut self, field: TextField, value: String) {
        self.texts[field as usize] = value;
    }

    /// Rien n'a été saisi (sert à supprimer une consultation ouverte par erreur).
    pub fn is_blank(&self) -> bool {
        self.reason.trim().is_empty()
            && self.texts.iter().all(|t| t.trim().is_empty())
            && self.flags.is_empty()
            && self.clinical.is_empty()
            && self.pain.is_empty()
    }

    pub fn is_closed(&self) -> bool {
        self.status == Status::Closed
    }
}

/// Le résumé d'une consultation, sans ses textes : ce dont le tableau de
/// bord a besoin, et rien de plus (on évite de charger des milliers
/// d'anamnèses pour compter des séances).
#[derive(Debug, Clone, PartialEq)]
pub struct Visit {
    pub id: i64,
    pub patient_id: i64,
    pub date: NaiveDateTime,
    pub kind: Kind,
    pub reason: String,
    pub closed: bool,
    /// Clôturée volontairement sans facture : hors de l'alerte « sans facture ».
    pub not_billed: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_aller_retour() {
        for kind in Kind::ALL {
            assert_eq!(Kind::from_code(kind.code()), Some(kind));
        }
    }

    #[test]
    fn l_ancienne_urgence_se_lit_en_suivi() {
        assert!(!Kind::ALL.iter().any(|k| k.label() == "Urgence"));
        assert_eq!(Kind::from_code("emergency"), Some(Kind::Continuation));
    }

    #[test]
    fn codes_des_champs_distincts() {
        let codes: std::collections::HashSet<&str> =
            TextField::ALL.iter().map(|f| f.code()).collect();
        assert_eq!(codes.len(), TextField::ALL.len());
    }

    #[test]
    fn consultation_vide() {
        let mut c = Consultation::new(1);
        assert!(c.is_blank());
        c.set_text(TextField::Treatment, "HVLA L5".into());
        assert!(!c.is_blank());
        assert_eq!(c.text(TextField::Treatment), "HVLA L5");
    }
}
