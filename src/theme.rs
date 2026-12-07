//! Les thèmes de l'application.
//!
//! Iced a sa propre notion de thème (`iced::Theme`), mais elle ne contient que
//! six couleurs. Nous avons besoin de plus de nuances (fond du menu, bordures,
//! texte secondaire…) et d'une **forme** (arrondis, épaisseur des bordures) :
//! chaque thème est donc décrit par une structure `Colors`, qui contient aussi
//! un `Shape`, et les styles de `ui/style.rs` piochent dedans.
//!
//! Treize thèmes : Clair (par défaut) et son pendant Sombre, puis
//! Catppuccin Latte et Mocha, Dracula, Everforest, Gruvbox clair et sombre,
//! Kanagawa, Nord, Rosé Pine Dawn et Moon, Tokyo Night.
//!
//! Ajouter un thème = une constante `Colors`, une variante de `ThemeName`
//! (et ses branches dans `colors`, `code`, `label`). Le test de contraste en
//! bas de fichier vérifie automatiquement sa lisibilité.

use iced::font::Weight;
use iced::theme::Palette;
use iced::{Color, Font, Theme};

/// La forme des éléments : arrondis et épaisseur des bordures. Les styles
/// la lisent toujours ici plutôt que d'écrire des valeurs en dur.
#[derive(Debug, Clone, Copy)]
pub struct Shape {
    /// Arrondi des cartes.
    pub radius: f32,
    /// Arrondi des boutons, champs et étiquettes.
    pub radius_small: f32,
    /// Épaisseur des bordures et séparateurs.
    pub border_width: f32,
}

/// Formes douces, communes à tous les thèmes.
pub const SOFT: Shape = Shape {
    radius: 12.0,
    radius_small: 8.0,
    border_width: 1.0,
};

/// Les couleurs d'un thème (« design tokens »), et sa forme.
#[derive(Debug, Clone, Copy)]
pub struct Colors {
    /// Fond général de la fenêtre.
    pub background: Color,
    /// Fond du menu latéral et des cartes.
    pub surface: Color,
    /// Fond légèrement teinté (liste des patients, zones secondaires).
    pub surface_alt: Color,
    /// Bordures et séparateurs.
    pub border: Color,
    /// Bordures des champs de saisie.
    pub input_border: Color,
    pub text: Color,
    /// Texte secondaire (dates, âges, aides).
    pub muted: Color,
    /// Couleur principale (boutons, onglet actif).
    pub accent: Color,
    /// Fond doux de la couleur principale (élément de menu actif).
    pub accent_soft: Color,
    /// Texte posé sur `accent_soft`.
    pub accent_text: Color,
    /// Fond du bouton principal survolé (texte `on_accent` dessus).
    pub accent_hover: Color,
    /// Texte posé sur `accent`.
    pub on_accent: Color,
    /// Bordure d'un champ qui a le focus clavier.
    pub focus: Color,
    /// Drapeaux rouges et alertes.
    pub danger: Color,
    pub danger_soft: Color,
    /// Mise en garde moins grave qu'une alerte (drapeau rouge « avis médical »).
    pub warning: Color,
    pub warning_soft: Color,
    /// Conclusion rassurante (test clinique « peu probable »).
    pub success: Color,
    pub success_soft: Color,
    /// Fond neutre des pastilles (avatars, étiquettes).
    pub chip: Color,
    pub shape: Shape,
}

/// Les pastilles des drapeaux (rouge, orange, jaune, bleu, noir).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlagDot {
    Red,
    Orange,
    Yellow,
    Blue,
    Black,
}

impl Colors {
    /// Thème sombre ? On le déduit de la luminosité du fond, ce qui évite
    /// d'ajouter un réglage à chaque thème.
    pub fn is_dark(&self) -> bool {
        let b = self.background;
        0.2126 * b.r + 0.7152 * b.g + 0.0722 * b.b < 0.5
    }

    /// La couleur d'une pastille de drapeau, un peu plus vive en thème
    /// sombre pour rester lisible.
    pub fn flag_dot(&self, dot: FlagDot) -> Color {
        let dark = self.is_dark();
        match (dot, dark) {
            (FlagDot::Red, false) => hex(0xC8281C),
            (FlagDot::Red, true) => hex(0xEF5A4C),
            (FlagDot::Orange, false) => hex(0xE07B12),
            (FlagDot::Orange, true) => hex(0xF29A3F),
            (FlagDot::Yellow, false) => hex(0xE7B416),
            (FlagDot::Yellow, true) => hex(0xF0C93E),
            (FlagDot::Blue, false) => hex(0x2F6FD0),
            (FlagDot::Blue, true) => hex(0x5B93E8),
            (FlagDot::Black, false) => hex(0x1D2229),
            (FlagDot::Black, true) => hex(0x05070A),
        }
    }

    /// Le liseré autour des pastilles : sans lui, la pastille noire
    /// disparaîtrait sur un fond sombre.
    pub fn flag_ring(&self) -> Color {
        if self.is_dark() {
            Color::from_rgba8(255, 255, 255, 0.45)
        } else {
            Color::from_rgba8(16, 24, 40, 0.18)
        }
    }
}

