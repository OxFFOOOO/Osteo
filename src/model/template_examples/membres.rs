//! Exemples des membres : épaule, hanche / fesse, genou, cheville / pied,
//! coude / poignet / main.

use super::{Example, body};
use crate::model::consultation::TextField::{Anamnesis, Conclusion, Examination};
use crate::model::template::Level::{Medical, Urgent};

pub(super) fn epaule() -> Example {
    Example {
        code: "epaule",
        name: "Épaule",
        body: body(
            &[
                "epaule",
                "scapulalgie",
                "omalgie",
                "coiffe des rotateurs",
                "capsulite",
            ],
            &[
                (
                    Anamnesis,
                    "Côté : D / G — membre dominant : D / G\n\
                     Début : brutal / progressif — depuis …\n\
                     Traumatisme : chute, luxation, effort : …\n\
                     Douleur nocturne, couché sur l'épaule : oui / non\n\
                     Mouvements douloureux : …\n\
                     Perte de force : oui / non   Raideur : oui / non\n\
                     Irradiation : bras / coude / cou : …   Fourmillements : …\n\
                     Activité, sport, profession : …",
                ),
                (
                    Examination,
                    "Inspection : amyotrophie, déformation : …\n\
                     Mobilité active : flexion … abduction … RE … RI …\n\
                     Mobilité passive : flexion … abduction … RE … RI …\n\
                     Arc douloureux : …\n\
                     Tests de coiffe et de conflit : …\n\
                     Examen cervical : …\n\
                     Examen neurologique du membre supérieur : …",
                ),
                (
                    Conclusion,
                    "Garder l'épaule mobile dans les amplitudes non douloureuses, éviter l'immobilisation.\n\
                     Limiter temporairement les gestes bras au-dessus de la tête.\n\
                     Chaleur ou froid selon le soulagement.\n\
                     Consulter rapidement si le bras ne se lève plus du tout ou si l'épaule devient chaude, rouge et gonflée avec de la fièvre.",
                ),
            ],
            &[
                (
                    "Douleur de l'épaule gauche ou des deux épaules avec oppression thoracique, essoufflement, sueurs, déclenchée par l'effort (syndrome coronarien aigu)",
                    Urgent,
                ),
                (
                    "Épaule déformée, perte du galbe, bras bloqué après une chute, une crise d'épilepsie ou une électrocution (luxation non réduite, fracture)",
                    Urgent,
                ),
                (
                    "Épaule chaude, rouge, gonflée, avec fièvre ; douleur à tout mouvement ; diabète, immunodépression ou infiltration récente (arthrite septique)",
                    Urgent,
                ),
                (
                    "Douleur de l'épaule apparue avec une douleur abdominale : après un choc sur le ventre, ou chez une femme avec retard de règles (hémorragie intra-abdominale, rate, grossesse extra-utérine)",
                    Urgent,
                ),
                (
                    "Bras gonflé, lourd, bleuté, veines visibles, souvent après un effort répété du bras (thrombose veineuse du membre supérieur)",
                    Urgent,
                ),
                (
                    "Après 50 ans : céphalée temporale récente, cuir chevelu douloureux, douleur de la mâchoire en mâchant, troubles visuels (maladie de Horton)",
                    Urgent,
                ),
                (
                    "Impossibilité soudaine de lever le bras après un traumatisme ou un effort, alors que le bras se lève passivement (rupture aiguë de la coiffe, avis chirurgical rapide)",
                    Medical,
                ),
                (
                    "Douleur très intense de l'épaule, puis faiblesse et fonte musculaire quelques jours plus tard (névralgie amyotrophiante, Parsonage-Turner)",
                    Medical,
                ),
                (
                    "Faiblesse, fourmillements, réflexes modifiés au membre supérieur (atteinte radiculaire ou plexique)",
                    Medical,
                ),
                (
                    "Fumeur ou ancien fumeur, douleur de l'épaule et du bras, ptosis et myosis du même côté, toux ou crachats de sang (tumeur de l'apex pulmonaire, Pancoast)",
                    Medical,
                ),
                (
                    "Antécédent de cancer, amaigrissement inexpliqué, masse, douleur nocturne permanente (tumeur, métastase)",
                    Medical,
                ),
                (
                    "Après 50 ans : douleur et raideur des deux épaules (et des hanches), raideur matinale de plus de 45 min, fatigue (pseudo-polyarthrite rhizomélique)",
                    Medical,
                ),
                (
                    "Bras froid, pâle, fatigable à l'effort, pouls ou tension différents entre les bras (atteinte artérielle, défilé thoraco-brachial)",
                    Medical,
                ),
                (
                    "Corticothérapie, alcool, drépanocytose ou plongée, avec douleur profonde et raideur progressive (ostéonécrose de la tête humérale)",
                    Medical,
                ),
            ],
        ),
    }
    .with(&["quickdash"], &["epaule", "neuro-ms"])
}

