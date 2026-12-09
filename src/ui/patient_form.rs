//! Formulaire de création / modification d'un patient.
//!
//! Le formulaire a son propre petit cycle Elm : un état (`PatientForm`), des
//! messages (`FormMessage`) et une fonction `update`. L'application l'emboîte
//! dans le sien avec `Message::Form(FormMessage)`.

use chrono::{Local, NaiveDate};
use iced::widget::{
    Row, button, checkbox, column, container, row, scrollable, space, text, text_editor, text_input,
};
use iced::{Alignment, Element, Length};

use super::style;
use crate::model::patient::{Laterality, LongText, Patient, Sex};
use crate::theme::{BOLD, Colors, SEMIBOLD};
use crate::ui::text_area;

/// Les champs texte du formulaire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    FamilyName,
    BirthName,
    FirstName,
    BirthDate,
    MobilePhone,
    Phone,
    Email,
    Street,
    Complement,
    Zipcode,
    City,
}

#[derive(Debug, Clone)]
pub enum FormMessage {
    Changed(Field, String),
    SexPicked(Sex),
    LateralityPicked(Laterality),
    SmokerToggled(bool),
    /// Profession, loisirs, note : zones de plusieurs lignes.
    Edit(LongText, text_editor::Action),
    Save,
    Cancel,
    /// Réponses à « Abandonner la saisie ? » (clic sur un autre patient).
    KeepEditing,
    /// Traité par l'application, qui ouvre alors le patient cliqué.
    Abandon,
}

pub struct PatientForm {
    /// Le patient en cours d'édition (copie : l'original n'est pas touché
    /// tant qu'on n'enregistre pas).
    draft: Patient,
    /// La date de naissance telle que tapée (« 12/03/1992 »), convertie
    /// seulement à l'enregistrement.
    birth_date: String,
    /// Message d'erreur de validation, s'il y en a un.
    pub error: Option<String>,
    /// Valeurs à l'ouverture : on compare pour savoir si l'on a saisi quelque
    /// chose (et s'il faut demander confirmation avant de tout jeter).
    original: (Patient, String),
    /// Patient cliqué dans la liste pendant une saisie : on attend la réponse
    /// à « Abandonner la saisie ? ».
    pub leaving_for: Option<i64>,
    /// Les zones de plusieurs lignes, dans l'ordre de `LongText::ALL`. Le
    /// texte est recopié dans `draft` à chaque modification (`sync`), si
    /// bien que `is_modified` compare toujours le brouillon.
    long: Vec<text_editor::Content>,
}

impl PatientForm {
    pub fn new_patient() -> Self {
        Self::with(
            Patient::new("", "", Local::now().date_naive()),
            String::new(),
        )
    }

    pub fn edit(patient: &Patient) -> Self {
        Self::with(
            patient.clone(),
            patient.birth_date.format("%d/%m/%Y").to_string(),
        )
    }

    fn with(draft: Patient, birth_date: String) -> Self {
        let long = LongText::ALL
            .iter()
            .map(|&f| text_editor::Content::with_text(draft.long_text(f)))
            .collect();
        Self {
            original: (draft.clone(), birth_date.clone()),
            draft,
            birth_date,
            error: None,
            leaving_for: None,
            long,
        }
    }

    /// Quelque chose a été saisi depuis l'ouverture du formulaire.
    pub fn is_modified(&self) -> bool {
        // On compare des tuples de références : pas besoin de cloner.
        (&self.draft, &self.birth_date) != (&self.original.0, &self.original.1)
    }

    pub fn is_new(&self) -> bool {
        self.draft.id.is_none()
    }

    /// Le patient modifié (`None` pour une création).
    pub fn patient_id(&self) -> Option<i64> {
        self.draft.id
    }

    /// Accès en écriture au texte d'un champ.
    ///
    /// Renvoyer `&mut String` permet à l'appelant de modifier directement le
    /// bon champ, sans dupliquer un `match` à chaque endroit.
    fn field_mut(&mut self, field: Field) -> &mut String {
        let d = &mut self.draft;
        match field {
            Field::FamilyName => &mut d.family_name,
            Field::BirthName => &mut d.birth_name,
            Field::FirstName => &mut d.first_name,
            Field::BirthDate => &mut self.birth_date,
            Field::MobilePhone => &mut d.mobile_phone,
            Field::Phone => &mut d.phone,
            Field::Email => &mut d.email,
            Field::Street => &mut d.address_street,
            Field::Complement => &mut d.address_complement,
            Field::Zipcode => &mut d.address_zipcode,
            Field::City => &mut d.address_city,
        }
    }

