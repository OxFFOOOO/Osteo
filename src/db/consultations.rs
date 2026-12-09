//! Requêtes sur la table `consultations`.
//!
//! Les onze colonnes de texte libre suivent l'enum `TextField` : plutôt que
//! de les écrire à la main dans chaque requête, on génère le SQL en
//! parcourant `TextField::ALL`. Ajouter un champ = une variante + une colonne.

use std::collections::HashMap;

use chrono::{Local, NaiveDate, NaiveDateTime};
use rusqlite::types::Value;
use rusqlite::{Connection, Row, params, params_from_iter};

use super::{Db, Result};
use crate::model::clinical::ClinicalExam;
use crate::model::consultation::{Consultation, Kind, Status, TextField, Visit};
use crate::model::flags::FlagReview;
use crate::model::pain::PainRecord;
use crate::model::template::AppliedTemplate;

const DATE_FORMAT: &str = "%Y-%m-%d %H:%M:%S";

/// Colonnes communes, avant les textes libres.
const BASE_COLUMNS: [&str; 12] = [
    "patient_id",
    "practitioner_id",
    "cabinet_id",
    "date",
    "kind",
    "status",
    "reason",
    "not_billed_reason",
    "applied_template",
    "flags",
    "clinical_tests",
    "pain",
];

/// Nom de la colonne SQL d'un champ texte : son code stable.
fn column(field: TextField) -> &'static str {
    field.code()
}

/// Efface les consultations d'un patient supprimé (RGPD). Celles qu'aucune
/// facture ne référence disparaissent ; les autres (une facture émise garde sa
/// consultation, voir `invoices_immutable`) sont vidées de tout leur texte.
pub(super) fn erase_of_patient(conn: &Connection, patient_id: i64, now: &str) -> Result<()> {
    conn.execute(
        "DELETE FROM consultations WHERE patient_id = ?1
         AND id NOT IN (SELECT consultation_id FROM invoices WHERE consultation_id IS NOT NULL)",
        [patient_id],
    )?;
    let texts: Vec<String> = TextField::ALL
        .map(|f| format!("{} = ''", column(f)))
        .to_vec();
    conn.execute(
        &format!(
            "UPDATE consultations SET reason = '', not_billed_reason = '', applied_template = NULL,
                 flags = NULL, clinical_tests = NULL, pain = NULL,
                 {}, updated_at = ?2
             WHERE patient_id = ?1",
            texts.join(", ")
        ),
        params![patient_id, now],
    )?;
    // Les résultats de questionnaires des consultations conservées (celles
    // qui ont été supprimées ont emporté les leurs : ON DELETE CASCADE).
    conn.execute(
        "DELETE FROM questionnaire_results WHERE consultation_id IN
             (SELECT id FROM consultations WHERE patient_id = ?1)",
        [patient_id],
    )?;
    Ok(())
}

/// Toutes les colonnes écrites, dans l'ordre de `values`.
fn columns() -> Vec<&'static str> {
    BASE_COLUMNS
        .into_iter()
        .chain(TextField::ALL.map(column))
        .collect()
}

/// Les valeurs à écrire, dans l'ordre de `columns`.
///
/// `Value` est le type « valeur SQL quelconque » de rusqlite : un `Vec<Value>`
/// peut mélanger entiers et textes.
fn values(c: &Consultation) -> Vec<Value> {
    // `Option<i64>` → entier SQL, ou NULL.
    let optional = |id: Option<i64>| id.map_or(Value::Null, Value::Integer);
    let mut values = vec![
        Value::Integer(c.patient_id),
        optional(c.practitioner_id),
        optional(c.cabinet_id),
        Value::Text(c.date.format(DATE_FORMAT).to_string()),
        Value::Text(c.kind.code().to_string()),
        Value::Text(c.status.code().to_string()),
        Value::Text(c.reason.clone()),
        Value::Text(c.not_billed_reason.clone()),
        // Le modèle appliqué, en JSON ; NULL s'il n'y en a pas.
        c.template
            .as_ref()
            .map_or(Value::Null, |t| Value::Text(t.to_json())),
        // La revue des drapeaux, en JSON ; NULL si rien n'a été examiné.
        if c.flags.is_empty() {
            Value::Null
        } else {
            Value::Text(c.flags.to_json())
        },
        // Les tests cliniques, en JSON ; NULL si rien n'a été noté.
        if c.clinical.is_empty() {
            Value::Null
        } else {
            Value::Text(c.clinical.to_json())
        },
        // La douleur, en JSON ; NULL si rien n'a été noté.
        if c.pain.is_empty() {
            Value::Null
        } else {
            Value::Text(c.pain.to_json())
        },
    ];
    values.extend(TextField::ALL.map(|f| Value::Text(c.text(f).to_string())));
    values
}