/// Transforme une couleur hexadécimale (0xRRGGBB) en `Color`.
///
/// `const fn` : la conversion se fait à la compilation, pas au lancement.
pub(crate) const fn hex(value: u32) -> Color {
    Color::from_rgb8((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

/// Le thème « Clair », celui de la maquette A.
pub const CLAIR: Colors = Colors {
    background: hex(0xF5F6F8),
    surface: hex(0xFFFFFF),
    surface_alt: hex(0xFBFBFC),
    border: hex(0xE4E7EC),
    input_border: hex(0xD0D5DD),
    text: hex(0x101828),
    muted: hex(0x5B6474),
    accent: hex(0x0E6B5C),
    accent_soft: hex(0xE6F2EF),
    accent_text: hex(0x0B4F44),
    accent_hover: hex(0x0B4F44),
    on_accent: hex(0xFFFFFF),
    focus: hex(0x0E6B5C),
    danger: hex(0x9A1C12),
    danger_soft: hex(0xFEF3F2),
    warning: hex(0x8A4B00),
    warning_soft: hex(0xFFF4E0),
    success: hex(0x2D6A1F),
    success_soft: hex(0xEAF5E4),
    chip: hex(0xEEF0F3),
    shape: SOFT,
};

/// Gruvbox (sombre) — palette de Pavel Pertsev.
pub const GRUVBOX: Colors = Colors {
    background: hex(0x282828),
    surface: hex(0x32302F),
    surface_alt: hex(0x2C2A29),
    border: hex(0x504945),
    input_border: hex(0x665C54),
    text: hex(0xEBDBB2),
    muted: hex(0xBDAE93),
    accent: hex(0xD79921),
    accent_soft: hex(0x4A4130),
    accent_text: hex(0xFABD2F),
    accent_hover: hex(0xFABD2F),
    on_accent: hex(0x282828),
    focus: hex(0xD79921),
    danger: hex(0xFF8A7A),
    danger_soft: hex(0x48302B),
    warning: hex(0xFE8019),
    warning_soft: hex(0x4A3424),
    success: hex(0xB8BB26),
    success_soft: hex(0x3A3D1E),
    chip: hex(0x45403D),
    shape: SOFT,
};

/// Nord — palette d'Arctic Ice Studio.
pub const NORD: Colors = Colors {
    background: hex(0x2E3440),
    surface: hex(0x3B4252),
    surface_alt: hex(0x353B49),
    border: hex(0x434C5E),
    input_border: hex(0x4C566A),
    text: hex(0xECEFF4),
    muted: hex(0xC0C8D6),
    accent: hex(0x88C0D0),
    accent_soft: hex(0x3E5363),
    accent_text: hex(0xB4DDE8),
    accent_hover: hex(0xB4DDE8),
    on_accent: hex(0x2E3440),
    focus: hex(0x88C0D0),
    danger: hex(0xF0A0A6),
    danger_soft: hex(0x4F3F4A),
    warning: hex(0xEBCB8B),
    warning_soft: hex(0x4C4A42),
    success: hex(0xA3BE8C),
    success_soft: hex(0x3B4A3E),
    chip: hex(0x434C5E),
    shape: SOFT,
};

/// Catppuccin Latte — pendant clair de Mocha, même accent mauve.
/// Le texte secondaire prend subtext1 (subtext0 est trop pâle), et le mauve
/// du texte d'accent comme le rouge sont assombris : sans cela, ils
/// n'atteindraient pas le contraste de 4,5:1 sur leurs fonds clairs.
pub const CATPPUCCIN_LATTE: Colors = Colors {
    background: hex(0xE6E9EF),
    surface: hex(0xEFF1F5),
    surface_alt: hex(0xEAEDF2),
    border: hex(0xCCD0DA),
    input_border: hex(0xBCC0CC),
    text: hex(0x4C4F69),
    muted: hex(0x5C5F77),
    accent: hex(0x8839EF),
    accent_soft: hex(0xE8DCFB),
    accent_text: hex(0x6B21C8),
    accent_hover: hex(0x7028D8),
    on_accent: hex(0xEFF1F5),
    focus: hex(0x8839EF),
    danger: hex(0xB80D32),
    danger_soft: hex(0xF6DCE2),
    warning: hex(0x9A4300),
    warning_soft: hex(0xFBE4D2),
    success: hex(0x2C6E1E),
    success_soft: hex(0xD6E6D9),
    chip: hex(0xDCE0E8),
    shape: SOFT,
};

/// Catppuccin Mocha — palette de la communauté Catppuccin.
pub const CATPPUCCIN_MOCHA: Colors = Colors {
    background: hex(0x181825),
    surface: hex(0x1E1E2E),
    surface_alt: hex(0x1B1B29),
    border: hex(0x313244),
    input_border: hex(0x45475A),
    text: hex(0xCDD6F4),
    muted: hex(0xA6ADC8),
    accent: hex(0xCBA6F7),
    accent_soft: hex(0x35294A),
    accent_text: hex(0xDDC6FA),
    accent_hover: hex(0xDDC6FA),
    on_accent: hex(0x1E1E2E),
    focus: hex(0xCBA6F7),
    danger: hex(0xF38BA8),
    danger_soft: hex(0x3E2535),
    warning: hex(0xFAB387),
    warning_soft: hex(0x3E2F2A),
    success: hex(0xA6E3A1),
    success_soft: hex(0x2A3B2E),
    chip: hex(0x313244),
    shape: SOFT,
};

/// Le thème « Sombre », pendant de Clair : mêmes gris bleutés, même accent
/// sarcelle, éclairci pour rester lisible sur fond sombre.
pub const SOMBRE: Colors = Colors {
    background: hex(0x111418),
    surface: hex(0x181C21),
    surface_alt: hex(0x15191D),
    border: hex(0x2A3038),
    input_border: hex(0x3A424D),
    text: hex(0xE6E9EE),
    muted: hex(0xA3ACB9),
    accent: hex(0x2FA58E),
    accent_soft: hex(0x143A34),
    accent_text: hex(0x6FD3BF),
    accent_hover: hex(0x46BBA3),
    on_accent: hex(0x0B1412),
    focus: hex(0x2FA58E),
    danger: hex(0xF28B82),
    danger_soft: hex(0x3A1F1D),
    warning: hex(0xF2B55C),
    warning_soft: hex(0x3A2C17),
    success: hex(0x7FD08A),
    success_soft: hex(0x1F3A26),
    chip: hex(0x252A31),
    shape: SOFT,
};

/// Rosé Pine Dawn — palette de la communauté Rosé Pine (variante claire).
/// Même accent iris que Moon. Le texte secondaire, l'iris du bouton, le rouge
/// (love) et le doré (gold) sont assombris dans leur teinte : sinon, ils
/// n'atteindraient pas 4,5:1 sur les fonds clairs.
pub const ROSE_PINE_DAWN: Colors = Colors {
    background: hex(0xF2E9E1),
    surface: hex(0xFFFAF3),
    surface_alt: hex(0xFAF4ED),
    border: hex(0xDFDAD9),
    input_border: hex(0xCECACD),
    text: hex(0x575279),
    muted: hex(0x6E6A86),
    accent: hex(0x7A63A0),
    accent_soft: hex(0xE9E1F0),
    accent_text: hex(0x5F4A85),
    accent_hover: hex(0x6A5491),
    on_accent: hex(0xFFFAF3),
    focus: hex(0x907AA9),
    danger: hex(0xA8475F),
    danger_soft: hex(0xF6E4E6),
    warning: hex(0x935A12),
    warning_soft: hex(0xF8EAD5),
    success: hex(0x3B6B3A),
    success_soft: hex(0xE3EEDD),
    chip: hex(0xF4EDE8),
    shape: SOFT,
};

/// Rosé Pine Moon — palette de la communauté Rosé Pine (variante sombre).
/// Le texte secondaire (subtle) est un peu éclairci pour atteindre 4,5:1.
pub const ROSE_PINE_MOON: Colors = Colors {
    background: hex(0x232136),
    surface: hex(0x2A273F),
    surface_alt: hex(0x26243A),
    border: hex(0x393552),
    input_border: hex(0x44415A),
    text: hex(0xE0DEF4),
    muted: hex(0x9A96B4),
    accent: hex(0xC4A7E7),
    accent_soft: hex(0x3D3557),
    accent_text: hex(0xD9C6F0),
    accent_hover: hex(0xD9C6F0),
    on_accent: hex(0x232136),
    focus: hex(0xC4A7E7),
    danger: hex(0xEB6F92),
    danger_soft: hex(0x3A2536),
    warning: hex(0xF6C177),
    warning_soft: hex(0x463C35),
    success: hex(0x95C99A),
    success_soft: hex(0x2D3A3A),
    chip: hex(0x393552),
    shape: SOFT,
};

/// Kanagawa (variante Wave) — palette de Tommaso Laurenzi.
pub const KANAGAWA: Colors = Colors {
    background: hex(0x1A1A22),
    surface: hex(0x1F1F28),
    surface_alt: hex(0x1C1C24),
    border: hex(0x2A2A37),
    input_border: hex(0x363646),
    text: hex(0xDCD7BA),
    muted: hex(0xC8C093),
    accent: hex(0x7E9CD8),
    accent_soft: hex(0x223249),
    accent_text: hex(0x9CB4E3),
    accent_hover: hex(0x9CB4E3),
    on_accent: hex(0x1F1F28),
    focus: hex(0x7E9CD8),
    danger: hex(0xFF5D62),
    danger_soft: hex(0x43242B),
    warning: hex(0xFF9E3B),
    warning_soft: hex(0x43311F),
    success: hex(0x98BB6C),
    success_soft: hex(0x2B3328),
    chip: hex(0x2A2A37),
    shape: SOFT,
};

/// Dracula — palette de Zeno Rocha. Le commentaire officiel (6272A4) est
/// trop sombre pour du texte secondaire : on l'éclaircit ; le rouge aussi.
pub const DRACULA: Colors = Colors {
    background: hex(0x21222C),
    surface: hex(0x282A36),
    surface_alt: hex(0x252630),
    border: hex(0x44475A),
    input_border: hex(0x6272A4),
    text: hex(0xF8F8F2),
    muted: hex(0xC8CBDB),
    accent: hex(0xBD93F9),
    accent_soft: hex(0x3F3557),
    accent_text: hex(0xD6BCFB),
    accent_hover: hex(0xD6BCFB),
    on_accent: hex(0x282A36),
    focus: hex(0xBD93F9),
    danger: hex(0xFF6E6E),
    danger_soft: hex(0x4A2A33),
    warning: hex(0xFFB86C),
    warning_soft: hex(0x4A3A2C),
    success: hex(0x50FA7B),
    success_soft: hex(0x2F4A39),
    chip: hex(0x44475A),
    shape: SOFT,
};

/// Tokyo Night (variante Night) — palette d'Enkia.
pub const TOKYO_NIGHT: Colors = Colors {
    background: hex(0x16161E),
    surface: hex(0x1A1B26),
    surface_alt: hex(0x181820),
    border: hex(0x292E42),
    input_border: hex(0x3B4261),
    text: hex(0xC0CAF5),
    muted: hex(0xA9B1D6),
    accent: hex(0x7AA2F7),
    accent_soft: hex(0x283350),
    accent_text: hex(0xA4C0FA),
    accent_hover: hex(0xA4C0FA),
    on_accent: hex(0x1A1B26),
    focus: hex(0x7AA2F7),
    danger: hex(0xF7768E),
    danger_soft: hex(0x3F2533),
    warning: hex(0xFF9E64),
    warning_soft: hex(0x3F2E27),
    success: hex(0x9ECE6A),
    success_soft: hex(0x2A3A2A),
    chip: hex(0x292E42),
    shape: SOFT,
};

/// Everforest (sombre, contraste moyen) — palette de Sainnhe Park.
/// Les fonds rouge et jaune officiels sont assombris pour que le texte
/// d'alerte posé dessus atteigne 4,5:1.
pub const EVERFOREST: Colors = Colors {
    background: hex(0x232A2E),
    surface: hex(0x2D353B),
    surface_alt: hex(0x293034),
    border: hex(0x3D484D),
    input_border: hex(0x475258),
    text: hex(0xD3C6AA),
    muted: hex(0x9DA9A0),
    accent: hex(0xA7C080),
    accent_soft: hex(0x425047),
    accent_text: hex(0xC3D6A3),
    accent_hover: hex(0xBFD39E),
    on_accent: hex(0x2D353B),
    focus: hex(0xA7C080),
    danger: hex(0xE67E80),
    danger_soft: hex(0x3D3033),
    warning: hex(0xE69875),
    warning_soft: hex(0x3B3630),
    success: hex(0xA7C080),
    success_soft: hex(0x3C4841),
    chip: hex(0x3D484D),
    shape: SOFT,
};

/// Gruvbox clair (contraste moyen) — pendant du Gruvbox sombre, même accent
/// jaune, assombri pour porter un texte clair à 4,5:1.
pub const GRUVBOX_LIGHT: Colors = Colors {
    background: hex(0xF2E5BC),
    surface: hex(0xFBF1C7),
    surface_alt: hex(0xF7EBC2),
    border: hex(0xD5C4A1),
    input_border: hex(0xBDAE93),
    text: hex(0x3C3836),
    muted: hex(0x665C54),
    accent: hex(0x8F5A0E),
    accent_soft: hex(0xF2DFAE),
    accent_text: hex(0x7A4B08),
    accent_hover: hex(0x7A4B08),
    on_accent: hex(0xFBF1C7),
    focus: hex(0x8F5A0E),
    danger: hex(0x9D0006),
    danger_soft: hex(0xF5D5C3),
    warning: hex(0xAF3A03),
    warning_soft: hex(0xF6DDB9),
    success: hex(0x5F5C0B),
    success_soft: hex(0xEBE5B4),
    chip: hex(0xEBDBB2),
    shape: SOFT,
};

// ───────────────────────── Accents ─────────────────────────

/// Une famille de teintes d'accent. C'est elle que le praticien choisit et
/// que l'on enregistre : elle le suit d'un thème à l'autre (« Vert » en
/// Latte reste « Vert » en Mocha), avec repli sur l'accent d'origine quand
/// le thème ne la propose pas.
///
/// Aucune teinte ajoutée ne ressemble à une pastille de drapeau (rouge,
/// orange, jaune, bleu, noir) ; `Bleu` et `Jaune` n'existent que comme
/// accent d'origine d'un thème (Nord, Kanagawa, Tokyo Night ; Gruvbox).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hue {
    Sarcelle,
    Violet,
    Lavande,
    Vert,
    Rose,
    Bleu,
    Jaune,
}

impl Hue {
    pub const ALL: [Hue; 7] = [
        Hue::Sarcelle,
        Hue::Violet,
        Hue::Lavande,
        Hue::Vert,
        Hue::Rose,
        Hue::Bleu,
        Hue::Jaune,
    ];

    /// Le code enregistré dans le profil (stable).
    pub fn code(self) -> &'static str {
        match self {
            Hue::Sarcelle => "sarcelle",
            Hue::Violet => "violet",
            Hue::Lavande => "lavande",
            Hue::Vert => "vert",
            Hue::Rose => "rose",
            Hue::Bleu => "bleu",
            Hue::Jaune => "jaune",
        }
    }

    /// Code vide (jamais choisi) ou inconnu (version future) : aucune teinte,
    /// donc l'accent d'origine du thème.
    pub fn from_code(code: &str) -> Option<Hue> {
        Self::ALL.into_iter().find(|h| h.code() == code)
    }
}

/// Les six couleurs qui découlent d'un accent (mêmes champs, même sens que
/// dans `Colors`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AccentColors {
    pub accent: Color,
    pub accent_soft: Color,
    pub accent_text: Color,
    pub accent_hover: Color,
    pub on_accent: Color,
    pub focus: Color,
}

