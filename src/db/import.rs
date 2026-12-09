//! Écriture d'un plan d'import dans la base Osteo.
//!
//! Tout se fait dans **une seule transaction** : soit tout le plan est
//! écrit, soit rien (en cas d'erreur, `Transaction` annule tout quand elle
//! est abandonnée sans `commit`).

use std::collections::HashMap;

use rusqlite::{Connection, TransactionBehavior, params};

use super::invoices::{ImportedInvoice, insert_imported};
use super::{Db, Result, cabinets, consultations, documents, patients, practitioners};
use crate::import::{ImportOptions, ImportPlan, Report};

/// Normalise un nom de cabinet pour retrouver un cabinet déjà créé.
fn key(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Traduit un identifiant de la base source, ou échoue avec un message clair.
fn map(ids: &HashMap<i64, i64>, source: i64, what: &str) -> std::result::Result<i64, String> {
    ids.get(&source)
        .copied()
        .ok_or_else(|| format!("{what} n° {source} introuvable dans l'import"))
}

impl Db {
    /// Rien à écraser : ni patient, ni consultation, ni facture.
    pub fn is_empty_for_import(&self) -> Result<bool> {
        let count: i64 = self.conn.query_row(
            "SELECT (SELECT COUNT(*) FROM patients) + (SELECT COUNT(*) FROM consultations)
                  + (SELECT COUNT(*) FROM invoices)",
            [],
            |r| r.get(0),
        )?;
        Ok(count == 0)
    }

    /// Écrit le plan. `current` : le praticien connecté, qui peut prendre la
    /// place d'un praticien de la base source (`options.link_current_to`).
    ///
    /// Écriture durable (comme une facture) : l'import apporte des factures
    /// et la reprise de la numérotation.
    pub fn apply_import(
        &mut self,
        plan: &ImportPlan,
        options: &ImportOptions,
        current: Option<i64>,
    ) -> std::result::Result<Report, String> {
        self.set_durable(true).map_err(|e| e.to_string())?;
        let result = self.apply_import_now(plan, options, current);
        let back = self.set_durable(false);
        let report = result?;
        back.map_err(|e| e.to_string())?;
        Ok(report)
    }

    fn apply_import_now(
        &mut self,
        plan: &ImportPlan,
        options: &ImportOptions,
        current: Option<i64>,
    ) -> std::result::Result<Report, String> {
        if !self.is_empty_for_import().map_err(|e| e.to_string())? {
            return Err(
                "L'import n'est possible que dans un Osteo sans patient ni facture.".into(),
            );
        }
        let current_practitioner = match current {
            Some(id) => Some(self.practitioner(id).map_err(|e| e.to_string())?),
            None => None,
        };
        let existing_cabinets: HashMap<String, i64> = self
            .cabinets()
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter_map(|c| Some((key(&c.name), c.id?)))
            .collect();

        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| e.to_string())?;
        write(&tx, plan, options, current_practitioner, &existing_cabinets)
            .map_err(|e| format!("Import annulé, rien n'a été modifié : {e}"))?;
        tx.commit().map_err(|e| e.to_string())?;

        Ok(Report {
            counts: plan.counts(),
            warnings: plan.warnings.clone(),
            backup: None,
        })
    }
}

