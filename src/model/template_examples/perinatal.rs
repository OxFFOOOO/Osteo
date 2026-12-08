//! Exemples de la périnatalité : femme enceinte, post-partum, nourrisson.

use super::{Example, body};
use crate::model::consultation::TextField::{Anamnesis, Conclusion, Examination};
use crate::model::template::Level::{Medical, Urgent};

pub(super) fn grossesse() -> Example {
    Example {
        code: "grossesse",
        name: "Femme enceinte",
        body: body(
            &[
                "enceinte",
                "grossesse",
                "gestation",
                "prenatal",
                "en siege",
            ],
            &[
                (
                    Anamnesis,
                    "Terme : … SA   Date prévue d'accouchement : …\n\
                     Gestité / parité : G … P …   Accouchements précédents (voie, césarienne) : …\n\
                     Suivi : sage-femme / gynécologue / médecin   Dernière échographie : …\n\
                     Déroulement : tension, diabète gestationnel, saignements, contractions : …\n\
                     Présentation du bébé : …   Mouvements du bébé : normaux / diminués\n\
                     Douleurs : lombaires, pelviennes, symphyse, sciatique, côtes, canal carpien : …\n\
                     Reflux, sommeil, humeur : …",
                ),
                (
                    Examination,
                    "Posture : …\n\
                     Ceinture pelvienne : P4 D … / G …   ASLR : …   Palpation de la symphyse : …\n\
                     Mobilité lombaire : …\n\
                     Examen neurologique (si irradiation) : …\n\
                     Tension artérielle (si possible) : …",
                ),
                (
                    Conclusion,
                    "Rester active, marcher, adapter les positions (coussin entre les genoux pour dormir).\n\
                     Se relever en passant par le côté.\n\
                     Appeler la maternité sans attendre en cas de saignement, de perte de liquide, de contractions régulières avant terme, si le bébé bouge moins, en cas de maux de tête avec troubles de la vue, ou de fièvre.",
                ),
            ],
            &[
                (
                    "Saignement vaginal, quel que soit le terme (fausse couche, placenta praevia, hématome rétroplacentaire)",
                    Urgent,
                ),
                (
                    "Écoulement de liquide par le vagin (rupture des membranes)",
                    Urgent,
                ),
                (
                    "Contractions régulières ou douloureuses avant 37 SA ; ou douleur abdominale intense et continue, ventre dur (menace d'accouchement prématuré, hématome rétroplacentaire)",
                    Urgent,
                ),
                (
                    "Après 20 SA : maux de tête intenses, troubles visuels (mouches, éclairs), douleur en barre sous les côtes, gonflement brutal du visage ou des mains, tension ≥ 140 / 90 (pré-éclampsie, HELLP)",
                    Urgent,
                ),
                (
                    "Le bébé bouge moins ou ne bouge plus (à partir du moment où ses mouvements sont perçus) (souffrance fœtale)",
                    Urgent,
                ),
                (
                    "Fièvre ≥ 38 °C, frissons, brûlures urinaires avec douleur du flanc (pyélonéphrite, chorioamniotite, listériose)",
                    Urgent,
                ),
                (
                    "Mollet gonflé et douloureux ; essoufflement ou douleur thoracique brutale (thrombose veineuse, embolie pulmonaire)",
                    Urgent,
                ),
                (
                    "Début de grossesse (< 12 SA) : douleur du bas-ventre d'un côté, malaise, douleur de l'épaule (grossesse extra-utérine)",
                    Urgent,
                ),
                (
                    "Anesthésie en selle, troubles urinaires ou anaux nouveaux (autres que les envies fréquentes d'uriner), faiblesse d'une jambe qui s'aggrave (syndrome de la queue de cheval)",
                    Urgent,
                ),
                (
                    "Démangeaisons intenses des paumes et des plantes, surtout la nuit, au 3e trimestre (cholestase gravidique)",
                    Medical,
                ),
                (
                    "Vomissements qui empêchent de boire et de manger, perte de poids (vomissements incoercibles)",
                    Medical,
                ),
                (
                    "Douleur du pubis ou du bassin qui empêche de marcher ou de se retourner dans le lit (disjonction symphysaire)",
                    Medical,
                ),
                (
                    "Douleur de l'aine à l'appui en fin de grossesse, boiterie (ostéoporose transitoire de hanche, fracture)",
                    Medical,
                ),
                (
                    "Tristesse ou anxiété persistantes, idées noires ; violences dans le couple (dépression périnatale, violences, orienter)",
                    Medical,
                ),
                (
                    "Absence de suivi de grossesse (orienter vers une sage-femme ou un médecin)",
                    Medical,
                ),
            ],
        ),
    }
    .with(&[], &["lombaire", "sacro-iliaque"])
}

