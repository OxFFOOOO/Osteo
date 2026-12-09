//! Requêtes sur la table `invoices`.

use chrono::{Datelike, NaiveDate, NaiveDateTime, Timelike};
use rusqlite::{Connection, Row, TransactionBehavior, params};

use super::{Db, Result};
use crate::model::Amount;
use crate::model::invoice::{Invoice, InvoiceKind, PaymentMethod, Snapshot};
use crate::model::practitioner::{InvoiceResume, Profile};

/// Les réglages de numérotation d'un praticien (repris de son profil).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Numbering {
    /// Numéro de reprise choisi dans « Mon profil » : s'applique tant que le
    /// praticien n'a émis aucune facture dans l'année.
    pub start: i64,
    /// Reprise après un import (voir `InvoiceResume`).
    pub resume: Option<InvoiceResume>,
}

impl Numbering {
    pub fn from_start(start: i64) -> Self {
        Self {
            start,
            resume: None,
        }
    }
}

impl From<&Profile> for Numbering {
    fn from(p: &Profile) -> Self {
        Self {
            start: p.invoice_start_number,
            resume: p.invoice_resume,
        }
    }
}

/// Ce qu'il faut fournir pour émettre une facture ; le numéro et la date
/// sont attribués par la base au moment de l'émission.
pub struct NewInvoice {
    pub practitioner_id: i64,
    pub cabinet_id: Option<i64>,
    pub patient_id: i64,
    pub consultation_id: Option<i64>,
    pub amount: Amount,
    pub payment_method: PaymentMethod,
    pub paid_on: Option<NaiveDate>,
    pub snapshot: Snapshot,
}

/// `cancelled_by` n'est pas une colonne : on le calcule (l'avoir éventuel qui
/// référence cette facture). Ainsi une facture n'a jamais à être modifiée
/// quand on l'annule.
const SELECT: &str =
    "SELECT i.*, (SELECT c.id FROM invoices c WHERE c.cancels = i.id) AS cancelled_by,
            (SELECT c.kind FROM invoices c WHERE c.cancels = i.id) AS cancelled_by_kind
                      FROM invoices i";

fn from_row(row: &Row) -> rusqlite::Result<Invoice> {
    let kind: String = row.get("kind")?;
    let method: String = row.get("payment_method")?;
    let snapshot: String = row.get("snapshot")?;
    Ok(Invoice {
        id: Some(row.get("id")?),
        practitioner_id: row.get("practitioner_id")?,
        cabinet_id: row.get("cabinet_id")?,
        kind: InvoiceKind::from_code(&kind).unwrap_or(InvoiceKind::Invoice),
        year: row.get("year")?,
        sequence: row.get("sequence")?,
        date: row.get("date")?,
        patient_id: row.get("patient_id")?,
        consultation_id: row.get("consultation_id")?,
        amount: Amount(row.get("amount_cents")?),
        payment_method: PaymentMethod::from_code(&method).unwrap_or(PaymentMethod::Card),
        paid_on: row.get("paid_on")?,
        cancels: row.get("cancels")?,
        cancelled_by: row.get("cancelled_by")?,
        cancelled_by_kind: row
            .get::<_, Option<String>>("cancelled_by_kind")?
            .and_then(|k| InvoiceKind::from_code(&k)),
        // Une erreur de lecture du JSON devient une erreur SQL classique.
        snapshot: serde_json::from_str(&snapshot).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
        })?,
    })
}

/// Prochain numéro de l'année **pour ce praticien**, le plus grand de :
/// - max + 1 de ses numéros de l'année (les factures importées, de numéro
///   négatif, ne comptent pas) ;
/// - à défaut de facture dans l'année, son numéro de reprise (`start`) ;
/// - la reprise après import, si elle concerne cette année ;
/// - 1.
fn next_sequence(
    conn: &Connection,
    practitioner_id: i64,
    year: i32,
    numbering: Numbering,
) -> Result<i64> {
    let max: Option<i64> = conn.query_row(
        "SELECT MAX(sequence) FROM invoices WHERE practitioner_id = ?1 AND year = ?2 AND sequence > 0",
        params![practitioner_id, year],
        |r| r.get(0),
    )?;
    let mut next = match max {
        Some(max) => max + 1,
        None => numbering.start,
    };
    if let Some(resume) = numbering.resume.filter(|r| r.year == year) {
        next = next.max(resume.next);
    }
    Ok(next.max(1))
}