    fn value(&self, field: Field) -> &str {
        let d = &self.draft;
        match field {
            Field::FamilyName => &d.family_name,
            Field::BirthName => &d.birth_name,
            Field::FirstName => &d.first_name,
            Field::BirthDate => &self.birth_date,
            Field::MobilePhone => &d.mobile_phone,
            Field::Phone => &d.phone,
            Field::Email => &d.email,
            Field::Street => &d.address_street,
            Field::Complement => &d.address_complement,
            Field::Zipcode => &d.address_zipcode,
            Field::City => &d.address_city,
        }
    }

    /// Recopie le texte d'une zone dans le brouillon, après une modification.
    pub fn sync(&mut self, field: LongText) {
        *self.draft.long_text_mut(field) = self.long[field as usize].text();
    }

    /// Applique les messages qui ne concernent que le formulaire.
    /// (`Save` et `Cancel` sont traités par l'application.)
    pub fn update(&mut self, message: FormMessage) {
        match message {
            FormMessage::Changed(field, value) => *self.field_mut(field) = value,
            // Recliquer sur le choix actif le désélectionne.
            FormMessage::SexPicked(sex) => {
                self.draft.sex = if self.draft.sex == Some(sex) {
                    None
                } else {
                    Some(sex)
                };
            }
            FormMessage::LateralityPicked(lat) => {
                self.draft.laterality = if self.draft.laterality == Some(lat) {
                    None
                } else {
                    Some(lat)
                };
            }
            FormMessage::SmokerToggled(smoker) => self.draft.smoker = smoker,
            FormMessage::Edit(field, action) => {
                // Un clic ou une sélection ne modifient rien : pas de
                // « Abandonner la saisie ? » pour si peu.
                let edit = action.is_edit();
                self.long[field as usize].perform(action);
                if edit {
                    self.sync(field);
                }
            }
            FormMessage::KeepEditing => self.leaving_for = None,
            FormMessage::Save | FormMessage::Cancel | FormMessage::Abandon => {}
        }
    }

    /// Vérifie la saisie et renvoie le patient prêt à enregistrer,
    /// ou un message d'erreur à afficher.
    pub fn validate(&self) -> Result<Patient, String> {
        let mut p = self.draft.clone();

        // On nettoie les espaces superflus de tous les champs texte.
        for field in [
            &mut p.family_name,
            &mut p.birth_name,
            &mut p.first_name,
            &mut p.email,
        ] {
            *field = field.trim().to_string();
        }
        // Textes de plusieurs lignes : seulement les blancs et lignes vides
        // de la fin, comme les antécédents.
        for field in LongText::ALL {
            let value = p.long_text_mut(field);
            *value = value.trim_end().to_string();
        }

        if p.family_name.is_empty() {
            return Err("Le nom est obligatoire.".into());
        }
        if p.first_name.is_empty() {
            return Err("Le prénom est obligatoire.".into());
        }

        p.birth_date = NaiveDate::parse_from_str(self.birth_date.trim(), "%d/%m/%Y")
            .map_err(|_| "Date de naissance invalide (format attendu : JJ/MM/AAAA).".to_string())?;
        if p.birth_date > Local::now().date_naive() {
            return Err("La date de naissance est dans le futur.".into());
        }

        if !p.email.is_empty() && !p.email.contains('@') {
            return Err("L'adresse e-mail semble invalide.".into());
        }

        Ok(p)
    }
}

// ───────────────────────────── Affichage ─────────────────────────────

