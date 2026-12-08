//! Les modèles d'exemple fournis à chaque praticien (Lombalgie, Cervicalgie,
//! Épaule, Nourrisson…). Ils arrivent en brouillon, marqués « Exemple à
//! relire » : leur contenu clinique doit être relu et validé par le
//! praticien avant d'être proposé en consultation.
//!
//! Chaque exemple a un **code** stable : la base retient, par praticien, les
//! codes déjà reçus (table `example_templates_received`). Un exemple ajouté
//! dans une version suivante est donc livré une fois, sans recréer les
//! autres.

mod general;
mod membres;
mod perinatal;
mod rachis;

use super::consultation::TextField;
use super::template::{Level, RedFlag, Template, TemplateBody};

/// Un modèle d'exemple : son code, son nom et son contenu.
pub struct Example {
    /// Identifiant stable (minuscules, tirets) : ne change jamais d'une
    /// version à l'autre, même si le nom change.
    pub code: &'static str,
    pub name: &'static str,
    pub body: TemplateBody,
}

impl Example {
    /// Ajoute les questionnaires et les régions de tests cliniques (codes des
    /// catalogues, vérifiés par les tests).
    fn with(mut self, questionnaires: &[&str], regions: &[&str]) -> Self {
        for code in questionnaires {
            let added = self.body.add_questionnaire(code);
            debug_assert!(added, "questionnaire inconnu ou en double : {code}");
        }
        for code in regions {
            let added = self.body.toggle_region(code);
            debug_assert!(added, "région inconnue : {code}");
        }
        self
    }

    /// Ajoute des mots-clés (ceux déjà présents, aux accents près, sont
    /// ignorés).
    fn with_keywords(mut self, keywords: &[&str]) -> Self {
        for k in keywords {
            let _ = self.body.add_keyword(k);
        }
        self
    }

    /// Le modèle à enregistrer pour ce praticien : en brouillon, « à relire ».
    pub fn template(&self, practitioner_id: i64) -> Template {
        let mut t = Template::new(practitioner_id, self.name);
        t.is_example = true;
        t.body = self.body.clone();
        t
    }
}

/// Construit un corps de modèle à partir de listes simples.
fn body(keywords: &[&str], texts: &[(TextField, &str)], flags: &[(&str, Level)]) -> TemplateBody {
    let mut body = TemplateBody::default();
    for k in keywords {
        // Les mots-clés ci-dessous sont tous valides (testé plus bas).
        let _ = body.add_keyword(k);
    }
    for (field, text) in texts {
        body.set_text(*field, text.to_string());
    }
    body.flags = flags
        .iter()
        .map(|(label, level)| RedFlag::new(label, *level))
        .collect();
    body
}

pub fn examples() -> Vec<Example> {
    vec![
        rachis::lombalgie(),
        rachis::cervicalgie(),
        rachis::dorsalgie(),
        membres::epaule(),
        membres::hanche(),
        membres::genou(),
        membres::cheville(),
        membres::coude(),
        general::bilan(),
        general::cephalees(),
        general::atm(),
        perinatal::grossesse(),
        perinatal::post_partum(),
        perinatal::nourrisson(),
    ]
}

/// Les mots-clés ajoutés en version 0.7 aux exemples « Lombalgie » et
/// « Cervicalgie » (spec 012) : ils reconnaissent des motifs fréquents qui
/// passaient à côté (« lombo-sacralgie », « sciatalgie », « NCB »…). La
/// migration 17 les ajoute une fois aux modèles déjà installés de ce nom
/// (éventuellement suivi de « (exemple) »).
pub fn keywords_added(name: &str) -> &'static [&'static str] {
    match name.strip_suffix(" (exemple)").unwrap_or(name) {
        "Lombalgie" => &[
            "lomb",
            "sciat",
            "crural",
            "bas du dos",
            "mal de dos",
            "mal au dos",
            "sacro",
            "coccyx",
            "rachialgie",
        ],
        "Cervicalgie" => &["cervic", "ncb", "trapezalgie"],
        _ => &[],
    }
}

