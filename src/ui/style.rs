//! Les styles réutilisables, calculés à partir du thème.
//!
//! Dans Iced, un style est une fonction : on lui donne le thème (et l'état
//! du widget : survolé, pressé…) et elle renvoie l'apparence. Chaque fonction
//! ci-dessous *fabrique* une telle fonction (une « closure ») qui capture nos
//! couleurs grâce au mot-clé `move`.
//!
//! Aucun arrondi ni épaisseur n'est écrit en dur : tout vient de `c.shape`,
//! pour que chaque thème garde la main sur la forme des éléments.

use iced::widget::{button, container, overlay, pick_list, text_editor, text_input};
use iced::{Border, Color, Shadow, Theme};

use crate::theme::{AccentColors, Colors};
use crate::ui::toast::ToastKind;

// ───────────────────────────── Briques ─────────────────────────────

/// Bordure d'un petit élément (bouton, champ, étiquette).
fn outline(c: &Colors, color: Color) -> Border {
    Border::default()
        .rounded(c.shape.radius_small)
        .width(c.shape.border_width)
        .color(color)
}

fn is_hovered(status: button::Status) -> bool {
    matches!(status, button::Status::Hovered | button::Status::Pressed)
}

// ───────────────────────────── Conteneurs ─────────────────────────────

/// Simple fond uni.
pub fn filled(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(color.into()),
        ..Default::default()
    }
}

/// Pastille d'initiales, ronde.
pub fn avatar(c: &'static Colors) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(c.accent_soft.into()),
        border: Border::default().rounded(999),
        ..Default::default()
    }
}

/// Pastille ronde de drapeau, avec un liseré qui la garde visible sur
/// tous les fonds.
pub fn dot(c: &'static Colors, color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(color.into()),
        border: Border::default()
            .rounded(999)
            .width(1.0)
            .color(c.flag_ring()),
        ..Default::default()
    }
}

/// Carte bordée.
pub fn card(c: &'static Colors) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(c.surface.into()),
        border: Border::default()
            .rounded(c.shape.radius)
            .width(c.shape.border_width)
            .color(c.border),
        ..Default::default()
    }
}

/// Un menu flottant (menu du praticien) : une carte avec une ombre, pour
/// se détacher de l'écran dessous.
pub fn popover(c: &'static Colors) -> impl Fn(&Theme) -> container::Style {
    move |theme| container::Style {
        shadow: iced::Shadow {
            color: Color {
                a: 0.25,
                ..Color::BLACK
            },
            offset: iced::Vector::new(0.0, 6.0),
            blur_radius: 20.0,
        },
        ..card(c)(theme)
    }
}

/// Une touche de clavier dans un libellé (« Ctrl K ») : petit cadre, sans fond.
pub fn keycap(c: &'static Colors) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        border: Border::default()
            .rounded(c.shape.radius_small)
            .width(1.0)
            .color(c.border),
        ..Default::default()
    }
}

/// Bulle d'aide (libellé d'une icône du menu réduit).
pub fn tooltip(c: &'static Colors) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(c.surface.into()),
        text_color: Some(c.text),
        border: Border::default()
            .rounded(c.shape.radius_small)
            .width(c.shape.border_width)
            .color(c.border),
        ..Default::default()
    }
}

/// Pastille ronde d'un accent dans les préférences : remplie de la couleur
/// de l'accent, avec son survol comme sur les boutons.
pub fn accent_swatch(
    c: &'static Colors,
    a: AccentColors,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: Some(
            if is_hovered(status) {
                a.accent_hover
            } else {
                a.accent
            }
            .into(),
        ),
        border: Border::default()
            .rounded(SWATCH / 2.0)
            .width(c.shape.border_width)
            .color(c.border),
        ..Default::default()
    }
}

/// Diamètre d'une pastille d'accent.
pub const SWATCH: f32 = 28.0;

