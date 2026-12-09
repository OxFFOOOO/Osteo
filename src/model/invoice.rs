//! Factures (notes d'honoraires) et avoirs.
//!
//! Règles légales appliquées :
//! - **numérotation** unique, chronologique et continue, par année et **par
//!   praticien** (chaque ostéopathe est une entreprise distincte) :
//!   « 2026-0001 », « 2026-0002 »… sans trou ;
//! - une facture émise est **immuable** : on n'en modifie jamais le contenu.
//!   Pour corriger une erreur, on l'annule par un **avoir** (une facture de
//!   montant négatif qui la référence), puis on en émet une nouvelle ;
//! - chaque facture garde une **copie figée** (`Snapshot`) du praticien et du
//!   patient au moment de l'émission : si le patient déménage, ses anciennes
//!   factures ne changent pas.

use chrono::{NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};

use super::Patient;
use super::cabinet::Cabinet;
use super::money::Amount;
use super::name;
use super::practitioner::Practitioner;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaymentMethod {
    Card,
    Cash,
    Check,
    Transfer,
}

impl PaymentMethod {
    pub const ALL: [PaymentMethod; 4] = [
        PaymentMethod::Card,
        PaymentMethod::Check,
        PaymentMethod::Cash,
        PaymentMethod::Transfer,
    ];

    pub fn code(self) -> &'static str {
        match self {
            PaymentMethod::Card => "card",
            PaymentMethod::Cash => "cash",
            PaymentMethod::Check => "check",
            PaymentMethod::Transfer => "transfer",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.code() == code)
    }

    pub fn label(self) -> &'static str {
        match self {
            PaymentMethod::Card => "Carte bancaire",
            PaymentMethod::Cash => "Espèces",
            PaymentMethod::Check => "Chèque",
            PaymentMethod::Transfer => "Virement",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvoiceKind {
    Invoice,
    /// Avoir : annule une facture.
    CreditNote,
}

impl InvoiceKind {
    pub fn code(self) -> &'static str {
        match self {
            InvoiceKind::Invoice => "invoice",
            InvoiceKind::CreditNote => "credit_note",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "invoice" => Some(InvoiceKind::Invoice),
            "credit_note" => Some(InvoiceKind::CreditNote),
            _ => None,
        }
    }
}

/// Le patient tel qu'il apparaît sur la facture, figé à l'émission.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PatientSnapshot {
    pub family_name: String,
    pub birth_name: String,
    pub first_name: String,
    pub address_street: String,
    pub address_complement: String,
    pub address_zipcode: String,
    pub address_city: String,
    pub email: String,
}

impl From<&Patient> for PatientSnapshot {
    fn from(p: &Patient) -> Self {
        Self {
            // Le nom figé sur la facture est écrit à la française (« DUPONT »,
            // « Élise ») : la facture est un document remis au patient.
            family_name: name::family(&p.family_name),
            birth_name: name::family(&p.birth_name),
            first_name: name::given(&p.first_name),
            address_street: p.address_street.clone(),
            address_complement: p.address_complement.clone(),
            address_zipcode: p.address_zipcode.clone(),
            address_city: p.address_city.clone(),
            email: p.email.clone(),
        }
    }
}

/// L'émetteur de la facture (praticien et cabinet), figé à l'émission.
///
/// Les noms des champs sont ceux des anciens paramètres, qui servaient
/// d'émetteur avant l'arrivée des praticiens et cabinets multiples : les
/// factures émises avec les versions précédentes se relisent donc telles
/// quelles (serde ignore les champs devenus inutiles).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Issuer {
    pub practitioner_family_name: String,
    pub practitioner_first_name: String,
    pub practitioner_title: String,
    pub professional_id_label: String,
    pub professional_id: String,
    pub siret: String,
    pub office_name: String,
    pub address_street: String,
    pub address_complement: String,
    pub address_zipcode: String,
    pub address_city: String,
    pub phone: String,
    pub email: String,
    pub invoice_footer: String,
    pub stamp_image: Option<i64>,
    pub signature_image: Option<i64>,
    /// En-tête du cabinet repris d'un autre logiciel ; vide : `office_name`.
    pub header: String,
    /// Libellé de l'identifiant du cabinet ; vide : « SIRET ».
    pub siret_label: String,
    /// Ville du « Fait à » ; vide : `address_city`.
    pub location: String,
}

