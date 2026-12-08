//! La page « Modèles de consultation » : la liste des modèles du praticien
//! à gauche, le formulaire du modèle choisi à droite (l'un sous l'autre dans
//! une fenêtre étroite).
//!
//! Le formulaire suit la convention des cartes de « Paramètres » et « Mon
//! profil » : rien n'est enregistré avant « Enregistrer ». Seules les
//! actions qui touchent la base (enregistrer, dupliquer, supprimer, changer
//! de modèle) remontent à l'application ; le reste est traité ici.

use iced::widget::{
    Column, Row, button, checkbox, column, container, pick_list, row, scrollable, space, text,
    text_editor, text_input,
};
use iced::{Alignment, Element, Length};

use super::layout::{Layout, WidthClass};
use super::style;
use crate::model::consultation::TextField;
use crate::model::questionnaire::{Questionnaire, by_code, catalogue};
use crate::model::template::{Level, MAX_AGE_MONTHS, RedFlag, Template, age_label};
use crate::theme::{BOLD, Colors, SEMIBOLD};
use crate::ui::text_area;

#[derive(Debug, Clone)]
pub enum TemplatesMessage {
    /// Ouvrir un modèle de la liste (traité par l'application).
    Select(i64),
    /// « + Nouveau modèle » (traité par l'application).
    New,
    NameChanged(String),
    KeywordInput(String),
    AddKeyword,
    RemoveKeyword(usize),
    /// Saisie de l'âge de proposition, en mois (chiffres seulement).
    AgeInput(String),
    Edit(TextField, text_editor::Action),
    ToggleSpheres,
    FlagLabel(usize, String),
    FlagLevel(usize, Level),
    /// Monter (`true`) ou descendre (`false`) un drapeau dans la liste.
    MoveFlag(usize, bool),
    RemoveFlag(usize),
    AddFlag,
    /// Ajouter / retirer un questionnaire à proposer (code du catalogue).
    AddQuestionnaire(Choice),
    RemoveQuestionnaire(&'static str),
    /// Coche ou décoche une région de tests cliniques.
    ToggleRegion(&'static str),
    ActiveToggled(bool),
    Revert,
    /// Traités par l'application, qui seule peut toucher la base.
    Save,
    Duplicate,
    AskDelete,
    AbortDelete,
    Delete,
}

/// Un questionnaire dans la liste déroulante : `pick_list` demande des
/// éléments affichables (`Display`) et comparables (`PartialEq`).
#[derive(Debug, Clone, Copy)]
pub struct Choice(pub &'static Questionnaire);

impl PartialEq for Choice {
    fn eq(&self, other: &Self) -> bool {
        self.0.code == other.0.code
    }
}

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} — {}", self.0.name, self.0.measures)
    }
}

/// Les champs principaux, dans l'ordre de l'éditeur de consultation (les
/// sphères sont repliables, comme dans la consultation).
const MAIN_FIELDS: [TextField; 5] = [
    TextField::Anamnesis,
    TextField::Examination,
    TextField::Treatment,
    TextField::Diagnosis,
    TextField::Conclusion,
];

/// Le formulaire d'un modèle (nouveau ou existant).
pub struct TemplateForm {
    /// Le modèle en cours de modification. Ses textes vivent dans
    /// `contents` (le widget `text_editor` a besoin de son propre état) et
    /// n'y sont recopiés que par `to_template`.
    draft: Template,
    /// Tel qu'il était à l'ouverture, pour « Annuler les modifications ».
    original: Template,
    contents: Vec<text_editor::Content>,
    keyword_input: String,
    /// L'âge de proposition tel qu'il est tapé (vide : jamais).
    age_input: String,
    show_spheres: bool,
    /// Des modifications ne sont pas encore enregistrées.
    pub dirty: bool,
    /// Message affiché dans le formulaire (mot-clé refusé, nom déjà pris…).
    pub error: Option<String>,
    confirm_delete: bool,
}