pub(super) fn hanche() -> Example {
    Example {
        code: "hanche",
        name: "Hanche / fesse",
        body: body(
            &[
                "hanche",
                "coxa",
                "fessalgie",
                "fesse",
                "pygalgie",
                "inguinal",
                "pli de l'aine",
                "pubalgie",
                "pubis",
                "trochant",
                "psoas",
            ],
            &[
                (
                    Anamnesis,
                    "Côté : D / G\n\
                     Début : brutal / progressif — chute : …\n\
                     Siège : aine / fesse / face latérale / cuisse : …\n\
                     Boiterie, périmètre de marche : …\n\
                     Douleur nocturne, au premier pas : oui / non\n\
                     Enfiler les chaussettes : facile / difficile\n\
                     Sport : …\n\
                     Antécédents : prothèse, corticoïdes, alcool : …\n\
                     Troubles urinaires ou gynécologiques : oui / non",
                ),
                (
                    Examination,
                    "Marche, boiterie, appui unipodal : …\n\
                     Mobilité : flexion … RI … RE … abduction …\n\
                     FABER : D … / G …   FADIR : D … / G …\n\
                     Palpation : trochanter, pubis, insertions : …\n\
                     Examen lombaire et sacro-iliaque : …\n\
                     Pouls : …",
                ),
                (
                    Conclusion,
                    "Marcher selon la tolérance, éviter le repos complet.\n\
                     Éviter les positions assises très basses et les jambes croisées si elles réveillent la douleur.\n\
                     Chaleur locale si soulagement.\n\
                     Consulter rapidement si l'appui devient impossible, si la hanche est très douloureuse avec de la fièvre, ou en cas de troubles urinaires ou d'engourdissement du périnée.",
                ),
            ],
            &[
                (
                    "Appui ou marche impossible après une chute, jambe raccourcie et tournée en dehors, surtout après 65 ans ou ostéoporose (fracture du col du fémur)",
                    Urgent,
                ),
                (
                    "Hanche très douloureuse, fièvre, appui refusé, mobilité passive très limitée ; enfant qui boite avec fièvre (arthrite septique)",
                    Urgent,
                ),
                (
                    "Enfant ou adolescent de 10 à 16 ans (souvent en surpoids) : douleur de hanche, de cuisse ou de genou et boiterie, la hanche part en rotation externe quand on la fléchit (épiphysiolyse fémorale supérieure)",
                    Urgent,
                ),
                (
                    "Anesthésie en selle, troubles urinaires ou anaux récents (syndrome de la queue de cheval)",
                    Urgent,
                ),
                (
                    "Douleur brutale de l'aine ou du bas-ventre : avec douleur du testicule, ou chez une femme avec retard de règles ou saignement (torsion testiculaire ou d'annexe, grossesse extra-utérine)",
                    Urgent,
                ),
                (
                    "Masse de l'aine douloureuse, qui ne rentre plus, avec vomissements (hernie étranglée)",
                    Urgent,
                ),
                (
                    "Cuisse ou jambe gonflée, chaude, douloureuse, surtout après immobilisation ou chirurgie (thrombose veineuse profonde)",
                    Urgent,
                ),
                (
                    "Douleur lombaire, abdominale ou de l'aine brutale, masse abdominale battante, plus de 50 ans à risque cardiovasculaire (anévrisme aorto-iliaque)",
                    Urgent,
                ),
                (
                    "Douleur de l'aine qui augmente à l'appui et à la course, douleur nocturne ; coureur, femme mince, ostéoporose (fracture de fatigue du col fémoral)",
                    Medical,
                ),
                (
                    "Corticothérapie, alcool, drépanocytose, VIH ou plongée : douleur de l'aine progressive (ostéonécrose de la tête fémorale)",
                    Medical,
                ),
                (
                    "Enfant de 4 à 10 ans qui boite, sans fièvre, mobilité de hanche diminuée (ostéochondrite, Legg-Calvé-Perthes)",
                    Medical,
                ),
                (
                    "Antécédent de cancer, amaigrissement inexpliqué, douleur nocturne permanente (métastase, tumeur)",
                    Medical,
                ),
                (
                    "Douleur de fesse ou de cuisse à la marche qui cède à l'arrêt, pouls diminués (artériopathie, claudication)",
                    Medical,
                ),
                (
                    "Brûlures urinaires, fièvre, pertes vaginales, douleur pelvienne (infection urinaire ou gynécologique)",
                    Medical,
                ),
                (
                    "Douleur de fesse alternante, réveils en fin de nuit, raideur matinale de plus de 30 min, début avant 40 ans (spondyloarthrite, sacro-iliite)",
                    Medical,
                ),
                (
                    "Après 50 ans : douleur et raideur des deux hanches et des épaules, raideur matinale de plus de 45 min (pseudo-polyarthrite rhizomélique)",
                    Medical,
                ),
            ],
        ),
    }
    .with(&[], &["hanche", "sacro-iliaque", "lombaire"])
}