/// Un accent proposé par un thème : sa teinte, son nom affiché (celui de la
/// palette d'origine quand elle en a un : « Mauve » chez Catppuccin, « Iris »
/// chez Rosé Pine) et ses couleurs.
#[derive(Debug, Clone, Copy)]
pub struct AccentChoice {
    pub hue: Hue,
    pub label: &'static str,
    pub colors: AccentColors,
}

impl Colors {
    /// Les couleurs d'accent de cette palette.
    pub const fn accent_colors(&self) -> AccentColors {
        AccentColors {
            accent: self.accent,
            accent_soft: self.accent_soft,
            accent_text: self.accent_text,
            accent_hover: self.accent_hover,
            on_accent: self.on_accent,
            focus: self.focus,
        }
    }

    /// Cette palette avec d'autres couleurs d'accent.
    pub const fn with_accent(&self, a: AccentColors) -> Colors {
        Colors {
            accent: a.accent,
            accent_soft: a.accent_soft,
            accent_text: a.accent_text,
            accent_hover: a.accent_hover,
            on_accent: a.on_accent,
            focus: a.focus,
            ..*self
        }
    }
}

/// L'accent d'origine d'un thème : ses propres couleurs, inchangées.
const fn origin(hue: Hue, label: &'static str, c: &Colors) -> AccentChoice {
    AccentChoice {
        hue,
        label,
        colors: c.accent_colors(),
    }
}

