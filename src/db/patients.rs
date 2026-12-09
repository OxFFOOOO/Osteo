//! Requêtes sur la table `patients`.

use chrono::{Local, NaiveDate, NaiveDateTime};
use rusqlite::{Connection, Row, TransactionBehavior, named_params};

use super::{Db, Result};
use crate::model::patient::{Laterality, Patient, Sex};

/// Colonnes lues, dans l'ordre attendu par `from_row`.
const COLUMNS: &str = "id, family_name, birth_name, first_name, birth_date, sex, laterality,
    mobile_phone, phone, email, address_street, address_complement, address_zipcode,
    address_city, job, hobbies, smoker, important_info, current_treatment,
    surgical_history, medical_history, family_history, trauma_history, medical_reports,
    consent_date, created_at";

/// Transforme une ligne SQL en `Patient`.
fn from_row(row: &Row) -> rusqlite::Result<Patient> {
    // `row.get::<_, Option<String>>` lit une colonne qui peut être NULL.
    let sex: Option<String> = row.get("sex")?;
    let laterality: Option<String> = row.get("laterality")?;

    Ok(Patient {
        id: Some(row.get("id")?),
        family_name: row.get("family_name")?,
        birth_name: row.get("birth_name")?,
        first_name: row.get("first_name")?,
        birth_date: row.get("birth_date")?,
        sex: sex.as_deref().and_then(Sex::from_code),
        laterality: laterality.as_deref().and_then(Laterality::from_code),
        mobile_phone: row.get("mobile_phone")?,
        phone: row.get("phone")?,
        email: row.get("email")?,
        address_street: row.get("address_street")?,
        address_complement: row.get("address_complement")?,
        address_zipcode: row.get("address_zipcode")?,
        address_city: row.get("address_city")?,
        job: row.get("job")?,
        hobbies: row.get("hobbies")?,
        smoker: row.get("smoker")?,
        important_info: row.get("important_info")?,
        current_treatment: row.get("current_treatment")?,
        surgical_history: row.get("surgical_history")?,
        medical_history: row.get("medical_history")?,
        family_history: row.get("family_history")?,
        trauma_history: row.get("trauma_history")?,
        medical_reports: row.get("medical_reports")?,
        consent_date: row.get("consent_date")?,
        created_at: row.get("created_at")?,
    })
}

/// Ce que la suppression d'un patient effacera ou conservera, tous
/// praticiens confondus (pour la fenêtre de confirmation).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DeletionSummary {
    /// Factures conservées (obligation comptable).
    pub invoices: usize,
    /// Avoirs conservés.
    pub credit_notes: usize,
    /// Documents effacés.
    pub documents: usize,
    /// Consultations effacées, par praticien (`None` : reprise sans praticien),
    /// dans l'ordre des identifiants.
    pub consultations: Vec<(Option<i64>, usize)>,
    /// Date de la consultation la plus récente.
    pub last_consultation: Option<NaiveDate>,
}

impl DeletionSummary {
    pub fn consultation_count(&self) -> usize {
        self.consultations.iter().map(|(_, n)| n).sum()
    }
}