pub(super) fn genou() -> Example {
    Example {
        code: "genou",
        name: "Genou",
        body: body(
            &[
                "genou",
                "gonalgie",
                "gonarthrose",
                "rotul",
                "menisqu",
                "ligament croise",
                "patell",
                "poplit",
            ],
            &[
                (
                    Anamnesis,
                    "Côté : D / G\n\
                     Traumatisme : mécanisme …, craquement : oui / non, gonflement immédiat : oui / non\n\
                     Dérobements : oui / non   Blocages : oui / non\n\
                     Douleur : escaliers / accroupi / à la course : …\n\
                     Gonflement : …\n\
                     Sport : …\n\
                     Antécédents : chirurgie, infiltration : …",
                ),
                (
                    Examination,
                    "Inspection : épanchement, axe : …\n\
                     Choc rotulien : …\n\
                     Mobilité : flexion … extension …\n\
                     Lachman : …   Tiroirs : …   Varus / valgus : …\n\
                     Tests méniscaux : …\n\
                     Palpation des interlignes : …\n\
                     Examen de la hanche : …\n\
                     Pouls, mollet : …",
                ),
                (
                    Conclusion,
                    "Garder le genou mobile, marcher selon la tolérance.\n\
                     Froid et surélévation si le genou est gonflé.\n\
                     Reprise sportive progressive.\n\
                     Consulter rapidement si le genou se bloque, gonfle fortement, devient chaud avec de la fièvre, ou si le mollet devient gonflé et douloureux.",
                ),
            ],
            &[
                (
                    "Genou chaud, rouge, gonflé, fièvre, douleur à tout mouvement ; plaie, infiltration ou chirurgie récente (arthrite septique)",
                    Urgent,
                ),
                (
                    "Après un traumatisme, un critère d'Ottawa du genou : 55 ans ou plus, douleur à la pression isolée de la rotule ou de la tête du péroné, flexion impossible à 90°, appui impossible (4 pas, boiterie admise) tout de suite et à l'examen (fracture)",
                    Urgent,
                ),
                (
                    "Genou déformé ou luxé, ou pied froid, pâle, sans pouls après un traumatisme (luxation du genou, lésion de l'artère poplitée)",
                    Urgent,
                ),
                (
                    "Mollet gonflé, chaud, douloureux, après immobilisation, plâtre, chirurgie, long voyage ou contraception œstrogénique (thrombose veineuse profonde)",
                    Urgent,
                ),
                (
                    "Douleur intense de la jambe, disproportionnée, loge tendue, fourmillements, après un traumatisme ou un effort (syndrome des loges)",
                    Urgent,
                ),
                (
                    "Genou bloqué : extension complète impossible (anse de seau méniscale, corps étranger)",
                    Medical,
                ),
                (
                    "Gonflement en moins de 2 h après un traumatisme, craquement, dérobement (rupture du ligament croisé, fracture, hémarthrose)",
                    Medical,
                ),
                (
                    "Enfant ou adolescent : douleur du genou avec boiterie ou hanche limitée (douleur projetée de hanche, épiphysiolyse, Perthes)",
                    Medical,
                ),
                (
                    "Douleur nocturne, permanente, gonflement osseux ou masse, surtout chez l'adolescent ou l'adulte jeune ; antécédent de cancer (tumeur osseuse, métastase)",
                    Medical,
                ),
                (
                    "Gonflement sans traumatisme, plusieurs articulations, crise de goutte, psoriasis, diarrhée ou infection urinaire récente (arthrite inflammatoire, microcristalline ou réactionnelle)",
                    Medical,
                ),
                (
                    "Pied qui tombe, fourmillements du dos du pied (atteinte du nerf fibulaire, radiculopathie L5)",
                    Medical,
                ),
                (
                    "Douleur du mollet à la marche qui cède à l'arrêt, pouls diminués (artériopathie)",
                    Medical,
                ),
            ],
        ),
    }
    .with(&[], &["genou", "hanche"])
}

