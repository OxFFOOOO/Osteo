//! La carte « Drapeaux » de l'éditeur de consultation : le rouge (drapeaux
//! du modèle appliqué, ou liste générale) puis les quatre couleurs
//! psychosociales, avec leurs signes à cocher et « Rien de notable ».

use iced::widget::{Column, Row, button, checkbox, column, container, row, space, text};
use iced::{Alignment, Element, Length};

use super::consultation_editor::{ConsultationEditor, EditorMessage};
use super::reveal::{Anchor, reveal};
use super::{hline, style};
use crate::model::flags::{ColorState, FlagColor, RED_HINT, RED_SIGNS};
use crate::model::questionnaire::by_code;
use crate::model::template::{self, Answer, AppliedTemplate, Level, STEPS, StepState, Verdict};
use crate::theme::{Colors, FlagDot, SEMIBOLD};

/// La pastille d'une couleur.
pub fn dot<'a, M: 'a>(c: &'static Colors, which: FlagDot, size: f32) -> Element<'a, M> {
    container(text(""))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(style::dot(c, c.flag_dot(which)))
        .into()
}

/// La pastille d'une couleur psychosociale.
pub fn color_dot(color: FlagColor) -> FlagDot {
    match color {
        FlagColor::Orange => FlagDot::Orange,
        FlagColor::Jaune => FlagDot::Yellow,
        FlagColor::Bleu => FlagDot::Blue,
        FlagColor::Noir => FlagDot::Black,
    }
}

pub fn view<'a>(
    c: &'static Colors,
    editor: &'a ConsultationEditor,
    closed: bool,
) -> Element<'a, EditorMessage> {
    let review = editor.flags();

    let header = row![
        text("Drapeaux").font(SEMIBOLD).color(c.text),
        space::horizontal(),
        text(format!(
            "{} / 5 couleurs examinées",
            editor.colors_examined()
        ))
        .size(12)
        .color(c.muted),
    ]
    .align_y(Alignment::Center);

    // Le résumé : une pastille par couleur et son état.
    let alert = template::red_alert(editor.applied_template(), review);
    let (red_label, red_hit) = match (template::with_flags(editor.applied_template()), alert) {
        (_, Some(_)) => ("!".to_string(), true),
        (Some(t), None) => match template::verdict(&t.flags, &t.answers) {
            Verdict::Pending(_) => (format!("{}/{}", answered(t), t.flags.len()), false),
            _ => ("0".to_string(), false),
        },
        (None, None) => match review.red_state() {
            ColorState::Unexamined => ("–".to_string(), false),
            ColorState::Nothing => ("0".to_string(), false),
            ColorState::Checked(n) => (n.to_string(), true),
        },
    };
    let mut summary = Row::new()
        .spacing(6)
        .push(chip(c, FlagDot::Red, red_label, red_hit));
    for color in FlagColor::ALL {
        let (label, hit) = match review.state(color) {
            ColorState::Unexamined => ("–".to_string(), false),
            ColorState::Nothing => ("0".to_string(), false),
            ColorState::Checked(n) => (n.to_string(), true),
        };
        summary = summary.push(chip(c, color_dot(color), label, hit));
    }

    // Un filet entre chaque couleur, comme sur la maquette.
    let mut card = Column::new()
        .spacing(12)
        .push(header)
        .push(summary.wrap())
        .push(hline(c))
        .push(red_group(c, editor, closed));
    for color in FlagColor::ALL {
        card = card
            .push(hline(c))
            .push(color_group(c, editor, color, closed));
    }
    card = card.push(hline(c));
    card = card.push(
        button(text("Consigner dans l'anamnèse").size(13).font(SEMIBOLD))
            .padding([6, 12])
            .style(style::secondary_button(c))
            .on_press_maybe((!closed).then_some(EditorMessage::LogFlags)),
    );
    if !editor.red_examined() {
        card = card.push(
            text("Drapeaux rouges à vérifier avant de les consigner.")
                .size(12)
                .color(c.muted),
        );
    }
    container(frame(c, card.into())).id(CARD_ID).into()
}