impl Db {
    /// Tous les patients, triés par nom puis prénom (puis identifiant, pour
    /// départager les homonymes toujours de la même façon). Même ordre que
    /// `model::patient::list_order`.
    pub fn patients(&self) -> Result<Vec<Patient>> {
        let sql = format!(
            "SELECT {COLUMNS} FROM patients
             WHERE deleted_at IS NULL
             ORDER BY family_name COLLATE NOCASE, first_name COLLATE NOCASE, id"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        // `query_map` renvoie un itérateur de `Result<Patient>` ;
        // `collect` le transforme en `Result<Vec<Patient>>` : la première
        // erreur rencontrée interrompt tout.
        stmt.query_map([], from_row)?.collect()
    }

    /// Un seul patient, tel qu'il est enregistré (pas un patient supprimé).
    pub fn patient(&self, id: i64) -> Result<Patient> {
        let sql = format!("SELECT {COLUMNS} FROM patients WHERE id = ?1 AND deleted_at IS NULL");
        self.conn.query_row(&sql, [id], from_row)
    }

    /// Enregistre un nouveau patient et renvoie son identifiant.
    pub fn insert_patient(&self, p: &Patient) -> Result<i64> {
        insert(&self.conn, p)
    }

    /// Met à jour un patient existant (identifié par `p.id`).
    pub fn update_patient(&self, p: &Patient) -> Result<()> {
        let id = p.id.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
        self.conn.execute(
            "UPDATE patients SET
                family_name = :family_name, birth_name = :birth_name,
                first_name = :first_name, birth_date = :birth_date, sex = :sex,
                laterality = :laterality, mobile_phone = :mobile_phone, phone = :phone,
                email = :email, address_street = :address_street,
                address_complement = :address_complement, address_zipcode = :address_zipcode,
                address_city = :address_city, job = :job, hobbies = :hobbies,
                smoker = :smoker, important_info = :important_info,
                current_treatment = :current_treatment, surgical_history = :surgical_history,
                medical_history = :medical_history, family_history = :family_history,
                trauma_history = :trauma_history, medical_reports = :medical_reports,
                consent_date = :consent_date, updated_at = :updated_at
             WHERE id = :id",
            named_params! {
                ":id": id,
                ":family_name": p.family_name,
                ":birth_name": p.birth_name,
                ":first_name": p.first_name,
                ":birth_date": p.birth_date,
                ":sex": p.sex.map(Sex::code),
                ":laterality": p.laterality.map(Laterality::code),
                ":mobile_phone": p.mobile_phone,
                ":phone": p.phone,
                ":email": p.email,
                ":address_street": p.address_street,
                ":address_complement": p.address_complement,
                ":address_zipcode": p.address_zipcode,
                ":address_city": p.address_city,
                ":job": p.job,
                ":hobbies": p.hobbies,
                ":smoker": p.smoker,
                ":important_info": p.important_info,
                ":current_treatment": p.current_treatment,
                ":surgical_history": p.surgical_history,
                ":medical_history": p.medical_history,
                ":family_history": p.family_history,
                ":trauma_history": p.trauma_history,
                ":medical_reports": p.medical_reports,
                ":consent_date": p.consent_date,
                ":updated_at": Local::now().naive_local(),
            },
        )?;
        Ok(())
    }

    /// Résumé de ce que `delete_patient` effacera ou conservera.
    pub fn deletion_summary(&self, patient_id: i64) -> Result<DeletionSummary> {
        let count = |sql: &str| -> Result<usize> {
            let n: i64 = self.conn.query_row(sql, [patient_id], |r| r.get(0))?;
            Ok(n as usize)
        };
        let mut stmt = self.conn.prepare(
            "SELECT practitioner_id, COUNT(*) FROM consultations WHERE patient_id = ?1
             GROUP BY practitioner_id ORDER BY practitioner_id",
        )?;
        let consultations = stmt
            .query_map([patient_id], |r| {
                Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, i64>(1)? as usize))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let last: Option<NaiveDateTime> = self.conn.query_row(
            "SELECT MAX(date) FROM consultations WHERE patient_id = ?1",
            [patient_id],
            |r| r.get(0),
        )?;
        Ok(DeletionSummary {
            invoices: count(
                "SELECT COUNT(*) FROM invoices WHERE patient_id = ?1 AND kind = 'invoice'",
            )?,
            credit_notes: count(
                "SELECT COUNT(*) FROM invoices WHERE patient_id = ?1 AND kind = 'credit_note'",
            )?,
            documents: count("SELECT COUNT(*) FROM documents WHERE patient_id = ?1")?,
            consultations,
            last_consultation: last.map(|d| d.date()),
        })
    }

    /// Supprime un patient (RGPD), tout ou rien. Renvoie le nombre de factures
    /// et d'avoirs conservés.
    ///
    /// Une facture émise est immuable et garde son patient et sa consultation
    /// (triggers `invoices_immutable` et `invoices_never_deleted`) : ce
    /// qu'une facture référence n'est donc pas supprimé mais vidé de tout
    /// contenu personnel, et la fiche est marquée `deleted_at` pour
    /// disparaître de toutes les lectures. Le reste est supprimé.
    pub fn delete_patient(&mut self, patient_id: i64, now: NaiveDateTime) -> Result<usize> {
        let now = now.format("%Y-%m-%d %H:%M:%S").to_string();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute("DELETE FROM documents WHERE patient_id = ?1", [patient_id])?;
        super::consultations::erase_of_patient(&tx, patient_id, &now)?;
        let invoices: i64 = tx.query_row(
            "SELECT COUNT(*) FROM invoices WHERE patient_id = ?1",
            [patient_id],
            |r| r.get(0),
        )?;
        if invoices == 0 {
            tx.execute("DELETE FROM patients WHERE id = ?1", [patient_id])?;
        } else {
            // Toute nouvelle colonne personnelle de `patients` doit être
            // vidée ici (le test `aucune_colonne_personnelle_oubliee` veille).
            tx.execute(
                "UPDATE patients SET
                    family_name = '', birth_name = '', first_name = '',
                    birth_date = '0001-01-01', sex = NULL, laterality = NULL,
                    mobile_phone = '', phone = '', email = '', address_street = '',
                    address_complement = '', address_zipcode = '', address_city = '',
                    job = '', hobbies = '', smoker = 0, doctor_id = NULL, important_info = '',
                    current_treatment = '', surgical_history = '', medical_history = '',
                    family_history = '', trauma_history = '', medical_reports = '',
                    consent_date = NULL, updated_at = ?2, deleted_at = ?2
                 WHERE id = ?1",
                rusqlite::params![patient_id, now],
            )?;
        }
        tx.commit()?;
        Ok(invoices as usize)
    }

    /// Ajoute les patients de démonstration (en une seule transaction).
    pub fn insert_demo_patients(&mut self) -> Result<()> {
        let tx = self.conn.transaction()?;
        for p in crate::model::patient::demo_patients() {
            insert(&tx, &p)?;
        }
        tx.commit()
    }
}

/// Insère un patient. Prend une `&Connection` plutôt que `&Db` pour
/// fonctionner aussi dans une transaction (une `Transaction` se comporte
/// comme une `Connection` grâce au trait `Deref`).
pub(super) fn insert(conn: &Connection, p: &Patient) -> Result<i64> {
    conn.execute(
        "INSERT INTO patients (family_name, birth_name, first_name, birth_date, sex,
            laterality, mobile_phone, phone, email, address_street, address_complement,
            address_zipcode, address_city, job, hobbies, smoker, important_info,
            current_treatment, surgical_history, medical_history, family_history,
            trauma_history, medical_reports, consent_date, created_at)
         VALUES (:family_name, :birth_name, :first_name, :birth_date, :sex,
            :laterality, :mobile_phone, :phone, :email, :address_street, :address_complement,
            :address_zipcode, :address_city, :job, :hobbies, :smoker, :important_info,
            :current_treatment, :surgical_history, :medical_history, :family_history,
            :trauma_history, :medical_reports, :consent_date, :created_at)",
        named_params! {
            ":family_name": p.family_name,
            ":birth_name": p.birth_name,
            ":first_name": p.first_name,
            ":birth_date": p.birth_date,
            ":sex": p.sex.map(Sex::code),
            ":laterality": p.laterality.map(Laterality::code),
            ":mobile_phone": p.mobile_phone,
            ":phone": p.phone,
            ":email": p.email,
            ":address_street": p.address_street,
            ":address_complement": p.address_complement,
            ":address_zipcode": p.address_zipcode,
            ":address_city": p.address_city,
            ":job": p.job,
            ":hobbies": p.hobbies,
            ":smoker": p.smoker,
            ":important_info": p.important_info,
            ":current_treatment": p.current_treatment,
            ":surgical_history": p.surgical_history,
            ":medical_history": p.medical_history,
            ":family_history": p.family_history,
            ":trauma_history": p.trauma_history,
            ":medical_reports": p.medical_reports,
            ":consent_date": p.consent_date,
            ":created_at": p.created_at,
        },
    )?;
    Ok(conn.last_insert_rowid())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn patient(db: &Db, name: &str) -> i64 {
        let p = Patient::new(name, "Léa", NaiveDate::from_ymd_opt(1992, 3, 12).unwrap());
        db.insert_patient(&p).unwrap()
    }

