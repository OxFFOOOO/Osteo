//! Lecture d'une base LibreOsteo (dossier `data` : `db.sqlite3` et `media/`).
//!
//! La base est ouverte en **lecture seule** et « immuable » : SQLite n'y
//! écrit rien, pas même un fichier de journal. Les correspondances entre les
//! tables LibreOsteo et Osteo sont décrites dans
//! specs/002-libreosteo-import/contracts/libreosteo-source.md.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;
use std::path::Path;

use chrono::{Datelike, Local, NaiveDate, NaiveDateTime};
use rusqlite::{Connection, OpenFlags};

use super::{
    ImportPlan, PlannedCabinet, PlannedConsultation, PlannedDoctor, PlannedDocument,
    PlannedInvoice, PlannedMembership, PlannedPatient, PlannedPractitioner, Warning, WarningKind,
    parse_cents, parse_counter, utc_to_local,
};
use crate::model::Patient;
use crate::model::cabinet::Cabinet;
use crate::model::consultation::{Consultation, Kind, Status, TextField};
use crate::model::document::{DocumentFields, DocumentFile, MAX_SIZE};
use crate::model::invoice::{InvoiceKind, Issuer, PatientSnapshot, PaymentMethod, Snapshot};
use crate::model::money::Amount;
use crate::model::patient::{Laterality, Sex};
use crate::model::practitioner::{InvoiceResume, Practitioner, Rate};

/// Les tables indispensables, avec leurs colonnes indispensables.
const REQUIRED: &[(&str, &[&str])] = &[
    ("auth_user", &["id", "first_name", "last_name"]),
    (
        "libreosteoweb_officesettings",
        &[
            "id",
            "office_name",
            "office_address_street",
            "office_address_zipcode",
            "office_address_city",
            "office_identifier",
        ],
    ),
    (
        "libreosteoweb_patient",
        &["id", "family_name", "first_name", "birth_date"],
    ),
    (
        "libreosteoweb_examination",
        &["id", "patient_id", "date", "status", "type", "therapeut_id"],
    ),
    (
        "libreosteoweb_examination_invoices",
        &["examination_id", "invoice_id"],
    ),
    (
        "libreosteoweb_invoice",
        &[
            "id",
            "date",
            "amount",
            "number",
            "paiment_mode",
            "therapeut_name",
            "therapeut_first_name",
            "professional_id",
            "patient_family_name",
            "status",
            "therapeut_id",
        ],
    ),
];

/// Les tables facultatives : absentes (ancienne version), on s'en passe.
const OPTIONAL: &[(&str, &[&str])] = &[
    (
        "libreosteoweb_therapeutsettings",
        &["user_id", "quality", "professional_id"],
    ),
    (
        "libreosteoweb_regulardoctor",
        &["id", "family_name", "first_name"],
    ),
    (
        "libreosteoweb_children",
        &["parent_id", "first_name", "birthday_date"],
    ),
    (
        "libreosteoweb_examinationcomment",
        &["examination_id", "comment"],
    ),
    ("libreosteoweb_paiment", &["id", "date", "paiment_mode"]),
    (
        "libreosteoweb_paiment_invoice",
        &["paiment_id", "invoice_id"],
    ),
    (
        "libreosteoweb_document",
        &["id", "document_file", "title", "internal_date"],
    ),
    (
        "libreosteoweb_patientdocument",
        &["patient_id", "document_id"],
    ),
];

/// Lit le dossier `data` de LibreOsteo et prépare l'import.
pub fn analyze(dir: &Path) -> Result<ImportPlan, String> {
    let path = dir.join("db.sqlite3");
    if !path.is_file() {
        return Err("Ce dossier ne contient pas de base LibreOsteo (db.sqlite3).".into());
    }
    let conn = open_read_only(&path)?;
    let mut reader = Reader::new(conn, dir)?;
    reader.read_people();
    reader.read_doctors();
    reader.read_patients();
    reader.read_consultations();
    reader.read_invoices();
    reader.read_documents();
    Ok(reader.plan)
}

/// Ouvre une base SQLite sans jamais rien y écrire.
fn open_read_only(path: &Path) -> Result<Connection, String> {
    // `immutable=1` : SQLite ne crée ni journal ni verrou à côté du fichier.
    let uri = format!(
        "file:{}?mode=ro&immutable=1",
        uri_escape(&path.to_string_lossy())
    );
    Connection::open_with_flags(
        uri,
        OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("Impossible d'ouvrir la base LibreOsteo : {e}"))
}