fn write(
    conn: &Connection,
    plan: &ImportPlan,
    options: &ImportOptions,
    current: Option<crate::model::Practitioner>,
    existing_cabinets: &HashMap<String, i64>,
) -> std::result::Result<(), String> {
    let e = |e: rusqlite::Error| e.to_string();

    // Cabinets : un cabinet de même nom déjà créé dans Osteo est réutilisé.
    let mut cabinet_ids = HashMap::new();
    for c in &plan.cabinets {
        let id = match existing_cabinets.get(&key(&c.cabinet.name)) {
            Some(id) => *id,
            None => cabinets::insert(conn, &c.cabinet).map_err(e)?,
        };
        cabinet_ids.insert(c.source_id, id);
    }

    // Praticiens : créés sans mot de passe, sauf celui qui est associé au
    // praticien connecté (on garde alors son compte et ses réglages).
    let mut practitioner_ids = HashMap::new();
    for p in &plan.practitioners {
        let mut practitioner = p.practitioner.clone();
        if let Some(current) = current
            .as_ref()
            .filter(|_| options.link_current_to == Some(p.source_id))
        {
            let mut current = current.clone();
            if plan.resume.is_some() {
                current.profile.invoice_resume = plan.resume;
            }
            practitioners::update(conn, &current).map_err(e)?;
            practitioner_ids.insert(p.source_id, current.id.unwrap_or_default());
            continue;
        }
        practitioner.profile.invoice_resume = plan.resume;
        practitioner.profile.default_cabinet = plan
            .memberships
            .iter()
            .find(|m| m.practitioner == p.source_id)
            .and_then(|m| cabinet_ids.get(&m.cabinet).copied());
        let id = practitioners::insert_without_password(conn, &practitioner).map_err(e)?;
        practitioner_ids.insert(p.source_id, id);
    }
    for m in &plan.memberships {
        let p = map(&practitioner_ids, m.practitioner, "Praticien")?;
        let c = map(&cabinet_ids, m.cabinet, "Cabinet")?;
        cabinets::add_membership(conn, p, c, &m.siret).map_err(e)?;
    }

    let mut doctor_ids = HashMap::new();
    for d in &plan.doctors {
        conn.execute(
            "INSERT INTO doctors (family_name, first_name, phone, city) VALUES (?1, ?2, ?3, ?4)",
            params![d.family_name, d.first_name, d.phone, d.city],
        )
        .map_err(e)?;
        doctor_ids.insert(d.source_id, conn.last_insert_rowid());
    }

    let mut patient_ids = HashMap::new();
    for p in &plan.patients {
        let id = patients::insert(conn, &p.patient).map_err(e)?;
        if let Some(doctor) = p.doctor {
            let doctor = map(&doctor_ids, doctor, "Médecin")?;
            conn.execute(
                "UPDATE patients SET doctor_id = ?1 WHERE id = ?2",
                params![doctor, id],
            )
            .map_err(e)?;
        }
        patient_ids.insert(p.source_id, id);
    }

    let optional = |ids: &HashMap<i64, i64>, source: Option<i64>, what: &str| {
        source.map(|s| map(ids, s, what)).transpose()
    };

    let mut consultation_ids = HashMap::new();
    for c in &plan.consultations {
        let mut consultation = c.consultation.clone();
        consultation.patient_id = map(&patient_ids, c.patient, "Patient")?;
        consultation.practitioner_id = optional(&practitioner_ids, c.practitioner, "Praticien")?;
        consultation.cabinet_id = optional(&cabinet_ids, c.cabinet, "Cabinet")?;
        let id = consultations::insert(conn, &consultation).map_err(e)?;
        consultation_ids.insert(c.source_id, id);
    }

    let mut invoice_ids = HashMap::new();
    for i in &plan.invoices {
        let id = insert_imported(
            conn,
            &ImportedInvoice {
                source_id: i.source_id,
                practitioner_id: map(&practitioner_ids, i.practitioner, "Praticien")?,
                cabinet_id: optional(&cabinet_ids, i.cabinet, "Cabinet")?,
                kind: i.kind,
                date: i.date,
                patient_id: map(&patient_ids, i.patient, "Patient")?,
                consultation_id: optional(&consultation_ids, i.consultation, "Consultation")?,
                amount: i.amount,
                payment_method: i.payment_method,
                paid_on: i.paid_on,
                cancels: optional(&invoice_ids, i.cancels, "Facture")?,
                snapshot: &i.snapshot,
            },
        )
        .map_err(e)?;
        invoice_ids.insert(i.source_id, id);
    }

    for d in &plan.documents {
        let patient = map(&patient_ids, d.patient, "Patient")?;
        let added_by = optional(&practitioner_ids, d.added_by, "Praticien")?;
        documents::insert(conn, patient, &d.fields, &d.file, added_by).map_err(e)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::libreosteo::analyze;
    use crate::import::test_base::{InvoiceRow, TestBase};
    use crate::model::Practitioner;
    use crate::model::consultation::TextField;
    use crate::model::image::TINY_PNG;
    use crate::model::invoice::PaymentMethod;
    use crate::model::money::Amount;

    fn sample() -> TestBase {
        let base = TestBase::new("ecriture");
        let camille = base.user("Camille", "Dupont");
        let alex = base.user("Alex", "Moreau");
        let office = base.office("Cabinet Bellecour", "Lyon", "12345678900012");
        let doctor = base.doctor("House", "Gregory");
        let lea = base.patient("Martin", "Léa", "1985-04-12");
        base.exec(
            "UPDATE libreosteoweb_patient SET doctor_id = ?1 WHERE id = ?2",
            &[&doctor, &lea],
        );
        let tom = base.patient("Bernard", "Tom", "1990-06-01");
        base.patient("Petit", "Zoé", "2001-09-30");
        let e1 = base.examination(lea, camille, office, "2026-03-01 09:00:00", "Lombalgie");
        base.examination(lea, camille, office, "2026-04-01 09:00:00", "Suivi");
        let e3 = base.examination(tom, alex, office, "2026-03-02 15:00:00", "Cervicalgie");
        let f1 = base.invoice(&InvoiceRow {
            number: "F10233",
            ..Default::default()
        });
        base.link_invoice(e1, f1);
        let f2 = base.invoice(&InvoiceRow {
            number: "F10234",
            therapeut_id: alex,
            patient_family_name: "Bernard",
            patient_first_name: "Tom",
            ..Default::default()
        });
        base.link_invoice(e3, f2);
        let credit = base.invoice(&InvoiceRow {
            number: "F10235",
            amount: "-55.0",
            kind: "creditnote",
            ..Default::default()
        });
        base.exec(
            "UPDATE libreosteoweb_invoice SET canceled_by_id = ?1 WHERE id = ?2",
            &[&credit, &f1],
        );
        base.document(lea, camille, "Photo", "documents/photo.png", Some(TINY_PNG));
        base
    }

    #[test]
    fn tout_est_ecrit() {
        let base = sample();
        let plan = analyze(base.path()).unwrap();
        let mut db = Db::open_in_memory().unwrap();
        let report = db
            .apply_import(&plan, &ImportOptions::default(), None)
            .unwrap();
        assert_eq!(report.counts, plan.counts());

        let patients = db.patients().unwrap();
        assert_eq!(patients.len(), 3);
        let lea = patients.iter().find(|p| p.family_name == "Martin").unwrap();
        let doctor: Option<i64> = db
            .conn
            .query_row(
                "SELECT doctor_id FROM patients WHERE id = ?1",
                [lea.id.unwrap()],
                |r| r.get(0),
            )
            .unwrap();
        assert!(doctor.is_some(), "médecin traitant rattaché");
        let consultations = db.consultations_of(lea.id.unwrap()).unwrap();
        assert_eq!(consultations.len(), 2);
        assert_eq!(consultations[1].reason, "Lombalgie");
        assert_eq!(consultations[1].text(TextField::Treatment), "HVLA");

        let practitioners = db.practitioners().unwrap();
        assert_eq!(practitioners.len(), 2);
        assert!(
            practitioners.iter().all(|p| !p.has_password),
            "mot de passe choisi à la 1re connexion"
        );
        let camille = practitioners
            .iter()
            .find(|p| p.family_name == "Dupont")
            .unwrap();
        assert_eq!(consultations[1].practitioner_id, camille.id);
        let cabinet = db.cabinets().unwrap()[0].clone();
        assert_eq!(cabinet.name, "Cabinet Bellecour");
        assert_eq!(camille.profile.default_cabinet, cabinet.id);
        let memberships = db.memberships_of(camille.id.unwrap()).unwrap();
        assert_eq!(memberships[0].siret, "12345678900012");

        let invoices = db.invoices().unwrap();
        assert_eq!(invoices.len(), 3);
        let f1 = invoices.iter().find(|i| i.number() == "F10233").unwrap();
        assert!(f1.sequence < 0);
        assert_eq!(
            (f1.amount, f1.payment_method),
            (Amount(5500), PaymentMethod::Check)
        );
        assert_eq!(f1.consultation_id, consultations[1].id);
        assert!(f1.is_cancelled() && !f1.is_replaced());
        let credit = invoices.iter().find(|i| i.number() == "F10235").unwrap();
        assert_eq!(credit.cancels, f1.id);
        let f2 = invoices.iter().find(|i| i.number() == "F10234").unwrap();
        let alex = practitioners
            .iter()
            .find(|p| p.family_name == "Moreau")
            .unwrap();
        assert_eq!(Some(f2.practitioner_id), alex.id);

        let docs = db.documents(lea.id.unwrap()).unwrap();
        assert_eq!(docs.len(), 1);
        assert_eq!(db.document_data(docs[0].id).unwrap().data, TINY_PNG);
        assert_eq!(docs[0].added_by, camille.id);

        // Reprise de la numérotation pour chacun.
        assert!(
            practitioners
                .iter()
                .all(|p| p.profile.invoice_resume.map(|r| r.next) == Some(10236))
        );
    }

    #[test]
    fn base_non_vide_refusee() {
        let base = sample();
        let plan = analyze(base.path()).unwrap();
        let mut db = Db::open_in_memory().unwrap();
        db.apply_import(&plan, &ImportOptions::default(), None)
            .unwrap();
        // Un second import (de la même base ou d'une autre) est refusé.
        let err = db
            .apply_import(&plan, &ImportOptions::default(), None)
            .unwrap_err();
        assert_eq!(
            err,
            "L'import n'est possible que dans un Osteo sans patient ni facture."
        );
        assert_eq!(db.patients().unwrap().len(), 3);
    }

    #[test]
    fn erreur_au_milieu_rien_n_est_ecrit() {
        let base = sample();
        let mut plan = analyze(base.path()).unwrap();
        // Une consultation qui pointe vers un patient inexistant.
        plan.consultations[1].patient = 999;
        let mut db = Db::open_in_memory().unwrap();
        let err = db
            .apply_import(&plan, &ImportOptions::default(), None)
            .unwrap_err();
        assert!(err.contains("rien n'a été modifié"), "{err}");
        assert!(db.patients().unwrap().is_empty());
        assert!(db.practitioners().unwrap().is_empty());
        assert!(db.cabinets().unwrap().is_empty());
        assert!(db.is_empty_for_import().unwrap());
    }

    #[test]
    fn association_au_praticien_connecte() {
        let base = sample();
        let plan = analyze(base.path()).unwrap();
        let mut db = Db::open_in_memory().unwrap();
        let mut me = Practitioner::new("Camille", "Dupont");
        me.profile.theme = "nord".into();
        let me_id = db.insert_practitioner(&me, "motdepasse").unwrap();
        let existing = db
            .insert_cabinet(&crate::model::Cabinet {
                name: "cabinet  bellecour".into(),
                ..Default::default()
            })
            .unwrap();
        db.set_membership(me_id, existing, "SIRET-A-MOI").unwrap();

        let source = plan
            .practitioners
            .iter()
            .find(|p| p.practitioner.family_name == "Dupont")
            .unwrap()
            .source_id;
        let options = ImportOptions {
            link_current_to: Some(source),
        };
        db.apply_import(&plan, &options, Some(me_id)).unwrap();

        let practitioners = db.practitioners().unwrap();
        assert_eq!(
            practitioners.len(),
            2,
            "le praticien connecté n'est pas recréé"
        );
        let me = db.practitioner(me_id).unwrap();
        assert!(me.has_password);
        assert_eq!(me.profile.theme, "nord", "ses réglages sont conservés");
        assert_eq!(me.profile.invoice_resume.map(|r| r.next), Some(10236));
        assert_eq!(
            db.cabinets().unwrap().len(),
            1,
            "cabinet de même nom réutilisé"
        );
        assert_eq!(
            db.memberships_of(me_id).unwrap()[0].siret,
            "SIRET-A-MOI",
            "SIRET existant conservé"
        );
        let mine = db
            .invoices()
            .unwrap()
            .into_iter()
            .filter(|i| i.practitioner_id == me_id)
            .count();
        assert_eq!(mine, 2, "ses factures LibreOsteo lui sont rattachées");
    }

    /// Mesure de volume (SC-005), à lancer à la main :
    /// `cargo test --release volume_d_import -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn volume_d_import() {
        let base = TestBase::new("volume");
        let camille = base.user("Camille", "Dupont");
        let office = base.office("Cabinet Bellecour", "Lyon", "12345678900012");
        base.conn.execute_batch("BEGIN").unwrap();
        for p in 0..5_000 {
            let patient = base.patient(&format!("Patient{p}"), "Test", "1980-01-01");
            for e in 0..6 {
                let date = format!("2025-{:02}-{:02} 10:00:00", e + 1, p % 28 + 1);
                let exam = base.examination(patient, camille, office, &date, "Lombalgie");
                let number = format!("F{}", 10_000 + p * 6 + e);
                let invoice = base.invoice(&InvoiceRow {
                    number: &number,
                    date: &date,
                    ..Default::default()
                });
                base.link_invoice(exam, invoice);
            }
        }
        base.conn.execute_batch("COMMIT").unwrap();

        let start = std::time::Instant::now();
        let plan = analyze(base.path()).unwrap();
        let analysed = start.elapsed();
        let mut db = Db::open_in_memory().unwrap();
        let start = std::time::Instant::now();
        db.apply_import(&plan, &ImportOptions::default(), None)
            .unwrap();
        let written = start.elapsed();
        println!("analyse : {analysed:?} ; écriture : {written:?}");
        assert_eq!(db.patients().unwrap().len(), 5_000);
        assert!(analysed + written < std::time::Duration::from_secs(120));
    }
}
