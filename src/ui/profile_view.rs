//! La page « Mon profil » du praticien connecté (ouverte depuis le menu sous
//! son nom, en bas à gauche) : identité, tarifs, facturation, tampon et
//! signature, apparence, cabinet par défaut, mot de passe.
//!
//! Comme dans les paramètres, chaque carte s'enregistre **indépendamment**
//! (bouton par carte), sauf les réglages immédiats (thème, images, cabinet
//! par défaut) qui s'appliquent dès qu'on les choisit.

use std::collections::HashSet;

use iced::widget::{
    Column, Row, button, checkbox, column, container, image, pick_list, row, scrollable, space,
    text, text_editor, text_input, tooltip,
};
use iced::{Alignment, ContentFit, Element, Length};

use super::auth::CabinetChoice;
use super::style;
use crate::auth;
use crate::mail::{self, MailSettings, Security};
use crate::model::Amount;
use crate::model::Practitioner;
use crate::model::practitioner::Rate;
use crate::theme::{BOLD, Colors, Hue, Look, SEMIBOLD, ThemeName};
use crate::ui::text_area;

/// Les cartes enregistrées avec un bouton.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    Identity,
    Rates,
    Invoicing,
    Password,
    /// Messagerie d'envoi des factures.
    Mail,
    /// Connexion sans saisie sur cet ordinateur (spec 004).
    AutoUnlock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    FirstName,
    FamilyName,
    Title,
    ProfessionalIdLabel,
    ProfessionalId,
    Email,
    Footer,
    StartNumber,
    CurrentPassword,
    NewPassword,
    ConfirmPassword,
    MailAddress,
    MailName,
    MailHost,
    MailPort,
    MailUsername,
    MailPassword,
    MailSubject,
    /// Mot de passe Osteo, pour activer la connexion sans saisie.
    AutoUnlockPassword,
}

impl Field {
    fn section(self) -> Section {
        match self {
            Field::FirstName
            | Field::FamilyName
            | Field::Title
            | Field::ProfessionalIdLabel
            | Field::ProfessionalId
            | Field::Email => Section::Identity,
            Field::Footer | Field::StartNumber => Section::Invoicing,
            Field::CurrentPassword | Field::NewPassword | Field::ConfirmPassword => {
                Section::Password
            }
            Field::MailAddress
            | Field::MailName
            | Field::MailHost
            | Field::MailPort
            | Field::MailUsername
            | Field::MailPassword
            | Field::MailSubject => Section::Mail,
            Field::AutoUnlockPassword => Section::AutoUnlock,
        }
    }

    fn is_secret(self) -> bool {
        matches!(
            self,
            Field::CurrentPassword
                | Field::NewPassword
                | Field::ConfirmPassword
                | Field::MailPassword
                | Field::AutoUnlockPassword
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RateField {
    Name,
    Label,
    Amount,
}

/// Les deux emplacements d'image apposés sur les factures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Stamp,
    Signature,
}

impl Slot {
    pub fn label(self) -> &'static str {
        match self {
            Slot::Stamp => "Tampon",
            Slot::Signature => "Signature",
        }
    }
}

/// Ce qu'on peut montrer d'une image importée.
#[derive(Debug, Clone)]
pub enum ImagePreview {
    /// PNG ou JPEG. Le `Handle` est gardé dans l'état : Iced met ainsi
    /// l'image décodée en cache au lieu de la décoder à chaque affichage.
    Picture(image::Handle),
    /// Un PDF ne s'affiche pas dans l'interface ; l'aperçu de facture le montre.
    Pdf,
}

#[derive(Debug, Clone)]
pub enum ProfileMessage {
    Changed(Field, String),
    RateChanged(usize, RateField, String),
    AddRate,
    RemoveRate(usize),
    SetDefaultRate(usize),
    /// Enregistre une carte (traité par l'application).
    Save(Section),
    // Réglages immédiats (traités par l'application).
    ThemePicked(ThemeName),
    /// Clic sur une pastille d'accent.
    AccentPicked(Hue),
    AnimationsPicked(AnimationChoice),
    DefaultCabinetPicked(CabinetChoice),
    /// Case « Ouvrir Osteo sans mot de passe… » (enregistrée par le bouton).
    AutoUnlockToggled(bool),
    PickImage(Slot),
    RemoveImage(Slot),
    PreviewInvoice,
    // Messagerie d'envoi.
    MailSecurity(Security),
    MailBody(text_editor::Action),
    /// Rétablit l'objet et le message par défaut.
    MailResetTemplate,
    /// E-mail d'essai (traité par l'application).
    MailTest,
    /// Oublie la messagerie et son mot de passe (traité par l'application).
    MailForget,
}

#[derive(Debug, Clone)]
struct RateInput {
    name: String,
    label: String,
    amount: String,
}

/// Le formulaire du profil : un brouillon du praticien, dont chaque carte
/// recopie ses champs dans le praticien enregistré au moment de l'enregistrer.
pub struct ProfileForm {
    draft: Practitioner,
    rates: Vec<RateInput>,
    default_rate: usize,
    start_number: String,
    current_password: String,
    new_password: String,
    confirm_password: String,
    dirty: HashSet<Section>,
    error: Option<(Section, String)>,
    saved: Option<Section>,
    mail_port: String,
    /// Mot de passe saisi (pas encore rangé dans le trousseau).
    mail_password: String,
    mail_body: text_editor::Content,
    /// Un mot de passe est déjà dans le trousseau pour ce compte.
    pub mail_password_known: bool,
    /// Résultat du dernier essai : (réussi ?, message).
    pub mail_note: Option<(bool, String)>,
    /// Envoi d'essai en cours.
    pub mail_busy: bool,
    /// Case « Ouvrir Osteo sans mot de passe… » (pas encore enregistrée).
    pub auto_unlock: bool,
    /// Le secret est dans le trousseau de cet ordinateur (état enregistré).
    pub auto_unlock_known: bool,
    /// Mot de passe Osteo de confirmation, pour activer l'option.
    auto_unlock_password: String,
}

impl ProfileForm {
    pub fn new(p: &Practitioner) -> Self {
        Self {
            rates: p
                .profile
                .rates
                .iter()
                .map(|r| RateInput {
                    name: r.name.clone(),
                    label: r.label.clone(),
                    amount: r.amount.to_input(),
                })
                .collect(),
            default_rate: p.profile.default_rate,
            start_number: p.profile.invoice_start_number.to_string(),
            current_password: String::new(),
            new_password: String::new(),
            confirm_password: String::new(),
            mail_port: p.profile.mail.port.to_string(),
            mail_password: String::new(),
            mail_body: text_editor::Content::with_text(&p.profile.mail.body_template),
            mail_password_known: false,
            mail_note: None,
            mail_busy: false,
            auto_unlock: false,
            auto_unlock_known: false,
            auto_unlock_password: String::new(),
            draft: p.clone(),
            dirty: HashSet::new(),
            error: None,
            saved: None,
        }
    }

