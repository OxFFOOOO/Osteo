//! Tout ce qui s'affiche à l'écran.
//!
//! Chaque fichier correspond à une zone de l'écran et expose une fonction
//! `view(...) -> Element<Message>`. Ces fonctions ne font que *décrire*
//! l'interface : elles lisent l'état, ne le modifient jamais.

pub mod admin;
pub mod auth;
pub mod billing;
pub mod calendar;
pub mod consultation_editor;
pub mod dashboard;
pub mod delete_patient;
pub mod document_form;
pub mod flags_card;
pub mod focus;
pub mod history_form;
pub mod import_view;
pub mod invoice_row;
pub mod invoices_view;
pub mod layout;
pub mod motion;
pub mod pager;
pub mod pain_card;
pub mod patient_form;
pub mod patient_list;
pub mod patient_view;
pub mod profile_view;
pub mod questionnaire_dialog;
pub mod questionnaires_card;
pub mod reveal;
pub mod scroll_into_view;
pub mod send_invoice;
pub mod settings_view;
pub mod sidebar;
pub mod style;
pub mod templates_view;
pub mod test_sheet;
pub mod tests_card;
pub mod toast;

use std::sync::LazyLock;

use iced::widget::{column, container, scrollable, svg, text};
use iced::{Color, Element, Length};

use crate::app::Message;
use crate::theme::{BOLD, Colors};

/// Séparateur vertical d'un pixel.
///
/// Générique sur le type de message `M` : il n'en émet aucun, il peut donc
/// servir aussi bien dans l'application que dans le formulaire.
pub fn vline<'a, M: 'a>(c: &'static Colors) -> Element<'a, M> {
    container(text(""))
        .width(c.shape.border_width)
        .height(Length::Fill)
        .style(style::filled(c.border))
        .into()
}

/// Une zone de texte de plusieurs lignes, au style habituel : saisie,
/// sélection, copier-coller fournis par Iced. `id` : pour lui donner le focus.
pub fn text_area<'a, M: Clone + 'a>(
    c: &'static Colors,
    content: &'a iced::widget::text_editor::Content,
    id: Option<iced::widget::Id>,
    on_action: impl Fn(iced::widget::text_editor::Action) -> M + 'a,
) -> iced::widget::TextEditor<'a, iced::advanced::text::highlighter::PlainText, M> {
    let zone = iced::widget::text_editor(content);
    let zone = match id {
        Some(id) => zone.id(id),
        None => zone,
    };
    zone.on_action(on_action).style(style::editor(c))
}

/// Séparateur horizontal d'un pixel.
pub fn hline<'a, M: 'a>(c: &'static Colors) -> Element<'a, M> {
    container(text(""))
        .width(Length::Fill)
        .height(c.shape.border_width)
        .style(style::filled(c.border))
        .into()
}

/// Pastille ronde avec des initiales.
pub fn avatar<'a, M: 'a>(c: &'static Colors, initials: String, size: f32) -> Element<'a, M> {
    container(
        text(initials)
            .size(size * 0.36)
            .font(BOLD)
            .color(c.accent_text),
    )
    .width(size)
    .height(size)
    .center(size)
    .style(style::avatar(c))
    .into()
}

/// Page provisoire pour les sections pas encore construites.
pub fn placeholder(c: &'static Colors, title: &'static str) -> Element<'static, Message> {
    container(
        column![
            text(title).size(22).font(BOLD).color(c.text),
            text("Cette section arrive bientôt.").color(c.muted),
        ]
        .spacing(8),
    )
    .padding([24, 32])
    .width(Length::Fill)
    .height(Length::Fill)
    .style(style::filled(c.background))
    .into()
}

/// Les icônes de l'interface (jeu Lucide, licence ISC : `assets/icons/LICENSE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Dashboard,
    Patients,
    Invoices,
    Templates,
    Settings,
    Lock,
}

impl Icon {
    const ALL: [Icon; 6] = [
        Icon::Dashboard,
        Icon::Patients,
        Icon::Invoices,
        Icon::Templates,
        Icon::Settings,
        Icon::Lock,
    ];

    /// Le fichier SVG, compilé dans l'exécutable.
    fn bytes(self) -> &'static [u8] {
        match self {
            Icon::Dashboard => include_bytes!("../../assets/icons/tableau-de-bord.svg"),
            Icon::Patients => include_bytes!("../../assets/icons/patients.svg"),
            Icon::Invoices => include_bytes!("../../assets/icons/factures.svg"),
            Icon::Templates => include_bytes!("../../assets/icons/modeles.svg"),
            Icon::Settings => include_bytes!("../../assets/icons/parametres.svg"),
            Icon::Lock => include_bytes!("../../assets/icons/verrou.svg"),
        }
    }
}

/// Une icône de 18 px, de la couleur donnée (toujours un token du thème).
pub fn icon<'a, M: 'a>(icon: Icon, color: Color) -> Element<'a, M> {
    // Une poignée par icône, créée une seule fois : Iced garde alors en
    // cache l'image rendue au lieu de relire le SVG à chaque affichage.
    // `LazyLock` initialise la valeur au premier accès, sans risque même
    // si plusieurs fils y accèdent en même temps.
    static HANDLES: LazyLock<[svg::Handle; 6]> =
        LazyLock::new(|| Icon::ALL.map(|i| svg::Handle::from_memory(i.bytes())));
    svg(HANDLES[icon as usize].clone())
        .width(18)
        .height(18)
        .style(move |_, _| svg::Style { color: Some(color) })
        .into()
}

/// Marge autour d'une fenêtre modale, pour qu'elle ne touche jamais les bords.
pub const MODAL_MARGIN: f32 = 16.0;
/// Marges intérieures d'une fenêtre modale.
const MODAL_PADDING: [f32; 2] = [22.0, 26.0];
/// Hauteur prévue pour la ligne des boutons (bouton et espacement).
const MODAL_ACTIONS_HEIGHT: f32 = 60.0;

/// Le cadre d'une fenêtre modale : le contenu défile si la fenêtre est trop
/// basse, et les boutons d'action restent toujours visibles en bas.
///
/// `window_height` : hauteur de la fenêtre, d'où l'on déduit la hauteur
/// maximale du contenu (une colonne Iced donne toute la place à son premier
/// enfant qui défile ; on la borne donc nous-mêmes).
pub fn modal<'a, M: 'a>(
    c: &'static Colors,
    body: impl Into<Element<'a, M>>,
    actions: impl Into<Element<'a, M>>,
    max_width: f32,
    window_height: f32,
) -> Element<'a, M> {
    let body_max =
        (window_height - 2.0 * MODAL_MARGIN - 2.0 * MODAL_PADDING[0] - MODAL_ACTIONS_HEIGHT)
            .max(120.0);
    container(
        column![
            container(scrollable(container(body).padding(4))).max_height(body_max),
            actions.into(),
        ]
        .spacing(16),
    )
    .padding(MODAL_PADDING)
    .width(Length::Fill)
    .max_width(max_width)
    .style(style::card(c))
    .into()
}
