//! Requêtes sur les praticiens et leurs mots de passe.

use chrono::NaiveDateTime;
use chrono::{Local, Timelike};
use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params};

use super::{Db, Refusal, Result};
use crate::auth;
use crate::model::Practitioner;
use crate::model::practitioner::Profile;

fn from_row(row: &Row) -> rusqlite::Result<Practitioner> {
    let profile: String = row.get("profile")?;
    let hash: Option<String> = row.get("password_hash")?;
    Ok(Practitioner {
        id: Some(row.get("id")?),
        first_name: row.get("first_name")?,
        family_name: row.get("family_name")?,
        has_password: hash.is_some(),
        is_admin: row.get("is_admin")?,
        retired_at: row.get("retired_at")?,
        // Profil illisible (base modifiée à la main) : on repart des défauts.
        profile: serde_json::from_str::<Profile>(&profile)
            .unwrap_or_default()
            .normalize(),
    })
}

fn profile_json(p: &Practitioner) -> String {
    serde_json::to_string(&p.profile).expect("Profile se sérialise toujours")
}

/// Crée un praticien **sans mot de passe** (repris d'un autre logiciel) :
/// il le choisira à sa première connexion.
pub(super) fn insert_without_password(conn: &Connection, p: &Practitioner) -> Result<i64> {
    conn.execute(
        "INSERT INTO practitioners (first_name, family_name, password_hash, profile, created_at)
         VALUES (?1, ?2, NULL, ?3, ?4)",
        params![
            p.first_name,
            p.family_name,
            profile_json(p),
            Local::now().naive_local()
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Met à jour le nom et le profil (aussi utilisable dans une transaction).
pub(super) fn update(conn: &Connection, p: &Practitioner) -> Result<()> {
    let id = p.id.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
    conn.execute(
        "UPDATE practitioners SET first_name = ?1, family_name = ?2, profile = ?3 WHERE id = ?4",
        params![p.first_name, p.family_name, profile_json(p), id],
    )?;
    Ok(())
}

/// Ce que la confirmation du retrait d'un praticien affiche : ce qui sera
/// conservé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetirementSummary {
    pub name: String,
    pub consultations: usize,
    /// Dont les consultations pas encore clôturées.
    pub in_progress: usize,
    pub invoices: usize,
    pub credit_notes: usize,
    pub is_admin: bool,
}

/// Reste-t-il un administrateur actif autre que `id` ?
fn other_active_admin(conn: &Connection, id: i64) -> Result<bool> {
    conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM practitioners
                         WHERE is_admin = 1 AND retired_at IS NULL AND id <> ?1)",
        [id],
        |r| r.get(0),
    )
}