/// Une facture importée d'un autre logiciel, déjà émise : elle garde son
/// numéro d'origine (dans le snapshot) et reçoit un rang négatif, unique, qui
/// ne gêne jamais la numérotation d'Osteo.
pub struct ImportedInvoice<'a> {
    pub source_id: i64,
    pub practitioner_id: i64,
    pub cabinet_id: Option<i64>,
    pub kind: InvoiceKind,
    pub date: NaiveDateTime,
    pub patient_id: i64,
    pub consultation_id: Option<i64>,
    pub amount: Amount,
    pub payment_method: PaymentMethod,
    pub paid_on: Option<NaiveDate>,
    pub cancels: Option<i64>,
    pub snapshot: &'a Snapshot,
}

pub(super) fn insert_imported(conn: &Connection, i: &ImportedInvoice) -> Result<i64> {
    let snapshot = serde_json::to_string(i.snapshot).expect("Snapshot se sérialise toujours");
    conn.execute(
        "INSERT INTO invoices (kind, practitioner_id, cabinet_id, year, sequence, date, patient_id,
            consultation_id, amount_cents, payment_method, paid_on, cancels, snapshot)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            i.kind.code(),
            i.practitioner_id,
            i.cabinet_id,
            i.date.year(),
            -i.source_id.abs().max(1),
            truncate(i.date),
            i.patient_id,
            i.consultation_id,
            i.amount.cents(),
            i.payment_method.code(),
            i.paid_on,
            i.cancels,
            snapshot,
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

fn insert(
    conn: &Connection,
    kind: InvoiceKind,
    date: NaiveDateTime,
    new: &NewInvoice,
    cancels: Option<i64>,
    numbering: Numbering,
) -> Result<i64> {
    let sequence = next_sequence(conn, new.practitioner_id, date.year(), numbering)?;
    let snapshot = serde_json::to_string(&new.snapshot).expect("Snapshot se sérialise toujours");
    conn.execute(
        "INSERT INTO invoices (kind, practitioner_id, cabinet_id, year, sequence, date, patient_id,
            consultation_id, amount_cents, payment_method, paid_on, cancels, snapshot)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            kind.code(),
            new.practitioner_id,
            new.cabinet_id,
            date.year(),
            sequence,
            date,
            new.patient_id,
            new.consultation_id,
            new.amount.cents(),
            new.payment_method.code(),
            new.paid_on,
            cancels,
            snapshot,
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

impl Db {
    /// Toutes les factures et avoirs, du plus récent au plus ancien.
    pub fn invoices(&self) -> Result<Vec<Invoice>> {
        let mut stmt = self
            .conn
            .prepare(&format!("{SELECT} ORDER BY i.date DESC, i.id DESC"))?;
        stmt.query_map([], from_row)?.collect()
    }

    pub fn invoice(&self, id: i64) -> Result<Invoice> {
        self.conn
            .query_row(&format!("{SELECT} WHERE i.id = ?1"), [id], from_row)
    }

    /// Émet une facture, numérotée selon les réglages du praticien.
    pub fn issue_invoice(
        &mut self,
        new: &NewInvoice,
        date: NaiveDateTime,
        numbering: Numbering,
    ) -> Result<Invoice> {
        // Écriture durable : une fois la facture montrée ou envoyée, une
        // coupure de courant ne doit pas pouvoir l'annuler (son numéro
        // resservirait à une autre).
        self.durably(|db| {
            // Transaction « IMMEDIATE » : on verrouille la base en écriture dès
            // le début, pour que deux émissions simultanées ne prennent jamais
            // le même numéro (utile le jour où plusieurs postes partageront la
            // base).
            let tx = db
                .conn
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            let id = insert(
                &tx,
                InvoiceKind::Invoice,
                truncate(date),
                new,
                None,
                numbering,
            )?;
            tx.commit()?;
            db.invoice(id)
        })
    }

    /// Annule une facture en émettant un avoir du montant opposé.
    pub fn cancel_invoice(&mut self, id: i64, date: NaiveDateTime) -> Result<Invoice> {
        let original = self.invoice(id)?;
        // L'avoir suit la même numérotation que les factures du praticien.
        let numbering = self
            .practitioner(original.practitioner_id)
            .map(|p| Numbering {
                start: 1,
                resume: p.profile.invoice_resume,
            })
            .unwrap_or(Numbering::from_start(1));
        if original.is_credit_note() || original.is_cancelled() {
            return Err(rusqlite::Error::InvalidQuery);
        }
        let credit = NewInvoice {
            practitioner_id: original.practitioner_id,
            cabinet_id: original.cabinet_id,
            patient_id: original.patient_id,
            consultation_id: original.consultation_id,
            amount: Amount(-original.amount.cents()),
            payment_method: original.payment_method,
            paid_on: None,
            snapshot: original.snapshot.clone(),
        };
        // Écriture durable, comme une facture (voir `issue_invoice`).
        self.durably(|db| {
            let tx = db
                .conn
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            let credit_id = insert(
                &tx,
                InvoiceKind::CreditNote,
                truncate(date),
                &credit,
                Some(id),
                numbering,
            )?;
            tx.commit()?;
            db.invoice(credit_id)
        })
    }

    /// Enregistre (ou annule) le règlement d'une facture.
    pub fn set_payment(
        &self,
        id: i64,
        method: PaymentMethod,
        paid_on: Option<NaiveDate>,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE invoices SET payment_method = ?1, paid_on = ?2 WHERE id = ?3",
            params![method.code(), paid_on, id],
        )?;
        Ok(())
    }
}

/// Date à la seconde près (les nanosecondes n'ont rien à faire sur une facture).
fn truncate(date: NaiveDateTime) -> NaiveDateTime {
    date.with_nanosecond(0).unwrap_or(date)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Patient;
    use crate::model::Practitioner;
    use crate::model::invoice::{Issuer, PatientSnapshot};

    fn at(y: i32, m: u32, d: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, m, d)
            .unwrap()
            .and_hms_opt(10, 0, 0)
            .unwrap()
    }

    fn setup() -> (Db, NewInvoice) {
        setup_with(Db::open_in_memory().unwrap())
    }

    fn setup_with(db: Db) -> (Db, NewInvoice) {
        let p = Patient::new(
            "Martin",
            "Léa",
            NaiveDate::from_ymd_opt(1992, 3, 12).unwrap(),
        );
        let patient_id = db.insert_patient(&p).unwrap();
        let practitioner_id = db
            .insert_practitioner(&Practitioner::new("Camille", "Dupont"), "motdepasse")
            .unwrap();
        let new = NewInvoice {
            practitioner_id,
            cabinet_id: None,
            patient_id,
            consultation_id: None,
            amount: Amount(6000),
            payment_method: PaymentMethod::Card,
            paid_on: None,
            snapshot: Snapshot {
                issuer: Issuer::default(),
                patient: PatientSnapshot::from(&p),
                label: "Consultation d'ostéopathie".into(),
                service_date: NaiveDate::from_ymd_opt(2026, 11, 27).unwrap(),
                rate: None,
                original_number: None,
                replaces: None,
            },
        };
        (db, new)
    }

    #[test]
    fn facture_emise_ecrite_durablement() {
        let (path, db) = crate::db::tests::base_fichier("facture-durable");
        let (mut db, new) = setup_with(db);
        let facture = db
            .issue_invoice(&new, at(2026, 3, 2), Numbering::from_start(1))
            .unwrap();
        let avoir = db
            .cancel_invoice(facture.id.unwrap(), at(2026, 3, 3))
            .unwrap();
        assert_eq!(
            db.conn
                .query_row("PRAGMA synchronous", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1,
            "retour au réglage rapide après l'émission"
        );
        // Arrêt sans fermeture : ni `close_cleanly`, ni `Drop`.
        std::mem::forget(db);

        let mut db = Db::open(&path).unwrap();
        assert_eq!(
            db.invoice(facture.id.unwrap()).unwrap().number(),
            "2026-0001"
        );
        assert_eq!(db.invoice(avoir.id.unwrap()).unwrap().number(), "2026-0002");
        let suivante = db
            .issue_invoice(&new, at(2026, 3, 4), Numbering::from_start(1))
            .unwrap();
        assert_eq!(suivante.number(), "2026-0003", "aucun numéro réattribué");
    }

    #[test]
    fn numerotation_continue_par_annee() {
        let (mut db, new) = setup();
        let a = db
            .issue_invoice(&new, at(2026, 1, 2), Numbering::from_start(1))
            .unwrap();
        let b = db
            .issue_invoice(&new, at(2026, 1, 3), Numbering::from_start(1))
            .unwrap();
        let c = db
            .issue_invoice(&new, at(2027, 1, 1), Numbering::from_start(1))
            .unwrap();
        assert_eq!(a.number(), "2026-0001");
        assert_eq!(b.number(), "2026-0002");
        assert_eq!(c.number(), "2027-0001", "on repart à 1 chaque année");
    }

    #[test]
    fn numero_de_reprise() {
        let (mut db, new) = setup();
        let a = db
            .issue_invoice(&new, at(2026, 6, 1), Numbering::from_start(143))
            .unwrap();
        let b = db
            .issue_invoice(&new, at(2026, 6, 1), Numbering::from_start(143))
            .unwrap();
        assert_eq!(a.number(), "2026-0143");
        assert_eq!(b.number(), "2026-0144");
    }

    #[test]
    fn annulation_par_avoir() {
        let (mut db, new) = setup();
        let facture = db
            .issue_invoice(&new, at(2026, 3, 1), Numbering::from_start(1))
            .unwrap();
        let avoir = db
            .cancel_invoice(facture.id.unwrap(), at(2026, 3, 2))
            .unwrap();

        assert_eq!(
            avoir.number(),
            "2026-0002",
            "l'avoir prend le numéro suivant"
        );
        assert_eq!(avoir.amount, Amount(-6000));
        assert_eq!(avoir.cancels, facture.id);
        assert_eq!(
            db.invoice(facture.id.unwrap()).unwrap().cancelled_by,
            avoir.id
        );
        assert!(
            db.cancel_invoice(facture.id.unwrap(), at(2026, 3, 3))
                .is_err(),
            "pas deux fois"
        );
    }

    #[test]
    fn une_facture_est_immuable() {
        let (mut db, new) = setup();
        let f = db
            .issue_invoice(&new, at(2026, 3, 1), Numbering::from_start(1))
            .unwrap();
        let id = f.id.unwrap();
        assert!(
            db.conn
                .execute("UPDATE invoices SET amount_cents = 1 WHERE id = ?1", [id])
                .is_err()
        );
        assert!(
            db.conn
                .execute("DELETE FROM invoices WHERE id = ?1", [id])
                .is_err()
        );
        // Le règlement, lui, peut être saisi après coup.
        let today = NaiveDate::from_ymd_opt(2026, 3, 5).unwrap();
        db.set_payment(id, PaymentMethod::Check, Some(today))
            .unwrap();
        assert_eq!(db.invoice(id).unwrap().paid_on, Some(today));
    }

    #[test]
    fn la_copie_figee_survit_au_changement_du_patient() {
        let (mut db, new) = setup();
        let f = db
            .issue_invoice(&new, at(2026, 3, 1), Numbering::from_start(1))
            .unwrap();
        let mut p = db.patients().unwrap().remove(0);
        p.address_city = "Marseille".into();
        db.update_patient(&p).unwrap();
        assert_eq!(
            db.invoice(f.id.unwrap())
                .unwrap()
                .snapshot
                .patient
                .address_city,
            ""
        );
    }

    /// Une facture importée (numéro d'origine, rang négatif) pour ce praticien.
    fn imported(
        db: &Db,
        new: &NewInvoice,
        source_id: i64,
        number: &str,
        date: NaiveDateTime,
    ) -> i64 {
        let mut snapshot = new.snapshot.clone();
        snapshot.original_number = Some(number.into());
        insert_imported(
            &db.conn,
            &ImportedInvoice {
                source_id,
                practitioner_id: new.practitioner_id,
                cabinet_id: None,
                kind: InvoiceKind::Invoice,
                date,
                patient_id: new.patient_id,
                consultation_id: None,
                amount: Amount(5500),
                payment_method: PaymentMethod::Check,
                paid_on: None,
                cancels: None,
                snapshot: &snapshot,
            },
        )
        .unwrap()
    }

    #[test]
    fn reprise_apres_import() {
        let (mut db, new) = setup();
        let old = imported(&db, &new, 7, "F10234", at(2026, 5, 1));
        imported(&db, &new, 8, "F10233", at(2026, 4, 1));
        assert_eq!(
            db.invoice(old).unwrap().number(),
            "F10234",
            "numéro d'origine conservé"
        );
        assert!(db.invoice(old).unwrap().sequence < 0);

        let numbering = Numbering {
            start: 1,
            resume: Some(InvoiceResume {
                year: 2026,
                next: 10235,
            }),
        };
        let a = db.issue_invoice(&new, at(2026, 6, 1), numbering).unwrap();
        let b = db.issue_invoice(&new, at(2026, 6, 2), numbering).unwrap();
        assert_eq!(a.number(), "2026-10235");
        assert_eq!(b.number(), "2026-10236");
        // Au 1er janvier, la numérotation repart à zéro.
        let c = db.issue_invoice(&new, at(2027, 1, 2), numbering).unwrap();
        assert_eq!(c.number(), "2027-0001");
        // Tri chronologique : la plus récente d'abord, importées comprises.
        let numbers: Vec<String> = db.invoices().unwrap().iter().map(|i| i.number()).collect();
        assert_eq!(
            numbers,
            ["2027-0001", "2026-10236", "2026-10235", "F10234", "F10233"]
        );
    }

    #[test]
    fn reprise_d_une_autre_annee_ignoree() {
        let (mut db, new) = setup();
        imported(&db, &new, 3, "F500", at(2025, 12, 30));
        let numbering = Numbering {
            start: 1,
            resume: Some(InvoiceResume {
                year: 2025,
                next: 501,
            }),
        };
        let a = db.issue_invoice(&new, at(2026, 1, 5), numbering).unwrap();
        assert_eq!(a.number(), "2026-0001");
        // Le numéro de reprise du profil s'applique toujours sans facture dans l'année.
        let (mut db, new) = setup();
        let a = db
            .issue_invoice(&new, at(2026, 1, 5), Numbering::from_start(50))
            .unwrap();
        assert_eq!(a.number(), "2026-0050");
    }

    #[test]
    fn factures_importees_immuables() {
        let (db, new) = setup();
        let id = imported(&db, &new, 9, "F1", at(2026, 2, 1));
        assert!(
            db.conn
                .execute("UPDATE invoices SET snapshot = '{}' WHERE id = ?1", [id])
                .is_err()
        );
        assert!(
            db.conn
                .execute("DELETE FROM invoices WHERE id = ?1", [id])
                .is_err()
        );
        // Le règlement, lui, peut être complété.
        db.set_payment(
            id,
            PaymentMethod::Cash,
            Some(NaiveDate::from_ymd_opt(2026, 2, 3).unwrap()),
        )
        .unwrap();
    }
}
