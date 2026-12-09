//! Le dossier du patient ouvert : en-tête, onglets, contenu.

use std::collections::HashMap;

use iced::widget::{Column, Row, button, column, container, row, scrollable, space, text, tooltip};
use iced::{Alignment, Color, Element, Font, Length};

use super::billing::{self, Billing};
use super::consultation_editor::{self, ConsultationEditor};
use super::document_form::{self, DocumentForm};
use super::history_form::{self, HistoryForm};
use super::invoice_row::{self, ActionsPlacement, ThirdColumn};
use super::layout::{self, Layout, SessionsMode, WidthClass};
use super::{avatar, hline, style};
use crate::app::Message;
use crate::invoicing::{Pager, PagerTarget, total};
use crate::model::document::{Document, human_size, kind_label};
use crate::model::invoice_email::EmailStatus;
use crate::model::patient::HistoryField;
use crate::model::template::Suggestion;
use crate::model::text::excerpt;
use crate::model::{Consultation, Invoice, Patient};
use crate::theme::{BOLD, Colors, SEMIBOLD};

/// Tout ce qu'il faut pour afficher le dossier ouvert.
///
/// Regrouper les paramètres dans une structure évite des fonctions à rallonge
/// et rend les appels plus lisibles.
pub struct Dossier<'a> {
    pub patient: &'a Patient,
    pub tab: Tab,
    pub consultations: &'a [Consultation],
    pub editor: Option<&'a ConsultationEditor>,
    /// Les modèles de consultation proposés pour le motif de la
    /// consultation ouverte (calculés par l'application).
    pub suggestions: Vec<Suggestion>,
    /// La consultation ouverte peut être supprimée (en cours, jamais facturée).
    pub consultation_deletable: bool,
    pub history_form: Option<&'a HistoryForm>,
    /// Documents du patient, formulaire d'ajout ou de modification, et
    /// document dont on demande confirmation de la suppression.
    pub documents: &'a [Document],
    pub document_form: Option<&'a DocumentForm>,
    pub confirm_delete_document: Option<i64>,
    /// Le panneau de facturation de la consultation ouverte.
    pub billing: Option<Billing<'a>>,
    /// Noms courts des praticiens, et praticien connecté : pour indiquer
    /// dans la chronologie qui a reçu le patient (dossiers partagés).
    pub practitioner_names: &'a HashMap<i64, String>,
    pub current_practitioner: Option<i64>,
    /// Factures et avoirs du praticien connecté pour ce patient (déjà filtrés),
    /// leur état d'envoi, la facture en attente de confirmation d'annulation,
    /// et la pagination de la liste.
    pub invoices: Vec<&'a Invoice>,
    pub email_statuses: &'a HashMap<i64, EmailStatus>,
    pub confirm_cancel: Option<i64>,
    /// La facture dont on choisit le moyen de paiement (« Marquer payée »).
    pub confirm_paid: Option<i64>,
    pub invoice_pager: &'a Pager,
    /// Largeur mesurée du dossier : renseignée seulement pour l'onglet
    /// « Factures », qui place les boutons selon la place disponible.
    pub width: Option<f32>,
    /// La disposition de l'écran (séances, champs, colonne Drapeaux,
    /// largeurs maximales).
    pub layout: Layout,
}

/// Longueur maximale (en caractères, « … » compris) de la note importante
/// dans l'en-tête : le bandeau partage sa ligne avec deux boutons.
pub const NOTE_MAX: usize = 60;
/// Longueur maximale de la profession dans la ligne d'informations sous le
/// nom (elle la partage avec l'âge et le téléphone).
pub const JOB_MAX: usize = 40;

// Marges horizontales du corps du dossier et des cartes de factures.
pub(crate) const BODY_PADDING_X: f32 = 32.0;
const CARD_PADDING_X: f32 = 22.0;

/// Ce qu'il faut retirer à la largeur du dossier pour obtenir celle d'une
/// ligne de facture (marges du corps et de la carte, de chaque côté).
pub const DOSSIER_ROW_INSET: f32 = 2.0 * BODY_PADDING_X + 2.0 * CARD_PADDING_X;

/// Les onglets du dossier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Informations,
    History,
    Consultations,
    Documents,
    Invoices,
}

impl Tab {
    const ALL: [Tab; 5] = [
        Tab::Informations,
        Tab::History,
        Tab::Consultations,
        Tab::Documents,
        Tab::Invoices,
    ];

    fn label(self) -> &'static str {
        match self {
            Tab::Informations => "Informations",
            Tab::History => "Antécédents",
            Tab::Consultations => "Consultations",
            Tab::Documents => "Documents",
            Tab::Invoices => "Factures",
        }
    }
}

