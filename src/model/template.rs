//! Les modèles de consultation.
//!
//! Un modèle appartient à un praticien. Il contient :
//! - des **mots-clés** : quand le motif d'une consultation en contient un,
//!   Osteo propose le modèle (sans majuscules ni accents : voir `text::fold`) ;
//! - un **texte par champ** de la consultation (une trame à compléter) ;
//! - des **drapeaux rouges** : les signes à écarter avant de traiter, chacun
//!   d'un niveau (urgence ou avis médical).
//!
//! Appliquer un modèle à une consultation remplit ses champs **vides** et y
//! laisse une trace (`AppliedTemplate`) : copie des drapeaux, texte inséré et
//! réponses. Cette trace suffit à elle-même : le modèle peut ensuite changer
//! ou être supprimé sans que la consultation bouge.
//!
//! Tout ce fichier est fait de fonctions « pures » (sans base ni interface) :
//! les règles de la fonctionnalité s'y testent directement.

use std::collections::BTreeMap;

use chrono::{Local, NaiveDate, NaiveDateTime, Timelike};
use serde::{Deserialize, Serialize};

use super::consultation::{Consultation, TextField};
use super::flags::{self, FlagReview};
use super::questionnaire;
use super::text::fold;

/// Longueur minimale d'un mot-clé (une fois replié) et d'un motif pour
/// déclencher une suggestion : en dessous, on trouverait des correspondances
/// partout (« do » dans « dos », « doigt », « douleur »…).
pub const MIN_KEYWORD_LEN: usize = 3;

/// Début de la ligne que « Consigner dans l'anamnèse » écrit (et remplace).
pub const LOG_PREFIX: &str = "Drapeaux rouges recherchés (";

// ───────────────────────────── Drapeaux rouges ─────────────────────────────

/// Le niveau d'un drapeau rouge, du plus grave au moins grave.
///
/// `#[serde(rename_all = "lowercase")]` : enregistré en JSON sous la forme
/// `"urgent"` / `"medical"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// Ne pas traiter : urgences.
    Urgent,
    /// Ne pas traiter avant un avis médical.
    Medical,
}

impl Level {
    pub const ALL: [Level; 2] = [Level::Urgent, Level::Medical];

    pub fn label(self) -> &'static str {
        match self {
            Level::Urgent => "Urgence",
            Level::Medical => "Avis médical",
        }
    }

    /// Ce qu'implique un « Oui » à un signe de ce niveau.
    pub fn hint(self) -> &'static str {
        match self {
            Level::Urgent => "Si oui : urgences, pas de traitement",
            Level::Medical => "Si oui : réorienter avant de traiter",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedFlag {
    pub label: String,
    pub level: Level,
}

impl RedFlag {
    pub fn new(label: &str, level: Level) -> Self {
        Self {
            label: label.to_string(),
            level,
        }
    }
}

/// La réponse du praticien pour un drapeau rouge.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Answer {
    /// Pas encore vérifié.
    #[default]
    Unknown,
    /// Signe absent.
    No,
    /// Signe présent.
    Yes,
}

// ───────────────────────────── Le modèle ─────────────────────────────

/// Le contenu d'un modèle, enregistré en JSON dans la base.
///
/// `#[serde(default)]` : un champ absent du JSON prend sa valeur par défaut
/// (liste vide…). Utile si l'on ajoute un jour un champ.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TemplateBody {
    /// Les mots-clés tels que le praticien les a écrits (non repliés).
    pub keywords: Vec<String>,
    /// Le texte à insérer, par code de champ (`TextField::code`). Une
    /// `BTreeMap` (table triée) plutôt qu'une `HashMap` : le JSON produit est
    /// toujours dans le même ordre. Un code inconnu est simplement ignoré.
    pub texts: BTreeMap<String, String>,
    /// Les drapeaux rouges, dans l'ordre d'affichage.
    pub flags: Vec<RedFlag>,
    /// Les questionnaires à proposer (codes du catalogue), dans l'ordre
    /// choisi par le praticien. Absent des modèles plus anciens : liste vide.
    pub questionnaires: Vec<String>,
    /// Les régions de tests cliniques cochées d'office (codes du catalogue
    /// des tests). Absent des modèles plus anciens : liste vide.
    pub regions: Vec<String>,
    /// Âge (en mois) en dessous duquel le modèle est proposé d'office, même
    /// sans mot-clé dans le motif (ex. 24 pour « Nourrisson »). `None` :
    /// jamais. Absent des modèles plus anciens.
    pub max_age_months: Option<u32>,
}

/// Plus grand âge de proposition accepté : 18 ans.
pub const MAX_AGE_MONTHS: u32 = 216;

/// Un âge en mois écrit simplement : « 6 mois », « 1 an », « 18 mois »,
/// « 2 ans ».
pub fn age_label(months: u32) -> String {
    match (months % 12, months / 12) {
        (0, 1) => "1 an".to_string(),
        (0, years) if years > 0 => format!("{years} ans"),
        _ => format!("{months} mois"),
    }
}

/// Pourquoi un mot-clé est refusé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeywordError {
    TooShort,
}

impl KeywordError {
    pub fn message(self) -> &'static str {
        match self {
            KeywordError::TooShort => "Un mot-clé doit faire au moins 3 lettres.",
        }
    }
}

impl TemplateBody {
    /// Le texte prévu pour ce champ ("" s'il n'y en a pas).
    pub fn text(&self, field: TextField) -> &str {
        self.texts.get(field.code()).map_or("", String::as_str)
    }