/// Un accent ajouté : bouton, bouton survolé, fond doux (menu actif) et texte
/// d'accent. Le texte posé sur le bouton reste celui du thème, et la bordure
/// de focus reprend le bouton.
const fn extra(
    hue: Hue,
    label: &'static str,
    theme: &Colors,
    [accent, hover, soft, text]: [u32; 4],
) -> AccentChoice {
    AccentChoice {
        hue,
        label,
        colors: AccentColors {
            accent: hex(accent),
            accent_soft: hex(soft),
            accent_text: hex(text),
            accent_hover: hex(hover),
            on_accent: theme.on_accent,
            focus: hex(accent),
        },
    }
}

// Les accents de chaque thème, l'origine en premier. Valeurs tirées des
// palettes officielles, assombries (thèmes clairs) ou éclaircies (thèmes
// sombres) dans leur teinte pour que le texte reste à 4,5:1 ; le test de
// contraste en bas de fichier les vérifie toutes. Détail des choix :
// specs/008-theme-accents/research.md.

static CLAIR_ACCENTS: [AccentChoice; 4] = [
    origin(Hue::Sarcelle, "Sarcelle", &CLAIR),
    extra(
        Hue::Vert,
        "Vert",
        &CLAIR,
        [0x2E7D32, 0x2B762F, 0xE2EDE2, 0x29702D],
    ),
    extra(
        Hue::Violet,
        "Violet",
        &CLAIR,
        [0x6D3FC0, 0x5E35A8, 0xEBE4F6, 0x5E35A8],
    ),
    extra(
        Hue::Rose,
        "Rose",
        &CLAIR,
        [0xB0306F, 0x9A295F, 0xF4E2EB, 0x9A295F],
    ),
];
static SOMBRE_ACCENTS: [AccentChoice; 4] = [
    origin(Hue::Sarcelle, "Sarcelle", &SOMBRE),
    extra(
        Hue::Vert,
        "Vert",
        &SOMBRE,
        [0x4CAF50, 0x79C37C, 0x22392A, 0x82C784],
    ),
    extra(
        Hue::Violet,
        "Violet",
        &SOMBRE,
        [0x9D7BE0, 0xB69CE8, 0x332F47, 0xBAA3E9],
    ),
    extra(
        Hue::Rose,
        "Rose",
        &SOMBRE,
        [0xE0679F, 0xE88DB7, 0x402B3A, 0xE995BC],
    ),
];
static LATTE_ACCENTS: [AccentChoice; 5] = [
    origin(Hue::Violet, "Mauve", &CATPPUCCIN_LATTE),
    // La lavande de Catppuccin est la seule teinte voisine du bleu des
    // drapeaux qu'on admette (demandée explicitement) : plus claire et plus
    // violette que la pastille bleue.
    extra(
        Hue::Lavande,
        "Lavande",
        &CATPPUCCIN_LATTE,
        [0x5767C0, 0x4B59A5, 0xDEE2F6, 0x47549D],
    ),
    extra(
        Hue::Vert,
        "Vert",
        &CATPPUCCIN_LATTE,
        [0x327D22, 0x2C6E1E, 0xD6E6D9, 0x29671C],
    ),
    extra(
        Hue::Sarcelle,
        "Sarcelle",
        &CATPPUCCIN_LATTE,
        [0x13787D, 0x116A6E, 0xD1E4E8, 0x106569],
    ),
    extra(
        Hue::Rose,
        "Rose",
        &CATPPUCCIN_LATTE,
        [0x9F508A, 0x8C4679, 0xEEE0EF, 0x864374],
    ),
];
static MOCHA_ACCENTS: [AccentChoice; 5] = [
    origin(Hue::Violet, "Mauve", &CATPPUCCIN_MOCHA),
    extra(
        Hue::Lavande,
        "Lavande",
        &CATPPUCCIN_MOCHA,
        [0xB4BEFE, 0xC7CEFE, 0x3C3E58, 0xCAD2FE],
    ),
    extra(
        Hue::Vert,
        "Vert",
        &CATPPUCCIN_MOCHA,
        [0xA6E3A1, 0xBCEAB8, 0x394545, 0xC1EBBD],
    ),
    extra(
        Hue::Sarcelle,
        "Sarcelle",
        &CATPPUCCIN_MOCHA,
        [0x94E2D5, 0xAFE9E0, 0x36454F, 0xB4EBE2],
    ),
    extra(
        Hue::Rose,
        "Rose",
        &CATPPUCCIN_MOCHA,
        [0xF5C2E7, 0xF8D1ED, 0x493F53, 0xF8D4EE],
    ),
];
static DRACULA_ACCENTS: [AccentChoice; 3] = [
    origin(Hue::Violet, "Violet", &DRACULA),
    extra(
        Hue::Vert,
        "Vert",
        &DRACULA,
        [0x50FA7B, 0x7CFB9C, 0x305444, 0x84FCA3],
    ),
    extra(
        Hue::Rose,
        "Rose",
        &DRACULA,
        [0xFF79C6, 0xFF9AD4, 0x533A53, 0xFFA1D7],
    ),
];
static EVERFOREST_ACCENTS: [AccentChoice; 3] = [
    origin(Hue::Vert, "Vert", &EVERFOREST),
    extra(
        Hue::Sarcelle,
        "Sarcelle",
        &EVERFOREST,
        [0x7FBBB3, 0x9FCCC6, 0x3D5053, 0xA5CFCA],
    ),
    extra(
        Hue::Rose,
        "Rose",
        &EVERFOREST,
        [0xD699B6, 0xE0B2C8, 0x4F4954, 0xE2B8CC],
    ),
];
static GRUVBOX_LIGHT_ACCENTS: [AccentChoice; 3] = [
    origin(Hue::Jaune, "Jaune", &GRUVBOX_LIGHT),
    extra(
        Hue::Vert,
        "Vert",
        &GRUVBOX_LIGHT,
        [0x417956, 0x396A4C, 0xE1E0B7, 0x356347],
    ),
    extra(
        Hue::Rose,
        "Rose",
        &GRUVBOX_LIGHT,
        [0x8F3F71, 0x7E3763, 0xECD8BB, 0x7E3763],
    ),
];
static GRUVBOX_ACCENTS: [AccentChoice; 3] = [
    origin(Hue::Jaune, "Jaune", &GRUVBOX),
    extra(
        Hue::Vert,
        "Vert",
        &GRUVBOX,
        [0x8EC07C, 0xAAD09D, 0x444D3E, 0xB0D3A3],
    ),
    extra(
        Hue::Rose,
        "Rose",
        &GRUVBOX,
        [0xBD7B99, 0xCE9CB2, 0x4E3F44, 0xD1A3B8],
    ),
];
static KANAGAWA_ACCENTS: [AccentChoice; 4] = [
    origin(Hue::Bleu, "Bleu", &KANAGAWA),
    extra(
        Hue::Violet,
        "Violet",
        &KANAGAWA,
        [0x957FB8, 0xB09FCA, 0x373245, 0xB5A5CD],
    ),
    extra(
        Hue::Vert,
        "Vert",
        &KANAGAWA,
        [0x98BB6C, 0xB2CC91, 0x373E36, 0xB7CF98],
    ),
    extra(
        Hue::Sarcelle,
        "Sarcelle",
        &KANAGAWA,
        [0x7AA89F, 0x9BBEB7, 0x313A40, 0xA2C2BC],
    ),
];
static NORD_ACCENTS: [AccentChoice; 3] = [
    origin(Hue::Bleu, "Bleu", &NORD),
    extra(
        Hue::Vert,
        "Vert",
        &NORD,
        [0xA3BE8C, 0xBACEA9, 0x4A545A, 0xBFD2AE],
    ),
    extra(
        Hue::Rose,
        "Rose",
        &NORD,
        [0xB690AF, 0xC8ACC3, 0x434858, 0xCCB1C7],
    ),
];
// Rosé Pine n'a ni vert ni second violet, et son rose (« rose », « love »)
// est trop proche du rouge des drapeaux : seulement deux accents.
static ROSE_PINE_DAWN_ACCENTS: [AccentChoice; 2] = [
    origin(Hue::Violet, "Iris", &ROSE_PINE_DAWN),
    extra(
        Hue::Sarcelle,
        "Sarcelle",
        &ROSE_PINE_DAWN,
        [0x477982, 0x406D75, 0xE7ECE7, 0x3C666D],
    ),
];
static ROSE_PINE_MOON_ACCENTS: [AccentChoice; 2] = [
    origin(Hue::Violet, "Iris", &ROSE_PINE_MOON),
    extra(
        Hue::Sarcelle,
        "Sarcelle",
        &ROSE_PINE_MOON,
        [0x9CCFD8, 0xB5DBE2, 0x41495E, 0xBADDE4],
    ),
];
static TOKYO_NIGHT_ACCENTS: [AccentChoice; 4] = [
    origin(Hue::Bleu, "Bleu", &TOKYO_NIGHT),
    extra(
        Hue::Violet,
        "Violet",
        &TOKYO_NIGHT,
        [0xBB9AF7, 0xCCB3F9, 0x3A3450, 0xCFB8F9],
    ),
    extra(
        Hue::Vert,
        "Vert",
        &TOKYO_NIGHT,
        [0x9ECE6A, 0xB6DA8F, 0x343F34, 0xBBDD97],
    ),
    extra(
        Hue::Sarcelle,
        "Sarcelle",
        &TOKYO_NIGHT,
        [0x73DACA, 0x96E3D7, 0x2C4147, 0x9DE5DA],
    ),
];

