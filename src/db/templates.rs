//! Requêtes sur la table `consultation_templates` (modèles de consultation).
//!
//! Le contenu d'un modèle (mots-clés, textes, drapeaux) est rangé en JSON
//! dans la colonne `body` : il est toujours lu et écrit d'un bloc, et la
//! recherche par mot-clé se fait en mémoire (`model::template::suggestions`).

use chrono::{Local, NaiveDateTime};
use rusqlite::{Connection, Row, params};

use super::{Db, Refusal, Result, refusal};
use crate::model::template::{Template, TemplateBody};
use crate::model::template_examples::examples;
use crate::model::text::fold;

const DATE_FORMAT: &str = "%Y-%m-%d %H:%M:%S";

fn now() -> String {
    Local::now().naive_local().format(DATE_FORMAT).to_string()
}

fn from_row(row: &Row) -> rusqlite::Result<Template> {
    let body: String = row.get("body")?;
    let updated_at: String = row.get("updated_at")?;
    Ok(Template {
        id: Some(row.get("id")?),
        practitioner_id: row.get("practitioner_id")?,
        name: row.get("name")?,
        active: row.get("active")?,
        is_example: row.get("is_example")?,
        // Un JSON illisible (base modifiée à la main) donne un modèle vide
        // plutôt qu'une erreur qui empêcherait d'ouvrir la page.
        body: serde_json::from_str::<TemplateBody>(&body).unwrap_or_default(),
        updated_at: NaiveDateTime::parse_from_str(&updated_at, DATE_FORMAT).unwrap_or_default(),
    })
}

/// Vérifie le nom d'un modèle et le renvoie sans espaces autour. Refusé s'il
/// est vide, ou si le praticien a déjà un autre modèle de ce nom (aux
/// majuscules et accents près : « Lombalgie » et « lombalgie » se
/// confondraient dans la liste).
fn checked_name(conn: &Connection, t: &Template) -> Result<String> {
    let name = t.name.trim();
    if name.is_empty() {
        return Err(Refusal::TemplateNameEmpty.into());
    }
    let folded = fold(name);
    let mut stmt =
        conn.prepare("SELECT id, name FROM consultation_templates WHERE practitioner_id = ?1")?;
    let others = stmt.query_map([t.practitioner_id], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
    })?;
    for other in others {
        let (id, other_name) = other?;
        if Some(id) != t.id && fold(&other_name) == folded {
            return Err(Refusal::TemplateNameTaken.into());
        }
    }
    Ok(name.to_string())
}

/// Le corps du modèle en JSON.
fn body_json(t: &Template) -> String {
    serde_json::to_string(&t.body).expect("TemplateBody se sérialise toujours")
}

/// Un modèle actif a été relu : il n'est plus « Exemple à relire ».
fn still_example(t: &Template) -> bool {
    t.is_example && !t.active
}

