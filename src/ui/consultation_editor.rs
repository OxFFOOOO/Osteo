//! L'éditeur d'une consultation, avec enregistrement automatique.
//!
//! Les textes longs utilisent le widget `text_editor` d'Iced, dont le
//! contenu (`text_editor::Content`) vit dans notre état : c'est lui qui
//! retient le texte, le curseur et la sélection.
//!
//! On ne touche pas la base à chaque frappe : l'éditeur se marque « modifié »
//! (`dirty`), et l'application l'enregistre toutes les deux secondes, ainsi
//! qu'à chaque changement de patient, d'onglet ou à la fermeture.

use std::collections::{HashMap, HashSet};

use chrono::{Local, NaiveDate, NaiveTime};
use iced::widget::{
    Column, Row, button, column, container, pick_list, row, space, text, text_editor, text_input,
};
use iced::{Alignment, Element, Length};

use super::layout::{self, FieldsMode};
use super::style;
use crate::model::clinical::{
    self, ClinicalExam, Outcome, Side, TestResult, catalogue::ClinicalTest, command,
    log as tests_log,
};
use crate::model::consultation::{Consultation, Kind, Status, TextField};
use crate::model::flags::{self, FlagColor, FlagReview};
use crate::model::questionnaire::{self, Category, PreviousResult, QuestionnaireResult};
use crate::model::template::{
    self, Answer, Level, STEPS, StepState, Suggestion, Template, Verdict,
};
use crate::theme::{BOLD, Colors, SEMIBOLD};
use crate::ui::text_area;