pub(super) fn post_partum() -> Example {
    Example {
        code: "post-partum",
        name: "Post-partum",
        body: body(
            &[
                "partum",
                "accouch",
                "suite de grossesse",
                "post grossesse",
                "cesarienne",
                "episiotomie",
                "perine",
            ],
            &[
                (
                    Anamnesis,
                    "Date de l'accouchement : …   Terme : … SA\n\
                     Voie : voie basse / instruments / césarienne   Péridurale : oui / non\n\
                     Déchirure, épisiotomie : …   Complications (hémorragie, transfusion) : …\n\
                     Saignements actuels : …   Retour de couches : …\n\
                     Allaitement : oui / non\n\
                     Cicatrice : …\n\
                     Continence urinaire, anale, gaz : …\n\
                     Douleurs : lombaires, pelviennes, symphyse, coccyx, cicatrice : …\n\
                     Sommeil, humeur, soutien : …\n\
                     Visite post-natale : …   Rééducation périnéale : …",
                ),
                (
                    Examination,
                    "Posture : …\n\
                     Bassin, symphyse, coccyx : …\n\
                     Diastasis des grands droits : … travers de doigt\n\
                     Cicatrice (avec accord) : …\n\
                     Mobilité lombaire : …\n\
                     Respiration, diaphragme : …",
                ),
                (
                    Conclusion,
                    "Reprendre l'activité progressivement, sans port de charges lourdes au début.\n\
                     Rééducation périnéale avant la reprise du sport.\n\
                     Ne pas rester seule face à la fatigue ou à la tristesse : en parler à la sage-femme ou au médecin.\n\
                     Consulter en urgence en cas de saignements abondants, de fièvre, de maux de tête avec troubles de la vue, de mollet douloureux, d'essoufflement ou d'idées noires.",
                ),
            ],
            &[
                (
                    "Saignements abondants (plus d'une serviette par heure), gros caillots, malaise (hémorragie du post-partum)",
                    Urgent,
                ),
                (
                    "Fièvre ≥ 38 °C, pertes malodorantes, douleur du bas-ventre (endométrite, infection)",
                    Urgent,
                ),
                (
                    "Jusqu'à 6 semaines après l'accouchement : maux de tête intenses, troubles visuels, douleur sous les côtes, tension ≥ 140 / 90, convulsions (pré-éclampsie, éclampsie du post-partum)",
                    Urgent,
                ),
                (
                    "Maux de tête brutaux ou inhabituels, avec vomissements, convulsions ou déficit neurologique (thrombose veineuse cérébrale, AVC)",
                    Urgent,
                ),
                (
                    "Mollet gonflé et douloureux ; essoufflement ou douleur thoracique brutale (thrombose veineuse, embolie pulmonaire, risque maximal les 6 semaines après l'accouchement)",
                    Urgent,
                ),
                (
                    "Jusqu'à 5 mois après l'accouchement : essoufflement à l'effort ou en position couchée, toux la nuit, jambes gonflées, prise de poids rapide, palpitations, fatigue extrême (cardiomyopathie du péripartum)",
                    Urgent,
                ),
                (
                    "Confusion, hallucinations, propos étranges ; idées de se faire du mal ou de faire du mal au bébé (psychose puerpérale, risque suicidaire)",
                    Urgent,
                ),
                (
                    "Anesthésie en selle, rétention urinaire ou incontinence anale nouvelles avec faiblesse des jambes, surtout après péridurale (queue de cheval, hématome péridural)",
                    Urgent,
                ),
                (
                    "Maux de tête en position debout, soulagés couchée, après péridurale ou rachianesthésie (brèche de la dure-mère)",
                    Medical,
                ),
                (
                    "Sein rouge, chaud, douloureux avec fièvre ou frissons (mastite, abcès du sein)",
                    Medical,
                ),
                (
                    "Cicatrice de césarienne ou d'épisiotomie rouge, chaude, suintante, désunie, ou douleur croissante (infection, hématome)",
                    Medical,
                ),
                (
                    "Douleur du pubis ou du bassin qui empêche de marcher, de monter un escalier ou de se retourner dans le lit (disjonction symphysaire)",
                    Medical,
                ),
                (
                    "Douleur intense et persistante du coccyx, surtout assise (fracture ou luxation du coccyx)",
                    Medical,
                ),
                (
                    "Douleur dorsale ou lombaire brutale, ou douleur de l'aine à l'appui, pendant l'allaitement (fracture vertébrale, ostéoporose de la grossesse et de l'allaitement, ostéoporose transitoire de hanche)",
                    Medical,
                ),
                (
                    "Incontinence urinaire ou anale, gaz non retenus, pesanteur vaginale (lésion du sphincter anal, prolapsus, rééducation périnéale)",
                    Medical,
                ),
                (
                    "Tristesse, pleurs, perte d'intérêt, anxiété depuis plus de 2 semaines, difficulté à s'occuper du bébé (dépression du post-partum)",
                    Medical,
                ),
                (
                    "Violences dans le couple (violences conjugales, orienter)",
                    Medical,
                ),
            ],
        ),
    }
    .with(&[], &["lombaire", "sacro-iliaque"])
}