    /// Fixe le texte d'un champ ; un texte vide retire le champ du modèle.
    pub fn set_text(&mut self, field: TextField, value: String) {
        if value.trim().is_empty() {
            self.texts.remove(field.code());
        } else {
            self.texts.insert(field.code().to_string(), value);
        }
    }

    /// Ajoute un mot-clé. `Ok(true)` : ajouté ; `Ok(false)` : il y était déjà
    /// (aux accents et majuscules près), rien n'a changé.
    pub fn add_keyword(&mut self, keyword: &str) -> Result<bool, KeywordError> {
        let keyword = keyword.trim();
        let folded = fold(keyword);
        if folded.chars().count() < MIN_KEYWORD_LEN {
            return Err(KeywordError::TooShort);
        }
        if self.keywords.iter().any(|k| fold(k) == folded) {
            return Ok(false);
        }
        self.keywords.push(keyword.to_string());
        Ok(true)
    }

    /// Ajoute un questionnaire à proposer. Faux si le code est inconnu ou
    /// déjà présent (rien n'a changé).
    pub fn add_questionnaire(&mut self, code: &str) -> bool {
        if questionnaire::by_code(code).is_none() || self.questionnaires.iter().any(|c| c == code) {
            return false;
        }
        self.questionnaires.push(code.to_string());
        true
    }

    /// Coche ou décoche une région de tests cliniques ; un code inconnu
    /// est refusé.
    pub fn toggle_region(&mut self, code: &str) -> bool {
        if crate::model::clinical::catalogue::region(code).is_none() {
            return false;
        }
        if let Some(i) = self.regions.iter().position(|r| r == code) {
            self.regions.remove(i);
        } else {
            self.regions.push(code.to_string());
        }
        true
    }

    pub fn remove_questionnaire(&mut self, code: &str) {
        self.questionnaires.retain(|c| c != code);
    }
}

/// Pourquoi un modèle ne peut pas être enregistré (hors nom déjà pris, que
/// seule la base peut vérifier).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplateError {
    NameEmpty,
    /// Le drapeau n° `.0` (à partir de 0) n'a pas de libellé.
    FlagLabelEmpty(usize),
    /// L'âge de proposition n'est pas entre 1 et `MAX_AGE_MONTHS` mois.
    AgeInvalid,
}

impl TemplateError {
    pub fn message(self) -> String {
        match self {
            TemplateError::NameEmpty => "Donnez un nom au modèle.".to_string(),
            TemplateError::FlagLabelEmpty(i) => {
                format!("Le drapeau rouge n° {} n'a pas de libellé.", i + 1)
            }
            TemplateError::AgeInvalid => {
                format!("Indiquez un nombre de mois entre 1 et {MAX_AGE_MONTHS}, ou laissez vide.")
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub id: Option<i64>,
    pub practitioner_id: i64,
    pub name: String,
    /// Proposé pendant les consultations (sinon : brouillon).
    pub active: bool,
    /// Modèle d'exemple fourni par Osteo, pas encore relu (« Exemple à relire »).
    pub is_example: bool,
    pub body: TemplateBody,
    pub updated_at: NaiveDateTime,
}

impl Template {
    /// Un nouveau modèle, vide et en brouillon.
    pub fn new(practitioner_id: i64, name: &str) -> Self {
        Self {
            id: None,
            practitioner_id,
            name: name.to_string(),
            active: false,
            is_example: false,
            body: TemplateBody::default(),
            updated_at: Local::now()
                .naive_local()
                .with_nanosecond(0)
                .unwrap_or_default(),
        }
    }

    pub fn validate(&self) -> Result<(), TemplateError> {
        if self.name.trim().is_empty() {
            return Err(TemplateError::NameEmpty);
        }
        if let Some(i) = self
            .body
            .flags
            .iter()
            .position(|f| f.label.trim().is_empty())
        {
            return Err(TemplateError::FlagLabelEmpty(i));
        }
        if self
            .body
            .max_age_months
            .is_some_and(|m| m == 0 || m > MAX_AGE_MONTHS)
        {
            return Err(TemplateError::AgeInvalid);
        }
        Ok(())
    }
}

// ───────────────────────── Le modèle appliqué ─────────────────────────

/// La trace d'un modèle appliqué à une consultation (JSON, colonne
/// `consultations.applied_template`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppliedTemplate {
    /// Le modèle d'origine, à titre d'information (il peut ne plus exister).
    pub template_id: Option<i64>,
    pub name: String,
    /// Copie des drapeaux au moment de l'application.
    pub flags: Vec<RedFlag>,
    /// Le texte réellement inséré, par code de champ.
    pub inserted: BTreeMap<String, String>,
    /// Une réponse par drapeau, dans le même ordre.
    pub answers: Vec<Answer>,
    /// Copie des questionnaires à proposer au moment de l'application.
    pub questionnaires: Vec<String>,
}

impl AppliedTemplate {
    /// Lit le JSON enregistré ; `None` s'il est illisible. Les réponses sont
    /// recalées sur le nombre de drapeaux (une base modifiée à la main ne
    /// doit pas faire planter l'affichage).
    pub fn from_json(json: &str) -> Option<Self> {
        let mut applied: Self = serde_json::from_str(json).ok()?;
        applied.answers.resize(applied.flags.len(), Answer::Unknown);
        Some(applied)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("AppliedTemplate se sérialise toujours")
    }

    /// Le texte inséré dans ce champ, s'il y en a un.
    pub fn inserted(&self, field: TextField) -> Option<&str> {
        self.inserted.get(field.code()).map(String::as_str)
    }
}

// ───────────────────── Suggestion, application, retrait ─────────────────────

/// Pourquoi un modèle est proposé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Match {
    /// Un mot-clé figure dans le motif (tel que le praticien l'a écrit).
    Keyword(String),
    /// Le patient est plus jeune que l'âge de proposition du modèle (en mois).
    Age(u32),
}

impl Match {
    /// Le texte affiché entre parenthèses après le nom du modèle.
    pub fn describe(&self) -> String {
        match self {
            Match::Keyword(k) => format!("mot reconnu : « {k} »"),
            Match::Age(months) => format!("patient de moins de {}", age_label(*months)),
        }
    }
}

/// Un modèle proposé pour la consultation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    pub template_id: i64,
    pub name: String,
    pub matched: Match,
}