    /// Recharge la carte « E-mail d'envoi » depuis le praticien enregistré.
    pub fn reset_mail(&mut self, p: &Practitioner) {
        self.draft.profile.mail = p.profile.mail.clone();
        self.mail_port = p.profile.mail.port.to_string();
        self.mail_password.clear();
        self.mail_body = text_editor::Content::with_text(&p.profile.mail.body_template);
        self.dirty.remove(&Section::Mail);
    }

    /// L'état enregistré de la connexion sans saisie (à l'ouverture du
    /// profil, ou après un enregistrement).
    pub fn set_auto_unlock_known(&mut self, known: bool) {
        self.auto_unlock_known = known;
        self.auto_unlock = known;
        self.auto_unlock_password.clear();
        self.dirty.remove(&Section::AutoUnlock);
    }

    /// Le mot de passe de confirmation, vidé du formulaire.
    pub fn take_auto_unlock_password(&mut self) -> String {
        std::mem::take(&mut self.auto_unlock_password)
    }

    /// Le mot de passe saisi, vidé du formulaire (il part au trousseau).
    pub fn take_mail_password(&mut self) -> String {
        std::mem::take(&mut self.mail_password)
    }

    /// La messagerie **enregistrée** est complète (l'essai porte sur elle).
    fn saved_mail_configured(&self) -> bool {
        !self.dirty.contains(&Section::Mail) && self.draft.profile.mail.is_configured()
    }

    pub fn has_unsaved_changes(&self) -> bool {
        !self.dirty.is_empty()
    }

    #[cfg(test)]
    pub fn error(&self) -> Option<&str> {
        self.error.as_ref().map(|(_, m)| m.as_str())
    }

    fn field_mut(&mut self, field: Field) -> &mut String {
        let p = &mut self.draft;
        match field {
            Field::FirstName => &mut p.first_name,
            Field::FamilyName => &mut p.family_name,
            Field::Title => &mut p.profile.title,
            Field::ProfessionalIdLabel => &mut p.profile.professional_id_label,
            Field::ProfessionalId => &mut p.profile.professional_id,
            Field::Email => &mut p.profile.email,
            Field::Footer => &mut p.profile.invoice_footer,
            Field::StartNumber => &mut self.start_number,
            Field::CurrentPassword => &mut self.current_password,
            Field::NewPassword => &mut self.new_password,
            Field::ConfirmPassword => &mut self.confirm_password,
            Field::MailAddress => &mut p.profile.mail.from_address,
            Field::MailName => &mut p.profile.mail.from_name,
            Field::MailHost => &mut p.profile.mail.host,
            Field::MailPort => &mut self.mail_port,
            Field::MailUsername => &mut p.profile.mail.username,
            Field::MailPassword => &mut self.mail_password,
            Field::MailSubject => &mut p.profile.mail.subject_template,
            Field::AutoUnlockPassword => &mut self.auto_unlock_password,
        }
    }

    fn value(&self, field: Field) -> &str {
        let p = &self.draft;
        match field {
            Field::FirstName => &p.first_name,
            Field::FamilyName => &p.family_name,
            Field::Title => &p.profile.title,
            Field::ProfessionalIdLabel => &p.profile.professional_id_label,
            Field::ProfessionalId => &p.profile.professional_id,
            Field::Email => &p.profile.email,
            Field::Footer => &p.profile.invoice_footer,
            Field::StartNumber => &self.start_number,
            Field::CurrentPassword => &self.current_password,
            Field::NewPassword => &self.new_password,
            Field::ConfirmPassword => &self.confirm_password,
            Field::MailAddress => &p.profile.mail.from_address,
            Field::MailName => &p.profile.mail.from_name,
            Field::MailHost => &p.profile.mail.host,
            Field::MailPort => &self.mail_port,
            Field::MailUsername => &p.profile.mail.username,
            Field::MailPassword => &self.mail_password,
            Field::MailSubject => &p.profile.mail.subject_template,
            Field::AutoUnlockPassword => &self.auto_unlock_password,
        }
    }

