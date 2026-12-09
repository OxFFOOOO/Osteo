//! La page de recherche de patients (maquette A2) : titre, grande barre de
//! recherche, « Ouverts récemment », puis le tableau des patients.
//!
//! Toute la page défile d'un seul bloc (une seule barre de défilement). Le
//! tableau peut compter des milliers de lignes : on ne construit que celles
//! qui sont visibles, et des espaces vides de la bonne hauteur tiennent la
//! place des autres. Pour savoir lesquelles sont visibles, tout ce qui est
//! au-dessus du tableau a une hauteur fixe (`rows_top`).

use std::collections::HashMap;
use std::ops::Range;

use chrono::NaiveDate;
use iced::widget::{
    Column, Row, Stack, button, column, container, rich_text, row, scrollable, space, span, text,
    text_input,
};
use iced::{Alignment, Element, Length, Padding};

use super::{avatar, hline, style};
use crate::app::Message;
use crate::db::ConsultationCount;
use crate::model::Patient;
use crate::model::search::SearchQuery;
use crate::theme::{BOLD, Colors, SEMIBOLD};

/// Identifiant de la zone de défilement, pour la ramener en haut.
pub const LIST_ID: &str = "liste-patients";
/// Identifiant de la barre de recherche, pour lui donner le focus.
pub const SEARCH_ID: &str = "recherche-patients";

/// Hauteur d'une ligne du tableau (filet compris). Toutes les lignes ont la
/// même hauteur : c'est ce qui permet de savoir lesquelles sont visibles
/// sans les construire.
const STRIDE: f32 = 58.0;
/// Lignes construites en plus, au-dessus et au-dessous de la partie visible.
const MARGIN: usize = 8;

// Les hauteurs fixes au-dessus des lignes du tableau.
const PAD_Y: f32 = 28.0;
const TITLE_H: f32 = 44.0;
const BAR_H: f32 = 56.0;
const GAP: f32 = 20.0;
const RECENT_H: f32 = 92.0;
const HEAD_H: f32 = 44.0;

/// Où commencent les lignes du tableau dans la page (avec ou sans récents).
fn rows_top(recent: bool) -> f32 {
    let recent = if recent { RECENT_H + GAP } else { 0.0 };
    PAD_Y + TITLE_H + GAP + BAR_H + GAP + recent + HEAD_H
}

/// Position de la page : défilement et hauteur visible, en pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scroll {
    pub offset: f32,
    pub height: f32,
}

impl Default for Scroll {
    fn default() -> Self {
        // Avant le premier défilement, on ne connaît pas la hauteur : on
        // prévoit large (une liste plus haute qu'un écran 4K).
        Self {
            offset: 0.0,
            height: 2200.0,
        }
    }
}

/// Les lignes à construire, `first..last`, parmi `count` ; `scroll` est
/// mesuré depuis le haut des lignes.
fn window(count: usize, scroll: Scroll) -> (usize, usize) {
    let visible = (scroll.height / STRIDE).ceil() as usize + 1;
    let wanted = visible + 2 * MARGIN;
    let first = ((scroll.offset.max(0.0) / STRIDE) as usize)
        .saturating_sub(MARGIN)
        // Liste raccourcie (recherche) : on montre la fin plutôt que du vide.
        .min(count.saturating_sub(wanted));
    (first, (first + wanted).min(count))
}

/// Le défilement qui montre la ligne `index` (mise en avant au clavier) ;
/// `None` si elle est déjà visible.
pub fn offset_to_show(index: usize, scroll: Scroll, recent: bool) -> Option<f32> {
    let top = rows_top(recent) + index as f32 * STRIDE;
    let bottom = top + STRIDE;
    if top < scroll.offset {
        Some((top - HEAD_H).max(0.0))
    } else if bottom > scroll.offset + scroll.height {
        Some(bottom - scroll.height + 8.0)
    } else {
        None
    }
}