/// Anneau autour de la pastille d'accent choisie (la coche dit aussi, sans
/// la couleur, laquelle est choisie).
pub fn accent_ring(c: &'static Colors, active: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        border: Border::default()
            .rounded(SWATCH / 2.0 + 4.0)
            .width(if active { 2.0 } else { 0.0 })
            .color(c.text),
        ..Default::default()
    }
}

/// Bandeau ou pastille d'alerte (fond rouge pâle).
pub fn danger_banner(c: &'static Colors) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(c.danger_soft.into()),
        border: Border::default().rounded(c.shape.radius_small),
        ..Default::default()
    }
}

/// Petite étiquette (« En cours », « Payée »…).
pub fn tag(c: &'static Colors, background: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(background.into()),
        border: Border::default().rounded(c.shape.radius_small.min(6.0)),
        ..Default::default()
    }
}

/// Barre d'un graphique (tableau de bord), de la couleur principale.
pub fn bar(c: &'static Colors) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(c.accent.into()),
        border: Border::default().rounded(c.shape.radius_small.min(4.0)),
        ..Default::default()
    }
}

/// Rail sur lequel court une barre horizontale.
pub fn bar_track(c: &'static Colors) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(c.chip.into()),
        border: Border::default().rounded(c.shape.radius_small.min(4.0)),
        ..Default::default()
    }
}

// ───────────────────────────── Boutons ─────────────────────────────

/// Élément du menu latéral : teinté s'il est actif, grisé au survol.
pub fn nav_item(
    c: &'static Colors,
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let background = match (active, is_hovered(status)) {
            (true, _) => Some(c.accent_soft.into()),
            (false, true) => Some(c.chip.into()),
            (false, false) => None,
        };
        button::Style {
            background,
            text_color: if active { c.accent_text } else { c.text },
            border: Border::default().rounded(c.shape.radius_small),
            ..Default::default()
        }
    }
}

/// Icône du rail quand les animations sont actives : pas de fond pour la
/// page active (la pastille glissante est dessous), et un fond de survol
/// d'intensité `hover` (0 → 1) qui apparaît en fondu.
pub fn nav_item_animated(
    c: &'static Colors,
    active: bool,
    hover: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, _| {
        let background = (!active && hover > 0.0).then(|| {
            Color {
                a: c.chip.a * hover.clamp(0.0, 1.0),
                ..c.chip
            }
            .into()
        });
        button::Style {
            background,
            text_color: if active { c.accent_text } else { c.text },
            border: Border::default().rounded(c.shape.radius_small),
            ..Default::default()
        }
    }
}

/// Fond uni aux coins arrondis.
pub fn rounded_fill(color: Color, radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(color.into()),
        border: Border::default().rounded(radius),
        ..Default::default()
    }
}

/// Le voile derrière une fenêtre modale : la page s'assombrit (aucun texte
/// n'est posé dessus). `t` (0 → 1) suit son apparition en fondu.
pub fn backdrop(c: &'static Colors, t: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(
            Color {
                a: 0.45 * t.clamp(0.0, 1.0),
                ..c.text
            }
            .into(),
        ),
        ..Default::default()
    }
}

/// Ligne de la liste des patients : encadrée si sélectionnée.
pub fn list_item(
    c: &'static Colors,
    selected: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (background, border) = match (selected, is_hovered(status)) {
            (true, _) => (Some(c.surface.into()), c.input_border),
            (false, true) => (Some(c.chip.into()), Color::TRANSPARENT),
            (false, false) => (None, Color::TRANSPARENT),
        };
        button::Style {
            background,
            text_color: c.text,
            border: outline(c, border),
            ..Default::default()
        }
    }
}

/// Le cadre glissant de la ligne surlignée (recherche, avec animations) :
/// même apparence que `list_item` sélectionné.
pub fn list_frame(c: &'static Colors) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(c.surface.into()),
        border: outline(c, c.input_border),
        ..Default::default()
    }
}