/// Les modèles **actifs** à proposer, triés par nom : ceux dont un mot-clé
/// figure dans le motif (sans tenir compte des majuscules ni des accents),
/// et ceux dont l'âge de proposition dépasse l'âge du patient
/// (`age_months`, à la date de la consultation ; `None` si inconnu). Le
/// mot-clé l'emporte quand les deux s'appliquent : c'est le plus parlant,
/// et pour chaque modèle on retient le mot-clé reconnu le plus long.
pub fn suggestions(
    templates: &[Template],
    reason: &str,
    age_months: Option<u32>,
) -> Vec<Suggestion> {
    let reason = fold(reason);
    let reason_usable = reason.chars().count() >= MIN_KEYWORD_LEN;
    let mut found: Vec<Suggestion> = templates
        .iter()
        .filter(|t| t.active)
        .filter_map(|t| {
            let keyword = reason_usable
                .then(|| {
                    t.body
                        .keywords
                        .iter()
                        .map(|k| (k, fold(k)))
                        .filter(|(_, folded)| {
                            folded.chars().count() >= MIN_KEYWORD_LEN
                                && reason.contains(folded.as_str())
                        })
                        .max_by_key(|(_, folded)| folded.chars().count())
                        .map(|(k, _)| k.clone())
                })
                .flatten();
            let matched = match keyword {
                Some(k) => Match::Keyword(k),
                None => {
                    let max = t.body.max_age_months?;
                    if age_months? >= max {
                        return None;
                    }
                    Match::Age(max)
                }
            };
            Some(Suggestion {
                // `?` : un modèle jamais enregistré (sans numéro) est ignoré.
                template_id: t.id?,
                name: t.name.clone(),
                matched,
            })
        })
        .collect();
    found.sort_by_key(|s| fold(&s.name));
    found
}

/// Applique un modèle à une consultation : renvoie la trace à lui attacher et
/// les champs à remplir. Seuls les champs **vides** (ou faits d'espaces) pour
/// lesquels le modèle prévoit un texte sont remplis : aucune saisie n'est
/// jamais écrasée. La liste peut être vide (tout était déjà rempli).
pub fn apply(
    template: &Template,
    consultation: &Consultation,
) -> (AppliedTemplate, Vec<TextField>) {
    let mut inserted = BTreeMap::new();
    let mut filled = Vec::new();
    for field in TextField::ALL {
        let text = template.body.text(field);
        if !text.trim().is_empty() && consultation.text(field).trim().is_empty() {
            inserted.insert(field.code().to_string(), text.to_string());
            filled.push(field);
        }
    }
    let applied = AppliedTemplate {
        template_id: template.id,
        name: template.name.clone(),
        flags: template.body.flags.clone(),
        inserted,
        answers: vec![Answer::Unknown; template.body.flags.len()],
        questionnaires: template.body.questionnaires.clone(),
    };
    (applied, filled)
}

/// Les champs à vider pour retirer le modèle : ceux dont le texte est
/// encore **exactement** celui qui a été inséré. Un champ que le praticien a
/// complété ou modifié est gardé tel quel.
pub fn remove(applied: &AppliedTemplate, consultation: &Consultation) -> Vec<TextField> {
    TextField::ALL
        .into_iter()
        .filter(|&field| applied.inserted(field) == Some(consultation.text(field)))
        .collect()
}

// ───────────────────── Drapeaux rouges : la décision ─────────────────────

/// La conduite à tenir d'après les réponses aux drapeaux rouges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Au moins un signe d'urgence : ne pas traiter.
    Urgent,
    /// Au moins un signe justifiant un avis médical (et aucun d'urgence).
    Medical,
    /// Tous les signes sont absents.
    Clear,
    /// Encore `n` signes sans réponse (et aucun présent).
    Pending(usize),
}

impl Verdict {
    pub fn title(self) -> String {
        match self {
            Verdict::Urgent => "Orientation en urgence".into(),
            Verdict::Medical => "Avis médical avant de traiter".into(),
            Verdict::Clear => "Aucun drapeau rouge".into(),
            Verdict::Pending(1) => "1 point à vérifier".into(),
            Verdict::Pending(n) => format!("{n} points à vérifier"),
        }
    }

    pub fn advice(self) -> &'static str {
        match self {
            Verdict::Urgent => {
                "Ne pas traiter. Appeler le 15 ou adresser aux urgences, et le noter au dossier."
            }
            Verdict::Medical => {
                "Adresser au médecin traitant avec un courrier. Pas de technique sur la zone en attendant."
            }
            Verdict::Clear => "Prise en charge ostéopathique possible.",
            Verdict::Pending(_) => "La conduite à tenir s'affiche quand tout est renseigné.",
        }
    }
}