/// Tout ce qu'il faut pour afficher la page.
pub struct PatientList<'a, 'b> {
    /// Les patients qui correspondent à la recherche.
    pub patients: &'b [&'a Patient],
    /// Le nombre total de patients (sans la recherche).
    pub total: usize,
    /// Le patient dont le dossier est ouvert.
    pub selected: Option<i64>,
    /// La ligne mise en avant (Entrée l'ouvre).
    pub highlighted: Option<usize>,
    /// Animations actives : position affichée du surlignage (en lignes),
    /// qui glisse vers `highlighted`. `None` : surlignage sans animation.
    pub highlight_at: Option<f32>,
    pub search: &'b str,
    pub last_visits: &'b HashMap<i64, NaiveDate>,
    pub counts: &'b HashMap<i64, ConsultationCount>,
    /// « Ouverts récemment » (vide pendant une saisie).
    pub recent: Vec<&'a Patient>,
    /// Un formulaire patient est ouvert : « + Nouveau patient » est désactivé.
    pub editing: bool,
    pub database_empty: bool,
    pub scroll: Scroll,
}

pub fn view<'a>(c: &'static Colors, list: PatientList<'a, '_>) -> Element<'a, Message> {
    // On « déballe » la structure dans des variables locales.
    let PatientList {
        patients,
        total,
        selected,
        highlighted,
        highlight_at,
        search,
        last_visits,
        counts,
        recent,
        editing,
        database_empty,
        scroll,
    } = list;

    let title = row![
        text("Patients").size(22).font(BOLD).color(c.text),
        text(match total {
            0 => String::new(),
            1 => "1 patient".to_string(),
            n => format!("{n} patients"),
        })
        .size(14)
        .color(c.muted),
        space::horizontal(),
        button(text("+ Nouveau patient").font(SEMIBOLD))
            .padding([10, 16])
            .style(style::primary_button(c))
            // `on_press_maybe(None)` désactive le bouton.
            .on_press_maybe((!editing).then_some(Message::NewPatient)),
    ]
    .spacing(16)
    .align_y(Alignment::Center)
    .height(TITLE_H);

    let bar = row![
        text_input(
            "Rechercher : nom, prénom, date de naissance ou téléphone…",
            search
        )
        .id(SEARCH_ID)
        .on_input(Message::SearchChanged)
        .on_submit(Message::SearchSubmit)
        .size(18)
        .padding([14, 18])
        .style(style::input(c)),
        keycap(c, "Ctrl K"),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .height(BAR_H);

    let query = SearchQuery::parse(search);
    let show_recent = !recent.is_empty();
    let mut page = Column::new().spacing(GAP).push(title).push(bar);
    if show_recent {
        page = page.push(recent_row(c, &recent));
    }

    let body: Element<'a, Message> = if database_empty {
        empty_database(c)
    } else if patients.is_empty() {
        column![
            text("Aucun patient ne correspond.").color(c.muted),
            button(text("+ Nouveau patient").font(SEMIBOLD))
                .padding([8, 14])
                .style(style::secondary_button(c))
                .on_press_maybe((!editing).then_some(Message::NewPatient)),
        ]
        .spacing(12)
        .padding(20)
        .into()
    } else {
        let from_rows = Scroll {
            offset: scroll.offset - rows_top(show_recent),
            ..scroll
        };
        let (first, last) = window(patients.len(), from_rows);
        // Avec les animations, la ligne surlignée n'a pas de cadre : un
        // cadre glissant est posé dessous (voir plus bas).
        let sliding = highlighted.and(highlight_at);
        let rows = patients[first..last].iter().enumerate().map(|(i, p)| {
            let id = p.id;
            let count = id.and_then(|id| counts.get(&id).copied());
            let last_visit = id.and_then(|id| last_visits.get(&id).copied());
            let framed = match highlighted {
                Some(h) => sliding.is_none() && h == first + i,
                None => selected == id,
            };
            line(
                c,
                p,
                query.highlights(&p.display_name()),
                last_visit,
                count.unwrap_or_default(),
                framed,
            )
        });
        let rows: Element<'a, Message> = match sliding {
            // Hors de la partie dessinée de la liste : pas de cadre.
            Some(at) if at > first as f32 - 1.0 && at < last as f32 => {
                let frame = column![
                    space().height((at - first as f32) * STRIDE + c.shape.border_width),
                    container(space())
                        .width(Length::Fill)
                        .height(STRIDE - c.shape.border_width)
                        .style(style::list_frame(c)),
                ];
                Stack::new()
                    .push(Column::new().extend(rows))
                    .push_under(frame)
                    .width(Length::Fill)
                    .into()
            }
            _ => Column::new().extend(rows).into(),
        };
        Column::new()
            .push(table_head(c))
            .push(space().height(first as f32 * STRIDE))
            .push(rows)
            .push(space().height((patients.len() - last) as f32 * STRIDE))
            .push(container(footer(c, patients.len())).padding([12, 20]))
            .into()
    };
    page = page.push(container(body).width(Length::Fill).style(style::card(c)));

    scrollable(
        container(page)
            .padding(Padding {
                top: PAD_Y,
                bottom: PAD_Y,
                left: 40.0,
                right: 40.0,
            })
            .width(Length::Fill),
    )
    .id(LIST_ID)
    .on_scroll(|v| {
        Message::PatientListScrolled(Scroll {
            offset: v.absolute_offset().y,
            height: v.bounds().height,
        })
    })
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// Les proportions des colonnes du tableau.
const COLUMNS: [u16; 4] = [22, 10, 14, 8];
/// La largeur du chevron, à droite de chaque ligne.
const CHEVRON: f32 = 24.0;