impl TemplateForm {
    pub fn new(template: Template) -> Self {
        let contents = TextField::ALL
            .iter()
            .map(|&f| text_editor::Content::with_text(template.body.text(f)))
            .collect();
        let show_spheres = TextField::SPHERES
            .iter()
            .any(|&f| !template.body.text(f).is_empty());
        let age_input = template
            .body
            .max_age_months
            .map(|m| m.to_string())
            .unwrap_or_default();
        Self {
            original: template.clone(),
            draft: template,
            contents,
            keyword_input: String::new(),
            age_input,
            show_spheres,
            dirty: false,
            error: None,
            confirm_delete: false,
        }
    }

    /// Le numéro du modèle ; `None` pour un modèle pas encore enregistré.
    pub fn id(&self) -> Option<i64> {
        self.draft.id
    }

    /// Le modèle tel qu'il est à l'écran, prêt à enregistrer.
    pub fn to_template(&self) -> Template {
        let mut t = self.draft.clone();
        for (field, content) in TextField::ALL.iter().zip(&self.contents) {
            t.body.set_text(*field, content.text());
        }
        t
    }

    fn changed(&mut self) {
        self.dirty = true;
        self.error = None;
        self.confirm_delete = false;
    }

    pub fn update(&mut self, message: TemplatesMessage) {
        let flags = &mut self.draft.body.flags;
        match message {
            TemplatesMessage::NameChanged(name) => {
                self.draft.name = name;
                self.changed();
            }
            TemplatesMessage::KeywordInput(value) => self.keyword_input = value,
            TemplatesMessage::AgeInput(value) => {
                // Chiffres seulement ; une valeur hors limites est refusée à
                // l'enregistrement (`Template::validate`).
                let digits: String = value.chars().filter(char::is_ascii_digit).take(4).collect();
                self.draft.body.max_age_months = digits.parse().ok();
                self.age_input = digits;
                self.changed();
            }
            TemplatesMessage::AddKeyword => {
                match self.draft.body.add_keyword(&self.keyword_input) {
                    Ok(added) => {
                        self.keyword_input.clear();
                        if added {
                            self.changed();
                        }
                    }
                    Err(e) => self.error = Some(e.message().to_string()),
                }
            }
            TemplatesMessage::RemoveKeyword(i) if i < self.draft.body.keywords.len() => {
                self.draft.body.keywords.remove(i);
                self.changed();
            }
            TemplatesMessage::Edit(field, action) => {
                let edit = action.is_edit();
                self.contents[field as usize].perform(action);
                if edit {
                    self.changed();
                }
            }
            TemplatesMessage::ToggleSpheres => self.show_spheres = !self.show_spheres,
            TemplatesMessage::FlagLabel(i, label) if i < flags.len() => {
                flags[i].label = label;
                self.changed();
            }
            TemplatesMessage::FlagLevel(i, level) if i < flags.len() => {
                flags[i].level = level;
                self.changed();
            }
            TemplatesMessage::MoveFlag(i, up) if i < flags.len() => {
                // `checked_sub` : pas de « -1 » pour le premier drapeau.
                let target = if up { i.checked_sub(1) } else { Some(i + 1) };
                if let Some(j) = target.filter(|&j| j < flags.len()) {
                    flags.swap(i, j);
                    self.changed();
                }
            }
            TemplatesMessage::RemoveFlag(i) if i < flags.len() => {
                flags.remove(i);
                self.changed();
            }
            TemplatesMessage::AddFlag => {
                flags.push(RedFlag::new("", Level::Medical));
                self.changed();
            }
            TemplatesMessage::AddQuestionnaire(Choice(q)) => {
                if self.draft.body.add_questionnaire(q.code) {
                    self.changed();
                }
            }
            TemplatesMessage::RemoveQuestionnaire(code) => {
                self.draft.body.remove_questionnaire(code);
                self.changed();
            }
            TemplatesMessage::ToggleRegion(code) => {
                if self.draft.body.toggle_region(code) {
                    self.changed();
                }
            }
            TemplatesMessage::ActiveToggled(on) => {
                self.draft.active = on;
                self.changed();
            }
            TemplatesMessage::Revert => *self = Self::new(self.original.clone()),
            TemplatesMessage::AskDelete => self.confirm_delete = self.draft.id.is_some(),
            TemplatesMessage::AbortDelete => self.confirm_delete = false,
            // Gardes `if i < len` non satisfaites, ou messages de l'application.
            TemplatesMessage::RemoveKeyword(_)
            | TemplatesMessage::FlagLabel(..)
            | TemplatesMessage::FlagLevel(..)
            | TemplatesMessage::MoveFlag(..)
            | TemplatesMessage::RemoveFlag(_)
            | TemplatesMessage::Select(_)
            | TemplatesMessage::New
            | TemplatesMessage::Save
            | TemplatesMessage::Duplicate
            | TemplatesMessage::Delete => {}
        }
    }