    #[test]
    fn lecture_d_un_seul_patient() {
        let db = Db::open_in_memory().unwrap();
        let id = patient(&db, "Durand");
        assert_eq!(db.patient(id).unwrap().family_name, "Durand");
        assert!(db.patient(id + 100).is_err(), "patient inexistant");
        db.conn
            .execute(
                "UPDATE patients SET deleted_at = '2026-11-29 10:00:00' WHERE id = ?1",
                [id],
            )
            .unwrap();
        assert!(db.patient(id).is_err(), "patient supprimé");
    }

    #[test]
    fn patients_supprimes_invisibles() {
        let db = Db::open_in_memory().unwrap();
        let kept = patient(&db, "Durand");
        let gone = patient(&db, "Martin");
        db.conn
            .execute_batch(
                "INSERT INTO practitioners (id, family_name, profile, created_at) VALUES (9, 'A', '{}', '');
                 INSERT INTO consultations (patient_id, practitioner_id, date, kind, status)
                 SELECT id, 9, '2026-11-01 10:00:00', 'normal', 'closed' FROM patients;",
            )
            .unwrap();
        db.conn
            .execute(
                "UPDATE patients SET deleted_at = '2026-11-29 10:00:00' WHERE id = ?1",
                [gone],
            )
            .unwrap();
        let ids: Vec<_> = db.patients().unwrap().iter().map(|p| p.id).collect();
        assert_eq!(ids, [Some(kept)]);
        let visits: Vec<_> = db
            .visits_of(9)
            .unwrap()
            .iter()
            .map(|v| v.patient_id)
            .collect();
        assert_eq!(visits, [kept]);
        let last = db.last_visits().unwrap();
        assert!(last.contains_key(&kept) && !last.contains_key(&gone));
    }