/// La réponse au drapeau n° `i` (une liste trop courte compte « sans réponse »).
fn answer_at(answers: &[Answer], i: usize) -> Answer {
    answers.get(i).copied().unwrap_or_default()
}

/// Applique la règle, par ordre de priorité : un « Oui » d'urgence l'emporte
/// sur tout ; puis un « Oui » d'avis médical ; puis, si tout est à « Non »,
/// la prise en charge est possible ; sinon il reste des points à vérifier.
pub fn verdict(flags: &[RedFlag], answers: &[Answer]) -> Verdict {
    let present = |level: Level| {
        flags
            .iter()
            .enumerate()
            .any(|(i, f)| f.level == level && answer_at(answers, i) == Answer::Yes)
    };
    if present(Level::Urgent) {
        return Verdict::Urgent;
    }
    if present(Level::Medical) {
        return Verdict::Medical;
    }
    let unanswered = (0..flags.len())
        .filter(|&i| answer_at(answers, i) != Answer::No)
        .count();
    if unanswered == 0 {
        Verdict::Clear
    } else {
        Verdict::Pending(unanswered)
    }
}

/// L'état d'une étape de l'arbre de décision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepState {
    /// Franchie : tous ses signes sont absents.
    Passed,
    /// Le parcours s'arrête ici.
    Stopped,
    /// Pas encore atteinte (ou pas atteinte du tout).
    NotReached,
}

/// Les trois étapes de l'arbre, dans l'ordre.
pub const STEPS: [&str; 3] = [
    "Signe d'urgence ?",
    "Signe justifiant un avis médical ?",
    "Prise en charge au cabinet",
];

/// L'état des trois étapes de l'arbre (voir `STEPS`).
pub fn steps(flags: &[RedFlag], answers: &[Answer]) -> [StepState; 3] {
    use StepState::{NotReached, Passed, Stopped};
    match verdict(flags, answers) {
        Verdict::Urgent => [Stopped, NotReached, NotReached],
        Verdict::Medical => [Passed, Stopped, NotReached],
        Verdict::Clear => [Passed, Passed, Passed],
        Verdict::Pending(_) => {
            // Une étape est franchie quand tous ses signes sont à « Non ».
            let cleared = |level: Level| {
                flags
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.level == level)
                    .all(|(i, _)| answer_at(answers, i) == Answer::No)
            };
            let urgent = if cleared(Level::Urgent) {
                Passed
            } else {
                NotReached
            };
            let medical = if urgent == Passed && cleared(Level::Medical) {
                Passed
            } else {
                NotReached
            };
            [urgent, medical, NotReached]
        }
    }
}

/// Le modèle appliqué, s'il a des drapeaux rouges (ils remplacent alors la
/// liste rouge générale).
pub fn with_flags(applied: Option<&AppliedTemplate>) -> Option<&AppliedTemplate> {
    applied.filter(|t| !t.flags.is_empty())
}

/// L'alerte à afficher en haut de la consultation : `Urgent` ou `Medical`
/// dès qu'un drapeau rouge est présent, `None` sinon.
///
/// Un « Oui » aux drapeaux du modèle donne son niveau. Un signe de la liste
/// générale coché (avant ou sans modèle) n'a pas de niveau : il compte comme
/// un avis médical (« ne pas traiter et réorienter »).
pub fn red_alert(applied: Option<&AppliedTemplate>, review: &FlagReview) -> Option<Verdict> {
    let from_template = with_flags(applied).map(|t| verdict(&t.flags, &t.answers));
    match from_template {
        Some(Verdict::Urgent) => Some(Verdict::Urgent),
        Some(Verdict::Medical) => Some(Verdict::Medical),
        _ if !review.red.is_empty() => Some(Verdict::Medical),
        _ => None,
    }
}

/// La ligne rouge consignée, commune au modèle et à la liste générale :
/// « Drapeaux rouges recherchés (n) le JJ/MM/AAAA : aucun. » ou
/// « … : présents — A ; B. Conduite à tenir. »
pub fn red_line(count: usize, date: NaiveDate, present: &[&str], alert: Option<Verdict>) -> String {
    let start = format!("{LOG_PREFIX}{count}) le {} :", date.format("%d/%m/%Y"));
    match alert {
        Some(verdict) if !present.is_empty() => format!(
            "{start} présents — {}. {}.",
            present.join(" ; "),
            verdict.title()
        ),
        _ => format!("{start} aucun."),
    }
}

/// La ligne à consigner pour les drapeaux du modèle, ou `None` tant que la
/// conduite à tenir n'est pas connue. Les signes de la liste générale
/// cochés s'ajoutent aux signes présents.
pub fn red_log_line(
    applied: &AppliedTemplate,
    review: &FlagReview,
    date: NaiveDate,
) -> Option<String> {
    if let Verdict::Pending(_) = verdict(&applied.flags, &applied.answers) {
        return None;
    }
    let mut present: Vec<&str> = applied
        .flags
        .iter()
        .enumerate()
        .filter(|&(i, _)| answer_at(&applied.answers, i) == Answer::Yes)
        .map(|(_, f)| f.label.trim())
        .collect();
    // `Extend` ne raccourcit pas `'static` tout seul : on le fait à la main.
    present.extend(flags::checked_red_labels(review).map(|l| -> &str { l }));
    Some(red_line(
        applied.flags.len(),
        date,
        &present,
        red_alert(Some(applied), review),
    ))
}

