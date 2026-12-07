//! Les modèles d'exemple fournis à chaque praticien : « Lombalgie » et
//! « Cervicalgie ». Ils arrivent en brouillon, marqués « Exemple à relire » :
//! leur contenu clinique doit être relu et validé par le praticien avant
//! d'être proposé en consultation.

use super::consultation::TextField;
use super::template::{Level, RedFlag, Template, TemplateBody};

/// Un modèle d'exemple : son nom et son contenu.
pub struct Example {
    pub name: &'static str,
    pub body: TemplateBody,
}

impl Example {
    /// Le modèle à enregistrer pour ce praticien : en brouillon, « à relire ».
    pub fn template(&self, practitioner_id: i64) -> Template {
        let mut t = Template::new(practitioner_id, self.name);
        t.is_example = true;
        t.body = self.body.clone();
        t
    }
}

/// Construit un corps de modèle à partir de listes simples.
fn body(keywords: &[&str], texts: &[(TextField, &str)], flags: &[(&str, Level)]) -> TemplateBody {
    let mut body = TemplateBody::default();
    for k in keywords {
        // Les mots-clés ci-dessous sont tous valides (testé plus bas).
        let _ = body.add_keyword(k);
    }
    for (field, text) in texts {
        body.set_text(*field, text.to_string());
    }
    body.flags = flags
        .iter()
        .map(|(label, level)| RedFlag::new(label, *level))
        .collect();
    body
}