pub fn view<'a>(c: &'static Colors, form: &'a PatientForm) -> Element<'a, FormMessage> {
    let title = if form.is_new() {
        "Nouveau patient".to_string()
    } else {
        format!("Modifier · {}", form.draft.display_name())
    };

    let identity = card(
        c,
        "Identité",
        column![
            pair(
                input(c, form, Field::FamilyName, "Nom *", "Martin"),
                input(c, form, Field::FirstName, "Prénom *", "Léa")
            ),
            pair(
                input(
                    c,
                    form,
                    Field::BirthName,
                    "Nom de naissance",
                    "Si différent"
                ),
                input(
                    c,
                    form,
                    Field::BirthDate,
                    "Date de naissance *",
                    "JJ/MM/AAAA"
                ),
            ),
            pair(
                choices(
                    c,
                    "Sexe",
                    &Sex::ALL,
                    form.draft.sex,
                    Sex::label,
                    FormMessage::SexPicked
                ),
                choices(
                    c,
                    "Latéralité",
                    &Laterality::ALL,
                    form.draft.laterality,
                    Laterality::label,
                    FormMessage::LateralityPicked
                ),
            ),
        ]
        .spacing(16),
    );

    let contact = card(
        c,
        "Contact",
        column![
            pair(
                input(c, form, Field::MobilePhone, "Téléphone mobile", "06 …"),
                input(c, form, Field::Phone, "Téléphone fixe", "04 …")
            ),
            input(c, form, Field::Email, "E-mail", "prenom.nom@exemple.fr"),
            input(c, form, Field::Street, "Adresse", "N° et rue"),
            input(
                c,
                form,
                Field::Complement,
                "Complément d'adresse",
                "Bâtiment, étage…"
            ),
            row![
                container(input(c, form, Field::Zipcode, "Code postal", "69001"))
                    .width(Length::FillPortion(1)),
                container(input(c, form, Field::City, "Ville", "Lyon"))
                    .width(Length::FillPortion(2)),
            ]
            .spacing(16),
        ]
        .spacing(16),
    );

    let life = card(
        c,
        "Mode de vie",
        column![
            pair(
                long_input(c, form, LongText::Job, "Profession", ""),
                long_input(c, form, LongText::Hobbies, "Loisirs, sports", "")
            ),
            checkbox(form.draft.smoker)
                .label("Fumeur")
                .on_toggle(FormMessage::SmokerToggled),
            long_input(
                c,
                form,
                LongText::ImportantInfo,
                "Note importante (affichée en évidence)",
                "Allergie, contre-indication…"
            ),
        ]
        .spacing(16),
    );

    let mut body = column![text(title).size(22).font(BOLD).color(c.text)].spacing(20);
    if let Some(error) = &form.error {
        body = body.push(
            container(text(error.as_str()).color(c.danger))
                .padding([10, 14])
                .width(Length::Fill)
                .style(style::danger_banner(c)),
        );
    }
    let body = body.push(identity).push(contact).push(life);

    let actions = if form.leaving_for.is_some() {
        row![
            text("Abandonner la saisie ?")
                .font(SEMIBOLD)
                .color(c.danger),
            space::horizontal(),
            button(text("Continuer la saisie").font(SEMIBOLD))
                .padding([10, 16])
                .style(style::secondary_button(c))
                .on_press(FormMessage::KeepEditing),
            button(text("Abandonner").font(SEMIBOLD))
                .padding([10, 16])
                .style(style::alert_button(c, true))
                .on_press(FormMessage::Abandon),
        ]
    } else {
        row![
            text("* champs obligatoires").size(13).color(c.muted),
            space::horizontal(),
            button(text("Annuler").font(SEMIBOLD))
                .padding([10, 16])
                .style(style::secondary_button(c))
                .on_press(FormMessage::Cancel),
            button(text("Enregistrer").font(SEMIBOLD))
                .padding([10, 18])
                .style(style::primary_button(c))
                .on_press(FormMessage::Save),
        ]
    };
    let footer = container(actions.spacing(12).align_y(Alignment::Center))
        .padding([14, 32])
        .width(Length::Fill)
        .style(style::filled(c.surface));

    column![
        scrollable(
            container(body)
                .padding([24, 32])
                .max_width(super::layout::FORM_MAX)
        )
        .height(Length::Fill),
        super::hline(c),
        footer,
    ]
    .width(Length::Fill)
    .into()
}

/// Un champ texte avec son libellé au-dessus.
fn input<'a>(
    c: &'static Colors,
    form: &'a PatientForm,
    field: Field,
    label: &'a str,
    placeholder: &'a str,
) -> Element<'a, FormMessage> {
    column![
        text(label).size(13).font(SEMIBOLD).color(c.text),
        text_input(placeholder, form.value(field))
            // `move` : la closure garde sa propre copie de `field`.
            .on_input(move |value| FormMessage::Changed(field, value))
            .padding([10, 12])
            .style(style::input(c)),
    ]
    .spacing(6)
    .into()
}