/// Le texte (anamnèse, examen…) avec la ligne consignée : elle remplace la
/// dernière ligne commençant par `prefix` s'il y en a une, sinon elle
/// s'ajoute à la fin, après une ligne vide. Sert aux drapeaux rouges
/// (`LOG_PREFIX`), aux drapeaux psychosociaux et aux questionnaires.
pub fn with_log(anamnesis: &str, prefix: &str, line: &str) -> String {
    let mut lines: Vec<&str> = anamnesis.lines().collect();
    if let Some(i) = lines
        .iter()
        .rposition(|l| l.trim_start().starts_with(prefix))
    {
        lines[i] = line;
        return lines.join("\n");
    }
    let text = anamnesis.trim_end();
    if text.is_empty() {
        line.to_string()
    } else {
        format!("{text}\n\n{line}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── Décision ──

    /// La règle écrite le plus simplement possible, pour comparer.
    fn reference(flags: &[RedFlag], answers: &[Answer]) -> Verdict {
        let mut urgent = false;
        let mut medical = false;
        let mut unknown = 0;
        for (flag, answer) in flags.iter().zip(answers) {
            match (flag.level, answer) {
                (Level::Urgent, Answer::Yes) => urgent = true,
                (Level::Medical, Answer::Yes) => medical = true,
                (_, Answer::Unknown) => unknown += 1,
                (_, Answer::No) => {}
            }
        }
        if urgent {
            Verdict::Urgent
        } else if medical {
            Verdict::Medical
        } else if unknown == 0 {
            Verdict::Clear
        } else {
            Verdict::Pending(unknown)
        }
    }

    /// Toutes les combinaisons de réponses (3^n) pour toutes les listes de
    /// 1 à 6 drapeaux (2^n répartitions des niveaux).
    #[test]
    fn verdict_et_arbre_exhaustifs() {
        const ANSWERS: [Answer; 3] = [Answer::Unknown, Answer::No, Answer::Yes];
        let mut cases = 0;
        for n in 1..=6u32 {
            for levels in 0..2usize.pow(n) {
                let flags: Vec<RedFlag> = (0..n as usize)
                    .map(|i| {
                        let level = if levels >> i & 1 == 1 {
                            Level::Urgent
                        } else {
                            Level::Medical
                        };
                        RedFlag::new("signe", level)
                    })
                    .collect();
                for combo in 0..3usize.pow(n) {
                    let answers: Vec<Answer> =
                        (0..n).map(|i| ANSWERS[combo / 3usize.pow(i) % 3]).collect();
                    let expected = reference(&flags, &answers);
                    assert_eq!(verdict(&flags, &answers), expected, "{answers:?}");

                    let [first, second, third] = steps(&flags, &answers);
                    match expected {
                        Verdict::Urgent => assert_eq!(first, StepState::Stopped),
                        Verdict::Medical => {
                            assert_eq!((first, second), (StepState::Passed, StepState::Stopped))
                        }
                        Verdict::Clear => assert_eq!(third, StepState::Passed),
                        Verdict::Pending(_) => {
                            assert_eq!(third, StepState::NotReached);
                            assert!(!matches!(first, StepState::Stopped));
                        }
                    }
                    cases += 1;
                }
            }
        }
        assert!(cases > 40_000);
    }

    #[test]
    fn arbre_en_attente() {
        let flags = [
            RedFlag::new("A", Level::Urgent),
            RedFlag::new("B", Level::Medical),
        ];
        use Answer::{No, Unknown};
        use StepState::{NotReached, Passed};
        assert_eq!(steps(&flags, &[Unknown, Unknown]), [NotReached; 3]);
        assert_eq!(
            steps(&flags, &[No, Unknown]),
            [Passed, NotReached, NotReached]
        );
        // Aucun drapeau : rien à vérifier.
        assert_eq!(verdict(&[], &[]), Verdict::Clear);
        assert_eq!(Verdict::Pending(1).title(), "1 point à vérifier");
        assert_eq!(Verdict::Pending(3).title(), "3 points à vérifier");
    }

    // ── Ligne consignée ──

    fn trace(answers: &[Answer]) -> AppliedTemplate {
        AppliedTemplate {
            name: "Lombalgie".into(),
            flags: vec![
                RedFlag::new("Queue de cheval", Level::Urgent),
                RedFlag::new("Fièvre", Level::Medical),
                RedFlag::new("Antécédent de cancer", Level::Medical),
            ],
            answers: answers.to_vec(),
            ..Default::default()
        }
    }

    fn jour() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 2).unwrap()
    }

    #[test]
    fn ligne_consignee() {
        use Answer::{No, Unknown, Yes};
        let r = FlagReview::default();
        assert_eq!(red_log_line(&trace(&[No, Unknown, No]), &r, jour()), None);
        assert_eq!(
            red_log_line(&trace(&[No, No, No]), &r, jour()).unwrap(),
            "Drapeaux rouges recherchés (3) le 02/12/2026 : aucun."
        );
        assert_eq!(
            red_log_line(&trace(&[No, Yes, Yes]), &r, jour()).unwrap(),
            "Drapeaux rouges recherchés (3) le 02/12/2026 : présents — Fièvre ; \
             Antécédent de cancer. Avis médical avant de traiter."
        );
        assert_eq!(
            red_log_line(&trace(&[Yes, Unknown, Unknown]), &r, jour()).unwrap(),
            "Drapeaux rouges recherchés (3) le 02/12/2026 : présents — Queue de cheval. \
             Orientation en urgence."
        );
    }

    #[test]
    fn ligne_consignee_avec_signe_general() {
        use Answer::No;
        let mut r = FlagReview::default();
        r.toggle("rouge.cancer", true);
        assert_eq!(
            red_log_line(&trace(&[No, No, No]), &r, jour()).unwrap(),
            "Drapeaux rouges recherchés (3) le 02/12/2026 : présents — Antécédent de cancer. \
             Avis médical avant de traiter."
        );
    }

    // ── Alerte ──

    #[test]
    fn alerte_selon_modele_et_liste_generale() {
        use Answer::{No, Unknown, Yes};
        let vide = FlagReview::default();
        let mut cochee = FlagReview::default();
        cochee.toggle("rouge.poids", true);
        // Sans modèle : seule une coche générale alerte.
        assert_eq!(red_alert(None, &vide), None);
        assert_eq!(red_alert(None, &cochee), Some(Verdict::Medical));
        // Modèle sans drapeaux : comme sans modèle.
        let sans = AppliedTemplate::default();
        assert_eq!(red_alert(Some(&sans), &vide), None);
        assert_eq!(red_alert(Some(&sans), &cochee), Some(Verdict::Medical));
        // Modèle : en attente ou tout à « Non » → pas d'alerte.
        assert_eq!(red_alert(Some(&trace(&[Unknown, No, No])), &vide), None);
        assert_eq!(red_alert(Some(&trace(&[No, No, No])), &vide), None);
        // Un « Oui » donne son niveau ; l'urgence l'emporte.
        assert_eq!(
            red_alert(Some(&trace(&[No, Yes, Unknown])), &vide),
            Some(Verdict::Medical)
        );
        assert_eq!(
            red_alert(Some(&trace(&[Yes, Unknown, Unknown])), &cochee),
            Some(Verdict::Urgent)
        );
        // Modèle tout à « Non » mais coche générale → avis médical.
        assert_eq!(
            red_alert(Some(&trace(&[No, No, No])), &cochee),
            Some(Verdict::Medical)
        );
    }

    // ── Questionnaires à proposer ──

    #[test]
    fn questionnaires_du_modele() {
        // Un modèle enregistré avant cette fonctionnalité : liste vide.
        let old: TemplateBody = serde_json::from_str(r#"{"keywords":["lumbago"]}"#).unwrap();
        assert!(old.questionnaires.is_empty());

        let mut t = Template::new(1, "Lombalgie");
        assert!(t.body.add_questionnaire("startback"));
        assert!(!t.body.add_questionnaire("startback"), "doublon ignoré");
        assert!(!t.body.add_questionnaire("inconnu"), "code inconnu refusé");
        assert!(t.body.add_questionnaire("tsk"));
        t.body.remove_questionnaire("startback");
        assert_eq!(t.body.questionnaires, ["tsk"]);

        let (applied, _) = apply(&t, &Consultation::new(1));
        assert_eq!(applied.questionnaires, ["tsk"]);
        // Une trace plus ancienne, sans la liste, se relit.
        let old = AppliedTemplate::from_json(r#"{"name":"Lombalgie"}"#).unwrap();
        assert!(old.questionnaires.is_empty());
    }

    #[test]
    fn consigner_ajoute_puis_remplace() {
        let line1 = "Drapeaux rouges recherchés (3) le 02/12/2026 : aucun.";
        let line2 = "Drapeaux rouges recherchés (3) le 02/12/2026 : présents — Fièvre. Avis médical avant de traiter.";
        assert_eq!(with_log("", LOG_PREFIX, line1), line1);
        assert_eq!(with_log("  \n", LOG_PREFIX, line1), line1);
        let once = with_log("Début : brutal\n", LOG_PREFIX, line1);
        assert_eq!(once, format!("Début : brutal\n\n{line1}"));
        let twice = with_log(&once, LOG_PREFIX, line2);
        assert_eq!(twice, format!("Début : brutal\n\n{line2}"));
        // Une ligne consignée suivie d'autres notes : remplacée sur place.
        let middle = format!("A\n{line1}\nB");
        assert_eq!(
            with_log(&middle, LOG_PREFIX, line2),
            format!("A\n{line2}\nB")
        );
        // Un autre préfixe ne touche pas la ligne des drapeaux rouges.
        let other = with_log(&once, "Questionnaires :", "Questionnaires : TSK 40 / 68.");
        assert_eq!(other, format!("{once}\n\nQuestionnaires : TSK 40 / 68."));
    }

    // ── Suggestion ──

    fn modele(id: i64, name: &str, active: bool, keywords: &[&str]) -> Template {
        let mut t = Template::new(1, name);
        t.id = Some(id);
        t.active = active;
        for k in keywords {
            t.body.add_keyword(k).unwrap();
        }
        t
    }

    fn noms(found: &[Suggestion]) -> Vec<(&str, &str)> {
        found
            .iter()
            .map(|s| {
                let why = match &s.matched {
                    Match::Keyword(k) => k.as_str(),
                    Match::Age(_) => "âge",
                };
                (s.name.as_str(), why)
            })
            .collect()
    }

    #[test]
    fn suggestion_sans_accents_ni_majuscules() {
        let templates = [modele(
            1,
            "Lombalgie",
            true,
            &["lumbago", "lombalgie aiguë"],
        )];
        assert_eq!(
            noms(&suggestions(&templates, "Lumbago depuis hier", None)),
            [("Lombalgie", "lumbago")]
        );
        assert_eq!(
            noms(&suggestions(&templates, "LOMBALGIE  AÏGUE droite", None)),
            [("Lombalgie", "lombalgie aiguë")]
        );
        assert!(suggestions(&templates, "Entorse cheville", None).is_empty());
    }

    #[test]
    fn suggestion_motif_trop_court_ou_brouillon() {
        let templates = [
            modele(1, "Lombalgie", true, &["lum"]),
            modele(2, "Cervicalgie", false, &["torticolis"]),
        ];
        assert!(suggestions(&templates, "lu", None).is_empty());
        assert!(suggestions(&templates, " ", None).is_empty());
        assert_eq!(suggestions(&templates, "lum", None).len(), 1);
        assert!(
            suggestions(&templates, "Torticolis au réveil", None).is_empty(),
            "un brouillon n'est jamais proposé"
        );
    }

    #[test]
    fn plusieurs_modeles_tries_mot_cle_le_plus_long() {
        let templates = [
            modele(1, "Lombalgie", true, &["dos", "mal de dos", "lumbago"]),
            modele(2, "Cervicalgie", true, &["cou", "nuque"]),
            modele(3, "Dorsalgie", true, &["dorsal"]),
        ];
        assert_eq!(
            noms(&suggestions(&templates, "Mal de dos et nuque raide", None)),
            [("Cervicalgie", "nuque"), ("Lombalgie", "mal de dos")]
        );
    }

    // ── Application et retrait ──

    fn avec_textes() -> Template {
        let mut t = modele(7, "Lombalgie", true, &["lumbago"]);
        t.body.set_text(TextField::Anamnesis, "Début : …".into());
        t.body
            .set_text(TextField::Examination, "Lasègue : …".into());
        t.body
            .set_text(TextField::Conclusion, "Rester actif.".into());
        t.body
            .flags
            .push(RedFlag::new("Queue de cheval", Level::Urgent));
        t.body.flags.push(RedFlag::new("Fièvre", Level::Medical));
        t
    }

    #[test]
    fn appliquer_ne_remplit_que_les_champs_vides() {
        let mut c = Consultation::new(1);
        c.set_text(TextField::Conclusion, "Revoir dans 15 jours".into());
        c.set_text(TextField::Examination, "  \n".into());

        let (applied, filled) = apply(&avec_textes(), &c);
        assert_eq!(filled, [TextField::Anamnesis, TextField::Examination]);
        assert_eq!(applied.inserted(TextField::Anamnesis), Some("Début : …"));
        assert_eq!(applied.inserted(TextField::Conclusion), None, "déjà rempli");
        assert_eq!(applied.template_id, Some(7));
        assert_eq!(applied.name, "Lombalgie");
        assert_eq!(applied.flags.len(), 2);
        assert_eq!(applied.answers, [Answer::Unknown, Answer::Unknown]);
    }

    #[test]
    fn appliquer_quand_tout_est_rempli() {
        let mut c = Consultation::new(1);
        for field in TextField::ALL {
            c.set_text(field, "déjà écrit".into());
        }
        let (applied, filled) = apply(&avec_textes(), &c);
        assert!(filled.is_empty());
        assert!(applied.inserted.is_empty());
        assert_eq!(applied.flags.len(), 2, "les drapeaux restent proposés");
    }

    #[test]
    fn retirer_garde_les_champs_modifies() {
        let mut c = Consultation::new(1);
        let (applied, filled) = apply(&avec_textes(), &c);
        for field in filled {
            c.set_text(field, applied.inserted(field).unwrap().to_string());
        }
        // Le praticien complète l'examen.
        c.set_text(TextField::Examination, "Lasègue : négatif".into());

        assert_eq!(
            remove(&applied, &c),
            [TextField::Anamnesis, TextField::Conclusion]
        );
    }

    #[test]
    fn mots_cles_trop_courts_ou_en_double() {
        let mut body = TemplateBody::default();
        assert_eq!(body.add_keyword("do"), Err(KeywordError::TooShort));
        assert_eq!(body.add_keyword("  é "), Err(KeywordError::TooShort));
        assert_eq!(body.add_keyword(" Lumbago "), Ok(true));
        assert_eq!(body.add_keyword("LUMBAGO"), Ok(false));
        assert_eq!(body.add_keyword("Lombalgie aiguë"), Ok(true));
        assert_eq!(body.add_keyword("lombalgie aigue"), Ok(false));
        assert_eq!(body.keywords, vec!["Lumbago", "Lombalgie aiguë"]);
    }

    #[test]
    fn texte_vide_retire_le_champ() {
        let mut body = TemplateBody::default();
        body.set_text(TextField::Anamnesis, "Début : …".into());
        assert_eq!(body.text(TextField::Anamnesis), "Début : …");
        body.set_text(TextField::Anamnesis, "  \n".into());
        assert_eq!(body.text(TextField::Anamnesis), "");
        assert!(body.texts.is_empty());
    }

    #[test]
    fn validation() {
        let mut t = Template::new(1, "  ");
        assert_eq!(t.validate(), Err(TemplateError::NameEmpty));
        t.name = "Lombalgie".into();
        assert_eq!(t.validate(), Ok(()));
        t.body
            .flags
            .push(RedFlag::new("Queue de cheval", Level::Urgent));
        t.body.flags.push(RedFlag::new(" ", Level::Medical));
        assert_eq!(t.validate(), Err(TemplateError::FlagLabelEmpty(1)));
        assert!(t.validate().unwrap_err().message().contains("n° 2"));
    }

    #[test]
    fn corps_json_aller_retour() {
        let mut body = TemplateBody::default();
        body.add_keyword("lumbago").unwrap();
        body.set_text(TextField::Examination, "Lasègue : …".into());
        body.flags.push(RedFlag::new("Fièvre", Level::Medical));
        let json = serde_json::to_string(&body).unwrap();
        assert!(json.contains("\"examination\""));
        assert!(json.contains("\"medical\""));
        assert_eq!(serde_json::from_str::<TemplateBody>(&json).unwrap(), body);
    }

    #[test]
    fn codes_inconnus_ignores() {
        let body: TemplateBody =
            serde_json::from_str(r#"{"texts":{"anamnesis":"A","champ_futur":"X"}}"#).unwrap();
        assert_eq!(body.text(TextField::Anamnesis), "A");
        assert!(body.keywords.is_empty());
    }

    #[test]
    fn trace_json_aller_retour_et_reponses_recalees() {
        let applied = AppliedTemplate {
            template_id: Some(3),
            name: "Lombalgie".into(),
            flags: vec![
                RedFlag::new("A", Level::Urgent),
                RedFlag::new("B", Level::Medical),
            ],
            inserted: BTreeMap::from([("anamnesis".to_string(), "Trame".to_string())]),
            answers: vec![Answer::Yes, Answer::No],
            questionnaires: vec!["dn4".into()],
        };
        let json = applied.to_json();
        assert_eq!(AppliedTemplate::from_json(&json), Some(applied));

        // Moins de réponses que de drapeaux : complétées par « sans réponse ».
        let short = AppliedTemplate::from_json(
            r#"{"flags":[{"label":"A","level":"urgent"},{"label":"B","level":"medical"}],"answers":["yes"]}"#,
        )
        .unwrap();
        assert_eq!(short.answers, vec![Answer::Yes, Answer::Unknown]);
        assert_eq!(AppliedTemplate::from_json("pas du json"), None);
    }

    fn nourrisson(id: i64, active: bool, max: Option<u32>) -> Template {
        let mut t = modele(id, "Nourrisson", active, &["bébé", "plagiocéphalie"]);
        t.body.max_age_months = max;
        t
    }

    #[test]
    fn suggestion_par_l_age() {
        let templates = [
            nourrisson(1, true, Some(24)),
            modele(2, "Cervicalgie", true, &["torticolis"]),
        ];
        assert_eq!(
            noms(&suggestions(&templates, "", Some(23))),
            [("Nourrisson", "âge")]
        );
        assert_eq!(
            suggestions(&templates, "", Some(0))[0].matched,
            Match::Age(24)
        );
        assert!(
            suggestions(&templates, "", Some(24)).is_empty(),
            "2 ans révolus"
        );
        assert!(suggestions(&templates, "", None).is_empty(), "âge inconnu");
        assert!(suggestions(&templates, "Mal de dos", Some(40)).is_empty());
        // Mot-clé et âge : le mot-clé l'emporte ; plusieurs modèles, triés.
        assert_eq!(
            noms(&suggestions(
                &templates,
                "Torticolis, bébé de 2 mois",
                Some(2)
            )),
            [("Cervicalgie", "torticolis"), ("Nourrisson", "bébé")]
        );
        assert_eq!(
            noms(&suggestions(&templates, "Torticolis", Some(2))),
            [("Cervicalgie", "torticolis"), ("Nourrisson", "âge")]
        );
        // Mot-clé à tout âge.
        assert_eq!(
            noms(&suggestions(&templates, "Plagiocéphalie", Some(40))),
            [("Nourrisson", "plagiocéphalie")]
        );
        // Un brouillon n'est jamais proposé, même par l'âge.
        assert!(suggestions(&[nourrisson(1, false, Some(24))], "", Some(3)).is_empty());
        // Sans âge de proposition : seulement les mots-clés.
        assert!(suggestions(&[nourrisson(1, true, None)], "", Some(3)).is_empty());
    }

    #[test]
    fn age_de_proposition() {
        assert_eq!(age_label(6), "6 mois");
        assert_eq!(age_label(12), "1 an");
        assert_eq!(age_label(18), "18 mois");
        assert_eq!(age_label(24), "2 ans");
        assert_eq!(Match::Age(24).describe(), "patient de moins de 2 ans");
        assert_eq!(
            Match::Keyword("lumbago".into()).describe(),
            "mot reconnu : « lumbago »"
        );
        let mut t = nourrisson(1, true, Some(1));
        assert_eq!(t.validate(), Ok(()));
        t.body.max_age_months = Some(MAX_AGE_MONTHS);
        assert_eq!(t.validate(), Ok(()));
        for wrong in [0, MAX_AGE_MONTHS + 1] {
            t.body.max_age_months = Some(wrong);
            assert_eq!(t.validate(), Err(TemplateError::AgeInvalid));
        }
        // Un ancien modèle enregistré sans ce champ : pas d'âge.
        let old: TemplateBody = serde_json::from_str(r#"{"keywords":["dos"]}"#).unwrap();
        assert_eq!(old.max_age_months, None);
    }
}
