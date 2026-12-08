//! Exemples généraux : bilan / check-up, céphalées, ATM / mâchoire.

use super::{Example, body};
use crate::model::consultation::TextField::{Anamnesis, Conclusion, Examination};
use crate::model::template::Level::{Medical, Urgent};

pub(super) fn bilan() -> Example {
    Example {
        code: "bilan",
        name: "Bilan / check-up",
        body: body(
            &[
                "check",
                "bilan",
                "routine",
                "revision",
                "entretien",
                "tensions generales",
                "mal partout",
            ],
            &[
                (
                    Anamnesis,
                    "Depuis la dernière séance : évolution …\n\
                     Nouveaux symptômes : …\n\
                     Changements de santé : traitements, examens, chirurgie, chute, grossesse : …\n\
                     Activité physique, travail : …\n\
                     Sommeil : …   Stress, fatigue : …\n\
                     Sphères digestive, urinaire, ORL, gynécologique : …",
                ),
                (
                    Examination,
                    "Posture globale : …\n\
                     Mobilité du rachis : cervical … dorsal … lombaire …\n\
                     Bassin : …\n\
                     Membres : …\n\
                     Zones de tension : …\n\
                     Respiration : …",
                ),
                (
                    Conclusion,
                    "Garder une activité physique régulière.\n\
                     Pauses et mouvements au travail.\n\
                     Consulter le médecin traitant si un symptôme nouveau persiste ou s'aggrave.",
                ),
            ],
            &[
                (
                    "Douleur thoracique à l'effort ou au repos, essoufflement inhabituel, palpitations avec malaise (pathologie cardiaque)",
                    Urgent,
                ),
                (
                    "Faiblesse ou engourdissement brutal d'un côté, trouble de la parole ou de la vision, visage asymétrique, même passagers (AVC, accident ischémique transitoire)",
                    Urgent,
                ),
                (
                    "Céphalée brutale, inhabituelle, « la pire de sa vie » (hémorragie méningée)",
                    Urgent,
                ),
                (
                    "Anesthésie en selle, troubles urinaires ou anaux récents (syndrome de la queue de cheval)",
                    Urgent,
                ),
                (
                    "Amaigrissement inexpliqué (plus de 5 % en 6 à 12 mois), fatigue persistante, sueurs nocturnes (cancer, infection, hémopathie)",
                    Medical,
                ),
                (
                    "Fièvre persistante ou qui revient (infection)",
                    Medical,
                ),
                (
                    "Antécédent de cancer avec une douleur nouvelle (métastase)",
                    Medical,
                ),
                (
                    "Douleur nouvelle non mécanique : nocturne, permanente, croissante, dans une ou plusieurs régions (tumeur, infection, maladie inflammatoire)",
                    Medical,
                ),
                (
                    "Sang dans les selles, selles noires, changement durable du transit après 50 ans (saignement digestif, cancer colorectal)",
                    Medical,
                ),
                (
                    "Sang dans les urines, brûlures, troubles urinaires nouveaux (pathologie urologique)",
                    Medical,
                ),
                (
                    "Essoufflement qui s'aggrave, jambes gonflées (insuffisance cardiaque)",
                    Medical,
                ),
                (
                    "Soif intense, urines abondantes, amaigrissement (diabète)",
                    Medical,
                ),
                (
                    "Chutes répétées, troubles récents de l'équilibre ou de la mémoire (pathologie neurologique, effet d'un médicament)",
                    Medical,
                ),
                (
                    "Masse nouvelle (sein, testicule, ganglion dur et indolore qui persiste) (tumeur)",
                    Medical,
                ),
                (
                    "Tristesse persistante, perte d'intérêt, idées noires (dépression, risque suicidaire)",
                    Medical,
                ),
            ],
        ),
    }
    .with(&[], &[])
}

