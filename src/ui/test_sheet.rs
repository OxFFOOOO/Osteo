//! La fiche d'un test clinique (spec 010, US3) : comment le réaliser, quand
//! il est positif, ce que son résultat change, et la saisie complète
//! (résultat, côté, douleur reproduite, note).
//!
//! La fiche ne touche pas la consultation : « Noter » renvoie le résultat à
//! l'application, qui le transmet à l'éditeur.

use iced::widget::{Column, Row, button, checkbox, column, container, row, text, text_input};
use iced::{Alignment, Element, Length};

use super::style;
use crate::model::clinical::catalogue::{self, ClinicalTest, HypothesisKind};
use crate::model::clinical::{ClinicalExam, Outcome, Side, TestResult, clean_note, reasoning};
use crate::theme::{BOLD, Colors, SEMIBOLD};

/// Largeur à partir de laquelle les deux colonnes sont côte à côte.
const TWO_COLUMNS_FROM: f32 = 1000.0;

#[derive(Debug, Clone)]
pub enum SheetMessage {
    Outcome(Outcome),
    /// Bascule un côté (D, G) : les deux cochés = « D et G ».
    Side(Side),
    Pain(bool),
    Note(String),
    Save,
    Cancel,
}

/// Ce que l'application doit faire après un message.
#[derive(Debug, Clone, PartialEq)]
pub enum SheetAction {
    None,
    Close,
    Save(TestResult),
}

pub struct TestSheet {
    pub test: &'static ClinicalTest,
    outcome: Option<Outcome>,
    right: bool,
    left: bool,
    pain: bool,
    note: String,
    /// Consultation en lecture seule : on consulte la fiche sans noter.
    read_only: bool,
}

impl TestSheet {
    /// Ouvre la fiche, pré-remplie avec le résultat déjà noté s'il est seul.
    pub fn open(code: &str, exam: &ClinicalExam, read_only: bool) -> Option<Self> {
        let test = catalogue::test(code)?;
        let existing: Vec<&TestResult> = exam.results_of(code).collect();
        let mut sheet = Self {
            test,
            outcome: None,
            right: false,
            left: false,
            pain: false,
            note: String::new(),
            read_only,
        };
        if let [only] = existing.as_slice() {
            sheet.outcome = Some(only.outcome);
            sheet.right = matches!(only.side, Side::Right | Side::Both);
            sheet.left = matches!(only.side, Side::Left | Side::Both);
            sheet.pain = only.reproduces_pain;
            sheet.note = only.note.clone();
        }
        Some(sheet)
    }

    fn side(&self) -> Side {
        match (self.right, self.left) {
            (true, true) => Side::Both,
            (true, false) => Side::Right,
            (false, true) => Side::Left,
            (false, false) => Side::None,
        }
    }

    pub fn update(&mut self, message: SheetMessage) -> SheetAction {
        match message {
            SheetMessage::Outcome(o) => {
                self.outcome = if self.outcome == Some(o) {
                    None
                } else {
                    Some(o)
                };
            }
            SheetMessage::Side(Side::Right) => self.right = !self.right,
            SheetMessage::Side(Side::Left) => self.left = !self.left,
            SheetMessage::Side(_) => {}
            SheetMessage::Pain(on) => self.pain = on,
            SheetMessage::Note(note) => self.note = note,
            SheetMessage::Cancel => return SheetAction::Close,
            SheetMessage::Save => {
                let (Some(outcome), false) = (self.outcome, self.read_only) else {
                    return SheetAction::None;
                };
                let side = if self.test.bilateral {
                    self.side()
                } else {
                    Side::None
                };
                let mut result = TestResult::new(self.test.code, outcome, side);
                result.reproduces_pain = self.pain;
                result.note = clean_note(&self.note);
                return SheetAction::Save(result);
            }
        }
        SheetAction::None
    }
}

fn section<'a, M: 'a>(c: &'static Colors, label: &'static str) -> Element<'a, M> {
    text(label).size(11).font(SEMIBOLD).color(c.muted).into()
}

/// Une tuile chiffrée (Se, Sp, LR+, LR−).
fn tile<'a, M: 'a>(c: &'static Colors, value: String, label: &'static str) -> Element<'a, M> {
    container(
        column![
            text(value).size(20).font(BOLD).color(c.text),
            text(label).size(11).color(c.muted),
        ]
        .align_x(Alignment::Center)
        .spacing(2),
    )
    .padding([8, 4])
    .width(Length::Fill)
    .style(style::verdict_box(c, c.surface, c.border))
    .into()
}

fn decimal(x: f64, digits: usize) -> String {
    format!("{x:.digits$}").replace('.', ",")
}

