//! Évolutions successives du schéma de la base.
//!
//! SQLite garde un numéro de version dans `PRAGMA user_version`. Au
//! démarrage, on applique dans l'ordre toutes les migrations dont le numéro
//! est supérieur à cette version, puis on la met à jour.
//!
//! Règle d'or : **ne jamais modifier une migration déjà livrée**. Pour
//! changer le schéma, on ajoute une nouvelle entrée à la fin de la liste.
//!
//! Une migration est soit du SQL, soit une fonction Rust, quand il faut
//! transformer des données (lire du JSON, prendre des décisions…).

use chrono::Local;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;

use super::Result;
use crate::model::Amount;
use crate::model::cabinet::Cabinet;
use crate::model::practitioner::{Profile, Rate};
use crate::model::settings::Settings;

pub(super) enum Migration {
    Sql(&'static str),
    /// Un pointeur de fonction (`fn`) : la migration est du code Rust.
    Code(fn(&Connection) -> Result<()>),
}

use Migration::{Code, Sql};

pub(super) const MIGRATIONS: &[Migration] = &[
    // 1 — Patients et médecins traitants.
    Sql("
    CREATE TABLE doctors (
        id          INTEGER PRIMARY KEY,
        family_name TEXT NOT NULL,
        first_name  TEXT NOT NULL DEFAULT '',
        phone       TEXT NOT NULL DEFAULT '',
        city        TEXT NOT NULL DEFAULT ''
    );

    CREATE TABLE patients (
        id                 INTEGER PRIMARY KEY,
        family_name        TEXT NOT NULL,
        birth_name         TEXT NOT NULL DEFAULT '',
        first_name         TEXT NOT NULL DEFAULT '',
        birth_date         TEXT NOT NULL,             -- AAAA-MM-JJ
        sex                TEXT CHECK (sex IN ('F', 'M')),
        laterality         TEXT CHECK (laterality IN ('L', 'R')),

        mobile_phone       TEXT NOT NULL DEFAULT '',
        phone              TEXT NOT NULL DEFAULT '',
        email              TEXT NOT NULL DEFAULT '',
        address_street     TEXT NOT NULL DEFAULT '',
        address_complement TEXT NOT NULL DEFAULT '',
        address_zipcode    TEXT NOT NULL DEFAULT '',
        address_city       TEXT NOT NULL DEFAULT '',

        job                TEXT NOT NULL DEFAULT '',
        hobbies            TEXT NOT NULL DEFAULT '',
        smoker             INTEGER NOT NULL DEFAULT 0,
        doctor_id          INTEGER REFERENCES doctors(id) ON DELETE SET NULL,
        important_info     TEXT NOT NULL DEFAULT '',

        current_treatment  TEXT NOT NULL DEFAULT '',
        surgical_history   TEXT NOT NULL DEFAULT '',
        medical_history    TEXT NOT NULL DEFAULT '',
        family_history     TEXT NOT NULL DEFAULT '',
        trauma_history     TEXT NOT NULL DEFAULT '',
        medical_reports    TEXT NOT NULL DEFAULT '',

        consent_date       TEXT,
        created_at         TEXT NOT NULL,
        updated_at         TEXT
    );

    CREATE INDEX patients_by_name ON patients (family_name COLLATE NOCASE, first_name COLLATE NOCASE);
    "),
    // 2 — Consultations (champs repris de l'« Examination » de LibreOsteo).
    Sql("
    CREATE TABLE consultations (
        id            INTEGER PRIMARY KEY,
        patient_id    INTEGER NOT NULL REFERENCES patients(id) ON DELETE RESTRICT,
        date          TEXT NOT NULL,                 -- AAAA-MM-JJ HH:MM:SS
        kind          TEXT NOT NULL CHECK (kind IN ('normal', 'continuation', 'return', 'emergency')),
        status        TEXT NOT NULL CHECK (status IN ('in_progress', 'closed')),
        reason        TEXT NOT NULL DEFAULT '',
        anamnesis     TEXT NOT NULL DEFAULT '',
        general_state TEXT NOT NULL DEFAULT '',
        orl           TEXT NOT NULL DEFAULT '',
        visceral      TEXT NOT NULL DEFAULT '',
        cardio_pulmo  TEXT NOT NULL DEFAULT '',
        uro_gyneco    TEXT NOT NULL DEFAULT '',
        periphery     TEXT NOT NULL DEFAULT '',
        examination   TEXT NOT NULL DEFAULT '',
        diagnosis     TEXT NOT NULL DEFAULT '',
        treatment     TEXT NOT NULL DEFAULT '',
        conclusion    TEXT NOT NULL DEFAULT '',
        updated_at    TEXT
    );

    CREATE INDEX consultations_by_patient ON consultations (patient_id, date DESC);
    "),
    // 3 — Paramètres du cabinet et facturation.
    Sql("
    -- Une seule ligne (id = 1), les paramètres en JSON.
    CREATE TABLE settings (
        id   INTEGER PRIMARY KEY CHECK (id = 1),
        data TEXT NOT NULL
    );

    CREATE TABLE invoices (
        id              INTEGER PRIMARY KEY,
        kind            TEXT NOT NULL CHECK (kind IN ('invoice', 'credit_note')),
        year            INTEGER NOT NULL,
        sequence        INTEGER NOT NULL,
        date            TEXT NOT NULL,
        patient_id      INTEGER NOT NULL REFERENCES patients(id) ON DELETE RESTRICT,
        consultation_id INTEGER REFERENCES consultations(id) ON DELETE RESTRICT,
        amount_cents    INTEGER NOT NULL,
        payment_method  TEXT NOT NULL CHECK (payment_method IN ('card', 'cash', 'check', 'transfer')),
        paid_on         TEXT,
        cancels         INTEGER UNIQUE REFERENCES invoices(id),
        snapshot        TEXT NOT NULL,                -- JSON figé à l'émission
        UNIQUE (year, sequence)
    );

    CREATE INDEX invoices_by_patient ON invoices (patient_id);
    CREATE INDEX invoices_by_consultation ON invoices (consultation_id);

    -- Une facture émise est immuable : seuls le règlement (date et moyen de
    -- paiement) peuvent encore changer. Et on ne supprime jamais une facture.
    CREATE TRIGGER invoices_immutable
    BEFORE UPDATE OF kind, year, sequence, date, patient_id, consultation_id,
                     amount_cents, cancels, snapshot ON invoices
    BEGIN
        SELECT RAISE(ABORT, 'une facture émise ne peut pas être modifiée');
    END;

    CREATE TRIGGER invoices_never_deleted
    BEFORE DELETE ON invoices
    BEGIN
        SELECT RAISE(ABORT, 'une facture émise ne peut pas être supprimée');
    END;
    "),
    // 4 — Images (tampon, signature) : immuables, car les factures émises
    // y font référence par leur numéro.
    Sql("
    CREATE TABLE images (
        id         INTEGER PRIMARY KEY,
        format     TEXT NOT NULL CHECK (format IN ('png', 'jpg', 'pdf')),
        data       BLOB NOT NULL,
        created_at TEXT NOT NULL
    );

    CREATE TRIGGER images_immutable
    BEFORE UPDATE ON images
    BEGIN
        SELECT RAISE(ABORT, 'une image enregistrée ne peut pas être modifiée');
    END;

    CREATE TRIGGER images_never_deleted
    BEFORE DELETE ON images
    BEGIN
        SELECT RAISE(ABORT, 'une image enregistrée ne peut pas être supprimée');
    END;
    "),
    // 5 — Plusieurs praticiens et plusieurs cabinets.
    Code(multi_practitioners),
    // 6 — Documents du dossier patient (comptes rendus, ordonnances…).
    // Contrairement aux images du tampon, un document peut être renommé ou
    // supprimé : aucune facture n'y fait référence.
    Sql("
    CREATE TABLE documents (
        id            INTEGER PRIMARY KEY,
        patient_id    INTEGER NOT NULL REFERENCES patients(id),
        name          TEXT NOT NULL CHECK (trim(name) <> ''),
        document_date TEXT NOT NULL,             -- AAAA-MM-JJ
        description   TEXT NOT NULL DEFAULT '',
        format        TEXT NOT NULL CHECK (format IN ('pdf', 'jpg', 'png')),
        data          BLOB NOT NULL CHECK (length(data) > 0),
        added_by      INTEGER REFERENCES practitioners(id),
        added_at      TEXT NOT NULL
    );

    CREATE INDEX documents_by_patient ON documents (patient_id, document_date);
    "),
    // 7 — Envois des factures par e-mail : une ligne par tentative. Les
    // factures elles-mêmes ne changent pas.
    Sql("
    CREATE TABLE invoice_emails (
        id              INTEGER PRIMARY KEY,
        invoice_id      INTEGER NOT NULL REFERENCES invoices(id),
        practitioner_id INTEGER NOT NULL REFERENCES practitioners(id),
        sent_at         TEXT NOT NULL,
        recipient       TEXT NOT NULL CHECK (recipient LIKE '%@%'),
        ok              INTEGER NOT NULL CHECK (ok IN (0, 1)),
        error           TEXT NOT NULL DEFAULT ''
    );

    CREATE INDEX invoice_emails_by_invoice ON invoice_emails (invoice_id, sent_at);
    "),
    // 8 — Séances volontairement non facturées : le motif saisi à la clôture.
    // Vide = aucune décision (facturée, ou pas encore décidé).
    Sql("
    ALTER TABLE consultations ADD COLUMN not_billed_reason TEXT NOT NULL DEFAULT '';
    "),
    // 9 — Patients supprimés (RGPD) : une fiche à laquelle une facture renvoie
    // ne peut pas disparaître ; elle est vidée de tout contenu personnel et
    // marquée ici. NULL = patient actif.
    Sql("
    ALTER TABLE patients ADD COLUMN deleted_at TEXT;
    "),
    // 10 — Administrateurs, praticiens retirés, cabinets supprimés. Un
    // praticien ou un cabinet auquel renvoient des factures ne peut pas
    // disparaître : on le marque (NULL = actif). Le praticien le plus ancien
    // devient administrateur ; les triggers garantissent ensuite qu'il reste
    // toujours un administrateur actif et un cabinet actif.
    Sql("
    ALTER TABLE practitioners ADD COLUMN is_admin INTEGER NOT NULL DEFAULT 0
        CHECK (is_admin IN (0, 1));
    ALTER TABLE practitioners ADD COLUMN retired_at TEXT;
    ALTER TABLE cabinets ADD COLUMN deleted_at TEXT;

    UPDATE practitioners SET is_admin = 1
     WHERE id = (SELECT MIN(id) FROM practitioners);

    CREATE TRIGGER practitioners_keep_an_admin
    AFTER UPDATE OF is_admin, retired_at ON practitioners
    WHEN NOT EXISTS (SELECT 1 FROM practitioners WHERE is_admin = 1 AND retired_at IS NULL)
    BEGIN
        SELECT RAISE(ABORT, 'il faut au moins un administrateur');
    END;

    CREATE TRIGGER cabinets_keep_one_on_update
    AFTER UPDATE OF deleted_at ON cabinets
    WHEN NOT EXISTS (SELECT 1 FROM cabinets WHERE deleted_at IS NULL)
    BEGIN
        SELECT RAISE(ABORT, 'il faut au moins un cabinet');
    END;

    CREATE TRIGGER cabinets_keep_one_on_delete
    AFTER DELETE ON cabinets
    WHEN NOT EXISTS (SELECT 1 FROM cabinets WHERE deleted_at IS NULL)
    BEGIN
        SELECT RAISE(ABORT, 'il faut au moins un cabinet');
    END;
    "),
    // 11 — Sexe « non binaire » ('N'). SQLite ne sait pas modifier une
    // contrainte CHECK : on reconstruit la table à l'identique (mêmes
    // colonnes, même ordre, mêmes id), seule la contrainte de `sex` change.
    // Les tables filles désignent `patients` par son nom : après le
    // renommage, leurs clés étrangères visent la nouvelle table. Les clés
    // sont coupées pendant les migrations, et vérifiées avant le commit
    // (voir `apply`).
    Sql("
    CREATE TABLE patients_v11 (
        id                 INTEGER PRIMARY KEY,
        family_name        TEXT NOT NULL,
        birth_name         TEXT NOT NULL DEFAULT '',
        first_name         TEXT NOT NULL DEFAULT '',
        birth_date         TEXT NOT NULL,             -- AAAA-MM-JJ
        sex                TEXT CHECK (sex IN ('F', 'M', 'N')),
        laterality         TEXT CHECK (laterality IN ('L', 'R')),

        mobile_phone       TEXT NOT NULL DEFAULT '',
        phone              TEXT NOT NULL DEFAULT '',
        email              TEXT NOT NULL DEFAULT '',
        address_street     TEXT NOT NULL DEFAULT '',
        address_complement TEXT NOT NULL DEFAULT '',
        address_zipcode    TEXT NOT NULL DEFAULT '',
        address_city       TEXT NOT NULL DEFAULT '',

        job                TEXT NOT NULL DEFAULT '',
        hobbies            TEXT NOT NULL DEFAULT '',
        smoker             INTEGER NOT NULL DEFAULT 0,
        doctor_id          INTEGER REFERENCES doctors(id) ON DELETE SET NULL,
        important_info     TEXT NOT NULL DEFAULT '',

        current_treatment  TEXT NOT NULL DEFAULT '',
        surgical_history   TEXT NOT NULL DEFAULT '',
        medical_history    TEXT NOT NULL DEFAULT '',
        family_history     TEXT NOT NULL DEFAULT '',
        trauma_history     TEXT NOT NULL DEFAULT '',
        medical_reports    TEXT NOT NULL DEFAULT '',

        consent_date       TEXT,
        created_at         TEXT NOT NULL,
        updated_at         TEXT,
        deleted_at         TEXT
    );

    INSERT INTO patients_v11 (id, family_name, birth_name, first_name, birth_date, sex,
        laterality, mobile_phone, phone, email, address_street, address_complement,
        address_zipcode, address_city, job, hobbies, smoker, doctor_id, important_info,
        current_treatment, surgical_history, medical_history, family_history, trauma_history,
        medical_reports, consent_date, created_at, updated_at, deleted_at)
    SELECT id, family_name, birth_name, first_name, birth_date, sex,
        laterality, mobile_phone, phone, email, address_street, address_complement,
        address_zipcode, address_city, job, hobbies, smoker, doctor_id, important_info,
        current_treatment, surgical_history, medical_history, family_history, trauma_history,
        medical_reports, consent_date, created_at, updated_at, deleted_at
    FROM patients;

    DROP TABLE patients;
    ALTER TABLE patients_v11 RENAME TO patients;

    CREATE INDEX patients_by_name ON patients (family_name COLLATE NOCASE, first_name COLLATE NOCASE);
    "),
    // 12 — Modèles de consultation. Chaque praticien a les siens ; leur
    // contenu (mots-clés, textes, drapeaux rouges) est en JSON. Une
    // consultation garde la trace du modèle appliqué (JSON aussi), et chaque
    // praticien retient s'il a déjà reçu les modèles d'exemple.
    Sql("
    CREATE TABLE consultation_templates (
        id              INTEGER PRIMARY KEY,
        practitioner_id INTEGER NOT NULL REFERENCES practitioners(id) ON DELETE CASCADE,
        name            TEXT NOT NULL,
        active          INTEGER NOT NULL DEFAULT 0,
        is_example      INTEGER NOT NULL DEFAULT 0,
        body            TEXT NOT NULL,           -- JSON : TemplateBody
        updated_at      TEXT NOT NULL,
        UNIQUE (practitioner_id, name)
    );

    ALTER TABLE consultations ADD COLUMN applied_template TEXT;  -- JSON : AppliedTemplate
    ALTER TABLE practitioners ADD COLUMN templates_seeded INTEGER NOT NULL DEFAULT 0;
    "),
    // 13 — Drapeaux psychosociaux et questionnaires. La revue des drapeaux
    // d'une consultation est en JSON (comme le modèle appliqué) ; chaque
    // résultat de questionnaire a sa ligne, pour retrouver facilement la
    // passation précédente d'un patient. Un seul résultat par questionnaire
    // et par consultation (« Refaire » remplace).
    Sql("
    ALTER TABLE consultations ADD COLUMN flags TEXT;  -- JSON : FlagReview

    CREATE TABLE questionnaire_results (
        id              INTEGER PRIMARY KEY,
        consultation_id INTEGER NOT NULL REFERENCES consultations(id) ON DELETE CASCADE,
        questionnaire   TEXT NOT NULL,           -- code du catalogue
        mode            TEXT NOT NULL CHECK (mode IN ('patient', 'score')),
        answers         TEXT,                    -- JSON [i32], mode 'patient'
        scores          TEXT NOT NULL,           -- JSON [i32]
        level           TEXT NOT NULL,
        summary         TEXT NOT NULL,
        label           TEXT NOT NULL,
        recorded_at     TEXT NOT NULL,
        UNIQUE (consultation_id, questionnaire)
    );
    CREATE INDEX questionnaire_results_by_consultation
        ON questionnaire_results (consultation_id);
    "),
    // 14 — Fiches patient (spec 009) : blocs, fiches, liens avec les
    // modèles de consultation, fiches remises. Le code de cette version a
    // été perdu, mais des bases ont déjà reçu cette migration : on la garde
    // à l'identique pour que toutes les bases aient le même schéma (et pour
    // reprendre les fiches plus tard).
    Sql("
    CREATE TABLE handout_blocks (
        id              INTEGER PRIMARY KEY,
        practitioner_id INTEGER NOT NULL REFERENCES practitioners(id) ON DELETE CASCADE,
        kind            TEXT NOT NULL CHECK (kind IN ('key_points', 'exercise', 'scale', 'alert',
                                                      'emergency', 'programme', 'log', 'text',
                                                      'heading')),
        title           TEXT NOT NULL,
        category        TEXT NOT NULL CHECK (category IN ('comprendre', 'exercices', 'conseils',
                                                          'alertes', 'carnets')),
        body            TEXT NOT NULL,           -- JSON : BlockBody
        image           BLOB,
        image_format    TEXT CHECK (image_format IN ('png', 'jpg', 'pdf')),
        origin          TEXT NOT NULL DEFAULT '' CHECK (origin IN ('', 'example', 'import')),
        updated_at      TEXT NOT NULL
    );
    CREATE INDEX handout_blocks_by_practitioner ON handout_blocks (practitioner_id);
    CREATE TABLE handouts (
        id              INTEGER PRIMARY KEY,
        practitioner_id INTEGER NOT NULL REFERENCES practitioners(id) ON DELETE CASCADE,
        title           TEXT NOT NULL,
        subtitle        TEXT NOT NULL DEFAULT '',
        active          INTEGER NOT NULL DEFAULT 0,
        origin          TEXT NOT NULL DEFAULT '' CHECK (origin IN ('', 'example', 'import')),
        updated_at      TEXT NOT NULL,
        UNIQUE (practitioner_id, title)
    );
    CREATE TABLE handout_items (
        handout_id INTEGER NOT NULL REFERENCES handouts(id) ON DELETE CASCADE,
        position   INTEGER NOT NULL,
        block_id   INTEGER NOT NULL REFERENCES handout_blocks(id) ON DELETE CASCADE,
        overrides  TEXT NOT NULL DEFAULT '{}',   -- JSON : SettingValues
        PRIMARY KEY (handout_id, position)
    );
    CREATE INDEX handout_items_by_block ON handout_items (block_id);
    CREATE TABLE handout_templates (
        handout_id  INTEGER NOT NULL REFERENCES handouts(id) ON DELETE CASCADE,
        template_id INTEGER NOT NULL REFERENCES consultation_templates(id) ON DELETE CASCADE,
        PRIMARY KEY (handout_id, template_id)
    );
    CREATE TABLE handout_issues (
        id              INTEGER PRIMARY KEY,
        patient_id      INTEGER NOT NULL REFERENCES patients(id) ON DELETE CASCADE,
        consultation_id INTEGER REFERENCES consultations(id) ON DELETE SET NULL,
        practitioner_id INTEGER REFERENCES practitioners(id) ON DELETE SET NULL,
        handout_id      INTEGER REFERENCES handouts(id) ON DELETE SET NULL,
        document_id     INTEGER REFERENCES documents(id) ON DELETE SET NULL,
        title           TEXT NOT NULL,
        issued_on       TEXT NOT NULL,           -- AAAA-MM-JJ (date de la séance)
        issued_at       TEXT NOT NULL,
        emailed_to      TEXT,
        emailed_at      TEXT
    );
    CREATE INDEX handout_issues_by_patient ON handout_issues (patient_id, issued_on);
    ALTER TABLE practitioners ADD COLUMN handouts_seeded INTEGER NOT NULL DEFAULT 0;
    "),
    // 15 — Tests cliniques d'une consultation (régions cochées, résultats,
    // a priori modifiés…), en JSON comme les drapeaux. Le catalogue des
    // tests est dans le code : seuls des codes stables sont enregistrés.
    Sql("
    ALTER TABLE consultations ADD COLUMN clinical_tests TEXT;  -- JSON : ClinicalExam
    "),
    // 16 — Listes de drapeaux rouges complétées pour les modèles d'exemple
    // « Lombalgie » et « Cervicalgie » déjà installés (spec 011).
    Code(example_red_flags),
    // 17 — Exemples reçus, un par un (spec 012) : de nouveaux exemples
    // peuvent ainsi être livrés à un praticien qui a déjà les anciens. Les
    // exemples « Lombalgie » et « Cervicalgie » installés reçoivent les
    // nouveaux mots-clés.
    Code(examples_received),
    // 18 — Douleur de la séance (spec 013) : EN repos / mouvement, EVS,
    // impression de changement, en JSON comme les drapeaux.
    Sql("
    ALTER TABLE consultations ADD COLUMN pain TEXT;  -- JSON : PainRecord
    "),
];

/// Migration 17 : registre des exemples reçus par praticien. Un praticien
/// qui avait reçu les exemples (indicateur global `templates_seeded`, qui
/// n'est plus lu) les a reçus tous les deux : Lombalgie et Cervicalgie.
fn examples_received(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE example_templates_received (
             practitioner_id INTEGER NOT NULL REFERENCES practitioners(id) ON DELETE CASCADE,
             code            TEXT NOT NULL,
             PRIMARY KEY (practitioner_id, code)
         );
         INSERT INTO example_templates_received (practitioner_id, code)
             SELECT id, 'lombalgie' FROM practitioners WHERE templates_seeded = 1
             UNION ALL
             SELECT id, 'cervicalgie' FROM practitioners WHERE templates_seeded = 1;",
    )?;
    example_keywords(conn)
}

/// Migration 17 (suite) : les modèles nommés « Lombalgie » / « Cervicalgie »
/// (éventuellement suivis de « (exemple) ») reçoivent les mots-clés ajoutés
/// à l'exemple qui leur manquent (aux accents et majuscules près). Rien
/// n'est retiré ni réordonné ; un contenu illisible est laissé tel quel.
fn example_keywords(conn: &Connection) -> Result<()> {
    use crate::model::text::fold;
    let rows: Vec<(i64, String, String)> = conn
        .prepare("SELECT id, name, body FROM consultation_templates")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, name, body) in rows {
        let added = crate::model::template_examples::keywords_added(&name);
        if added.is_empty() {
            continue;
        }
        // `Value` : un champ inconnu de cette version est conservé.
        let Ok(mut json) = serde_json::from_str::<serde_json::Value>(&body) else {
            continue;
        };
        let Some(object) = json.as_object_mut() else {
            continue;
        };
        let keywords = object
            .entry("keywords")
            .or_insert_with(|| serde_json::Value::Array(Vec::new()));
        let Some(list) = keywords.as_array_mut() else {
            continue;
        };
        let mut known: Vec<String> = list.iter().filter_map(|k| k.as_str().map(fold)).collect();
        let mut changed = false;
        for k in added {
            if !known.contains(&fold(k)) {
                list.push(serde_json::Value::String(k.to_string()));
                known.push(fold(k));
                changed = true;
            }
        }
        if changed {
            conn.execute(
                "UPDATE consultation_templates SET body = ?1 WHERE id = ?2",
                params![json.to_string(), id],
            )?;
        }
    }
    Ok(())
}

/// Migration 16 : les modèles nommés comme un exemple (« Lombalgie »,
/// « Cervicalgie », éventuellement suivis de « (exemple) ») reçoivent les
/// drapeaux rouges actuels de l'exemple. Seule la liste des drapeaux est
/// remplacée : mots-clés, textes, questionnaires, régions et activation
/// restent ceux du praticien. Les consultations gardent leur copie.
/// Un contenu illisible est laissé tel quel.
fn example_red_flags(conn: &Connection) -> Result<()> {
    let rows: Vec<(i64, String, String)> = conn
        .prepare("SELECT id, name, body FROM consultation_templates")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, name, body) in rows {
        let Some(flags) = crate::model::template_examples::example_flags(&name) else {
            continue;
        };
        // Un `Value` (JSON générique) plutôt qu'un `TemplateBody` : un champ
        // inconnu de cette version est conservé.
        let Ok(mut json) = serde_json::from_str::<serde_json::Value>(&body) else {
            continue;
        };
        let Some(object) = json.as_object_mut() else {
            continue;
        };
        object.insert(
            "flags".into(),
            serde_json::to_value(flags).expect("RedFlag se sérialise toujours"),
        );
        conn.execute(
            "UPDATE consultation_templates SET body = ?1 WHERE id = ?2",
            params![json.to_string(), id],
        )?;
    }
    Ok(())
}

/// Schéma de la migration 5 (les données sont reprises par le code).
const SCHEMA_5: &str = "
    CREATE TABLE practitioners (
        id            INTEGER PRIMARY KEY,
        first_name    TEXT NOT NULL DEFAULT '',
        family_name   TEXT NOT NULL,
        password_hash TEXT,                    -- NULL : à définir (reprise)
        profile       TEXT NOT NULL,           -- JSON : tarifs, préférences…
        created_at    TEXT NOT NULL
    );

    CREATE TABLE cabinets (
        id   INTEGER PRIMARY KEY,
        data TEXT NOT NULL                     -- JSON : nom, adresse…
    );

    -- Qui exerce où, avec le SIRET de ce lieu d'exercice.
    CREATE TABLE memberships (
        practitioner_id INTEGER NOT NULL REFERENCES practitioners(id) ON DELETE CASCADE,
        cabinet_id      INTEGER NOT NULL REFERENCES cabinets(id) ON DELETE CASCADE,
        siret           TEXT NOT NULL DEFAULT '',
        PRIMARY KEY (practitioner_id, cabinet_id)
    );

    ALTER TABLE consultations ADD COLUMN practitioner_id INTEGER REFERENCES practitioners(id);
    ALTER TABLE consultations ADD COLUMN cabinet_id INTEGER REFERENCES cabinets(id);

    -- Les factures gagnent un praticien (numérotation propre à chacun) et un
    -- cabinet. SQLite ne sait pas modifier une contrainte UNIQUE : on recrée
    -- la table, on y recopie les factures, puis on remplace l'ancienne.
    CREATE TABLE invoices_v5 (
        id              INTEGER PRIMARY KEY,
        kind            TEXT NOT NULL CHECK (kind IN ('invoice', 'credit_note')),
        practitioner_id INTEGER NOT NULL REFERENCES practitioners(id) ON DELETE RESTRICT,
        cabinet_id      INTEGER REFERENCES cabinets(id) ON DELETE RESTRICT,
        year            INTEGER NOT NULL,
        sequence        INTEGER NOT NULL,
        date            TEXT NOT NULL,
        patient_id      INTEGER NOT NULL REFERENCES patients(id) ON DELETE RESTRICT,
        consultation_id INTEGER REFERENCES consultations(id) ON DELETE RESTRICT,
        amount_cents    INTEGER NOT NULL,
        payment_method  TEXT NOT NULL CHECK (payment_method IN ('card', 'cash', 'check', 'transfer')),
        paid_on         TEXT,
        cancels         INTEGER UNIQUE REFERENCES invoices_v5(id),
        snapshot        TEXT NOT NULL,
        UNIQUE (practitioner_id, year, sequence)
    );
";

/// Fin de la migration 5, une fois les factures recopiées.
const SCHEMA_5_END: &str = "
    DROP TABLE invoices;
    ALTER TABLE invoices_v5 RENAME TO invoices;

    CREATE INDEX invoices_by_patient ON invoices (patient_id);
    CREATE INDEX invoices_by_consultation ON invoices (consultation_id);

    CREATE TRIGGER invoices_immutable
    BEFORE UPDATE OF kind, practitioner_id, cabinet_id, year, sequence, date, patient_id,
                     consultation_id, amount_cents, cancels, snapshot ON invoices
    BEGIN
        SELECT RAISE(ABORT, 'une facture émise ne peut pas être modifiée');
    END;

    CREATE TRIGGER invoices_never_deleted
    BEFORE DELETE ON invoices
    BEGIN
        SELECT RAISE(ABORT, 'une facture émise ne peut pas être supprimée');
    END;
";

/// Les paramètres tels qu'ils étaient avant la migration 5 : ils mêlaient
/// praticien, cabinet et réglages globaux. On ne s'en sert que pour la reprise.
#[derive(Default, Deserialize)]
#[serde(default)]
struct LegacySettings {
    practitioner_family_name: String,
    practitioner_first_name: String,
    practitioner_title: String,
    professional_id_label: String,
    professional_id: String,
    siret: String,
    office_name: String,
    address_street: String,
    address_complement: String,
    address_zipcode: String,
    address_city: String,
    phone: String,
    email: String,
    rates: Vec<Rate>,
    default_rate: usize,
    default_amount: Option<Amount>,
    default_label: Option<String>,
    invoice_footer: Option<String>,
    invoice_start_number: Option<i64>,
    stamp_image: Option<i64>,
    signature_image: Option<i64>,
    theme: Option<String>,
    backup_dir: String,
    backup_keep: Option<i64>,
}

impl LegacySettings {
    fn profile(&self) -> Profile {
        let defaults = Profile::default();
        // Le tout premier format n'avait qu'un tarif unique.
        let rates = if self.rates.is_empty() {
            let standard = Rate::standard();
            vec![Rate {
                name: standard.name,
                label: self.default_label.clone().unwrap_or(standard.label),
                amount: self.default_amount.unwrap_or(standard.amount),
            }]
        } else {
            self.rates.clone()
        };
        let non_empty = |value: &str, default: String| {
            if value.trim().is_empty() {
                default
            } else {
                value.to_string()
            }
        };
        Profile {
            title: non_empty(&self.practitioner_title, defaults.title),
            professional_id_label: non_empty(
                &self.professional_id_label,
                defaults.professional_id_label,
            ),
            professional_id: self.professional_id.clone(),
            email: self.email.clone(),
            rates,
            default_rate: self.default_rate,
            invoice_footer: self
                .invoice_footer
                .clone()
                .unwrap_or(defaults.invoice_footer),
            invoice_start_number: self.invoice_start_number.unwrap_or(1),
            stamp_image: self.stamp_image,
            signature_image: self.signature_image,
            theme: self.theme.clone().unwrap_or(defaults.theme),
            accent: defaults.accent,
            animations: defaults.animations,
            default_cabinet: None,
            invoice_resume: None,
            mail: crate::mail::MailSettings::default(),
        }
        .normalize()
    }

    fn cabinet(&self) -> Cabinet {
        Cabinet {
            id: None,
            name: self.office_name.clone(),
            address_street: self.address_street.clone(),
            address_complement: self.address_complement.clone(),
            address_zipcode: self.address_zipcode.clone(),
            address_city: self.address_city.clone(),
            phone: self.phone.clone(),
            email: self.email.clone(),
            deleted_at: None,
        }
    }
}

/// Migration 5 : plusieurs praticiens et cabinets, avec reprise des données.
///
/// Les anciens paramètres deviennent un premier praticien (sans mot de passe :
/// il le choisira à sa première connexion) et un premier cabinet, auxquels on
/// rattache les consultations et factures existantes.
fn multi_practitioners(conn: &Connection) -> Result<()> {
    conn.execute_batch(SCHEMA_5)?;

    let json: Option<String> = conn
        .query_row("SELECT data FROM settings WHERE id = 1", [], |r| r.get(0))
        .optional()?;
    let legacy: LegacySettings = json
        .as_deref()
        .and_then(|j| serde_json::from_str(j).ok())
        .unwrap_or_default();
    let has_invoices: bool =
        conn.query_row("SELECT EXISTS (SELECT 1 FROM invoices)", [], |r| r.get(0))?;

    let mut practitioner_id = None;
    let mut cabinet_id = None;
    if !legacy.practitioner_family_name.trim().is_empty() || has_invoices {
        let mut profile = legacy.profile();
        let cabinet = legacy.cabinet();
        if cabinet != Cabinet::default() || has_invoices {
            conn.execute(
                "INSERT INTO cabinets (data) VALUES (?1)",
                [serde_json::to_string(&cabinet).expect("Cabinet se sérialise toujours")],
            )?;
            cabinet_id = Some(conn.last_insert_rowid());
            profile.default_cabinet = cabinet_id;
        }
        let family_name = match legacy.practitioner_family_name.trim() {
            "" => "Praticien",
            name => name,
        };
        conn.execute(
            "INSERT INTO practitioners (first_name, family_name, password_hash, profile, created_at)
             VALUES (?1, ?2, NULL, ?3, ?4)",
            params![
                legacy.practitioner_first_name.trim(),
                family_name,
                serde_json::to_string(&profile).expect("Profile se sérialise toujours"),
                Local::now().naive_local(),
            ],
        )?;
        let id = conn.last_insert_rowid();
        practitioner_id = Some(id);
        if let Some(cabinet_id) = cabinet_id {
            conn.execute(
                "INSERT INTO memberships (practitioner_id, cabinet_id, siret) VALUES (?1, ?2, ?3)",
                params![id, cabinet_id, legacy.siret.trim()],
            )?;
        }
        conn.execute(
            "UPDATE consultations SET practitioner_id = ?1, cabinet_id = ?2",
            params![id, cabinet_id],
        )?;
    }

    // Recopie des factures (dans l'ordre : un avoir référence une facture
    // antérieure), rattachées au praticien repris.
    conn.execute(
        "INSERT INTO invoices_v5 (id, kind, practitioner_id, cabinet_id, year, sequence, date,
            patient_id, consultation_id, amount_cents, payment_method, paid_on, cancels, snapshot)
         SELECT id, kind, ?1, ?2, year, sequence, date, patient_id, consultation_id,
            amount_cents, payment_method, paid_on, cancels, snapshot
         FROM invoices ORDER BY id",
        params![practitioner_id, cabinet_id],
    )?;
    conn.execute_batch(SCHEMA_5_END)?;

    // Il ne reste dans les paramètres que les réglages globaux.
    let settings = Settings {
        backup_dir: legacy.backup_dir.clone(),
        backup_keep: legacy.backup_keep.unwrap_or(30),
        last_practitioner: practitioner_id,
        imported_at: None,
    };
    if json.is_some() {
        conn.execute(
            "UPDATE settings SET data = ?1 WHERE id = 1",
            [serde_json::to_string(&settings).expect("Settings se sérialise toujours")],
        )?;
    }
    Ok(())
}

/// Version du schéma que cette version du logiciel sait lire.
pub fn current_version() -> i64 {
    MIGRATIONS.len() as i64
}

pub fn run(conn: &mut Connection) -> Result<()> {
    run_until(conn, MIGRATIONS.len())
}

/// Applique les migrations jusqu'à la version `target` incluse (les tests
/// s'en servent pour fabriquer une base d'une ancienne version).
pub(super) fn run_until(conn: &mut Connection, target: usize) -> Result<()> {
    apply(conn, MIGRATIONS, target)
}

/// Applique `migrations[current..target]`, où `current` est la version de la
/// base. Séparée de `run_until` pour que les tests puissent lui passer leur
/// propre liste.
///
/// Les clés étrangères sont désactivées pendant les migrations : c'est la
/// procédure officielle de SQLite pour reconstruire une table à laquelle
/// d'autres renvoient (https://sqlite.org/lang_altertable.html#otheralter).
/// Clés actives, `DROP TABLE patients` serait refusé par les `ON DELETE
/// RESTRICT` des consultations et factures. En échange, chaque migration
/// passe `PRAGMA foreign_key_check` avant son `commit` : si elle a cassé une
/// référence, elle est annulée en entier.
fn apply(conn: &mut Connection, migrations: &[Migration], target: usize) -> Result<()> {
    // SQLite ne connaît que des entiers signés : on lit un `i64`, puis on le
    // convertit en `usize` (le type des indices de tableau en Rust).
    let current: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let current = current as usize;
    if current >= target.min(migrations.len()) {
        return Ok(());
    }

    // `PRAGMA foreign_keys` est sans effet dans une transaction : on le
    // change avant d'ouvrir la première.
    let foreign_keys: bool = conn.pragma_query_value(None, "foreign_keys", |row| row.get(0))?;
    conn.pragma_update(None, "foreign_keys", false)?;
    let result = apply_each(conn, migrations, current, target);
    // On rétablit la valeur d'origine même si une migration a échoué ; la
    // première erreur reste celle qu'on renvoie.
    let restored = conn.pragma_update(None, "foreign_keys", foreign_keys);
    result.and(restored)
}

fn apply_each(
    conn: &mut Connection,
    migrations: &[Migration],
    current: usize,
    target: usize,
) -> Result<()> {
    // `skip(current)` saute les migrations déjà appliquées.
    for (index, migration) in migrations.iter().enumerate().take(target).skip(current) {
        // Une transaction par migration : soit tout passe, soit rien.
        let tx = conn.transaction()?;
        match migration {
            Sql(sql) => tx.execute_batch(sql)?,
            // `&tx` : une `Transaction` s'utilise comme une `Connection`.
            Code(step) => step(&tx)?,
        }
        // Une ligne renvoyée = une référence cassée. Abandonner `tx` sans
        // `commit` (en sortant par `?`) annule la migration.
        let broken: Option<String> = tx
            .query_row("PRAGMA foreign_key_check", [], |row| row.get(0))
            .optional()?;
        if let Some(table) = broken {
            return Err(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CONSTRAINT_FOREIGNKEY),
                Some(format!(
                    "la migration {} casse une clé étrangère de la table {table}",
                    index + 1
                )),
            ));
        }
        tx.pragma_update(None, "user_version", index as i64 + 1)?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Garde-fou : le nombre de migrations ne change que volontairement.
    /// Les options du profil vivent dans son JSON et n'en ajoutent aucune ;
    /// les modèles de consultation ont ajouté la 12, les drapeaux
    /// psychosociaux et questionnaires la 13, les fiches patient la 14,
    /// les tests cliniques la 15, les drapeaux rouges des exemples la 16,
    /// le registre des exemples reçus la 17, la douleur de la séance la 18.
    #[test]
    fn aucune_migration_ajoutee() {
        assert_eq!(current_version(), 18);
    }

    #[test]
    fn migrations_idempotentes() {
        let mut conn = Connection::open_in_memory().unwrap();
        run(&mut conn).unwrap();
        // Une seconde exécution ne doit rien refaire (ni échouer).
        run(&mut conn).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version as usize, MIGRATIONS.len());
    }

    /// Une base telle qu'elle était en version 4, avec les paramètres d'un
    /// praticien unique, une consultation, une facture et son avoir.
    fn legacy_v4_db() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        run_until(&mut conn, 4).unwrap();
        conn.execute_batch(
            r#"
            INSERT INTO settings (id, data) VALUES (1, '{"practitioner_family_name":"Dupont",
                "practitioner_first_name":"Camille","professional_id":"123456789",
                "siret":"12345678900012","office_name":"Cabinet Bellecour",
                "address_street":"1 place Bellecour","address_city":"Lyon",
                "rates":[{"name":"Enfant","label":"Consultation enfant","amount":5000}],
                "theme":"nord","stamp_image":null,"backup_keep":12}');
            INSERT INTO patients (id, family_name, first_name, birth_date, created_at)
                VALUES (1, 'Martin', 'Léa', '1992-03-12', '2026-01-01');
            INSERT INTO consultations (id, patient_id, date, kind, status)
                VALUES (1, 1, '2026-11-27 10:00:00', 'normal', 'closed');
            INSERT INTO invoices (id, kind, year, sequence, date, patient_id, consultation_id,
                amount_cents, payment_method, paid_on, cancels, snapshot)
                VALUES (1, 'invoice', 2026, 1, '2026-11-27 10:30:00', 1, 1, 6000, 'card', NULL, NULL, '{}'),
                       (2, 'credit_note', 2026, 2, '2026-11-27 11:00:00', 1, 1, -6000, 'card', NULL, 1, '{}');
            "#,
        )
        .unwrap();
        conn
    }

    #[test]
    fn reprise_vers_plusieurs_praticiens() {
        let mut conn = legacy_v4_db();
        run(&mut conn).unwrap();

        // Le praticien repris, sans mot de passe, avec son profil.
        let (pid, family, hash, profile): (i64, String, Option<String>, String) = conn
            .query_row(
                "SELECT id, family_name, password_hash, profile FROM practitioners",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(family, "Dupont");
        assert!(
            hash.is_none(),
            "il choisira son mot de passe à la connexion"
        );
        let profile: Profile = serde_json::from_str(&profile).unwrap();
        assert_eq!(profile.rates[0].name, "Enfant");
        assert_eq!(profile.theme, "nord");
        assert_eq!(profile.professional_id, "123456789");

        // Le cabinet, et le SIRET porté par le lien praticien–cabinet.
        let (cid, siret): (i64, String) = conn
            .query_row(
                "SELECT cabinet_id, siret FROM memberships WHERE practitioner_id = ?1",
                [pid],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(siret, "12345678900012");
        assert_eq!(profile.default_cabinet, Some(cid));

        // Consultations et factures rattachées, avoir compris.
        let linked: i64 = conn
            .query_row(
                "SELECT (SELECT COUNT(*) FROM consultations WHERE practitioner_id = ?1 AND cabinet_id = ?2)
                      + (SELECT COUNT(*) FROM invoices WHERE practitioner_id = ?1 AND cabinet_id = ?2)",
                [pid, cid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(linked, 3);
        let cancels: Option<i64> = conn
            .query_row("SELECT cancels FROM invoices WHERE id = 2", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(cancels, Some(1));

        // Les factures restent immuables après reconstruction de la table.
        assert!(
            conn.execute("UPDATE invoices SET amount_cents = 1", [])
                .is_err()
        );
        assert!(conn.execute("DELETE FROM invoices", []).is_err());

        // Les paramètres ne gardent que le global.
        let settings: String = conn
            .query_row("SELECT data FROM settings", [], |r| r.get(0))
            .unwrap();
        let settings: Settings = serde_json::from_str(&settings).unwrap();
        assert_eq!(settings.backup_keep, 12);
        assert_eq!(settings.last_practitioner, Some(pid));
        assert!(!serde_json::to_string(&settings).unwrap().contains("siret"));
    }

    #[test]
    fn reprise_d_une_base_vierge() {
        let mut conn = Connection::open_in_memory().unwrap();
        run_until(&mut conn, 4).unwrap();
        run(&mut conn).unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM practitioners", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            count, 0,
            "aucun praticien inventé : l'assistant de démarrage s'en chargera"
        );
    }

    #[test]
    fn numerotation_propre_a_chaque_praticien() {
        let mut conn = Connection::open_in_memory().unwrap();
        run(&mut conn).unwrap();
        conn.execute_batch(
            "INSERT INTO practitioners (id, family_name, profile, created_at) VALUES (1, 'A', '{}', ''), (2, 'B', '{}', '');
             INSERT INTO patients (id, family_name, birth_date, created_at) VALUES (1, 'P', '2000-01-01', '');",
        )
        .unwrap();
        let insert = |practitioner: i64| {
            conn.execute(
                "INSERT INTO invoices (kind, practitioner_id, year, sequence, date, patient_id,
                    amount_cents, payment_method, snapshot)
                 VALUES ('invoice', ?1, 2026, 1, '', 1, 6000, 'card', '{}')",
                [practitioner],
            )
        };
        assert!(insert(1).is_ok());
        assert!(
            insert(2).is_ok(),
            "chacun sa numérotation : 2026-0001 pour les deux"
        );
        assert!(
            insert(1).is_err(),
            "mais pas deux fois le même numéro pour un praticien"
        );
    }

    #[test]
    fn documents_apres_la_version_5() {
        let mut conn = Connection::open_in_memory().unwrap();
        run_until(&mut conn, 5).unwrap();
        conn.execute(
            "INSERT INTO patients (id, family_name, birth_date, created_at) VALUES (1, 'P', '2000-01-01', '')",
            [],
        )
        .unwrap();
        run(&mut conn).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert!(version >= 6);

        // Un document valide, puis trois que les contraintes refusent.
        let insert = |name: &str, format: &str, data: &[u8]| {
            conn.execute(
                "INSERT INTO documents (patient_id, name, document_date, format, data, added_at)
                 VALUES (1, ?1, '2026-03-12', ?2, ?3, '')",
                rusqlite::params![name, format, data],
            )
        };
        assert!(insert("Radio", "pdf", b"%PDF").is_ok());
        assert!(insert("   ", "pdf", b"%PDF").is_err(), "nom vide");
        assert!(insert("Radio", "gif", b"GIF89a").is_err(), "format inconnu");
        assert!(insert("Radio", "pdf", b"").is_err(), "fichier vide");
    }

    #[test]
    fn envois_apres_la_version_6() {
        let mut conn = Connection::open_in_memory().unwrap();
        run_until(&mut conn, 6).unwrap();
        conn.execute_batch(
            "INSERT INTO practitioners (id, family_name, profile, created_at) VALUES (1, 'A', '{}', '');
             INSERT INTO patients (id, family_name, birth_date, created_at) VALUES (1, 'P', '2000-01-01', '');
             INSERT INTO invoices (id, kind, practitioner_id, year, sequence, date, patient_id,
                amount_cents, payment_method, snapshot)
             VALUES (1, 'invoice', 1, 2026, 1, '', 1, 5500, 'card', '{}');",
        )
        .unwrap();
        run(&mut conn).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert!(version >= 7);
        let insert = |recipient: &str, ok: i64| {
            conn.execute(
                "INSERT INTO invoice_emails (invoice_id, practitioner_id, sent_at, recipient, ok)
                 VALUES (1, 1, '2026-11-27 10:00:00', ?1, ?2)",
                rusqlite::params![recipient, ok],
            )
        };
        assert!(insert("lea@example.fr", 1).is_ok());
        assert!(insert("sans-arobase", 1).is_err(), "adresse sans @");
        assert!(insert("lea@example.fr", 2).is_err(), "ok vaut 0 ou 1");
    }

    #[test]
    fn migration_8_motif_vide() {
        let mut conn = Connection::open_in_memory().unwrap();
        run_until(&mut conn, 7).unwrap();
        conn.execute_batch(
            "INSERT INTO patients (id, family_name, birth_date, created_at) VALUES (1, 'P', '2000-01-01', '');
             INSERT INTO consultations (id, patient_id, date, kind, status, reason)
             VALUES (1, 1, '2026-11-01 10:00:00', 'normal', 'closed', 'Lombalgie');",
        )
        .unwrap();
        run(&mut conn).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert!(version >= 8);
        let reason: String = conn
            .query_row(
                "SELECT not_billed_reason FROM consultations WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(reason, "", "une consultation existante n'a pas de motif");
    }

    #[test]
    fn migration_9_patients_actifs() {
        let mut conn = Connection::open_in_memory().unwrap();
        run_until(&mut conn, 8).unwrap();
        conn.execute(
            "INSERT INTO patients (id, family_name, birth_date, created_at) VALUES (1, 'P', '2000-01-01', '')",
            [],
        )
        .unwrap();
        run(&mut conn).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert!(version >= 9);
        let deleted: Option<String> = conn
            .query_row("SELECT deleted_at FROM patients WHERE id = 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(deleted, None, "un patient existant reste actif");
    }

    #[test]
    fn migration_10_le_plus_ancien_devient_administrateur() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        run_until(&mut conn, 9).unwrap();
        conn.execute_batch(
            "INSERT INTO practitioners (id, family_name, profile, created_at)
                 VALUES (3, 'Leroy', '{}', '2026-03-01'),
                        (1, 'Dupont', '{}', '2026-01-01'),
                        (2, 'Martin', '{}', '2026-02-01');
             INSERT INTO cabinets (id, data) VALUES (1, '{}'), (2, '{}');",
        )
        .unwrap();
        run(&mut conn).unwrap();
        let admins: Vec<i64> = conn
            .prepare("SELECT id FROM practitioners WHERE is_admin = 1")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(admins, vec![1]);
        let marked: i64 = conn
            .query_row(
                "SELECT (SELECT COUNT(*) FROM practitioners WHERE retired_at IS NOT NULL)
                      + (SELECT COUNT(*) FROM cabinets WHERE deleted_at IS NOT NULL)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(marked, 0, "personne n'est retiré, aucun cabinet supprimé");

        // Base vide : aucun administrateur, et aucune erreur.
        let mut empty = Connection::open_in_memory().unwrap();
        run(&mut empty).unwrap();
        let count: i64 = empty
            .query_row(
                "SELECT COUNT(*) FROM practitioners WHERE is_admin = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn les_triggers_gardent_un_administrateur_et_un_cabinet() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        run(&mut conn).unwrap();
        conn.execute_batch(
            "INSERT INTO practitioners (id, family_name, profile, created_at, is_admin)
                 VALUES (1, 'Dupont', '{}', '', 1), (2, 'Martin', '{}', '', 0);
             INSERT INTO cabinets (id, data) VALUES (1, '{}'), (2, '{}');",
        )
        .unwrap();
        let err = conn
            .execute("UPDATE practitioners SET is_admin = 0 WHERE id = 1", [])
            .unwrap_err();
        assert!(
            err.to_string()
                .contains("il faut au moins un administrateur")
        );
        assert!(
            conn.execute("UPDATE practitioners SET retired_at = 'x' WHERE id = 1", [])
                .is_err()
        );
        // Retirer un non-administrateur reste possible.
        conn.execute("UPDATE practitioners SET retired_at = 'x' WHERE id = 2", [])
            .unwrap();

        conn.execute("UPDATE cabinets SET deleted_at = 'x' WHERE id = 1", [])
            .unwrap();
        let err = conn
            .execute("UPDATE cabinets SET deleted_at = 'x' WHERE id = 2", [])
            .unwrap_err();
        assert!(err.to_string().contains("il faut au moins un cabinet"));
        assert!(
            conn.execute("DELETE FROM cabinets WHERE id = 2", [])
                .is_err()
        );
        conn.execute("DELETE FROM cabinets WHERE id = 1", [])
            .unwrap();
    }

    fn foreign_keys(conn: &Connection) -> bool {
        conn.pragma_query_value(None, "foreign_keys", |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn les_migrations_retablissent_les_cles_etrangeres() {
        let mut on = Connection::open_in_memory().unwrap();
        on.pragma_update(None, "foreign_keys", true).unwrap();
        run(&mut on).unwrap();
        assert!(foreign_keys(&on));

        // La SQLite embarquée par rusqlite les active par défaut : on les
        // coupe explicitement.
        let mut off = Connection::open_in_memory().unwrap();
        off.pragma_update(None, "foreign_keys", false).unwrap();
        run(&mut off).unwrap();
        assert!(!foreign_keys(&off));
    }

    #[test]
    fn une_migration_qui_casse_une_reference_est_annulee() {
        const STEPS: &[Migration] = &[
            Sql("CREATE TABLE parent (id INTEGER PRIMARY KEY);
                 CREATE TABLE child (parent_id INTEGER NOT NULL REFERENCES parent(id));
                 INSERT INTO parent (id) VALUES (1);
                 INSERT INTO child (parent_id) VALUES (1);"),
            Sql("DELETE FROM parent;"),
        ];
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        let err = apply(&mut conn, STEPS, STEPS.len()).unwrap_err();
        assert!(err.to_string().contains("migration 2"), "{err}");

        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, 1, "seule la première migration est passée");
        let parents: i64 = conn
            .query_row("SELECT COUNT(*) FROM parent", [], |r| r.get(0))
            .unwrap();
        assert_eq!(parents, 1, "la suppression a été annulée");
        assert!(foreign_keys(&conn), "les clés étrangères sont rétablies");
    }

    /// Toutes les lignes de `patients`, chaque colonne lue comme texte.
    fn patients_rows(conn: &Connection) -> Vec<Vec<Option<String>>> {
        let mut stmt = conn.prepare("SELECT * FROM patients ORDER BY id").unwrap();
        let n = stmt.column_count();
        stmt.query_map([], |row| {
            (0..n)
                .map(|i| {
                    let value: rusqlite::types::Value = row.get(i)?;
                    Ok(match value {
                        rusqlite::types::Value::Null => None,
                        rusqlite::types::Value::Integer(v) => Some(v.to_string()),
                        rusqlite::types::Value::Text(v) => Some(v),
                        other => Some(format!("{other:?}")),
                    })
                })
                .collect()
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
    }

    fn patients_columns(conn: &Connection) -> Vec<String> {
        conn.prepare("SELECT name FROM pragma_table_info('patients')")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    #[test]
    fn migration_11_non_binaire_sans_perte() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        run_until(&mut conn, 10).unwrap();
        conn.execute_batch(
            "INSERT INTO practitioners (id, family_name, profile, created_at, is_admin)
                 VALUES (1, 'Dupont', '{}', '', 1);
             INSERT INTO cabinets (id, data) VALUES (1, '{}');
             INSERT INTO doctors (id, family_name) VALUES (1, 'Durand');
             INSERT INTO patients (id, family_name, first_name, birth_date, sex, laterality,
                 smoker, doctor_id, important_info, consent_date, created_at)
                 VALUES (1, 'Martin', 'Léa', '1992-03-12', 'F', 'R', 1, 1, 'Allergie',
                         '2026-01-01', '2026-01-01');
             INSERT INTO patients (id, family_name, birth_date, sex, created_at)
                 VALUES (2, 'Petit', '1980-01-01', 'M', '2026-01-02');
             INSERT INTO patients (id, family_name, birth_date, created_at, deleted_at)
                 VALUES (3, '', '0001-01-01', '2026-01-03', '2026-06-01');
             INSERT INTO consultations (id, patient_id, date, kind, status)
                 VALUES (1, 1, '2026-11-27 10:00:00', 'normal', 'closed'),
                        (2, 3, '2026-11-28 10:00:00', 'normal', 'closed');
             INSERT INTO documents (patient_id, name, document_date, format, data, added_at)
                 VALUES (2, 'Radio', '2026-03-12', 'pdf', X'25504446', '');
             INSERT INTO invoices (id, kind, practitioner_id, year, sequence, date, patient_id,
                 consultation_id, amount_cents, payment_method, cancels, snapshot)
                 VALUES (1, 'invoice', 1, 2026, 1, '', 1, 1, 5500, 'card', NULL, '{}'),
                        (2, 'credit_note', 1, 2026, 2, '', 1, 1, -5500, 'card', 1, '{}');",
        )
        .unwrap();
        let columns = patients_columns(&conn);
        let before = patients_rows(&conn);

        run(&mut conn).unwrap();

        assert_eq!(
            patients_columns(&conn),
            columns,
            "mêmes colonnes, même ordre"
        );
        assert_eq!(patients_rows(&conn), before, "aucune valeur ne change");
        assert!(foreign_keys(&conn));
        let broken: i64 = conn
            .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(broken, 0);
        let index: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_schema WHERE type = 'index' AND name = 'patients_by_name'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(index, 1);

        // La contrainte accepte désormais 'N', et seulement F, M, N.
        conn.execute("UPDATE patients SET sex = 'N' WHERE id = 2", [])
            .unwrap();
        assert!(
            conn.execute("UPDATE patients SET sex = 'Z' WHERE id = 2", [])
                .is_err()
        );
        // Les clés étrangères des tables filles visent la nouvelle table.
        assert!(
            conn.execute("DELETE FROM patients WHERE id = 1", [])
                .is_err(),
            "un patient facturé ne peut pas disparaître"
        );
        assert!(
            conn.execute("DELETE FROM patients WHERE id = 2", [])
                .is_err(),
            "un patient avec un document non plus"
        );
        assert!(
            conn.execute(
                "INSERT INTO consultations (patient_id, date, kind, status)
                 VALUES (99, '2026-11-29 10:00:00', 'normal', 'closed')",
                []
            )
            .is_err(),
            "une consultation doit viser un patient existant"
        );
        // Les factures restent immuables.
        assert!(
            conn.execute("DELETE FROM invoices WHERE id = 2", [])
                .is_err()
        );
        let invoices: i64 = conn
            .query_row("SELECT COUNT(*) FROM invoices", [], |r| r.get(0))
            .unwrap();
        assert_eq!(invoices, 2);
    }

    #[test]
    fn migration_12_modeles_sans_perte() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        run_until(&mut conn, 11).unwrap();
        conn.execute_batch(
            "INSERT INTO practitioners (id, family_name, profile, created_at, is_admin)
                 VALUES (1, 'Dupont', '{}', '', 1);
             INSERT INTO patients (id, family_name, birth_date, created_at)
                 VALUES (1, 'Martin', '1992-03-12', '2026-01-01');
             INSERT INTO consultations (id, patient_id, date, kind, status, reason, anamnesis)
                 VALUES (1, 1, '2026-11-27 10:00:00', 'normal', 'closed', 'Lombalgie', 'Depuis 3 jours');",
        )
        .unwrap();

        run(&mut conn).unwrap();

        let (reason, anamnesis, template): (String, String, Option<String>) = conn
            .query_row(
                "SELECT reason, anamnesis, applied_template FROM consultations WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(
            (reason.as_str(), anamnesis.as_str()),
            ("Lombalgie", "Depuis 3 jours")
        );
        assert_eq!(
            template, None,
            "aucun modèle appliqué aux anciennes séances"
        );
        let seeded: i64 = conn
            .query_row(
                "SELECT templates_seeded FROM practitioners WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(seeded, 0, "exemples pas encore fournis");

        // Un nom de modèle est unique pour un praticien.
        let insert = "INSERT INTO consultation_templates (practitioner_id, name, body, updated_at)
                      VALUES (1, 'Lombalgie', '{}', '')";
        conn.execute(insert, []).unwrap();
        assert!(conn.execute(insert, []).is_err());
    }

    #[test]
    fn migration_13_drapeaux_et_questionnaires() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        run_until(&mut conn, 12).unwrap();
        conn.execute_batch(
            "INSERT INTO patients (id, family_name, birth_date, created_at)
                 VALUES (1, 'Martin', '1992-03-12', '2026-01-01');
             INSERT INTO consultations (id, patient_id, date, kind, status, reason)
                 VALUES (1, 1, '2026-11-27 10:00:00', 'normal', 'closed', 'Lombalgie');",
        )
        .unwrap();

        run(&mut conn).unwrap();

        let (reason, flags): (String, Option<String>) = conn
            .query_row(
                "SELECT reason, flags FROM consultations WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((reason.as_str(), flags), ("Lombalgie", None));

        let insert = "INSERT INTO questionnaire_results (consultation_id, questionnaire, mode,
                          scores, level, summary, label, recorded_at)
                      VALUES (1, 'tsk', 'score', '[44]', 'high', 'Kinésiophobie élevée', '44 / 68', '')";
        conn.execute(insert, []).unwrap();
        assert!(
            conn.execute(insert, []).is_err(),
            "un seul TSK par consultation"
        );
        // Supprimer la consultation emporte ses résultats.
        conn.execute("DELETE FROM consultations WHERE id = 1", [])
            .unwrap();
        let left: i64 = conn
            .query_row("SELECT COUNT(*) FROM questionnaire_results", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn migration_15_tests_cliniques() {
        // Une base qui a déjà reçu la 14 (fiches patient), comme celle de
        // l'utilisateur : la 15 ajoute la colonne sans rien perdre.
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        run_until(&mut conn, 14).unwrap();
        conn.execute_batch(
            "INSERT INTO patients (id, family_name, birth_date, created_at)
                 VALUES (1, 'Martin', '1992-03-12', '2026-01-01');
             INSERT INTO consultations (id, patient_id, date, kind, status, reason, examination)
                 VALUES (1, 1, '2026-11-27 10:00:00', 'normal', 'closed', 'Lombalgie', 'Lasègue négatif');",
        )
        .unwrap();

        run(&mut conn).unwrap();

        let (reason, exam, tests): (String, String, Option<String>) = conn
            .query_row(
                "SELECT reason, examination, clinical_tests FROM consultations WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(
            (reason.as_str(), exam.as_str(), tests),
            ("Lombalgie", "Lasègue négatif", None)
        );
    }

    #[test]
    fn migration_16_drapeaux_des_exemples() {
        use crate::model::template::{AppliedTemplate, RedFlag, TemplateBody};
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        run_until(&mut conn, 15).unwrap();
        // Un « Lombalgie » activé, aux mots-clés retouchés, avec l'ancienne
        // liste de 8 drapeaux ; un exemple renommé « (exemple) » ; un modèle
        // du praticien ; un contenu illisible.
        let old = TemplateBody {
            keywords: vec!["lumbago".into(), "mon mot".into()],
            flags: vec![RedFlag::new("Ancien drapeau", crate::model::template::Level::Medical); 8],
            regions: vec!["lombaire".into()],
            ..Default::default()
        };
        let old_json = serde_json::to_string(&old).unwrap();
        let mine = r#"{"keywords":["dos"],"flags":[{"label":"Le mien","level":"urgent"}]}"#;
        let applied = AppliedTemplate {
            name: "Lombalgie".into(),
            flags: old.flags.clone(),
            answers: vec![Default::default(); 8],
            ..Default::default()
        };
        conn.execute_batch(
            "INSERT INTO practitioners (id, family_name, profile, created_at, is_admin)
                 VALUES (1, 'Praticien', '{}', '', 1);
             INSERT INTO patients (id, family_name, birth_date, created_at)
                 VALUES (1, 'Patient', '1990-01-01', '2026-01-01');",
        )
        .unwrap();
        let insert = "INSERT INTO consultation_templates
                          (id, practitioner_id, name, active, is_example, body, updated_at)
                      VALUES (?1, 1, ?2, ?3, 0, ?4, '2026-11-01 10:00:00')";
        conn.execute(insert, params![1, "Lombalgie", 1, old_json])
            .unwrap();
        conn.execute(insert, params![2, "Cervicalgie (exemple)", 0, old_json])
            .unwrap();
        conn.execute(insert, params![3, "Mon dos", 1, mine])
            .unwrap();
        conn.execute(insert, params![4, "Cervicalgie", 0, "illisible"])
            .unwrap();
        conn.execute(
            "INSERT INTO consultations (id, patient_id, date, kind, status, reason, applied_template)
                 VALUES (1, 1, '2026-11-27 10:00:00', 'normal', 'closed', 'Lombalgie', ?1)",
            [applied.to_json()],
        )
        .unwrap();

        run_until(&mut conn, 16).unwrap();

        let body = |id: i64| -> (String, bool, String) {
            conn.query_row(
                "SELECT body, active, updated_at FROM consultation_templates WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap()
        };
        let examples = crate::model::template_examples::examples();
        let (json, active, updated) = body(1);
        let lombalgie: TemplateBody = serde_json::from_str(&json).unwrap();
        assert_eq!(lombalgie.flags, examples[0].body.flags);
        assert_eq!(lombalgie.flags.len(), 16);
        assert_eq!(lombalgie.keywords, old.keywords);
        assert_eq!(lombalgie.regions, old.regions);
        assert!(active);
        assert_eq!(updated, "2026-11-01 10:00:00");
        let cervicalgie: TemplateBody = serde_json::from_str(&body(2).0).unwrap();
        assert_eq!(cervicalgie.flags, examples[1].body.flags);
        // Les autres ne bougent pas.
        assert_eq!(body(3).0, mine);
        assert_eq!(body(4).0, "illisible");
        // La consultation garde sa copie de 8 drapeaux.
        let kept: String = conn
            .query_row(
                "SELECT applied_template FROM consultations WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(AppliedTemplate::from_json(&kept).unwrap().flags.len(), 8);
    }

    #[test]
    fn migration_17_registre_des_exemples() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        run_until(&mut conn, 16).unwrap();
        conn.execute_batch(
            "INSERT INTO practitioners (id, family_name, profile, created_at, is_admin, templates_seeded)
                 VALUES (1, 'Servi', '{}', '', 1, 1), (2, 'Nouveau', '{}', '', 0, 0);",
        )
        .unwrap();

        run_until(&mut conn, 17).unwrap();

        let received: Vec<(i64, String)> = conn
            .prepare("SELECT practitioner_id, code FROM example_templates_received ORDER BY 1, 2")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            received,
            [(1, "cervicalgie".to_string()), (1, "lombalgie".to_string())],
            "seul le praticien déjà servi a reçu les deux exemples"
        );
    }

    #[test]
    fn migration_17_mots_cles_des_exemples() {
        use crate::model::template::TemplateBody;
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        run_until(&mut conn, 16).unwrap();
        conn.execute_batch(
            "INSERT INTO practitioners (id, family_name, profile, created_at, is_admin)
                 VALUES (1, 'Praticien', '{}', '', 1);",
        )
        .unwrap();
        // Un « Lombalgie » retouché (un mot-clé à lui, « Lomb » déjà là en
        // majuscules, un champ inconnu de cette version), un exemple
        // renommé « (exemple) », un modèle du praticien, un contenu illisible.
        let lombalgie = r#"{"keywords":["mon mot","Lomb"],"futur":42,"flags":[]}"#;
        let insert = "INSERT INTO consultation_templates
                          (id, practitioner_id, name, active, is_example, body, updated_at)
                      VALUES (?1, 1, ?2, 1, 0, ?3, '2026-11-01 10:00:00')";
        conn.execute(insert, params![1, "Lombalgie", lombalgie])
            .unwrap();
        conn.execute(
            insert,
            params![2, "Cervicalgie (exemple)", r#"{"keywords":[]}"#],
        )
        .unwrap();
        conn.execute(insert, params![3, "Mon dos", r#"{"keywords":["dos"]}"#])
            .unwrap();
        conn.execute(insert, params![4, "Cervicalgie", "illisible"])
            .unwrap();

        run_until(&mut conn, 17).unwrap();

        let body = |id: i64| -> String {
            conn.query_row(
                "SELECT body FROM consultation_templates WHERE id = ?1",
                [id],
                |r| r.get(0),
            )
            .unwrap()
        };
        let json: serde_json::Value = serde_json::from_str(&body(1)).unwrap();
        assert_eq!(json["futur"], 42, "champ inconnu conservé");
        let lomb: TemplateBody = serde_json::from_str(&body(1)).unwrap();
        assert_eq!(
            lomb.keywords[..2],
            ["mon mot", "Lomb"],
            "rien retiré ni réordonné"
        );
        assert!(!lomb.keywords.iter().any(|k| k == "lomb"), "pas de doublon");
        assert!(lomb.keywords.iter().any(|k| k == "sciat"));
        let cerv: TemplateBody = serde_json::from_str(&body(2)).unwrap();
        assert_eq!(cerv.keywords, ["cervic", "ncb", "trapezalgie"]);
        assert_eq!(body(3), r#"{"keywords":["dos"]}"#);
        assert_eq!(body(4), "illisible");
    }
}