    pub fn update(&mut self, message: ProfileMessage) {
        let section = match message {
            ProfileMessage::Changed(Field::MailAddress, value) => {
                // Lu avant d'emprunter `m` : Rust interdit de lire `self.draft`
                // pendant qu'on en modifie une partie.
                let full_name = self.draft.full_name();
                let m = &mut self.draft.profile.mail;
                // Identifiant : par défaut l'adresse elle-même.
                if m.username.trim().is_empty() || m.username == m.from_address {
                    m.username = value.trim().to_string();
                }
                // Messagerie connue : serveur pré-rempli.
                if let Some(provider) = mail::provider_for(&value) {
                    m.host = provider.host.into();
                    m.port = provider.port;
                    m.security = provider.security;
                    self.mail_port = provider.port.to_string();
                }
                if m.from_name.trim().is_empty() {
                    m.from_name = full_name;
                }
                self.draft.profile.mail.from_address = value;
                self.mail_note = None;
                Section::Mail
            }
            ProfileMessage::Changed(field, value) => {
                *self.field_mut(field) = value;
                field.section()
            }
            ProfileMessage::MailSecurity(security) => {
                let m = &mut self.draft.profile.mail;
                m.security = security;
                // Port habituel de ce type de connexion.
                self.mail_port = match security {
                    Security::Tls => "465",
                    Security::StartTls => "587",
                }
                .into();
                Section::Mail
            }
            ProfileMessage::MailBody(action) => {
                let edit = action.is_edit();
                self.mail_body.perform(action);
                if !edit {
                    return;
                }
                Section::Mail
            }
            ProfileMessage::MailResetTemplate => {
                self.draft.profile.mail.subject_template = mail::DEFAULT_SUBJECT.into();
                self.mail_body = text_editor::Content::with_text(mail::DEFAULT_BODY);
                Section::Mail
            }
            ProfileMessage::RateChanged(index, field, value) => {
                if let Some(rate) = self.rates.get_mut(index) {
                    match field {
                        RateField::Name => rate.name = value,
                        RateField::Label => rate.label = value,
                        RateField::Amount => rate.amount = value,
                    }
                }
                Section::Rates
            }
            ProfileMessage::AddRate => {
                self.rates.push(RateInput {
                    name: String::new(),
                    label: Rate::standard().label,
                    amount: String::new(),
                });
                Section::Rates
            }
            ProfileMessage::RemoveRate(index) => {
                if self.rates.len() > 1 && index < self.rates.len() {
                    self.rates.remove(index);
                    if self.default_rate > index || self.default_rate >= self.rates.len() {
                        self.default_rate = self.default_rate.saturating_sub(1);
                    }
                }
                Section::Rates
            }
            ProfileMessage::AutoUnlockToggled(on) => {
                self.auto_unlock = on;
                if on == self.auto_unlock_known {
                    // Retour à l'état enregistré : rien à enregistrer.
                    self.auto_unlock_password.clear();
                    self.dirty.remove(&Section::AutoUnlock);
                    self.error = None;
                    return;
                }
                Section::AutoUnlock
            }
            ProfileMessage::SetDefaultRate(index) => {
                if index < self.rates.len() {
                    self.default_rate = index;
                }
                Section::Rates
            }
            _ => return,
        };
        self.dirty.insert(section);
        if self.saved == Some(section) {
            self.saved = None;
        }
    }

    /// Prépare l'enregistrement d'une carte (hors mot de passe) : part du
    /// praticien enregistré et n'y recopie que les champs de cette carte.
    pub fn save(&mut self, section: Section, current: &Practitioner) -> Option<Practitioner> {
        match self.apply(section, current.clone()) {
            Ok(p) => Some(p),
            Err(message) => {
                self.error = Some((section, message));
                None
            }
        }
    }

    /// Contrôle la carte « Mot de passe » ; renvoie (actuel, nouveau).
    pub fn password_change(&mut self) -> Option<(String, String)> {
        match auth::validate_new(&self.new_password, &self.confirm_password) {
            Ok(()) => Some((self.current_password.clone(), self.new_password.clone())),
            Err(message) => {
                self.error = Some((Section::Password, message));
                None
            }
        }
    }

    pub fn mark_saved(&mut self, section: Section) {
        self.dirty.remove(&section);
        self.error = None;
        self.saved = Some(section);
        if section == Section::Password {
            self.current_password.clear();
            self.new_password.clear();
            self.confirm_password.clear();
        }
    }

    pub fn mark_failed(&mut self, section: Section, message: String) {
        self.error = Some((section, message));
    }

