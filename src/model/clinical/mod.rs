//! Les tests cliniques d'une consultation (spec 010).
//!
//! Le catalogue (régions, tests, hypothèses) est fixe : voir `catalogue`.
//! Ce que l'on enregistre avec la consultation, c'est seulement
//! `ClinicalExam` : régions cochées, résultats notés, a priori modifiés…
//! en JSON dans la colonne `consultations.clinical_tests`.

pub mod catalogue;
pub mod command;
pub mod keywords;
pub mod log;
pub mod reasoning;

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

/// Longueur maximale de la note libre d'un résultat (en caractères).
pub const NOTE_MAX: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Positive,
    Negative,
    /// Compté comme noté, ignoré des conclusions.
    Inconclusive,
}

impl Outcome {
    /// Le signe écrit dans l'examen et dans la grille.
    pub fn sign(self) -> &'static str {
        match self {
            Outcome::Positive => "+",
            Outcome::Negative => "−",
            Outcome::Inconclusive => "?",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    /// Sans côté (test axial, ou côté non précisé).
    #[default]
    None,
    Right,
    Left,
    Both,
}

impl Side {
    /// « D », « G », « D et G », ou rien.
    pub fn label(self) -> &'static str {
        match self {
            Side::None => "",
            Side::Right => "D",
            Side::Left => "G",
            Side::Both => "D et G",
        }
    }

    /// Droite et gauche peuvent coexister pour un même test ; « les deux »
    /// et « sans côté » excluent tout autre côté.
    fn compatible(self, other: Side) -> bool {
        matches!(
            (self, other),
            (Side::Right, Side::Left) | (Side::Left, Side::Right)
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TestResult {
    /// Code du catalogue.
    pub test: String,
    pub outcome: Outcome,
    #[serde(default)]
    pub side: Side,
    #[serde(default)]
    pub reproduces_pain: bool,
    #[serde(default)]
    pub note: String,
    /// Cotation d'un test de l'examen neurologique (code de l'échelle du
    /// catalogue : « dim », « 4 », « hypo »…). `outcome` en découle :
    /// négatif si la valeur est normale, positif sinon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grade: Option<String>,
}

impl TestResult {
    pub fn new(test: &str, outcome: Outcome, side: Side) -> Self {
        Self {
            test: test.to_string(),
            outcome,
            side,
            reproduces_pain: false,
            note: String::new(),
            grade: None,
        }
    }

    /// La valeur d'échelle d'un test coté.
    pub fn grade(&self) -> Option<&'static catalogue::Grade> {
        let kind = catalogue::test(&self.test)?.kind;
        kind.grade(self.grade.as_deref()?)
    }
}

/// Coupe une note à `NOTE_MAX` caractères, sur une seule ligne.
pub fn clean_note(note: &str) -> String {
    note.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(NOTE_MAX)
        .collect()
}

/// Les tests cliniques d'une consultation.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ClinicalExam {
    /// Régions cochées, dans l'ordre de cochage.
    #[serde(default)]
    pub regions: Vec<String>,
    /// Résultats, dans l'ordre de saisie.
    #[serde(default)]
    pub results: Vec<TestResult>,
    /// A priori modifiés, en %, de 1 à 99.
    #[serde(default)]
    pub priors: BTreeMap<String, u8>,
    /// Hypothèses ajoutées à la main (onglet Hypothèses).
    #[serde(default)]
    pub added: Vec<String>,
    /// Hypothèses retirées : elles ne reviennent pas d'elles-mêmes.
    #[serde(default)]
    pub dismissed: Vec<String>,
    /// La dernière ligne « Tests : » écrite par Osteo dans l'examen.
    #[serde(default)]
    pub written: Option<String>,
}

impl ClinicalExam {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Le JSON enregistré.
    pub fn to_json(&self) -> String {
        // Que des chaînes, des nombres et des listes : la sérialisation ne
        // peut pas échouer.
        serde_json::to_string(self).unwrap_or_default()
    }

    /// Relit le JSON ; absent ou illisible : une revue vide (on ne bloque
    /// jamais l'ouverture d'une consultation pour ça).
    pub fn from_json(json: Option<&str>) -> Self {
        json.and_then(|j| serde_json::from_str(j).ok())
            .unwrap_or_default()
    }

    pub fn has_region(&self, code: &str) -> bool {
        self.regions.iter().any(|r| r == code)
    }

