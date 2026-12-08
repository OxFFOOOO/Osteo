//! Exemples du rachis : lombalgie, cervicalgie, dorsalgie / costalgie.

use super::{Example, body};
use crate::model::consultation::TextField::{Anamnesis, Conclusion, Examination};
use crate::model::template::Level::{Medical, Urgent};

pub(super) fn lombalgie() -> Example {
    Example {
        code: "lombalgie",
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
                    "Anesthésie en selle, rétention ou incontinence urinaire, incontinence \
                     anale, trouble sexuel récent (queue de cheval)",
                    Urgent,
                ),
                (
                    "Sciatique bilatérale ou à bascule (queue de cheval débutante)",
                    Urgent,
                ),
                (
                    "Déficit moteur important, qui s'aggrave ou touche plusieurs racines",
                    Urgent,
                ),
                (
                    "Douleur lombaire ou abdominale brutale, masse abdominale battante, \
                     plus de 50 ans à risque cardiovasculaire (anévrisme de l'aorte)",
                    Urgent,
                ),
                (
                    "Fièvre, frissons, altération de l'état général (infection)",
                    Medical,
                ),
                (
                    "Immunodépression, toxicomanie intraveineuse, infection récente \
                     (urinaire, cutanée), geste rachidien récent (chirurgie, infiltration)",
                    Medical,
                ),
                ("Antécédent de cancer", Medical),
                ("Amaigrissement inexpliqué", Medical),
                ("Premier épisode avant 20 ans ou après 55 ans", Medical),
                (
                    "Douleur non mécanique : nocturne, permanente, non soulagée par le \
                     repos, croissante",
                    Medical,
                ),
                ("Douleur thoracique ou dorsale haute associée", Medical),
                (
                    "Traumatisme important : chute de hauteur, accident de la route (fracture)",
                    Medical,
                ),
                (
                    "Ostéoporose, corticothérapie prolongée ou plus de 70 ans, même après un \
                     traumatisme minime (fracture-tassement)",
                    Medical,
                ),
                ("Déformation rachidienne importante ou récente", Medical),
                (
                    "Raideur matinale de plus de 30 min, réveils en seconde partie de nuit, \
                     amélioration par l'exercice, début avant 40 ans (spondyloarthrite)",
                    Medical,
                ),
                (
                    "Signes neurologiques diffus ou centraux : plusieurs niveaux, troubles \
                     de la marche",
                    Medical,
                ),
            ],
        ),
    }
    .with(&["startback", "eifel"], &["lombaire", "sacro-iliaque", "neuro-mi"])
    .with_keywords(super::keywords_added("Lombalgie"))
}

pub(super) fn cervicalgie() -> Example {
    Example {
        code: "cervicalgie",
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
                    "Vertiges, diplopie, dysarthrie, dysphagie, chute brutale sans perte de \
                     connaissance, nausées, nystagmus, engourdissement du visage, ataxie \
                     (insuffisance vertébro-basilaire, dissection)",
                    Urgent,
                ),
                (
                    "Céphalée ou cervicalgie brutale, inhabituelle, « la pire de sa vie »",
                    Urgent,
                ),
                (
                    "Ptosis et myosis d'un côté (syndrome de Claude Bernard-Horner)",
                    Urgent,
                ),
                (
                    "Fièvre avec raideur de nuque, photophobie ou purpura (méningite)",
                    Urgent,
                ),
                (
                    "Traumatisme récent avec un critère de la règle canadienne : 65 ans ou \
                     plus, mécanisme dangereux, paresthésies des membres, ou rotation active \
                     impossible à 45° de chaque côté",
                    Urgent,
                ),
                (
                    "Troubles sphinctériens, ou déficit neurologique qui s'aggrave \
                     rapidement (compression médullaire)",
                    Urgent,
                ),
                (
                    "Douleur du cou, de la mâchoire ou du bras gauche déclenchée par \
                     l'effort, oppression thoracique (origine cardiaque)",
                    Urgent,
                ),
                (
                    "Après 50 ans : céphalée temporale récente, claudication de la \
                     mâchoire, troubles visuels (maladie de Horton)",
                    Urgent,
                ),
                (
                    "Maladresse des mains, troubles de la marche, signe de Lhermitte, \
                     paresthésies des quatre membres (myélopathie)",
                    Medical,
                ),
                (
                    "Déficit moteur progressif ou touchant plusieurs racines",
                    Medical,
                ),
                (
                    "Polyarthrite rhumatoïde, trisomie 21, syndrome d'Ehlers-Danlos, \
                     chirurgie cervicale haute ; tête lourde, besoin de la tenir, \
                     paresthésies des lèvres (instabilité C1-C2)",
                    Medical,
                ),
                ("Antécédent de cancer", Medical),
                (
                    "Amaigrissement inexpliqué, altération de l'état général ; fumeur avec \
                     douleur de l'épaule et du bras (tumeur de Pancoast)",
                    Medical,
                ),
                (
                    "Douleur non mécanique : nocturne, permanente, croissante",
                    Medical,
                ),
                (
                    "Fièvre, immunodépression, toxicomanie intraveineuse, infection ou geste \
                     cervical récent (infection)",
                    Medical,
                ),
                (
                    "Ostéoporose ou corticothérapie prolongée, même après un traumatisme \
                     minime (fracture)",
                    Medical,
                ),
            ],
        ),
    }
    .with(&["ndi"], &["cervical", "neuro-ms"])
    .with_keywords(super::keywords_added("Cervicalgie"))
}