/// Un chemin dans une URI : `%`, `?` et `#` (entre autres) doivent être codés.
fn uri_escape(path: &str) -> String {
    let mut out = String::new();
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~:".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Une ligne lue, colonne → texte (`NULL` et colonne absente donnent « »).
struct Rec(HashMap<&'static str, String>);

impl Rec {
    /// Un texte libre saisi dans l'éditeur visuel de LibreOsteo : son HTML
    /// éventuel est converti en texte simple.
    fn rich(&self, column: &str) -> String {
        super::html::to_text(&self.text(column))
    }

    fn text(&self, column: &str) -> String {
        self.0
            .get(column)
            .map(|s| s.trim_end().to_string())
            .unwrap_or_default()
    }

    /// `None` si vide.
    fn opt(&self, column: &str) -> Option<String> {
        Some(self.text(column)).filter(|s| !s.trim().is_empty())
    }

    fn int(&self, column: &str) -> Option<i64> {
        self.0.get(column)?.trim().parse().ok()
    }

    fn date(&self, column: &str) -> Option<NaiveDate> {
        let text = self.text(column);
        // Un `DateField` (« 1980-05-12 »), parfois écrit avec une heure.
        NaiveDate::parse_from_str(text.get(..10)?, "%Y-%m-%d").ok()
    }

    fn datetime(&self, column: &str) -> Option<NaiveDateTime> {
        utc_to_local(&self.text(column))
    }
}

struct Reader<'a> {
    conn: Connection,
    dir: &'a Path,
    /// Colonnes présentes, par table (seulement pour les tables présentes).
    columns: HashMap<String, HashSet<String>>,
    plan: ImportPlan,
    /// Colonnes facultatives absentes déjà signalées.
    reported: HashSet<String>,

    users: HashMap<i64, Rec>,
    therapeut_settings: HashMap<i64, Rec>,
    offices: BTreeMap<i64, Rec>,
    /// Patients et consultations retenus (identifiants LibreOsteo).
    patients: HashMap<i64, (String, String)>,
    consultation_dates: HashMap<i64, NaiveDateTime>,
    consultation_patient: HashMap<i64, i64>,
    practitioners: HashSet<i64>,
}

impl<'a> Reader<'a> {
    fn new(conn: Connection, dir: &'a Path) -> Result<Self, String> {
        let mut columns = HashMap::new();
        {
            let mut tables = conn
                .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")
                .map_err(|e| format!("Base illisible : {e}"))?;
            let names: Vec<String> = tables
                .query_map([], |r| r.get(0))
                .and_then(|rows| rows.collect())
                .map_err(|e| format!("Base illisible : {e}"))?;
            for name in names {
                let mut info = conn
                    .prepare(&format!("PRAGMA table_info(\"{name}\")"))
                    .map_err(|e| format!("Base illisible : {e}"))?;
                let cols: HashSet<String> = info
                    .query_map([], |r| r.get::<_, String>(1))
                    .and_then(|rows| rows.collect())
                    .map_err(|e| format!("Base illisible : {e}"))?;
                columns.insert(name, cols);
            }
        }
        let mut reader = Self {
            conn,
            dir,
            columns,
            plan: ImportPlan::default(),
            reported: HashSet::new(),
            users: HashMap::new(),
            therapeut_settings: HashMap::new(),
            offices: BTreeMap::new(),
            patients: HashMap::new(),
            consultation_dates: HashMap::new(),
            consultation_patient: HashMap::new(),
            practitioners: HashSet::new(),
        };
        reader.check_schema()?;
        Ok(reader)
    }

    /// Refuse une base qui n'a pas les tables et colonnes indispensables.
    fn check_schema(&mut self) -> Result<(), String> {
        let mut missing = Vec::new();
        for (table, cols) in REQUIRED {
            match self.columns.get(*table) {
                None => missing.push(format!("table {table}")),
                Some(present) => {
                    for col in *cols {
                        if !present.contains(*col) {
                            missing.push(format!("{table}.{col}"));
                        }
                    }
                }
            }
        }
        for (table, cols) in OPTIONAL {
            if let Some(present) = self.columns.get(*table)
                && let Some(col) = cols.iter().find(|c| !present.contains(**c))
            {
                missing.push(format!("{table}.{col}"));
            }
        }
        if missing.is_empty() {
            Ok(())
        } else if missing.len() == REQUIRED.iter().map(|(_, c)| c.len()).sum::<usize>()
            || REQUIRED.iter().all(|(t, _)| !self.columns.contains_key(*t))
        {
            Err("Ce dossier ne contient pas de base LibreOsteo (db.sqlite3).".into())
        } else {
            Err(format!(
                "Base LibreOsteo non prise en charge : il manque {}.",
                missing.join(", ")
            ))
        }
    }

    fn has_table(&self, table: &str) -> bool {
        self.columns.contains_key(table)
    }

    /// Lit les colonnes demandées d'une table. Une colonne absente vaut « »
    /// (et on le signale une fois) ; une table absente ne donne aucune ligne.
    fn rows(&mut self, table: &str, cols: &[&'static str], filter: &str) -> Vec<Rec> {
        let Some(present) = self.columns.get(table) else {
            return Vec::new();
        };
        let mut absent = Vec::new();
        let exprs: Vec<String> = cols
            .iter()
            .map(|c| {
                if present.contains(*c) {
                    format!("CAST(\"{c}\" AS TEXT)")
                } else {
                    absent.push(*c);
                    "NULL".to_string()
                }
            })
            .collect();
        for c in absent {
            let key = format!("{table}.{c}");
            if self.reported.insert(key.clone()) {
                self.plan.warnings.push(Warning::new(
                    WarningKind::OptionalColumnMissing,
                    key,
                    "absente de cette version de LibreOsteo, laissée vide",
                ));
            }
        }
        let sql = format!("SELECT {} FROM \"{table}\" {filter}", exprs.join(", "));
        let Ok(mut stmt) = self.conn.prepare(&sql) else {
            return Vec::new();
        };
        let result = stmt.query_map([], |row| {
            let mut map = HashMap::new();
            for (i, c) in cols.iter().enumerate() {
                if let Some(value) = row.get::<_, Option<String>>(i)? {
                    map.insert(*c, value);
                }
            }
            Ok(Rec(map))
        });
        match result.and_then(|rows| rows.collect::<rusqlite::Result<Vec<_>>>()) {
            Ok(rows) => rows,
            Err(e) => {
                self.plan.warnings.push(Warning::new(
                    WarningKind::OrphanRow,
                    table.to_string(),
                    format!("lecture impossible : {e}"),
                ));
                Vec::new()
            }
        }
    }

    fn warn(&mut self, kind: WarningKind, subject: impl Into<String>, detail: impl Into<String>) {
        self.plan.warnings.push(Warning::new(kind, subject, detail));
    }

    // ───────────────────────── Praticiens et cabinets ─────────────────────────

    fn read_people(&mut self) {
        for rec in self.rows(
            "auth_user",
            &["id", "first_name", "last_name", "username"],
            "",
        ) {
            if let Some(id) = rec.int("id") {
                self.users.insert(id, rec);
            }
        }
        for rec in self.rows(
            "libreosteoweb_therapeutsettings",
            &[
                "user_id",
                "quality",
                "professional_id",
                "office_identifier",
                "invoice_footer",
            ],
            "",
        ) {
            if let Some(id) = rec.int("user_id") {
                self.therapeut_settings.insert(id, rec);
            }
        }
        for rec in self.rows(
            "libreosteoweb_officesettings",
            &[
                "id",
                "office_name",
                "office_address_street",
                "office_address_complement",
                "office_address_zipcode",
                "office_address_city",
                "office_phone",
                "office_identifier",
                "professional_id_label",
                "amount",
                "invoice_footer",
                "invoice_content",
            ],
            "",
        ) {
            if let Some(id) = rec.int("id") {
                self.offices.insert(id, rec);
            }
        }

        // Qui a travaillé où : d'après les consultations et les factures.
        let mut pairs: Vec<(i64, Option<i64>)> = Vec::new();
        for rec in self.rows(
            "libreosteoweb_examination",
            &["therapeut_id", "office_id"],
            "",
        ) {
            if let Some(t) = rec.int("therapeut_id") {
                pairs.push((t, rec.int("office_id")));
            }
        }
        for rec in self.rows(
            "libreosteoweb_invoice",
            &["therapeut_id", "officesettings_id"],
            "",
        ) {
            if let Some(t) = rec.int("therapeut_id") {
                pairs.push((t, rec.int("officesettings_id")));
            }
        }
        let default_office = self.offices.keys().next().copied();
        let mut used_offices: BTreeMap<i64, ()> = BTreeMap::new();
        let mut memberships: BTreeMap<(i64, i64), ()> = BTreeMap::new();
        let mut office_count: HashMap<(i64, i64), usize> = HashMap::new();
        for (therapeut, office) in pairs {
            if !self.users.contains_key(&therapeut) {
                continue;
            }
            self.practitioners.insert(therapeut);
            let office = office
                .filter(|o| self.offices.contains_key(o))
                .or(default_office);
            if let Some(office) = office {
                used_offices.insert(office, ());
                memberships.insert((therapeut, office), ());
                *office_count.entry((therapeut, office)).or_default() += 1;
            }
        }
        // Une base sans aucune consultation : on reprend quand même les cabinets.
        if used_offices.is_empty() {
            for id in self.offices.keys() {
                used_offices.insert(*id, ());
            }
        }

        for &office_id in used_offices.keys() {
            let o = &self.offices[&office_id];
            self.plan.cabinets.push(PlannedCabinet {
                source_id: office_id,
                cabinet: Cabinet {
                    id: None,
                    name: o.text("office_name"),
                    address_street: o.text("office_address_street"),
                    address_complement: o.text("office_address_complement"),
                    address_zipcode: o.text("office_address_zipcode"),
                    address_city: o.text("office_address_city"),
                    phone: o.text("office_phone"),
                    ..Cabinet::default()
                },
            });
        }

        let mut ids: Vec<i64> = self.practitioners.iter().copied().collect();
        ids.sort();
        for id in ids {
            let user = &self.users[&id];
            let mut practitioner =
                Practitioner::new(&user.text("first_name"), &user.text("last_name"));
            if practitioner.family_name.is_empty() {
                practitioner.family_name = user.text("username");
            }
            // Le cabinet où il a le plus travaillé donne libellé, tarif et pied de facture.
            let main_office = office_count
                .iter()
                .filter(|((t, _), _)| *t == id)
                .max_by_key(|(_, n)| **n)
                .map(|((_, o), _)| *o);
            let settings = self.therapeut_settings.get(&id);
            let profile = &mut practitioner.profile;
            if let Some(s) = settings {
                if let Some(quality) = s.opt("quality") {
                    profile.title = quality;
                }
                profile.professional_id = s.text("professional_id");
            }
            let office = main_office.and_then(|o| self.offices.get(&o));
            if let Some(o) = office {
                if let Some(label) = o.opt("professional_id_label") {
                    profile.professional_id_label = label;
                }
                if let Some((cents, _)) = o.opt("amount").and_then(|a| parse_cents(&a))
                    && cents > 0
                {
                    let label = o.opt("invoice_content").filter(|c| !c.contains("{{"));
                    profile.rates = vec![Rate {
                        name: "Consultation".into(),
                        label: label.unwrap_or_else(|| Rate::standard().label),
                        amount: Amount(cents),
                    }];
                }
            }
            let footer = settings
                .and_then(|s| s.opt("invoice_footer"))
                .or_else(|| office.and_then(|o| o.opt("invoice_footer")));
            if let Some(footer) = footer {
                profile.invoice_footer = footer;
            }
            self.plan.practitioners.push(PlannedPractitioner {
                source_id: id,
                practitioner,
            });
        }

        for &(therapeut, office) in memberships.keys() {
            let siret = self
                .therapeut_settings
                .get(&therapeut)
                .and_then(|s| s.opt("office_identifier"))
                .or_else(|| {
                    self.offices
                        .get(&office)
                        .and_then(|o| o.opt("office_identifier"))
                })
                .unwrap_or_default();
            self.plan.memberships.push(PlannedMembership {
                practitioner: therapeut,
                cabinet: office,
                siret,
            });
        }
    }

    // ───────────────────────── Médecins et patients ─────────────────────────

    fn read_doctors(&mut self) {
        for rec in self.rows(
            "libreosteoweb_regulardoctor",
            &["id", "family_name", "first_name", "phone", "city"],
            "",
        ) {
            let Some(id) = rec.int("id") else { continue };
            self.plan.doctors.push(PlannedDoctor {
                source_id: id,
                family_name: rec.text("family_name"),
                first_name: rec.text("first_name"),
                phone: rec.text("phone"),
                city: rec.text("city"),
            });
        }
    }

    fn read_patients(&mut self) {
        // Les enfants, rangés par parent.
        let mut children: HashMap<i64, Vec<String>> = HashMap::new();
        for rec in self.rows(
            "libreosteoweb_children",
            &["parent_id", "family_name", "first_name", "birthday_date"],
            "ORDER BY birthday_date",
        ) {
            let Some(parent) = rec.int("parent_id") else {
                continue;
            };
            let name = format!("{} {}", rec.text("first_name"), rec.text("family_name"))
                .trim()
                .to_string();
            let born = rec
                .date("birthday_date")
                .map(|d| format!(" (né(e) le {})", d.format("%d/%m/%Y")));
            children
                .entry(parent)
                .or_default()
                .push(format!("{name}{}", born.unwrap_or_default()));
        }
        let doctors: HashSet<i64> = self.plan.doctors.iter().map(|d| d.source_id).collect();

        let cols = [
            "id",
            "family_name",
            "original_name",
            "first_name",
            "birth_date",
            "consent",
            "address_street",
            "address_complement",
            "address_zipcode",
            "address_city",
            "email",
            "phone",
            "mobile_phone",
            "job",
            "hobbies",
            "doctor_id",
            "smoker",
            "laterality",
            "important_info",
            "current_treatment",
            "surgical_history",
            "medical_history",
            "family_history",
            "trauma_history",
            "medical_reports",
            "creation_date",
            "sex",
        ];
        for rec in self.rows("libreosteoweb_patient", &cols, "ORDER BY id") {
            let Some(id) = rec.int("id") else { continue };
            let family = rec.text("family_name");
            let first = rec.text("first_name");
            let subject = format!("Patient {family} {first}");
            if family.trim().is_empty() {
                self.warn(
                    WarningKind::OrphanRow,
                    format!("Patient n° {id}"),
                    "sans nom : ignoré, avec ses consultations",
                );
                continue;
            }
            let Some(birth) = rec.date("birth_date") else {
                self.warn(
                    WarningKind::OrphanRow,
                    subject,
                    "date de naissance illisible : ignoré, avec ses consultations",
                );
                continue;
            };
            let mut p = Patient::new(&family, &first, birth);
            p.birth_name = rec.text("original_name");
            p.address_street = rec.text("address_street");
            p.address_complement = rec.text("address_complement");
            p.address_zipcode = rec.text("address_zipcode");
            p.address_city = rec.text("address_city");
            p.email = rec.text("email");
            p.phone = rec.text("phone");
            p.mobile_phone = rec.text("mobile_phone");
            p.job = rec.rich("job");
            p.hobbies = rec.rich("hobbies");
            p.smoker = matches!(rec.text("smoker").as_str(), "1" | "true" | "True");
            p.sex = Sex::from_code(&rec.text("sex"));
            p.laterality = Laterality::from_code(&rec.text("laterality"));
            p.important_info = rec.rich("important_info");
            if let Some(list) = children.get(&id) {
                if !p.important_info.is_empty() {
                    p.important_info.push_str("\n\n");
                }
                p.important_info
                    .push_str(&format!("Enfants : {}", list.join(", ")));
            }
            p.current_treatment = rec.rich("current_treatment");
            p.surgical_history = rec.rich("surgical_history");
            p.medical_history = rec.rich("medical_history");
            p.family_history = rec.rich("family_history");
            p.trauma_history = rec.rich("trauma_history");
            p.medical_reports = rec.rich("medical_reports");
            p.consent_date = rec.date("consent");
            if let Some(created) = rec.date("creation_date") {
                p.created_at = created;
            }
            let doctor = rec.int("doctor_id").filter(|d| doctors.contains(d));
            self.patients.insert(
                id,
                (family.trim().to_lowercase(), first.trim().to_lowercase()),
            );
            self.plan.patients.push(PlannedPatient {
                source_id: id,
                patient: p,
                doctor,
            });
        }
    }

    // ───────────────────────── Consultations ─────────────────────────

    fn read_consultations(&mut self) {
        // Les commentaires, rangés par consultation.
        let mut comments: HashMap<i64, Vec<String>> = HashMap::new();
        for rec in self.rows(
            "libreosteoweb_examinationcomment",
            &["examination_id", "user_id", "comment", "date"],
            "ORDER BY date",
        ) {
            let Some(exam) = rec.int("examination_id") else {
                continue;
            };
            let when = rec
                .datetime("date")
                .map(|d| format!(" du {}", d.format("%d/%m/%Y")))
                .unwrap_or_default();
            let author = rec
                .int("user_id")
                .and_then(|u| self.users.get(&u))
                .map(|u| format!(" ({} {})", u.text("first_name"), u.text("last_name")))
                .unwrap_or_default();
            comments.entry(exam).or_default().push(format!(
                "Commentaire{when}{author} : {}",
                rec.rich("comment")
            ));
        }

        let cols = [
            "id",
            "reason",
            "reason_description",
            "orl",
            "visceral",
            "pulmo",
            "uro_gyneco",
            "periphery",
            "general_state",
            "medical_examination",
            "diagnosis",
            "treatments",
            "conclusion",
            "date",
            "status",
            "type",
            "patient_id",
            "therapeut_id",
            "office_id",
        ];
        let default_office = self.plan.cabinets.first().map(|c| c.source_id);
        for rec in self.rows("libreosteoweb_examination", &cols, "ORDER BY id") {
            let Some(id) = rec.int("id") else { continue };
            let Some(patient) = rec
                .int("patient_id")
                .filter(|p| self.patients.contains_key(p))
            else {
                self.warn(
                    WarningKind::OrphanRow,
                    format!("Consultation n° {id}"),
                    "patient absent ou ignoré : consultation ignorée",
                );
                continue;
            };
            let Some(date) = rec.datetime("date") else {
                self.warn(
                    WarningKind::OrphanRow,
                    format!("Consultation n° {id}"),
                    "date illisible : consultation ignorée",
                );
                continue;
            };
            let mut c = Consultation::new(0);
            c.date = date;
            c.kind = match rec.int("type") {
                // 4 = « Urgence » chez LibreOsteo, type que l'on ne propose plus.
                Some(2 | 4) => Kind::Continuation,
                Some(3) => Kind::Return,
                _ => Kind::Normal,
            };
            c.status = if rec.int("status") == Some(0) {
                Status::InProgress
            } else {
                Status::Closed
            };
            c.reason = rec.rich("reason");
            for (field, column) in [
                (TextField::Anamnesis, "reason_description"),
                (TextField::GeneralState, "general_state"),
                (TextField::Orl, "orl"),
                (TextField::Visceral, "visceral"),
                (TextField::CardioPulmo, "pulmo"),
                (TextField::UroGyneco, "uro_gyneco"),
                (TextField::Periphery, "periphery"),
                (TextField::Examination, "medical_examination"),
                (TextField::Diagnosis, "diagnosis"),
                (TextField::Treatment, "treatments"),
                (TextField::Conclusion, "conclusion"),
            ] {
                c.set_text(field, rec.rich(column));
            }
            if let Some(list) = comments.get(&id) {
                let mut conclusion = c.text(TextField::Conclusion).to_string();
                for comment in list {
                    if !conclusion.is_empty() {
                        conclusion.push_str("\n\n");
                    }
                    conclusion.push_str(comment);
                }
                c.set_text(TextField::Conclusion, conclusion);
            }
            let practitioner = rec
                .int("therapeut_id")
                .filter(|t| self.practitioners.contains(t));
            let cabinet = rec
                .int("office_id")
                .filter(|o| self.plan.cabinets.iter().any(|c| c.source_id == *o))
                .or(default_office);
            self.consultation_dates.insert(id, date);
            self.consultation_patient.insert(id, patient);
            self.plan.consultations.push(PlannedConsultation {
                source_id: id,
                patient,
                practitioner,
                cabinet,
                consultation: c,
            });
        }
    }

    // ───────────────────────── Factures ─────────────────────────

    /// Le praticien d'une facture : son `therapeut_id`, sinon le praticien de
    /// même nom (anciennes factures sans identifiant).
    fn invoice_practitioner(&mut self, rec: &Rec) -> Option<i64> {
        if let Some(id) = rec
            .int("therapeut_id")
            .filter(|t| self.users.contains_key(t))
        {
            return Some(id);
        }
        let (last, first) = (
            rec.text("therapeut_name").to_lowercase(),
            rec.text("therapeut_first_name").to_lowercase(),
        );
        let id = self
            .users
            .iter()
            .find(|(_, u)| {
                u.text("last_name").to_lowercase() == last
                    && u.text("first_name").to_lowercase() == first
            })
            .map(|(id, _)| *id)?;
        if self.practitioners.insert(id) {
            let practitioner = Practitioner::new(
                &rec.text("therapeut_first_name"),
                &rec.text("therapeut_name"),
            );
            self.plan.practitioners.push(PlannedPractitioner {
                source_id: id,
                practitioner,
            });
        }
        Some(id)
    }

    fn read_invoices(&mut self) {
        // Consultation de chaque facture.
        let mut consultation_of: HashMap<i64, i64> = HashMap::new();
        for rec in self.rows(
            "libreosteoweb_examination_invoices",
            &["examination_id", "invoice_id"],
            "ORDER BY id",
        ) {
            if let (Some(exam), Some(invoice)) = (rec.int("examination_id"), rec.int("invoice_id"))
            {
                consultation_of.entry(invoice).or_insert(exam);
            }
        }
        // Dernier règlement de chaque facture : (date, mode).
        let mut paiments: HashMap<i64, (String, String)> = HashMap::new();
        if self.has_table("libreosteoweb_paiment") {
            let modes: HashMap<i64, (String, String)> = self
                .rows("libreosteoweb_paiment", &["id", "date", "paiment_mode"], "")
                .into_iter()
                .filter_map(|r| Some((r.int("id")?, (r.text("date"), r.text("paiment_mode")))))
                .collect();
            for rec in self.rows(
                "libreosteoweb_paiment_invoice",
                &["paiment_id", "invoice_id"],
                "",
            ) {
                let (Some(p), Some(i)) = (rec.int("paiment_id"), rec.int("invoice_id")) else {
                    continue;
                };
                if let Some(found) = modes.get(&p) {
                    let entry = paiments.entry(i).or_insert_with(|| found.clone());
                    if found.0 > entry.0 {
                        *entry = found.clone();
                    }
                }
            }
        }

        let cols = [
            "id",
            "date",
            "amount",
            "paiment_mode",
            "header",
            "therapeut_name",
            "therapeut_first_name",
            "quality",
            "professional_id",
            "professional_id_label",
            "location",
            "number",
            "patient_family_name",
            "patient_original_name",
            "patient_first_name",
            "patient_address_street",
            "patient_address_complement",
            "patient_address_zipcode",
            "patient_address_city",
            "content_invoice",
            "footer",
            "office_identifier",
            "office_identifier_label",
            "office_address_street",
            "office_address_complement",
            "office_address_zipcode",
            "office_address_city",
            "office_phone",
            "status",
            "therapeut_id",
            "canceled_by_id",
            "replace",
            "type",
            "officesettings_id",
            "currency",
        ];
        // Par ordre de création : une facture annulée précède toujours celle
        // qui l'annule.
        let rows = self.rows("libreosteoweb_invoice", &cols, "ORDER BY id");
        // `A.canceled_by = B` dans LibreOsteo ⇔ `B.cancels = A` dans Osteo.
        let mut cancels: HashMap<i64, i64> = HashMap::new();
        for rec in &rows {
            if let (Some(a), Some(b)) = (rec.int("id"), rec.int("canceled_by_id")) {
                // `entry` : une seule recherche dans la table pour tester et insérer.
                match cancels.entry(b) {
                    std::collections::hash_map::Entry::Occupied(_) => self.warn(
                        WarningKind::OrphanRow,
                        format!("Facture {}", rec.text("number")),
                        "annule plusieurs factures : seul le premier lien est gardé",
                    ),
                    std::collections::hash_map::Entry::Vacant(slot) => {
                        slot.insert(a);
                    }
                }
            }
        }

        let mut imported: HashSet<i64> = HashSet::new();
        let mut counters: Vec<(i64, String, NaiveDateTime)> = Vec::new();
        let mut latest: Option<NaiveDateTime> = None;
        for rec in rows {
            let Some(id) = rec.int("id") else { continue };
            let number = rec.text("number");
            let subject = format!("Facture {number}");
            let Some(date) = rec.datetime("date") else {
                self.warn(
                    WarningKind::OrphanRow,
                    subject,
                    "date illisible : facture ignorée",
                );
                continue;
            };
            let Some((cents, rounded)) = parse_cents(&rec.text("amount")) else {
                self.warn(
                    WarningKind::OrphanRow,
                    subject,
                    format!(
                        "montant illisible ({}) : facture ignorée",
                        rec.text("amount")
                    ),
                );
                continue;
            };
            if rounded {
                self.warn(
                    WarningKind::AmountRounded,
                    subject.clone(),
                    format!(
                        "montant {} arrondi à {}",
                        rec.text("amount").replace('.', ","),
                        Amount(cents)
                    ),
                );
            }
            let consultation = consultation_of
                .get(&id)
                .copied()
                .filter(|c| self.consultation_patient.contains_key(c));
            let patient = consultation
                .and_then(|c| self.consultation_patient.get(&c).copied())
                .or_else(|| {
                    let key = (
                        rec.text("patient_family_name").trim().to_lowercase(),
                        rec.text("patient_first_name").trim().to_lowercase(),
                    );
                    let mut found = self
                        .patients
                        .iter()
                        .filter(|(_, names)| **names == key)
                        .map(|(id, _)| *id);
                    match (found.next(), found.next()) {
                        (Some(one), None) => Some(one),
                        _ => None,
                    }
                });
            let Some(patient) = patient else {
                self.warn(
                    WarningKind::OrphanRow,
                    subject,
                    "patient introuvable : facture ignorée",
                );
                continue;
            };
            let Some(practitioner) = self.invoice_practitioner(&rec) else {
                self.warn(
                    WarningKind::OrphanRow,
                    subject,
                    "praticien introuvable : facture ignorée",
                );
                continue;
            };
            let kind = if rec.text("type") == "creditnote" || cents < 0 {
                InvoiceKind::CreditNote
            } else {
                InvoiceKind::Invoice
            };

            // Règlement : le dernier règlement enregistré, sinon le mode de la facture.
            let paid = paiments.get(&id);
            let mode = paid
                .map(|(_, m)| m.clone())
                .unwrap_or_else(|| rec.text("paiment_mode"));
            let method = match mode.as_str() {
                "ecard" | "card" | "cb" => Some(PaymentMethod::Card),
                "check" | "cheque" => Some(PaymentMethod::Check),
                "cash" => Some(PaymentMethod::Cash),
                "transfer" | "virement" => Some(PaymentMethod::Transfer),
                "notpaid" | "" => None,
                other => {
                    self.warn(
                        WarningKind::UnknownPaymentMode,
                        subject.clone(),
                        format!("« {other} » : enregistré comme chèque"),
                    );
                    Some(PaymentMethod::Check)
                }
            };
            let paid_on = match kind {
                InvoiceKind::CreditNote => Some(date.date()),
                InvoiceKind::Invoice => paid
                    .and_then(|(d, _)| {
                        NaiveDate::parse_from_str(d.get(..10).unwrap_or(""), "%Y-%m-%d").ok()
                    })
                    .or(method.map(|_| date.date())),
            };

            let service_date = consultation
                .and_then(|c| self.consultation_dates.get(&c))
                .map(|d| d.date())
                .unwrap_or(date.date());
            let cabinet = rec
                .int("officesettings_id")
                .filter(|o| self.plan.cabinets.iter().any(|c| c.source_id == *o))
                .or_else(|| self.plan.cabinets.first().map(|c| c.source_id));
            let office_name = cabinet
                .and_then(|o| self.offices.get(&o))
                .map(|o| o.text("office_name"))
                .unwrap_or_default();
            let mut label = templatize(&rec.text("content_invoice"), &rec);
            if label.trim().is_empty() {
                label = "Consultation d'ostéopathie".into();
            }
            let snapshot = Snapshot {
                issuer: Issuer {
                    practitioner_family_name: rec.text("therapeut_name"),
                    practitioner_first_name: rec.text("therapeut_first_name"),
                    practitioner_title: rec.text("quality"),
                    professional_id_label: rec.text("professional_id_label"),
                    professional_id: rec.text("professional_id"),
                    siret: rec.text("office_identifier"),
                    siret_label: rec.text("office_identifier_label"),
                    office_name,
                    header: rec.text("header"),
                    address_street: rec.text("office_address_street"),
                    address_complement: rec.text("office_address_complement"),
                    address_zipcode: rec.text("office_address_zipcode"),
                    address_city: rec.text("office_address_city"),
                    phone: rec.text("office_phone"),
                    location: rec.text("location"),
                    invoice_footer: rec.text("footer"),
                    ..Issuer::default()
                },
                patient: PatientSnapshot {
                    family_name: rec.text("patient_family_name"),
                    birth_name: rec.text("patient_original_name"),
                    first_name: rec.text("patient_first_name"),
                    address_street: rec.text("patient_address_street"),
                    address_complement: rec.text("patient_address_complement"),
                    address_zipcode: rec.text("patient_address_zipcode"),
                    address_city: rec.text("patient_address_city"),
                    email: String::new(),
                },
                label,
                service_date,
                rate: None,
                original_number: Some(number.clone()),
                replaces: rec.opt("replace"),
            };
            let cancels = cancels.get(&id).copied().filter(|a| imported.contains(a));
            match parse_counter(&number) {
                Some(counter) => counters.push((counter, number.clone(), date)),
                None => self.warn(
                    WarningKind::UnreadableNumber,
                    subject,
                    "importée, mais sans effet sur la suite de la numérotation",
                ),
            }
            latest = latest.max(Some(date));
            imported.insert(id);
            self.plan.invoices.push(PlannedInvoice {
                source_id: id,
                practitioner,
                cabinet,
                patient,
                consultation,
                kind,
                date,
                amount: Amount(cents),
                payment_method: method.unwrap_or(PaymentMethod::Check),
                paid_on: if method.is_some() { paid_on } else { None },
                cancels,
                snapshot,
            });
        }

        // Reprise : le plus haut compteur de toute la base, dans l'année de
        // la facture la plus récente.
        if let (Some((max, number, date)), Some(latest)) =
            (counters.iter().max_by_key(|(c, _, _)| *c).cloned(), latest)
        {
            self.plan.resume = Some(InvoiceResume {
                year: latest.year(),
                next: max + 1,
            });
            self.plan.last_number = Some((number, date.date()));
        }
    }

    // ───────────────────────── Documents ─────────────────────────

    fn read_documents(&mut self) {
        if !self.has_table("libreosteoweb_patientdocument") {
            return;
        }
        let documents: HashMap<i64, Rec> = self
            .rows(
                "libreosteoweb_document",
                &[
                    "id",
                    "document_file",
                    "title",
                    "notes",
                    "internal_date",
                    "document_date",
                    "user_id",
                ],
                "",
            )
            .into_iter()
            .filter_map(|r| Some((r.int("id")?, r)))
            .collect();
        for link in self.rows(
            "libreosteoweb_patientdocument",
            &["patient_id", "document_id"],
            "ORDER BY id",
        ) {
            let (Some(patient), Some(doc_id)) = (link.int("patient_id"), link.int("document_id"))
            else {
                continue;
            };
            let Some(doc) = documents.get(&doc_id) else {
                continue;
            };
            let file = doc.text("document_file");
            let mut name = doc.text("title");
            if name.trim().is_empty() {
                name = Path::new(&file)
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "Document".into());
            }
            let subject = format!("Document « {name} »");
            if !self.patients.contains_key(&patient) {
                self.warn(
                    WarningKind::OrphanRow,
                    subject,
                    "patient absent ou ignoré : document ignoré",
                );
                continue;
            }
            let path = self.dir.join("media").join(&file);
            let data = match read_at_most(&path, MAX_SIZE + 1) {
                Ok(data) => data,
                Err(_) => {
                    self.warn(
                        WarningKind::MissingDocumentFile,
                        subject,
                        format!("{} introuvable", path.display()),
                    );
                    continue;
                }
            };
            let file = match DocumentFile::from_file_bytes(data) {
                Ok(file) => file,
                Err(e) => {
                    self.warn(WarningKind::DocumentRejected, subject, e);
                    continue;
                }
            };
            let date = doc
                .date("document_date")
                .or_else(|| doc.datetime("internal_date").map(|d| d.date()))
                .unwrap_or_else(|| Local::now().date_naive());
            let added_by = doc
                .int("user_id")
                .filter(|u| self.practitioners.contains(u));
            self.plan.documents.push(PlannedDocument {
                patient,
                fields: DocumentFields {
                    name: name.trim().to_string(),
                    date,
                    description: doc.rich("notes"),
                },
                file,
                added_by,
            });
        }
    }
}

/// Lit au plus `limit` octets d'un fichier.
fn read_at_most(path: &Path, limit: usize) -> std::io::Result<Vec<u8>> {
    let mut data = Vec::new();
    std::fs::File::open(path)?
        .take(limit as u64)
        .read_to_end(&mut data)?;
    Ok(data)
}

/// Remplace les balises `{{ champ }}` du contenu d'une facture par les
/// valeurs de cette facture, comme le filtre `templatize` de LibreOsteo.
fn templatize(content: &str, rec: &Rec) -> String {
    let mut out = String::new();
    let mut rest = content;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find("}}") {
            Some(end) => {
                let field = after[..end].trim();
                // Les montants sont écrits à la française.
                let value = rec.text(field);
                out.push_str(&if field == "amount" {
                    parse_cents(&value)
                        .map(|(c, _)| Amount(c).to_string())
                        .unwrap_or(value)
                } else {
                    value
                });
                rest = &after[end + 2..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::test_base::{InvoiceRow, TestBase};
    use crate::model::image::TINY_PNG;

    #[test]
    fn dossier_sans_base() {
        let dir = std::env::temp_dir().join(format!("osteo-vide-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(
            analyze(&dir).unwrap_err(),
            "Ce dossier ne contient pas de base LibreOsteo (db.sqlite3)."
        );
    }

    #[test]
    fn base_sqlite_etrangere() {
        let dir = std::env::temp_dir().join(format!("osteo-etrangere-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let conn = Connection::open(dir.join("db.sqlite3")).unwrap();
        conn.execute_batch("CREATE TABLE IF NOT EXISTS notes (id INTEGER)")
            .unwrap();
        drop(conn);
        assert!(
            analyze(&dir)
                .unwrap_err()
                .contains("ne contient pas de base LibreOsteo")
        );
    }

    #[test]
    fn colonne_obligatoire_manquante() {
        let base = TestBase::new("colonne");
        base.exec("ALTER TABLE libreosteoweb_invoice DROP COLUMN number", &[]);
        let err = analyze(base.path()).unwrap_err();
        assert!(
            err.contains("non prise en charge") && err.contains("libreosteoweb_invoice.number"),
            "{err}"
        );
    }

    #[test]
    fn la_base_source_n_est_pas_touchee() {
        let base = TestBase::new("intacte");
        base.user("Camille", "Dupont");
        let db = base.path().join("db.sqlite3");
        let before = std::fs::metadata(&db).unwrap().modified().unwrap();
        let plan = analyze(base.path()).unwrap();
        assert!(plan.patients.is_empty());
        assert_eq!(std::fs::metadata(&db).unwrap().modified().unwrap(), before);
        assert!(!base.path().join("db.sqlite3-wal").exists());
        assert!(!base.path().join("db.sqlite3-shm").exists());
        assert!(!base.path().join("db.sqlite3-journal").exists());
    }

    #[test]
    fn sexe_inconnu_non_renseigne() {
        let base = TestBase::new("sexe");
        base.user("Camille", "Dupont");
        let inconnu = base.patient("Martin", "Léa", "1985-04-12");
        let vide = base.patient("Petit", "Zoé", "2001-09-30");
        base.exec(
            "UPDATE libreosteoweb_patient SET sex = 'X' WHERE id = ?1",
            &[&inconnu],
        );
        base.exec(
            "UPDATE libreosteoweb_patient SET sex = '' WHERE id = ?1",
            &[&vide],
        );
        let plan = analyze(base.path()).unwrap();
        assert_eq!(plan.patients.len(), 2);
        assert!(plan.patients.iter().all(|p| p.patient.sex.is_none()));
    }

    /// Une base type : 2 praticiens, 1 cabinet, 1 médecin, 3 patients,
    /// 5 consultations.
    fn sample() -> (TestBase, [i64; 3]) {
        let base = TestBase::new("type");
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
        let zoe = base.patient("Petit", "Zoé", "2001-09-30");
        base.child(lea, "Jules", "2015-02-03");
        base.child(lea, "Lou", "2018-07-08");
        let e1 = base.examination(lea, camille, office, "2026-03-01 09:00:00", "Lombalgie");
        base.examination(lea, camille, office, "2026-04-01 09:00:00", "Suivi");
        base.examination(tom, alex, office, "2026-03-02 15:00:00", "Cervicalgie");
        base.examination(tom, alex, office, "2026-05-02 15:00:00", "Suivi");
        base.examination(zoe, camille, office, "2026-12-31 22:30:00", "Entorse");
        base.comment(
            e1,
            camille,
            "Appel du patient : mieux.",
            "2026-03-05 10:00:00",
        );
        (base, [lea, tom, zoe])
    }

    #[test]
    fn patients_et_consultations() {
        let (base, [lea, ..]) = sample();
        let plan = analyze(base.path()).unwrap();
        assert_eq!(plan.practitioners.len(), 2);
        assert_eq!(plan.cabinets.len(), 1);
        assert_eq!(plan.doctors.len(), 1);
        assert_eq!(plan.patients.len(), 3);
        assert_eq!(plan.consultations.len(), 5);

        let p = plan.patients.iter().find(|p| p.source_id == lea).unwrap();
        assert_eq!(p.patient.family_name, "Martin");
        assert_eq!(
            p.patient.birth_date,
            NaiveDate::from_ymd_opt(1985, 4, 12).unwrap()
        );
        assert_eq!(p.patient.sex, Some(Sex::Female));
        assert_eq!(p.patient.laterality, Some(Laterality::Right));
        assert!(p.patient.smoker);
        assert_eq!(p.patient.medical_history, "Appendicectomie");
        assert_eq!(
            p.patient.created_at,
            NaiveDate::from_ymd_opt(2020, 1, 15).unwrap()
        );
        assert!(
            p.patient
                .important_info
                .contains("Enfants : Jules (né(e) le 03/02/2015), Lou (né(e) le 08/07/2018)")
        );
        assert!(p.doctor.is_some());

        let c = &plan.consultations[0];
        assert_eq!(c.consultation.reason, "Lombalgie");
        assert_eq!(c.consultation.text(TextField::Anamnesis), "Depuis 3 jours");
        assert_eq!(c.consultation.text(TextField::Treatment), "HVLA");
        assert_eq!(c.consultation.status, Status::Closed);
        assert!(c.consultation.text(TextField::Conclusion).starts_with("Revoir dans un mois\n\nCommentaire du 05/03/2026 (Camille Dupont) : Appel du patient : mieux."));
        assert_eq!(
            c.consultation.date,
            utc_to_local("2026-03-01 09:00:00").unwrap()
        );
    }

    #[test]
    fn patient_sans_nom_ignore() {
        let (base, _) = sample();
        let ghost = base.patient("", "Fantôme", "1990-01-01");
        base.examination(ghost, 1, 1, "2026-03-01 09:00:00", "?");
        let plan = analyze(base.path()).unwrap();
        assert_eq!(plan.patients.len(), 3);
        assert_eq!(plan.consultations.len(), 5);
        assert_eq!(
            plan.warnings
                .iter()
                .filter(|w| w.kind == WarningKind::OrphanRow)
                .count(),
            2
        );
    }

    #[test]
    fn profils_et_adhesions() {
        let (base, _) = sample();
        base.exec("UPDATE libreosteoweb_therapeutsettings SET office_identifier = '99999999900099', invoice_footer = 'Pied Alex' WHERE user_id = 2", &[]);
        let plan = analyze(base.path()).unwrap();
        let camille = &plan
            .practitioners
            .iter()
            .find(|p| p.source_id == 1)
            .unwrap()
            .practitioner;
        assert_eq!(camille.full_name(), "Camille DUPONT");
        assert_eq!(camille.profile.title, "Ostéopathe D.O.");
        assert_eq!(camille.profile.professional_id, "123456789");
        assert_eq!(camille.profile.invoice_footer, "TVA non applicable");
        assert_eq!(camille.profile.rates[0].amount, Amount(5500));
        let alex = &plan
            .practitioners
            .iter()
            .find(|p| p.source_id == 2)
            .unwrap()
            .practitioner;
        assert_eq!(alex.profile.invoice_footer, "Pied Alex");
        let siret = |t: i64| {
            plan.memberships
                .iter()
                .find(|m| m.practitioner == t)
                .unwrap()
                .siret
                .clone()
        };
        assert_eq!(siret(1), "12345678900012");
        assert_eq!(siret(2), "99999999900099");
    }

    #[test]
    fn factures_reglements_et_annulations() {
        let (base, [lea, tom, _]) = sample();
        let paid = base.invoice(&InvoiceRow {
            number: "F10230",
            ..Default::default()
        });
        base.link_invoice(1, paid);
        base.invoice(&InvoiceRow {
            number: "F10231",
            paiment_mode: "notpaid",
            status: 1,
            ..Default::default()
        });
        let later = base.invoice(&InvoiceRow {
            number: "F10232",
            paiment_mode: "notpaid",
            status: 1,
            ..Default::default()
        });
        base.paiment(later, "cash", "2026-03-10");
        base.invoice(&InvoiceRow {
            number: "F10233",
            paiment_mode: "ecard",
            status: 0,
            amount: "54.999999",
            ..Default::default()
        });
        base.invoice(&InvoiceRow {
            number: "F10234",
            paiment_mode: "bitcoin",
            ..Default::default()
        });
        // Annulée par un avoir.
        let cancelled = base.invoice(&InvoiceRow {
            number: "F10235",
            ..Default::default()
        });
        let credit = base.invoice(&InvoiceRow {
            number: "F10236",
            amount: "-55.0",
            kind: "creditnote",
            ..Default::default()
        });
        base.exec(
            "UPDATE libreosteoweb_invoice SET canceled_by_id = ?1 WHERE id = ?2",
            &[&credit, &cancelled],
        );
        // Ancien mode : remplacée par une autre facture.
        let replaced = base.invoice(&InvoiceRow {
            number: "F10237",
            ..Default::default()
        });
        let replacement = base.invoice(&InvoiceRow {
            number: "F10238",
            replace: Some("F10237"),
            ..Default::default()
        });
        base.exec(
            "UPDATE libreosteoweb_invoice SET canceled_by_id = ?1 WHERE id = ?2",
            &[&replacement, &replaced],
        );
        // Contenu avec balise, patient retrouvé par son nom, fin d'année UTC.
        base.invoice(&InvoiceRow {
            number: "F10239",
            patient_family_name: "Bernard",
            patient_first_name: "Tom",
            content_invoice: "Séance pour {{ patient_family_name }} : {{amount}}",
            date: "2026-12-31 22:30:00",
            ..Default::default()
        });

        let plan = analyze(base.path()).unwrap();
        let get = |n: &str| {
            plan.invoices
                .iter()
                .find(|i| i.snapshot.original_number.as_deref() == Some(n))
                .unwrap()
        };
        assert_eq!(plan.invoices.len(), 10);

        let i = get("F10230");
        assert_eq!(
            (i.amount, i.payment_method, i.patient, i.consultation),
            (Amount(5500), PaymentMethod::Check, lea, Some(1))
        );
        assert_eq!(i.paid_on, Some(i.date.date()));
        assert_eq!(i.snapshot.issuer.siret, "12345678900012");
        assert_eq!(i.snapshot.issuer.header, "Cabinet Bellecour");
        assert_eq!(i.snapshot.issuer.location, "Lyon");
        assert_eq!(i.snapshot.issuer.siret_label, "Siret");
        assert_eq!(get("F10231").paid_on, None);
        assert_eq!(get("F10232").payment_method, PaymentMethod::Cash);
        assert_eq!(get("F10232").paid_on, NaiveDate::from_ymd_opt(2026, 3, 10));
        assert_eq!(
            (get("F10233").payment_method, get("F10233").amount),
            (PaymentMethod::Card, Amount(5500))
        );
        assert!(
            get("F10233").paid_on.is_some(),
            "statut 0 mais réglée par carte"
        );
        assert_eq!(get("F10234").payment_method, PaymentMethod::Check);
        assert_eq!(get("F10236").kind, InvoiceKind::CreditNote);
        assert_eq!(get("F10236").cancels, Some(cancelled));
        assert_eq!(get("F10238").cancels, Some(replaced));
        assert_eq!(get("F10238").snapshot.replaces.as_deref(), Some("F10237"));
        let last = get("F10239");
        assert_eq!(last.patient, tom);
        assert_eq!(
            last.snapshot.label,
            format!("Séance pour Bernard : {}", Amount(5500))
        );
        assert_eq!(last.date, utc_to_local("2026-12-31 22:30:00").unwrap());

        let kinds: Vec<WarningKind> = plan.warnings.iter().map(|w| w.kind).collect();
        assert!(kinds.contains(&WarningKind::AmountRounded));
        assert!(kinds.contains(&WarningKind::UnknownPaymentMode));

        // L'annulée précède toujours l'annulante.
        let pos = |id: i64| {
            plan.invoices
                .iter()
                .position(|i| i.source_id == id)
                .unwrap()
        };
        assert!(pos(cancelled) < pos(credit) && pos(replaced) < pos(replacement));
    }

    #[test]
    fn reprise_de_la_numerotation() {
        let (base, _) = sample();
        // Deux cabinets, deux praticiens, un seul compteur.
        let other = base.office("Cabinet Croix-Rousse", "Lyon", "11111111100011");
        base.invoice(&InvoiceRow {
            number: "F10233",
            date: "2026-05-01 10:00:00",
            ..Default::default()
        });
        base.invoice(&InvoiceRow {
            number: "F10234",
            therapeut_id: 2,
            officesettings_id: other,
            date: "2026-04-01 10:00:00",
            ..Default::default()
        });
        base.invoice(&InvoiceRow {
            number: "Ancienne",
            date: "2026-01-01 10:00:00",
            ..Default::default()
        });
        let plan = analyze(base.path()).unwrap();
        let year = utc_to_local("2026-05-01 10:00:00").unwrap().year();
        assert_eq!(plan.resume, Some(InvoiceResume { year, next: 10235 }));
        assert_eq!(
            plan.last_number.as_ref().map(|(n, _)| n.as_str()),
            Some("F10234")
        );
        assert!(
            plan.warnings
                .iter()
                .any(|w| w.kind == WarningKind::UnreadableNumber)
        );
        assert_eq!(plan.cabinets.len(), 2);

        let empty = TestBase::new("sans-facture");
        assert_eq!(analyze(empty.path()).unwrap().resume, None);
    }

    #[test]
    fn documents_joints() {
        let (base, [lea, ..]) = sample();
        base.document(
            lea,
            1,
            "Radio",
            "documents/radio.pdf",
            Some(b"%PDF-1.7 radio"),
        );
        base.document(lea, 1, "Photo", "documents/photo.png", Some(TINY_PNG));
        base.document(lea, 1, "Perdu", "documents/perdu.pdf", None);
        base.document(
            lea,
            1,
            "Lettre",
            "documents/lettre.docx",
            Some(b"PK\x03\x04"),
        );
        let plan = analyze(base.path()).unwrap();
        assert_eq!(plan.documents.len(), 2);
        let d = &plan.documents[0];
        assert_eq!(d.fields.name, "Radio");
        assert_eq!(d.fields.date, NaiveDate::from_ymd_opt(2026, 1, 20).unwrap());
        assert_eq!(d.fields.description, "Notes du document");
        assert_eq!(d.file.data, b"%PDF-1.7 radio");
        assert_eq!(d.added_by, Some(1));
        let kinds: Vec<WarningKind> = plan.warnings.iter().map(|w| w.kind).collect();
        assert!(kinds.contains(&WarningKind::MissingDocumentFile));
        assert!(kinds.contains(&WarningKind::DocumentRejected));
    }

    #[test]
    fn textes_html_convertis() {
        let (base, [lea, ..]) = sample();
        base.exec(
            "UPDATE libreosteoweb_patient SET medical_history = '<div>Appendicectomie<br>en 2010</div>',
                important_info = '<b>Allergie</b> &agrave; la p&eacute;nicilline', address_city = 'Lyon<b>'
             WHERE id = ?1",
            &[&lea],
        );
        base.exec(
            "UPDATE libreosteoweb_examination SET reason = 'Lombalgie&nbsp;aigu&euml;',
                reason_description = '<div>Douleur lombaire<br>depuis 3&nbsp;jours</div><ul><li>Pire le matin</li></ul>'
             WHERE id = 1",
            &[],
        );
        base.exec(
            "UPDATE libreosteoweb_examinationcomment SET comment = '<p>Rappel&nbsp;: mieux</p>'",
            &[],
        );
        base.document(lea, 1, "Radio", "documents/radio.pdf", Some(b"%PDF-1.7"));
        base.exec(
            "UPDATE libreosteoweb_document SET notes = '<div>Face<br>profil</div>'",
            &[],
        );
        let f = base.invoice(&InvoiceRow {
            content_invoice: "<b>Séance</b>",
            ..Default::default()
        });
        base.link_invoice(1, f);

        let plan = analyze(base.path()).unwrap();
        let p = &plan
            .patients
            .iter()
            .find(|p| p.source_id == lea)
            .unwrap()
            .patient;
        assert_eq!(p.medical_history, "Appendicectomie\nen 2010");
        assert!(p.important_info.starts_with("Allergie à la pénicilline"));
        assert_eq!(
            p.address_city, "Lyon<b>",
            "les adresses ne sont pas converties"
        );
        let c = &plan
            .consultations
            .iter()
            .find(|c| c.source_id == 1)
            .unwrap()
            .consultation;
        assert_eq!(c.reason, "Lombalgie aiguë");
        assert_eq!(
            c.text(TextField::Anamnesis),
            "Douleur lombaire\ndepuis 3 jours\n• Pire le matin"
        );
        assert!(
            c.text(TextField::Conclusion)
                .ends_with("(Camille Dupont) : Rappel : mieux")
        );
        assert_eq!(plan.documents[0].fields.description, "Face\nprofil");
        assert_eq!(
            plan.invoices[0].snapshot.label, "<b>Séance</b>",
            "les factures restent figées"
        );
    }
}