    #[cfg(test)]
    pub fn draft(&self) -> &Template {
        &self.draft
    }
}

// ───────────────────────────── Affichage ─────────────────────────────

pub fn view<'a>(
    c: &'static Colors,
    templates: &'a [Template],
    form: Option<&'a TemplateForm>,
    layout: Layout,
) -> Element<'a, TemplatesMessage> {
    let selected = form.and_then(TemplateForm::id);
    let list = list(
        c,
        templates,
        selected,
        form.is_some_and(|f| f.id().is_none()),
    );
    let detail = match form {
        Some(form) => form_card(c, form),
        None => {
            container(text("Choisissez un modèle dans la liste, ou créez-en un.").color(c.muted))
                .padding([20, 22])
                .width(Length::Fill)
                .style(style::card(c))
                .into()
        }
    };
    // Fenêtre étroite : la liste au-dessus du formulaire.
    let body: Element<'a, TemplatesMessage> = if layout.width == WidthClass::Narrow {
        column![list, detail].spacing(20).into()
    } else {
        row![container(list).width(260), detail]
            .spacing(20)
            .align_y(Alignment::Start)
            .into()
    };

    scrollable(
        container(
            column![
                text("Modèles de consultation")
                    .size(22)
                    .font(BOLD)
                    .color(c.text),
                text(
                    "Quand le motif d'une consultation contient un mot-clé d'un modèle actif, \
                     Osteo propose de remplir les champs vides avec sa trame et affiche ses \
                     drapeaux rouges."
                )
                .color(c.muted),
                body,
            ]
            .spacing(20)
            .max_width(1200),
        )
        .padding([24, 32]),
    )
    .height(Length::Fill)
    .into()
}

/// L'état d'un modèle, en pastille : (libellé, texte, fond).
fn status(c: &'static Colors, t: &Template) -> (&'static str, iced::Color, iced::Color) {
    if t.is_example {
        ("Exemple à relire", c.warning, c.warning_soft)
    } else if t.active {
        ("Actif", c.accent_text, c.accent_soft)
    } else {
        ("Brouillon", c.text, c.chip)
    }
}

fn pill<'a, M: 'a>(
    label: &'static str,
    fg: iced::Color,
    bg: iced::Color,
    c: &'static Colors,
) -> Element<'a, M> {
    container(text(label).size(12).font(SEMIBOLD).color(fg))
        .padding([2, 8])
        .style(style::tag(c, bg))
        .into()
}

fn list<'a>(
    c: &'static Colors,
    templates: &'a [Template],
    selected: Option<i64>,
    creating: bool,
) -> Element<'a, TemplatesMessage> {
    let items = templates.iter().filter_map(|t| {
        let id = t.id?;
        let (label, fg, bg) = status(c, t);
        let count =
            |n: usize, one: &str, many: &str| format!("{n} {}", if n > 1 { many } else { one });
        let mut details = format!(
            "{} · {}",
            count(t.body.keywords.len(), "mot-clé", "mots-clés"),
            count(t.body.flags.len(), "drapeau", "drapeaux")
        );
        if let Some(months) = t.body.max_age_months {
            details.push_str(&format!(" · avant {}", age_label(months)));
        }
        if !t.body.regions.is_empty() {
            details.push_str(&format!(
                " · {}",
                count(t.body.regions.len(), "région de tests", "régions de tests")
            ));
        }
        if !t.body.questionnaires.is_empty() {
            details.push_str(&format!(
                " · {}",
                count(
                    t.body.questionnaires.len(),
                    "questionnaire",
                    "questionnaires"
                )
            ));
        }
        Some(
            button(
                column![
                    text(&t.name).font(SEMIBOLD).color(c.text),
                    text(details).size(12).color(c.muted),
                    pill(label, fg, bg, c),
                ]
                .spacing(4),
            )
            .width(Length::Fill)
            .padding([10, 12])
            .style(style::list_item(c, selected == Some(id)))
            .on_press(TemplatesMessage::Select(id))
            .into(),
        )
    });
    column![
        button(text("+ Nouveau modèle").font(SEMIBOLD))
            .width(Length::Fill)
            .padding([10, 14])
            .style(style::primary_button(c))
            .on_press_maybe((!creating).then_some(TemplatesMessage::New)),
        Column::with_children(items).spacing(4),
    ]
    .spacing(14)
    .into()
}