impl Issuer {
    /// L'émetteur pour un praticien exerçant dans un cabinet, avec le SIRET
    /// de ce lieu d'exercice.
    pub fn new(practitioner: &Practitioner, cabinet: &Cabinet, siret: &str) -> Self {
        let p = &practitioner.profile;
        Self {
            practitioner_family_name: name::family(&practitioner.family_name),
            practitioner_first_name: name::given(&practitioner.first_name),
            practitioner_title: p.title.clone(),
            professional_id_label: p.professional_id_label.clone(),
            professional_id: p.professional_id.clone(),
            siret: siret.to_string(),
            office_name: cabinet.name.clone(),
            address_street: cabinet.address_street.clone(),
            address_complement: cabinet.address_complement.clone(),
            address_zipcode: cabinet.address_zipcode.clone(),
            address_city: cabinet.address_city.clone(),
            phone: cabinet.phone.clone(),
            // L'e-mail du praticien s'il en a un, sinon celui du cabinet.
            email: if p.email.is_empty() {
                cabinet.email.clone()
            } else {
                p.email.clone()
            },
            invoice_footer: p.invoice_footer.clone(),
            stamp_image: p.stamp_image,
            signature_image: p.signature_image,
            header: String::new(),
            siret_label: String::new(),
            location: String::new(),
        }
    }

    pub fn practitioner_name(&self) -> String {
        format!(
            "{} {}",
            self.practitioner_first_name, self.practitioner_family_name
        )
        .trim()
        .to_string()
    }

    /// Les informations obligatoires manquantes pour pouvoir facturer.
    pub fn missing_for_invoicing(&self) -> Vec<&'static str> {
        let checks = [
            (
                self.practitioner_family_name.as_str(),
                "nom du praticien (Mon profil)",
            ),
            (&self.professional_id, "identifiant ADELI/RPPS (Mon profil)"),
            (&self.siret, "SIRET pour ce cabinet (Paramètres › Cabinets)"),
            (
                &self.address_street,
                "adresse du cabinet (Paramètres › Cabinets)",
            ),
            (
                &self.address_city,
                "ville du cabinet (Paramètres › Cabinets)",
            ),
        ];
        checks
            .into_iter()
            .filter(|(value, _)| value.trim().is_empty())
            .map(|(_, label)| label)
            .collect()
    }
}

/// Tout ce qui est imprimé sur la facture, en dehors du numéro et du montant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub issuer: Issuer,
    pub patient: PatientSnapshot,
    /// Désignation de l'acte (« Consultation d'ostéopathie »).
    pub label: String,
    /// Date de la séance facturée.
    pub service_date: NaiveDate,
    /// Nom du tarif utilisé (« Enfant »…), pour les statistiques.
    /// Absent des factures émises avant l'arrivée des tarifs : `None`.
    #[serde(default)]
    pub rate: Option<String>,
    /// Numéro d'une facture importée d'un autre logiciel (« F10234 »),
    /// imprimé tel quel. `None` pour une facture émise par Osteo.
    #[serde(default)]
    pub original_number: Option<String>,
    /// Mention « remplace la facture … » d'une facture importée.
    #[serde(default)]
    pub replaces: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Invoice {
    pub id: Option<i64>,
    /// Le praticien émetteur : la numérotation lui est propre.
    pub practitioner_id: i64,
    /// Le cabinet où a eu lieu la séance.
    pub cabinet_id: Option<i64>,
    pub kind: InvoiceKind,
    pub year: i32,
    /// Rang dans l'année : 12 pour « 2026-0012 ».
    pub sequence: i64,
    pub date: NaiveDateTime,
    pub patient_id: i64,
    pub consultation_id: Option<i64>,
    pub amount: Amount,
    pub payment_method: PaymentMethod,
    /// Date d'encaissement ; `None` tant que la facture n'est pas réglée.
    pub paid_on: Option<NaiveDate>,
    /// Pour un avoir : la facture qu'il annule.
    pub cancels: Option<i64>,
    /// Pour une facture : l'avoir qui l'a annulée.
    pub cancelled_by: Option<i64>,
    /// Le type de la pièce qui l'a annulée : un avoir, ou (factures importées
    /// de l'ancien mode LibreOsteo) une facture de remplacement.
    pub cancelled_by_kind: Option<InvoiceKind>,
    pub snapshot: Snapshot,
}