/// Bouton « réussi » (texte d'accent sur fond d'accent pâle, la paire du
/// menu actif) : par exemple « Envoyée le 27/11 ».
pub fn success_button(c: &'static Colors) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: Some(c.accent_soft.into()),
        text_color: c.accent_text,
        border: outline(
            c,
            if is_hovered(status) {
                c.accent_text
            } else {
                c.accent_soft
            },
        ),
        ..Default::default()
    }
}

/// Bouton d'alerte (texte rouge sur fond rouge pâle) : survolé ou actif,
/// il prend une bordure rouge ; le fond ne change pas, pour rester lisible.
pub fn alert_button(
    c: &'static Colors,
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: Some(c.danger_soft.into()),
        text_color: c.danger,
        border: outline(
            c,
            if active || is_hovered(status) {
                c.danger
            } else {
                c.danger_soft
            },
        ),
        ..Default::default()
    }
}

/// Couleurs (texte, fond) d'une notification selon sa nature.
pub fn toast_colors(c: &Colors, kind: ToastKind) -> (Color, Color) {
    match kind {
        ToastKind::Info => (c.accent_text, c.accent_soft),
        ToastKind::Error => (c.danger, c.danger_soft),
    }
}

/// Carte d'une notification : fond pâle (accent ou rouge) et bordure du
/// thème, pour se détacher du contenu qu'elle recouvre.
pub fn toast(c: &'static Colors, kind: ToastKind) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(toast_colors(c, kind).1.into()),
        border: outline(c, c.border),
        ..Default::default()
    }
}

/// Croix de fermeture d'une notification : même fond que la carte ; au
/// survol, une bordure de la couleur du texte (le fond ne change pas, pour
/// garder le même contraste).
pub fn toast_close(
    c: &'static Colors,
    kind: ToastKind,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (fg, bg) = toast_colors(c, kind);
        button::Style {
            background: Some(bg.into()),
            text_color: fg,
            border: outline(c, if is_hovered(status) { fg } else { bg }),
            ..Default::default()
        }
    }
}

/// Bouton principal (fond couleur accent).
pub fn primary_button(c: &'static Colors) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: Some(
            if is_hovered(status) {
                c.accent_hover
            } else {
                c.accent
            }
            .into(),
        ),
        text_color: c.on_accent,
        border: Border::default().rounded(c.shape.radius_small),
        ..Default::default()
    }
}

/// Bouton secondaire (fond de carte, bordure).
pub fn secondary_button(c: &'static Colors) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: Some(
            if is_hovered(status) {
                c.chip
            } else {
                c.surface
            }
            .into(),
        ),
        text_color: c.text,
        border: outline(c, c.input_border),
        ..Default::default()
    }
}

/// Bande cliquable d'un fond teinté (alerte de drapeau rouge), sans bordure.
pub fn tinted_button(
    c: &'static Colors,
    background: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: Some(background.into()),
        text_color: c.text,
        border: Border::default()
            .rounded(c.shape.radius_small.min(6.0))
            .width(if is_hovered(status) { 1.0 } else { 0.0 })
            .color(c.input_border),
        ..Default::default()
    }
}

/// Bouton d'un groupe à choix unique.
pub fn choice(
    c: &'static Colors,
    selected: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (background, text_color, border) = if selected {
            (c.accent_soft, c.accent_text, c.accent)
        } else if is_hovered(status) {
            (c.chip, c.text, c.input_border)
        } else {
            (c.surface, c.text, c.input_border)
        };
        button::Style {
            background: Some(background.into()),
            text_color,
            border: outline(c, border),
            ..Default::default()
        }
    }
}

/// Onglet : texte foncé (le soulignement est dessiné à part).
pub fn tab(c: &'static Colors, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: None,
        text_color: if active || is_hovered(status) {
            c.text
        } else {
            c.muted
        },
        ..Default::default()
    }
}

// ───────────────────────────── Champs ─────────────────────────────

