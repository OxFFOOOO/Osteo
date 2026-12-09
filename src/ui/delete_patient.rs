//! La fenêtre de suppression d'un patient (RGPD) : ce qui sera effacé, ce qui
//! sera conservé (les factures), et le nom du patient à recopier pour
//! confirmer une action définitive.

use std::collections::HashMap;

use iced::widget::{Column, button, column, container, row, space, text, text_input};
use iced::{Alignment, Element, Length};

use super::style;
use crate::db::DeletionSummary;
use crate::model::text::fold;
use crate::theme::{BOLD, Colors, SEMIBOLD};

#[derive(Debug, Clone)]
pub enum DeleteMessage {
    /// Ouvre la fenêtre pour le patient affiché.
    Open,
    /// Saisie du nom de famille.
    Typed(String),
    /// « Supprimer définitivement » (traité par l'application).
    Confirm,
    Close,
}

pub struct DeleteForm {
    pub patient_id: i64,
    /// « Léa MARTIN », pour le titre.
    pub display_name: String,
    /// Le nom de famille à recopier.
    pub family_name: String,
    pub summary: DeletionSummary,
    pub typed: String,
    pub error: Option<String>,
}

impl DeleteForm {
    /// Le nom recopié correspond, sans tenir compte de la casse ni des accents.
    pub fn can_confirm(&self) -> bool {
        let expected = fold(self.family_name.trim());
        !expected.is_empty() && fold(self.typed.trim()) == expected
    }
}

/// « 1 facture », « 3 factures ».
fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n > 1 { many } else { one })
}

/// « dont 3 de Inès Moreau, 1 de Paul Leroy » : les consultations des autres
/// praticiens que celui qui est connecté.
fn colleagues(
    form: &DeleteForm,
    names: &HashMap<i64, String>,
    current: Option<i64>,
) -> Option<String> {
    let parts: Vec<String> = form
        .summary
        .consultations
        .iter()
        .filter_map(|(id, n)| {
            let id = id.filter(|id| Some(*id) != current)?;
            Some(format!("{n} de {}", names.get(&id)?))
        })
        .collect();
    (!parts.is_empty()).then(|| format!("dont {}", parts.join(", ")))
}

pub fn view<'a>(
    c: &'static Colors,
    form: &'a DeleteForm,
    names: &HashMap<i64, String>,
    current: Option<i64>,
    window_height: f32,
) -> Element<'a, DeleteMessage> {
    let s = &form.summary;
    let line = |t: String| text(t).size(14).color(c.text);
    let bullet = |t: String| text(format!("•  {t}")).size(14).color(c.text);

    let mut erased = Column::new().spacing(4).push(
        text("Seront effacés définitivement :")
            .font(SEMIBOLD)
            .color(c.text),
    );
    erased = erased.push(bullet(
        "sa fiche (identité, coordonnées, antécédents, notes)".into(),
    ));
    let consultations = s.consultation_count();
    if consultations > 0 {
        let mut t = format!(
            "ses {}, qui disparaîtront aussi des statistiques d'activité",
            plural(consultations, "consultation", "consultations")
        );
        if let Some(others) = colleagues(form, names, current) {
            t.push_str(&format!(" — {others}"));
        }
        erased = erased.push(bullet(t));
    }
    if s.documents > 0 {
        erased = erased.push(bullet(format!(
            "ses {}",
            plural(s.documents, "document", "documents")
        )));
    }

    let kept = if s.invoices + s.credit_notes == 0 {
        "Aucune facture : rien n'est conservé.".to_string()
    } else {
        let mut pieces = vec![plural(s.invoices, "facture", "factures")];
        if s.credit_notes > 0 {
            pieces.push(plural(s.credit_notes, "avoir", "avoirs"));
        }
        format!(
            "Seront conservés : {}, avec le nom et l'adresse qu'ils contiennent \
             (obligation comptable de conservation des factures).",
            pieces.join(" et ")
        )
    };

    let mut col = column![
        text(format!("Supprimer {}", form.display_name))
            .size(18)
            .font(BOLD)
            .color(c.text),
        erased,
        line(kept),
    ]
    .spacing(14);

    if let Some(last) = s.last_consultation {
        col = col.push(
            text(format!(
                "Dernière consultation : {}. Pour information, la durée de conservation \
                 recommandée d'un dossier est de 20 ans après la dernière consultation.",
                last.format("%d/%m/%Y")
            ))
            .size(13)
            .color(c.muted),
        );
    }
    col = col.push(
        text(
            "Les sauvegardes déjà faites contiennent encore ses données. Une copie de \
             sécurité sera faite juste avant la suppression.",
        )
        .size(13)
        .color(c.muted),
    );

    col = col.push(
        column![
            text("Pour confirmer, recopiez son nom de famille")
                .size(13)
                .font(SEMIBOLD)
                .color(c.text),
            text_input(&crate::model::name::family(&form.family_name), &form.typed)
                .on_input(DeleteMessage::Typed)
                .padding([10, 12])
                .style(style::input(c)),
        ]
        .spacing(6),
    );
    if let Some(error) = &form.error {
        col = col.push(
            container(text(error.as_str()).color(c.danger))
                .padding([10, 14])
                .width(Length::Fill)
                .style(style::danger_banner(c)),
        );
    }
    let actions = row![
        space::horizontal(),
        button(text("Annuler").font(SEMIBOLD))
            .padding([10, 16])
            .style(style::secondary_button(c))
            .on_press(DeleteMessage::Close),
        button(text("Supprimer définitivement").font(SEMIBOLD))
            .padding([10, 18])
            .style(style::alert_button(c, true))
            .on_press_maybe(form.can_confirm().then_some(DeleteMessage::Confirm)),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    super::modal(c, col, actions, 640.0, window_height)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(family_name: &str, typed: &str) -> DeleteForm {
        DeleteForm {
            patient_id: 1,
            display_name: String::new(),
            family_name: family_name.into(),
            summary: DeletionSummary::default(),
            typed: typed.into(),
            error: None,
        }
    }

    #[test]
    fn confirmation_par_le_nom() {
        assert!(!form("Martin", "").can_confirm());
        assert!(!form("Martin", "Marti").can_confirm());
        assert!(!form("Martin", "Durand").can_confirm());
        for typed in ["Martin", "martin", "MARTIN", "  Martin  "] {
            assert!(form("Martin", typed).can_confirm(), "{typed:?}");
        }
        assert!(form("Éléonore", "eleonore").can_confirm());
        assert!(!form("", "").can_confirm(), "nom vide : jamais");
    }

    #[test]
    fn collegues_cites() {
        let mut f = form("Martin", "");
        f.summary.consultations = vec![(None, 1), (Some(9), 2), (Some(10), 3)];
        let names = HashMap::from([(9, "Moi".to_string()), (10, "Inès Moreau".to_string())]);
        assert_eq!(
            colleagues(&f, &names, Some(9)).as_deref(),
            Some("dont 3 de Inès Moreau")
        );
        assert_eq!(
            colleagues(&f, &names, Some(10)).as_deref(),
            Some("dont 2 de Moi")
        );
    }
}