pub fn examples() -> Vec<Example> {
    use Level::{Medical, Urgent};
    use TextField::{Anamnesis, Conclusion, Examination};
    let mut list = vec![
        Example {
            name: "Lombalgie",
            body: body(
                &[
                    "lombalgie",
                    "lumbago",
                    "lombosciatique",
                    "sciatique",
                    "tour de rein",
                    "mal de dos",
                    "lombaire",
                ],
                &[
                    (
                        Anamnesis,
                        "Début : brutal / progressif — depuis …\n\
                         Mécanisme : effort de soulèvement / torsion / sans cause\n\
                         Horaire : mécanique / inflammatoire (réveils nocturnes, dérouillage > 30 min)\n\
                         Irradiation : fesse / cuisse / sous le genou (trajet L5 / S1)\n\
                         Paresthésies : …\n\
                         Aggravé par toux, éternuement : oui / non\n\
                         Épisodes antérieurs : …\n\
                         Retentissement pro / sommeil : …",
                    ),
                    (
                        Examination,
                        "Inspection, attitude antalgique : …\n\
                         Schober : … cm\n\
                         Lasègue : D … / G …   Léri : …\n\
                         ROT rotulien / achilléen : …\n\
                         Testing L4 (talons) L5 (gros orteil) S1 (pointes) : …\n\
                         Sensibilité : …\n\
                         Tests sacro-iliaques : …",
                    ),
                    (
                        Conclusion,
                        "Rester actif, éviter l'alitement.\n\
                         Reprise progressive des activités.\n\
                         Chaleur locale si soulagement.\n\
                         Revoir le médecin si pas d'amélioration sous 4 à 6 semaines, ou \
                         immédiatement en cas de troubles urinaires ou d'engourdissement du périnée.",
                    ),
                ],
                &[
                    (
                        "Anesthésie en selle, troubles urinaires ou anaux (queue de cheval)",
                        Urgent,
                    ),
                    ("Déficit moteur important ou qui s'aggrave", Urgent),
                    (
                        "Fièvre, altération de l'état général, amaigrissement",
                        Medical,
                    ),
                    ("Antécédent de cancer", Medical),
                    (
                        "Douleur non mécanique : nocturne, permanente, croissante",
                        Medical,
                    ),
                    ("Traumatisme important ou ostéoporose connue", Medical),
                    ("Premier épisode avant 20 ans ou après 55 ans", Medical),
                    ("Corticothérapie longue, immunodépression", Medical),
                ],
            ),
        },
        Example {
            name: "Cervicalgie",
            body: body(
                &[
                    "cervicalgie",
                    "torticolis",
                    "mal au cou",
                    "nuque",
                    "cervical",
                    "coup du lapin",
                    "whiplash",
                    "nevralgie cervico",
                ],
                &[
                    (
                        Anamnesis,
                        "Début : brutal / progressif — depuis …\n\
                         Mécanisme : posture / faux mouvement / traumatisme (choc, voiture)\n\
                         Irradiation : épaule / bras / main (trajet C5 à C8)\n\
                         Céphalées associées : …\n\
                         Vertiges, troubles visuels, de la parole ou de la déglutition : oui / non\n\
                         Maladresse des mains, troubles de la marche : oui / non\n\
                         Poste de travail, écrans, sommeil : …",
                    ),
                    (
                        Examination,
                        "Mobilité active : flexion … extension … rotations D/G … inclinaisons D/G …\n\
                         Spurling : D … / G …   Distraction : …\n\
                         ROT bicipital / tricipital / styloradial : …\n\
                         Hoffmann : …\n\
                         Testing et sensibilité membres supérieurs : …\n\
                         Palpation, points douloureux : …",
                    ),
                    (
                        Conclusion,
                        "Garder le cou mobile, éviter la minerve.\n\
                         Pauses régulières devant l'écran, écran à hauteur des yeux.\n\
                         Chaleur locale.\n\
                         Consulter en urgence si apparaissent : vertiges, troubles de la vue ou \
                         de la parole, mal de tête brutal et inhabituel.",
                    ),
                ],
                &[
                    (
                        "Vertiges, diplopie, dysarthrie, dysphagie, chute brutale (dissection ?)",
                        Urgent,
                    ),
                    (
                        "Céphalée brutale, inhabituelle, « la pire de sa vie »",
                        Urgent,
                    ),
                    ("Fièvre avec raideur de nuque", Urgent),
                    ("Traumatisme récent (chute, accident de voiture)", Medical),
                    (
                        "Signes de myélopathie : maladresse des mains, troubles de la marche",
                        Medical,
                    ),
                    ("Antécédent de cancer, amaigrissement", Medical),
                    (
                        "Polyarthrite rhumatoïde ou trisomie 21 (instabilité C1-C2)",
                        Medical,
                    ),
                ],
            ),
        },
    ];
    // Les questionnaires à proposer (codes du catalogue, tous valides).
    for (example, codes) in list
        .iter_mut()
        .zip([&["startback", "eifel"][..], &["ndi"][..]])
    {
        for code in codes {
            example.body.add_questionnaire(code);
        }
    }
    // Les régions de tests cliniques cochées d'office.
    for (example, regions) in list.iter_mut().zip([
        &["lombaire", "sacro-iliaque", "neuro-mi"][..],
        &["cervical", "neuro-ms"][..],
    ]) {
        for region in regions {
            example.body.toggle_region(region);
        }
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::template::TemplateBody;

    #[test]
    fn exemples_valides() {
        let all = examples();
        assert_eq!(
            all.iter().map(|e| e.name).collect::<Vec<_>>(),
            ["Lombalgie", "Cervicalgie"]
        );
        for example in &all {
            let t = example.template(1);
            assert_eq!(t.validate(), Ok(()), "{}", example.name);
            assert!(t.is_example && !t.active, "brouillon à relire");
            assert!(!t.body.text(TextField::Anamnesis).is_empty());
            assert!(!t.body.flags.is_empty());
            // Aucun mot-clé n'a été refusé en route.
            let mut check = TemplateBody::default();
            for k in &t.body.keywords {
                assert_eq!(check.add_keyword(k), Ok(true), "{k}");
            }
        }
        let lombalgie = &all[0].body;
        assert_eq!(lombalgie.keywords.len(), 7);
        assert_eq!(lombalgie.flags.len(), 8);
        assert_eq!(all[1].body.flags.len(), 7);
        assert_eq!(lombalgie.questionnaires, ["startback", "eifel"]);
        assert_eq!(all[1].body.questionnaires, ["ndi"]);
        assert_eq!(lombalgie.regions, ["lombaire", "sacro-iliaque", "neuro-mi"]);
        assert_eq!(all[1].body.regions, ["cervical", "neuro-ms"]);
    }
}