/// L'identifiant du défilement de la fiche patient (pour y amener un élément).
pub const PAGE_ID: &str = "fiche-patient";

pub fn view<'a>(c: &'static Colors, dossier: Option<Dossier<'a>>) -> Element<'a, Message> {
    // `let ... else` : si aucun patient n'est sélectionné, on sort tout de suite.
    let Some(d) = dossier else {
        return container(text("Sélectionnez un patient dans la liste.").color(c.muted))
            .center(Length::Fill)
            .style(style::filled(c.background))
            .into();
    };
    let p = d.patient;
    // Largeur maximale des onglets de fiche (pas des consultations ni des
    // factures, qui prennent la place dont elles ont besoin).
    let max_width = d.layout.content_max_width(layout::Content::Dossier);

    let body: Element<'a, Message> = match d.tab {
        Tab::Informations => informations(c, p, max_width),
        Tab::History => match d.history_form {
            Some(form) => history_form::view(c, form).map(Message::History),
            None => history(c, p, max_width),
        },
        Tab::Consultations => {
            let (names, me) = (d.practitioner_names, d.current_practitioner);
            let author = move |consultation: &Consultation| {
                let id = consultation.practitioner_id.filter(|id| Some(*id) != me)?;
                names.get(&id).cloned()
            };
            consultations(
                c,
                d.consultations,
                d.editor,
                d.consultation_deletable,
                d.billing,
                author,
                d.layout,
                d.suggestions,
            )
        }
        Tab::Documents => documents(
            c,
            d.documents,
            d.document_form,
            d.confirm_delete_document,
            max_width,
        ),
        Tab::Invoices => patient_invoices(c, &d),
    };

    column![
        header(c, p, d.tab, d.layout.width == WidthClass::Narrow),
        hline(c),
        scrollable(
            container(body)
                .padding([24.0, BODY_PADDING_X])
                .width(Length::Fill)
        )
        .id(PAGE_ID)
        .height(Length::Fill),
    ]
    .into()
}

#[allow(clippy::too_many_arguments)]
fn consultations<'a>(
    c: &'static Colors,
    list: &'a [Consultation],
    editor: Option<&'a ConsultationEditor>,
    deletable: bool,
    billing: Option<Billing<'a>>,
    author: impl Fn(&Consultation) -> Option<String>,
    layout: Layout,
    suggestions: Vec<Suggestion>,
) -> Element<'a, Message> {
    let open = editor.and_then(|e| e.id());
    // Le formulaire de clôture est ouvert : « Clôturer » est déjà en cours.
    let closing = matches!(billing, Some(Billing::Form { .. }));
    // La consultation, et sous elle la facturation ; à droite, si la place
    // le permet, les cartes Drapeaux et Questionnaires.
    let (consultation, aside) = match editor {
        Some(editor) => {
            let (card, aside) = consultation_editor::view(
                c,
                editor,
                deletable,
                closing,
                layout.fields,
                suggestions,
                layout.side_panel,
            );
            (
                card.map(Message::Editor),
                aside.map(|a| a.map(Message::Editor)),
            )
        }
        None => (consultation_editor::empty(c), None),
    };
    let mut left = column![consultation].spacing(20).width(Length::Fill);
    if let Some(billing) = billing {
        left = left.push(billing::view(c, billing).map(Message::Billing));
    }
    let main: Element<'a, Message> = match aside {
        Some(aside) => row![left, aside].spacing(layout::SIDE_PANEL_SPACING).into(),
        None => left.into(),
    };
    let main = container(main)
        .width(Length::Fill)
        .max_width(layout.editor_width);
    // Assez de place : les séances en colonne, à gauche de l'éditeur ;
    // sinon, repliées en barre au-dessus, et l'éditeur garde la largeur.
    // La forme de l'arbre ne change pas d'un cas à l'autre (un emplacement
    // vide remplace la partie absente) : Iced garde ainsi l'état des champs,
    // dont le focus, quand la fenêtre change de taille.
    let (bar, timeline): (Element<'a, Message>, Element<'a, Message>) = match layout.sessions {
        SessionsMode::Column => (
            space().height(0).into(),
            consultation_editor::timeline(
                c,
                list,
                open,
                Message::NewConsultation,
                Message::ConsultationSelected,
                author,
            ),
        ),
        SessionsMode::Folded => (
            consultation_editor::sessions_bar(
                c,
                list,
                open,
                Message::NewConsultation,
                Message::ConsultationSelected,
                author,
            ),
            space().width(0).into(),
        ),
    };
    let spacing = match layout.sessions {
        SessionsMode::Column => layout::SESSIONS_SPACING,
        SessionsMode::Folded => 0.0,
    };
    let gap = if layout.sessions == SessionsMode::Folded {
        20.0
    } else {
        0.0
    };
    column![bar, row![timeline, main].spacing(spacing)]
        .spacing(gap)
        .into()
}