/// L'identifiant de la carte, pour l'amener à l'écran depuis l'alerte.
pub const CARD_ID: &str = "carte-drapeaux";

/// Le nombre de drapeaux du modèle qui ont une réponse.
fn answered(t: &AppliedTemplate) -> usize {
    t.answers.iter().filter(|a| **a != Answer::Unknown).count()
}

/// Couleurs (texte, fond) d'une conduite à tenir.
pub fn verdict_colors(c: &'static Colors, verdict: Verdict) -> (iced::Color, iced::Color) {
    match verdict {
        Verdict::Urgent => (c.danger, c.danger_soft),
        Verdict::Medical => (c.warning, c.warning_soft),
        Verdict::Clear => (c.accent_text, c.accent_soft),
        Verdict::Pending(_) => (c.muted, c.chip),
    }
}

/// Couleurs (texte, fond) d'un niveau de drapeau.
fn level_colors(c: &'static Colors, level: Level) -> (iced::Color, iced::Color) {
    match level {
        Level::Urgent => (c.danger, c.danger_soft),
        Level::Medical => (c.warning, c.warning_soft),
    }
}

/// Le cadre commun aux cartes de la colonne : une carte bordée, comme la
/// consultation.
pub fn frame<'a>(
    c: &'static Colors,
    content: Element<'a, EditorMessage>,
) -> Element<'a, EditorMessage> {
    container(content)
        .padding([16, 18])
        .width(Length::Fill)
        .style(style::card(c))
        .into()
}

/// Une pastille du résumé : « ● 2 ».
fn chip<'a>(
    c: &'static Colors,
    which: FlagDot,
    label: String,
    hit: bool,
) -> Element<'a, EditorMessage> {
    let label = text(label)
        .size(12)
        .color(if hit { c.text } else { c.muted });
    let label = if hit { label.font(SEMIBOLD) } else { label };
    container(
        row![dot(c, which, 10.0), label]
            .spacing(5)
            .align_y(Alignment::Center),
    )
    .padding([2, 8])
    .style(style::tag(c, c.chip))
    .into()
}

/// Au-delà, un sous-titre ne tiendrait pas sur une ligne dans la colonne.
const SUBTITLE_MAX: usize = 24;

/// Marge du contenu d'un groupe déplié : aligné après la pastille, et
/// séparé de l'en-tête. L'écart est dans le contenu (et non un espacement
/// de colonne) pour se replier avec lui, sans saut à la fin.
const BODY_PADDING: iced::Padding = iced::Padding {
    top: 6.0,
    right: 0.0,
    bottom: 0.0,
    left: 19.0,
};