/// Les thèmes disponibles, choisis dans les paramètres. L'ordre est celui
/// du menu : Clair et Sombre d'abord, puis les familles par ordre
/// alphabétique, variante claire avant la sombre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ThemeName {
    #[default]
    Clair,
    Sombre,
    CatppuccinLatte,
    CatppuccinMocha,
    Dracula,
    Everforest,
    GruvboxLight,
    Gruvbox,
    Kanagawa,
    Nord,
    RosePineDawn,
    RosePineMoon,
    TokyoNight,
}

impl ThemeName {
    pub const ALL: [ThemeName; 13] = [
        ThemeName::Clair,
        ThemeName::Sombre,
        ThemeName::CatppuccinLatte,
        ThemeName::CatppuccinMocha,
        ThemeName::Dracula,
        ThemeName::Everforest,
        ThemeName::GruvboxLight,
        ThemeName::Gruvbox,
        ThemeName::Kanagawa,
        ThemeName::Nord,
        ThemeName::RosePineDawn,
        ThemeName::RosePineMoon,
        ThemeName::TokyoNight,
    ];

    pub fn colors(self) -> &'static Colors {
        match self {
            ThemeName::Clair => &CLAIR,
            ThemeName::Sombre => &SOMBRE,
            ThemeName::CatppuccinLatte => &CATPPUCCIN_LATTE,
            ThemeName::CatppuccinMocha => &CATPPUCCIN_MOCHA,
            ThemeName::Dracula => &DRACULA,
            ThemeName::Everforest => &EVERFOREST,
            ThemeName::GruvboxLight => &GRUVBOX_LIGHT,
            ThemeName::Gruvbox => &GRUVBOX,
            ThemeName::Kanagawa => &KANAGAWA,
            ThemeName::Nord => &NORD,
            ThemeName::RosePineDawn => &ROSE_PINE_DAWN,
            ThemeName::RosePineMoon => &ROSE_PINE_MOON,
            ThemeName::TokyoNight => &TOKYO_NIGHT,
        }
    }

    /// Le code enregistré dans les paramètres (stable, indépendant du libellé :
    /// « gruvbox » s'affiche « Gruvbox sombre » mais garde son code).
    pub fn code(self) -> &'static str {
        match self {
            ThemeName::Clair => "clair",
            ThemeName::Sombre => "sombre",
            ThemeName::CatppuccinLatte => "catppuccin-latte",
            ThemeName::CatppuccinMocha => "catppuccin-mocha",
            ThemeName::Dracula => "dracula",
            ThemeName::Everforest => "everforest",
            ThemeName::GruvboxLight => "gruvbox-light",
            ThemeName::Gruvbox => "gruvbox",
            ThemeName::Kanagawa => "kanagawa",
            ThemeName::Nord => "nord",
            ThemeName::RosePineDawn => "rose-pine-dawn",
            ThemeName::RosePineMoon => "rose-pine-moon",
            ThemeName::TokyoNight => "tokyo-night",
        }
    }

    /// Thème inconnu (paramètres d'une version future, par exemple) : défaut.
    pub fn from_code(code: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|t| t.code() == code)
            .unwrap_or_default()
    }

    pub fn label(self) -> &'static str {
        match self {
            ThemeName::Clair => "Clair (par défaut)",
            ThemeName::Sombre => "Sombre",
            ThemeName::CatppuccinLatte => "Catppuccin Latte",
            ThemeName::CatppuccinMocha => "Catppuccin Mocha",
            ThemeName::Dracula => "Dracula",
            ThemeName::Everforest => "Everforest",
            ThemeName::GruvboxLight => "Gruvbox clair",
            ThemeName::Gruvbox => "Gruvbox sombre",
            ThemeName::Kanagawa => "Kanagawa",
            ThemeName::Nord => "Nord",
            ThemeName::RosePineDawn => "Rosé Pine Dawn",
            ThemeName::RosePineMoon => "Rosé Pine Moon",
            ThemeName::TokyoNight => "Tokyo Night",
        }
    }

    /// Les accents proposés par ce thème, l'accent d'origine en premier.
    pub fn accents(self) -> &'static [AccentChoice] {
        match self {
            ThemeName::Clair => &CLAIR_ACCENTS,
            ThemeName::Sombre => &SOMBRE_ACCENTS,
            ThemeName::CatppuccinLatte => &LATTE_ACCENTS,
            ThemeName::CatppuccinMocha => &MOCHA_ACCENTS,
            ThemeName::Dracula => &DRACULA_ACCENTS,
            ThemeName::Everforest => &EVERFOREST_ACCENTS,
            ThemeName::GruvboxLight => &GRUVBOX_LIGHT_ACCENTS,
            ThemeName::Gruvbox => &GRUVBOX_ACCENTS,
            ThemeName::Kanagawa => &KANAGAWA_ACCENTS,
            ThemeName::Nord => &NORD_ACCENTS,
            ThemeName::RosePineDawn => &ROSE_PINE_DAWN_ACCENTS,
            ThemeName::RosePineMoon => &ROSE_PINE_MOON_ACCENTS,
            ThemeName::TokyoNight => &TOKYO_NIGHT_ACCENTS,
        }
    }
}

/// Ce qui est affiché : un thème et la teinte d'accent préférée du
/// praticien (`None` : jamais choisie, donc l'accent d'origine).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Look {
    pub theme: ThemeName,
    pub hue: Option<Hue>,
}

impl Look {
    pub fn new(theme: ThemeName, hue: Option<Hue>) -> Self {
        Self { theme, hue }
    }

    /// Le thème et l'accent enregistrés dans un profil.
    pub fn from_profile(profile: &crate::model::practitioner::Profile) -> Self {
        Self::new(
            ThemeName::from_code(&profile.theme),
            Hue::from_code(&profile.accent),
        )
    }