/// « ‹ Patients » : revient à la recherche de patients (comme Ctrl K, ou un
/// nouveau clic sur l'icône Patients du menu).
pub fn back_to_list<'a>(c: &'static Colors) -> Element<'a, Message> {
    let shortcut = container(text("Ctrl K").size(12).color(c.muted))
        .padding([1, 6])
        .style(style::keycap(c));
    button(
        row![text("‹ Patients").font(SEMIBOLD), shortcut]
            .spacing(10)
            .align_y(Alignment::Center),
    )
    .padding([8, 12])
    .style(style::secondary_button(c))
    .on_press(Message::ShowPatientList)
    .into()
}

/// « ‹ Patients » en tête ; `narrow` : fenêtre étroite, les boutons passent
/// sous le nom faute de place.
fn header<'a>(
    c: &'static Colors,
    p: &'a Patient,
    current: Tab,
    narrow: bool,
) -> Element<'a, Message> {
    // Ligne d'infos : on n'affiche que les champs renseignés.
    let infos = [
        format!(
            "{} · né(e) le {}",
            p.age_text(),
            p.birth_date.format("%d/%m/%Y")
        ),
        excerpt(&p.job, JOB_MAX).text,
        p.mobile_phone.clone(),
    ];
    let infos = Row::with_children(
        infos
            .into_iter()
            .filter(|info| !info.is_empty())
            .map(|info| text(info).size(13).color(c.muted).into()),
    )
    .spacing(14);

    let identity = row![
        avatar(c, p.initials(), 52.0),
        column![
            text(p.display_name()).size(22).font(BOLD).color(c.text),
            infos
        ]
        .spacing(4),
    ]
    .spacing(16)
    .align_y(Alignment::Center);

    // À droite : la note importante en rouge, puis le bouton « Modifier ».
    // Une note longue ou de plusieurs lignes est réduite à sa première ligne
    // (« … ») : elle ne doit jamais pousser les boutons ni agrandir l'en-tête.
    // La note complète s'affiche au survol, et dans l'onglet « Informations ».
    let mut actions = Row::new().spacing(8).align_y(Alignment::Center);
    let note = excerpt(&p.important_info, NOTE_MAX);
    if !note.text.is_empty() {
        let banner = container(
            text(format!("⚠ {}", note.text))
                .size(12)
                .font(SEMIBOLD)
                .color(c.danger)
                .wrapping(text::Wrapping::None),
        )
        .padding([5, 10])
        .style(style::danger_banner(c));
        actions = actions.push(if note.truncated {
            Element::from(
                tooltip(
                    banner,
                    container(text(p.important_info.trim()).size(13))
                        .padding([6, 10])
                        .max_width(480)
                        .style(style::tooltip(c)),
                    tooltip::Position::Bottom,
                )
                .gap(6),
            )
        } else {
            banner.into()
        });
    }
    let actions = actions
        .push(
            button(text("Modifier").font(SEMIBOLD))
                .padding([8, 14])
                .style(style::secondary_button(c))
                .on_press(Message::EditPatient),
        )
        .push(
            button(text("Supprimer le patient…").font(SEMIBOLD))
                .padding([8, 14])
                .style(style::alert_button(c, false))
                .on_press(Message::DeletePatient(
                    crate::ui::delete_patient::DeleteMessage::Open,
                )),
        );

    let tabs = Row::with_children(Tab::ALL.into_iter().map(|tab| {
        let active = tab == current;
        // Soulignement de l'onglet actif, de la couleur d'accent.
        let underline = if active { c.accent } else { Color::TRANSPARENT };
        column![
            button(text(tab.label()).font(if active { SEMIBOLD } else { Font::DEFAULT }))
                .padding([10, 12])
                .style(style::tab(c, active))
                .on_press(Message::TabSelected(tab)),
            container(space())
                .width(Length::Fill)
                .height(2.0 * c.shape.border_width)
                .style(style::filled(underline)),
        ]
        .width(Length::Shrink)
        .into()
    }))
    .spacing(4);

    let mut top = Column::new().spacing(16);
    if narrow {
        top = top
            .push(back_to_list(c))
            .push(column![identity, actions].spacing(12));
    } else {
        top = top.push(
            row![
                back_to_list(c),
                container(space().width(1).height(36)).style(style::filled(c.border)),
                identity,
                space::horizontal(),
                actions
            ]
            .spacing(16)
            .align_y(Alignment::Center),
        );
    }
    container(top.push(tabs))
        .padding(iced::Padding {
            top: 22.0,
            right: 32.0,
            bottom: 0.0,
            left: 32.0,
        })
        .width(Length::Fill)
        // Le fond de la page, comme les autres pages et la maquette.
        .style(style::filled(c.background))
        .into()
}