    fn apply(&self, section: Section, mut p: Practitioner) -> Result<Practitioner, String> {
        let d = &self.draft;
        match section {
            Section::Identity => {
                if d.family_name.trim().is_empty() {
                    return Err("Le nom est obligatoire.".into());
                }
                p.first_name = d.first_name.trim().into();
                p.family_name = d.family_name.trim().into();
                p.profile.title = d.profile.title.trim().into();
                p.profile.professional_id_label = d.profile.professional_id_label.trim().into();
                p.profile.professional_id = d.profile.professional_id.trim().into();
                p.profile.email = d.profile.email.trim().into();
            }
            Section::Rates => {
                p.profile.rates = validate_rates(&self.rates)?;
                p.profile.default_rate = self.default_rate.min(p.profile.rates.len() - 1);
            }
            Section::Invoicing => {
                p.profile.invoice_footer = d.profile.invoice_footer.trim().into();
                p.profile.invoice_start_number = self
                    .start_number
                    .trim()
                    .parse()
                    .ok()
                    .filter(|n: &i64| *n >= 1)
                    .ok_or("Le numéro de reprise doit être un entier supérieur ou égal à 1.")?;
            }
            Section::Password | Section::AutoUnlock => {} // traités par l'application
            Section::Mail => {
                let m = &d.profile.mail;
                if !mail::is_valid_address(&m.from_address) {
                    return Err("Adresse e-mail d'envoi invalide.".into());
                }
                if m.host.trim().is_empty() || m.username.trim().is_empty() {
                    return Err("Le serveur d'envoi et l'identifiant sont obligatoires.".into());
                }
                let port: u16 = self
                    .mail_port
                    .trim()
                    .parse()
                    .ok()
                    .filter(|p| *p > 0)
                    .ok_or("Le port doit être un nombre (465 ou 587 en général).")?;
                let new = MailSettings {
                    from_address: m.from_address.trim().into(),
                    from_name: m.from_name.trim().into(),
                    host: m.host.trim().into(),
                    port,
                    security: m.security,
                    username: m.username.trim().into(),
                    verified_at: None,
                    subject_template: m.subject_template.trim().into(),
                    body_template: self.mail_body.text().trim_end().into(),
                };
                let old = &p.profile.mail;
                // Même compte : la vérification reste valable.
                let same_account = (
                    &old.from_address,
                    &old.host,
                    old.port,
                    old.security,
                    &old.username,
                ) == (
                    &new.from_address,
                    &new.host,
                    new.port,
                    new.security,
                    &new.username,
                );
                let verified_at = if same_account { old.verified_at } else { None };
                p.profile.mail = MailSettings { verified_at, ..new };
            }
        }
        Ok(p)
    }
}

/// Vérifie les tarifs saisis : noms uniques et non vides, montants valides.
fn validate_rates(inputs: &[RateInput]) -> Result<Vec<Rate>, String> {
    let mut rates: Vec<Rate> = Vec::with_capacity(inputs.len());
    for (i, input) in inputs.iter().enumerate() {
        let name = input.name.trim().to_string();
        if name.is_empty() {
            return Err(format!("Tarif n° {} : le nom est obligatoire.", i + 1));
        }
        if rates
            .iter()
            .any(|r| r.name.to_lowercase() == name.to_lowercase())
        {
            return Err(format!(
                "Deux tarifs s'appellent « {name} » : les noms doivent être différents."
            ));
        }
        let label = input.label.trim().to_string();
        if label.is_empty() {
            return Err(format!(
                "Tarif « {name} » : la désignation sur la facture est obligatoire."
            ));
        }
        let amount = Amount::parse(&input.amount)
            .filter(|a| a.cents() > 0)
            .ok_or(format!(
                "Tarif « {name} » : montant invalide (exemple : 60 ou 55,50)."
            ))?;
        rates.push(Rate {
            name,
            label,
            amount,
        });
    }
    if rates.is_empty() {
        return Err("Il faut au moins un tarif.".into());
    }
    Ok(rates)
}

// ───────────────────────────── Affichage ─────────────────────────────

/// Le choix « Animations » des préférences.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimationChoice {
    Normales,
    Aucune,
}

impl AnimationChoice {
    pub const ALL: [AnimationChoice; 2] = [AnimationChoice::Normales, AnimationChoice::Aucune];

    pub fn from_enabled(enabled: bool) -> Self {
        if enabled {
            Self::Normales
        } else {
            Self::Aucune
        }
    }

    /// Le code enregistré dans le profil.
    pub fn code(self) -> &'static str {
        match self {
            Self::Normales => crate::model::practitioner::ANIMATIONS_ON,
            Self::Aucune => crate::model::practitioner::ANIMATIONS_OFF,
        }
    }
}

impl std::fmt::Display for AnimationChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Normales => "Normales",
            Self::Aucune => "Aucune (changements instantanés)",
        })
    }
}

/// Ce que la page affiche en plus du formulaire.
pub struct ProfileStatus<'a> {
    /// Thème et accent choisis.
    pub look: Look,
    /// Le réglage « Animations » du praticien.
    pub animations: bool,
    pub stamp: Option<&'a ImagePreview>,
    pub signature: Option<&'a ImagePreview>,
    pub cabinets: Vec<CabinetChoice>,
    pub default_cabinet: Option<i64>,
    /// Faux pour un praticien qui n'a pas encore de mot de passe.
    pub has_password: bool,
}