    /// L'accent affiché : la teinte préférée si le thème la propose, sinon
    /// l'accent d'origine.
    pub fn accent(self) -> &'static AccentChoice {
        let accents = self.theme.accents();
        accents
            .iter()
            .find(|a| Some(a.hue) == self.hue)
            .unwrap_or(&accents[0])
    }

    /// La palette complète. Avec l'accent d'origine, c'est exactement celle
    /// du thème (même adresse : rien ne change pour qui ne choisit pas
    /// d'accent). Sinon, une copie du thème avec les couleurs de l'accent,
    /// construite une seule fois puis gardée (les vues reçoivent des
    /// `&'static Colors` ; il y a au plus quelques dizaines de couples).
    pub fn colors(self) -> &'static Colors {
        use std::collections::HashMap;
        use std::sync::{LazyLock, Mutex};

        static CACHE: LazyLock<Mutex<HashMap<(ThemeName, Hue), &'static Colors>>> =
            LazyLock::new(|| Mutex::new(HashMap::new()));

        let base = self.theme.colors();
        let accent = self.accent();
        if accent.hue == self.theme.accents()[0].hue {
            return base;
        }
        let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        cache
            .entry((self.theme, accent.hue))
            .or_insert_with(|| Box::leak(Box::new(base.with_accent(accent.colors))))
    }

    /// Nom du thème Iced : il change avec l'accent, pour qu'Iced ne garde
    /// pas les couleurs d'un autre accent du même thème.
    pub fn label(self) -> String {
        format!("{} · {}", self.theme.label(), self.accent().label)
    }
}

/// Le thème Iced correspondant à une palette (y compris une palette
/// intermédiaire pendant un fondu de thème), utilisé par les widgets que
/// l'on ne stylise pas nous-mêmes (barres de défilement, cases à cocher…).
pub fn iced_theme_for(c: &Colors, name: &str) -> Theme {
    Theme::custom(
        name.to_string(),
        Palette {
            background: c.background,
            text: c.text,
            primary: c.accent,
            success: c.accent,
            warning: c.warning,
            danger: c.danger,
        },
    )
}

// ───────────────────────── Fondu entre deux thèmes ─────────────────────────

/// Nombre de palettes intermédiaires d'un fondu de thème (un pas toutes les
/// ~19 ms pour un fondu de 300 ms : invisible à l'œil).
pub const THEME_STEPS: u8 = 16;

/// Nombre maximal de palettes intermédiaires gardées en mémoire. Au-delà,
/// les changements de thème deviennent instantanés.
const BLEND_CACHE_MAX: usize = 4096;

/// Luminance relative d'une couleur (définition WCAG 2).
fn luminance(c: Color) -> f32 {
    0.2126 * to_linear(c.r) + 0.7152 * to_linear(c.g) + 0.0722 * to_linear(c.b)
}