fn informations<'a>(c: &'static Colors, p: &'a Patient, max_width: f32) -> Element<'a, Message> {
    let address = [
        p.address_street.as_str(),
        p.address_complement.as_str(),
        &format!("{} {}", p.address_zipcode, p.address_city),
    ]
    .iter()
    .map(|s| s.trim())
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join("\n");

    let identity = card(
        c,
        "Identité",
        vec![
            (
                "Nom de naissance",
                crate::model::name::family(&p.birth_name),
            ),
            (
                "Sexe",
                p.sex.map(|s| s.label()).unwrap_or_default().to_string(),
            ),
            (
                "Latéralité",
                p.laterality
                    .map(|l| l.label())
                    .unwrap_or_default()
                    .to_string(),
            ),
            (
                "Dossier créé le",
                p.created_at.format("%d/%m/%Y").to_string(),
            ),
        ],
    );
    let contact = card(
        c,
        "Contact",
        vec![
            ("Mobile", p.mobile_phone.clone()),
            ("Fixe", p.phone.clone()),
            ("E-mail", p.email.clone()),
            ("Adresse", address),
        ],
    );
    // La note importante complète, avec ses retours à la ligne : c'est ici
    // qu'on la lit en entier (l'en-tête n'en montre que le début).
    let note = p.important_info.trim();
    let lead = (!note.is_empty()).then(|| {
        container(text(format!("⚠ {note}")).font(SEMIBOLD).color(c.danger))
            .padding([10, 14])
            .width(Length::Fill)
            .style(style::danger_banner(c))
            .into()
    });
    let life = card_with(
        c,
        "Mode de vie",
        lead,
        vec![
            ("Profession", p.job.clone()),
            ("Loisirs", p.hobbies.clone()),
            ("Fumeur", if p.smoker { "Oui" } else { "Non" }.to_string()),
        ],
    );

    column![row![identity, contact].spacing(20), life]
        .spacing(20)
        .max_width(max_width)
        .into()
}

fn history<'a>(c: &'static Colors, p: &'a Patient, max_width: f32) -> Element<'a, Message> {
    column![
        row![
            space::horizontal(),
            button(text("Modifier les antécédents").font(SEMIBOLD))
                .padding([8, 14])
                .style(style::secondary_button(c))
                .on_press(Message::EditHistory),
        ],
        card(
            c,
            "Antécédents",
            HistoryField::ALL
                .into_iter()
                .map(|f| (f.label(), p.history(f).to_string()))
                .collect(),
        ),
    ]
    .spacing(12)
    .max_width(max_width)
    .into()
}

/// L'onglet « Documents » : le formulaire s'il est ouvert, sinon la liste.
fn documents<'a>(
    c: &'static Colors,
    list: &'a [Document],
    form: Option<&'a DocumentForm>,
    confirm_delete: Option<i64>,
    max_width: f32,
) -> Element<'a, Message> {
    if let Some(form) = form {
        return document_form::view(c, form).map(Message::Document);
    }

    let header = row![
        text("Documents").size(16).font(BOLD).color(c.text),
        space::horizontal(),
        button(text("Ajouter un document").font(SEMIBOLD))
            .padding([8, 14])
            .style(style::primary_button(c))
            .on_press(Message::AddDocument),
    ]
    .align_y(Alignment::Center);

    let body: Element<'a, Message> = if list.is_empty() {
        text("Aucun document joint à ce dossier.")
            .color(c.muted)
            .into()
    } else {
        // Une ligne par document, séparées par un filet.
        let mut rows = Column::new().spacing(10);
        for (i, d) in list.iter().enumerate() {
            if i > 0 {
                rows = rows.push(hline(c));
            }
            rows = rows.push(document_row(c, d, confirm_delete == Some(d.id)));
        }
        rows.into()
    };

    container(column![header, body].spacing(16))
        .padding([18, 22])
        .width(Length::Fill)
        .max_width(max_width)
        .style(style::card(c))
        .into()
}

