//! Les pistes repérées dans l'anamnèse (onglet Hypothèses, US6) : chaque
//! hypothèse du catalogue a des mots-clés ; on les cherche, sans accents,
//! dans le texte de l'anamnèse.

use super::ClinicalExam;
use super::catalogue::{self, Hypothesis};
use crate::model::text::fold;

/// Une hypothèse suggérée et les mots qui l'ont fait proposer.
#[derive(Debug, Clone, PartialEq)]
pub struct Suggestion {
    pub hypothesis: &'static Hypothesis,
    pub found: Vec<&'static str>,
}

/// Les hypothèses dont un mot-clé apparaît dans l'anamnèse, hors celles
/// que le praticien a retirées.
pub fn suggestions(anamnesis: &str, exam: &ClinicalExam) -> Vec<Suggestion> {
    // Apostrophe typographique → droite, comme dans les mots-clés.
    let text = fold(&anamnesis.replace('’', "'"));
    catalogue::HYPOTHESES
        .iter()
        .filter(|h| !exam.dismissed.iter().any(|d| d == h.code))
        .filter_map(|h| {
            let found: Vec<&'static str> = h
                .keywords
                .iter()
                .copied()
                .filter(|k| text.contains(k))
                .collect();
            (!found.is_empty()).then_some(Suggestion {
                hypothesis: h,
                found,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pistes_de_l_anamnese() {
        let text = "Douleur jusqu’au pied, descend dans le Mollet, aggravée à la TOUX.";
        let found = suggestions(text, &ClinicalExam::default());
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].hypothesis.code, "radiculopathie-lombaire");
        assert_eq!(found[0].found, ["mollet", "jusqu'au pied", "toux"]);
    }

    #[test]
    fn une_hypothese_retiree_ne_revient_pas() {
        let mut exam = ClinicalExam::default();
        exam.dismissed.push("radiculopathie-lombaire".into());
        assert!(suggestions("mollet", &exam).is_empty());
    }

    #[test]
    fn rien_dans_un_texte_neutre() {
        assert!(suggestions("Bilan annuel, rien à signaler.", &ClinicalExam::default()).is_empty());
    }
}