/// Rapport de contraste entre deux couleurs, de 1:1 à 21:1.
fn contrast(a: Color, b: Color) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// sRGB → lumière linéaire (une composante).
fn to_linear(v: f32) -> f32 {
    if v <= 0.040_45 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// Lumière linéaire → sRGB (une composante).
fn to_srgb(v: f32) -> f32 {
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

/// Mélange de deux couleurs, en lumière linéaire : le milieu d'un blanc et
/// d'un noir est alors un gris clair (moitié de la lumière), sur lequel le
/// texte foncé reste lisible. Exact aux extrémités (`t = 0` donne `a`,
/// `t = 1` donne `b`).
fn mix(a: Color, b: Color, t: f32) -> Color {
    if t <= 0.0 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    let ch = |x: f32, y: f32| to_srgb(to_linear(x) * (1.0 - t) + to_linear(y) * t);
    Color {
        r: ch(a.r, b.r),
        g: ch(a.g, b.g),
        b: ch(a.b, b.b),
        a: a.a * (1.0 - t) + b.a * t,
    }
}

/// Mélange de deux palettes : `t = 0` donne `a`, `t = 1` donne `b`. Chaque
/// couleur est mélangée composante par composante ; la forme (arrondis,
/// bordures) ne se mélange pas : celle de `a` jusqu'à mi-chemin, puis celle
/// de `b`.
///
/// Les couleurs de texte, elles, ne se mélangent pas : à chaque pas, on
/// garde celles des deux thèmes qui contrastent le mieux avec le fond du
/// moment. Sans cela, à mi-fondu entre un thème clair et un sombre, texte
/// et fond deviendraient tous deux gris moyen, et illisibles. Le texte
/// reste ainsi franchement clair ou foncé sur un fond qui, lui, passe en
/// douceur.
pub fn blend(a: &Colors, b: &Colors, t: f32) -> Colors {
    let t = t.clamp(0.0, 1.0);
    let m = |x: Color, y: Color| mix(x, y, t);
    let surface = m(a.surface, b.surface);
    let use_b = contrast(b.text, surface) >= contrast(a.text, surface);
    let fg = |x: Color, y: Color| if use_b { y } else { x };
    // Quelque part entre un fond sombre et un fond clair, le fond passe par
    // un gris où aucun texte des deux thèmes n'est assez lisible : pour ces
    // un ou deux pas, du noir ou du blanc pur (au moins 4,5:1 sur ce gris).
    let text = {
        let chosen = fg(a.text, b.text);
        if contrast(chosen, surface) >= 4.5 {
            chosen
        } else if contrast(Color::BLACK, surface) >= contrast(Color::WHITE, surface) {
            Color::BLACK
        } else {
            Color::WHITE
        }
    };
    Colors {
        background: m(a.background, b.background),
        surface: m(a.surface, b.surface),
        surface_alt: m(a.surface_alt, b.surface_alt),
        border: m(a.border, b.border),
        input_border: m(a.input_border, b.input_border),
        text,
        muted: fg(a.muted, b.muted),
        accent: m(a.accent, b.accent),
        accent_soft: m(a.accent_soft, b.accent_soft),
        accent_text: fg(a.accent_text, b.accent_text),
        accent_hover: m(a.accent_hover, b.accent_hover),
        on_accent: fg(a.on_accent, b.on_accent),
        focus: m(a.focus, b.focus),
        danger: m(a.danger, b.danger),
        danger_soft: m(a.danger_soft, b.danger_soft),
        warning: m(a.warning, b.warning),
        warning_soft: m(a.warning_soft, b.warning_soft),
        success: m(a.success, b.success),
        success_soft: m(a.success_soft, b.success_soft),
        chip: m(a.chip, b.chip),
        shape: if t < 0.5 { a.shape } else { b.shape },
    }
}

/// La palette intermédiaire n° `step` (sur `THEME_STEPS`) du fondu de `from`
/// vers `to`.
///
/// Toutes les vues reçoivent des couleurs `&'static Colors` (valables pendant
/// toute la vie du programme). Une palette calculée à la volée ne l'est pas ;
/// on la garde donc une fois pour toutes dans un cache (`Box::leak` la rend
/// permanente). Un fondu crée au plus 15 palettes (≈ 7 Ko) et le cache est
/// borné : plein, il renvoie `None` et l'appelant saute au thème final.
///
/// `from` est identifiée par son adresse : c'est soit un thème, soit une
/// palette intermédiaire déjà gardée (fondu interrompu), donc toujours la
/// même adresse pour les mêmes couleurs.
pub fn blended(from: &'static Colors, to: Look, step: u8) -> Option<&'static Colors> {
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};

    type Key = (usize, Look, u8);
    static CACHE: LazyLock<Mutex<HashMap<Key, &'static Colors>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));

    if step == 0 {
        return Some(from);
    }
    if step >= THEME_STEPS {
        return Some(to.colors());
    }
    let key = (std::ptr::from_ref(from) as usize, to, step);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(found) = cache.get(&key) {
        return Some(found);
    }
    if cache.len() >= BLEND_CACHE_MAX {
        return None;
    }
    let t = f32::from(step) / f32::from(THEME_STEPS);
    let palette: &'static Colors = Box::leak(Box::new(blend(from, to.colors(), t)));
    cache.insert(key, palette);
    Some(palette)
}

/// `Display` permet d'afficher le thème dans un menu déroulant (`pick_list`
/// a besoin de `ToString`, que `Display` fournit automatiquement).
impl std::fmt::Display for ThemeName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// Graisses de police réutilisables.
pub const SEMIBOLD: Font = Font {
    weight: Weight::Semibold,
    ..Font::DEFAULT
};
pub const BOLD: Font = Font {
    weight: Weight::Bold,
    ..Font::DEFAULT
};

#[cfg(test)]
mod tests {
    use super::*;

    /// Tous les couples thème × accent proposés.
    fn all_looks() -> Vec<Look> {
        ThemeName::ALL
            .into_iter()
            .flat_map(|t| t.accents().iter().map(move |a| Look::new(t, Some(a.hue))))
            .collect()
    }

    fn same(a: &Colors, b: &Colors) -> bool {
        format!("{a:?}") == format!("{b:?}")
    }

    #[test]
    fn le_melange_commence_et_finit_sur_les_palettes() {
        let (a, b) = (&CLAIR, &SOMBRE);
        assert!(same(&blend(a, b, 0.0), a));
        assert!(same(&blend(a, b, 1.0), b));
        let mid = blend(a, b, 0.5);
        let lo = a.background.r.min(b.background.r);
        let hi = a.background.r.max(b.background.r);
        assert!(mid.background.r > lo && mid.background.r < hi);
    }

    #[test]
    fn le_texte_reste_lisible_a_chaque_pas_du_fondu() {
        // Entre chaque paire de thèmes, à chaque pas du fondu, le texte doit
        // rester lisible sur le fond des cartes.
        let looks = all_looks();
        for from in &looks {
            for to in &looks {
                for step in 0..=THEME_STEPS {
                    let t = f32::from(step) / f32::from(THEME_STEPS);
                    let c = blend(from.colors(), to.colors(), t);
                    let ratio = contrast(c.text, c.surface);
                    let min = 4.5;
                    assert!(
                        ratio >= min,
                        "{from:?} → {to:?}, pas {step} : contraste {ratio:.2}"
                    );
                }
            }
        }
    }

    #[test]
    fn les_palettes_intermediaires_sont_gardees() {
        let from = ThemeName::Clair.colors();
        assert!(std::ptr::eq(
            blended(from, Look::new(ThemeName::Nord, None), 0).unwrap(),
            from
        ));
        let nord = Look::new(ThemeName::Nord, None);
        let p1 = blended(from, nord, 5).unwrap();
        let p2 = blended(from, nord, 5).unwrap();
        assert!(std::ptr::eq(p1, p2), "même pas → même palette");
        assert!(std::ptr::eq(
            blended(from, nord, THEME_STEPS).unwrap(),
            ThemeName::Nord.colors()
        ));
    }

    #[test]
    fn themes_sombres_et_pastilles() {
        let dark: Vec<bool> = ThemeName::ALL.map(|t| t.colors().is_dark()).to_vec();
        assert_eq!(
            dark,
            [
                false, // Clair
                true,  // Sombre
                false, // Catppuccin Latte
                true,  // Catppuccin Mocha
                true,  // Dracula
                true,  // Everforest
                false, // Gruvbox clair
                true,  // Gruvbox sombre
                true,  // Kanagawa
                true,  // Nord
                false, // Rosé Pine Dawn
                true,  // Rosé Pine Moon
                true,  // Tokyo Night
            ]
        );
        let dots = [
            FlagDot::Red,
            FlagDot::Orange,
            FlagDot::Yellow,
            FlagDot::Blue,
            FlagDot::Black,
        ];
        for theme in ThemeName::ALL {
            let c = theme.colors();
            // Cinq teintes bien distinctes deux à deux (distance entre les
            // couleurs, pas contraste : orange et jaune ont une luminosité
            // voisine mais se distinguent par la teinte).
            for (i, a) in dots.iter().enumerate() {
                for b in &dots[i + 1..] {
                    let (x, y) = (c.flag_dot(*a), c.flag_dot(*b));
                    let distance =
                        ((x.r - y.r).powi(2) + (x.g - y.g).powi(2) + (x.b - y.b).powi(2)).sqrt();
                    assert!(distance > 0.15, "{theme:?} : {a:?} / {b:?}");
                }
            }
            // Le liseré se détache du fond de la carte.
            let ring = c.flag_ring();
            assert!(ring.a > 0.0);
        }
    }

    #[test]
    fn codes_des_teintes() {
        for hue in Hue::ALL {
            assert_eq!(Hue::from_code(hue.code()), Some(hue));
        }
        assert_eq!(Hue::from_code(""), None, "jamais choisie");
        assert_eq!(Hue::from_code("turquoise-future"), None, "inconnue");
    }

    #[test]
    fn l_accent_d_origine_ne_change_rien() {
        // Même adresse que la palette du thème : pas un pixel de différence
        // pour qui ne choisit pas d'accent, ou choisit celui d'origine.
        for theme in ThemeName::ALL {
            let origin = theme.accents()[0].hue;
            for hue in [None, Some(origin)] {
                assert!(std::ptr::eq(Look::new(theme, hue).colors(), theme.colors()));
            }
        }
    }

    #[test]
    fn une_teinte_absente_du_theme_donne_l_origine() {
        // Rosé Pine ne propose pas de vert.
        let look = Look::new(ThemeName::RosePineMoon, Some(Hue::Vert));
        assert_eq!(look.accent().label, "Iris");
        assert!(std::ptr::eq(
            look.colors(),
            ThemeName::RosePineMoon.colors()
        ));
    }

    #[test]
    fn un_accent_ne_change_que_les_couleurs_d_accent() {
        let base = ThemeName::CatppuccinLatte.colors();
        let vert = Look::new(ThemeName::CatppuccinLatte, Some(Hue::Vert));
        let c = vert.colors();
        assert_eq!(c.accent, hex(0x327D22));
        assert_eq!(c.focus, hex(0x327D22));
        assert_eq!(c.on_accent, base.on_accent);
        // Fonds, texte, alertes et drapeaux : inchangés (FR-013).
        assert_eq!(c.background, base.background);
        assert_eq!(c.text, base.text);
        assert_eq!(c.danger, base.danger);
        assert_eq!(c.warning, base.warning);
        assert_eq!(c.flag_dot(FlagDot::Blue), base.flag_dot(FlagDot::Blue));
        // Même palette d'un appel à l'autre.
        assert!(std::ptr::eq(c, vert.colors()));
    }

    /// Teinte (0–360°) et saturation (0–1, au sens TSL) d'une couleur.
    fn hue_and_saturation(c: Color) -> (f32, f32) {
        let (max, min) = (c.r.max(c.g).max(c.b), c.r.min(c.g).min(c.b));
        let d = max - min;
        let l = (max + min) / 2.0;
        let sat = if d == 0.0 {
            0.0
        } else {
            d / (1.0 - (2.0 * l - 1.0).abs())
        };
        let hue = if d == 0.0 {
            0.0
        } else if max == c.r {
            60.0 * ((c.g - c.b) / d).rem_euclid(6.0)
        } else if max == c.g {
            60.0 * ((c.b - c.r) / d + 2.0)
        } else {
            60.0 * ((c.r - c.g) / d + 4.0)
        };
        (hue, sat)
    }

    fn hue_gap(a: f32, b: f32) -> f32 {
        let d = (a - b).abs() % 360.0;
        d.min(360.0 - d)
    }

    #[test]
    fn les_listes_d_accents_sont_bien_formees() {
        for theme in ThemeName::ALL {
            let accents = theme.accents();
            assert!((2..=8).contains(&accents.len()), "{theme:?}");
            // L'origine en premier, avec les couleurs du thème.
            assert_eq!(
                accents[0].colors,
                theme.colors().accent_colors(),
                "{theme:?}"
            );
            let hues: std::collections::HashSet<_> = accents.iter().map(|a| a.hue).collect();
            assert_eq!(hues.len(), accents.len(), "{theme:?} : teinte en double");
            for a in &accents[1..] {
                assert!(
                    !matches!(a.hue, Hue::Bleu | Hue::Jaune),
                    "{theme:?} : {} n'existe qu'en origine",
                    a.label
                );
            }
        }
        // Les teintes demandées (SC-003).
        for theme in [ThemeName::CatppuccinLatte, ThemeName::CatppuccinMocha] {
            for hue in [Hue::Violet, Hue::Vert, Hue::Lavande] {
                assert!(
                    theme.accents().iter().any(|a| a.hue == hue),
                    "{theme:?} {hue:?}"
                );
            }
        }
        // Clair et Sombre restent jumeaux (FR-003).
        let hues = |t: ThemeName| t.accents().iter().map(|a| a.hue).collect::<Vec<_>>();
        assert_eq!(hues(ThemeName::Clair), hues(ThemeName::Sombre));
    }

    #[test]
    fn aucun_accent_ajoute_ne_ressemble_a_un_drapeau() {
        // Hors accent d'origine, au moins 25° de teinte d'écart avec chaque
        // pastille de drapeau, et une vraie couleur (pas un gris ni un noir).
        // Seule exception : la lavande de Catppuccin, demandée.
        let dots = [
            FlagDot::Red,
            FlagDot::Orange,
            FlagDot::Yellow,
            FlagDot::Blue,
        ];
        for theme in ThemeName::ALL {
            let c = theme.colors();
            for a in &theme.accents()[1..] {
                let (hue, sat) = hue_and_saturation(a.colors.accent);
                assert!(sat > 0.2, "{theme:?} {} : trop gris", a.label);
                if a.hue == Hue::Lavande {
                    continue;
                }
                for dot in dots {
                    let (dot_hue, _) = hue_and_saturation(c.flag_dot(dot));
                    let gap = hue_gap(hue, dot_hue);
                    assert!(gap >= 25.0, "{theme:?} {} ~ {dot:?} ({gap:.0}°)", a.label);
                }
            }
        }
    }

    #[test]
    fn le_calcul_de_contraste_est_juste() {
        // Valeur de référence WCAG : noir sur blanc = 21:1.
        assert!((contrast(Color::BLACK, Color::WHITE) - 21.0).abs() < 0.01);
    }

    #[test]
    fn chaque_theme_est_lisible() {
        // Chaque thème avec chacun de ses accents (FR-005).
        for look in all_looks() {
            let c = look.colors();
            // (texte, fond, où on les trouve) — minimum WCAG AA : 4,5:1.
            let pairs = [
                (c.text, c.background, "texte sur fond"),
                (c.text, c.surface, "texte sur carte"),
                (c.text, c.surface_alt, "texte sur fond secondaire"),
                (c.muted, c.surface, "texte secondaire sur carte"),
                (c.muted, c.surface_alt, "texte secondaire sur liste"),
                (c.on_accent, c.accent, "bouton principal"),
                (c.on_accent, c.accent_hover, "bouton principal survolé"),
                (c.accent_text, c.accent_soft, "menu actif"),
                (c.accent_text, c.surface, "texte d'accent sur carte"),
                (c.danger, c.danger_soft, "alerte"),
                (c.danger, c.surface, "erreur sur carte"),
                (c.warning, c.warning_soft, "mise en garde"),
                (c.warning, c.surface, "mise en garde sur carte"),
                (c.success, c.success_soft, "conclusion rassurante"),
                (c.success, c.surface, "conclusion rassurante sur carte"),
                (c.text, c.chip, "pastille"),
                // Bulle du menu réduit ; les icônes du menu reprennent les
                // couleurs de texte de `nav_item` (paires déjà listées).
                (c.text, c.surface, "bulle d'aide"),
            ];
            for (fg, bg, usage) in pairs {
                let ratio = contrast(fg, bg);
                assert!(
                    ratio >= 4.5,
                    "{} : {usage} trop peu contrasté ({ratio:.2}:1)",
                    look.label()
                );
            }
            // Indicateur de focus : 3:1 suffit pour un élément non textuel.
            let ratio = contrast(c.focus, c.surface);
            assert!(
                ratio >= 3.0,
                "{} : focus peu visible ({ratio:.2}:1)",
                look.label()
            );
        }
    }

    #[test]
    fn liste_des_themes() {
        use ThemeName::*;
        assert_eq!(
            ThemeName::ALL,
            [
                Clair,
                Sombre,
                CatppuccinLatte,
                CatppuccinMocha,
                Dracula,
                Everforest,
                GruvboxLight,
                Gruvbox,
                Kanagawa,
                Nord,
                RosePineDawn,
                RosePineMoon,
                TokyoNight,
            ]
        );
    }

    #[test]
    fn libelles_et_codes_uniques() {
        let labels: std::collections::HashSet<_> =
            ThemeName::ALL.iter().map(|t| t.label()).collect();
        let codes: std::collections::HashSet<_> = ThemeName::ALL.iter().map(|t| t.code()).collect();
        assert_eq!(labels.len(), ThemeName::ALL.len());
        assert_eq!(codes.len(), ThemeName::ALL.len());
    }

    /// Les profils enregistrés en « gruvbox » gardent leur thème, désormais
    /// affiché « Gruvbox sombre », avec les mêmes couleurs.
    #[test]
    fn gruvbox_garde_son_code() {
        let theme = ThemeName::from_code("gruvbox");
        assert_eq!(theme.label(), "Gruvbox sombre");
        assert_eq!(theme.colors().background, GRUVBOX.background);
        assert_eq!(theme.colors().accent, GRUVBOX.accent);
    }

    /// Sombre est le pendant de Clair : un thème sombre, avec un accent de la
    /// même famille (sarcelle : le vert domine, puis le bleu, peu de rouge).
    #[test]
    fn sombre_est_le_pendant_de_clair() {
        let (clair, sombre) = (ThemeName::Clair.colors(), ThemeName::Sombre.colors());
        assert!(!clair.is_dark() && sombre.is_dark());
        for a in [clair.accent, sombre.accent] {
            assert!(a.g > a.b && a.b > a.r, "accent sarcelle attendu : {a:?}");
        }
    }

    /// Un profil enregistré avec un thème retiré s'affiche en Clair.
    #[test]
    fn theme_retire_donne_clair() {
        assert_eq!(ThemeName::from_code("neobrutal"), ThemeName::Clair);
        assert_eq!(ThemeName::from_code("neobrutal-rounded"), ThemeName::Clair);
    }

    #[test]
    fn codes_aller_retour() {
        for theme in ThemeName::ALL {
            assert_eq!(ThemeName::from_code(theme.code()), theme);
        }
        assert_eq!(ThemeName::from_code("inconnu"), ThemeName::Clair);
    }
}