/// L'en-tête cliquable d'un groupe : pastille, nom, sous-titre, état.
#[allow(clippy::too_many_arguments)]
fn group_header<'a>(
    c: &'static Colors,
    which: FlagDot,
    name: &'static str,
    subtitle: &'static str,
    state: String,
    state_color: iced::Color,
    key: &'static str,
    open: bool,
) -> Element<'a, EditorMessage> {
    // Le sous-titre n'est affiché que s'il tient sur la ligne à côté du nom
    // et de l'état ; sinon, il est omis plutôt que de passer à la ligne.
    let subtitle = if subtitle.chars().count() <= SUBTITLE_MAX {
        subtitle
    } else {
        ""
    };
    button(
        row![
            text(if open { "▾" } else { "▸" }).size(12).color(c.muted),
            dot(c, which, 11.0),
            text(name).size(13).font(SEMIBOLD).color(c.text),
            text(subtitle)
                .size(12)
                .color(c.muted)
                .wrapping(text::Wrapping::None)
                .width(Length::Fill),
            text(state).size(12).color(state_color),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding(0)
    .width(Length::Fill)
    .style(style::tab(c, true))
    .on_press(EditorMessage::PsyGroup(key))
    .into()
}

/// Le rouge : les drapeaux du modèle appliqué, ou la liste générale.
fn red_group<'a>(
    c: &'static Colors,
    editor: &'a ConsultationEditor,
    closed: bool,
) -> Element<'a, EditorMessage> {
    let review = editor.flags();
    let open = editor.group_open("rouge");
    let shown = editor.group_progress("rouge");
    let applied = template::with_flags(editor.applied_template());
    let alert = template::red_alert(editor.applied_template(), review);
    let red = review.red_state();
    let (state, state_color) = match (applied, alert, red) {
        (_, Some(Verdict::Urgent), _) => ("urgence".to_string(), c.danger),
        (Some(_), Some(_), _) => ("avis médical".to_string(), c.warning),
        (Some(t), None, _) => match template::verdict(&t.flags, &t.answers) {
            Verdict::Pending(_) => (
                format!("{} / {} vérifiés", answered(t), t.flags.len()),
                c.muted,
            ),
            _ => ("aucun drapeau rouge".to_string(), c.accent_text),
        },
        (None, _, ColorState::Unexamined) => ("à examiner".to_string(), c.muted),
        (None, _, ColorState::Nothing) => ("rien de notable".to_string(), c.accent_text),
        (None, _, ColorState::Checked(1)) => ("1 présent".to_string(), c.danger),
        (None, _, ColorState::Checked(n)) => (format!("{n} présents"), c.danger),
    };
    let mut group = Column::new().push(group_header(
        c,
        FlagDot::Red,
        "Rouge",
        "pathologie grave",
        state,
        state_color,
        "rouge",
        open,
    ));
    // Replié (et fini de se replier) : l'en-tête seul.
    if shown <= 0.0 {
        return group.into();
    }
    let body = match applied {
        Some(t) => template_flags(c, t, review, closed),
        None => general_flags(c, review, closed),
    };
    group = group.push(reveal(body.padding(BODY_PADDING), shown, Anchor::Top));
    group.into()
}

/// Les drapeaux du modèle : signes par niveau (Non / Oui), arbre de
/// décision, conduite à tenir ; puis les signes généraux déjà cochés.
fn template_flags<'a>(
    c: &'static Colors,
    t: &'a AppliedTemplate,
    review: &'a crate::model::flags::FlagReview,
    closed: bool,
) -> Column<'a, EditorMessage> {
    let verdict = template::verdict(&t.flags, &t.answers);
    let shown_verdict = template::red_alert(Some(t), review).unwrap_or(verdict);
    let (verdict_fg, verdict_bg) = verdict_colors(c, shown_verdict);
    let mut items = Column::new()
        .spacing(12)
        .push(text(format!("Modèle {}", t.name)).size(12).color(c.muted));
    for level in Level::ALL {
        let (fg, bg) = level_colors(c, level);
        let mut lines = Column::new().spacing(6).push(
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
        for (i, flag) in t.flags.iter().enumerate() {
            if flag.level != level {
                continue;
            }
            any = true;
            let answer = t.answers.get(i).copied().unwrap_or_default();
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
            lines = lines.push(
                row![
                    text(flag.label.as_str())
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
            items = items.push(lines);
        }
    }

    // L'arbre de décision : où le parcours s'arrête.
    let states = template::steps(&t.flags, &t.answers);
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
    items = items.push(tree);
    items = items.push(
        container(
            column![
                text(shown_verdict.title()).font(SEMIBOLD).color(verdict_fg),
                text(shown_verdict.advice()).size(13).color(verdict_fg),
            ]
            .spacing(2),
        )
        .padding([8, 12])
        .width(Length::Fill)
        .style(style::tag(c, verdict_bg)),
    );

    // Des signes généraux cochés avant d'appliquer le modèle : un signe
    // d'alerte relevé ne doit pas disparaître de l'écran.
    if !review.red.is_empty() {
        let mut general = Column::new().spacing(4).push(
            text("Signes généraux déjà cochés")
                .size(12)
                .font(SEMIBOLD)
                .color(c.muted),
        );
        for sign in RED_SIGNS.iter().filter(|s| review.red.contains(s.code)) {
            general = general.push(sign_box(c, sign.code, sign.label, None, true, closed));
        }
        items = items.push(general);
    }
    items
}

/// La liste rouge générale (sans modèle à drapeaux).
fn general_flags<'a>(
    c: &'static Colors,
    review: &'a crate::model::flags::FlagReview,
    closed: bool,
) -> Column<'a, EditorMessage> {
    let mut items = Column::new()
        .spacing(4)
        .push(text(RED_HINT).size(12).color(c.muted));
    for sign in &RED_SIGNS {
        items = items.push(sign_box(
            c,
            sign.code,
            sign.label,
            None,
            review.is_checked(sign.code),
            closed,
        ));
    }
    items.push(nothing_button(
        c,
        review.red_state() == ColorState::Nothing,
        closed,
        EditorMessage::RedNothing,
    ))
}