fn from_row(row: &Row) -> rusqlite::Result<Consultation> {
    let kind: String = row.get("kind")?;
    let status: String = row.get("status")?;

    let mut c = Consultation::new(row.get("patient_id")?);
    c.id = Some(row.get("id")?);
    c.practitioner_id = row.get("practitioner_id")?;
    c.cabinet_id = row.get("cabinet_id")?;
    c.date = row.get("date")?;
    // Les contraintes CHECK de la table garantissent des codes valides ;
    // `unwrap_or` reste une sécurité si la base a été modifiée à la main.
    c.kind = Kind::from_code(&kind).unwrap_or(Kind::Normal);
    c.status = Status::from_code(&status).unwrap_or(Status::InProgress);
    c.reason = row.get("reason")?;
    c.not_billed_reason = row.get("not_billed_reason")?;
    let template: Option<String> = row.get("applied_template")?;
    c.template = template.as_deref().and_then(AppliedTemplate::from_json);
    let flags: Option<String> = row.get("flags")?;
    c.flags = flags
        .as_deref()
        .and_then(FlagReview::from_json)
        .unwrap_or_default();
    let clinical: Option<String> = row.get("clinical_tests")?;
    c.clinical = ClinicalExam::from_json(clinical.as_deref());
    let pain: Option<String> = row.get("pain")?;
    c.pain = PainRecord::from_json(pain.as_deref());
    for field in TextField::ALL {
        c.set_text(field, row.get(column(field))?);
    }
    Ok(c)
}

/// Insère une consultation (aussi utilisable dans une transaction).
pub(super) fn insert(conn: &Connection, c: &Consultation) -> Result<i64> {
    let columns = columns();
    // « ?1, ?2, … ?16 »
    let placeholders: Vec<String> = (1..=columns.len()).map(|i| format!("?{i}")).collect();
    let sql = format!(
        "INSERT INTO consultations ({}) VALUES ({})",
        columns.join(", "),
        placeholders.join(", ")
    );
    conn.execute(&sql, params_from_iter(values(c)))?;
    Ok(conn.last_insert_rowid())
}

impl Db {
    /// Les consultations d'un patient, de la plus récente à la plus ancienne.
    pub fn consultations_of(&self, patient_id: i64) -> Result<Vec<Consultation>> {
        let sql = format!(
            "SELECT id, {} FROM consultations WHERE patient_id = ?1
             ORDER BY date DESC, id DESC",
            columns().join(", ")
        );
        let mut stmt = self.conn.prepare(&sql)?;
        stmt.query_map([patient_id], from_row)?.collect()
    }

    pub fn insert_consultation(&self, c: &Consultation) -> Result<i64> {
        insert(&self.conn, c)
    }

    pub fn update_consultation(&self, c: &Consultation) -> Result<()> {
        let id = c.id.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
        let columns = columns();
        let n = columns.len();
        // « patient_id = ?1, date = ?2, … »
        let assignments: Vec<String> = columns
            .iter()
            .enumerate()
            .map(|(i, col)| format!("{col} = ?{}", i + 1))
            .collect();
        let sql = format!(
            "UPDATE consultations SET {}, updated_at = ?{} WHERE id = ?{}",
            assignments.join(", "),
            n + 1,
            n + 2
        );

        let mut values = values(c);
        values.push(Value::Text(
            Local::now().naive_local().format(DATE_FORMAT).to_string(),
        ));
        values.push(Value::Integer(id));
        self.conn.execute(&sql, params_from_iter(values))?;
        Ok(())
    }

    pub fn delete_consultation(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM consultations WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Toutes les consultations d'un praticien, en résumé (tableau de bord).
    pub fn visits_of(&self, practitioner_id: i64) -> Result<Vec<Visit>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, patient_id, date, kind, reason, status,
                    not_billed_reason <> '' AS not_billed
             FROM consultations
             WHERE practitioner_id = ?1 AND patient_id NOT IN (SELECT id FROM patients WHERE deleted_at IS NOT NULL)
             ORDER BY date",
        )?;
        stmt.query_map([practitioner_id], |row| {
            let kind: String = row.get("kind")?;
            let status: String = row.get("status")?;
            Ok(Visit {
                id: row.get("id")?,
                patient_id: row.get("patient_id")?,
                date: row.get("date")?,
                kind: Kind::from_code(&kind).unwrap_or(Kind::Normal),
                reason: row.get("reason")?,
                closed: Status::from_code(&status) == Some(Status::Closed),
                not_billed: row.get("not_billed")?,
            })
        })?
        .collect()
    }

    /// Date de la dernière consultation de chaque patient (pour la liste).
    pub fn last_visits(&self) -> Result<HashMap<i64, NaiveDate>> {
        let mut stmt = self.conn.prepare(
            "SELECT patient_id, MAX(date) FROM consultations
                 WHERE patient_id NOT IN (SELECT id FROM patients WHERE deleted_at IS NOT NULL)
                 GROUP BY patient_id",
        )?;
        stmt.query_map([], |row| {
            let date: NaiveDateTime = row.get(1)?;
            Ok((row.get(0)?, date.date()))
        })?
        // Un itérateur de paires (clé, valeur) se collecte en HashMap.
        .collect()
    }

    /// Pour chaque patient : le nombre de consultations, et s'il en a une
    /// en cours (pour le tableau de la recherche). Une seule requête.
    pub fn consultation_counts(&self) -> Result<HashMap<i64, ConsultationCount>> {
        let mut stmt = self.conn.prepare(
            "SELECT patient_id, COUNT(*), MAX(status = ?1) FROM consultations
                 WHERE patient_id NOT IN (SELECT id FROM patients WHERE deleted_at IS NOT NULL)
                 GROUP BY patient_id",
        )?;
        stmt.query_map([Status::InProgress.code()], |row| {
            Ok((
                row.get(0)?,
                ConsultationCount {
                    total: row.get(1)?,
                    in_progress: row.get(2)?,
                },
            ))
        })?
        .collect()
    }
}