pub(super) fn cheville() -> Example {
    Example {
        code: "cheville",
        name: "Cheville / pied",
        body: body(
            &[
                "cheville",
                "pied",
                "talalgie",
                "au talon",
                "du talon",
                "calcan",
                "plantaire",
                "aponevros",
                "achille",
                "metatars",
                "orteil",
                "hallux",
            ],
            &[
                (
                    Anamnesis,
                    "Côté : D / G\n\
                     Mécanisme : inversion / réception / choc : …\n\
                     Craquement : oui / non   Appui possible tout de suite : oui / non\n\
                     Gonflement, hématome : …\n\
                     Entorses antérieures, instabilité : …\n\
                     Douleur au premier pas du matin : oui / non\n\
                     Chaussage, sport, diabète : …",
                ),
                (
                    Examination,
                    "Critères d'Ottawa : …\n\
                     Inspection : œdème, ecchymose : …\n\
                     Palpation ligamentaire : LTFA … LCF … deltoïde …\n\
                     Tiroir antérieur : …   Compression (syndesmose) : …\n\
                     Thompson : …\n\
                     Mobilité : flexion dorsale … flexion plantaire …\n\
                     Pouls, sensibilité : …",
                ),
                (
                    Conclusion,
                    "Appui selon la tolérance, marcher dès que possible.\n\
                     Froid, surélévation et contention les premiers jours si gonflement.\n\
                     Rééducation proprioceptive avant la reprise du sport.\n\
                     Consulter rapidement si l'appui reste impossible, si le mollet est gonflé et douloureux, ou si le pied devient froid ou engourdi.",
                ),
            ],
            &[
                (
                    "Après un traumatisme, un critère d'Ottawa : appui impossible (4 pas) tout de suite et à l'examen, ou douleur à la pression du bord postérieur ou de la pointe d'une malléole (6 derniers cm), de la base du 5e métatarsien ou de l'os naviculaire (fracture)",
                    Urgent,
                ),
                (
                    "Déformation, plaie ouverte, pied froid ou pâle, pouls absent (fracture-luxation, lésion vasculaire)",
                    Urgent,
                ),
                (
                    "Coup de fouet au mollet ou au talon, impossible de monter sur la pointe, signe de Thompson positif (rupture du tendon d'Achille)",
                    Urgent,
                ),
                (
                    "Mollet gonflé, chaud, douloureux (thrombose veineuse profonde)",
                    Urgent,
                ),
                (
                    "Douleur disproportionnée, loge tendue, fourmillements après un traumatisme (syndrome des loges)",
                    Urgent,
                ),
                (
                    "Articulation chaude, rouge, gonflée, avec fièvre (arthrite septique)",
                    Urgent,
                ),
                (
                    "Diabète ou neuropathie : plaie, ulcère, ou pied chaud, rouge, gonflé et peu douloureux (pied diabétique, pied de Charcot)",
                    Medical,
                ),
                (
                    "Douleur osseuse précise qui augmente à l'effort, après une hausse d'entraînement ; coureuse, ostéoporose (fracture de fatigue)",
                    Medical,
                ),
                (
                    "Douleur au-dessus de la cheville en rotation externe, ecchymose étendue, instabilité importante (entorse grave, lésion de la syndesmose)",
                    Medical,
                ),
                (
                    "Crise brutale, rouge, très douloureuse du gros orteil ou de la cheville, sans traumatisme (goutte, arthrite)",
                    Medical,
                ),
                (
                    "Talalgie des deux côtés, raideur matinale, avant 40 ans, psoriasis, uvéite ou diarrhée chronique (spondyloarthrite, enthésite)",
                    Medical,
                ),
                (
                    "Pied qui tombe, fourmillements, perte de force (atteinte du nerf fibulaire, radiculopathie L5 / S1)",
                    Medical,
                ),
                (
                    "Douleur nocturne, permanente, masse ; antécédent de cancer (tumeur)",
                    Medical,
                ),
            ],
        ),
    }
    .with(&[], &["cheville"])
}