pub(super) fn dorsalgie() -> Example {
    Example {
        code: "dorsalgie",
        name: "Dorsalgie / costalgie",
        body: body(
            &[
                "dorsal",
                "dorso",
                "interscapul",
                "haut du dos",
                "omoplate",
                "costal",
                "thorac",
                "rachialgie",
            ],
            &[
                (
                    Anamnesis,
                    "Début : brutal / progressif — depuis …\n\
                     Mécanisme : effort, torsion, toux, port de charge, traumatisme : …\n\
                     Horaire : mécanique / inflammatoire (réveils nocturnes, raideur matinale)\n\
                     Douleur à l'inspiration profonde, à la toux : oui / non\n\
                     Lien avec les repas, la digestion, l'effort physique : oui / non\n\
                     Irradiation : en ceinture / vers le sternum / vers le bras : …\n\
                     Essoufflement, palpitations, toux, fièvre : oui / non",
                ),
                (
                    Examination,
                    "Inspection : cyphose, déformation, gibbosité : …\n\
                     Mobilité thoracique : flexion … extension … rotations D/G … inclinaisons D/G …\n\
                     Expansion thoracique : …\n\
                     Palpation : épineuses, côtes, jonctions chondro-costales : …\n\
                     Compression costale : …\n\
                     Examen neurologique des membres inférieurs (si signes) : …",
                ),
                (
                    Conclusion,
                    "Rester actif, éviter le repos prolongé.\n\
                     Respirer amplement plusieurs fois par jour.\n\
                     Chaleur locale si soulagement.\n\
                     Appeler le 15 en cas de douleur thoracique serrant la poitrine, d'essoufflement brutal ou de douleur déchirante dans le dos.",
                ),
            ],
            &[
                (
                    "Douleur thoracique oppressive ou constrictive, irradiant au bras gauche, à la mâchoire ou au dos, déclenchée par l'effort, avec sueurs, nausées ou essoufflement (syndrome coronarien aigu)",
                    Urgent,
                ),
                (
                    "Douleur thoracique ou interscapulaire brutale, déchirante, maximale d'emblée, qui migre, avec malaise ou différence de tension / de pouls entre les bras ; plus encore si Marfan, anévrisme aortique connu, maladie de la valve aortique ou antécédent familial (dissection aortique)",
                    Urgent,
                ),
                (
                    "Essoufflement brutal, douleur à l'inspiration, cœur rapide, crachats de sang, surtout avec risque de thrombose (immobilisation, chirurgie récente, contraception œstrogénique, grossesse ou post-partum, cancer, mollet douloureux) (embolie pulmonaire)",
                    Urgent,
                ),
                (
                    "Essoufflement brutal avec douleur latérale du thorax, chez un sujet jeune, mince, fumeur, ou après un traumatisme thoracique (pneumothorax)",
                    Urgent,
                ),
                (
                    "Traumatisme thoracique violent avec essoufflement, crépitation, mouvement paradoxal du thorax (fractures costales multiples, volet, contusion pulmonaire)",
                    Urgent,
                ),
                (
                    "Troubles urinaires ou anaux, faiblesse ou fourmillements des deux jambes, troubles de la marche, limite nette de sensibilité sur le tronc (compression médullaire)",
                    Urgent,
                ),
                (
                    "Fièvre, toux, crachats, douleur à l'inspiration profonde (pneumopathie, pleurésie)",
                    Medical,
                ),
                (
                    "Douleur liée aux repas ou au jeûne, brûlures d'estomac, nausées ; douleur sous les côtes droites irradiant à l'omoplate droite (ulcère, vésicule biliaire, pancréas)",
                    Medical,
                ),
                (
                    "Douleur du flanc ou dorsale basse avec fièvre, brûlures urinaires, ou douleur en coliques irradiant vers l'aine (pyélonéphrite, colique néphrétique)",
                    Medical,
                ),
                (
                    "Douleur en brûlure ou en ceinture d'un seul côté, puis éruption de vésicules en bande (zona)",
                    Medical,
                ),
                (
                    "Antécédent de cancer (sein, poumon, prostate, rein, thyroïde, myélome) (métastase)",
                    Medical,
                ),
                (
                    "Amaigrissement inexpliqué, altération de l'état général ; toux persistante ou crachats de sang chez un fumeur (cancer, dont bronchique)",
                    Medical,
                ),
                (
                    "Douleur non mécanique : nocturne, permanente, non soulagée par le repos, croissante (tumeur, infection)",
                    Medical,
                ),
                (
                    "Premier épisode de dorsalgie avant 20 ans ou après 55 ans, sans cause mécanique (tumeur, infection, maladie inflammatoire)",
                    Medical,
                ),
                (
                    "Fièvre, immunodépression, toxicomanie intraveineuse, infection ou geste rachidien récent (spondylodiscite)",
                    Medical,
                ),
                (
                    "Ostéoporose, corticothérapie prolongée ou plus de 70 ans, même après un traumatisme minime ou une toux violente (fracture-tassement, fracture de côte)",
                    Medical,
                ),
                (
                    "Déformation récente ou qui s'aggrave (cyphose angulaire, gibbosité) (fracture, tumeur, scoliose évolutive)",
                    Medical,
                ),
                (
                    "Raideur matinale de plus de 30 min, réveils en fin de nuit, douleur du sternum ou des jonctions côtes-sternum, début avant 40 ans (spondyloarthrite)",
                    Medical,
                ),
            ],
        ),
    }
    .with(&[], &[])
}