pub fn view<'a>(
    c: &'static Colors,
    form: &'a ProfileForm,
    status: ProfileStatus<'a>,
) -> Element<'a, ProfileMessage> {
    let input =
        |field: Field, label: &'a str, placeholder: &'a str| -> Element<'a, ProfileMessage> {
            column![
                text(label).size(13).font(SEMIBOLD).color(c.text),
                text_input(placeholder, form.value(field))
                    .secure(field.is_secret())
                    .on_input(move |v| ProfileMessage::Changed(field, v))
                    .padding([10, 12])
                    .style(style::input(c)),
            ]
            .spacing(6)
            .width(Length::Fill)
            .into()
        };

    let identity = card(
        c,
        form,
        Some(Section::Identity),
        "Identité",
        column![
            row![
                input(Field::FirstName, "Prénom", ""),
                input(Field::FamilyName, "Nom *", "")
            ]
            .spacing(16),
            input(Field::Title, "Titre", "Ostéopathe D.O."),
            row![
                input(
                    Field::ProfessionalIdLabel,
                    "Libellé de l'identifiant",
                    "N° ADELI"
                ),
                input(Field::ProfessionalId, "Identifiant professionnel *", ""),
            ]
            .spacing(16),
            input(Field::Email, "E-mail professionnel", "Facultatif"),
        ]
        .spacing(16),
    );

    let invoicing = card(
        c,
        form,
        Some(Section::Invoicing),
        "Facturation",
        column![
            input(Field::Footer, "Mentions en bas de facture", ""),
            input(Field::StartNumber, "Premier numéro de facture de l'année", "1"),
            text("Vos factures ont leur propre numérotation, dans tous vos cabinets. Si vous arrivez d'un autre logiciel en cours d'année, indiquez ici le numéro qui suit votre dernière facture (valable tant qu'aucune facture n'a été émise cette année).")
                .size(12)
                .color(c.muted),
        ]
        .spacing(16),
    );

    let password_card = {
        let mut fields = column![].spacing(16);
        if status.has_password {
            fields = fields.push(input(Field::CurrentPassword, "Mot de passe actuel", ""));
        }
        card(
            c,
            form,
            Some(Section::Password),
            "Mot de passe",
            fields.push(
                row![
                    input(
                        Field::NewPassword,
                        "Nouveau mot de passe",
                        "8 caractères minimum"
                    ),
                    input(Field::ConfirmPassword, "Confirmation", ""),
                ]
                .spacing(16),
            ),
        )
    };

    // Connexion sans saisie sur cet ordinateur (spec 004).
    let auto_unlock_card = {
        let mut fields = column![
            checkbox(form.auto_unlock)
                .label("Ouvrir Osteo sans mot de passe quand ma session est ouverte")
                .on_toggle(ProfileMessage::AutoUnlockToggled),
            text("Votre mot de passe est gardé dans le trousseau de cet ordinateur, jamais dans Osteo ni dans ses sauvegardes.")
                .size(12)
                .color(c.muted),
        ]
        .spacing(10);
        if form.auto_unlock && !form.auto_unlock_known {
            fields = fields.push(input(
                Field::AutoUnlockPassword,
                "Votre mot de passe Osteo",
                "pour confirmer",
            ));
        }
        card(
            c,
            form,
            Some(Section::AutoUnlock),
            "Connexion sur cet ordinateur",
            fields,
        )
    };

    let selected = status
        .cabinets
        .iter()
        .find(|ch| Some(ch.id) == status.default_cabinet)
        .cloned();
    let preferences = card(
        c,
        form,
        None,
        "Préférences",
        column![
            row![
                text("Thème").font(SEMIBOLD).color(c.text).width(160),
                pick_list(
                    &ThemeName::ALL[..],
                    Some(status.look.theme),
                    ProfileMessage::ThemePicked
                )
                .padding([10, 12])
                .width(260)
                .style(style::dropdown(c))
                .menu_style(style::dropdown_menu(c)),
            ]
            .spacing(16)
            .align_y(Alignment::Center),
            row![
                text("Accent").font(SEMIBOLD).color(c.text).width(160),
                accent_swatches(c, status.look),
            ]
            .spacing(16)
            .align_y(Alignment::Center),
            row![
                text("Animations").font(SEMIBOLD).color(c.text).width(160),
                pick_list(
                    &AnimationChoice::ALL[..],
                    Some(AnimationChoice::from_enabled(status.animations)),
                    ProfileMessage::AnimationsPicked
                )
                .padding([10, 12])
                .width(260)
                .style(style::dropdown(c))
                .menu_style(style::dropdown_menu(c)),
            ]
            .spacing(16)
            .align_y(Alignment::Center),
            row![
                text("Cabinet par défaut")
                    .font(SEMIBOLD)
                    .color(c.text)
                    .width(160),
                pick_list(
                    status.cabinets.clone(),
                    selected,
                    ProfileMessage::DefaultCabinetPicked
                )
                .placeholder("Aucun")
                .padding([10, 12])
                .width(260)
                .style(style::dropdown(c))
                .menu_style(style::dropdown_menu(c)),
            ]
            .spacing(16)
            .align_y(Alignment::Center),
            text("Appliqués immédiatement. Le cabinet par défaut est proposé à la connexion.")
                .size(12)
                .color(c.muted),
        ]
        .spacing(14),
    );

    scrollable(
        container(
            column![
                text("Mon profil").size(22).font(BOLD).color(c.text),
                text("Vos informations de praticien, imprimées sur vos factures. Les champs * sont obligatoires pour facturer.")
                    .color(c.muted),
                identity,
                rates_card(c, form),
                invoicing,
                visuals_card(c, &status),
                mail_card(c, form),
                preferences,
                password_card,
                auto_unlock_card,
            ]
            .spacing(20)
            .max_width(super::layout::FORM_MAX),
        )
        .padding([24, 32]),
    )
    .height(Length::Fill)
    .into()
}

