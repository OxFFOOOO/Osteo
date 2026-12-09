//! Accès à la base de données SQLite.
//!
//! Toute la base tient dans un seul fichier (par défaut
//! `~/.local/share/osteo/osteo.db`) une fois Osteo fermé ; pendant qu'il
//! tourne, deux fichiers annexes (`-wal`, `-shm`) l'accompagnent (voir
//! `activer_wal`). On peut en choisir un autre avec la
//! variable d'environnement `OSTEO_DB`, pratique pour tester sans toucher
//! aux vraies données : `OSTEO_DB=/tmp/essai.db cargo run`.
//!
//! Les requêtes sont rangées par thème (`patients.rs`, plus tard
//! `consultations.rs`, `factures.rs`…), chacune ajoutant des méthodes à `Db`.

mod backup;
mod cabinets;
mod consultations;
mod documents;
mod images;
mod import;
mod invoice_emails;
mod invoices;
mod migrations;
mod patients;
mod practitioners;
mod questionnaires;
mod settings;
mod templates;

use std::path::{Path, PathBuf};

use rusqlite::Connection;

pub use rusqlite::Error;
pub type Result<T> = std::result::Result<T, Error>;

/// Une action refusée par une règle métier (et non par une panne) : la base
/// n'a pas été modifiée. Elle voyage dans l'erreur rusqlite
/// (`Error::ToSqlConversionFailure`, la seule variante qui porte une erreur
/// quelconque sans feature supplémentaire), pour garder un seul `Result` ;
/// `refusal(&erreur)` la retrouve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Il ne resterait aucun administrateur actif.
    LastAdmin,
    /// Il ne resterait aucun cabinet actif.
    LastCabinet,
    /// Un administrateur ne peut pas se retirer lui-même.
    SelfRetirement,
    /// On ne supprime pas le cabinet dans lequel on travaille.
    CabinetInUse,
    /// Un modèle de consultation doit avoir un nom.
    TemplateNameEmpty,
    /// Le praticien a déjà un modèle de ce nom.
    TemplateNameTaken,
}

impl Refusal {
    /// Le message affiché à l'utilisateur.
    pub fn message(self) -> &'static str {
        match self {
            Refusal::LastAdmin => "Il faut au moins un administrateur.",
            Refusal::LastCabinet => "Il faut au moins un cabinet.",
            Refusal::SelfRetirement => "Vous ne pouvez pas vous retirer vous-même.",
            Refusal::CabinetInUse => "Changez d'abord de cabinet : vous travaillez dans celui-ci.",
            Refusal::TemplateNameEmpty => "Donnez un nom au modèle.",
            Refusal::TemplateNameTaken => "Vous avez déjà un modèle de ce nom.",
        }
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for Refusal {}

/// `Refusal` → erreur rusqlite, pour l'opérateur `?`.
impl From<Refusal> for Error {
    fn from(refusal: Refusal) -> Self {
        Error::ToSqlConversionFailure(Box::new(refusal))
    }
}

/// Le refus métier contenu dans cette erreur, s'il y en a un.
pub fn refusal(error: &Error) -> Option<Refusal> {
    match error {
        Error::ToSqlConversionFailure(inner) => inner.downcast_ref::<Refusal>().copied(),
        _ => None,
    }
}

/// Le texte à afficher pour une erreur : le message du refus s'il y en a un,
/// sinon l'erreur technique précédée de `context` (« Retrait impossible »…).
pub fn describe(error: &Error, context: &str) -> String {
    match refusal(error) {
        Some(refusal) => refusal.message().to_string(),
        None => format!("{context} : {error}"),
    }
}

pub use backup::{BackupInfo, inspect_backup};
pub use cabinets::{CabinetRemoval, CabinetSummary};
pub use consultations::ConsultationCount;
pub use invoices::{NewInvoice, Numbering};
pub use patients::DeletionSummary;
pub use practitioners::RetirementSummary;

pub struct Db {
    conn: Connection,
    /// Le mode WAL est-il actif ? (voir `activer_wal`)
    wal: bool,
}

impl Db {
    /// Ouvre (ou crée) la base à son emplacement habituel.
    pub fn open_default() -> Result<Self> {
        Self::open(&default_path())
    }

