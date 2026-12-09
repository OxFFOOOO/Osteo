//! Copie et restauration de la base.
//!
//! Une sauvegarde est simplement une copie complète de la base SQLite, en
//! un seul fichier. On la produit avec `VACUUM INTO`, qui écrit une copie
//! cohérente et compacte même pendant que l'application tourne.

use std::fmt;
use std::path::Path;
use std::time::Duration;

use rusqlite::backup::Backup;
use rusqlite::{Connection, OpenFlags};

use super::{Db, migrations};

/// Ce que contient une sauvegarde, pour la montrer avant de restaurer.
#[derive(Debug, Clone, PartialEq)]
pub struct BackupInfo {
    pub version: i64,
    pub patients: i64,
    pub consultations: i64,
    pub invoices: i64,
}

/// Les erreurs possibles, avec un message compréhensible pour l'utilisateur.
///
/// Un `enum` d'erreurs maison plutôt qu'une simple `String` : le code
/// appelant (et les tests) peut distinguer les cas avec un `match`.
#[derive(Debug)]
pub enum BackupError {
    NotABackup,
    TooRecent(i64),
    Corrupted(String),
    Io(String),
    Sql(rusqlite::Error),
}

impl fmt::Display for BackupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BackupError::NotABackup => write!(f, "ce fichier n'est pas une sauvegarde Osteo"),
            BackupError::TooRecent(v) => write!(
                f,
                "cette sauvegarde vient d'une version plus récente d'Osteo (schéma {v}) : mettez le logiciel à jour"
            ),
            BackupError::Corrupted(detail) => write!(f, "la sauvegarde est endommagée ({detail})"),
            BackupError::Io(detail) => write!(f, "{detail}"),
            BackupError::Sql(e) => write!(f, "erreur de base de données : {e}"),
        }
    }
}

/// Grâce à `From`, l'opérateur `?` convertit tout seul une erreur rusqlite
/// en `BackupError`.
impl From<rusqlite::Error> for BackupError {
    fn from(e: rusqlite::Error) -> Self {
        // SQLite répond « file is not a database » à l'ouverture d'un
        // fichier qui n'en est pas une.
        if e.sqlite_error_code() == Some(rusqlite::ErrorCode::NotADatabase) {
            BackupError::NotABackup
        } else {
            BackupError::Sql(e)
        }
    }
}

/// Le fichier est-il une base SQLite en mode WAL ? (octet 18 de l'en-tête)
fn is_wal_file(path: &Path) -> bool {
    use std::io::Read;
    let mut header = [0u8; 19];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut header))
        .is_ok_and(|()| header[18] == 2)
}

/// Vérifie qu'un fichier est une sauvegarde lisible et résume son contenu.
pub fn inspect_backup(path: &Path) -> Result<BackupInfo, BackupError> {
    if !path.is_file() {
        return Err(BackupError::Io(format!(
            "fichier introuvable : {}",
            path.display()
        )));
    }
    // Lecture seule : on ne touche surtout pas au fichier choisi.
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;

    let check: String = conn.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
    if check != "ok" {
        return Err(BackupError::Corrupted(check));
    }

    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    let has_patients: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'patients')",
        [],
        |r| r.get(0),
    )?;
    if version < 1 || !has_patients {
        return Err(BackupError::NotABackup);
    }
    if version > migrations::current_version() {
        return Err(BackupError::TooRecent(version));
    }

    let count = |table: &str| -> Result<i64, BackupError> {
        let exists: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
            [table],
            |r| r.get(0),
        )?;
        if !exists {
            return Ok(0); // table apparue dans une version ultérieure
        }
        Ok(conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))?)
    };

    Ok(BackupInfo {
        version,
        patients: count("patients")?,
        consultations: count("consultations")?,
        invoices: count("invoices")?,
    })
}