pub(super) fn coude() -> Example {
    Example {
        code: "coude",
        name: "Coude / poignet / main",
        body: body(
            &[
                "coude",
                "epicondyl",
                "epitrochl",
                "poignet",
                "doigt",
                "pouce",
                "carpien",
                "quervain",
                "dupuytren",
            ],
            &[
                (
                    Anamnesis,
                    "Côté : D / G — main dominante : D / G\n\
                     Mécanisme : chute sur la main / gestes répétés : …\n\
                     Métier, sport : …\n\
                     Fourmillements : quels doigts … la nuit : oui / non\n\
                     Perte de force, objets qui tombent : oui / non\n\
                     Gonflement : …   Raideur matinale : …\n\
                     Doigt qui se bloque : oui / non",
                ),
                (
                    Examination,
                    "Inspection : gonflement, déformation, amyotrophie : …\n\
                     Mobilité : coude … poignet … doigts …\n\
                     Palpation : épicondyle, épitrochlée, tabatière anatomique, styloïde radiale : …\n\
                     Cozen : …   Finkelstein : …   Phalen : …   Tinel : …\n\
                     Force de préhension : …\n\
                     Examen cervical et neurologique du membre supérieur : …\n\
                     Pouls : …",
                ),
                (
                    Conclusion,
                    "Doser les gestes répétés, faire des pauses.\n\
                     Garder la mobilité des doigts et du poignet.\n\
                     Froid si gonflement, chaleur si raideur.\n\
                     Consulter rapidement après une chute sur la main si le poignet reste douloureux, ou en cas de plaie avec un doigt qui ne bouge plus ou qui est insensible.",
                ),
            ],
            &[
                (
                    "Après une chute sur la main : douleur dans la tabatière anatomique ou à la compression du pouce dans son axe (fracture du scaphoïde)",
                    Urgent,
                ),
                (
                    "Déformation, gonflement important, mouvement impossible après un traumatisme (fracture, luxation du coude)",
                    Urgent,
                ),
                (
                    "Main froide, pâle ou bleutée ; douleur intense disproportionnée, loge tendue, fourmillements, après un traumatisme ou sous plâtre (ischémie, syndrome des loges)",
                    Urgent,
                ),
                (
                    "Doigt, gaine ou articulation rouge, chaude, gonflée, avec fièvre, après une piqûre, une morsure ou une plaie ; bursite du coude chaude avec fièvre (phlegmon des gaines, arthrite ou bursite septique)",
                    Urgent,
                ),
                (
                    "Plaie de la main, doigt qui ne plie plus ou ne s'étend plus, ou zone insensible (section de tendon ou de nerf)",
                    Urgent,
                ),
                (
                    "Douleur du bras gauche ou du coude avec oppression thoracique à l'effort (syndrome coronarien aigu)",
                    Urgent,
                ),
                (
                    "Faiblesse brutale d'une main avec trouble de la parole ou visage asymétrique (AVC)",
                    Urgent,
                ),
                (
                    "Craquement et douleur au pli du coude lors d'un effort, perte de force pour tourner la main paume vers le haut, biceps remonté (rupture du tendon distal du biceps, avis chirurgical rapide)",
                    Medical,
                ),
                (
                    "Fourmillements permanents, fonte des muscles de la main, maladresse, objets qui tombent (compression nerveuse sévère, maladie neurologique)",
                    Medical,
                ),
                (
                    "Fourmillements des deux mains avec troubles de la marche ou décharge électrique en penchant la tête en avant (myélopathie cervicale)",
                    Medical,
                ),
                (
                    "Doigts qui blanchissent puis bleuissent au froid, petites plaies du bout des doigts (phénomène de Raynaud secondaire, sclérodermie)",
                    Medical,
                ),
                (
                    "Plusieurs articulations des deux mains gonflées, raideur matinale de plus de 30 min (polyarthrite rhumatoïde, rhumatisme inflammatoire)",
                    Medical,
                ),
                (
                    "Masse qui grossit ou dure, douleur nocturne permanente ; antécédent de cancer (tumeur)",
                    Medical,
                ),
            ],
        ),
    }
    .with(&["quickdash"], &["neuro-ms", "cervical"])
}