    /// Ouvre (ou crée) la base au chemin donné.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            // Si le dossier ne peut pas être créé, l'ouverture échouera
            // juste après avec un message clair : on ignore l'erreur ici.
            let _ = std::fs::create_dir_all(dir);
        }
        Self::from_connection(Connection::open(path)?)
    }

    /// Base temporaire en mémoire, pour les tests.
    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    /// Accès direct à la connexion, réservé aux tests (pour simuler des
    /// situations particulières).
    #[cfg(test)]
    pub fn conn_for_tests(&self) -> &Connection {
        &self.conn
    }

    fn from_connection(conn: Connection) -> Result<Self> {
        // Les clés étrangères ne sont pas vérifiées par défaut dans SQLite.
        conn.pragma_update(None, "foreign_keys", true)?;
        let mut db = Self { conn, wal: false };
        db.activer_wal();
        migrations::run(&mut db.conn)?;
        Ok(db)
    }

    /// Passe la base en mode WAL (« write-ahead log »), si c'est possible.
    ///
    /// En mode classique, chaque enregistrement réécrit un journal puis
    /// attend que le disque confirme l'écriture (7 à 24 ms mesurés). En mode
    /// WAL, un enregistrement ajoute simplement ses pages au bout du fichier
    /// `-wal` ; avec `synchronous = NORMAL`, on n'attend plus le disque à
    /// chaque fois, seulement quand ces pages sont reportées dans la base.
    ///
    /// Ce qu'on y gagne et ce qu'on y risque :
    /// - un plantage d'Osteo ne perd rien (le système garde les écritures) ;
    /// - une coupure de courant n'abîme jamais la base, mais peut annuler
    ///   les toutes dernières secondes d'enregistrement : c'est pourquoi les
    ///   factures passent par `durably`, qui attend le disque.
    ///
    /// Si le mode WAL est impossible (base en mémoire, dossier réseau…),
    /// SQLite répond par un autre mode : on reste alors en mode classique,
    /// sans rien dire, comme avant.
    fn activer_wal(&mut self) {
        let mode: Result<String> =
            self.conn
                .pragma_update_and_check(None, "journal_mode", "WAL", |row| row.get(0));
        self.wal = matches!(mode, Ok(m) if m.eq_ignore_ascii_case("wal"));
        if self.wal {
            // En cas d'échec, on reste en FULL (le défaut) : plus lent, aussi sûr.
            let _ = self.conn.pragma_update(None, "synchronous", "NORMAL");
        }
    }

    /// Le mode WAL est-il actif ?
    pub fn is_wal(&self) -> bool {
        self.wal
    }

    /// Exécute `f` en attendant que le disque confirme chaque écriture
    /// (`synchronous = FULL`), puis revient au réglage rapide, même si `f`
    /// échoue. Sert aux écritures qu'une coupure de courant ne doit jamais
    /// annuler : une facture émise (son numéro ne doit jamais resservir),
    /// un import, une sauvegarde.
    pub fn durably<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.set_durable(true)?;
        let result = f(self);
        let back = self.set_durable(false);
        let value = result?;
        back?;
        Ok(value)
    }

    /// Bascule entre l'écriture durable (`FULL`) et rapide (`NORMAL`). Sans
    /// WAL, on reste toujours en `FULL` (le réglage par défaut) : rien à faire.
    /// SQLite ignore ce réglage au milieu d'une transaction : on l'appelle
    /// toujours en dehors.
    fn set_durable(&self, durable: bool) -> Result<()> {
        if !self.wal {
            return Ok(());
        }
        let level = if durable { "FULL" } else { "NORMAL" };
        self.conn.pragma_update(None, "synchronous", level)
    }

    /// Reporte tout dans le fichier principal et repasse en mode classique :
    /// les fichiers `-wal` et `-shm` disparaissent, la base redevient un
    /// fichier unique (sûr pour Syncthing ou une copie à la main). Appelé à la
    /// fermeture d'Osteo ; sans effet si c'est déjà fait. La prochaine
    /// ouverture repasse en WAL.
    pub fn close_cleanly(&mut self) -> Result<()> {
        if !self.wal {
            return Ok(());
        }
        let mode: String =
            self.conn
                .pragma_update_and_check(None, "journal_mode", "DELETE", |row| row.get(0))?;
        if mode.eq_ignore_ascii_case("delete") {
            self.wal = false;
        }
        Ok(())
    }
}