    #[test]
    fn insertion_lecture_modification() {
        let db = Db::open_in_memory().unwrap();
        let mut p = Patient::new(
            "Martin",
            "Léa",
            NaiveDate::from_ymd_opt(1992, 3, 12).unwrap(),
        );
        p.sex = Some(Sex::Female);

        let id = db.insert_patient(&p).unwrap();
        let lus = db.patients().unwrap();
        assert_eq!(lus.len(), 1);
        assert_eq!(lus[0].id, Some(id));
        assert_eq!(lus[0].sex, Some(Sex::Female));

        let mut modifie = lus[0].clone();
        modifie.address_city = "Lyon".into();
        db.update_patient(&modifie).unwrap();
        assert_eq!(db.patients().unwrap()[0].address_city, "Lyon");
    }

    #[test]
    fn non_binaire_aller_retour() {
        let db = Db::open_in_memory().unwrap();
        let mut p = Patient::new(
            "Martin",
            "Camille",
            NaiveDate::from_ymd_opt(1992, 3, 12).unwrap(),
        );
        p.sex = Some(Sex::NonBinary);
        db.insert_patient(&p).unwrap();
        assert_eq!(db.patients().unwrap()[0].sex, Some(Sex::NonBinary));

        let mut autre = Patient::new(
            "Petit",
            "Alex",
            NaiveDate::from_ymd_opt(1980, 1, 1).unwrap(),
        );
        autre.sex = Some(Sex::Female);
        let id = db.insert_patient(&autre).unwrap();
        autre.id = Some(id);
        autre.sex = Some(Sex::NonBinary);
        db.update_patient(&autre).unwrap();
        let lu = db
            .patients()
            .unwrap()
            .into_iter()
            .find(|p| p.id == Some(id));
        assert_eq!(lu.unwrap().sex, Some(Sex::NonBinary));
    }

    #[test]
    fn tri_par_nom_sans_casse() {
        let mut db = Db::open_in_memory().unwrap();
        db.insert_demo_patients().unwrap();
        let noms: Vec<String> = db
            .patients()
            .unwrap()
            .into_iter()
            .map(|p| p.family_name)
            .collect();
        let mut tries = noms.clone();
        tries.sort_by_key(|n| n.to_lowercase());
        assert_eq!(noms, tries);
    }

    // ───────────── Suppression (RGPD) ─────────────