/// « Rien de notable » : sous les signes d'une couleur.
fn nothing_button<'a>(
    c: &'static Colors,
    nothing: bool,
    closed: bool,
    message: EditorMessage,
) -> Element<'a, EditorMessage> {
    button(
        text(if nothing {
            "✓ Rien de notable"
        } else {
            "Rien de notable"
        })
        .size(12),
    )
    .padding([3, 10])
    .style(style::choice(c, nothing))
    .on_press_maybe((!closed).then_some(message))
    .into()
}

/// Une couleur psychosociale.
fn color_group<'a>(
    c: &'static Colors,
    editor: &'a ConsultationEditor,
    color: FlagColor,
    closed: bool,
) -> Element<'a, EditorMessage> {
    let review = editor.flags();
    let open = editor.group_open(color.code());
    let shown = editor.group_progress(color.code());
    let state = review.state(color);
    let (label, state_color) = match state {
        ColorState::Unexamined => ("à examiner".to_string(), c.muted),
        ColorState::Nothing => ("rien de notable".to_string(), c.accent_text),
        ColorState::Checked(1) => ("1 coché".to_string(), c.text),
        ColorState::Checked(n) => (format!("{n} cochés"), c.text),
    };
    let group = Column::new().push(group_header(
        c,
        color_dot(color),
        color.name(),
        color.subtitle(),
        label,
        state_color,
        color.code(),
        open,
    ));
    if shown <= 0.0 {
        return group.into();
    }
    let mut items = Column::new()
        .spacing(4)
        .push(text(color.hint()).size(12).color(c.muted));
    for sign in color.signs() {
        // « → TSK, FABQ » : les questionnaires que ce signe fait remonter.
        let linked = (!sign.questionnaires.is_empty()).then(|| {
            let names: Vec<&str> = sign
                .questionnaires
                .iter()
                .filter_map(|code| by_code(code).map(|q| q.name))
                .collect();
            format!("→ {}", names.join(", "))
        });
        items = items.push(sign_box(
            c,
            sign.code,
            sign.label,
            linked,
            review.is_checked(sign.code),
            closed,
        ));
    }
    items = items.push(nothing_button(
        c,
        state == ColorState::Nothing,
        closed,
        EditorMessage::PsyNothing(color),
    ));
    group
        .push(reveal(items.padding(BODY_PADDING), shown, Anchor::Top))
        .into()
}

/// Une case à cocher, avec sous son libellé les questionnaires liés.
fn sign_box<'a>(
    c: &'static Colors,
    code: &'static str,
    label: &'static str,
    linked: Option<String>,
    checked: bool,
    closed: bool,
) -> Element<'a, EditorMessage> {
    let mut b = checkbox(checked).label(label).size(15).text_size(13);
    if !closed {
        b = b.on_toggle(move |on| EditorMessage::PsyFlag(code, on));
    }
    match linked {
        // Aligné sous le libellé, après la case.
        Some(linked) => column![
            b,
            container(text(linked).size(11).color(c.muted))
                .padding(iced::padding::left(23))
                .width(Length::Fill)
        ]
        .spacing(0)
        .padding(iced::padding::bottom(2))
        .into(),
        None => b.into(),
    }
}