/// Les consultations d'un patient, résumées pour la recherche.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ConsultationCount {
    pub total: u32,
    /// Une consultation est en cours (badge « En cours »).
    pub in_progress: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Patient;

    fn base_avec_patient() -> (Db, i64) {
        let db = Db::open_in_memory().unwrap();
        let p = Patient::new(
            "Martin",
            "Léa",
            NaiveDate::from_ymd_opt(1992, 3, 12).unwrap(),
        );
        let id = db.insert_patient(&p).unwrap();
        (db, id)
    }

    #[test]
    fn cycle_complet() {
        let (db, patient_id) = base_avec_patient();
        let mut c = Consultation::new(patient_id);
        c.reason = "Lombalgie aiguë".into();
        c.set_text(TextField::Anamnesis, "Depuis 4 jours".into());

        let id = db.insert_consultation(&c).unwrap();
        c.id = Some(id);
        assert_eq!(db.consultations_of(patient_id).unwrap(), vec![c.clone()]);

        c.status = Status::Closed;
        c.set_text(TextField::Treatment, "Techniques fonctionnelles".into());
        db.update_consultation(&c).unwrap();
        assert_eq!(db.consultations_of(patient_id).unwrap()[0], c);

        assert_eq!(
            db.last_visits().unwrap().get(&patient_id),
            Some(&c.date.date())
        );

        db.delete_consultation(id).unwrap();
        assert!(db.consultations_of(patient_id).unwrap().is_empty());
    }

    #[test]
    fn nombre_de_consultations_et_en_cours() {
        let (db, patient_id) = base_avec_patient();
        assert!(db.consultation_counts().unwrap().is_empty());
        let mut old = Consultation::new(patient_id);
        old.status = Status::Closed;
        db.insert_consultation(&old).unwrap();
        let counts = db.consultation_counts().unwrap();
        assert_eq!(
            counts[&patient_id],
            ConsultationCount {
                total: 1,
                in_progress: false
            }
        );
        db.insert_consultation(&Consultation::new(patient_id))
            .unwrap();
        assert_eq!(
            db.consultation_counts().unwrap()[&patient_id],
            ConsultationCount {
                total: 2,
                in_progress: true
            }
        );
    }

    #[test]
    fn tests_cliniques_aller_retour() {
        use crate::model::clinical::{Outcome, Side};
        let (db, patient_id) = base_avec_patient();
        let mut c = Consultation::new(patient_id);
        let id = db.insert_consultation(&c).unwrap();
        c.id = Some(id);
        assert!(
            db.consultations_of(patient_id).unwrap()[0]
                .clinical
                .is_empty()
        );

        c.clinical.toggle_region("lombaire");
        c.clinical.record("slump", Outcome::Positive, Side::Right);
        c.clinical.set_prior("radiculopathie-lombaire", 40);
        db.update_consultation(&c).unwrap();
        assert_eq!(db.consultations_of(patient_id).unwrap()[0], c);
    }

    #[test]
    fn douleur_aller_retour() {
        use crate::model::pain::{Change, EnLine, Scale, Verbal};
        let (db, patient_id) = base_avec_patient();
        let mut c = Consultation::new(patient_id);
        let id = db.insert_consultation(&c).unwrap();
        c.id = Some(id);
        let pain: Option<String> = db
            .conn
            .query_row("SELECT pain FROM consultations WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(pain, None, "rien de noté : NULL");

        c.pain.toggle_en(EnLine::Rest, 3);
        c.pain.toggle_en(EnLine::Movement, 0);
        c.pain.toggle_verbal(Verbal::Moderee);
        c.pain.toggle_change(Change::NettementAmeliore);
        c.pain.scale = Scale::Evs;
        db.update_consultation(&c).unwrap();
        assert_eq!(db.consultations_of(patient_id).unwrap()[0], c);
    }

    #[test]
    fn drapeaux_aller_retour() {
        let (db, patient_id) = base_avec_patient();
        let mut c = Consultation::new(patient_id);
        let id = db.insert_consultation(&c).unwrap();
        c.id = Some(id);
        assert!(db.consultations_of(patient_id).unwrap()[0].flags.is_empty());

        c.flags.toggle("jaune.kinesio", true);
        c.flags
            .set_nothing(crate::model::flags::FlagColor::Orange, true);
        db.update_consultation(&c).unwrap();
        assert_eq!(db.consultations_of(patient_id).unwrap()[0], c);
    }

    #[test]
    fn modele_applique_aller_retour() {
        use crate::model::template::{Answer, Level, RedFlag};
        use std::collections::BTreeMap;

        let (db, patient_id) = base_avec_patient();
        let mut c = Consultation::new(patient_id);
        c.reason = "Lumbago".into();
        c.template = Some(AppliedTemplate {
            template_id: Some(4),
            name: "Lombalgie".into(),
            flags: vec![RedFlag::new("Queue de cheval", Level::Urgent)],
            inserted: BTreeMap::from([("anamnesis".to_string(), "Début : …".to_string())]),
            answers: vec![Answer::No],
            questionnaires: vec!["startback".into()],
        });
        let id = db.insert_consultation(&c).unwrap();
        c.id = Some(id);
        assert_eq!(db.consultations_of(patient_id).unwrap()[0], c);

        // Retrait du modèle : la colonne repasse à NULL.
        c.template = None;
        db.update_consultation(&c).unwrap();
        assert_eq!(db.consultations_of(patient_id).unwrap()[0].template, None);
        let stored: Option<String> = db
            .conn
            .query_row(
                "SELECT applied_template FROM consultations WHERE id = ?1",
                [id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(stored, None);
    }

    #[test]
    fn plus_recente_en_premier() {
        let (db, patient_id) = base_avec_patient();
        let mut ancienne = Consultation::new(patient_id);
        ancienne.date = NaiveDate::from_ymd_opt(2026, 1, 5)
            .unwrap()
            .and_hms_opt(9, 0, 0)
            .unwrap();
        db.insert_consultation(&ancienne).unwrap();
        db.insert_consultation(&Consultation::new(patient_id))
            .unwrap();

        let liste = db.consultations_of(patient_id).unwrap();
        assert!(liste[0].date > liste[1].date);
    }

    #[test]
    fn impossible_de_supprimer_un_patient_avec_consultations() {
        let (db, patient_id) = base_avec_patient();
        db.insert_consultation(&Consultation::new(patient_id))
            .unwrap();
        let resultat = db
            .conn
            .execute("DELETE FROM patients WHERE id = ?1", [patient_id]);
        assert!(
            resultat.is_err(),
            "la clé étrangère doit protéger l'historique"
        );
    }

    #[test]
    fn motif_de_non_facturation_aller_retour() {
        let (db, patient_id) = base_avec_patient();
        let mut c = Consultation::new(patient_id);
        let id = db.insert_consultation(&c).unwrap();
        c.id = Some(id);
        assert!(
            db.consultations_of(patient_id).unwrap()[0]
                .not_billed_reason
                .is_empty()
        );

        c.status = Status::Closed;
        c.not_billed_reason = "Séance offerte".into();
        db.update_consultation(&c).unwrap();
        let stored = &db.consultations_of(patient_id).unwrap()[0];
        assert_eq!(stored.not_billed_reason, "Séance offerte");

        c.not_billed_reason.clear();
        db.update_consultation(&c).unwrap();
        assert!(
            db.consultations_of(patient_id).unwrap()[0]
                .not_billed_reason
                .is_empty()
        );
    }

    #[test]
    fn visits_of_lit_non_facturee() {
        const PRACTITIONER: i64 = 9;
        let (db, patient_id) = base_avec_patient();
        db.conn
            .execute(
                "INSERT INTO practitioners (id, family_name, profile, created_at) VALUES (9, 'Dupont', '{}', '')",
                [],
            )
            .unwrap();
        let mut c = Consultation::new(patient_id);
        c.practitioner_id = Some(PRACTITIONER);
        c.status = Status::Closed;
        db.insert_consultation(&c).unwrap();
        c.not_billed_reason = "Contrôle gratuit".into();
        db.insert_consultation(&c).unwrap();
        let visits = db.visits_of(PRACTITIONER).unwrap();
        let flags: Vec<bool> = visits.iter().map(|v| v.not_billed).collect();
        assert_eq!(flags, [false, true]);
    }
}