/// Une zone de texte de plusieurs lignes (Entrée va à la ligne).
fn long_input<'a>(
    c: &'static Colors,
    form: &'a PatientForm,
    field: LongText,
    label: &'a str,
    placeholder: &'static str,
) -> Element<'a, FormMessage> {
    column![
        row![
            text(label).size(13).font(SEMIBOLD).color(c.text),
            space::horizontal(),
        ]
        .align_y(Alignment::Center),
        text_area(c, &form.long[field as usize], None, move |action| {
            FormMessage::Edit(field, action)
        })
        .placeholder(placeholder)
        .min_height(60)
        .padding(10),
    ]
    .spacing(6)
    .into()
}

/// Un groupe de boutons à choix unique (« Femme / Homme / Non binaire »).
/// Les boutons passent à la ligne quand la place manque.
///
/// Générique : fonctionne pour n'importe quel type `T` copiable et
/// comparable, comme `Sex` ou `Laterality`.
fn choices<'a, T>(
    c: &'static Colors,
    label: &'a str,
    options: &[T],
    current: Option<T>,
    to_label: fn(T) -> &'static str,
    on_pick: fn(T) -> FormMessage,
) -> Element<'a, FormMessage>
where
    T: Copy + PartialEq + 'a,
{
    let buttons = Row::with_children(options.iter().map(|&option| {
        button(text(to_label(option)))
            .padding([8, 14])
            .style(style::choice(c, current == Some(option)))
            .on_press(on_pick(option))
            .into()
    }))
    .spacing(8)
    // `wrap()` rend la rangée repliable : dans un formulaire étroit, le
    // dernier bouton passe dessous au lieu d'être tronqué.
    .wrap();

    column![text(label).size(13).font(SEMIBOLD).color(c.text), buttons]
        .spacing(6)
        .into()
}

/// Deux éléments côte à côte, de même largeur.
fn pair<'a>(
    left: Element<'a, FormMessage>,
    right: Element<'a, FormMessage>,
) -> Element<'a, FormMessage> {
    row![
        container(left).width(Length::Fill),
        container(right).width(Length::Fill),
    ]
    .spacing(16)
    .into()
}

/// Une carte blanche avec un titre.
fn card<'a>(
    c: &'static Colors,
    title: &'a str,
    content: impl Into<Element<'a, FormMessage>>,
) -> Element<'a, FormMessage> {
    container(
        column![
            text(title).size(16).font(BOLD).color(c.text),
            content.into()
        ]
        .spacing(16),
    )
    .padding([18, 22])
    .width(Length::Fill)
    .style(style::card(c))
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rempli() -> PatientForm {
        let mut f = PatientForm::new_patient();
        f.update(FormMessage::Changed(Field::FamilyName, " Martin ".into()));
        f.update(FormMessage::Changed(Field::FirstName, "Léa".into()));
        f.update(FormMessage::Changed(Field::BirthDate, "12/03/1992".into()));
        f
    }

    #[test]
    fn saisie_valide() {
        let p = rempli().validate().unwrap();
        assert_eq!(p.family_name, "Martin");
        assert_eq!(p.birth_date, NaiveDate::from_ymd_opt(1992, 3, 12).unwrap());
    }

    #[test]
    fn date_invalide_refusee() {
        let mut f = rempli();
        f.update(FormMessage::Changed(Field::BirthDate, "1992-03-12".into()));
        assert!(f.validate().is_err());
    }

    #[test]
    fn nom_obligatoire() {
        let mut f = rempli();
        f.update(FormMessage::Changed(Field::FamilyName, "   ".into()));
        assert!(f.validate().is_err());
    }

    #[test]
    fn recliquer_deselectionne() {
        let mut f = rempli();
        f.update(FormMessage::SexPicked(Sex::Female));
        f.update(FormMessage::SexPicked(Sex::Female));
        assert_eq!(f.validate().unwrap().sex, None);
    }

    #[test]
    fn non_binaire_puis_recliquer() {
        let mut f = rempli();
        f.update(FormMessage::SexPicked(Sex::NonBinary));
        assert_eq!(f.draft.sex, Some(Sex::NonBinary));
        assert_eq!(f.validate().unwrap().sex, Some(Sex::NonBinary));
        f.update(FormMessage::SexPicked(Sex::NonBinary));
        assert_eq!(f.validate().unwrap().sex, None);
    }
}