pub(super) fn cephalees() -> Example {
    Example {
        code: "cephalees",
        name: "Céphalées",
        body: body(
            &[
                "cephalee",
                "cephalalgie",
                "migraine",
                "mal de tete",
                "mal a la tete",
                "maux de tete",
            ],
            &[
                (
                    Anamnesis,
                    "Type : pulsatile / en étau / autre : …\n\
                     Siège : …   Côté : …\n\
                     Fréquence : … par mois   Durée des crises : …\n\
                     Aura : oui / non (durée …)\n\
                     Nausées, gêne à la lumière ou au bruit : oui / non\n\
                     Déclencheurs : règles, sommeil, stress, aliments, écrans : …\n\
                     Réveils nocturnes : oui / non\n\
                     Antalgiques : … jours par mois   Traitement de fond : …\n\
                     Suivi médical : …   Antécédents familiaux : …\n\
                     Douleur cervicale associée : oui / non",
                ),
                (
                    Examination,
                    "Mobilité cervicale : flexion … extension … rotations D/G …\n\
                     Test de flexion-rotation : D … / G …\n\
                     Palpation sous-occipitale : …\n\
                     ATM : …\n\
                     Examen neurologique rapide (nerfs crâniens, Romberg, coordination) : …\n\
                     Tension artérielle : …",
                ),
                (
                    Conclusion,
                    "Tenir un agenda des maux de tête (jours, durée, antalgiques).\n\
                     Ne pas dépasser 10 jours d'antalgiques par mois sans avis médical.\n\
                     Sommeil et repas réguliers, hydratation.\n\
                     Appeler le 15 en cas de mal de tête brutal et inhabituel, de fièvre avec raideur de nuque, ou de trouble de la parole, de la vision ou de la force.",
                ),
            ],
            &[
                (
                    "Céphalée brutale, maximale en moins d'une minute (« coup de tonnerre »), la pire de sa vie (hémorragie méningée, dissection, vasoconstriction cérébrale)",
                    Urgent,
                ),
                (
                    "Fièvre avec raideur de nuque, gêne à la lumière, taches qui ne s'effacent pas à la pression, confusion (méningite, encéphalite)",
                    Urgent,
                ),
                (
                    "Faiblesse ou engourdissement d'un côté, trouble de la parole, perte de vision, vision double, convulsion, troubles de la conscience (AVC, hémorragie, tumeur)",
                    Urgent,
                ),
                (
                    "Céphalée avec douleur du cou d'un côté, ptosis et myosis du même côté, après un traumatisme ou une manipulation (dissection carotidienne ou vertébrale)",
                    Urgent,
                ),
                (
                    "Après 50 ans : céphalée temporale récente, douleur du cuir chevelu, douleur de la mâchoire en mâchant, troubles visuels (maladie de Horton)",
                    Urgent,
                ),
                (
                    "Céphalée après un traumatisme crânien, surtout sous anticoagulant, avec somnolence ou vomissements (hématome intracrânien)",
                    Urgent,
                ),
                (
                    "Œil rouge et douloureux, vision floue, halos autour des lumières (glaucome aigu)",
                    Urgent,
                ),
                (
                    "Grossesse ou post-partum : céphalée nouvelle et intense, troubles visuels, tension élevée (pré-éclampsie, thrombose veineuse cérébrale)",
                    Urgent,
                ),
                (
                    "Tension ≥ 180 / 110 avec céphalée, troubles visuels ou confusion (urgence hypertensive)",
                    Urgent,
                ),
                (
                    "Plusieurs personnes du même logement ont mal à la tête, avec nausées ; chauffage à combustion (intoxication au monoxyde de carbone)",
                    Urgent,
                ),
                (
                    "Céphalée qui s'aggrave sur des semaines, réveille la nuit, maximale au réveil avec vomissements, aggravée par la toux ou l'effort (hypertension intracrânienne, tumeur, avis rapide)",
                    Medical,
                ),
                (
                    "Première céphalée de ce type après 50 ans (tumeur, maladie de Horton)",
                    Medical,
                ),
                (
                    "Changement récent du type, de la fréquence ou de l'intensité des céphalées habituelles (cause secondaire)",
                    Medical,
                ),
                (
                    "Céphalée qui apparaît debout et cède couchée (ou l'inverse) (hypotension ou hypertension intracrânienne)",
                    Medical,
                ),
                (
                    "Aura de plus de 60 min, avec faiblesse d'un côté, toujours du même côté, ou première aura après 40 ans (AIT, malformation, cause secondaire)",
                    Medical,
                ),
                (
                    "Antécédent de cancer, immunodépression, amaigrissement inexpliqué (métastase, infection)",
                    Medical,
                ),
                (
                    "Antalgiques pris 10 jours ou plus par mois (triptans, opioïdes, associations) ou 15 jours ou plus (paracétamol, AINS, aspirine), depuis plus de 3 mois (céphalée par abus médicamenteux)",
                    Medical,
                ),
            ],
        ),
    }
    .with(&["hit6"], &["cervical", "centraux"])
}