/// Filet de sécurité : si la base est refermée sans passer par
/// `close_cleanly` (fin d'un test, sortie imprévue), on le fait ici.
impl Drop for Db {
    fn drop(&mut self) {
        let _ = self.close_cleanly();
    }
}

pub fn default_path() -> PathBuf {
    if let Some(path) = std::env::var_os("OSTEO_DB") {
        return PathBuf::from(path);
    }
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("osteo")
        .join("osteo.db")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Une base fichier neuve dans un dossier temporaire propre au test
    /// (les tests tournent en parallèle : un dossier chacun).
    pub(crate) fn base_fichier(nom: &str) -> (PathBuf, Db) {
        let dir = std::env::temp_dir().join(format!("osteo-db-{}-{nom}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("osteo.db");
        let db = Db::open(&path).unwrap();
        (path, db)
    }

    /// Le fichier annexe `suffixe` (« -wal », « -shm ») existe-t-il ?
    pub(crate) fn annexe(path: &Path, suffixe: &str) -> bool {
        let mut name = path.as_os_str().to_owned();
        name.push(suffixe);
        Path::new(&name).exists()
    }

    /// L'octet 18 de l'en-tête SQLite : 1 = mode classique, 2 = WAL.
    pub(crate) fn octet_mode(path: &Path) -> u8 {
        std::fs::read(path).unwrap()[18]
    }

    fn synchronous(db: &Db) -> i64 {
        db.conn
            .query_row("PRAGMA synchronous", [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn mode_wal_sur_une_base_fichier() {
        let (_, db) = base_fichier("wal");
        assert!(db.is_wal());
        let mode: String = db
            .conn
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
        assert_eq!(synchronous(&db), 1, "NORMAL");
    }

    #[test]
    fn base_en_memoire_reste_en_mode_classique() {
        let db = Db::open_in_memory().unwrap();
        assert!(!db.is_wal());
    }

    #[test]
    fn durably_retablit_le_reglage_rapide() {
        let (_, mut db) = base_fichier("durably");
        let pendant = db.durably(|db| Ok(synchronous(db))).unwrap();
        assert_eq!(pendant, 2, "FULL pendant l'opération");
        assert_eq!(synchronous(&db), 1, "NORMAL après");

        let echec: Result<()> = db.durably(|_| Err(Error::QueryReturnedNoRows));
        assert!(echec.is_err());
        assert_eq!(synchronous(&db), 1, "NORMAL même après une erreur");
    }

    #[test]
    fn fermeture_propre_sans_fichier_annexe() {
        let (path, mut db) = base_fichier("fermeture");
        let p = crate::model::Patient::new(
            "Dupont",
            "Camille",
            chrono::NaiveDate::from_ymd_opt(1990, 1, 1).unwrap(),
        );
        db.insert_patient(&p).unwrap();
        assert!(annexe(&path, "-wal"), "le WAL existe pendant l'utilisation");

        db.close_cleanly().unwrap();
        assert!(!annexe(&path, "-wal"));
        assert!(!annexe(&path, "-shm"));
        assert_eq!(octet_mode(&path), 1, "fichier classique, autonome");
        drop(db);

        let db = Db::open(&path).unwrap();
        assert!(db.is_wal(), "l'ouverture suivante repasse en WAL");
        assert_eq!(db.patients().unwrap().len(), 1);
    }

    #[test]
    fn close_cleanly_deux_fois_sans_erreur() {
        let (_, mut db) = base_fichier("deux-fois");
        db.close_cleanly().unwrap();
        db.close_cleanly().unwrap();
        assert!(!db.is_wal());
    }

    fn patient_fictif(nom: &str) -> crate::model::Patient {
        crate::model::Patient::new(
            nom,
            "Camille",
            chrono::NaiveDate::from_ymd_opt(1990, 1, 1).unwrap(),
        )
    }

    #[test]
    fn texte_retrouve_apres_fermeture_et_reouverture() {
        let (path, mut db) = base_fichier("reouverture");
        let patient = db.insert_patient(&patient_fictif("Dupont")).unwrap();
        let mut c = crate::model::Consultation::new(patient);
        c.id = Some(db.insert_consultation(&c).unwrap());
        // Comme l'enregistrement automatique : plusieurs mises à jour.
        for motif in [
            "Lombalgie",
            "Lombalgie aiguë",
            "Lombalgie aiguë depuis 3 jours",
        ] {
            c.reason = motif.into();
            db.update_consultation(&c).unwrap();
        }
        db.close_cleanly().unwrap();
        drop(db);

        let db = Db::open(&path).unwrap();
        let lues = db.consultations_of(patient).unwrap();
        assert_eq!(lues[0].reason, "Lombalgie aiguë depuis 3 jours");
    }

    /// Les centiles 50 et 95 d'une série de durées, en millisecondes.
    fn centiles(mut durees: Vec<std::time::Duration>) -> (f64, f64) {
        durees.sort();
        let ms = |i: usize| durees[i].as_secs_f64() * 1000.0;
        (ms(durees.len() / 2), ms(durees.len() * 95 / 100))
    }

    /// Une base fictive de la taille d'une vraie patientèle : 6 000 patients
    /// et 14 000 consultations (noms générés, aucune donnée réelle).
    fn grosse_base(nom: &str) -> (PathBuf, Db, Vec<crate::model::Consultation>) {
        let (path, db) = base_fichier(nom);
        db.conn.execute_batch("BEGIN").unwrap();
        let mut consultations = Vec::new();
        for i in 0..6000 {
            let id = db
                .insert_patient(&patient_fictif(&format!("Patient{i:04}")))
                .unwrap();
            for _ in 0..(if i % 3 == 0 { 3 } else { 2 }) {
                if consultations.len() < 14_000 {
                    let mut c = crate::model::Consultation::new(id);
                    c.reason = "Lombalgie ".repeat(50);
                    c.id = Some(db.insert_consultation(&c).unwrap());
                    consultations.push(c);
                }
            }
        }
        db.conn.execute_batch("COMMIT").unwrap();
        (path, db, consultations)
    }

    /// 200 enregistrements automatiques d'une consultation, chronométrés.
    fn chronometrer_enregistrements(db: &Db, c: &mut crate::model::Consultation) -> (f64, f64) {
        let mut durees = Vec::new();
        for i in 0..200 {
            c.reason = format!("Lombalgie, saisie n° {i}");
            let debut = std::time::Instant::now();
            db.update_consultation(c).unwrap();
            durees.push(debut.elapsed());
        }
        centiles(durees)
    }

    /// Mesure (spec 014) : `cargo test --release mesure_enregistrements --
    /// --ignored --nocapture`. Sur une base fictive, jamais la vraie.
    #[test]
    #[ignore]
    fn mesure_enregistrements() {
        let (_, mut db, consultations) = grosse_base("mesure");
        let mut c = consultations[7000].clone();

        // Liste des patients : relecture complète ou un seul patient.
        let (mut complete, mut un_seul) = (Vec::new(), Vec::new());
        for i in 0..50 {
            let debut = std::time::Instant::now();
            let mut liste = db.patients().unwrap();
            complete.push(debut.elapsed());

            let id = liste[i * 100].id.unwrap();
            let debut = std::time::Instant::now();
            liste.retain(|p| p.id != Some(id));
            let patient = db.patient(id).unwrap();
            let at = liste
                .binary_search_by(|p| crate::model::patient::list_order(p, &patient))
                .unwrap_or_else(|at| at);
            liste.insert(at, patient);
            un_seul.push(debut.elapsed());
        }
        let (p50, p95) = centiles(complete);
        println!("Liste des patients, relecture complète      : p50 {p50:.2} ms, p95 {p95:.2} ms");
        let (p50, p95) = centiles(un_seul);
        println!("Liste des patients, un seul patient         : p50 {p50:.2} ms, p95 {p95:.2} ms");

        let (p50, p95) = chronometrer_enregistrements(&db, &mut c);
        println!("Enregistrement automatique, mode WAL       : p50 {p50:.2} ms, p95 {p95:.2} ms");

        db.close_cleanly().unwrap();
        db.conn.pragma_update(None, "synchronous", "FULL").unwrap();
        let (p50, p95) = chronometrer_enregistrements(&db, &mut c);
        println!("Enregistrement automatique, mode classique : p50 {p50:.2} ms, p95 {p95:.2} ms");
    }

    /// Processus « enfant » du test d'arrêt brutal : écrit en boucle dans la
    /// base indiquée par `OSTEO_ECRIVAIN`, jusqu'à être tué. Sans cette
    /// variable, il ne fait rien.
    #[test]
    #[ignore]
    fn ecrivain_enfant() {
        let Some(path) = std::env::var_os("OSTEO_ECRIVAIN") else {
            return;
        };
        let db = Db::open(Path::new(&path)).unwrap();
        let patient = db.insert_patient(&patient_fictif("Ecrivain")).unwrap();
        let mut c = crate::model::Consultation::new(patient);
        c.id = Some(db.insert_consultation(&c).unwrap());
        // Signal au parent : la base est ouverte et a reçu une écriture.
        println!("ECRIVAIN PRET");
        // Jusqu'à être tué par le parent.
        for i in 0u64..=u64::MAX {
            c.reason = format!("Saisie n° {i} ").repeat(20);
            db.update_consultation(&c).unwrap();
            if i % 10 == 0 {
                db.insert_patient(&patient_fictif(&format!("Patient{i}")))
                    .unwrap();
            }
        }
    }

    /// Lance `iterations` fois un écrivain, le tue en pleine écriture (SIGKILL)
    /// et vérifie que la base se rouvre intacte. Ne simule pas une coupure de
    /// courant (le système garde ses caches) : ça, c'est la garantie de SQLite.
    fn arrets_brutaux(nom: &str, iterations: u64) {
        let (path, db) = base_fichier(nom);
        drop(db);
        for i in 0..iterations {
            let mut enfant = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "db::tests::ecrivain_enfant",
                    "--exact",
                    "--ignored",
                    "--nocapture",
                ])
                .env("OSTEO_ECRIVAIN", &path)
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap();
            // On attend que l'écrivain ait commencé (la machine peut être
            // chargée par les autres tests), puis on le laisse écrire.
            let sortie = enfant.stdout.take().unwrap();
            let pret = std::io::BufRead::lines(std::io::BufReader::new(sortie))
                .map_while(|l| l.ok())
                .any(|l| l.contains("ECRIVAIN PRET"));
            assert!(pret, "l'écrivain n'a pas démarré");
            // Délai variable, sans hasard : 50 à 300 ms.
            let delai = 50 + (i * 37) % 251;
            std::thread::sleep(std::time::Duration::from_millis(delai));
            enfant.kill().unwrap();
            enfant.wait().unwrap();

            let db = Db::open(&path).unwrap();
            let verdict: String = db
                .conn
                .query_row("PRAGMA integrity_check", [], |r| r.get(0))
                .unwrap();
            assert_eq!(verdict, "ok", "base abîmée à l'itération {i}");
            // L'écrivain a bien travaillé (sinon le test ne prouverait rien) :
            // chaque passage ajoute au moins le patient « Ecrivain ».
            assert!(
                db.patients().unwrap().len() as u64 > i,
                "l'écrivain n'a rien écrit"
            );
        }
    }

    #[test]
    fn arret_brutal_court() {
        arrets_brutaux("arret-court", 3);
    }

    /// `cargo test --release arret_brutal_pendant_ecritures -- --ignored
    /// --nocapture` (100 itérations, ou `OSTEO_ITERATIONS`).
    #[test]
    #[ignore]
    fn arret_brutal_pendant_ecritures() {
        let iterations = std::env::var("OSTEO_ITERATIONS")
            .ok()
            .and_then(|n| n.parse().ok())
            .unwrap_or(100);
        arrets_brutaux("arret-long", iterations);
        println!("{iterations} arrêts brutaux : base intacte à chaque fois");
    }
}