    /// Un patient vu par deux praticiens (9 et 10) : une consultation facturée
    /// et une non facturée chez 9, une facturée chez 10 ; une facture annulée
    /// par un avoir, un envoi d'e-mail et un document.
    fn patient_facture(db: &Db) -> i64 {
        let id = patient(db, "Martin");
        db.conn
            .execute_batch(&format!(
                "INSERT INTO practitioners (id, family_name, profile, created_at) VALUES
                    (9, 'A', '{{}}', ''), (10, 'B', '{{}}', '');
                 UPDATE patients SET email = 'lea@example.fr', medical_history = 'Asthme',
                    sex = 'F', consent_date = '2026-01-01' WHERE id = {id};
                 INSERT INTO consultations (id, patient_id, practitioner_id, date, kind, status, reason, treatment)
                 VALUES (1, {id}, 9, '2026-03-01 10:00:00', 'normal', 'closed', 'Lombalgie', 'HVLA'),
                        (2, {id}, 9, '2026-04-01 10:00:00', 'normal', 'in_progress', 'Suivi', ''),
                        (3, {id}, 10, '2026-05-02 10:00:00', 'normal', 'closed', 'Cervicalgie', 'Myo');
                 INSERT INTO invoices (id, kind, practitioner_id, year, sequence, date, patient_id,
                    consultation_id, amount_cents, payment_method, snapshot, cancels)
                 VALUES (1, 'invoice', 9, 2026, 1, '2026-03-01', {id}, 1, 6000, 'card', '{{}}', NULL),
                        (2, 'invoice', 10, 2026, 1, '2026-05-02', {id}, 3, 5500, 'check', '{{}}', NULL),
                        (3, 'credit_note', 9, 2026, 2, '2026-03-02', {id}, 1, -6000, 'card', '{{}}', 1);
                 INSERT INTO invoice_emails (invoice_id, practitioner_id, sent_at, recipient, ok)
                 VALUES (1, 9, '2026-03-01 11:00:00', 'lea@example.fr', 1);
                 INSERT INTO documents (patient_id, name, document_date, format, data, added_at)
                 VALUES ({id}, 'Radio', '2026-03-01', 'pdf', x'25504446', '');"
            ))
            .unwrap();
        id
    }