/// La messagerie d'envoi des factures.
fn mail_card<'a>(c: &'static Colors, form: &'a ProfileForm) -> Element<'a, ProfileMessage> {
    let input =
        |field: Field, label: &'a str, placeholder: &'a str| -> Element<'a, ProfileMessage> {
            column![
                text(label).size(13).font(SEMIBOLD).color(c.text),
                text_input(placeholder, form.value(field))
                    .secure(field.is_secret())
                    .on_input(move |v| ProfileMessage::Changed(field, v))
                    .padding([10, 12])
                    .style(style::input(c)),
            ]
            .spacing(6)
            .width(Length::Fill)
            .into()
        };
    let m = &form.draft.profile.mail;
    let provider = mail::provider_for(&m.from_address);

    let mut col = column![
        text("Vos factures partent de votre propre adresse : vos patients peuvent vous répondre directement.")
            .size(12)
            .color(c.muted),
        row![
            input(Field::MailAddress, "Adresse d'envoi", "prenom.nom@exemple.fr"),
            input(Field::MailName, "Nom affiché", ""),
        ]
        .spacing(16),
        row![
            input(Field::MailHost, "Serveur d'envoi (SMTP)", "smtp.exemple.fr"),
            container(input(Field::MailPort, "Port", "465")).width(110),
            column![
                text("Sécurité").size(13).font(SEMIBOLD).color(c.text),
                pick_list(&Security::ALL[..], Some(m.security), ProfileMessage::MailSecurity)
                    .padding([10, 12])
                    .style(style::dropdown(c))
                    .menu_style(style::dropdown_menu(c)),
            ]
            .spacing(6),
        ]
        .spacing(16),
        row![
            input(Field::MailUsername, "Identifiant", ""),
            input(
                Field::MailPassword,
                "Mot de passe d'application",
                if form.mail_password_known { "Enregistré dans le trousseau" } else { "" },
            ),
        ]
        .spacing(16),
    ]
    .spacing(16);

    let mut help = String::from(
        "Le mot de passe est rangé dans le trousseau sécurisé de votre ordinateur, jamais dans la base Osteo ni dans les sauvegardes.",
    );
    if let Some(p) = provider {
        help.push_str(&format!(" {} : serveur réglé automatiquement.", p.name));
        if let Some(url) = p.help {
            help.push_str(&format!(" Créez un mot de passe d'application sur {url}"));
        }
    }
    col = col.push(text(help).size(12).color(c.muted));

    col = col.push(
        column![
            text("Objet de l'e-mail")
                .size(13)
                .font(SEMIBOLD)
                .color(c.text),
            text_input("", &m.subject_template)
                .on_input(|v| ProfileMessage::Changed(Field::MailSubject, v))
                .padding([10, 12])
                .style(style::input(c)),
            row![
                text("Message").size(13).font(SEMIBOLD).color(c.text),
                space::horizontal(),
            ]
            .align_y(Alignment::Center),
            text_area(c, &form.mail_body, None, ProfileMessage::MailBody)
                .min_height(120)
                .padding(10),
            row![
                text("Champs : {prénom} {nom} {numéro} {date} {montant} {praticien} {document}")
                    .size(12)
                    .color(c.muted)
                    .width(Length::Fill),
                button(text("Rétablir le message par défaut").size(13))
                    .padding([6, 10])
                    .style(style::secondary_button(c))
                    .on_press(ProfileMessage::MailResetTemplate),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        ]
        .spacing(6),
    );

    let configured = form.saved_mail_configured();
    let mut actions = row![].spacing(8).align_y(Alignment::Center);
    let note: Element<'a, ProfileMessage> = match (&form.mail_note, form.mail_busy, m.verified_at) {
        (_, true, _) => text("Envoi de l'e-mail d'essai…")
            .size(13)
            .color(c.muted)
            .into(),
        (Some((true, message)), _, _) => {
            text(message.as_str()).size(13).color(c.accent_text).into()
        }
        (Some((false, message)), _, _) => text(message.as_str()).size(13).color(c.danger).into(),
        (None, _, Some(at)) => text(format!("✓ Vérifiée le {}", at.format("%d/%m/%Y")))
            .size(13)
            .color(c.accent_text)
            .into(),
        _ => space().into(),
    };
    actions = actions
        .push(container(note).width(Length::Fill))
        .push(
            button(text("Envoyer un e-mail d'essai").size(13))
                .padding([8, 12])
                .style(style::secondary_button(c))
                .on_press_maybe(
                    (configured && !form.mail_busy).then_some(ProfileMessage::MailTest),
                ),
        )
        .push(
            button(text("Déconnecter").size(13))
                .padding([8, 12])
                .style(style::secondary_button(c))
                .on_press_maybe(configured.then_some(ProfileMessage::MailForget)),
        );
    col = col.push(actions);

    card(
        c,
        form,
        Some(Section::Mail),
        "E-mail d'envoi des factures",
        col,
    )
}