/// Insère un modèle (aussi utilisable dans une transaction).
fn insert(conn: &Connection, t: &Template) -> Result<i64> {
    let name = checked_name(conn, t)?;
    conn.execute(
        "INSERT INTO consultation_templates
             (practitioner_id, name, active, is_example, body, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            t.practitioner_id,
            name,
            t.active,
            still_example(t),
            body_json(t),
            now(),
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Un nom libre pour la copie de `name` : « Lombalgie (copie) », puis
/// « Lombalgie (copie 2) », « Lombalgie (copie 3) »…
fn copy_name(conn: &Connection, practitioner_id: i64, name: &str) -> Result<String> {
    let mut stmt =
        conn.prepare("SELECT name FROM consultation_templates WHERE practitioner_id = ?1")?;
    let taken: Vec<String> = stmt
        .query_map([practitioner_id], |r| r.get::<_, String>(0))?
        .map(|n| n.map(|n| fold(&n)))
        .collect::<Result<_>>()?;
    let candidate = |n: usize| match n {
        1 => format!("{name} (copie)"),
        n => format!("{name} (copie {n})"),
    };
    // `(1..)` : 1, 2, 3… sans fin ; `find` s'arrête au premier nom libre.
    Ok((1..)
        .map(candidate)
        .find(|c| !taken.contains(&fold(c)))
        .expect("il existe toujours un nom libre"))
}

impl Db {
    /// Les modèles d'un praticien, par ordre alphabétique.
    pub fn templates_of(&self, practitioner_id: i64) -> Result<Vec<Template>> {
        let mut stmt = self
            .conn
            .prepare("SELECT * FROM consultation_templates WHERE practitioner_id = ?1")?;
        let mut templates = stmt
            .query_map([practitioner_id], from_row)?
            .collect::<Result<Vec<_>>>()?;
        // Tri en Rust : SQLite ne sait pas ignorer les accents (« Écharpe »
        // irait après « Zona »).
        templates.sort_by_key(|t| fold(&t.name));
        Ok(templates)
    }

    pub fn insert_template(&self, t: &Template) -> Result<i64> {
        insert(&self.conn, t)
    }

    /// Un modèle par son numéro.
    pub fn template(&self, id: i64) -> Result<Template> {
        self.conn.query_row(
            "SELECT * FROM consultation_templates WHERE id = ?1",
            [id],
            from_row,
        )
    }

    /// Enregistre les modifications d'un modèle. Les consultations auxquelles
    /// il a déjà été appliqué ne bougent pas : elles ont leur propre copie.
    pub fn update_template(&self, t: &Template) -> Result<()> {
        let id = t.id.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
        let name = checked_name(&self.conn, t)?;
        self.conn.execute(
            "UPDATE consultation_templates
             SET name = ?1, active = ?2, is_example = ?3, body = ?4, updated_at = ?5
             WHERE id = ?6",
            params![name, t.active, still_example(t), body_json(t), now(), id],
        )?;
        Ok(())
    }

    pub fn delete_template(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM consultation_templates WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Fournit à un praticien les modèles d'exemple qu'il n'a jamais reçus,
    /// et renvoie le nombre de modèles créés. Chaque exemple reçu est retenu
    /// par son code (table `example_templates_received`) : un exemple
    /// supprimé ou renommé n'est jamais recréé, et un exemple ajouté dans une
    /// version suivante arrive seul. Si l'un de ses modèles porte déjà le nom
    /// d'un exemple, l'exemple est nommé « <nom> (exemple) ».
    pub fn seed_example_templates(&mut self, practitioner_id: i64) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let received: Vec<String> = tx
            .prepare("SELECT code FROM example_templates_received WHERE practitioner_id = ?1")?
            .query_map([practitioner_id], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let mut count = 0;
        for example in examples() {
            if received.iter().any(|c| c == example.code) {
                continue;
            }
            let mut t = example.template(practitioner_id);
            match insert(&tx, &t) {
                Ok(_) => {}
                Err(e) if refusal(&e) == Some(Refusal::TemplateNameTaken) => {
                    t.name = format!("{} (exemple)", example.name);
                    insert(&tx, &t)?;
                }
                Err(e) => return Err(e),
            }
            tx.execute(
                "INSERT INTO example_templates_received (practitioner_id, code) VALUES (?1, ?2)",
                params![practitioner_id, example.code],
            )?;
            count += 1;
        }
        tx.commit()?;
        Ok(count)
    }

    /// Copie un modèle, en brouillon, sous le nom « <nom> (copie) ».
    pub fn duplicate_template(&self, id: i64) -> Result<i64> {
        let mut copy = self.template(id)?;
        copy.name = copy_name(&self.conn, copy.practitioner_id, &copy.name)?;
        copy.id = None;
        copy.active = false;
        insert(&self.conn, &copy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::refusal;
    use crate::model::template::{Level, RedFlag};

    /// Une base avec deux praticiens (1 et 2).
    pub(super) fn base() -> Db {
        let db = Db::open_in_memory().unwrap();
        db.conn
            .execute_batch(
                "INSERT INTO practitioners (id, family_name, profile, created_at)
                     VALUES (1, 'Dupont', '{}', ''), (2, 'Durand', '{}', '');",
            )
            .unwrap();
        db
    }

    pub(super) fn lombalgie(practitioner_id: i64) -> Template {
        let mut t = Template::new(practitioner_id, "Lombalgie");
        t.active = true;
        t.body.add_keyword("lumbago").unwrap();
        t.body
            .flags
            .push(RedFlag::new("Queue de cheval", Level::Urgent));
        t
    }

    #[test]
    fn insertion_et_lecture() {
        let db = base();
        let mut t = lombalgie(1);
        t.name = "  Lombalgie ".into();
        let id = db.insert_template(&t).unwrap();
        db.insert_template(&Template::new(1, "Écharpe")).unwrap();
        db.insert_template(&Template::new(1, "Cervicalgie"))
            .unwrap();

        let all = db.templates_of(1).unwrap();
        let names: Vec<&str> = all.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["Cervicalgie", "Écharpe", "Lombalgie"]);
        let stored = &all[2];
        assert_eq!(stored.id, Some(id));
        assert_eq!(stored.name, "Lombalgie", "espaces retirés");
        assert!(stored.active);
        assert_eq!(stored.body, lombalgie(1).body);
    }

    #[test]
    fn chaque_praticien_ses_modeles() {
        let db = base();
        db.insert_template(&lombalgie(1)).unwrap();
        // Le même nom est permis chez un autre praticien.
        db.insert_template(&lombalgie(2)).unwrap();
        db.insert_template(&Template::new(2, "Dorsalgie")).unwrap();
        assert_eq!(db.templates_of(1).unwrap().len(), 1);
        assert_eq!(db.templates_of(2).unwrap().len(), 2);
    }

    #[test]
    fn modifier_un_modele() {
        let db = base();
        let id = db.insert_template(&lombalgie(1)).unwrap();
        let other = db.insert_template(&Template::new(1, "Dorsalgie")).unwrap();
        let mut t = db.template(id).unwrap();
        t.name = "Lombalgie commune".into();
        t.body.add_keyword("tour de rein").unwrap();
        db.update_template(&t).unwrap();
        let stored = db.template(id).unwrap();
        assert_eq!(stored.name, "Lombalgie commune");
        assert_eq!(stored.body.keywords, ["lumbago", "tour de rein"]);

        // Garder son propre nom est permis ; prendre celui d'un autre, non.
        db.update_template(&stored).unwrap();
        let mut dorsalgie = db.template(other).unwrap();
        dorsalgie.name = "lombalgie COMMUNE".into();
        let err = db.update_template(&dorsalgie).unwrap_err();
        assert_eq!(refusal(&err), Some(Refusal::TemplateNameTaken));
        dorsalgie.name = String::new();
        let err = db.update_template(&dorsalgie).unwrap_err();
        assert_eq!(refusal(&err), Some(Refusal::TemplateNameEmpty));
    }

    #[test]
    fn activer_un_exemple_retire_la_mention() {
        let db = base();
        let mut t = Template::new(1, "Cervicalgie");
        t.is_example = true;
        let id = db.insert_template(&t).unwrap();
        assert!(db.template(id).unwrap().is_example);
        let mut t = db.template(id).unwrap();
        t.active = true;
        db.update_template(&t).unwrap();
        let t = db.template(id).unwrap();
        assert!(t.active && !t.is_example);
        // Repasser en brouillon ne la fait pas revenir.
        let mut t = t;
        t.active = false;
        db.update_template(&t).unwrap();
        assert!(!db.template(id).unwrap().is_example);
    }

    #[test]
    fn dupliquer_en_brouillon() {
        let db = base();
        let id = db.insert_template(&lombalgie(1)).unwrap();
        let first = db.duplicate_template(id).unwrap();
        let second = db.duplicate_template(id).unwrap();
        let (a, b) = (db.template(first).unwrap(), db.template(second).unwrap());
        assert_eq!(a.name, "Lombalgie (copie)");
        assert_eq!(b.name, "Lombalgie (copie 2)");
        assert!(!a.active, "une copie est un brouillon");
        assert_eq!(a.body, lombalgie(1).body);
    }

    #[test]
    fn supprimer_ne_touche_pas_les_consultations() {
        use crate::model::Patient;
        use crate::model::consultation::{Consultation, TextField};
        use crate::model::template::apply;
        use chrono::NaiveDate;

        let db = base();
        let mut t = lombalgie(1);
        t.body.set_text(TextField::Anamnesis, "Début : …".into());
        let id = db.insert_template(&t).unwrap();
        let t = db.template(id).unwrap();

        let patient = db
            .insert_patient(&Patient::new(
                "Martin",
                "Léa",
                NaiveDate::from_ymd_opt(1992, 3, 12).unwrap(),
            ))
            .unwrap();
        let mut c = Consultation::new(patient);
        let (applied, _) = apply(&t, &c);
        c.set_text(TextField::Anamnesis, "Début : …".into());
        c.template = Some(applied);
        db.insert_consultation(&c).unwrap();
        let before = db.consultations_of(patient).unwrap();

        let mut changed = t.clone();
        changed.body.flags.clear();
        changed.name = "Autre".into();
        db.update_template(&changed).unwrap();
        db.delete_template(id).unwrap();

        assert!(db.templates_of(1).unwrap().is_empty());
        assert_eq!(db.consultations_of(patient).unwrap(), before);
    }

    #[test]
    fn exemples_fournis_une_seule_fois() {
        let mut db = base();
        let total = examples().len();
        assert_eq!(db.seed_example_templates(1).unwrap(), total);
        let all = db.templates_of(1).unwrap();
        let names: Vec<&str> = all.iter().map(|t| t.name.as_str()).collect();
        assert!(names.contains(&"Lombalgie") && names.contains(&"Cervicalgie"));
        assert_eq!(all.len(), total);
        assert!(all.iter().all(|t| t.is_example && !t.active));

        assert_eq!(db.seed_example_templates(1).unwrap(), 0, "déjà reçus");
        for t in &all {
            db.delete_template(t.id.unwrap()).unwrap();
        }
        assert_eq!(db.seed_example_templates(1).unwrap(), 0);
        assert!(db.templates_of(1).unwrap().is_empty(), "jamais recréés");

        // L'autre praticien reçoit les siens.
        assert_eq!(db.seed_example_templates(2).unwrap(), total);
        assert_eq!(db.templates_of(2).unwrap().len(), total);
    }

    #[test]
    fn nouveaux_exemples_pour_un_praticien_deja_servi() {
        let mut db = base();
        // Il a reçu Lombalgie et Cervicalgie avant cette version, a supprimé
        // Cervicalgie et renommé Lombalgie.
        db.conn
            .execute_batch(
                "INSERT INTO example_templates_received (practitioner_id, code)
                     VALUES (1, 'lombalgie'), (1, 'cervicalgie');",
            )
            .unwrap();
        db.insert_template(&Template::new(1, "Mon dos")).unwrap();
        let total = examples().len();
        assert_eq!(db.seed_example_templates(1).unwrap(), total - 2);
        let names: Vec<String> = db
            .templates_of(1)
            .unwrap()
            .into_iter()
            .map(|t| t.name)
            .collect();
        assert!(
            !names
                .iter()
                .any(|n| n.starts_with("Lombalgie") || n.starts_with("Cervicalgie"))
        );
        assert_eq!(names.len(), total - 2 + 1);
        assert_eq!(db.seed_example_templates(1).unwrap(), 0, "rien de plus");
    }

    #[test]
    fn exemple_au_nom_deja_pris() {
        let mut db = base();
        let mine = db.insert_template(&lombalgie(1)).unwrap();
        let before = db.template(mine).unwrap();
        assert_eq!(db.seed_example_templates(1).unwrap(), examples().len());
        let names: Vec<String> = db
            .templates_of(1)
            .unwrap()
            .into_iter()
            .map(|t| t.name)
            .collect();
        assert!(names.contains(&"Lombalgie".to_string()));
        assert!(names.contains(&"Lombalgie (exemple)".to_string()));
        assert_eq!(
            db.template(mine).unwrap(),
            before,
            "le sien n'est pas touché"
        );
    }

    #[test]
    fn nom_vide_ou_deja_pris() {
        let db = base();
        db.insert_template(&lombalgie(1)).unwrap();
        let err = db.insert_template(&Template::new(1, " ")).unwrap_err();
        assert_eq!(refusal(&err), Some(Refusal::TemplateNameEmpty));
        let err = db
            .insert_template(&Template::new(1, "LOMBALGIE"))
            .unwrap_err();
        assert_eq!(refusal(&err), Some(Refusal::TemplateNameTaken));
        assert_eq!(db.templates_of(1).unwrap().len(), 1);
    }

    // ───────────── Couverture des mots-clés (lancée par le praticien) ─────────────

    /// Le résumé de couverture des exemples sur une liste de motifs : des
    /// **nombres** seulement (aucun texte de motif), sauf avec `detail`, qui
    /// ajoute les motifs non reconnus les plus fréquents — pour le seul
    /// praticien, dans son propre terminal.
    fn coverage_report(reasons: &[String], detail: bool) -> String {
        use crate::model::template::{Match, suggestions};
        use std::collections::BTreeMap;
        let templates: Vec<Template> = examples()
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let mut t = e.template(1);
                t.id = Some(i as i64 + 1);
                t.active = true;
                t
            })
            .collect();
        let (mut filled, mut matched, mut several) = (0, 0, 0);
        let mut by_example: BTreeMap<String, usize> = BTreeMap::new();
        let mut by_keyword: BTreeMap<String, usize> = BTreeMap::new();
        let mut unmatched: BTreeMap<String, usize> = BTreeMap::new();
        for reason in reasons {
            if reason.trim().is_empty() {
                continue;
            }
            filled += 1;
            let found = suggestions(&templates, reason, None);
            match found.len() {
                0 => *unmatched.entry(fold(reason)).or_default() += 1,
                1 => matched += 1,
                _ => {
                    matched += 1;
                    several += 1;
                }
            }
            for s in found {
                *by_example.entry(s.name).or_default() += 1;
                if let Match::Keyword(k) = s.matched {
                    *by_keyword.entry(k).or_default() += 1;
                }
            }
        }
        let pct = |n: usize| {
            if filled == 0 {
                0.0
            } else {
                n as f64 * 100.0 / filled as f64
            }
        };
        let mut out = format!(
            "Motifs non vides        : {filled}\n\
             Reconnus (≥ 1 exemple)  : {matched} ({:.1} %)\n\
             Reconnus par plusieurs  : {several}\n\
             Non reconnus            : {} ({:.1} %)\n\nPar exemple\n",
            pct(matched),
            filled - matched,
            pct(filled - matched),
        );
        for e in examples() {
            let n = by_example.get(e.name).copied().unwrap_or(0);
            out.push_str(&format!("  {:<24} {n}\n", e.name));
        }
        out.push_str("\nPar mot-clé\n");
        let mut keywords: Vec<_> = by_keyword.into_iter().collect();
        keywords.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        for (k, n) in keywords {
            out.push_str(&format!("  {k:<24} {n}\n"));
        }
        if detail {
            out.push_str(
                "\nNon reconnus les plus fréquents (NE PAS COLLER DANS UNE CONVERSATION)\n",
            );
            let mut rest: Vec<_> = unmatched.into_iter().collect();
            rest.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            for (reason, n) in rest.into_iter().take(50) {
                out.push_str(&format!("  {n:>5}  {reason}\n"));
            }
        }
        out
    }

    #[test]
    fn couverture_sans_texte_de_motif() {
        let reasons: Vec<String> = [
            "Lumbago",
            "Gonalgie G",
            "Gonalgie G",
            "",
            "Quelque chose d'inconnu",
            "Dorso-lombalgie",
        ]
        .map(String::from)
        .to_vec();
        let report = coverage_report(&reasons, false);
        assert!(report.contains("Motifs non vides        : 5"));
        assert!(report.contains("Reconnus (≥ 1 exemple)  : 4 (80.0 %)"));
        assert!(report.contains("Reconnus par plusieurs  : 1"));
        assert!(report.contains("  gonalgie                 2"));
        assert!(!report.contains("inconnu"), "aucun motif dans le résumé");
        assert!(coverage_report(&reasons, true).contains("quelque chose d'inconnu"));
    }

    /// Mesure, **sur la base du praticien**, combien de motifs les exemples
    /// reconnaissent. Lancé par le praticien uniquement (contrats de la
    /// spec 012) :
    ///
    /// `OSTEO_COUVERTURE=<base> cargo test --release couverture_motifs -- --ignored --nocapture`
    ///
    /// La base est ouverte en lecture seule ; seule la colonne
    /// `consultations.reason` est lue ; seuls des nombres sont affichés, sauf
    /// avec `OSTEO_COUVERTURE_DETAIL=1`.
    #[test]
    #[ignore]
    fn couverture_motifs() {
        use rusqlite::OpenFlags;
        let path = std::env::var("OSTEO_COUVERTURE")
            .expect("Indiquez la base à mesurer : OSTEO_COUVERTURE=<chemin de la base>");
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .unwrap();
        let reasons: Vec<String> = conn
            .prepare("SELECT reason FROM consultations")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        let detail = std::env::var("OSTEO_COUVERTURE_DETAIL").is_ok_and(|v| v == "1");
        println!("\n{}", coverage_report(&reasons, detail));
    }
}