pub fn view<'a>(
    c: &'static Colors,
    sheet: &'a TestSheet,
    exam: &'a ClinicalExam,
    window: iced::Size,
) -> Element<'a, SheetMessage> {
    let t = sheet.test;
    let region = catalogue::region(t.region).map_or("", |r| r.label);
    let mut subtitle = vec![region.to_string()];
    if !t.group.is_empty() {
        subtitle.push(t.group.to_string());
    }
    if !t.detail.is_empty() {
        subtitle.push(t.detail.to_string());
    }
    if !t.aliases.is_empty() {
        subtitle.push(format!("aussi : {}", t.aliases.join(", ")));
    }
    let mut title = Row::new().spacing(8).align_y(Alignment::Center).push(
        column![
            text(t.name).size(20).font(BOLD).color(c.text),
            text(subtitle.join(" · ")).size(12).color(c.muted),
        ]
        .spacing(2)
        .width(Length::Fill),
    );
    let hypotheses: Vec<_> = catalogue::HYPOTHESES
        .iter()
        .filter(|h| h.tests.contains(&t.code))
        .collect();
    for h in &hypotheses {
        title = title.push(
            container(text(h.name).size(12).font(SEMIBOLD).color(c.accent_text))
                .padding([3, 10])
                .style(style::tag(c, c.accent_soft)),
        );
    }

    // Comment le faire.
    let mut how = Column::new()
        .spacing(8)
        .push(section(c, "COMMENT LE FAIRE"));
    for (i, step) in t.steps.iter().enumerate() {
        how = how.push(
            row![
                text(format!("{}.", i + 1))
                    .size(14)
                    .font(SEMIBOLD)
                    .color(c.muted)
                    .width(20),
                text(*step).size(14).color(c.text).width(Length::Fill),
            ]
            .spacing(4),
        );
    }
    how = how.push(
        container(
            row![
                text("Positif si ").size(14).font(SEMIBOLD).color(c.text),
                text(t.positive_if)
                    .size(14)
                    .color(c.text)
                    .width(Length::Fill),
            ]
            .wrap(),
        )
        .padding([10, 12])
        .width(Length::Fill)
        .style(style::verdict_box(c, c.surface_alt, c.border)),
    );

    // Ce que le résultat change.
    let mut change = Column::new()
        .spacing(8)
        .push(section(c, "CE QUE LE RÉSULTAT CHANGE"));
    match t.accuracy {
        None => {
            change = change.push(
                text(if t.is_graded() {
                    "Élément de l'examen neurologique : il se cote dans le tableau des racines."
                } else {
                    "Pas de valeur diagnostique connue de façon fiable pour ce test."
                })
                .size(14)
                .color(c.muted),
            );
        }
        Some(a) => {
            change = change.push(
                row![
                    tile(c, decimal(a.se, 2), "sensibilité"),
                    tile(c, decimal(a.sp, 2), "spécificité"),
                    tile(c, decimal(a.lr_pos(), 1), "LR+"),
                    tile(c, decimal(a.lr_neg(), 2), "LR−"),
                ]
                .spacing(8),
            );
            for h in &hypotheses {
                match h.kind {
                    HypothesisKind::Probability { .. } => {
                        if let Some((before, pos, neg)) = reasoning::effect_of(exam, h, t.code) {
                            let band = |label: &'static str, after: f64, fg, bg| {
                                container(
                                    row![
                                        text(label).size(14).font(SEMIBOLD).color(fg).width(70),
                                        text(format!(
                                            "{} → {} : {}",
                                            reasoning::format_pct(before),
                                            reasoning::format_pct(after),
                                            h.name.to_lowercase()
                                        ))
                                        .size(14)
                                        .color(c.text),
                                    ]
                                    .spacing(8),
                                )
                                .padding([8, 12])
                                .width(Length::Fill)
                                .style(style::verdict_box(c, bg, bg))
                            };
                            change = change
                                .push(band("Positif", pos, c.warning, c.warning_soft))
                                .push(band("Négatif", neg, c.success, c.success_soft));
                        }
                    }
                    HypothesisKind::AtLeast { note, .. } => {
                        change = change.push(text(note).size(13).color(c.text));
                    }
                }
            }
            change = change.push(
                text(format!(
                    "Source : {} — valeur à vérifier. Le calcul part de l'état actuel des \
                     autres tests et suppose des tests indépendants : indicatif.",
                    a.source
                ))
                .size(12)
                .color(c.muted),
            );
        }
    }

    let columns: Element<'a, SheetMessage> = if window.width >= TWO_COLUMNS_FROM {
        row![
            how.width(Length::FillPortion(1)),
            change.width(Length::FillPortion(1))
        ]
        .spacing(24)
        .into()
    } else {
        column![how, change].spacing(20).into()
    };
    let body = column![title, columns].spacing(18);

    // La saisie.
    let actions: Element<'a, SheetMessage> = if sheet.read_only || t.is_graded() {
        row![
            container(text("")).width(Length::Fill),
            button(text("Fermer").font(SEMIBOLD))
                .padding([8, 14])
                .style(style::secondary_button(c))
                .on_press(SheetMessage::Cancel),
        ]
        .into()
    } else {
        let choice = |label: &'static str, o: Outcome| {
            button(text(label).font(SEMIBOLD))
                .padding([6, 12])
                .style(style::choice(c, sheet.outcome == Some(o)))
                .on_press(SheetMessage::Outcome(o))
        };
        let mut line = Row::new().spacing(14).align_y(Alignment::Center).push(
            row![
                text("Résultat").size(12).font(SEMIBOLD).color(c.text),
                choice("− Négatif", Outcome::Negative),
                choice("+ Positif", Outcome::Positive),
                choice("? Non concluant", Outcome::Inconclusive),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
        if t.bilateral {
            let side = |label: &'static str, s: Side, on: bool| {
                button(text(label).font(SEMIBOLD))
                    .padding([6, 12])
                    .style(style::choice(c, on))
                    .on_press(SheetMessage::Side(s))
            };
            line = line.push(
                row![
                    text("Côté").size(12).font(SEMIBOLD).color(c.text),
                    side("D", Side::Right, sheet.right),
                    side("G", Side::Left, sheet.left),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        }
        line = line.push(
            checkbox(sheet.pain)
                .label("Reproduit sa douleur")
                .size(16)
                .text_size(13)
                .on_toggle(SheetMessage::Pain),
        );
        let note = row![
            text("Note").size(12).font(SEMIBOLD).color(c.text),
            text_input("à 40°, soulagé au relâchement…", &sheet.note)
                .size(13)
                .padding([6, 8])
                .style(style::input(c))
                .on_input(SheetMessage::Note)
                .on_submit(SheetMessage::Save),
            button(text("Annuler").font(SEMIBOLD))
                .padding([8, 14])
                .style(style::secondary_button(c))
                .on_press(SheetMessage::Cancel),
            button(text("Noter · Entrée").font(SEMIBOLD))
                .padding([8, 14])
                .style(style::primary_button(c))
                .on_press_maybe(sheet.outcome.is_some().then_some(SheetMessage::Save)),
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        column![line.wrap().vertical_spacing(8), note]
            .spacing(12)
            .into()
    };

    super::modal(c, body, actions, 980.0, window.height)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pre_rempli_et_noter() {
        let mut exam = ClinicalExam::default();
        exam.record("slump", Outcome::Positive, Side::Right);
        let mut sheet = TestSheet::open("slump", &exam, false).unwrap();
        assert_eq!(
            (sheet.outcome, sheet.right, sheet.left),
            (Some(Outcome::Positive), true, false)
        );
        sheet.update(SheetMessage::Side(Side::Left));
        sheet.update(SheetMessage::Pain(true));
        sheet.update(SheetMessage::Note("soulagé au relâchement cervical".into()));
        let SheetAction::Save(r) = sheet.update(SheetMessage::Save) else {
            panic!()
        };
        assert_eq!(r.side, Side::Both);
        assert!(r.reproduces_pain);
        assert_eq!(r.note, "soulagé au relâchement cervical");
    }

    #[test]
    fn sans_resultat_rien_n_est_note() {
        let exam = ClinicalExam::default();
        let mut sheet = TestSheet::open("spurling", &exam, false).unwrap();
        assert_eq!(sheet.update(SheetMessage::Save), SheetAction::None);
        // Un test sans côté ignore D / G.
        let mut sheet = TestSheet::open("si-distraction", &exam, false).unwrap();
        sheet.update(SheetMessage::Side(Side::Right));
        sheet.update(SheetMessage::Outcome(Outcome::Inconclusive));
        let SheetAction::Save(r) = sheet.update(SheetMessage::Save) else {
            panic!()
        };
        assert_eq!((r.side, r.outcome), (Side::None, Outcome::Inconclusive));
        // En lecture seule : rien.
        let mut sheet = TestSheet::open("slump", &exam, true).unwrap();
        sheet.update(SheetMessage::Outcome(Outcome::Positive));
        assert_eq!(sheet.update(SheetMessage::Save), SheetAction::None);
        assert!(TestSheet::open("inconnu", &exam, false).is_none());
    }
}