fn rates_card<'a>(c: &'static Colors, form: &'a ProfileForm) -> Element<'a, ProfileMessage> {
    let header = row![
        text("Nom")
            .size(12)
            .font(SEMIBOLD)
            .color(c.muted)
            .width(170),
        text("Désignation sur la facture")
            .size(12)
            .font(SEMIBOLD)
            .color(c.muted)
            .width(Length::Fill),
        text("Montant (€)")
            .size(12)
            .font(SEMIBOLD)
            .color(c.muted)
            .width(100),
        space().width(232),
    ]
    .spacing(10);

    let can_remove = form.rates.len() > 1;
    let rows = Column::with_children(form.rates.iter().enumerate().map(|(index, rate)| {
        let field = |value: &'a str, placeholder: &'a str, which: RateField| {
            text_input(placeholder, value)
                .on_input(move |v| ProfileMessage::RateChanged(index, which, v))
                .padding([8, 10])
                .style(style::input(c))
        };
        let is_default = index == form.default_rate;
        row![
            field(&rate.name, "Enfant", RateField::Name).width(170),
            field(&rate.label, "Consultation d'ostéopathie", RateField::Label).width(Length::Fill),
            field(&rate.amount, "50", RateField::Amount).width(100),
            button(
                text(if is_default {
                    "★ Par défaut"
                } else {
                    "☆ Par défaut"
                })
                .size(13)
            )
            .padding([8, 10])
            .width(122)
            .style(style::choice(c, is_default))
            .on_press(ProfileMessage::SetDefaultRate(index)),
            button(text("Supprimer").size(13))
                .padding([8, 10])
                .width(100)
                .style(style::secondary_button(c))
                .on_press_maybe(can_remove.then_some(ProfileMessage::RemoveRate(index))),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .into()
    }))
    .spacing(8);

    card(
        c,
        form,
        Some(Section::Rates),
        "Tarifs",
        column![
            text("Vos tarifs, proposés à la facturation dans tous vos cabinets. Montant et désignation restent modifiables au cas par cas.")
                .size(12)
                .color(c.muted),
            header,
            rows,
            button(text("+ Ajouter un tarif").font(SEMIBOLD))
                .padding([8, 14])
                .style(style::secondary_button(c))
                .on_press(ProfileMessage::AddRate),
        ]
        .spacing(12),
    )
}

fn visuals_card<'a>(c: &'static Colors, status: &ProfileStatus<'a>) -> Element<'a, ProfileMessage> {
    let slot = |slot: Slot, current: Option<&'a ImagePreview>| -> Element<'a, ProfileMessage> {
        let preview: Element<'a, ProfileMessage> = match current {
            Some(ImagePreview::Picture(handle)) => image(handle.clone())
                .content_fit(ContentFit::Contain)
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
            Some(ImagePreview::Pdf) => text("Document PDF\n(visible dans l'aperçu de facture)")
                .size(13)
                .color(c.muted)
                .center()
                .into(),
            None => text("Aucun").color(c.muted).into(),
        };
        let mut actions = row![
            button(
                text(if current.is_some() {
                    "Remplacer…"
                } else {
                    "Importer…"
                })
                .font(SEMIBOLD)
            )
            .padding([8, 14])
            .style(style::secondary_button(c))
            .on_press(ProfileMessage::PickImage(slot)),
        ]
        .spacing(8);
        if current.is_some() {
            actions = actions.push(
                button(text("Retirer").font(SEMIBOLD))
                    .padding([8, 14])
                    .style(style::secondary_button(c))
                    .on_press(ProfileMessage::RemoveImage(slot)),
            );
        }
        column![
            text(slot.label()).font(SEMIBOLD).color(c.text),
            container(preview)
                .center(Length::Fill)
                .height(140)
                .padding(8)
                .style(style::filled(c.surface_alt)),
            actions,
        ]
        .spacing(10)
        .width(Length::Fill)
        .into()
    };

    container(
        column![
            text("Tampon et signature").size(16).font(BOLD).color(c.text),
            text("Apposés automatiquement en bas de chacune de vos nouvelles factures. Formats : PNG ou JPEG (de préférence sur fond transparent), ou PDF. Les factures déjà émises gardent leur tampon d'origine.")
                .size(12)
                .color(c.muted),
            row![slot(Slot::Stamp, status.stamp), slot(Slot::Signature, status.signature)].spacing(20),
            row![
                space::horizontal(),
                button(text("Aperçu d'une facture").font(SEMIBOLD))
                    .padding([8, 14])
                    .style(style::secondary_button(c))
                    .on_press(ProfileMessage::PreviewInvoice),
            ],
        ]
        .spacing(16),
    )
    .padding([18, 22])
    .width(Length::Fill)
    .style(style::card(c))
    .into()
}

/// Une carte, avec sa barre d'enregistrement si elle en a une (`section`).
fn card<'a>(
    c: &'static Colors,
    form: &'a ProfileForm,
    section: Option<Section>,
    title: &'a str,
    content: impl Into<Element<'a, ProfileMessage>>,
) -> Element<'a, ProfileMessage> {
    let mut col = column![
        text(title).size(16).font(BOLD).color(c.text),
        content.into()
    ]
    .spacing(16);
    if let Some(section) = section {
        col = col.push(super::hline(c)).push(save_bar(c, form, section));
    }
    container(col)
        .padding([18, 22])
        .width(Length::Fill)
        .style(style::card(c))
        .into()
}

fn save_bar<'a>(
    c: &'static Colors,
    form: &'a ProfileForm,
    section: Section,
) -> Element<'a, ProfileMessage> {
    let dirty = form.dirty.contains(&section);
    let status: Element<'a, ProfileMessage> = match &form.error {
        Some((s, message)) if *s == section => {
            text(message.as_str()).size(13).color(c.danger).into()
        }
        _ if dirty => text("Modifications non enregistrées")
            .size(13)
            .color(c.muted)
            .into(),
        _ if form.saved == Some(section) => {
            text("✓ Enregistré").size(13).color(c.accent_text).into()
        }
        _ => space().into(),
    };
    let label = if section == Section::Password {
        "Changer le mot de passe"
    } else {
        "Enregistrer"
    };
    row![
        container(status).width(Length::Fill),
        button(text(label).font(SEMIBOLD))
            .padding([8, 16])
            .style(style::primary_button(c))
            .on_press_maybe(dirty.then_some(ProfileMessage::Save(section))),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .into()
}