    fn now() -> chrono::NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 11, 29)
            .unwrap()
            .and_hms_opt(10, 0, 0)
            .unwrap()
    }

    fn count(db: &Db, sql: &str) -> i64 {
        db.conn.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    /// Toutes les lignes d'une table, en texte, pour comparer avant / après.
    fn dump(db: &Db, table: &str) -> Vec<String> {
        let mut stmt = db
            .conn
            .prepare(&format!(
                "SELECT quote(t.rowid), * FROM {table} t ORDER BY t.rowid"
            ))
            .unwrap();
        let n = stmt.column_count();
        stmt.query_map([], |row| {
            let cells: Vec<String> = (0..n)
                .map(|i| format!("{:?}", row.get_ref(i).unwrap()))
                .collect();
            Ok(cells.join("|"))
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
    }

    #[test]
    fn supprimer_un_patient_sans_facture() {
        let mut db = Db::open_in_memory().unwrap();
        let other = patient(&db, "Durand");
        let id = patient(&db, "Martin");
        db.conn
            .execute_batch(&format!(
                "INSERT INTO consultations (patient_id, date, kind, status, reason)
                 VALUES ({id}, '2026-03-01 10:00:00', 'normal', 'closed', 'Lombalgie');
                 INSERT INTO documents (patient_id, name, document_date, format, data, added_at)
                 VALUES ({id}, 'Radio', '2026-03-01', 'pdf', x'25504446', '');"
            ))
            .unwrap();
        assert_eq!(db.delete_patient(id, now()).unwrap(), 0);
        assert_eq!(
            count(
                &db,
                &format!("SELECT COUNT(*) FROM patients WHERE id = {id}")
            ),
            0
        );
        assert_eq!(count(&db, "SELECT COUNT(*) FROM consultations"), 0);
        assert_eq!(count(&db, "SELECT COUNT(*) FROM documents"), 0);
        assert_eq!(
            db.patients().unwrap()[0].id,
            Some(other),
            "l'autre patient reste"
        );
    }

    #[test]
    fn supprimer_un_patient_facture() {
        let mut db = Db::open_in_memory().unwrap();
        let id = patient_facture(&db);
        // Un modèle appliqué (réponses aux drapeaux rouges : données de santé).
        db.conn
            .execute(
                "UPDATE consultations SET applied_template = '{\"name\":\"Lombalgie\"}'",
                [],
            )
            .unwrap();
        // Drapeaux psychosociaux et questionnaires : données de santé aussi.
        db.conn
            .execute_batch(
                "UPDATE consultations SET flags = '{\"checked\":[\"jaune.kinesio\"]}',
                     clinical_tests = '{\"regions\":[\"lombaire\"]}', pain = '{\"rest\":3}';
                 INSERT INTO questionnaire_results (consultation_id, questionnaire, mode,
                     scores, level, summary, label, recorded_at)
                 SELECT id, 'tsk', 'score', '[44]', 'high', '', '', '' FROM consultations;",
            )
            .unwrap();
        let (invoices, emails) = (dump(&db, "invoices"), dump(&db, "invoice_emails"));

        assert_eq!(db.delete_patient(id, now()).unwrap(), 3);
        assert_eq!(dump(&db, "invoices"), invoices, "factures intactes");
        assert_eq!(dump(&db, "invoice_emails"), emails, "envois intacts");
        assert_eq!(count(&db, "SELECT COUNT(*) FROM documents"), 0);
        // La consultation non facturée a disparu ; les facturées sont vides.
        let kept: Vec<i64> = db
            .conn
            .prepare("SELECT id FROM consultations ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(kept, [1, 3], "restent les consultations facturées");
        assert_eq!(
            count(
                &db,
                "SELECT COUNT(*) FROM consultations
                 WHERE reason <> '' OR treatment <> '' OR anamnesis <> '' OR conclusion <> ''
                    OR applied_template IS NOT NULL OR flags IS NOT NULL
                    OR clinical_tests IS NOT NULL OR pain IS NOT NULL"
            ),
            0
        );
        assert_eq!(count(&db, "SELECT COUNT(*) FROM questionnaire_results"), 0);
        let deleted: Option<String> = db
            .conn
            .query_row("SELECT deleted_at FROM patients WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(deleted.as_deref(), Some("2026-11-29 10:00:00"));
        assert!(db.patients().unwrap().is_empty());
    }

    #[test]
    fn aucune_colonne_personnelle_oubliee() {
        let mut db = Db::open_in_memory().unwrap();
        let id = patient_facture(&db);
        db.delete_patient(id, now()).unwrap();
        let columns: Vec<String> = db
            .conn
            .prepare("SELECT name FROM pragma_table_info('patients')")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        for column in columns {
            if ["id", "created_at", "updated_at", "deleted_at"].contains(&column.as_str()) {
                continue;
            }
            let blank: bool = db
                .conn
                .query_row(
                    &format!(
                        "SELECT {column} IS NULL OR {column} IN ('', 0, '0001-01-01')
                         FROM patients WHERE id = ?1"
                    ),
                    [id],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(blank, "la colonne « {column} » n'est pas vidée");
        }
    }

    #[test]
    fn resume_de_suppression() {
        let db = Db::open_in_memory().unwrap();
        let id = patient_facture(&db);
        let s = db.deletion_summary(id).unwrap();
        assert_eq!(s.invoices, 2);
        assert_eq!(s.credit_notes, 1);
        assert_eq!(s.documents, 1);
        assert_eq!(s.consultations, vec![(Some(9), 2), (Some(10), 1)]);
        assert_eq!(s.last_consultation, NaiveDate::from_ymd_opt(2026, 5, 2));
    }

    #[test]
    fn suppression_atomique() {
        let mut db = Db::open_in_memory().unwrap();
        let id = patient_facture(&db);
        // Une erreur au milieu de la suppression (après les documents).
        db.conn
            .execute_batch(
                "CREATE TRIGGER test_echec BEFORE UPDATE ON patients
                 BEGIN SELECT RAISE(ABORT, 'échec simulé'); END;",
            )
            .unwrap();
        let before = (
            dump(&db, "patients"),
            dump(&db, "consultations"),
            dump(&db, "documents"),
        );
        assert!(db.delete_patient(id, now()).is_err());
        let after = (
            dump(&db, "patients"),
            dump(&db, "consultations"),
            dump(&db, "documents"),
        );
        assert_eq!(after, before, "rien n'a changé");
    }

    #[test]
    fn suppression_d_un_patient_non_binaire_facture() {
        let mut db = Db::open_in_memory().unwrap();
        let id = patient_facture(&db);
        db.conn
            .execute("UPDATE patients SET sex = 'N' WHERE id = ?1", [id])
            .unwrap();
        db.delete_patient(id, now()).unwrap();
        let sex: Option<String> = db
            .conn
            .query_row("SELECT sex FROM patients WHERE id = ?1", [id], |r| r.get(0))
            .unwrap();
        assert_eq!(sex, None, "la fiche gardée pour les factures perd son sexe");
    }
}