impl Db {
    /// Tous les praticiens, triés par nom, **retirés compris** (la
    /// chronologie des consultations doit pouvoir les nommer). Les écrans qui
    /// ne veulent que les actifs filtrent avec `Practitioner::is_active`.
    pub fn practitioners(&self) -> Result<Vec<Practitioner>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, first_name, family_name, password_hash, profile, is_admin, retired_at
             FROM practitioners
             ORDER BY family_name COLLATE NOCASE, first_name COLLATE NOCASE",
        )?;
        stmt.query_map([], from_row)?.collect()
    }

    pub fn practitioner(&self, id: i64) -> Result<Practitioner> {
        self.conn.query_row(
            "SELECT id, first_name, family_name, password_hash, profile, is_admin, retired_at
             FROM practitioners WHERE id = ?1",
            [id],
            from_row,
        )
    }

    /// Crée un praticien avec son mot de passe ; renvoie son identifiant.
    /// Il est administrateur si `p.is_admin`, et **toujours** s'il est le
    /// premier : une installation n'est jamais sans administrateur.
    pub fn insert_practitioner(&self, p: &Practitioner, password: &str) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO practitioners
                 (first_name, family_name, password_hash, profile, created_at, is_admin)
             VALUES (?1, ?2, ?3, ?4, ?5,
                     ?6 OR NOT EXISTS (SELECT 1 FROM practitioners))",
            params![
                p.first_name,
                p.family_name,
                auth::hash(password),
                profile_json(p),
                Local::now().naive_local(),
                p.is_admin
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Met à jour le nom et le profil (jamais le mot de passe).
    pub fn update_practitioner(&self, p: &Practitioner) -> Result<()> {
        update(&self.conn, p)
    }

    pub fn set_password(&self, id: i64, password: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE practitioners SET password_hash = ?1 WHERE id = ?2",
            params![auth::hash(password), id],
        )?;
        Ok(())
    }

    /// Le mot de passe est-il le bon ? (Faux s'il n'a pas encore été défini.)
    pub fn check_password(&self, id: i64, password: &str) -> Result<bool> {
        let hash: Option<String> = self
            .conn
            .query_row(
                "SELECT password_hash FROM practitioners WHERE id = ?1",
                [id],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        Ok(hash.is_some_and(|h| auth::verify(password, &h)))
    }

    /// Donne ou retire le statut d'administrateur à un praticien actif.
    /// Refusé (`Refusal::LastAdmin`) s'il n'en resterait aucun.
    pub fn set_admin(&mut self, id: i64, admin: bool) -> Result<()> {
        // « IMMEDIATE » : personne ne peut changer les statuts entre notre
        // vérification et notre écriture.
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if !admin && !other_active_admin(&tx, id)? {
            return Err(Refusal::LastAdmin.into());
        }
        let changed = tx.execute(
            "UPDATE practitioners SET is_admin = ?1 WHERE id = ?2 AND retired_at IS NULL",
            params![admin, id],
        )?;
        if changed == 0 {
            // Praticien inconnu ou retiré : rien à faire.
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        tx.commit()
    }

    /// Retire un praticien qui quitte le cabinet : il ne peut plus se
    /// connecter et perd son statut d'administrateur. Rien d'autre ne change :
    /// ses consultations, factures, SIRET et son mot de passe restent (on peut
    /// le réintégrer). `by` est l'administrateur qui le retire.
    pub fn retire_practitioner(&mut self, id: i64, by: i64, now: NaiveDateTime) -> Result<()> {
        if id == by {
            return Err(Refusal::SelfRetirement.into());
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let is_admin: bool = tx.query_row(
            "SELECT is_admin FROM practitioners WHERE id = ?1",
            [id],
            |r| r.get(0),
        )?;
        if is_admin && !other_active_admin(&tx, id)? {
            return Err(Refusal::LastAdmin.into());
        }
        tx.execute(
            "UPDATE practitioners SET retired_at = ?1, is_admin = 0
              WHERE id = ?2 AND retired_at IS NULL",
            params![now.with_nanosecond(0).unwrap_or(now), id],
        )?;
        tx.commit()
    }

    /// Annule le retrait : le praticien peut de nouveau se connecter (avec
    /// son ancien mot de passe). Il ne redevient pas administrateur.
    pub fn reinstate_practitioner(&self, id: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE practitioners SET retired_at = NULL WHERE id = ?1",
            [id],
        )?;
        Ok(())
    }

    /// Ce qu'un praticien laisse derrière lui s'il est retiré.
    pub fn retirement_summary(&self, id: i64) -> Result<RetirementSummary> {
        let p = self.practitioner(id)?;
        // Les consultations des patients supprimés (RGPD) ne comptent plus.
        let (consultations, in_progress): (i64, i64) = self.conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(c.status = 'in_progress'), 0)
               FROM consultations c JOIN patients p ON p.id = c.patient_id
              WHERE c.practitioner_id = ?1 AND p.deleted_at IS NULL",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let (invoices, credit_notes): (i64, i64) = self.conn.query_row(
            "SELECT COALESCE(SUM(kind = 'invoice'), 0), COALESCE(SUM(kind = 'credit_note'), 0)
               FROM invoices WHERE practitioner_id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok(RetirementSummary {
            name: p.full_name(),
            consultations: consultations as usize,
            in_progress: in_progress as usize,
            invoices: invoices as usize,
            credit_notes: credit_notes as usize,
            is_admin: p.is_admin,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creation_connexion_et_profil() {
        let db = Db::open_in_memory().unwrap();
        let mut p = Practitioner::new("Camille", "Dupont");
        let id = db.insert_practitioner(&p, "mot de passe solide").unwrap();

        assert!(db.check_password(id, "mot de passe solide").unwrap());
        assert!(!db.check_password(id, "mauvais").unwrap());
        assert!(!db.check_password(999, "mot de passe solide").unwrap());

        p.id = Some(id);
        p.profile.theme = "gruvbox".into();
        db.update_practitioner(&p).unwrap();
        let read = db.practitioner(id).unwrap();
        assert_eq!(read.profile.theme, "gruvbox");
        assert!(read.has_password);

        db.set_password(id, "nouveau mot de passe").unwrap();
        assert!(db.check_password(id, "nouveau mot de passe").unwrap());
        assert!(!db.check_password(id, "mot de passe solide").unwrap());
    }

    #[test]
    fn le_mot_de_passe_n_est_jamais_stocke_en_clair() {
        let db = Db::open_in_memory().unwrap();
        let id = db
            .insert_practitioner(&Practitioner::new("A", "B"), "secret123")
            .unwrap();
        let stored: String = db
            .conn
            .query_row(
                "SELECT password_hash FROM practitioners WHERE id = ?1",
                [id],
                |r| r.get(0),
            )
            .unwrap();
        assert!(!stored.contains("secret123"));
    }

    fn three() -> (Db, i64, i64, i64) {
        let db = Db::open_in_memory().unwrap();
        let a = db
            .insert_practitioner(&Practitioner::new("Camille", "Dupont"), "motdepasse")
            .unwrap();
        let b = db
            .insert_practitioner(&Practitioner::new("Alex", "Martin"), "motdepasse")
            .unwrap();
        let mut admin = Practitioner::new("Sam", "Leroy");
        admin.is_admin = true;
        let c = db.insert_practitioner(&admin, "motdepasse").unwrap();
        (db, a, b, c)
    }

    fn now() -> NaiveDateTime {
        chrono::NaiveDate::from_ymd_opt(2026, 11, 29)
            .unwrap()
            .and_hms_opt(10, 0, 0)
            .unwrap()
    }

    #[test]
    fn le_premier_praticien_est_administrateur() {
        let (mut db, a, b, c) = three();
        assert!(db.practitioner(a).unwrap().is_admin, "premier : toujours");
        assert!(!db.practitioner(b).unwrap().is_admin, "case décochée");
        assert!(db.practitioner(c).unwrap().is_admin, "case cochée");
        // Un praticien repris d'un autre logiciel ne l'est jamais.
        let tx = db.conn.transaction().unwrap();
        let mut imported = Practitioner::new("Import", "É");
        imported.is_admin = true;
        let d = insert_without_password(&tx, &imported).unwrap();
        tx.commit().unwrap();
        assert!(!db.practitioner(d).unwrap().is_admin);
    }

    #[test]
    fn toujours_un_administrateur() {
        let (mut db, a, b, c) = three();
        db.set_admin(c, false).unwrap();
        let refus = db.set_admin(a, false).unwrap_err();
        assert_eq!(crate::db::refusal(&refus), Some(Refusal::LastAdmin));
        assert!(db.practitioner(a).unwrap().is_admin);
        db.set_admin(b, true).unwrap();
        db.set_admin(a, false).unwrap();
        assert!(!db.practitioner(a).unwrap().is_admin);
        // Le trigger veille aussi, même sans passer par `set_admin`.
        assert!(
            db.conn
                .execute("UPDATE practitioners SET is_admin = 0", [])
                .is_err()
        );
    }

    #[test]
    fn retrait_et_reintegration() {
        let (mut db, a, b, c) = three();
        db.set_membership(
            b,
            {
                db.conn
                    .execute("INSERT INTO cabinets (data) VALUES ('{}')", [])
                    .unwrap();
                db.conn.last_insert_rowid()
            },
            "123",
        )
        .unwrap();

        let refus = db.retire_practitioner(a, a, now()).unwrap_err();
        assert_eq!(crate::db::refusal(&refus), Some(Refusal::SelfRetirement));

        db.retire_practitioner(b, a, now()).unwrap();
        let retired = db.practitioner(b).unwrap();
        assert_eq!(retired.retired_at, Some(now()));
        assert!(!retired.is_active());
        assert_eq!(db.memberships_of(b).unwrap()[0].siret, "123");
        assert_eq!(db.practitioners().unwrap().len(), 3, "toujours listé");

        // Un retiré ne peut pas devenir administrateur.
        assert!(db.set_admin(b, true).is_err());

        // Un administrateur retiré perd son statut ; pas le dernier.
        db.retire_practitioner(c, a, now()).unwrap();
        assert!(!db.practitioner(c).unwrap().is_admin);
        db.reinstate_practitioner(c).unwrap();
        db.set_admin(c, true).unwrap();
        db.retire_practitioner(a, c, now()).unwrap();
        let refus = db.retire_practitioner(c, b, now()).unwrap_err();
        assert_eq!(crate::db::refusal(&refus), Some(Refusal::LastAdmin));

        db.reinstate_practitioner(b).unwrap();
        let back = db.practitioner(b).unwrap();
        assert!(back.is_active());
        assert!(!back.is_admin);
        assert!(db.check_password(b, "motdepasse").unwrap());
    }

    #[test]
    fn resume_du_retrait() {
        let (db, _, b, _) = three();
        db.conn
            .execute_batch(&format!(
                "INSERT INTO patients (id, family_name, first_name, birth_date, created_at)
                     VALUES (1, 'Martin', 'Léa', '1992-03-12', '2026-01-01'),
                            (2, 'Effacé', '', '1990-01-01', '2026-01-01');
                 UPDATE patients SET deleted_at = '2026-11-01' WHERE id = 2;
                 INSERT INTO consultations (patient_id, date, kind, status, practitioner_id)
                     VALUES (1, '2026-11-27 10:00:00', 'normal', 'closed', {b}),
                            (1, '2026-11-28 10:00:00', 'normal', 'in_progress', {b}),
                            (2, '2026-11-28 11:00:00', 'normal', 'closed', {b});"
            ))
            .unwrap();
        let s = db.retirement_summary(b).unwrap();
        assert_eq!(s.name, "Alex MARTIN");
        assert_eq!((s.consultations, s.in_progress), (2, 1));
        assert_eq!((s.invoices, s.credit_notes), (0, 0));
        assert!(!s.is_admin);
    }
}