impl Db {
    /// Écrit une copie complète de la base dans `path`.
    ///
    /// On écrit d'abord dans un fichier temporaire, puis on le renomme : une
    /// coupure de courant ne peut jamais laisser une sauvegarde à moitié écrite.
    pub fn backup_to(&self, path: &Path) -> Result<(), BackupError> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| {
                BackupError::Io(format!("création du dossier {} : {e}", dir.display()))
            })?;
        }
        let tmp = path.with_extension("tmp");
        let _ = std::fs::remove_file(&tmp); // VACUUM INTO refuse un fichier existant
        let tmp_str = tmp.to_str().ok_or_else(|| {
            BackupError::Io(format!("chemin non pris en charge : {}", tmp.display()))
        })?;

        // Écriture durable : en mode rapide, rien ne garantirait que la copie
        // soit sur le disque avant d'être renommée.
        self.set_durable(true)?;
        let copied = self.conn.execute("VACUUM INTO ?1", [tmp_str]);
        self.set_durable(false)?;
        copied?;
        // La sauvegarde doit être un fichier classique, autonome : une base
        // en mode WAL ne s'ouvre pas toujours en lecture seule (il lui faut
        // un fichier `-shm` à côté).
        if is_wal_file(&tmp) {
            let copy = Connection::open(&tmp)?;
            copy.pragma_update(None, "journal_mode", "DELETE")?;
        }
        std::fs::File::open(&tmp)
            .and_then(|f| f.sync_all())
            .map_err(|e| BackupError::Io(format!("écriture de {} : {e}", tmp.display())))?;
        std::fs::rename(&tmp, path)
            .map_err(|e| BackupError::Io(format!("écriture de {} : {e}", path.display())))?;
        Ok(())
    }

    /// Remplace tout le contenu de la base par celui d'une sauvegarde.
    ///
    /// On utilise l'API « backup » de SQLite à l'envers : les pages de la
    /// sauvegarde sont recopiées dans notre connexion, qui reste ouverte.
    /// Une sauvegarde plus ancienne est ensuite mise à niveau (migrations).
    pub fn restore_from(&mut self, path: &Path) -> Result<BackupInfo, BackupError> {
        let info = inspect_backup(path)?;
        let source = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        // En mode WAL, SQLite refuserait la recopie d'une base dont la taille
        // de page diffère : on la fait en mode classique, puis on revient.
        let wal = self.is_wal();
        self.close_cleanly()?;
        let copied = Backup::new(&source, &mut self.conn)
            .and_then(|backup| backup.run_to_completion(256, Duration::ZERO, None));
        if wal {
            self.activer_wal();
        }
        copied?;
        migrations::run(&mut self.conn)?;
        Ok(info)
    }

    /// Nombre de lignes modifiées depuis l'ouverture de la base : sert à
    /// savoir s'il y a quelque chose de neuf à sauvegarder.
    pub fn total_changes(&self) -> u64 {
        self.conn.total_changes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Patient;
    use crate::model::patient::Sex;
    use chrono::NaiveDate;
    use std::path::PathBuf;

    /// Un dossier temporaire propre à chaque test.
    fn tmp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("osteo-backup-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn db_with(names: &[&str]) -> Db {
        let db = Db::open_in_memory().unwrap();
        for name in names {
            let p = Patient::new(name, "Test", NaiveDate::from_ymd_opt(1990, 1, 1).unwrap());
            db.insert_patient(&p).unwrap();
        }
        db
    }

    #[test]
    fn sauvegarde_en_mode_classique_et_a_jour() {
        use crate::db::tests::{base_fichier, octet_mode};
        let (path, db) = base_fichier("sauvegarde-wal");
        let p = Patient::new(
            "Dupont",
            "Camille",
            NaiveDate::from_ymd_opt(1990, 1, 1).unwrap(),
        );
        db.insert_patient(&p).unwrap();
        // Pas de `close_cleanly` : la donnée n'est encore que dans le `-wal`.
        let copie = path.with_file_name("copie.osteo");
        db.backup_to(&copie).unwrap();
        assert_eq!(octet_mode(&copie), 1, "sauvegarde en mode classique");
        assert_eq!(inspect_backup(&copie).unwrap().patients, 1);
    }

    #[test]
    fn restauration_dans_une_base_wal() {
        use crate::db::tests::base_fichier;
        let dir = tmp_dir("restauration-wal");
        let file = dir.join("copie.osteo");
        db_with(&["Martin", "Bernard"]).backup_to(&file).unwrap();

        let (_, mut db) = base_fichier("restauration-wal");
        db.insert_patient(&Patient::new(
            "Autre",
            "Test",
            NaiveDate::from_ymd_opt(1990, 1, 1).unwrap(),
        ))
        .unwrap();
        db.restore_from(&file).unwrap();
        assert_eq!(db.patients().unwrap().len(), 2);
        assert!(db.is_wal(), "retour au mode WAL après la restauration");
    }

    #[test]
    fn sauvegarde_puis_restauration() {
        let dir = tmp_dir("aller-retour");
        let file = dir.join("copie.osteo");
        let source = db_with(&["Martin", "Bernard"]);
        source.backup_to(&file).unwrap();

        let info = inspect_backup(&file).unwrap();
        assert_eq!(info.patients, 2);
        assert_eq!(info.version, migrations::current_version());

        let mut other = db_with(&["Autre"]);
        other.restore_from(&file).unwrap();
        let names: Vec<String> = other
            .patients()
            .unwrap()
            .into_iter()
            .map(|p| p.family_name)
            .collect();
        assert_eq!(
            names,
            vec!["Bernard", "Martin"],
            "le contenu a été remplacé"
        );
    }

    #[test]
    fn les_documents_suivent_la_sauvegarde() {
        use crate::model::document::{DocumentFields, DocumentFile, ImageFormat};
        use crate::model::image::TINY_PNG;

        let dir = tmp_dir("documents");
        let file = dir.join("copie.osteo");
        let mut db = db_with(&["Martin"]);
        let patient = db.patients().unwrap()[0].id.unwrap();
        let photo = DocumentFile {
            format: ImageFormat::Png,
            data: TINY_PNG.to_vec(),
        };
        let fields = DocumentFields {
            name: "Photo".into(),
            date: NaiveDate::from_ymd_opt(2026, 3, 12).unwrap(),
            description: String::new(),
        };
        let id = db.insert_document(patient, &fields, &photo, None).unwrap();
        db.backup_to(&file).unwrap();

        // Supprimé par erreur… puis retrouvé grâce à la sauvegarde.
        db.delete_document(id).unwrap();
        db.restore_from(&file).unwrap();
        assert_eq!(db.documents(patient).unwrap().len(), 1);
        assert_eq!(db.document_data(id).unwrap(), photo, "contenu identique");
    }

    #[test]
    fn un_fichier_quelconque_est_refuse() {
        let dir = tmp_dir("faux");
        let file = dir.join("notes.osteo");
        std::fs::write(
            &file,
            "ceci n'est pas une base de données, juste du texte assez long",
        )
        .unwrap();
        assert!(matches!(
            inspect_backup(&file),
            Err(BackupError::NotABackup)
        ));
    }

    #[test]
    fn une_base_sqlite_etrangere_est_refusee() {
        let dir = tmp_dir("etrangere");
        let file = dir.join("autre.db");
        let conn = Connection::open(&file).unwrap();
        conn.execute_batch("CREATE TABLE recettes (nom TEXT);")
            .unwrap();
        drop(conn);
        assert!(matches!(
            inspect_backup(&file),
            Err(BackupError::NotABackup)
        ));
    }

    #[test]
    fn une_sauvegarde_trop_recente_est_refusee() {
        let dir = tmp_dir("recente");
        let file = dir.join("futur.osteo");
        db_with(&["Martin"]).backup_to(&file).unwrap();
        Connection::open(&file)
            .unwrap()
            .pragma_update(None, "user_version", 999)
            .unwrap();
        assert!(matches!(
            inspect_backup(&file),
            Err(BackupError::TooRecent(999))
        ));
    }

    #[test]
    fn une_ancienne_sauvegarde_est_mise_a_niveau() {
        let dir = tmp_dir("ancienne");
        let file = dir.join("v1.osteo");
        // Une base telle qu'elle était après la toute première version.
        let mut conn = Connection::open(&file).unwrap();
        migrations::run_until(&mut conn, 1).unwrap();
        conn.execute(
            "INSERT INTO patients (family_name, first_name, birth_date, created_at)
             VALUES ('Martin', 'Léa', '1992-03-12', '2026-01-01')",
            [],
        )
        .unwrap();
        drop(conn);

        let mut db = db_with(&[]);
        let info = db.restore_from(&file).unwrap();
        assert_eq!(info.version, 1);
        assert_eq!(db.patients().unwrap().len(), 1);
        // Les tables des versions suivantes existent maintenant.
        assert!(db.invoices().unwrap().is_empty());
    }

    #[test]
    fn une_sauvegarde_v10_garde_les_sexes() {
        let dir = tmp_dir("v10");
        let file = dir.join("v10.osteo");
        let mut conn = Connection::open(&file).unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        migrations::run_until(&mut conn, 10).unwrap();
        conn.execute_batch(
            "INSERT INTO practitioners (id, family_name, profile, created_at, is_admin)
                 VALUES (1, 'Dupont', '{}', '', 1);
             INSERT INTO patients (id, family_name, birth_date, sex, created_at)
                 VALUES (1, 'Martin', '1992-03-12', 'F', '2026-01-01'),
                        (2, 'Petit', '1980-01-01', 'M', '2026-01-01'),
                        (3, 'Durand', '2000-01-01', NULL, '2026-01-01');
             INSERT INTO consultations (id, patient_id, date, kind, status)
                 VALUES (1, 1, '2026-11-27 10:00:00', 'normal', 'closed');
             INSERT INTO invoices (id, kind, practitioner_id, year, sequence, date, patient_id,
                 consultation_id, amount_cents, payment_method, snapshot)
                 VALUES (1, 'invoice', 1, 2026, 1, '', 1, 1, 5500, 'card', '{}');",
        )
        .unwrap();
        drop(conn);

        let mut db = db_with(&[]);
        let info = db.restore_from(&file).unwrap();
        assert_eq!(info.version, 10);
        let version: i64 = db
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, migrations::current_version());
        let sexes: Vec<Option<Sex>> = db.patients().unwrap().iter().map(|p| p.sex).collect();
        // `patients()` trie par nom : Durand, Martin, Petit.
        assert_eq!(sexes, vec![None, Some(Sex::Female), Some(Sex::Male)]);
        let foreign_keys: bool = db
            .conn
            .pragma_query_value(None, "foreign_keys", |r| r.get(0))
            .unwrap();
        assert!(foreign_keys);
        let broken: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(broken, 0);
    }

    #[test]
    fn drapeaux_et_questionnaires_sauvegardes() {
        use crate::model::Consultation;
        use crate::model::questionnaire::{Mode, QuestionnaireResult, by_code, scoring};

        let dir = tmp_dir("questionnaires");
        let file = dir.join("copie.osteo");
        let source = db_with(&["Martin"]);
        let patient = source.patients().unwrap()[0].id.unwrap();
        let mut c = Consultation::new(patient);
        c.flags.toggle("jaune.kinesio", true);
        let id = source.insert_consultation(&c).unwrap();
        let q = by_code("dn4").unwrap();
        let result = QuestionnaireResult::new(
            id,
            q,
            Mode::Score,
            None,
            scoring::outcome(q, vec![5]),
            chrono::NaiveDateTime::default(),
        );
        source.save_questionnaire_result(&result).unwrap();
        source.backup_to(&file).unwrap();

        let mut db = db_with(&[]);
        db.restore_from(&file).unwrap();
        let restored = &db.consultations_of(patient).unwrap()[0];
        assert!(restored.flags.is_checked("jaune.kinesio"));
        let results = db.questionnaire_results_of(id).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].summary, "Douleur neuropathique probable");
    }
}