/// Champ de saisie : bordure de focus quand on y tape.
pub fn input(c: &'static Colors) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, status| text_input::Style {
        background: c.surface.into(),
        border: outline(
            c,
            match status {
                text_input::Status::Focused { .. } => c.focus,
                _ => c.input_border,
            },
        ),
        icon: c.muted,
        placeholder: c.muted,
        value: c.text,
        selection: c.accent_soft,
    }
}

/// Zone de texte multi-ligne, assortie aux champs de saisie.
pub fn editor(c: &'static Colors) -> impl Fn(&Theme, text_editor::Status) -> text_editor::Style {
    move |_, status| {
        let (background, border) = match status {
            text_editor::Status::Focused { .. } => (c.surface, c.focus),
            text_editor::Status::Disabled => (c.surface_alt, c.border),
            _ => (c.surface, c.input_border),
        };
        text_editor::Style {
            background: background.into(),
            border: outline(c, border),
            placeholder: c.muted,
            value: c.text,
            selection: c.accent_soft,
        }
    }
}

/// Menu déroulant, assorti aux champs de saisie.
pub fn dropdown(c: &'static Colors) -> impl Fn(&Theme, pick_list::Status) -> pick_list::Style {
    move |_, status| pick_list::Style {
        text_color: c.text,
        placeholder_color: c.muted,
        handle_color: c.muted,
        background: c.surface.into(),
        border: outline(
            c,
            match status {
                pick_list::Status::Active => c.input_border,
                _ => c.focus,
            },
        ),
    }
}

/// La liste qui s'ouvre sous le menu déroulant.
pub fn dropdown_menu(c: &'static Colors) -> impl Fn(&Theme) -> overlay::menu::Style {
    move |_| overlay::menu::Style {
        background: c.surface.into(),
        border: outline(c, c.input_border),
        text_color: c.text,
        selected_text_color: c.accent_text,
        selected_background: c.accent_soft.into(),
        shadow: Shadow::default(),
    }
}

// ───────────────────────────── Tests cliniques ─────────────────────────────

/// Bouton de résultat d'un test (− / + / ?) : rempli quand il est noté
/// (`+` couleur principale, `−` couleur du texte), neutre sinon.
pub fn outcome_button(
    c: &'static Colors,
    noted: Option<crate::model::clinical::Outcome>,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    use crate::model::clinical::Outcome;
    move |_, status| {
        let (background, text_color, border) = match noted {
            Some(Outcome::Positive) => (c.accent, c.on_accent, c.accent),
            Some(Outcome::Negative) => (c.text, c.surface, c.text),
            Some(Outcome::Inconclusive) => (c.chip, c.text, c.muted),
            None if is_hovered(status) => (c.chip, c.text, c.input_border),
            None => (c.surface, c.muted, c.input_border),
        };
        button::Style {
            background: Some(background.into()),
            text_color,
            border: outline(c, border),
            ..Default::default()
        }
    }
}

/// La ligne active de la grille (clavier ou dernier clic).
pub fn active_row(c: &'static Colors, active: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        if active {
            container::Style {
                background: Some(c.accent_soft.into()),
                border: Border::default()
                    .rounded(c.shape.radius_small)
                    .width(2.0)
                    .color(c.focus),
                ..Default::default()
            }
        } else {
            container::Style::default()
        }
    }
}

/// Boîte d'une conclusion : fond et bordure selon le verdict.
pub fn verdict_box(
    c: &'static Colors,
    background: Color,
    border: Color,
) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(background.into()),
        border: outline(c, border),
        ..Default::default()
    }
}

/// Petit bouton rond « i » (fiche d'un test).
pub fn info_button(c: &'static Colors) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: Some(
            if is_hovered(status) {
                c.accent_soft
            } else {
                c.surface
            }
            .into(),
        ),
        text_color: c.accent_text,
        border: Border::default().rounded(9.0).width(1.0).color(c.accent),
        ..Default::default()
    }
}