/// La rangée de pastilles des accents du thème choisi, l'accent d'origine en
/// premier, suivie du nom de l'accent actif. Les pastilles montrent les
/// couleurs finales du thème (pas celles d'un fondu en cours).
fn accent_swatches(c: &'static Colors, look: Look) -> Element<'static, ProfileMessage> {
    let active = look.accent();
    let mut swatches = Row::new().spacing(6).align_y(Alignment::Center);
    for choice in look.theme.accents() {
        let selected = choice.hue == active.hue;
        let mark = if selected {
            text("✓")
                .size(14)
                .font(BOLD)
                .color(choice.colors.on_accent)
                .center()
        } else {
            text("")
        };
        let swatch = button(
            container(mark)
                .center_x(Length::Fill)
                .center_y(Length::Fill),
        )
        .padding(0)
        .width(style::SWATCH)
        .height(style::SWATCH)
        .on_press(ProfileMessage::AccentPicked(choice.hue))
        .style(style::accent_swatch(c, choice.colors));
        let ringed = container(swatch)
            .padding(2)
            .style(style::accent_ring(c, selected));
        swatches = swatches.push(
            tooltip(
                ringed,
                container(text(choice.label).size(13))
                    .padding([6, 10])
                    .style(style::tooltip(c)),
                tooltip::Position::Bottom,
            )
            .gap(4),
        );
    }
    row![swatches, text(active.label).color(c.muted),]
        .spacing(12)
        .align_y(Alignment::Center)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add(f: &mut ProfileForm, name: &str, amount: &str) {
        f.update(ProfileMessage::AddRate);
        let i = f.rates.len() - 1;
        f.update(ProfileMessage::RateChanged(i, RateField::Name, name.into()));
        f.update(ProfileMessage::RateChanged(
            i,
            RateField::Amount,
            amount.into(),
        ));
    }

    fn practitioner() -> Practitioner {
        Practitioner::new("Camille", "Dupont")
    }

    #[test]
    fn tarifs_et_defaut() {
        let mut f = ProfileForm::new(&practitioner());
        add(&mut f, "Enfant", "50");
        add(&mut f, "Be Good Fitness", "50");
        f.update(ProfileMessage::SetDefaultRate(1));
        let p = f.save(Section::Rates, &practitioner()).unwrap();
        let names: Vec<&str> = p.profile.rates.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Consultation", "Enfant", "Be Good Fitness"]);
        assert_eq!(p.profile.default_rate().name, "Enfant");
    }

    #[test]
    fn supprimer_un_tarif_garde_le_bon_defaut() {
        let mut f = ProfileForm::new(&practitioner());
        add(&mut f, "Enfant", "50");
        add(&mut f, "Sport", "50");
        f.update(ProfileMessage::SetDefaultRate(2));
        f.update(ProfileMessage::RemoveRate(0));
        assert_eq!(
            f.save(Section::Rates, &practitioner())
                .unwrap()
                .profile
                .default_rate()
                .name,
            "Sport"
        );
        f.update(ProfileMessage::RemoveRate(1));
        f.update(ProfileMessage::RemoveRate(0)); // refusé : c'est le dernier
        assert_eq!(
            f.save(Section::Rates, &practitioner())
                .unwrap()
                .profile
                .rates
                .len(),
            1
        );
    }

    #[test]
    fn tarifs_invalides_refuses() {
        let mut f = ProfileForm::new(&practitioner());
        add(&mut f, "consultation", "50");
        assert!(f.save(Section::Rates, &practitioner()).is_none());
        assert!(f.error().unwrap().contains("différents"));
    }

    #[test]
    fn chaque_carte_s_enregistre_independamment() {
        let current = practitioner();
        let mut f = ProfileForm::new(&current);
        f.update(ProfileMessage::Changed(Field::ProfessionalId, "123".into()));
        f.update(ProfileMessage::Changed(
            Field::Footer,
            "Autre mention".into(),
        ));
        let saved = f.save(Section::Identity, &current).unwrap();
        f.mark_saved(Section::Identity);
        assert_eq!(saved.profile.professional_id, "123");
        assert_ne!(
            saved.profile.invoice_footer, "Autre mention",
            "carte Facturation pas enregistrée"
        );
        assert!(f.has_unsaved_changes());
    }

    #[test]
    fn changement_de_mot_de_passe_controle() {
        let mut f = ProfileForm::new(&practitioner());
        f.update(ProfileMessage::Changed(Field::NewPassword, "court".into()));
        f.update(ProfileMessage::Changed(
            Field::ConfirmPassword,
            "court".into(),
        ));
        assert!(f.password_change().is_none());
        f.update(ProfileMessage::Changed(
            Field::NewPassword,
            "assez long".into(),
        ));
        f.update(ProfileMessage::Changed(
            Field::ConfirmPassword,
            "assez long".into(),
        ));
        assert!(f.password_change().is_some());
        f.mark_saved(Section::Password);
        assert_eq!(
            f.value(Field::NewPassword),
            "",
            "les mots de passe saisis sont effacés"
        );
    }
}