    /// Coche ou décoche une région. Les résultats sont gardés : ils
    /// réapparaissent quand la région est recochée.
    pub fn toggle_region(&mut self, code: &str) {
        if let Some(i) = self.regions.iter().position(|r| r == code) {
            self.regions.remove(i);
        } else {
            self.regions.push(code.to_string());
        }
    }

    /// Coche une région si elle ne l'est pas.
    pub fn add_region(&mut self, code: &str) {
        if !self.has_region(code) {
            self.regions.push(code.to_string());
        }
    }

    /// Les résultats d'un test (un par côté noté).
    pub fn results_of<'a>(&'a self, test: &'a str) -> impl Iterator<Item = &'a TestResult> + 'a {
        self.results.iter().filter(move |r| r.test == test)
    }

    /// Note un résultat. Le même résultat au même côté une seconde fois
    /// l'efface (reclic). Renvoie `true` si quelque chose a changé.
    pub fn record(&mut self, test: &str, outcome: Outcome, side: Side) -> bool {
        self.split_both(test, side);
        if let Some(i) = self
            .results
            .iter()
            .position(|r| r.test == test && r.side == side)
        {
            if self.results[i].outcome == outcome {
                self.results.remove(i);
            } else {
                self.results[i].outcome = outcome;
            }
            return true;
        }
        self.put(TestResult::new(test, outcome, side));
        true
    }

    /// Avant de noter un côté seul : un résultat « D et G » devient deux
    /// résultats, un par côté, pour garder l'autre côté.
    fn split_both(&mut self, test: &str, side: Side) {
        if !matches!(side, Side::Right | Side::Left) {
            return;
        }
        if let Some(i) = self
            .results
            .iter()
            .position(|r| r.test == test && r.side == Side::Both)
        {
            let both = self.results.remove(i);
            // Insérés à la même place : G d'abord, D finit devant.
            for s in [Side::Left, Side::Right] {
                self.results.insert(
                    i,
                    TestResult {
                        side: s,
                        ..both.clone()
                    },
                );
            }
        }
    }

    /// La cotation d'un test coté, d'un côté.
    pub fn grade_of(&self, test: &str, side: Side) -> Option<&'static catalogue::Grade> {
        self.results
            .iter()
            .find(|r| r.test == test && r.side == side)
            .and_then(TestResult::grade)
    }

    /// Passe à la valeur suivante de l'échelle (vide → première → … →
    /// dernière → vide). Renvoie `false` pour un test non coté.
    pub fn cycle_grade(&mut self, test: &str, side: Side) -> bool {
        let Some(t) = catalogue::test(test) else {
            return false;
        };
        let scale = t.kind.scale();
        if scale.is_empty() {
            return false;
        }
        let next = match self.grade_of(test, side) {
            None => Some(&scale[0]),
            Some(g) => scale
                .iter()
                .position(|x| x.code == g.code)
                .and_then(|i| scale.get(i + 1)),
        };
        self.results.retain(|r| r.test != test || r.side != side);
        if let Some(g) = next {
            let mut r = TestResult::new(
                test,
                if g.normal {
                    Outcome::Negative
                } else {
                    Outcome::Positive
                },
                side,
            );
            r.grade = Some(g.code.to_string());
            self.results.push(r);
        }
        true
    }

    /// Note un résultat complet (fiche, saisie « / ») : remplace celui du
    /// même côté s'il existe, sans jamais l'effacer.
    pub fn put(&mut self, result: TestResult) {
        let side = result.side;
        self.split_both(&result.test, side);
        // Les côtés incompatibles du même test disparaissent.
        self.results
            .retain(|r| r.test != result.test || side.compatible(r.side));
        let result = TestResult {
            note: clean_note(&result.note),
            ..result
        };
        if let Some(r) = self
            .results
            .iter_mut()
            .find(|r| r.test == result.test && r.side == side)
        {
            *r = result;
        } else {
            self.results.push(result);
        }
    }

    /// Efface tous les résultats d'un test.
    pub fn clear(&mut self, test: &str) -> bool {
        let before = self.results.len();
        self.results.retain(|r| r.test != test);
        self.results.len() != before
    }

    /// Le résultat qui compte pour les conclusions : positif si un côté est
    /// positif, sinon négatif si un côté est négatif ; « non concluant »
    /// seul ne compte pas.
    pub fn effective(&self, test: &str) -> Option<Outcome> {
        let mut negative = false;
        for r in self.results_of(test) {
            match r.outcome {
                Outcome::Positive => return Some(Outcome::Positive),
                Outcome::Negative => negative = true,
                Outcome::Inconclusive => {}
            }
        }
        negative.then_some(Outcome::Negative)
    }

    /// Un test a au moins un résultat noté (même non concluant).
    pub fn is_noted(&self, test: &str) -> bool {
        self.results.iter().any(|r| r.test == test)
    }

    /// Nombre de tests différents notés.
    pub fn noted_count(&self) -> usize {
        let mut seen: Vec<&str> = Vec::new();
        for r in &self.results {
            if !seen.contains(&r.test.as_str()) {
                seen.push(&r.test);
            }
        }
        seen.len()
    }

    /// Change l'a priori d'une hypothèse (en %) ; refusé hors de 1 à 99.
    pub fn set_prior(&mut self, hypothesis: &str, percent: u8) -> bool {
        if !(1..=99).contains(&percent) {
            return false;
        }
        self.priors.insert(hypothesis.to_string(), percent);
        true
    }

    /// Revient à l'a priori du catalogue.
    pub fn reset_prior(&mut self, hypothesis: &str) {
        self.priors.remove(hypothesis);
    }
}