/// Un titre de section du formulaire, avec une aide en dessous.
fn section<'a>(
    c: &'static Colors,
    title: &'static str,
    help: &'static str,
) -> Element<'a, TemplatesMessage> {
    column![
        text(title).size(15).font(BOLD).color(c.text),
        text(help).size(13).color(c.muted),
    ]
    .spacing(2)
    .into()
}

fn form_card<'a>(c: &'static Colors, form: &'a TemplateForm) -> Element<'a, TemplatesMessage> {
    let t = &form.draft;
    let (label, fg, bg) = status(c, t);
    let title = if t.id.is_none() {
        "Nouveau modèle".to_string()
    } else if t.name.trim().is_empty() {
        "Sans nom".to_string()
    } else {
        t.name.clone()
    };
    let mut card = Column::new().spacing(18).push(
        row![
            text(title).size(18).font(BOLD).color(c.text),
            space::horizontal(),
            pill(label, fg, bg, c),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    );
    if t.is_example {
        card = card.push(
            container(
                text(
                    "Modèle d'exemple fourni par Osteo. Relisez et adaptez son contenu \
                     clinique : il ne sera proposé en consultation qu'une fois activé.",
                )
                .size(13)
                .color(c.warning),
            )
            .padding([8, 12])
            .width(Length::Fill)
            .style(style::tag(c, c.warning_soft)),
        );
    }

    // Nom et activation.
    card = card.push(
        column![
            text("Nom").size(13).font(SEMIBOLD).color(c.text),
            text_input("Lombalgie, Cervicalgie…", &t.name)
                .on_input(TemplatesMessage::NameChanged)
                .padding([8, 10])
                .style(style::input(c)),
            checkbox(t.active)
                .label("Proposer ce modèle pendant les consultations")
                .on_toggle(TemplatesMessage::ActiveToggled),
        ]
        .spacing(8),
    );

    // Mots-clés.
    let chips = Row::with_children(t.body.keywords.iter().enumerate().map(|(i, k)| {
        container(
            row![
                text(k).size(13).color(c.text),
                button(text("×").size(13).color(c.muted))
                    .padding([0, 4])
                    .style(style::tab(c, false))
                    .on_press(TemplatesMessage::RemoveKeyword(i)),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .padding([2, 8])
        .style(style::tag(c, c.chip))
        .into()
    }))
    .spacing(6)
    .wrap()
    .vertical_spacing(6);
    card = card.push(
        column![
            section(
                c,
                "Mots-clés",
                "Le modèle est proposé quand le motif contient l'un d'eux, sans tenir compte \
                 des accents ni des majuscules (3 lettres au moins).",
            ),
            chips,
            row![
                text_input("lumbago, tour de rein…", &form.keyword_input)
                    .on_input(TemplatesMessage::KeywordInput)
                    .on_submit(TemplatesMessage::AddKeyword)
                    .padding([8, 10])
                    .style(style::input(c)),
                button(text("Ajouter").font(SEMIBOLD))
                    .padding([8, 14])
                    .style(style::secondary_button(c))
                    .on_press(TemplatesMessage::AddKeyword),
            ]
            .spacing(8),
        ]
        .spacing(8),
    );

    // Âge de proposition.
    let reading = match t.body.max_age_months {
        Some(m) if (1..=MAX_AGE_MONTHS).contains(&m) => format!("= {}", age_label(m)),
        Some(_) => format!("entre 1 et {MAX_AGE_MONTHS} mois"),
        None => "(vide : jamais)".to_string(),
    };
    card = card.push(
        row![
            text("Proposer d'office aux patients de moins de")
                .size(13)
                .color(c.text),
            text_input("", &form.age_input)
                .on_input(TemplatesMessage::AgeInput)
                .padding([6, 8])
                .width(64)
                .style(style::input(c)),
            text("mois").size(13).color(c.text),
            text(reading).size(13).color(c.muted),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );

    // Textes insérés.
    let field = |f: TextField| -> Element<'a, TemplatesMessage> {
        column![
            row![
                text(f.label()).size(13).font(SEMIBOLD).color(c.text),
                space::horizontal(),
            ]
            .align_y(Alignment::Center),
            text_area(c, &form.contents[f as usize], None, move |action| {
                TemplatesMessage::Edit(f, action)
            })
            .placeholder("Rien à insérer")
            .min_height(64)
            .padding(10),
        ]
        .spacing(6)
        .into()
    };
    let mut texts = Column::new().spacing(14).push(section(
        c,
        "Textes insérés",
        "Copiés dans les champs encore vides de la consultation quand le modèle est appliqué.",
    ));
    for f in MAIN_FIELDS {
        texts = texts.push(field(f));
    }
    texts = texts.push(
        button(
            text(if form.show_spheres {
                "▾ Questionnaire des sphères"
            } else {
                "▸ Questionnaire des sphères"
            })
            .font(SEMIBOLD)
            .color(c.accent_text),
        )
        .padding(0)
        .style(style::tab(c, true))
        .on_press(TemplatesMessage::ToggleSpheres),
    );
    if form.show_spheres {
        for f in TextField::SPHERES {
            texts = texts.push(field(f));
        }
    }
    card = card.push(texts);

    // Drapeaux rouges.
    let last = t.body.flags.len().saturating_sub(1);
    let flags = t.body.flags.iter().enumerate().map(|(i, flag)| {
        let levels = Row::with_children(Level::ALL.map(|level| {
            button(text(level.label()).size(13))
                .padding([6, 10])
                .style(style::choice(c, flag.level == level))
                .on_press(TemplatesMessage::FlagLevel(i, level))
                .into()
        }))
        .spacing(4);
        let small = |label: &'static str, message: Option<TemplatesMessage>| {
            button(text(label).size(13))
                .padding([6, 8])
                .style(style::secondary_button(c))
                .on_press_maybe(message)
        };
        row![
            text_input("Signe à écarter", &flag.label)
                .on_input(move |v| TemplatesMessage::FlagLabel(i, v))
                .padding([6, 10])
                .style(style::input(c)),
            levels,
            small("↑", (i > 0).then_some(TemplatesMessage::MoveFlag(i, true))),
            small(
                "↓",
                (i < last).then_some(TemplatesMessage::MoveFlag(i, false))
            ),
            button(text("Retirer").size(13))
                .padding([6, 10])
                .style(style::alert_button(c, false))
                .on_press(TemplatesMessage::RemoveFlag(i)),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into()
    });
    card = card.push(
        column![
            section(
                c,
                "Drapeaux rouges",
                "Signes à écarter avant de traiter. « Urgence » : urgences, pas de traitement. \
                 « Avis médical » : réorienter avant de traiter.",
            ),
            Column::with_children(flags).spacing(8),
            button(text("+ Ajouter un drapeau").font(SEMIBOLD))
                .padding([6, 12])
                .style(style::secondary_button(c))
                .on_press(TemplatesMessage::AddFlag),
        ]
        .spacing(10),
    );

    // Questionnaires à proposer.
    let chosen = t.body.questionnaires.iter().filter_map(|code| {
        let q = by_code(code)?;
        Some(
            container(
                row![
                    text(q.name).size(13).color(c.text),
                    button(text("×").size(13).color(c.muted))
                        .padding([0, 4])
                        .style(style::tab(c, false))
                        .on_press(TemplatesMessage::RemoveQuestionnaire(q.code)),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            )
            .padding([3, 4])
            .style(style::tag(c, c.accent_soft))
            .into(),
        )
    });
    let available: Vec<Choice> = catalogue()
        .iter()
        .filter(|q| !t.body.questionnaires.iter().any(|c| c == q.code))
        .map(Choice)
        .collect();
    card = card.push(
        column![
            section(
                c,
                "Questionnaires à proposer",
                "Facultatif. Quand ce modèle est appliqué, ces questionnaires apparaissent en \
                 tête des recommandations, avec la mention « modèle ».",
            ),
            Row::with_children(chosen)
                .spacing(6)
                .wrap()
                .vertical_spacing(6),
            pick_list(
                available,
                None::<Choice>,
                TemplatesMessage::AddQuestionnaire
            )
            .placeholder("+ Ajouter un questionnaire du catalogue")
            .padding([6, 10])
            .style(style::dropdown(c))
            .menu_style(style::dropdown_menu(c)),
        ]
        .spacing(10),
    );

    // Régions de tests cliniques cochées d'office.
    let mut regions = Row::new().spacing(6);
    for r in &crate::model::clinical::catalogue::REGIONS {
        let on = t.body.regions.iter().any(|x| x == r.code);
        regions = regions.push(
            button(
                text(r.label)
                    .size(12)
                    .font(if on { SEMIBOLD } else { iced::Font::DEFAULT }),
            )
            .padding([4, 10])
            .style(style::choice(c, on))
            .on_press(TemplatesMessage::ToggleRegion(r.code)),
        );
    }
    card = card.push(
        column![
            section(
                c,
                "Tests cliniques",
                "Facultatif. Quand ce modèle est appliqué, ces régions sont cochées dans la carte \
                 « Tests cliniques » de la consultation.",
            ),
            regions.wrap().vertical_spacing(6),
        ]
        .spacing(10),
    );

    if let Some(error) = &form.error {
        card = card.push(text(error).color(c.danger));
    }
    card = card.push(footer(c, form));

    container(card)
        .padding([20, 22])
        .width(Length::Fill)
        .style(style::card(c))
        .into()
}

fn footer<'a>(c: &'static Colors, form: &'a TemplateForm) -> Element<'a, TemplatesMessage> {
    let saved = form.id().is_some();
    if form.confirm_delete {
        return row![
            text("Supprimer définitivement ce modèle ? Les consultations où il a servi ne changent pas.")
                .font(SEMIBOLD)
                .color(c.danger)
                .width(Length::Fill),
            button(text("Annuler").font(SEMIBOLD))
                .padding([10, 16])
                .style(style::secondary_button(c))
                .on_press(TemplatesMessage::AbortDelete),
            button(text("Supprimer").font(SEMIBOLD))
                .padding([10, 16])
                .style(style::alert_button(c, true))
                .on_press(TemplatesMessage::Delete),
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .into();
    }
    let status = if form.dirty {
        "Modifications non enregistrées"
    } else {
        ""
    };
    let mut actions = row![text(status).size(13).color(c.muted), space::horizontal()]
        .spacing(10)
        .align_y(Alignment::Center);
    if saved {
        actions = actions
            .push(
                button(text("Supprimer…").font(SEMIBOLD))
                    .padding([10, 14])
                    .style(style::alert_button(c, false))
                    .on_press(TemplatesMessage::AskDelete),
            )
            .push(
                button(text("Dupliquer").font(SEMIBOLD))
                    .padding([10, 14])
                    .style(style::secondary_button(c))
                    .on_press_maybe((!form.dirty).then_some(TemplatesMessage::Duplicate)),
            );
    }
    actions
        .push(
            button(text("Annuler les modifications").font(SEMIBOLD))
                .padding([10, 14])
                .style(style::secondary_button(c))
                .on_press_maybe(form.dirty.then_some(TemplatesMessage::Revert)),
        )
        .push(
            button(text("Enregistrer").font(SEMIBOLD))
                .padding([10, 18])
                .style(style::primary_button(c))
                .on_press_maybe((form.dirty || !saved).then_some(TemplatesMessage::Save)),
        )
        .into()
}