pub(super) fn atm() -> Example {
    Example {
        code: "atm",
        name: "ATM / mâchoire",
        body: body(
            &[
                "atm",
                "machoire",
                "bruxis",
                "temporo-mandib",
                "mastication",
                "serrement des dents",
            ],
            &[
                (
                    Anamnesis,
                    "Côté : D / G\n\
                     Douleur en mâchant, en ouvrant : oui / non\n\
                     Bruits : claquement / craquement : …\n\
                     Blocage bouche ouverte ou fermée : oui / non\n\
                     Ouverture limitée : oui / non\n\
                     Serrement, grincement des dents : oui / non\n\
                     Céphalées, douleur d'oreille, acouphènes : …\n\
                     Suivi dentaire, orthodontie, gouttière : …\n\
                     Traumatisme : …   Stress : …",
                ),
                (
                    Examination,
                    "Ouverture buccale : … mm\n\
                     Trajectoire : rectiligne / déviation / déflexion : …\n\
                     Latéralités : D … mm / G … mm   Propulsion : … mm\n\
                     Palpation : masséters, temporaux, ptérygoïdiens : …\n\
                     Bruits articulaires : …\n\
                     Examen cervical : …",
                ),
                (
                    Conclusion,
                    "Alimentation molle quelques jours, éviter les chewing-gums et les grandes ouvertures.\n\
                     Repérer et relâcher le serrement des dents dans la journée (dents séparées, langue au palais).\n\
                     Chaleur locale sur les muscles de la mâchoire.\n\
                     Consulter en urgence si la bouche reste bloquée ouverte.",
                ),
            ],
            &[
                (
                    "Douleur de la mâchoire ou des dents à l'effort, avec oppression thoracique ou essoufflement (syndrome coronarien aigu)",
                    Urgent,
                ),
                (
                    "Après 50 ans : douleur de la mâchoire en mâchant qui oblige à s'arrêter, céphalée temporale, cuir chevelu douloureux, troubles visuels (maladie de Horton)",
                    Urgent,
                ),
                (
                    "Bouche bloquée ouverte, impossible de la fermer (luxation de l'ATM)",
                    Urgent,
                ),
                (
                    "Après un choc au visage : dents qui ne s'emboîtent plus, gonflement, ouverture impossible (fracture de la mandibule ou du condyle)",
                    Urgent,
                ),
                (
                    "Fièvre, gonflement de la joue ou du cou, ouverture très limitée, difficulté à avaler (abcès dentaire, cellulite cervico-faciale)",
                    Urgent,
                ),
                (
                    "Engourdissement du menton, de la lèvre ou de la joue ; faiblesse d'une moitié du visage (tumeur, atteinte nerveuse)",
                    Medical,
                ),
                (
                    "Masse ou gonflement persistant, ganglion dur, plaie de la bouche qui ne guérit pas, dent qui bouge sans raison ; antécédent de cancer (tumeur)",
                    Medical,
                ),
                (
                    "Douleur en décharges électriques brèves, déclenchées en touchant le visage, en se brossant les dents (névralgie du trijumeau)",
                    Medical,
                ),
                (
                    "Ouverture qui diminue progressivement, asymétrie du visage ou de l'occlusion qui s'installe (tumeur, arthrite, hyperplasie condylienne)",
                    Medical,
                ),
                (
                    "Baisse d'audition ou bourdonnement d'une seule oreille, progressif, avec ou sans vertiges (neurinome de l'acoustique)",
                    Medical,
                ),
                (
                    "Plusieurs articulations gonflées et douloureuses, raideur matinale (polyarthrite, rhumatisme inflammatoire)",
                    Medical,
                ),
                (
                    "Traitement par bisphosphonates ou radiothérapie de la tête, os visible dans la bouche (ostéonécrose de la mâchoire)",
                    Medical,
                ),
            ],
        ),
    }
    .with(&[], &["cervical"])
}
