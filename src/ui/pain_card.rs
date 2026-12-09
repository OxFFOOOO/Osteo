//! La carte « Douleur » de l'éditeur de consultation : EN (repos et
//! mouvement, 0 à 10) ou EVS (cinq mots), rappel de la séance précédente,
//! impression globale de changement et consignation dans l'anamnèse.
//!
//! Voir `specs/013-pain-card/contracts/ui-pain-card.md`.

use iced::widget::{Column, Row, button, container, row, space, text};
use iced::{Alignment, Color, Element, Length};

use super::consultation_editor::{ConsultationEditor, EditorMessage};
use super::flags_card::frame;
use super::{hline, style};
use crate::model::pain::{
    self, Change, EN_MAX, EnLine, Intensity, PainRecord, PreviousPain, Scale, Verbal, Verdict,
};
use crate::theme::{Colors, SEMIBOLD};

pub fn view<'a>(
    c: &'static Colors,
    editor: &'a ConsultationEditor,
    closed: bool,
) -> Element<'a, EditorMessage> {
    let record = editor.pain();

    let header = row![
        text("Douleur").font(SEMIBOLD).color(c.text),
        space::horizontal(),
        container(
            text(pain::summary(record))
                .size(12)
                .color(if record.is_empty() { c.muted } else { c.text })
        )
        .padding([2, 8])
        .style(style::tag(c, c.chip)),
    ]
    .align_y(Alignment::Center);

    // L'onglet reste libre en lecture seule : il ne change que l'affichage.
    let tab = |label: &'static str, which: Scale| {
        button(text(label).size(12))
            .padding([4, 12])
            .style(style::choice(c, record.scale == which))
            .on_press(EditorMessage::PainScale(which))
    };
    let tabs = row![
        tab("Chiffre (EN)", Scale::En),
        tab("Mots (EVS)", Scale::Evs)
    ]
    .spacing(6);

    let mut card = Column::new().spacing(12).push(header).push(tabs);
    let previous = editor.previous_pain.as_ref();
    match record.scale {
        Scale::En => {
            for line in EnLine::ALL {
                card = card.push(en_line(c, record, previous, line, closed));
            }
            // La séance précédente notée seulement en mots : rappelée telle
            // quelle, sans évolution.
            if let Some(p) = previous
                && p.pain.rest.is_none()
                && p.pain.movement.is_none()
                && let Some(v) = p.pain.verbal
            {
                card = card.push(previous_text(
                    c,
                    p,
                    format!("EVS {} (autre échelle)", v.label()),
                ));
            }
        }
        Scale::Evs => card = card.push(evs(c, record, previous, closed)),
    }

    if editor.has_previous_session {
        card = card.push(hline(c)).push(change(c, record, closed));
    }

    if let Some(note) = pain::age_note(editor.patient_months) {
        card = card.push(text(note).size(12).color(c.warning));
    }

    if !closed {
        card = card.push(hline(c)).push(
            button(text("Consigner dans l'anamnèse").size(13).font(SEMIBOLD))
                .padding([6, 12])
                .style(style::secondary_button(c))
                .on_press_maybe(pain::log_line(record).map(|_| EditorMessage::LogPain)),
        );
    }
    card = card.push(
        text(
            "Intensité : Serlin 1995. Changement important : au moins 2 points ou 30 % \
             (Farrar 2001, établi pour l'amélioration). Impression de changement : \
             Hurst et Bolton 2004.",
        )
        .size(11)
        .color(c.muted),
    );
    frame(c, card.into())
}

/// Une ligne de l'EN : titre, intensité, 11 cases, rappel de la séance
/// précédente.
fn en_line<'a>(
    c: &'static Colors,
    record: &PainRecord,
    previous: Option<&PreviousPain>,
    line: EnLine,
    closed: bool,
) -> Element<'a, EditorMessage> {
    let value = record.en(line);
    let title = row![
        text(line.label()).size(13).color(c.text),
        space::horizontal(),
        text(value.map_or("", |v| Intensity::of(v).label()))
            .size(12)
            .color(c.muted),
    ]
    .align_y(Alignment::Center);

    let cells = Row::with_children((0..=EN_MAX).map(|v| {
        button(text(v.to_string()).size(12).width(Length::Fill).center())
            .width(Length::Fill)
            .padding([4, 0])
            .style(style::choice(c, value == Some(v)))
            .on_press_maybe((!closed).then_some(EditorMessage::PainEn(line, v)))
            .into()
    }))
    .spacing(3);

    let mut col = Column::new().spacing(6).push(title).push(cells);
    if let Some(p) = previous
        && let Some(before) = p.pain.en(line)
    {
        col = col.push(match value {
            Some(now) => {
                let e = pain::en_evolution(before, now);
                let color = verdict_color(c, e.verdict);
                Column::new()
                    .push(previous_text(c, p, format!("{before}/10")))
                    .push(
                        text(format!("{} ({})", e.verdict.label(), signed(e.delta)))
                            .size(12)
                            .color(color),
                    )
                    .into()
            }
            None => previous_text(c, p, format!("{before}/10")),
        });
    }
    col.into()
}