pub(super) fn nourrisson() -> Example {
    let mut example = Example {
        code: "nourrisson",
        name: "Nourrisson",
        body: body(
            &[
                "nourrisson",
                "bebe",
                "plagiocephal",
                "brachycephal",
                "torticolis congenital",
                "tetee",
                "succion",
            ],
            &[
                (
                    Anamnesis,
                    "Âge : … (âge corrigé si prématuré : …)\n\
                     Grossesse : …\n\
                     Accouchement : terme … SA, durée …, voie basse / césarienne, instruments …, présentation …, réanimation : oui / non\n\
                     Poids de naissance : …   Poids actuel : …\n\
                     Alimentation : sein / biberon, tétée, succion, régurgitations : …\n\
                     Sommeil : …   Pleurs : … h par jour, horaires …\n\
                     Selles : …\n\
                     Position préférée de la tête : …\n\
                     Développement : tenue de tête, sourire, motricité : …\n\
                     Suivi pédiatrique, vaccinations : …",
                ),
                (
                    Examination,
                    "État général, teint, tonus : …\n\
                     Motricité spontanée, symétrie : …\n\
                     Crâne : forme, sutures, fontanelles, mesures : …\n\
                     Cou : rotations D … / G …, inclinaisons D … / G …\n\
                     Clavicules : …\n\
                     Hanches : abduction D … / G …, plis : …\n\
                     Succion : …",
                ),
                (
                    Conclusion,
                    "Coucher le bébé sur le dos ; alterner le côté de la tête et les positions d'éveil (sur le ventre, sous surveillance).\n\
                     Consulter en urgence en cas de fièvre avant 3 mois, de refus de boire, de vomissements verts, de bébé très somnolent ou difficile à réveiller, de difficulté à respirer, ou de taches qui ne s'effacent pas quand on appuie dessus.",
                ),
            ],
            &[
                (
                    "Fièvre ≥ 38 °C avant 3 mois (infection bactérienne grave)",
                    Urgent,
                ),
                (
                    "Fièvre avec teint gris, pâle ou marbré, geignement, fontanelle bombée, raideur de nuque, taches qui ne s'effacent pas à la pression, recoloration de la peau en 3 s ou plus, convulsion, bébé difficile à réveiller (méningite, sepsis, purpura fulminans)",
                    Urgent,
                ),
                (
                    "Vomissements verts, sanglants, ou en jet après chaque repas (occlusion, volvulus, sténose du pylore)",
                    Urgent,
                ),
                (
                    "Boit moins de la moitié de d'habitude, couches sèches, perte de poids, fontanelle creuse (déshydratation)",
                    Urgent,
                ),
                (
                    "Crises de pleurs aigus inhabituels avec pâleur, jambes repliées, sang dans les selles (invagination intestinale)",
                    Urgent,
                ),
                (
                    "Respiration difficile (tirage, geignement, battement des ailes du nez), pauses respiratoires, malaise ou changement de couleur (détresse respiratoire, malaise grave)",
                    Urgent,
                ),
                (
                    "Bébé mou (« poupée de chiffon »), convulsions, mouvements anormaux, perte d'acquisitions (atteinte neurologique)",
                    Urgent,
                ),
                (
                    "Bleus, brûlures ou fractures inexpliqués chez un bébé qui ne se déplace pas, récit incohérent ; vomissements, somnolence ou périmètre crânien qui augmente sans cause (maltraitance, bébé secoué, signalement)",
                    Urgent,
                ),
                (
                    "Selles décolorées, urines foncées, jaunisse au-delà de 2 semaines (3 si prématuré) (cholestase, atrésie des voies biliaires, avis rapide)",
                    Medical,
                ),
                (
                    "Crâne : crête osseuse sur une suture, forme allongée, triangulaire, ou plagiocéphalie en trapèze ; périmètre crânien qui s'écarte de la courbe (craniosténose, hydrocéphalie, microcéphalie)",
                    Medical,
                ),
                (
                    "Torticolis avec masse dure persistante du cou, apparu après 3 mois, ou avec strabisme, nystagmus ou tête penchée pour regarder (torticolis oculaire ou neurologique, tumeur)",
                    Medical,
                ),
                (
                    "Abduction d'une hanche limitée, plis asymétriques ; siège, premier enfant fille ou antécédent familial (dysplasie / luxation congénitale de hanche)",
                    Medical,
                ),
                (
                    "Bras qui ne bouge pas, douleur quand on le mobilise (paralysie du plexus brachial, fracture de clavicule, ostéomyélite)",
                    Medical,
                ),
                (
                    "Régurgitations avec cassure de la courbe de poids, refus ou pleurs aux tétées, toux ou pauses respiratoires ; sang ou glaires dans les selles, eczéma (reflux pathologique, allergie aux protéines de lait de vache)",
                    Medical,
                ),
                (
                    "Pleurs de plus de 3 h par jour avec fièvre, vomissements, ou apparus après 4 mois (cause organique, pas des coliques)",
                    Medical,
                ),
                (
                    "Pas de tenue de tête à 4 mois, pas de sourire à 2-3 mois, utilisation préférentielle d'une main avant 12 mois, asymétrie motrice persistante (retard ou atteinte neurologique)",
                    Medical,
                ),
                (
                    "Parent épuisé, tristesse, idées noires, envie de secouer le bébé (dépression périnatale, risque de bébé secoué, orienter)",
                    Medical,
                ),
            ],
        ),
    }
    .with(&[], &[]);
    example.body.max_age_months = Some(24);
    example
}