/// Pour chaque test, les résultats de la séance la plus récente, pas
/// postérieure à `before`, où il a été noté (la séance en cours est exclue
/// par l'appelant : deux séances peuvent tomber la même seconde). `consultations` : celles du patient, dans
/// n'importe quel ordre ; chaque élément donne (date, revue).
pub fn previous_results<'a, I>(
    consultations: I,
    before: chrono::NaiveDateTime,
) -> HashMap<String, Vec<TestResult>>
where
    I: IntoIterator<Item = (chrono::NaiveDateTime, &'a ClinicalExam)>,
{
    let mut sorted: Vec<_> = consultations
        .into_iter()
        .filter(|(date, _)| *date <= before)
        .collect();
    // Les plus récentes d'abord.
    sorted.sort_by_key(|a| std::cmp::Reverse(a.0));
    let mut found: HashMap<String, Vec<TestResult>> = HashMap::new();
    for (_, exam) in sorted {
        let mut here: HashMap<&str, Vec<TestResult>> = HashMap::new();
        for r in &exam.results {
            if !found.contains_key(&r.test) {
                here.entry(&r.test).or_default().push(r.clone());
            }
        }
        for (test, results) in here {
            found.insert(test.to_string(), results);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::*;

    #[test]
    fn json_aller_retour() {
        let mut exam = ClinicalExam::default();
        exam.toggle_region("lombaire");
        exam.record("slump", Outcome::Positive, Side::Right);
        exam.set_prior("radiculopathie-lombaire", 40);
        exam.written = Some("Tests : Slump + D.".into());
        let back = ClinicalExam::from_json(Some(&exam.to_json()));
        assert_eq!(back, exam);
    }

    #[test]
    fn json_absent_ou_illisible() {
        assert!(ClinicalExam::from_json(None).is_empty());
        assert!(ClinicalExam::from_json(Some("pas du json")).is_empty());
        // Un champ inconnu ou manquant ne bloque rien.
        let exam = ClinicalExam::from_json(Some(r#"{"regions":["genou"],"futur":1}"#));
        assert_eq!(exam.regions, ["genou"]);
    }

    #[test]
    fn un_code_inconnu_est_conserve() {
        let json = r#"{"results":[{"test":"test-retire","outcome":"positive"}]}"#;
        let exam = ClinicalExam::from_json(Some(json));
        assert_eq!(exam.results[0].test, "test-retire");
        assert_eq!(ClinicalExam::from_json(Some(&exam.to_json())), exam);
    }

    #[test]
    fn reclic_efface() {
        let mut exam = ClinicalExam::default();
        exam.record("slump", Outcome::Positive, Side::Right);
        assert_eq!(exam.effective("slump"), Some(Outcome::Positive));
        exam.record("slump", Outcome::Negative, Side::Right);
        assert_eq!(exam.effective("slump"), Some(Outcome::Negative));
        exam.record("slump", Outcome::Negative, Side::Right);
        assert!(!exam.is_noted("slump"));
    }

    #[test]
    fn droite_et_gauche_coexistent_les_deux_remplace() {
        let mut exam = ClinicalExam::default();
        exam.record("slump", Outcome::Positive, Side::Right);
        exam.record("slump", Outcome::Negative, Side::Left);
        assert_eq!(exam.results_of("slump").count(), 2);
        // Un côté positif suffit.
        assert_eq!(exam.effective("slump"), Some(Outcome::Positive));
        exam.record("slump", Outcome::Negative, Side::Both);
        let all: Vec<_> = exam.results_of("slump").collect();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].side, Side::Both);
        exam.record("slump", Outcome::Positive, Side::None);
        assert_eq!(exam.results_of("slump").count(), 1);
        assert_eq!(exam.noted_count(), 1);
    }

    #[test]
    fn noter_un_cote_garde_l_autre_apres_les_deux() {
        let mut exam = ClinicalExam::default();
        exam.record("slump", Outcome::Positive, Side::Both);
        exam.record("slump", Outcome::Negative, Side::Left);
        let sides: Vec<_> = exam
            .results_of("slump")
            .map(|r| (r.side, r.outcome))
            .collect();
        assert_eq!(
            sides,
            [
                (Side::Right, Outcome::Positive),
                (Side::Left, Outcome::Negative)
            ]
        );
    }

    #[test]
    fn cotation_neurologique() {
        let mut exam = ClinicalExam::default();
        assert!(!exam.cycle_grade("slump", Side::Right));
        // Force : vide → 5 → 4 → … → 0 → vide.
        exam.cycle_grade("l5-force", Side::Right);
        assert_eq!(exam.grade_of("l5-force", Side::Right).unwrap().long, "5/5");
        assert_eq!(exam.effective("l5-force"), Some(Outcome::Negative));
        exam.cycle_grade("l5-force", Side::Right);
        assert_eq!(exam.grade_of("l5-force", Side::Right).unwrap().long, "4/5");
        assert_eq!(exam.effective("l5-force"), Some(Outcome::Positive));
        for _ in 0..5 {
            exam.cycle_grade("l5-force", Side::Right);
        }
        assert!(exam.grade_of("l5-force", Side::Right).is_none());
        // Les deux côtés sont indépendants.
        exam.cycle_grade("s1-ach", Side::Left);
        exam.cycle_grade("s1-ach", Side::Left);
        assert_eq!(exam.grade_of("s1-ach", Side::Left).unwrap().long, "diminué");
        assert!(exam.grade_of("s1-ach", Side::Right).is_none());
        // Aller-retour JSON.
        assert_eq!(ClinicalExam::from_json(Some(&exam.to_json())), exam);
    }

    #[test]
    fn non_concluant_seul_ne_compte_pas() {
        let mut exam = ClinicalExam::default();
        exam.record("slump", Outcome::Inconclusive, Side::None);
        assert!(exam.is_noted("slump"));
        assert_eq!(exam.effective("slump"), None);
    }

    #[test]
    fn regions_cochees_et_resultats_gardes() {
        let mut exam = ClinicalExam::default();
        exam.toggle_region("lombaire");
        exam.record("slump", Outcome::Positive, Side::None);
        exam.toggle_region("lombaire");
        assert!(!exam.has_region("lombaire"));
        assert!(exam.is_noted("slump"));
        exam.add_region("genou");
        exam.add_region("genou");
        assert_eq!(exam.regions, ["genou"]);
    }

    #[test]
    fn a_priori_borne() {
        let mut exam = ClinicalExam::default();
        assert!(!exam.set_prior("lca", 0));
        assert!(!exam.set_prior("lca", 100));
        assert!(exam.set_prior("lca", 45));
        assert_eq!(exam.priors["lca"], 45);
        exam.reset_prior("lca");
        assert!(exam.priors.is_empty());
    }

    #[test]
    fn note_nettoyee() {
        let mut exam = ClinicalExam::default();
        let mut r = TestResult::new("slr", Outcome::Positive, Side::Right);
        r.note = format!("à 40°\n{}", "x".repeat(200));
        exam.put(r);
        let note = &exam.results[0].note;
        assert!(note.starts_with("à 40° x"));
        assert_eq!(note.chars().count(), NOTE_MAX);
    }

    #[test]
    fn la_derniere_fois() {
        let d = |day| {
            NaiveDate::from_ymd_opt(2026, 11, day)
                .unwrap()
                .and_hms_opt(10, 0, 0)
                .unwrap()
        };
        let mut old = ClinicalExam::default();
        old.record("slump", Outcome::Negative, Side::Right);
        old.record("slr", Outcome::Positive, Side::Right);
        let mut recent = ClinicalExam::default();
        recent.record("slump", Outcome::Positive, Side::Right);
        let mut later = ClinicalExam::default();
        later.record("slump", Outcome::Negative, Side::Left);
        let found = previous_results([(d(1), &old), (d(10), &recent), (d(25), &later)], d(20));
        assert_eq!(found["slump"][0].outcome, Outcome::Positive);
        assert_eq!(found["slr"][0].outcome, Outcome::Positive);
        assert_eq!(found.len(), 2);
    }
}