/// L'onglet EVS : la question, les cinq mots, le rappel de la séance
/// précédente.
fn evs<'a>(
    c: &'static Colors,
    record: &PainRecord,
    previous: Option<&PreviousPain>,
    closed: bool,
) -> Element<'a, EditorMessage> {
    let words = Row::with_children(Verbal::ALL.map(|v| {
        button(text(v.label()).size(12))
            .padding([4, 10])
            .style(style::choice(c, record.verbal == Some(v)))
            .on_press_maybe((!closed).then_some(EditorMessage::PainVerbal(v)))
            .into()
    }))
    .spacing(6)
    .wrap()
    .vertical_spacing(6);

    let mut col = Column::new()
        .spacing(8)
        .push(
            text("Aujourd'hui, votre douleur est…")
                .size(13)
                .color(c.text),
        )
        .push(words);
    if let Some(p) = previous {
        match (p.pain.verbal, record.verbal) {
            (Some(before), Some(now)) => {
                let delta = pain::verbal_evolution(before, now);
                let color = match delta {
                    d if d < 0 => c.accent_text,
                    d if d > 0 => c.warning,
                    _ => c.muted,
                };
                col = col
                    .push(previous_text(c, p, before.label().to_string()))
                    .push(text(pain::levels_text(delta)).size(12).color(color));
            }
            (Some(before), None) => {
                col = col.push(previous_text(c, p, before.label().to_string()));
            }
            (None, _) => {
                if let Some(line) = en_values(&p.pain) {
                    col = col.push(previous_text(c, p, format!("{line} (autre échelle)")));
                }
            }
        }
    }
    col.into()
}

/// L'impression globale de changement (seulement s'il y a eu une séance).
fn change<'a>(c: &'static Colors, record: &PainRecord, closed: bool) -> Element<'a, EditorMessage> {
    let levels = Row::with_children(Change::ALL.map(|level| {
        button(text(level.label()).size(12))
            .padding([4, 10])
            .style(style::choice(c, record.change == Some(level)))
            .on_press_maybe((!closed).then_some(EditorMessage::PainChange(level)))
            .into()
    }))
    .spacing(6)
    .wrap()
    .vertical_spacing(6);
    let mut col = Column::new()
        .spacing(8)
        .push(
            text("Depuis la dernière séance, votre état est…")
                .size(13)
                .color(c.text),
        )
        .push(levels);
    if record.change.is_some_and(Change::important_improvement) {
        col = col.push(
            text("Amélioration cliniquement importante")
                .size(12)
                .font(SEMIBOLD)
                .color(c.accent_text),
        );
    }
    col.into()
}

/// « Séance précédente (14/10 · Lombalgie) : 7/10 ».
fn previous_text<'a>(
    c: &'static Colors,
    p: &PreviousPain,
    value: String,
) -> Element<'a, EditorMessage> {
    let when = if p.reason.trim().is_empty() {
        p.date.format("%d/%m").to_string()
    } else {
        format!("{} · {}", p.date.format("%d/%m"), p.reason.trim())
    };
    text(format!("Séance précédente ({when}) : {value}"))
        .size(12)
        .color(c.muted)
        .into()
}

/// « EN repos 3/10, mouvement 5/10 », si l'EN a été notée.
fn en_values(p: &PainRecord) -> Option<String> {
    let parts: Vec<String> = EnLine::ALL
        .iter()
        .filter_map(|&l| {
            p.en(l)
                .map(|v| format!("{} {v}/10", l.label().to_lowercase()))
        })
        .collect();
    (!parts.is_empty()).then(|| format!("EN {}", parts.join(", ")))
}

fn verdict_color(c: &'static Colors, verdict: Verdict) -> Color {
    match verdict {
        Verdict::AmeliorationNette => c.accent_text,
        Verdict::AggravationNette => c.warning,
        Verdict::PasDeChangementImportant => c.muted,
    }
}

/// « −3 », « +2 », « 0 » (vrai signe moins).
fn signed(delta: i8) -> String {
    match delta {
        d if d < 0 => format!("−{}", d.unsigned_abs()),
        d if d > 0 => format!("+{d}"),
        _ => "0".to_string(),
    }
}