fn table_head<'a>(c: &'static Colors) -> Element<'a, Message> {
    let cell = |label: &'static str, portion: u16| -> Element<'a, Message> {
        text(label)
            .size(13)
            .font(SEMIBOLD)
            .color(c.muted)
            .width(Length::FillPortion(portion))
            .into()
    };
    container(
        row![
            cell("Patient", COLUMNS[0]),
            cell("Né(e) le", COLUMNS[1]),
            cell("Dernière consultation", COLUMNS[2]),
            cell("Consultations", COLUMNS[3]),
            space().width(CHEVRON),
        ]
        .spacing(16)
        .align_y(Alignment::Center),
    )
    .height(HEAD_H)
    .padding([0, 20])
    .align_y(Alignment::Center)
    .into()
}

/// Une ligne du tableau : un bouton qui ouvre le dossier.
fn line<'a>(
    c: &'static Colors,
    p: &Patient,
    marks: Vec<Range<usize>>,
    last_visit: Option<NaiveDate>,
    count: ConsultationCount,
    highlighted: bool,
) -> Element<'a, Message> {
    let who = row![
        avatar(c, p.initials(), 36.0),
        column![
            marked_name(c, p.display_name(), &marks),
            text(p.age_text()).size(13).color(c.muted),
        ]
        .spacing(2),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .width(Length::FillPortion(COLUMNS[0]));

    let mut visit = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::FillPortion(COLUMNS[2]));
    visit = visit.push(
        text(
            last_visit
                .map(|d| d.format("%d/%m/%Y").to_string())
                .unwrap_or_else(|| "—".into()),
        )
        .color(c.text),
    );
    if count.in_progress {
        visit = visit.push(
            container(
                text("En cours")
                    .size(12)
                    .font(SEMIBOLD)
                    .color(c.accent_text),
            )
            .padding([1, 6])
            .style(style::tag(c, c.accent_soft)),
        );
    }

    let cells = row![
        who,
        text(p.birth_date.format("%d/%m/%Y").to_string())
            .color(c.text)
            .width(Length::FillPortion(COLUMNS[1])),
        visit,
        text(count.total.to_string())
            .color(c.text)
            .width(Length::FillPortion(COLUMNS[3])),
        text("›").size(20).color(c.muted).width(CHEVRON),
    ]
    .spacing(16)
    .align_y(Alignment::Center);

    column![
        hline(c),
        button(cells)
            .width(Length::Fill)
            .height(STRIDE - c.shape.border_width)
            .padding([8, 20])
            .style(style::list_item(c, highlighted))
            .on_press_maybe(p.id.map(Message::PatientSelected)),
    ]
    .into()
}

/// Le nom, les lettres trouvées surlignées.
fn marked_name<'a>(
    c: &'static Colors,
    name: String,
    marks: &[Range<usize>],
) -> Element<'a, Message> {
    let mut spans = Vec::with_capacity(2 * marks.len() + 1);
    let mut at = 0;
    for m in marks {
        if m.start > at {
            spans.push(span(name[at..m.start].to_string()));
        }
        // Couleurs du menu actif : lisibles dans tous les thèmes (contraste
        // vérifié par `theme::tests::chaque_theme_est_lisible`).
        spans.push(
            span(name[m.clone()].to_string())
                .background(c.accent_soft)
                .color(c.accent_text),
        );
        at = m.end;
    }
    if at < name.len() {
        spans.push(span(name[at..].to_string()));
    }
    rich_text::<(), _, _, _>(spans)
        .font(SEMIBOLD)
        .color(c.text)
        .into()
}