fn document_row<'a>(c: &'static Colors, d: &'a Document, confirming: bool) -> Element<'a, Message> {
    let details = format!(
        "{} · {} · {}",
        d.date.format("%d/%m/%Y"),
        kind_label(d.format),
        human_size(d.size)
    );
    let mut info = column![
        text(d.name.as_str()).font(SEMIBOLD).color(c.text),
        text(details).size(13).color(c.muted),
    ]
    .spacing(4)
    .width(Length::Fill);
    // Seulement la première ligne de la description, pour garder la liste compacte.
    if let Some(first) = d
        .description
        .lines()
        .next()
        .filter(|l| !l.trim().is_empty())
    {
        info = info.push(text(first).size(13).color(c.muted));
    }

    let actions = if confirming {
        row![
            text(format!("Supprimer définitivement « {} » ?", d.name))
                .size(13)
                .color(c.danger),
            small_button(c, "Annuler", Message::AbortDeleteDocument),
            small_button(c, "Supprimer", Message::ConfirmDeleteDocument(d.id)),
        ]
    } else {
        row![
            small_button(c, "Ouvrir", Message::OpenDocument(d.id)),
            small_button(c, "Modifier", Message::EditDocument(d.id)),
            small_button(c, "Supprimer", Message::AskDeleteDocument(d.id)),
        ]
    };

    row![info, actions.spacing(8).align_y(Alignment::Center)]
        .spacing(16)
        .align_y(Alignment::Center)
        .into()
}

fn small_button<'a>(c: &'static Colors, label: &'a str, message: Message) -> Element<'a, Message> {
    button(text(label).size(13))
        .padding([5, 10])
        .style(style::secondary_button(c))
        .on_press(message)
        .into()
}

/// Une carte « libellé : valeur », avec « — » pour les champs vides.
fn card<'a>(
    c: &'static Colors,
    title: &'a str,
    rows: Vec<(&'a str, String)>,
) -> Element<'a, Message> {
    card_with(c, title, None, rows)
}

/// Une carte de libellés et de valeurs, précédée d'un élément (`lead`).
fn card_with<'a>(
    c: &'static Colors,
    title: &'a str,
    lead: Option<Element<'a, Message>>,
    rows: Vec<(&'a str, String)>,
) -> Element<'a, Message> {
    let rows = Column::with_children(rows.into_iter().map(|(label, value)| {
        let value = if value.trim().is_empty() {
            "—".to_string()
        } else {
            value
        };
        row![
            text(label).color(c.muted).width(170),
            text(value).color(c.text).width(Length::Fill),
        ]
        .spacing(12)
        .into()
    }))
    .spacing(10);

    let mut body = column![text(title).size(16).font(BOLD).color(c.text)].spacing(14);
    if let Some(lead) = lead {
        body = body.push(lead);
    }
    container(body.push(rows))
        .padding([18, 22])
        .width(Length::Fill)
        .style(style::card(c))
        .into()
}

/// Onglet « Factures » : les pièces du patient, avec les mêmes actions que
/// la page « Factures ».
fn patient_invoices<'a>(c: &'static Colors, d: &Dossier<'a>) -> Element<'a, Message> {
    if d.invoices.is_empty() {
        return container(text("Aucune facture pour ce patient.").color(c.muted))
            .padding([18, 22])
            .width(Length::Fill)
            .style(style::card(c))
            .into();
    }
    let n = d.invoices.len();
    // Le total porte sur toutes les pièces, pas seulement sur la page affichée.
    let summary = text(format!(
        "Total facturé : {} · {n} pièce(s)",
        total(&d.invoices)
    ))
    .font(SEMIBOLD)
    .color(c.text);

    // Un seul choix pour l'en-tête et toutes les lignes : les colonnes
    // restent alignées.
    let placement = d.width.map_or(ActionsPlacement::Below, |width| {
        ActionsPlacement::for_row_width(width - DOSSIER_ROW_INSET)
    });
    let rows = d.invoice_pager.slice(&d.invoices).iter().map(|&i| {
        let status =
            i.id.and_then(|id| d.email_statuses.get(&id))
                .cloned()
                .unwrap_or_default();
        invoice_row::view(
            c,
            i,
            Some(status),
            d.confirm_cancel,
            d.confirm_paid,
            ThirdColumn::Label,
            placement,
        )
    });
    let list = column![
        invoice_row::header(c, ThirdColumn::Label, placement),
        hline(c),
        Column::with_children(rows).spacing(2),
        super::pager::view(c, d.invoice_pager, n, PagerTarget::PatientInvoices),
    ]
    .spacing(8);

    column![
        summary,
        container(list)
            .padding([18.0, CARD_PADDING_X])
            .width(Length::Fill)
            .style(style::card(c)),
    ]
    .spacing(16)
    .into()
}