impl Invoice {
    /// Le numéro affiché : « 2026-0012 », ou le numéro d'origine d'une
    /// facture importée (« F10234 »).
    pub fn number(&self) -> String {
        match &self.snapshot.original_number {
            Some(number) => number.clone(),
            None => format_number(self.year, self.sequence),
        }
    }

    /// Annulée par une facture de remplacement (et non par un avoir) : elle
    /// ne compte plus dans le chiffre d'affaires, puisqu'aucun avoir ne la
    /// compense.
    pub fn is_replaced(&self) -> bool {
        self.cancelled_by_kind == Some(InvoiceKind::Invoice)
    }

    /// Le patient tel qu'affiché dans la liste des factures : « DUPONT
    /// Camille ». C'est de l'affichage : l'instantané de la facture (et donc
    /// son PDF) n'est jamais modifié.
    pub fn patient_name(&self) -> String {
        name::screen(
            &self.snapshot.patient.family_name,
            &self.snapshot.patient.first_name,
        )
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled_by.is_some()
    }

    pub fn is_credit_note(&self) -> bool {
        self.kind == InvoiceKind::CreditNote
    }

    pub fn status_label(&self) -> &'static str {
        match (self.kind, self.cancelled_by, self.paid_on) {
            (InvoiceKind::CreditNote, _, _) => "Avoir",
            (_, Some(_), _) => "Annulée",
            (_, None, Some(_)) => "Payée",
            (_, None, None) => "Impayée",
        }
    }
}

pub fn format_number(year: i32, sequence: i64) -> String {
    format!("{year}-{sequence:04}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numero() {
        assert_eq!(format_number(2026, 12), "2026-0012");
        assert_eq!(format_number(2026, 12345), "2026-12345");
    }

    #[test]
    fn les_anciennes_factures_se_relisent() {
        // Copie figée telle qu'écrite par une version précédente (l'émetteur
        // était alors l'ensemble des paramètres, avec des champs en plus).
        let json = r#"{"issuer":{"practitioner_family_name":"Dupont","siret":"123",
            "address_city":"Lyon","rates":[],"theme":"nord","backup_keep":30},
            "patient":{"family_name":"Martin","birth_name":"","first_name":"Léa",
            "address_street":"","address_complement":"","address_zipcode":"",
            "address_city":"","email":""},
            "label":"Consultation","service_date":"2026-11-27"}"#;
        let snapshot: Snapshot = serde_json::from_str(json).unwrap();
        assert_eq!(snapshot.issuer.practitioner_family_name, "Dupont");
        assert_eq!(snapshot.issuer.siret, "123");
        assert_eq!(snapshot.rate, None);
    }

    #[test]
    fn instantane_patient_mis_en_forme() {
        let mut p = Patient::new(
            "durand",
            "élise",
            chrono::NaiveDate::from_ymd_opt(1990, 1, 1).unwrap(),
        );
        p.birth_name = "martin".into();
        let snapshot = PatientSnapshot::from(&p);
        assert_eq!(snapshot.family_name, "DURAND");
        assert_eq!(snapshot.birth_name, "MARTIN");
        assert_eq!(snapshot.first_name, "Élise");
    }

    #[test]
    fn emetteur_mis_en_forme() {
        let practitioner = Practitioner::new("camille", "dupont");
        let issuer = Issuer::new(&practitioner, &Cabinet::default(), "");
        assert_eq!(issuer.practitioner_family_name, "DUPONT");
        assert_eq!(issuer.practitioner_first_name, "Camille");
        assert_eq!(issuer.practitioner_name(), "Camille DUPONT");
    }

    #[test]
    fn emetteur_complet_ou_non() {
        let mut practitioner = Practitioner::new("Camille", "Dupont");
        practitioner.profile.professional_id = "123456789".into();
        let cabinet = Cabinet {
            address_street: "1 rue A".into(),
            address_city: "Lyon".into(),
            ..Cabinet::default()
        };
        assert_eq!(
            Issuer::new(&practitioner, &cabinet, "")
                .missing_for_invoicing()
                .len(),
            1
        );
        assert!(
            Issuer::new(&practitioner, &cabinet, "12345678900012")
                .missing_for_invoicing()
                .is_empty()
        );
    }
}