/// Les drapeaux rouges actuels de l'exemple de ce nom (« Lombalgie » ou
/// « Lombalgie (exemple) », de même pour « Cervicalgie »).
pub fn example_flags(name: &str) -> Option<Vec<RedFlag>> {
    let base = name.strip_suffix(" (exemple)").unwrap_or(name);
    examples()
        .into_iter()
        .find(|e| e.name == base)
        .map(|e| e.body.flags)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::template::TemplateBody;

    /// Valable pour **tous** les exemples, présents et à venir.
    #[test]
    fn catalogue_complet() {
        let all = examples();
        let mut codes = std::collections::HashSet::new();
        for example in &all {
            let name = example.name;
            assert!(
                codes.insert(example.code),
                "code en double : {}",
                example.code
            );
            assert!(
                !example.code.is_empty()
                    && example
                        .code
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c == '-'),
                "code mal formé : {}",
                example.code
            );
            let t = example.template(1);
            assert_eq!(t.validate(), Ok(()), "{name}");
            assert!(t.is_example && !t.active, "{name} : brouillon à relire");
            for field in [
                TextField::Anamnesis,
                TextField::Examination,
                TextField::Conclusion,
            ] {
                assert!(
                    !t.body.text(field).trim().is_empty(),
                    "{name} : {field:?} vide"
                );
            }
            assert!(!t.body.flags.is_empty(), "{name} : aucun drapeau");
            let levels: Vec<Level> = t.body.flags.iter().map(|f| f.level).collect();
            assert!(
                levels.is_sorted_by_key(|l| *l == Level::Medical),
                "{name} : l'urgence d'abord"
            );
            assert!(!t.body.keywords.is_empty(), "{name} : aucun mot-clé");
            let mut check = TemplateBody::default();
            for k in &t.body.keywords {
                assert_eq!(
                    check.add_keyword(k),
                    Ok(true),
                    "{name} : mot-clé refusé {k}"
                );
            }
            for code in &t.body.questionnaires {
                assert!(
                    crate::model::questionnaire::by_code(code).is_some(),
                    "{name} : {code}"
                );
            }
            for code in &t.body.regions {
                assert!(
                    crate::model::clinical::catalogue::region(code).is_some(),
                    "{name} : {code}"
                );
            }
        }
    }

    #[test]
    fn exemples_valides() {
        let all = examples();
        assert_eq!(all.len(), 14);
        for example in &all[..2] {
            let t = example.template(1);
            assert_eq!(t.validate(), Ok(()), "{}", example.name);
            assert!(t.is_example && !t.active, "brouillon à relire");
            assert!(!t.body.text(TextField::Anamnesis).is_empty());
            assert!(!t.body.flags.is_empty());
            // Aucun mot-clé n'a été refusé en route.
            let mut check = TemplateBody::default();
            for k in &t.body.keywords {
                assert_eq!(check.add_keyword(k), Ok(true), "{k}");
            }
        }
        let lombalgie = &all[0].body;
        assert_eq!(lombalgie.keywords.len(), 15);
        // Les listes validées par le praticien (spec 011) : 16 drapeaux
        // chacune, l'urgence d'abord.
        let count = |flags: &[RedFlag], level| flags.iter().filter(|f| f.level == level).count();
        assert_eq!(lombalgie.flags.len(), 16);
        assert_eq!(count(&lombalgie.flags, Level::Urgent), 4);
        assert_eq!(all[1].body.flags.len(), 16);
        assert_eq!(count(&all[1].body.flags, Level::Urgent), 8);
        for example in &all {
            let levels: Vec<Level> = example.body.flags.iter().map(|f| f.level).collect();
            assert!(
                levels.is_sorted_by_key(|l| *l == Level::Medical),
                "{}",
                example.name
            );
        }
        assert_eq!(
            example_flags("Lombalgie (exemple)"),
            Some(lombalgie.flags.clone())
        );
        assert_eq!(example_flags("Mon dos"), None);
        assert_eq!(lombalgie.questionnaires, ["startback", "eifel"]);
        assert_eq!(all[1].body.questionnaires, ["ndi"]);
        assert_eq!(lombalgie.regions, ["lombaire", "sacro-iliaque", "neuro-mi"]);
        assert_eq!(all[1].body.regions, ["cervical", "neuro-ms"]);
    }

    /// Tous les exemples, activés et numérotés, comme chez un praticien qui
    /// les aurait tous relus.
    fn activated() -> Vec<Template> {
        examples()
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let mut t = e.template(1);
                t.id = Some(i as i64 + 1);
                t.active = true;
                t
            })
            .collect()
    }

    /// Les modèles proposés pour un motif (adulte : âge inconnu).
    fn proposed(templates: &[Template], reason: &str) -> Vec<String> {
        suggestions(templates, reason, None)
            .into_iter()
            .map(|s| s.name)
            .collect()
    }

    use crate::model::template::suggestions;

    #[test]
    fn listes_de_l_annexe() {
        // (nom, drapeaux, dont urgences) : annexe de la spec 012.
        let expected = [
            ("Lombalgie", 16, 4),
            ("Cervicalgie", 16, 8),
            ("Dorsalgie / costalgie", 18, 6),
            ("Épaule", 14, 6),
            ("Hanche / fesse", 16, 8),
            ("Genou", 12, 5),
            ("Cheville / pied", 13, 6),
            ("Coude / poignet / main", 13, 7),
            ("Bilan / check-up", 15, 4),
            ("Céphalées", 17, 10),
            ("ATM / mâchoire", 12, 5),
            ("Femme enceinte", 15, 9),
            ("Post-partum", 17, 8),
            ("Nourrisson", 17, 8),
        ];
        let all = examples();
        assert_eq!(all.len(), expected.len());
        for (example, (name, flags, urgent)) in all.iter().zip(expected) {
            assert_eq!(example.name, name);
            assert_eq!(example.body.flags.len(), flags, "{name}");
            let n = example
                .body
                .flags
                .iter()
                .filter(|f| f.level == Level::Urgent)
                .count();
            assert_eq!(n, urgent, "{name}");
        }
        let by_name = |n: &str| all.iter().find(|e| e.name == n).unwrap();
        assert_eq!(by_name("Épaule").body.questionnaires, ["quickdash"]);
        assert_eq!(by_name("Céphalées").body.questionnaires, ["hit6"]);
        assert_eq!(by_name("Céphalées").body.regions, ["cervical", "centraux"]);
        assert_eq!(by_name("Nourrisson").body.max_age_months, Some(24));
        let with_age: Vec<&str> = all
            .iter()
            .filter(|e| e.body.max_age_months.is_some())
            .map(|e| e.name)
            .collect();
        assert_eq!(with_age, ["Nourrisson"], "seul exemple proposé par l'âge");
    }

    /// Motifs **inventés**, typiques de chaque catégorie.
    #[test]
    fn motifs_types_reconnus() {
        let templates = activated();
        let cases: &[(&str, &[&str])] = &[
            ("Lumbago depuis hier", &["Lombalgie"]),
            ("Lombo-sacralgie gauche", &["Lombalgie"]),
            ("Sciatalgie D", &["Lombalgie"]),
            ("Cruralgie", &["Lombalgie"]),
            ("Douleur du coccyx", &["Lombalgie"]),
            ("Dorso-lombalgie", &["Dorsalgie / costalgie", "Lombalgie"]),
            (
                "Rachialgie globale",
                &["Dorsalgie / costalgie", "Lombalgie"],
            ),
            ("Cervicales bloquées", &["Cervicalgie"]),
            ("NCB droite", &["Cervicalgie"]),
            ("Trapézalgie G", &["Cervicalgie"]),
            ("Torticolis au réveil", &["Cervicalgie"]),
            ("Douleur interscapulaire", &["Dorsalgie / costalgie"]),
            ("Costalgie gauche", &["Dorsalgie / costalgie"]),
            ("Épaule droite", &["Épaule"]),
            ("Capsulite rétractile", &["Épaule"]),
            ("Coxalgie D", &["Hanche / fesse"]),
            ("Fessalgie droite", &["Hanche / fesse"]),
            ("Pubalgie", &["Hanche / fesse"]),
            ("Gonalgie G", &["Genou"]),
            ("Entorse du genou", &["Genou"]),
            ("Entorse cheville D", &["Cheville / pied"]),
            ("Talalgie", &["Cheville / pied"]),
            ("Douleur au talon", &["Cheville / pied"]),
            ("Aponévrosite plantaire", &["Cheville / pied"]),
            ("Épicondylite", &["Coude / poignet / main"]),
            ("Canal carpien", &["Coude / poignet / main"]),
            ("Check-up", &["Bilan / check-up"]),
            ("Petit bilan", &["Bilan / check-up"]),
            ("Séance d'entretien", &["Bilan / check-up"]),
            ("Migraines", &["Céphalées"]),
            ("Céphalées frontales", &["Céphalées"]),
            ("Maux de tête", &["Céphalées"]),
            ("ATM gauche", &["ATM / mâchoire"]),
            ("Bruxisme", &["ATM / mâchoire"]),
            ("Suivi grossesse 32 SA", &["Femme enceinte"]),
            ("Enceinte, mal au bassin", &["Femme enceinte"]),
            ("Lombalgie grossesse", &["Femme enceinte", "Lombalgie"]),
            ("Check-up post partum", &["Bilan / check-up", "Post-partum"]),
            ("Douleur depuis l'accouchement", &["Post-partum"]),
            ("Plagiocéphalie droite", &["Nourrisson"]),
            ("Bébé qui tète mal", &["Nourrisson"]),
            ("Bébé en siège", &["Femme enceinte", "Nourrisson"]),
        ];
        for (reason, expected) in cases {
            assert_eq!(proposed(&templates, reason), *expected, "{reason}");
        }
    }

    /// Motifs **inventés** de la vie courante : aucun exemple ne doit
    /// s'y accrocher par hasard (« aine » dans « semaine »…).
    #[test]
    fn aucun_faux_positif() {
        let templates = activated();
        for reason in [
            "Semaine difficile",
            "Revient demain",
            "Maintenant ça va mieux",
            "Coté gauche raide",
            "Côte de bœuf",
            "Dossier à compléter",
            "Colique néphrétique",
            "Reflux gastrique",
            "Suivi",
            "Première visite",
            "Contrôle",
            "Douleur en enfilant son pantalon",
            "Pleurs",
            "Allaitement difficile",
            "Fatigue générale",
            "Humain avant tout",
        ] {
            assert!(proposed(&templates, reason).is_empty(), "{reason}");
        }
    }

    #[test]
    fn nourrisson_par_l_age_seulement_s_il_est_jeune() {
        let templates = activated();
        let names = |age| -> Vec<String> {
            suggestions(&templates, "Tourne la tête d'un seul côté", age)
                .into_iter()
                .map(|s| s.name)
                .collect()
        };
        assert_eq!(names(Some(1)), ["Nourrisson"]);
        assert_eq!(names(Some(23)), ["Nourrisson"]);
        assert!(names(Some(24)).is_empty());
        assert!(names(None).is_empty());
    }

    #[test]
    fn mots_cles_ajoutes_aux_anciens_exemples() {
        assert_eq!(
            keywords_added("Lombalgie (exemple)"),
            keywords_added("Lombalgie")
        );
        assert!(keywords_added("Mon dos").is_empty());
        let all = examples();
        for name in ["Lombalgie", "Cervicalgie"] {
            let body = &all.iter().find(|e| e.name == name).unwrap().body;
            for k in keywords_added(name) {
                let folded = crate::model::text::fold(k);
                assert!(
                    body.keywords
                        .iter()
                        .any(|w| crate::model::text::fold(w) == folded),
                    "{name} : {k}"
                );
            }
        }
    }
}