#[derive(Debug, Clone)]
pub enum EditorMessage {
    ReasonChanged(String),
    KindPicked(Kind),
    Edit(TextField, text_editor::Action),
    ToggleSpheres,
    /// Demande de clôture : l'application ouvre le formulaire de clôture
    /// (facturée ou non) ; l'éditeur ne change rien lui-même.
    Close,
    /// Mode édition d'une consultation clôturée (jamais enregistré : la
    /// consultation reste clôturée).
    StartEdit,
    EndEdit,
    /// Suppression en deux temps : on demande, puis on confirme.
    AskDelete,
    AbortDelete,
    /// Traité par l'application, qui seule peut toucher la base.
    Delete,
    /// Appliquer le modèle proposé (traité par l'application, qui connaît
    /// les modèles du praticien).
    ApplyTemplate(i64),
    /// Entrée dans le champ motif : l'application applique le modèle s'il
    /// est seul proposé.
    ReasonSubmitted,
    /// Ne plus proposer ce modèle pendant cette consultation.
    IgnoreTemplate(i64),
    RemoveTemplate,
    /// Réponse au drapeau rouge n° `.0` (cliquer la réponse déjà choisie
    /// revient à « sans réponse »).
    Answer(usize, Answer),
    /// Écrire le résultat des drapeaux rouges dans l'anamnèse.
    LogFlags,
    ToggleFlagsPanel,
    /// Déplie le panneau des drapeaux rouges du modèle (depuis la carte
    /// « Drapeaux »).
    ShowRedFlags,
    /// Coche ou décoche un drapeau de la carte « Drapeaux » (psychosocial
    /// ou rouge général), par son code.
    PsyFlag(&'static str, bool),
    /// Bascule « Rien de notable » pour une couleur.
    PsyNothing(FlagColor),
    /// Bascule « Rien de notable » pour la liste rouge générale.
    RedNothing,
    /// Déplie ou replie un groupe de la carte (code de couleur ou
    /// « rouge »). Affichage seulement, jamais enregistré.
    PsyGroup(&'static str),
    /// Écrire le bilan des drapeaux psychosociaux dans l'anamnèse.
    LogPsyFlags,
    QuestionnaireTab(QuestionnaireTab),
    QuestionnaireFilter(Option<Category>),
    /// « Remplir » : l'application ouvre la fenêtre de saisie.
    OpenQuestionnaire(&'static str),
    /// Écrire les résultats de la séance dans l'examen clinique.
    LogQuestionnaires,
    /// Coche ou décoche une région de la carte « Tests cliniques ».
    TestRegion(&'static str),
    /// Note un résultat d'un côté (`Side::None` : test sans côté). Le même
    /// une seconde fois l'efface.
    TestOutcome(&'static str, Side, Outcome),
    /// Fait avancer la cotation d'un test neurologique d'un côté.
    TestGrade(&'static str, Side),
    /// Une touche de la grille, quand aucun champ n'a le focus.
    TestKey(TestKey),
    /// Réécrire la ligne « Tests : » malgré une modification manuelle.
    TestsRewriteLog,
    /// Modifier l'a priori d'une hypothèse (champ en place).
    TestPriorEdit(&'static str),
    TestPriorInput(String),
    TestPriorSubmit,
    TestPriorReset(&'static str),
    /// Ouvrir la fiche d'un test (traité par l'application).
    OpenTestSheet(&'static str),
    /// Un résultat complet noté depuis la fiche (côté, douleur, note).
    TestRecord(TestResult),
    /// Une touche de la saisie « / » dans l'examen (liste ouverte).
    Command(CommandKey),
    /// Clic sur une proposition de la saisie « / ».
    CommandPick(usize),
    /// Onglet de la carte « Tests cliniques ».
    TestsTab(TestsTab),
    /// Ajouter une hypothèse (onglet Hypothèses) ; sa région est cochée.
    HypothesisAdd(&'static str),
    /// Retirer une hypothèse : elle ne revient pas d'elle-même.
    HypothesisDismiss(&'static str),
}

/// Les onglets de la carte « Tests cliniques ».
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TestsTab {
    #[default]
    Grid,
    Hypotheses,
}

/// Une touche de la saisie « / » quand sa liste est ouverte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandKey {
    Up,
    Down,
    /// Entrée : complète le nom, ou valide une commande complète.
    Accept,
    Close,
}

/// La saisie « / » en cours dans l'examen.
#[derive(Debug, Clone, PartialEq)]
pub struct CommandState {
    /// Ligne du texte, et position du jeton dans la ligne (en caractères).
    pub line: usize,
    pub start: usize,
    pub end: usize,
    pub token: String,
    pub matches: Vec<command::Target>,
    pub selected: usize,
    /// La commande est complète (nom reconnu et résultat tapé).
    pub complete: bool,
}

/// Une touche de la grille des tests cliniques.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestKey {
    /// Ligne suivante (+1) ou précédente (−1).
    Move(i32),
    Outcome(Outcome),
    Side(Side),
    /// Efface les résultats de la ligne active.
    Clear,
    /// Ouvre la fiche de la ligne active.
    Sheet,
}

/// Les deux onglets de la carte « Questionnaires ».
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QuestionnaireTab {
    #[default]
    Recommended,
    All,
}

pub struct ConsultationEditor {
    /// Dernières valeurs connues (date, type, statut, motif).
    consultation: Consultation,
    /// Un contenu d'éditeur par champ, dans l'ordre de `TextField::ALL`.
    contents: Vec<text_editor::Content>,
    show_spheres: bool,
    /// Des modifications attendent d'être enregistrées.
    pub dirty: bool,
    last_saved: Option<NaiveTime>,
    /// La suppression a été demandée et attend confirmation.
    confirm_delete: bool,
    /// Consultation clôturée ouverte en modification (« Éditer la
    /// consultation »). Repart à `false` à chaque ouverture.
    editing: bool,
    /// Le dernier champ de texte où l'on a cliqué ou écrit : quand la
    /// disposition change, Iced reconstruit les champs déplacés et leur
    /// focus est perdu ; l'application le leur rend grâce à ce repère.
    pub last_field: Option<TextField>,
    /// Les modèles que le praticien a choisi d'ignorer pour cette
    /// consultation (oublié à la fermeture de l'éditeur).
    ignored: HashSet<i64>,
    /// Message bref après l'application d'un modèle (« Aucun champ vide à
    /// remplir »), effacé à l'action suivante.
    notice: Option<&'static str>,
    /// Le panneau des drapeaux rouges est déplié.
    flags_open: bool,
    /// Groupes de la carte « Drapeaux » ouverts ou fermés à la main (sinon,
    /// règle par défaut : voir `group_open`).
    groups_open: HashMap<&'static str, bool>,
    /// Dépli animé de chaque groupe (0 replié → 1 déplié).
    groups_motion: HashMap<&'static str, super::motion::Tween>,
    /// Instant et réglage des animations, donnés par l'application avant
    /// chaque message (voir `set_motion`).
    motion_now: std::time::Instant,
    animated: bool,
    pub(super) tab: QuestionnaireTab,
    pub(super) filter: Option<Category>,
    /// Les résultats de questionnaires de cette consultation, et les
    /// passations précédentes du patient (chargés par l'application).
    pub(crate) results: Vec<QuestionnaireResult>,
    pub(crate) previous: HashMap<String, PreviousResult>,
    /// Ligne active de la grille des tests (clavier ou dernier clic).
    pub(crate) tests_cursor: Option<&'static str>,
    /// Côté choisi pour le prochain résultat d'un test.
    pending_side: Option<(&'static str, Side)>,
    /// A priori en cours de modification : hypothèse et texte tapé.
    pub(super) prior_edit: Option<(&'static str, String)>,
    /// Pour chaque test, les résultats de la séance précédente du patient
    /// (calculés par l'application).
    pub(crate) previous_tests: HashMap<String, Vec<TestResult>>,
    /// La saisie « / » ouverte dans l'examen.
    pub(crate) command: Option<CommandState>,
    /// Jeton fermé par Échap (ligne, début) : la liste ne se rouvre pas
    /// tant qu'on reste dessus.
    command_dismissed: Option<(usize, usize)>,
    pub(crate) tests_tab: TestsTab,
}

impl ConsultationEditor {
    pub fn open(consultation: Consultation) -> Self {
        let contents = TextField::ALL
            .iter()
            .map(|&field| text_editor::Content::with_text(consultation.text(field)))
            .collect();
        // On déplie les sphères d'office si l'une d'elles est déjà remplie.
        let show_spheres = TextField::SPHERES
            .iter()
            .any(|&f| !consultation.text(f).is_empty());
        Self {
            consultation,
            contents,
            show_spheres,
            dirty: false,
            last_saved: None,
            confirm_delete: false,
            editing: false,
            last_field: None,
            ignored: HashSet::new(),
            notice: None,
            flags_open: true,
            groups_open: HashMap::new(),
            groups_motion: HashMap::new(),
            motion_now: std::time::Instant::now(),
            animated: false,
            tab: QuestionnaireTab::default(),
            filter: None,
            results: Vec::new(),
            previous: HashMap::new(),
            tests_cursor: None,
            pending_side: None,
            prior_edit: None,
            previous_tests: HashMap::new(),
            command: None,
            command_dismissed: None,
            tests_tab: TestsTab::default(),
        }
    }

    /// Recalcule la saisie « / » d'après la ligne du curseur dans l'examen.
    fn refresh_command(&mut self) {
        let content = &self.contents[TextField::Examination as usize];
        let position = content.cursor().position;
        let Some(line) = content.line(position.line) else {
            self.command = None;
            return;
        };
        let text = line.text.to_string();
        let mut byte = position.column.min(text.len());
        while !text.is_char_boundary(byte) {
            byte -= 1;
        }
        let column = text[..byte].chars().count();
        let Some(token) = command::token_at(&text, column) else {
            self.command = None;
            self.command_dismissed = None;
            return;
        };
        if self.command_dismissed == Some((position.line, token.start)) {
            self.command = None;
            return;
        }
        // Le nom : jusqu'à la première espace ou au premier signe.
        let name: String = token.text[1..]
            .chars()
            .take_while(|c| !c.is_whitespace() && !matches!(c, '+' | '-' | '−' | '?' | '.'))
            .collect();
        let matches = command::matches(&name);
        let selected = match &self.command {
            Some(old) if old.line == position.line && old.start == token.start => {
                old.selected.min(matches.len().saturating_sub(1))
            }
            _ => 0,
        };
        self.command = Some(CommandState {
            line: position.line,
            start: token.start,
            end: token.end,
            complete: command::parse(&token.text).is_some(),
            token: token.text,
            matches,
            selected,
        });
    }

    /// Remplace, dans la ligne `line` de l'examen, les caractères
    /// `start..end` par `with`, et place le curseur juste après. Une ligne
    /// devenue vide disparaît.
    fn replace_in_exam(&mut self, line: usize, start: usize, end: usize, with: &str) {
        use text_editor::{Action, Motion};
        let field = TextField::Examination as usize;
        let text = self.contents[field].text();
        let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
        let Some(target) = lines.get_mut(line) else {
            return;
        };
        let chars: Vec<char> = target.chars().collect();
        let before: String = chars[..start.min(chars.len())].iter().collect();
        let after: String = chars[end.min(chars.len())..].iter().collect();
        let mut column = before.chars().count() + with.chars().count();
        let mut cursor_line = line;
        *target = format!("{before}{with}{after}");
        if target.trim().is_empty() {
            lines.remove(line);
            cursor_line = line.saturating_sub(1);
            column = lines.get(cursor_line).map_or(0, |l| l.chars().count());
        }
        let mut content = text_editor::Content::with_text(&lines.join("\n"));
        for _ in 0..cursor_line {
            content.perform(Action::Move(Motion::Down));
        }
        content.perform(Action::Move(Motion::Home));
        for _ in 0..column {
            content.perform(Action::Move(Motion::Right));
        }
        self.contents[field] = content;
        self.dirty = true;
    }

    fn command_key(&mut self, key: CommandKey) {
        let Some(state) = self.command.clone() else {
            return;
        };
        match key {
            CommandKey::Up => {
                if let Some(s) = &mut self.command {
                    s.selected = s.selected.saturating_sub(1);
                }
            }
            CommandKey::Down => {
                if let Some(s) = &mut self.command {
                    s.selected = (s.selected + 1).min(s.matches.len().saturating_sub(1));
                }
            }
            CommandKey::Close => {
                self.command_dismissed = Some((state.line, state.start));
                self.command = None;
            }
            CommandKey::Accept => {
                if let Some(parsed) = command::parse(&state.token) {
                    // Validée : la commande quitte le texte, le résultat va
                    // dans la grille (et le bloc « Tests cliniques »).
                    self.replace_in_exam(state.line, state.start, state.end, "");
                    self.command = None;
                    self.record_command(parsed);
                } else if let Some(target) = state.matches.get(state.selected) {
                    // Incomplète : on complète le nom.
                    let completed = format!("/{} ", target.keyword());
                    self.replace_in_exam(state.line, state.start, state.end, &completed);
                    self.refresh_command();
                }
            }
        }
    }

    /// Note le résultat d'une commande « / » validée.
    fn record_command(&mut self, parsed: command::Command) {
        let exam = &mut self.consultation.clinical;
        match parsed {
            command::Command::Test(result) => {
                if let Some(t) = clinical::catalogue::test(&result.test) {
                    exam.add_region(t.region);
                    self.tests_cursor = Some(t.code);
                }
                exam.put(result);
            }
            command::Command::Group(h, signs) => {
                exam.add_region(h.region);
                for (code, sign) in h.tests.iter().zip(signs) {
                    if let Some(o) = sign {
                        exam.put(TestResult::new(code, o, Side::None));
                    }
                }
            }
        }
        self.tests_changed(false);
    }

    /// Les tests cliniques de la consultation.
    pub fn clinical(&self) -> &ClinicalExam {
        &self.consultation.clinical
    }

    /// Les tests des régions cochées, dans l'ordre affiché.
    pub fn visible_tests(&self) -> Vec<&'static ClinicalTest> {
        self.consultation
            .clinical
            .regions
            .iter()
            .flat_map(|r| clinical::catalogue::tests_of(r))
            .filter(|t| !t.is_graded())
            .collect()
    }

    /// Le côté choisi au clavier pour la ligne active, s'il y en a un.
    pub fn pending_side(&self, test: &str) -> Option<Side> {
        self.pending_side
            .filter(|(t, _)| *t == test)
            .map(|(_, s)| s)
    }

    /// Le côté du prochain résultat : celui choisi, sinon celui du dernier
    /// résultat noté pour ce test, sinon aucun.
    fn side_for(&self, test: &str) -> Side {
        if let Some((t, s)) = self.pending_side
            && t == test
        {
            return s;
        }
        self.consultation
            .clinical
            .results_of(test)
            .last()
            .map_or(Side::None, |r| r.side)
    }

    /// Le résultat noté d'un côté (« D et G » vaut pour chacun).
    pub fn outcome_at(&self, test: &str, side: Side) -> Option<Outcome> {
        self.consultation
            .clinical
            .results_of(test)
            .find(|r| r.side == side || (r.side == Side::Both && side != Side::None))
            .map(|r| r.outcome)
    }

    /// La ligne « Tests : » a été modifiée ou supprimée à la main (le bouton
    /// « Mettre à jour le texte des tests » est proposé).
    pub fn tests_log_manual(&self) -> bool {
        matches!(
            tests_log::decide(
                &self.text(TextField::Examination),
                &self.consultation.clinical
            ),
            tests_log::Write::Leave { manual: true }
        )
    }

    /// Après un changement de résultat : enregistrer, et tenir à jour la
    /// ligne « Tests : » de l'examen (sans jamais écraser une modification
    /// manuelle, sauf `force`).
    fn tests_changed(&mut self, force: bool) {
        self.dirty = true;
        let field = TextField::Examination;
        let text = self.contents[field as usize].text();
        let exam = &self.consultation.clinical;
        let write = if force {
            tests_log::force(&text, exam)
        } else {
            tests_log::decide(&text, exam)
        };
        if let Some((updated, written)) = tests_log::apply(&text, &write) {
            self.consultation.clinical.written = written;
            self.replace_keeping_cursor(field, &updated);
        }
    }

    /// Remplace le texte d'un champ en remettant le curseur où il était
    /// (ligne et colonne, bornées au nouveau texte).
    fn replace_keeping_cursor(&mut self, field: TextField, updated: &str) {
        use text_editor::{Action, Motion};
        let position = self.contents[field as usize].cursor().position;
        let mut content = text_editor::Content::with_text(updated);
        for _ in 0..position.line {
            content.perform(Action::Move(Motion::Down));
        }
        content.perform(Action::Move(Motion::Home));
        // La colonne d'Iced compte des octets ; on avance d'un caractère à la fois.
        let chars = content.line(position.line).map_or(0, |l| {
            let mut end = position.column.min(l.text.len());
            while !l.text.is_char_boundary(end) {
                end -= 1;
            }
            l.text[..end].chars().count()
        });
        for _ in 0..chars {
            content.perform(Action::Move(Motion::Right));
        }
        self.contents[field as usize] = content;
    }

    fn test_outcome(&mut self, test: &'static str, side: Side, outcome: Outcome) {
        self.consultation.clinical.record(test, outcome, side);
        self.pending_side = None;
        self.tests_cursor = Some(test);
        self.tests_changed(false);
    }

    fn test_side(&mut self, test: &'static str, side: Side) {
        self.tests_cursor = Some(test);
        let exam = &mut self.consultation.clinical;
        let results: Vec<TestResult> = exam.results_of(test).cloned().collect();
        // Résultat noté sans côté : le côté choisi s'y applique.
        if let [only] = results.as_slice()
            && only.side == Side::None
            && side != Side::None
        {
            let mut moved = only.clone();
            moved.side = side;
            exam.clear(test);
            exam.put(moved);
            self.pending_side = None;
            self.tests_changed(false);
            return;
        }
        self.pending_side = if self.pending_side == Some((test, side)) {
            None
        } else {
            Some((test, side))
        };
    }

    fn test_key(&mut self, key: TestKey) {
        let tests = self.visible_tests();
        match key {
            TestKey::Move(delta) => {
                let i = self
                    .tests_cursor
                    .and_then(|c| tests.iter().position(|t| t.code == c));
                let next = match i {
                    None => 0,
                    Some(i) => {
                        (i as i64 + i64::from(delta)).clamp(0, tests.len() as i64 - 1) as usize
                    }
                };
                self.tests_cursor = tests.get(next).map(|t| t.code);
            }
            TestKey::Outcome(o) => {
                if let Some(t) = self.tests_cursor {
                    let side = self.side_for(t);
                    self.test_outcome(t, side, o);
                }
            }
            TestKey::Side(s) => {
                if let Some(t) = self.tests_cursor {
                    self.test_side(t, s);
                }
            }
            TestKey::Clear => {
                if let Some(t) = self.tests_cursor
                    && self.consultation.clinical.clear(t)
                {
                    self.pending_side = None;
                    self.tests_changed(false);
                }
            }
            TestKey::Sheet => {}
        }
    }

    /// Les résultats de questionnaires, lus en base par l'application.
    pub fn set_questionnaires(
        &mut self,
        results: Vec<QuestionnaireResult>,
        previous: HashMap<String, PreviousResult>,
    ) {
        self.results = results;
        self.previous = previous;
    }

    /// Des questionnaires ont été remplis (la consultation n'est donc pas
    /// « vide », même sans texte).
    pub fn has_results(&self) -> bool {
        !self.results.is_empty()
    }

    pub fn patient_id(&self) -> i64 {
        self.consultation.patient_id
    }

    pub fn flags(&self) -> &FlagReview {
        &self.consultation.flags
    }

    pub fn reason(&self) -> &str {
        &self.consultation.reason
    }

    /// Le texte actuel d'un champ.
    pub fn text(&self, field: TextField) -> String {
        self.contents[field as usize].text()
    }

    /// Le groupe `key` de la carte « Drapeaux » est-il déplié ? Tous sont
    /// repliés par défaut ; on déplie d'un clic celui qu'on veut remplir.
    pub fn group_open(&self, key: &str) -> bool {
        self.groups_open.get(key).copied().unwrap_or(false)
    }

    /// L'instant affiché et le réglage des animations (par l'application).
    pub fn set_motion(&mut self, now: std::time::Instant, animated: bool) {
        self.motion_now = now;
        self.animated = animated;
        if !animated {
            self.groups_motion.clear();
        }
    }

    /// Dépli affiché du groupe `key` : 0 replié, 1 déplié. Un groupe qui se
    /// replie reste dessiné tant que cette valeur n'est pas nulle.
    pub fn group_progress(&self, key: &str) -> f32 {
        self.groups_motion.get(key).map_or_else(
            || if self.group_open(key) { 1.0 } else { 0.0 },
            |t| t.value(self.motion_now),
        )
    }

    /// Un groupe est-il en train de se déplier ou de se replier ?
    pub fn is_animating(&self, now: std::time::Instant) -> bool {
        self.groups_motion.values().any(|t| t.is_animating(now))
    }

    /// Le rouge est-il examiné ? Par le panneau du modèle (toutes les
    /// réponses données) s'il y en a un, sinon par la liste générale.
    pub fn red_examined(&self) -> bool {
        match self.applied_template().filter(|t| !t.flags.is_empty()) {
            Some(t) => !matches!(
                template::verdict(&t.flags, &t.answers),
                template::Verdict::Pending(_)
            ),
            None => self.consultation.flags.red_state() != flags::ColorState::Unexamined,
        }
    }

    /// Les couleurs examinées, rouge compris (0 à 5).
    pub fn colors_examined(&self) -> usize {
        self.consultation.flags.examined() + usize::from(self.red_examined())
    }

    /// Un modèle à drapeaux rouges est appliqué (son panneau remplace la
    /// liste rouge générale).
    pub fn has_red_flags_panel(&self) -> bool {
        self.consultation
            .template
            .as_ref()
            .is_some_and(|t| !t.flags.is_empty())
    }

    /// Remplace (ou ajoute) dans `field` la ligne commençant par `prefix`.
    fn write_log(&mut self, field: TextField, prefix: &str, line: &str) {
        let current = self.contents[field as usize].text();
        let updated = template::with_log(&current, prefix, line);
        self.contents[field as usize] = text_editor::Content::with_text(&updated);
        self.dirty = true;
    }

    pub fn id(&self) -> Option<i64> {
        self.consultation.id
    }

    /// La consultation telle qu'elle est à l'écran, prête à enregistrer.
    pub fn consultation(&self) -> Consultation {
        let mut c = self.consultation.clone();
        for (field, content) in TextField::ALL.iter().zip(&self.contents) {
            c.set_text(*field, content.text());
        }
        c
    }

    /// Lecture seule : clôturée, hors mode édition.
    pub fn read_only(&self) -> bool {
        self.consultation.is_closed() && !self.editing
    }

    pub fn is_closed(&self) -> bool {
        self.consultation.is_closed()
    }

    pub fn not_billed_reason(&self) -> &str {
        &self.consultation.not_billed_reason
    }

    #[cfg(test)]
    pub fn is_editing(&self) -> bool {
        self.editing
    }

    /// Clôture (après validation du formulaire de clôture).
    pub fn mark_closed(&mut self) {
        self.consultation.status = Status::Closed;
        self.confirm_delete = false;
        self.dirty = true;
    }

    /// Motif de non-facturation ("" pour l'effacer).
    pub fn set_not_billed_reason(&mut self, reason: String) {
        if self.consultation.not_billed_reason != reason {
            self.consultation.not_billed_reason = reason;
            self.dirty = true;
        }
    }

    pub fn mark_saved(&mut self) {
        self.dirty = false;
        self.last_saved = Some(Local::now().time());
    }

    /// Les modèles à proposer pour le motif actuel : aucun si la
    /// consultation est clôturée ou a déjà un modèle, et sans ceux que le
    /// praticien a ignorés.
    pub fn suggestions(&self, templates: &[Template]) -> Vec<Suggestion> {
        if self.consultation.is_closed() || self.consultation.template.is_some() {
            return Vec::new();
        }
        template::suggestions(templates, &self.consultation.reason)
            .into_iter()
            .filter(|s| !self.ignored.contains(&s.template_id))
            .collect()
    }

    /// Applique un modèle : remplit les champs vides et garde sa trace.
    pub fn apply_template(&mut self, model: &Template) {
        if self.read_only() || self.consultation.template.is_some() {
            return;
        }
        let (applied, filled) = template::apply(model, &self.consultation());
        for &field in &filled {
            let text = applied.inserted(field).unwrap_or_default();
            self.contents[field as usize] = text_editor::Content::with_text(text);
        }
        // Une sphère remplie par le modèle doit se voir.
        if filled.iter().any(|f| TextField::SPHERES.contains(f)) {
            self.show_spheres = true;
        }
        self.notice = filled.is_empty().then_some("Aucun champ vide à remplir");
        self.consultation.template = Some(applied);
        // Les régions de tests du modèle s'ajoutent aux régions cochées.
        for region in &model.body.regions {
            self.consultation.clinical.add_region(region);
        }
        self.dirty = true;
    }

    /// Retire le modèle : les champs restés tels quels redeviennent vides,
    /// ceux que le praticien a modifiés sont gardés.
    fn remove_template(&mut self) {
        let Some(applied) = self.consultation.template.take() else {
            return;
        };
        for field in template::remove(&applied, &self.consultation()) {
            self.contents[field as usize] = text_editor::Content::new();
        }
        // Retiré : on peut de nouveau le proposer.
        if let Some(id) = applied.template_id {
            self.ignored.remove(&id);
        }
        self.notice = None;
        self.dirty = true;
    }

    /// Écrit (ou remplace) dans l'anamnèse la ligne qui résume les drapeaux
    /// rouges. Rien tant que la conduite à tenir n'est pas connue.
    fn log_flags(&mut self, date: NaiveDate) {
        let Some(line) = self
            .consultation
            .template
            .as_ref()
            .and_then(|t| template::log_line(t, date))
        else {
            return;
        };
        self.write_log(TextField::Anamnesis, template::LOG_PREFIX, &line);
    }

    /// Le modèle appliqué à la consultation, s'il y en a un.
    pub fn applied_template(&self) -> Option<&template::AppliedTemplate> {
        self.consultation.template.as_ref()
    }

    pub fn update(&mut self, message: EditorMessage) {
        // « closed » : en lecture seule (le mode édition lève la restriction).
        let closed = self.read_only();
        match message {
            EditorMessage::ReasonChanged(reason) if !closed => {
                self.last_field = None;
                self.consultation.reason = reason;
                self.dirty = true;
            }
            EditorMessage::KindPicked(kind) if !closed => {
                self.consultation.kind = kind;
                self.dirty = true;
            }
            EditorMessage::Edit(field, action) => {
                self.last_field = Some(field);
                // Une consultation clôturée reste lisible et sélectionnable
                // (copier un passage), mais on refuse les modifications.
                if closed && action.is_edit() {
                    return;
                }
                if action.is_edit() {
                    self.dirty = true;
                    self.notice = None;
                }
                self.contents[field as usize].perform(action);
                if field == TextField::Examination && !closed {
                    self.refresh_command();
                }
            }
            EditorMessage::ToggleSpheres => self.show_spheres = !self.show_spheres,
            EditorMessage::Close => {}
            EditorMessage::StartEdit => self.editing = self.consultation.is_closed(),
            EditorMessage::EndEdit => self.editing = false,
            // Seule une consultation en cours peut être supprimée.
            EditorMessage::AskDelete => self.confirm_delete = !self.consultation.is_closed(),
            EditorMessage::AbortDelete => self.confirm_delete = false,
            EditorMessage::IgnoreTemplate(id) => {
                self.ignored.insert(id);
            }
            EditorMessage::RemoveTemplate if !closed => self.remove_template(),
            EditorMessage::Answer(i, answer) if !closed => {
                // `let … else` en chaîne : il faut un modèle, et un drapeau n° i.
                if let Some(applied) = &mut self.consultation.template
                    && let Some(slot) = applied.answers.get_mut(i)
                {
                    *slot = if *slot == answer {
                        Answer::Unknown
                    } else {
                        answer
                    };
                    self.dirty = true;
                }
            }
            EditorMessage::LogFlags if !closed => self.log_flags(Local::now().date_naive()),
            EditorMessage::ToggleFlagsPanel => self.flags_open = !self.flags_open,
            EditorMessage::ShowRedFlags => self.flags_open = true,
            EditorMessage::PsyFlag(code, on) if !closed => {
                self.consultation.flags.toggle(code, on);
                self.dirty = true;
            }
            EditorMessage::PsyNothing(color) if !closed => {
                let on = self.consultation.flags.state(color) != flags::ColorState::Nothing;
                self.consultation.flags.set_nothing(color, on);
                self.dirty = true;
            }
            EditorMessage::RedNothing if !closed => {
                let on = self.consultation.flags.red_state() != flags::ColorState::Nothing;
                self.consultation.flags.set_red_nothing(on);
                self.dirty = true;
            }
            EditorMessage::PsyGroup(key) => {
                let open = self.group_open(key);
                self.groups_open.insert(key, !open);
                if self.animated {
                    let now = self.motion_now;
                    self.groups_motion
                        .entry(key)
                        .or_insert_with(|| super::motion::Tween::new(if open { 1.0 } else { 0.0 }))
                        .go(if open { 0.0 } else { 1.0 }, now, super::motion::NORMAL);
                }
            }
            EditorMessage::LogPsyFlags if !closed => {
                let line = flags::log_line(&self.consultation.flags);
                self.write_log(TextField::Anamnesis, flags::LOG_PREFIX, &line);
            }
            EditorMessage::QuestionnaireTab(tab) => self.tab = tab,
            EditorMessage::QuestionnaireFilter(filter) => self.filter = filter,
            EditorMessage::LogQuestionnaires if !closed => {
                if let Some(line) = questionnaire::results_log_line(&self.results) {
                    self.write_log(
                        TextField::Examination,
                        questionnaire::scoring::LOG_PREFIX,
                        &line,
                    );
                }
            }
            EditorMessage::TestRegion(code) if !closed => {
                self.consultation.clinical.toggle_region(code);
                self.dirty = true;
            }
            EditorMessage::TestOutcome(test, side, o) if !closed => {
                self.test_outcome(test, side, o)
            }
            EditorMessage::TestGrade(test, side) if !closed => {
                if self.consultation.clinical.cycle_grade(test, side) {
                    self.tests_changed(false);
                }
            }
            // Se déplacer reste possible en lecture seule.
            EditorMessage::TestKey(TestKey::Move(d)) => self.test_key(TestKey::Move(d)),
            EditorMessage::TestKey(key) if !closed => self.test_key(key),
            EditorMessage::TestsRewriteLog if !closed => self.tests_changed(true),
            EditorMessage::TestPriorEdit(h) if !closed => {
                let current = clinical::catalogue::hypothesis(h)
                    .and_then(|hy| clinical::reasoning::prior(&self.consultation.clinical, hy))
                    .map(|p| format!("{:.0}", p * 100.0))
                    .unwrap_or_default();
                self.prior_edit = Some((h, current));
            }
            EditorMessage::TestPriorInput(value) => {
                if let Some((_, text)) = &mut self.prior_edit {
                    *text = value.chars().filter(char::is_ascii_digit).take(2).collect();
                }
            }
            EditorMessage::TestPriorSubmit => {
                if let Some((h, text)) = self.prior_edit.take()
                    && !closed
                    && let Ok(pct) = text.parse::<u8>()
                    && self.consultation.clinical.set_prior(h, pct)
                {
                    self.tests_changed(false);
                }
            }
            EditorMessage::TestPriorReset(h) if !closed => {
                self.prior_edit = None;
                self.consultation.clinical.reset_prior(h);
                self.tests_changed(false);
            }
            EditorMessage::OpenTestSheet(_) => {}
            EditorMessage::Command(key) if !closed => self.command_key(key),
            EditorMessage::TestsTab(tab) => self.tests_tab = tab,
            EditorMessage::HypothesisAdd(code) if !closed => {
                if let Some(h) = clinical::catalogue::hypothesis(code) {
                    let exam = &mut self.consultation.clinical;
                    exam.dismissed.retain(|d| d != code);
                    if !exam.added.iter().any(|a| a == code) {
                        exam.added.push(code.to_string());
                    }
                    exam.add_region(h.region);
                    self.tests_changed(false);
                }
            }
            EditorMessage::HypothesisDismiss(code) if !closed => {
                let exam = &mut self.consultation.clinical;
                exam.added.retain(|a| a != code);
                if !exam.dismissed.iter().any(|d| d == code) {
                    exam.dismissed.push(code.to_string());
                }
                self.tests_changed(false);
            }
            EditorMessage::CommandPick(i) if !closed => {
                if let Some(s) = &mut self.command {
                    s.selected = i;
                }
                self.command_key(CommandKey::Accept);
            }
            EditorMessage::TestRecord(result) if !closed => {
                self.tests_cursor = clinical::catalogue::test(&result.test).map(|t| t.code);
                self.consultation.clinical.put(result);
                self.tests_changed(false);
            }
            EditorMessage::TestRegion(_)
            | EditorMessage::TestOutcome(..)
            | EditorMessage::TestGrade(..)
            | EditorMessage::TestRecord(_)
            | EditorMessage::Command(_)
            | EditorMessage::HypothesisAdd(_)
            | EditorMessage::HypothesisDismiss(_)
            | EditorMessage::CommandPick(_)
            | EditorMessage::TestKey(_)
            | EditorMessage::TestsRewriteLog
            | EditorMessage::TestPriorEdit(_)
            | EditorMessage::TestPriorReset(_) => {}
            EditorMessage::Delete
            | EditorMessage::ApplyTemplate(_)
            | EditorMessage::ReasonSubmitted
            | EditorMessage::RemoveTemplate
            | EditorMessage::Answer(..)
            | EditorMessage::LogFlags
            | EditorMessage::PsyFlag(..)
            | EditorMessage::PsyNothing(_)
            | EditorMessage::RedNothing
            | EditorMessage::LogPsyFlags
            | EditorMessage::OpenQuestionnaire(_)
            | EditorMessage::LogQuestionnaires => {}
            // Les gardes `if !closed` ci-dessus laissent passer ces cas.
            EditorMessage::ReasonChanged(_) | EditorMessage::KindPicked(_) => {}
        }
    }
}

// ───────────────────────────── Affichage ─────────────────────────────

/// `deletable` : la consultation est en cours et n'a jamais été facturée
/// (une facture, même annulée, doit garder sa consultation). `closing` : le
/// formulaire de clôture est déjà ouvert sous l'éditeur.
/// `fields` : rangement des champs selon la largeur de l'éditeur, et
/// `max_width` : sa largeur maximale (`Layout::editor_width`).
#[allow(clippy::too_many_arguments)]
pub fn view<'a>(
    c: &'static Colors,
    editor: &'a ConsultationEditor,
    deletable: bool,
    closing: bool,
    fields: FieldsMode,
    suggestions: Vec<Suggestion>,
    side_panel: bool,
) -> (
    Element<'a, EditorMessage>,
    Option<Element<'a, EditorMessage>>,
) {
    let consultation = &editor.consultation;
    let closed = editor.read_only();

    let kinds = Row::with_children(Kind::ALL.into_iter().map(|kind| {
        button(text(kind.label()).size(13))
            .padding([6, 10])
            .style(style::choice(c, consultation.kind == kind))
            .on_press_maybe((!closed).then_some(EditorMessage::KindPicked(kind)))
            .into()
    }))
    .spacing(6);

    let header = row![
        column![
            text(format!(
                "CONSULTATION DU {}",
                consultation.date.format("%d/%m/%Y · %H:%M")
            ))
            .size(12)
            .font(SEMIBOLD)
            .color(c.muted),
            text_input(
                "Motif de consultation (ex. lombalgie aiguë)",
                &consultation.reason
            )
            .on_input_maybe((!closed).then_some(EditorMessage::ReasonChanged))
            .on_submit(EditorMessage::ReasonSubmitted)
            .size(18)
            .padding([8, 10])
            .style(style::input(c)),
        ]
        .spacing(6)
        .width(Length::Fill),
        kinds,
    ]
    .spacing(16)
    .align_y(Alignment::End);

    let field = |f: TextField| field(c, editor, f, closed);

    // Les champs vont toujours par lignes (jamais en colonnes
    // indépendantes) : l'ordre de Tab suit ainsi l'ordre de lecture.
    use TextField::{Anamnesis, Conclusion, Diagnosis, Examination, Treatment};
    let rows: &[&[TextField]] = match fields {
        FieldsMode::Single => &[
            &[Anamnesis],
            &[Examination],
            &[Treatment],
            &[Diagnosis],
            &[Conclusion],
        ],
        FieldsMode::Paired => &[
            &[Anamnesis],
            &[Examination, Treatment],
            &[Diagnosis],
            &[Conclusion],
        ],
        FieldsMode::TwoColumns => &[
            &[Anamnesis, Examination],
            &[Treatment, Diagnosis],
            &[Conclusion],
        ],
    };
    let line = |fs: &[TextField]| -> Element<'a, EditorMessage> {
        Row::with_children(fs.iter().map(|&f| field(f)))
            .spacing(16)
            .into()
    };

    let mut top = Column::new().spacing(18).push(header);
    if let Some(banner) = template_banner(c, editor, suggestions, closed) {
        top = top.push(banner);
    }
    if let Some(panel) = flags_panel(c, editor, closed) {
        top = top.push(panel);
    }
    let mut body = Column::new().spacing(18);
    for fs in rows {
        body = body.push(line(fs));
    }
    let mut body = body.push(
        button(
            text(if editor.show_spheres {
                "▾ Questionnaire des sphères"
            } else {
                "▸ Questionnaire des sphères"
            })
            .font(SEMIBOLD)
            .color(c.accent_text),
        )
        .padding(0)
        .style(style::tab(c, true))
        .on_press(EditorMessage::ToggleSpheres),
    );

    if editor.show_spheres {
        // Les six sphères : deux par ligne, une seule si l'éditeur est étroit.
        let per_row = if fields == FieldsMode::Single { 1 } else { 2 };
        let rows = TextField::SPHERES.chunks(per_row).map(line);
        body = body.push(Column::with_children(rows).spacing(16));
    }

    // Les cartes « Drapeaux » et « Questionnaires » : à droite des champs
    // si la place le permet, sinon dessous.
    let cards = column![
        super::tests_card::view(c, editor, closed),
        super::flags_card::view(c, editor, closed),
        super::questionnaires_card::view(c, editor, closed),
    ]
    .spacing(16);
    // À droite : les cartes sont posées à côté de la consultation, hors de
    // son cadre (maquette A2) ; dessous : dans son cadre, sous les champs.
    let (body, aside) = if side_panel {
        (body, Some(cards.width(Length::Fixed(layout::SIDE_PANEL))))
    } else {
        (body.push(cards), None)
    };
    let consultation =
        container(column![top, body, footer(c, editor, deletable, closing)].spacing(22))
            .padding([20, 22])
            .width(Length::Fill)
            .style(style::card(c));
    // Les deux parties sont rendues séparément : le dossier glisse la
    // facturation sous la consultation, dans sa colonne (pas sous les cartes).
    (consultation.into(), aside.map(Element::from))
}

/// Sous le motif : les modèles proposés, ou le modèle déjà appliqué.
fn template_banner<'a>(
    c: &'static Colors,
    editor: &'a ConsultationEditor,
    suggestions: Vec<Suggestion>,
    closed: bool,
) -> Option<Element<'a, EditorMessage>> {
    if let Some(applied) = &editor.consultation.template {
        let mut line = row![
            container(
                text(format!("Modèle {}", applied.name))
                    .size(12)
                    .font(SEMIBOLD)
                    .color(c.accent_text),
            )
            .padding([3, 8])
            .style(style::tag(c, c.accent_soft)),
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        if let Some(notice) = editor.notice {
            line = line.push(text(notice).size(13).color(c.muted));
        }
        if !closed {
            line = line.push(space::horizontal()).push(
                button(text("Retirer le modèle").size(13).font(SEMIBOLD))
                    .padding([4, 10])
                    .style(style::secondary_button(c))
                    .on_press(EditorMessage::RemoveTemplate),
            );
        }
        return Some(line.into());
    }
    if suggestions.is_empty() {
        return None;
    }
    let lines = suggestions.into_iter().map(|s| {
        // `row!` accepte des `text` qui possèdent leur `String` : rien
        // n'emprunte la liste des suggestions, construite pour cet affichage.
        row![
            text("Modèle disponible :").size(13).color(c.accent_text),
            text(s.name).size(13).font(SEMIBOLD).color(c.accent_text),
            text(format!("(mot reconnu : « {} »)", s.keyword))
                .size(13)
                .color(c.accent_text),
            space::horizontal(),
            button(text("Ignorer").size(13).font(SEMIBOLD))
                .padding([4, 10])
                .style(style::tab(c, true))
                .on_press(EditorMessage::IgnoreTemplate(s.template_id)),
            button(text("Appliquer le modèle").size(13).font(SEMIBOLD))
                .padding([4, 12])
                .style(style::primary_button(c))
                .on_press(EditorMessage::ApplyTemplate(s.template_id)),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
    });
    Some(
        container(Column::with_children(lines).spacing(6))
            .padding([8, 12])
            .width(Length::Fill)
            .style(style::tag(c, c.accent_soft))
            .into(),
    )
}

/// Couleurs (texte, fond) d'un niveau de drapeau ou d'une conduite à tenir.
fn verdict_colors(c: &'static Colors, verdict: Verdict) -> (iced::Color, iced::Color) {
    match verdict {
        Verdict::Urgent => (c.danger, c.danger_soft),
        Verdict::Medical => (c.warning, c.warning_soft),
        Verdict::Clear => (c.accent_text, c.accent_soft),
        Verdict::Pending(_) => (c.muted, c.chip),
    }
}

fn level_colors(c: &'static Colors, level: Level) -> (iced::Color, iced::Color) {
    match level {
        Level::Urgent => (c.danger, c.danger_soft),
        Level::Medical => (c.warning, c.warning_soft),
    }
}

/// Le panneau « Drapeaux rouges » du modèle appliqué : les signes par
/// niveau, l'arbre de décision et la conduite à tenir. Absent si le modèle
/// n'a pas de drapeaux. Placé sous le motif (et non à droite) : il reste
/// lisible dans une fenêtre étroite et se lit avant de traiter.
fn flags_panel<'a>(
    c: &'static Colors,
    editor: &'a ConsultationEditor,
    closed: bool,
) -> Option<Element<'a, EditorMessage>> {
    let applied = editor.consultation.template.as_ref()?;
    if applied.flags.is_empty() {
        return None;
    }
    let verdict = template::verdict(&applied.flags, &applied.answers);
    let checked = applied
        .answers
        .iter()
        .filter(|a| **a != Answer::Unknown)
        .count();
    let (verdict_fg, verdict_bg) = verdict_colors(c, verdict);

    let mut header = row![
        button(
            text(if editor.flags_open {
                "▾ Drapeaux rouges"
            } else {
                "▸ Drapeaux rouges"
            })
            .font(SEMIBOLD)
            .color(c.text),
        )
        .padding(0)
        .style(style::tab(c, true))
        .on_press(EditorMessage::ToggleFlagsPanel),
        text(format!("{checked} / {} vérifiés", applied.flags.len()))
            .size(13)
            .color(c.muted),
        space::horizontal(),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    if !editor.flags_open {
        // Replié : la conduite à tenir reste visible.
        header = header.push(
            container(
                text(verdict.title())
                    .size(12)
                    .font(SEMIBOLD)
                    .color(verdict_fg),
            )
            .padding([3, 8])
            .style(style::tag(c, verdict_bg)),
        );
        return Some(panel_frame(c, header.into()));
    }

    let mut panel = Column::new().spacing(14).push(header);
    for level in Level::ALL {
        let (fg, bg) = level_colors(c, level);
        let mut group = Column::new().spacing(6).push(
            row![
                container(text(level.label()).size(12).font(SEMIBOLD).color(fg))
                    .padding([2, 8])
                    .style(style::tag(c, bg)),
                text(level.hint()).size(12).color(c.muted),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
        let mut any = false;
        for (i, flag) in applied.flags.iter().enumerate() {
            if flag.level != level {
                continue;
            }
            any = true;
            let answer = applied.answers.get(i).copied().unwrap_or_default();
            let no = button(text("Non").size(13))
                .padding([3, 12])
                .style(style::choice(c, answer == Answer::No))
                .on_press_maybe((!closed).then_some(EditorMessage::Answer(i, Answer::No)));
            let yes = button(text("Oui").size(13))
                .padding([3, 12])
                .on_press_maybe((!closed).then_some(EditorMessage::Answer(i, Answer::Yes)));
            let yes = if answer == Answer::Yes {
                yes.style(style::alert_button(c, true))
            } else {
                yes.style(style::choice(c, false))
            };
            group = group.push(
                row![
                    text(flag.label.clone())
                        .size(13)
                        .color(c.text)
                        .width(Length::Fill),
                    no,
                    yes
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        }
        if any {
            panel = panel.push(group);
        }
    }

    // L'arbre de décision : où le parcours s'arrête.
    let states = template::steps(&applied.flags, &applied.answers);
    let tree = STEPS
        .iter()
        .zip(states)
        .fold(Column::new().spacing(4), |tree, (label, state)| {
            let (mark, color) = match state {
                StepState::Passed => ("●", c.accent_text),
                // L'arrêt prend la couleur de la conduite (urgence ou avis).
                StepState::Stopped => ("●", verdict_fg),
                StepState::NotReached => ("○", c.muted),
            };
            let label = text(*label).size(13).color(match state {
                StepState::NotReached => c.muted,
                StepState::Passed => c.text,
                StepState::Stopped => verdict_fg,
            });
            let label = if state == StepState::Stopped {
                label.font(SEMIBOLD)
            } else {
                label
            };
            tree.push(
                row![text(mark).size(13).color(color), label]
                    .spacing(8)
                    .align_y(Alignment::Center),
            )
        });
    panel = panel.push(
        column![
            text("Arbre de décision")
                .size(12)
                .font(SEMIBOLD)
                .color(c.muted),
            tree
        ]
        .spacing(6),
    );

    let log = button(text("Consigner dans l'anamnèse").size(13).font(SEMIBOLD))
        .padding([6, 12])
        .style(style::secondary_button(c))
        .on_press_maybe(
            (!closed && !matches!(verdict, Verdict::Pending(_))).then_some(EditorMessage::LogFlags),
        );
    panel = panel.push(
        row![
            container(
                column![
                    text(verdict.title()).font(SEMIBOLD).color(verdict_fg),
                    text(verdict.advice()).size(13).color(verdict_fg),
                ]
                .spacing(2),
            )
            .padding([8, 12])
            .width(Length::Fill)
            .style(style::tag(c, verdict_bg)),
            log,
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    );
    Some(panel_frame(c, panel.into()))
}

/// Le cadre du panneau des drapeaux : un fond légèrement teinté.
fn panel_frame<'a>(
    c: &'static Colors,
    content: Element<'a, EditorMessage>,
) -> Element<'a, EditorMessage> {
    container(content)
        .padding([12, 14])
        .width(Length::Fill)
        .style(style::tag(c, c.surface_alt))
        .into()
}

/// L'identifiant du champ, pour lui rendre le focus (`operation::focus`).
pub fn field_id(field: TextField) -> iced::widget::Id {
    iced::widget::Id::from(format!("consultation-{}", field.label()))
}

/// Un champ texte multi-ligne avec son libellé.
fn field<'a>(
    c: &'static Colors,
    editor: &'a ConsultationEditor,
    field: TextField,
    closed: bool,
) -> Element<'a, EditorMessage> {
    let placeholder = if closed { "—" } else { "…" };
    let mut label = row![
        text(field.label()).size(13).font(SEMIBOLD).color(c.text),
        space::horizontal(),
    ]
    .align_y(Alignment::Center);
    if field == TextField::Examination && !closed {
        label = label.push(text("« / » pour noter un test").size(11).color(c.muted));
    }
    // La liste n'intercepte Entrée et les flèches que si elle propose quelque
    // chose : sinon (« /zzz »), Entrée reste un retour à la ligne.
    let command_open = field == TextField::Examination
        && editor
            .command
            .as_ref()
            .is_some_and(|s| s.complete || !s.matches.is_empty());
    let zone = text_area(
        c,
        &editor.contents[field as usize],
        Some(field_id(field)),
        move |action| EditorMessage::Edit(field, action),
    )
    .placeholder(placeholder)
    .min_height(72)
    .padding(10)
    // Liste « / » ouverte : Entrée, ↑, ↓ et Échap la pilotent ; sinon
    // l'éditeur se comporte comme d'habitude.
    .key_binding(move |press| {
        use iced::keyboard::{Key, key::Named};
        use text_editor::Binding;
        if command_open {
            let key = match press.key {
                Key::Named(Named::Enter) => Some(CommandKey::Accept),
                Key::Named(Named::ArrowUp) => Some(CommandKey::Up),
                Key::Named(Named::ArrowDown) => Some(CommandKey::Down),
                Key::Named(Named::Escape) => Some(CommandKey::Close),
                _ => None,
            };
            if let Some(key) = key {
                return Some(Binding::Custom(EditorMessage::Command(key)));
            }
        }
        Binding::from_key_press(press)
    });
    let mut col = column![label, zone].spacing(6).width(Length::Fill);
    if field == TextField::Examination
        && let Some(state) = &editor.command
    {
        col = col.push(command_strip(c, editor.clinical(), state));
    }
    col.into()
}

/// Le bandeau de la saisie « / », sous l'examen : les tests qui
/// correspondent, et l'aide.
fn command_strip<'a>(
    c: &'static Colors,
    exam: &ClinicalExam,
    state: &CommandState,
) -> Element<'a, EditorMessage> {
    let mut list = Column::new().spacing(2);
    if state.matches.is_empty() {
        list = list.push(text("Aucun test ne correspond").size(13).color(c.muted));
    }
    for (i, target) in state.matches.iter().enumerate() {
        let (name, detail, noted) = match target {
            command::Target::Test(t) => {
                let region = clinical::catalogue::region(t.region).map_or("", |r| r.label);
                let stats = t.accuracy.map_or("Se · Sp : —".to_string(), |a| {
                    format!("Se {:.2} · Sp {:.2}", a.se, a.sp).replace("0.", ".")
                });
                (t.name, format!("{region} · {stats}"), exam.is_noted(t.code))
            }
            command::Target::Group(h) => (
                h.name,
                format!(
                    "{} tests d'un coup : un signe par test (+ − ? .)",
                    h.tests.len()
                ),
                false,
            ),
        };
        let mut line = row![
            text(name).size(13).font(SEMIBOLD).color(c.text),
            text(detail).size(12).color(c.muted),
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        if noted {
            line = line.push(text("déjà noté").size(11).color(c.accent_text));
        }
        list = list.push(
            button(line)
                .padding([4, 8])
                .width(Length::Fill)
                .style(style::choice(c, i == state.selected))
                .on_press(EditorMessage::CommandPick(i)),
        );
    }
    let hint = if state.complete {
        "Entrée : noter · Échap : fermer"
    } else {
        "Entrée : compléter le nom · ↑ ↓ : choisir · puis + − ?, d g b (côté), ! (douleur \
         reproduite), texte libre · Échap : fermer"
    };
    container(column![list, text(hint).size(11).color(c.muted)].spacing(6))
        .padding([8, 10])
        .width(Length::Fill)
        .style(style::popover(c))
        .into()
}

fn footer<'a>(
    c: &'static Colors,
    editor: &'a ConsultationEditor,
    deletable: bool,
    closing: bool,
) -> Element<'a, EditorMessage> {
    let status = match (editor.dirty, editor.last_saved) {
        (true, _) => "Modifications en cours…".to_string(),
        (false, Some(time)) => format!("✓ Enregistré à {}", time.format("%H:%M:%S")),
        (false, None) => "✓ Enregistré".to_string(),
    };

    let action = if editor.editing {
        row![
            text("Édition en cours").font(SEMIBOLD).color(c.muted),
            button(text("Fin de l'édition").font(SEMIBOLD))
                .padding([10, 18])
                .style(style::primary_button(c))
                .on_press(EditorMessage::EndEdit),
        ]
        .spacing(12)
        .align_y(Alignment::Center)
    } else if editor.consultation.is_closed() {
        row![
            text("Consultation clôturée").font(SEMIBOLD).color(c.muted),
            button(text("Éditer la consultation").font(SEMIBOLD))
                .padding([10, 16])
                .style(style::secondary_button(c))
                .on_press(EditorMessage::StartEdit),
        ]
        .spacing(12)
        .align_y(Alignment::Center)
    } else if deletable && editor.confirm_delete {
        row![
            text("Supprimer définitivement cette consultation ?")
                .font(SEMIBOLD)
                .color(c.danger),
            button(text("Annuler").font(SEMIBOLD))
                .padding([10, 16])
                .style(style::secondary_button(c))
                .on_press(EditorMessage::AbortDelete),
            button(text("Supprimer").font(SEMIBOLD))
                .padding([10, 16])
                .style(style::alert_button(c, true))
                .on_press(EditorMessage::Delete),
        ]
        .spacing(12)
        .align_y(Alignment::Center)
    } else {
        let mut actions = row![].spacing(12).align_y(Alignment::Center);
        if deletable {
            actions = actions.push(
                button(text("Supprimer…").font(SEMIBOLD))
                    .padding([10, 16])
                    .style(style::alert_button(c, false))
                    .on_press(EditorMessage::AskDelete),
            );
        }
        actions.push(
            button(text("Clôturer la consultation").font(SEMIBOLD))
                .padding([10, 18])
                .style(style::primary_button(c))
                // Déjà ouvert : le formulaire est juste en dessous.
                .on_press_maybe((!closing).then_some(EditorMessage::Close)),
        )
    };

    row![
        text(status).size(13).color(c.muted),
        space::horizontal(),
        action
    ]
    .align_y(Alignment::Center)
    .into()
}

/// La colonne chronologique des consultations du patient.
pub fn timeline<'a, M: Clone + 'a>(
    c: &'static Colors,
    consultations: &'a [Consultation],
    open: Option<i64>,
    on_new: M,
    on_select: impl Fn(i64) -> M,
    // Nom du praticien à afficher (quand ce n'est pas le praticien connecté :
    // les dossiers étant partagés, on voit qui a reçu le patient).
    author: impl Fn(&Consultation) -> Option<String>,
) -> Element<'a, M> {
    let items = consultations.iter().filter_map(|consultation| {
        // `?` dans une closure de `filter_map` : saute les entrées sans id.
        let id = consultation.id?;
        let reason = if consultation.reason.trim().is_empty() {
            "Sans motif".to_string()
        } else {
            consultation.reason.clone()
        };
        let mut line = row![
            text(consultation.date.format("%d/%m/%Y").to_string())
                .font(SEMIBOLD)
                .color(c.text)
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        if !consultation.is_closed() {
            line = line.push(
                container(
                    text("En cours")
                        .size(11)
                        .font(SEMIBOLD)
                        .color(c.accent_text),
                )
                .padding([2, 6])
                .style(style::tag(c, c.accent_soft)),
            );
        }
        let mut details = column![line, text(reason).size(13).color(c.muted)].spacing(2);
        if let Some(name) = author(consultation) {
            details = details.push(text(format!("par {name}")).size(12).color(c.muted));
        }
        Some(
            button(details)
                .width(Length::Fill)
                .padding([10, 12])
                .style(style::list_item(c, open == Some(id)))
                .on_press(on_select(id))
                .into(),
        )
    });

    column![
        button(text("+ Nouvelle consultation").font(SEMIBOLD))
            .width(Length::Fill)
            .padding([10, 14])
            .style(style::primary_button(c))
            .on_press(on_new),
        Column::with_children(items).spacing(4),
    ]
    .spacing(14)
    .width(layout::SESSIONS_COLUMN)
    .into()
}

/// Une séance du sélecteur des séances repliées.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionChoice {
    pub id: i64,
    label: String,
}

impl std::fmt::Display for SessionChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// Les séances repliées (fenêtre trop étroite pour la colonne) : un menu
/// des séances et « + Nouvelle consultation », au-dessus de l'éditeur. Mêmes
/// informations et mêmes messages que `timeline`.
pub fn sessions_bar<'a, M: Clone + 'a>(
    c: &'static Colors,
    consultations: &'a [Consultation],
    open: Option<i64>,
    on_new: M,
    on_select: impl Fn(i64) -> M + 'a,
    author: impl Fn(&Consultation) -> Option<String>,
) -> Element<'a, M> {
    let choices: Vec<SessionChoice> = consultations
        .iter()
        .filter_map(|consultation| {
            let id = consultation.id?;
            let mut label = format!(
                "{} · {}",
                consultation.date.format("%d/%m/%Y"),
                if consultation.reason.trim().is_empty() {
                    "Sans motif"
                } else {
                    consultation.reason.trim()
                }
            );
            if !consultation.is_closed() {
                label.push_str(" · En cours");
            }
            if let Some(name) = author(consultation) {
                label.push_str(&format!(" · par {name}"));
            }
            Some(SessionChoice { id, label })
        })
        .collect();
    let current = choices.iter().find(|s| Some(s.id) == open).cloned();
    let count = choices.len();

    row![
        pick_list(choices, current, move |s: SessionChoice| on_select(s.id))
            .placeholder("Choisir une séance")
            .padding([8, 12])
            .width(Length::Fill)
            .style(style::dropdown(c))
            .menu_style(style::dropdown_menu(c)),
        text(match count {
            0 | 1 => format!("{count} séance"),
            n => format!("{n} séances"),
        })
        .size(13)
        .color(c.muted),
        button(text("+ Nouvelle consultation").font(SEMIBOLD))
            .padding([10, 14])
            .style(style::primary_button(c))
            .on_press(on_new),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .into()
}

/// Rien à afficher : aucune consultation pour ce patient.
pub fn empty<'a, M: 'a>(c: &'static Colors) -> Element<'a, M> {
    container(
        column![
            text("Aucune consultation")
                .size(16)
                .font(BOLD)
                .color(c.text),
            text("Créez la première avec « Nouvelle consultation ».").color(c.muted),
        ]
        .spacing(6),
    )
    .padding([20, 22])
    .width(Length::Fill)
    .style(style::card(c))
    .into()
}