/// « Ouverts récemment » : un bouton par patient.
fn recent_row<'a>(c: &'static Colors, recent: &[&'a Patient]) -> Element<'a, Message> {
    let chips = Row::with_children(recent.iter().map(|p| {
        button(
            row![
                avatar(c, p.initials(), 32.0),
                text(p.display_name()).font(SEMIBOLD).color(c.text),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .padding([8, 14])
        .style(style::secondary_button(c))
        .on_press_maybe(p.id.map(Message::PatientSelected))
        .into()
    }))
    .spacing(10);
    column![
        text("Ouverts récemment")
            .size(14)
            .font(SEMIBOLD)
            .color(c.text),
        chips,
    ]
    .spacing(12)
    .height(RECENT_H)
    .into()
}

fn footer<'a>(c: &'static Colors, count: usize) -> Element<'a, Message> {
    let found = match count {
        1 => "1 résultat".to_string(),
        n => format!("{n} résultats"),
    };
    text(format!("{found} · ↑ ↓ pour choisir, Entrée pour ouvrir"))
        .size(13)
        .color(c.muted)
        .into()
}

/// Une touche de clavier (« Ctrl K »).
fn keycap<'a>(c: &'static Colors, label: &'static str) -> Element<'a, Message> {
    container(text(label).size(12).color(c.muted))
        .padding([2, 8])
        .style(style::keycap(c))
        .into()
}

/// Premier lancement : la base est vide.
fn empty_database<'a>(c: &'static Colors) -> Element<'a, Message> {
    column![
        text("Aucun patient pour l'instant.").color(c.muted),
        row![
            button(text("Créer un patient").font(SEMIBOLD))
                .padding([10, 14])
                .style(style::primary_button(c))
                .on_press(Message::NewPatient),
            button(text("Charger des patients fictifs"))
                .padding([10, 14])
                .style(style::secondary_button(c))
                .on_press(Message::LoadDemo),
        ]
        .spacing(10),
    ]
    .spacing(12)
    .padding(20)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seules_les_lignes_visibles_sont_construites() {
        let screen = Scroll {
            offset: 0.0,
            height: 580.0,
        };
        // 580 px : 10 lignes visibles (+1 partielle), plus la marge du dessous.
        assert_eq!(window(6000, screen), (0, 27));
        // Au milieu : la marge au-dessus aussi.
        let (first, last) = window(
            6000,
            Scroll {
                offset: 58.0 * 1000.0,
                ..screen
            },
        );
        assert_eq!((first, last), (992, 1019));
        // Liste courte : tout.
        assert_eq!(window(5, screen), (0, 5));
        // Défilement resté loin alors que la recherche a raccourci la liste.
        assert_eq!(
            window(
                30,
                Scroll {
                    offset: 58.0 * 1000.0,
                    ..screen
                }
            ),
            (3, 30)
        );
        // Au-dessus des lignes (en-tête de page visible) : depuis la première.
        assert_eq!(
            window(
                6000,
                Scroll {
                    offset: -200.0,
                    ..screen
                }
            ),
            (0, 27)
        );
    }

    #[test]
    fn la_ligne_mise_en_avant_reste_visible() {
        let screen = Scroll {
            offset: 0.0,
            height: 600.0,
        };
        // Les premières lignes sont visibles sans défiler.
        assert_eq!(offset_to_show(0, screen, false), None);
        // Une ligne plus bas : on descend juste assez.
        let y = offset_to_show(20, screen, false).unwrap();
        let bottom = rows_top(false) + 21.0 * STRIDE;
        assert!(y + screen.height >= bottom && y < bottom);
        // Revenue au-dessus : on remonte.
        let far = Scroll {
            offset: 5000.0,
            ..screen
        };
        let y = offset_to_show(0, far, true).unwrap();
        assert!(y <= rows_top(true));
    }
}
