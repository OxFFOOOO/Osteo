//! Le catalogue des tests cliniques : régions, tests, hypothèses.
//!
//! Tout est fixe (dans le code) : une consultation n'enregistre que des
//! codes textuels stables (`"slump"`, `"laslett"`). On peut ainsi corriger
//! une valeur ou reformuler une consigne sans toucher aux consultations.
//!
//! **Les valeurs de sensibilité et de spécificité ont été saisies de
//! mémoire** : elles doivent être vérifiées contre leur source avant toute
//! publication (spec 010, FR-023, tâche T034). Quand une valeur n'est pas
//! connue de façon fiable, le test n'en a pas (`accuracy: None`) plutôt
//! qu'un chiffre inventé.

/// Une région du corps : une pastille de la carte.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Region {
    pub code: &'static str,
    pub label: &'static str,
}

/// La valeur diagnostique d'un test, d'après une étude.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Accuracy {
    /// Sensibilité, entre 0 et 1 exclus.
    pub se: f64,
    /// Spécificité, entre 0 et 1 exclus.
    pub sp: f64,
    pub source: &'static str,
}

impl Accuracy {
    /// Rapport de vraisemblance d'un résultat positif.
    pub fn lr_pos(&self) -> f64 {
        self.se / (1.0 - self.sp)
    }

    /// Rapport de vraisemblance d'un résultat négatif.
    pub fn lr_neg(&self) -> f64 {
        (1.0 - self.se) / self.sp
    }
}

/// La nature d'un test : positif / négatif, ou coté sur une échelle
/// (examen neurologique).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestKind {
    /// Positif, négatif ou non concluant.
    Binary,
    /// Réflexe ostéo-tendineux : normal, diminué, aboli, vif.
    Reflex,
    /// Force musculaire cotée de 5 à 0 (échelle MRC).
    Strength,
    /// Sensibilité d'un dermatome : normale, hypo-, anesthésie, dysesthésie.
    Sensation,
}

/// Une valeur d'échelle d'un test coté.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Grade {
    /// Code enregistré (stable).
    pub code: &'static str,
    /// Libellé court, dans une case de la grille (« ↓ », « 4 »).
    pub short: &'static str,
    /// Libellé dans l'examen (« diminué », « 4/5 »).
    pub long: &'static str,
    pub normal: bool,
}

const fn grade(code: &'static str, short: &'static str, long: &'static str, normal: bool) -> Grade {
    Grade {
        code,
        short,
        long,
        normal,
    }
}

static REFLEX_SCALE: [Grade; 4] = [
    grade("n", "N", "normal", true),
    grade("dim", "↓", "diminué", false),
    grade("abs", "0", "aboli", false),
    grade("vif", "↑", "vif", false),
];

static STRENGTH_SCALE: [Grade; 6] = [
    grade("5", "5", "5/5", true),
    grade("4", "4", "4/5", false),
    grade("3", "3", "3/5", false),
    grade("2", "2", "2/5", false),
    grade("1", "1", "1/5", false),
    grade("0", "0", "0/5", false),
];

static SENSATION_SCALE: [Grade; 4] = [
    grade("n", "N", "normale", true),
    grade("hypo", "hypo", "hypoesthésie", false),
    grade("anes", "an", "anesthésie", false),
    grade("dys", "dys", "dysesthésie", false),
];

impl TestKind {
    /// L'échelle d'un test coté (vide pour un test positif / négatif), dans
    /// l'ordre où un clic la parcourt.
    pub fn scale(self) -> &'static [Grade] {
        match self {
            TestKind::Binary => &[],
            TestKind::Reflex => &REFLEX_SCALE,
            TestKind::Strength => &STRENGTH_SCALE,
            TestKind::Sensation => &SENSATION_SCALE,
        }
    }

    pub fn grade(self, code: &str) -> Option<&'static Grade> {
        self.scale().iter().find(|g| g.code == code)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClinicalTest {
    pub code: &'static str,
    pub name: &'static str,
    /// Autres noms reconnus à la saisie « / » (abréviations, anglais).
    pub aliases: &'static [&'static str],
    pub region: &'static str,
    /// Sous-titre dans la région (« Conflit sous-acromial », « Coiffe :
    /// supra-épineux ») ; vide : aucun.
    pub group: &'static str,
    /// Précision affichée sous le nom : muscle testé, territoire du
    /// dermatome, structure visée.
    pub detail: &'static str,
    pub kind: TestKind,
    /// Racine nerveuse (examen neurologique) : « L5 », « C6 ».
    pub root: Option<&'static str>,
    pub steps: &'static [&'static str],
    pub positive_if: &'static str,
    /// `None` : pas de valeur diagnostique connue de façon fiable.
    pub accuracy: Option<Accuracy>,
    /// Le test se fait d'un côté ou de l'autre (D / G).
    pub bilateral: bool,
}

impl ClinicalTest {
    /// Sensible : un résultat négatif aide à écarter (FR-004).
    pub fn is_sensitive(&self) -> bool {
        self.accuracy.is_some_and(|a| a.se >= 0.80)
    }

    /// Spécifique : un résultat positif aide à confirmer (FR-004).
    pub fn is_specific(&self) -> bool {
        self.accuracy.is_some_and(|a| a.sp >= 0.80)
    }

    pub fn is_graded(&self) -> bool {
        self.kind != TestKind::Binary
    }
}

/// Les verdicts d'une règle de groupe, quand elle est remplie ou ne peut
/// plus l'être.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RuleLabels {
    pub yes: &'static str,
    pub no: &'static str,
}

const LIKELY: RuleLabels = RuleLabels {
    yes: "probable",
    no: "peu probable",
};

const XRAY: RuleLabels = RuleLabels {
    yes: "radiographie indiquée",
    no: "fracture très peu probable",
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HypothesisKind {
    /// Probabilité après tests, à partir d'un a priori (0..1).
    Probability { prior: f64 },
    /// Au moins `k` éléments positifs parmi ceux de l'hypothèse.
    AtLeast {
        k: u8,
        labels: RuleLabels,
        /// Ce que dit la règle (« 3 positifs sur 6 → probable… »).
        note: &'static str,
        /// Tests dont chaque côté compte séparément (Gaenslen chez
        /// Laslett : D et G sont deux provocations).
        per_side: &'static [&'static str],
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hypothesis {
    pub code: &'static str,
    pub name: &'static str,
    pub region: &'static str,
    pub kind: HypothesisKind,
    /// Codes des tests, dans l'ordre conseillé.
    pub tests: &'static [&'static str],
    /// Mots de l'anamnèse qui font penser à cette hypothèse (repliés : sans
    /// accents, en minuscules).
    pub keywords: &'static [&'static str],
}

impl Hypothesis {
    /// Nombre d'éléments de la règle (un test compté par côté l'est deux fois).
    pub fn items(&self) -> usize {
        match self.kind {
            HypothesisKind::AtLeast { per_side, .. } => self.tests.len() + per_side.len(),
            HypothesisKind::Probability { .. } => self.tests.len(),
        }
    }
}

pub static REGIONS: [Region; 11] = [
    Region {
        code: "lombaire",
        label: "Lombaire",
    },
    Region {
        code: "sacro-iliaque",
        label: "Sacro-iliaque",
    },
    Region {
        code: "neuro-mi",
        label: "Neuro membre inf.",
    },
    Region {
        code: "cervical",
        label: "Cervical",
    },
    Region {
        code: "neuro-ms",
        label: "Neuro membre sup.",
    },
    Region {
        code: "epaule",
        label: "Épaule",
    },
    Region {
        code: "hanche",
        label: "Hanche",
    },
    Region {
        code: "genou",
        label: "Genou",
    },
    Region {
        code: "cheville",
        label: "Cheville / pied",
    },
    Region {
        code: "vertiges",
        label: "Vertiges",
    },
    Region {
        code: "centraux",
        label: "Signes centraux",
    },
];

const fn acc(se: f64, sp: f64, source: &'static str) -> Option<Accuracy> {
    Some(Accuracy { se, sp, source })
}

/// Un test positif / négatif.
#[allow(clippy::too_many_arguments)]
const fn t(
    code: &'static str,
    name: &'static str,
    aliases: &'static [&'static str],
    region: &'static str,
    group: &'static str,
    detail: &'static str,
    steps: &'static [&'static str],
    positive_if: &'static str,
    accuracy: Option<Accuracy>,
    bilateral: bool,
) -> ClinicalTest {
    ClinicalTest {
        code,
        name,
        aliases,
        region,
        group,
        detail,
        kind: TestKind::Binary,
        root: None,
        steps,
        positive_if,
        accuracy,
        bilateral,
    }
}

/// Un élément de l'examen neurologique d'une racine (réflexe, force,
/// sensibilité), coté de chaque côté.
const fn n(
    code: &'static str,
    name: &'static str,
    region: &'static str,
    root: &'static str,
    kind: TestKind,
    detail: &'static str,
    steps: &'static [&'static str],
) -> ClinicalTest {
    ClinicalTest {
        code,
        name,
        aliases: &[],
        region,
        group: "",
        detail,
        kind,
        root: Some(root),
        steps,
        positive_if: "anomalie par rapport au côté sain.",
        accuracy: None,
        bilateral: true,
    }
}

use TestKind::{Reflex, Sensation, Strength};

const COMPARE: &[&str] = &["Comparer les deux côtés."];
const MRC: &[&str] = &[
    "Contraction contre la résistance du praticien, position de test standard.",
    "Coter de 0 (aucune contraction) à 5 (force normale), comparer les deux côtés.",
];
const TOUCH: &[&str] = &[
    "Tact léger (coton) puis piqûre, dans le territoire du dermatome.",
    "Comparer au côté sain.",
];

pub static TESTS: &[ClinicalTest] = &[
    // ───────────── Lombaire ─────────────
    t(
        "slr",
        "Lasègue",
        &["SLR", "straight leg raise", "elevation jambe tendue"],
        "lombaire",
        "Neurodynamique",
        "nerf sciatique (L5–S1)",
        &[
            "Patient en décubitus, jambes tendues.",
            "Élever passivement la jambe tendue, genou verrouillé.",
            "Noter l'angle d'apparition des symptômes.",
            "Sensibiliser par la flexion dorsale de cheville (Bragard).",
        ],
        "la douleur radiculaire habituelle (sous le genou) apparaît entre 30° et 70°.",
        acc(0.91, 0.26, "Devillé et al., 2000"),
        true,
    ),
    t(
        "cslr",
        "Lasègue croisé",
        &["SLR croise", "crossed SLR"],
        "lombaire",
        "Neurodynamique",
        "hernie discale",
        &[
            "Patient en décubitus, jambes tendues.",
            "Élever la jambe saine, genou verrouillé.",
        ],
        "la douleur apparaît dans la jambe atteinte.",
        acc(0.29, 0.88, "Devillé et al., 2000"),
        true,
    ),
    t(
        "slump",
        "Slump",
        &["affaissement", "slump test"],
        "lombaire",
        "Neurodynamique",
        "neuro-méninges",
        &[
            "Patient assis au bord de la table, mains dans le dos.",
            "Il s'affaisse : flexion thoraco-lombaire, bassin neutre.",
            "Flexion cervicale, menton vers le sternum.",
            "Extension active du genou du côté testé.",
            "Ajouter la flexion dorsale de cheville.",
            "Relâcher la flexion cervicale et noter l'effet.",
        ],
        "les symptômes habituels sont reproduits et diminuent quand on relâche la flexion cervicale.",
        acc(0.84, 0.83, "Majlesi et al., 2008"),
        true,
    ),
    t(
        "leri",
        "Léri (Lasègue inversé)",
        &["lasegue inverse", "prone knee bend", "PKB", "crural"],
        "lombaire",
        "Neurodynamique",
        "nerf fémoral (L2–L4)",
        &[
            "Patient en procubitus.",
            "Fléchir passivement le genou, hanche en extension.",
        ],
        "une douleur de la face antérieure de la cuisse est reproduite.",
        None,
        true,
    ),
    t(
        "kemp",
        "Kemp",
        &["extension rotation", "quadrant lombaire"],
        "lombaire",
        "Articulaire postérieur",
        "zygapophyses",
        &[
            "Patient debout.",
            "Extension, inclinaison et rotation du tronc du côté testé.",
        ],
        "la douleur lombaire locale est reproduite (pas d'irradiation).",
        None,
        true,
    ),
    // ───────────── Sacro-iliaque (Laslett) ─────────────
    t(
        "thigh-thrust",
        "Thigh thrust",
        &["cisaillement posterieur", "P4", "poussee femorale"],
        "sacro-iliaque",
        "Provocation (Laslett)",
        "",
        &[
            "Patient en décubitus, hanche du côté testé fléchie à 90°.",
            "Une main sous le sacrum.",
            "Pousser dans l'axe du fémur, vers la table.",
        ],
        "la douleur fessière habituelle est reproduite.",
        acc(0.88, 0.69, "Laslett et al., 2005"),
        true,
    ),
    t(
        "si-distraction",
        "Distraction",
        &["ecartement", "gapping"],
        "sacro-iliaque",
        "Provocation (Laslett)",
        "",
        &[
            "Patient en décubitus.",
            "Appui croisé sur les épines iliaques antéro-supérieures.",
            "Pousser vers l'arrière et le dehors.",
        ],
        "la douleur sacro-iliaque habituelle est reproduite.",
        acc(0.60, 0.81, "Laslett et al., 2005"),
        false,
    ),
    t(
        "gaenslen",
        "Gaenslen",
        &["gaenslen"],
        "sacro-iliaque",
        "Provocation (Laslett)",
        "D et G comptent séparément",
        &[
            "Patient en décubitus au bord de la table.",
            "Hanche opposée en flexion maximale, tenue par le patient.",
            "La jambe testée pend hors de la table : pousser en extension.",
        ],
        "la douleur sacro-iliaque habituelle est reproduite.",
        acc(0.53, 0.71, "Laslett et al., 2005"),
        true,
    ),
    t(
        "si-compression",
        "Compression",
        &["rapprochement"],
        "sacro-iliaque",
        "Provocation (Laslett)",
        "",
        &[
            "Patient en latérocubitus, côté douloureux en haut.",
            "Appui vertical sur la crête iliaque, vers la table.",
        ],
        "la douleur sacro-iliaque habituelle est reproduite.",
        acc(0.69, 0.69, "Laslett et al., 2005"),
        false,
    ),
    t(
        "sacral-thrust",
        "Sacral thrust",
        &["poussee sacree"],
        "sacro-iliaque",
        "Provocation (Laslett)",
        "",
        &[
            "Patient en procubitus.",
            "Appui vertical sur le centre du sacrum.",
        ],
        "la douleur sacro-iliaque habituelle est reproduite.",
        acc(0.63, 0.75, "Laslett et al., 2005"),
        false,
    ),
    // ───────────── Neuro membre inférieur ─────────────
    n(
        "l2-force",
        "Force L2",
        "neuro-mi",
        "L2",
        Strength,
        "flexion de hanche (ilio-psoas)",
        MRC,
    ),
    n(
        "l2-sens",
        "Sensibilité L2",
        "neuro-mi",
        "L2",
        Sensation,
        "face antérieure haute de la cuisse",
        TOUCH,
    ),
    n(
        "l3-force",
        "Force L3",
        "neuro-mi",
        "L3",
        Strength,
        "extension du genou (quadriceps)",
        MRC,
    ),
    n(
        "l3-sens",
        "Sensibilité L3",
        "neuro-mi",
        "L3",
        Sensation,
        "face antéro-médiale du genou",
        TOUCH,
    ),
    n(
        "l4-rot",
        "Rotulien (L3–L4)",
        "neuro-mi",
        "L4",
        Reflex,
        "réflexe rotulien",
        &[
            "Percuter le tendon rotulien, genou fléchi et détendu.",
            "Comparer les deux côtés.",
        ],
    ),
    n(
        "l4-force",
        "Force L4",
        "neuro-mi",
        "L4",
        Strength,
        "flexion dorsale de cheville (tibial antérieur)",
        MRC,
    ),
    n(
        "l4-sens",
        "Sensibilité L4",
        "neuro-mi",
        "L4",
        Sensation,
        "face médiale de jambe, malléole médiale",
        TOUCH,
    ),
    n(
        "l5-force",
        "Force L5",
        "neuro-mi",
        "L5",
        Strength,
        "extension de l'hallux, marche sur les talons",
        MRC,
    ),
    n(
        "l5-sens",
        "Sensibilité L5",
        "neuro-mi",
        "L5",
        Sensation,
        "dos du pied, 1er espace",
        TOUCH,
    ),
    n(
        "s1-ach",
        "Achilléen (S1)",
        "neuro-mi",
        "S1",
        Reflex,
        "réflexe achilléen",
        &[
            "Percuter le tendon d'Achille, pied en légère flexion dorsale.",
            "Comparer les deux côtés.",
        ],
    ),
    n(
        "s1-force",
        "Force S1",
        "neuro-mi",
        "S1",
        Strength,
        "flexion plantaire, marche sur les pointes",
        MRC,
    ),
    n(
        "s1-sens",
        "Sensibilité S1",
        "neuro-mi",
        "S1",
        Sensation,
        "bord latéral du pied, talon",
        TOUCH,
    ),
    // ───────────── Cervical ─────────────
    t(
        "spurling",
        "Spurling",
        &["compression foraminale"],
        "cervical",
        "Radiculopathie (Wainner)",
        "",
        &[
            "Patient assis.",
            "Inclinaison latérale de la tête du côté atteint.",
            "Compression axiale douce sur le sommet du crâne.",
        ],
        "la douleur ou les paresthésies du bras sont reproduites.",
        acc(0.50, 0.86, "Wainner et al., 2003"),
        true,
    ),
    t(
        "c-distraction",
        "Distraction cervicale",
        &["traction cervicale"],
        "cervical",
        "Radiculopathie (Wainner)",
        "",
        &[
            "Patient en décubitus.",
            "Saisir l'occiput et le menton.",
            "Exercer une traction progressive dans l'axe.",
        ],
        "les symptômes du bras diminuent ou disparaissent.",
        acc(0.44, 0.90, "Wainner et al., 2003"),
        false,
    ),
    t(
        "ultt-a",
        "ULTT 1 (médian)",
        &["ULTT", "ULTT1", "ULNT1", "ULTT A", "median"],
        "cervical",
        "Radiculopathie (Wainner)",
        "nerf médian, C5–C7",
        &[
            "Patient en décubitus, abaissement de l'épaule.",
            "Abduction 110°, supination, extension du poignet et des doigts.",
            "Rotation latérale de l'épaule, puis extension du coude.",
            "Ajouter l'inclinaison cervicale controlatérale.",
        ],
        "les symptômes sont reproduits, et modifiés par l'inclinaison cervicale.",
        acc(0.97, 0.22, "Wainner et al., 2003"),
        true,
    ),
    t(
        "c-rotation",
        "Rotation < 60° côté atteint",
        &["rotation cervicale"],
        "cervical",
        "Radiculopathie (Wainner)",
        "",
        &[
            "Patient assis, rotation active de la tête du côté atteint.",
            "Mesurer l'amplitude.",
        ],
        "la rotation est inférieure à 60°.",
        acc(0.89, 0.49, "Wainner et al., 2003"),
        true,
    ),
    t(
        "bakody",
        "Abduction de l'épaule (Bakody)",
        &["shoulder abduction relief", "bakody"],
        "cervical",
        "Radiculopathie (Wainner)",
        "",
        &[
            "Patient assis.",
            "Il pose la main du côté atteint sur sa tête.",
        ],
        "les symptômes du bras diminuent.",
        None,
        true,
    ),
    t(
        "ultt-2a",
        "ULTT 2a (médian)",
        &["ULTT2a", "ULNT2a"],
        "cervical",
        "Neurodynamique du membre supérieur",
        "nerf médian, abaissement de la scapula",
        &[
            "Patient en décubitus, épaule au bord de la table.",
            "Abaissement de la scapula, abduction 10°, extension du coude.",
            "Rotation latérale, supination, extension du poignet et des doigts.",
        ],
        "les symptômes sont reproduits, et modifiés par l'inclinaison cervicale.",
        None,
        true,
    ),
    t(
        "ultt-2b",
        "ULTT 2b (radial)",
        &["ULTT2b", "ULNT2b", "radial"],
        "cervical",
        "Neurodynamique du membre supérieur",
        "nerf radial",
        &[
            "Patient en décubitus, abaissement de la scapula.",
            "Extension du coude, rotation médiale de l'épaule, pronation.",
            "Flexion du poignet et des doigts, inclinaison ulnaire.",
        ],
        "les symptômes sont reproduits, et modifiés par l'inclinaison cervicale.",
        None,
        true,
    ),
    t(
        "ultt-3",
        "ULTT 3 (ulnaire)",
        &["ULTT3", "ULNT3", "ulnaire", "cubital"],
        "cervical",
        "Neurodynamique du membre supérieur",
        "nerf ulnaire, C8–T1",
        &[
            "Patient en décubitus, abaissement de la scapula.",
            "Extension du poignet, pronation, flexion du coude.",
            "Rotation latérale et abduction de l'épaule (main vers l'oreille).",
        ],
        "les symptômes sont reproduits, et modifiés par l'inclinaison cervicale.",
        None,
        true,
    ),
    t(
        "flexion-rotation",
        "Flexion-rotation",
        &["FRT", "C1-C2"],
        "cervical",
        "Haute cervicale",
        "C1–C2, céphalée cervicogénique",
        &[
            "Patient en décubitus, flexion cervicale maximale.",
            "Rotation passive de chaque côté.",
        ],
        "la rotation est réduite (< 32° ou 10° de moins que l'autre côté).",
        None,
        true,
    ),
    // ───────────── Neuro membre supérieur ─────────────
    n(
        "c5-bic",
        "Bicipital (C5)",
        "neuro-ms",
        "C5",
        Reflex,
        "réflexe bicipital",
        &[
            "Pouce sur le tendon du biceps, coude fléchi à 90°.",
            "Percuter son pouce, comparer.",
        ],
    ),
    n(
        "c5-force",
        "Force C5",
        "neuro-ms",
        "C5",
        Strength,
        "abduction de l'épaule (deltoïde)",
        MRC,
    ),
    n(
        "c5-sens",
        "Sensibilité C5",
        "neuro-ms",
        "C5",
        Sensation,
        "moignon de l'épaule, face latérale du bras",
        TOUCH,
    ),
    n(
        "c6-sty",
        "Stylo-radial (C6)",
        "neuro-ms",
        "C6",
        Reflex,
        "réflexe brachio-radial",
        &[
            "Percuter l'extrémité distale du radius, avant-bras en demi-pronation.",
            "Comparer.",
        ],
    ),
    n(
        "c6-force",
        "Force C6",
        "neuro-ms",
        "C6",
        Strength,
        "flexion du coude, extension du poignet",
        MRC,
    ),
    n(
        "c6-sens",
        "Sensibilité C6",
        "neuro-ms",
        "C6",
        Sensation,
        "pouce, bord latéral de l'avant-bras",
        TOUCH,
    ),
    n(
        "c7-tri",
        "Tricipital (C7)",
        "neuro-ms",
        "C7",
        Reflex,
        "réflexe tricipital",
        &[
            "Bras soutenu, coude fléchi à 90°, percuter le tendon du triceps.",
            "Comparer.",
        ],
    ),
    n(
        "c7-force",
        "Force C7",
        "neuro-ms",
        "C7",
        Strength,
        "extension du coude, flexion du poignet",
        MRC,
    ),
    n(
        "c7-sens",
        "Sensibilité C7",
        "neuro-ms",
        "C7",
        Sensation,
        "médius",
        TOUCH,
    ),
    n(
        "c8-force",
        "Force C8",
        "neuro-ms",
        "C8",
        Strength,
        "flexion des doigts (fléchisseurs profonds)",
        MRC,
    ),
    n(
        "c8-sens",
        "Sensibilité C8",
        "neuro-ms",
        "C8",
        Sensation,
        "auriculaire, bord médial de la main",
        TOUCH,
    ),
    n(
        "t1-force",
        "Force T1",
        "neuro-ms",
        "T1",
        Strength,
        "abduction des doigts (interosseux)",
        MRC,
    ),
    n(
        "t1-sens",
        "Sensibilité T1",
        "neuro-ms",
        "T1",
        Sensation,
        "face médiale du coude et de l'avant-bras",
        TOUCH,
    ),
    // ───────────── Signes centraux ─────────────
    t(
        "babinski",
        "Babinski",
        &["cutane plantaire"],
        "centraux",
        "",
        "voie pyramidale",
        &["Frotter le bord latéral de la plante, du talon vers les orteils."],
        "extension lente de l'hallux (signe de Babinski).",
        None,
        true,
    ),
    t(
        "clonus",
        "Clonus de cheville",
        &["clonus"],
        "centraux",
        "",
        "voie pyramidale",
        &["Genou fléchi, flexion dorsale brusque et maintenue de la cheville."],
        "plus de 3 battements rythmiques.",
        None,
        true,
    ),
    t(
        "hoffmann",
        "Hoffmann",
        &["hoffman"],
        "centraux",
        "",
        "voie pyramidale (cervicale)",
        &["Main détendue, chiquenaude sur l'ongle du majeur."],
        "flexion du pouce et de l'index.",
        None,
        true,
    ),
    t(
        "rot-vifs",
        "ROT vifs diffus",
        &["hyperreflexie"],
        "centraux",
        "",
        "à comparer à l'examen par racine",
        COMPARE,
        "réflexes vifs, diffusés, polycinétiques aux quatre membres.",
        None,
        false,
    ),
    // ───────────── Épaule ─────────────
    t(
        "neer",
        "Neer",
        &[],
        "epaule",
        "Conflit sous-acromial",
        "",
        &[
            "Stabiliser la scapula.",
            "Élévation passive du bras en rotation médiale.",
        ],
        "la douleur de l'épaule est reproduite en fin d'élévation.",
        acc(0.72, 0.60, "Hegedus et al., 2012"),
        true,
    ),
    t(
        "hawkins",
        "Hawkins-Kennedy",
        &["hawkins", "kennedy"],
        "epaule",
        "Conflit sous-acromial",
        "",
        &[
            "Épaule et coude fléchis à 90°.",
            "Rotation médiale passive de l'épaule.",
        ],
        "la douleur antéro-latérale de l'épaule est reproduite.",
        acc(0.79, 0.59, "Hegedus et al., 2012"),
        true,
    ),
    t(
        "yocum",
        "Yocum",
        &["yokum"],
        "epaule",
        "Conflit sous-acromial",
        "",
        &[
            "Main du côté testé posée sur l'épaule opposée.",
            "Le patient élève le coude sans lever l'épaule.",
        ],
        "la douleur antéro-latérale est reproduite.",
        None,
        true,
    ),
    t(
        "painful-arc",
        "Arc douloureux",
        &["painful arc", "arc"],
        "epaule",
        "Conflit sous-acromial",
        "",
        &["Abduction active complète du bras."],
        "la douleur apparaît entre 60° et 120° puis diminue.",
        acc(0.53, 0.76, "Hegedus et al., 2012"),
        true,
    ),
    t(
        "jobe",
        "Jobe (empty can)",
        &["empty can", "supra-epineux"],
        "epaule",
        "Coiffe : supra-épineux",
        "",
        &[
            "Bras à 90° d'abduction dans le plan de la scapula, pouces vers le bas.",
            "Résistance vers le bas.",
        ],
        "douleur ou faiblesse par rapport au côté sain.",
        None,
        true,
    ),
    t(
        "full-can",
        "Full can",
        &["full can"],
        "epaule",
        "Coiffe : supra-épineux",
        "moins douloureux que Jobe",
        &[
            "Même position que Jobe, pouces vers le haut.",
            "Résistance vers le bas.",
        ],
        "faiblesse par rapport au côté sain.",
        None,
        true,
    ),
    t(
        "drop-arm",
        "Drop arm",
        &["chute du bras"],
        "epaule",
        "Coiffe : supra-épineux",
        "rupture transfixiante",
        &[
            "Amener passivement le bras à 90° d'abduction.",
            "Le patient le redescend lentement.",
        ],
        "le bras chute ou le patient ne contrôle pas la descente.",
        acc(0.73, 0.77, "Miller et al., 2008"),
        true,
    ),
    t(
        "infraspinatus",
        "Rotation latérale résistée (RE1)",
        &["infra-epineux", "rotation laterale resistee", "RE1"],
        "epaule",
        "Coiffe : infra-épineux, petit rond",
        "coude au corps",
        &[
            "Coude au corps fléchi à 90°.",
            "Rotation latérale contre résistance.",
        ],
        "le patient cède ou la rotation est faible.",
        acc(0.42, 0.90, "Park et al., 2005"),
        true,
    ),
    t(
        "patte",
        "Patte",
        &["patte"],
        "epaule",
        "Coiffe : infra-épineux, petit rond",
        "bras à 90° d'abduction",
        &[
            "Bras à 90° d'abduction, coude fléchi à 90°.",
            "Rotation latérale contre résistance.",
        ],
        "faiblesse ou douleur en rotation latérale.",
        None,
        true,
    ),
    t(
        "er-lag",
        "Lag sign en rotation latérale",
        &["ERLS", "lag sign"],
        "epaule",
        "Coiffe : infra-épineux, petit rond",
        "",
        &[
            "Coude fléchi à 90°, amener passivement l'épaule en rotation latérale maximale.",
            "Le patient doit tenir la position.",
        ],
        "le bras revient en rotation médiale (retard de plus de 5°).",
        None,
        true,
    ),
    t(
        "hornblower",
        "Hornblower (Patte)",
        &["clairon", "hornblower"],
        "epaule",
        "Coiffe : infra-épineux, petit rond",
        "petit rond",
        &["Le patient porte la main à la bouche."],
        "il doit lever le coude plus haut que la main (rotation latérale impossible).",
        None,
        true,
    ),
    t(
        "lift-off",
        "Lift-off (Gerber)",
        &["gerber", "lift off"],
        "epaule",
        "Coiffe : subscapulaire",
        "",
        &[
            "Dos de la main dans le dos, au niveau lombaire.",
            "Décoller la main du dos.",
        ],
        "impossible de décoller la main.",
        None,
        true,
    ),
    t(
        "belly-press",
        "Belly press",
        &["napoleon", "belly press"],
        "epaule",
        "Coiffe : subscapulaire",
        "",
        &[
            "Main à plat sur le ventre, poignet droit.",
            "Appuyer sur le ventre en avançant le coude.",
        ],
        "le poignet fléchit ou le coude recule.",
        None,
        true,
    ),
    t(
        "bear-hug",
        "Bear hug",
        &["bear hug"],
        "epaule",
        "Coiffe : subscapulaire",
        "",
        &[
            "Main sur l'épaule opposée, coude en avant.",
            "Résister à la tentative de décoller la main.",
        ],
        "la main se décolle.",
        None,
        true,
    ),
    t(
        "speed",
        "Palm-up (Speed)",
        &["palm up", "speed"],
        "epaule",
        "Long biceps",
        "",
        &[
            "Bras tendu en avant à 90°, paume vers le haut.",
            "Résistance vers le bas.",
        ],
        "douleur dans la gouttière bicipitale.",
        None,
        true,
    ),
    t(
        "yergason",
        "Yergason",
        &["yergason"],
        "epaule",
        "Long biceps",
        "",
        &[
            "Coude fléchi à 90°, avant-bras en pronation.",
            "Supination contre résistance.",
        ],
        "douleur dans la gouttière bicipitale.",
        None,
        true,
    ),
    t(
        "obrien",
        "O'Brien",
        &["obrien", "active compression", "SLAP"],
        "epaule",
        "Acromio-claviculaire, labrum",
        "",
        &[
            "Bras à 90° de flexion, 10° d'adduction, pouce vers le bas.",
            "Résistance vers le bas, puis paume vers le haut.",
        ],
        "douleur pouce vers le bas, soulagée paume vers le haut (profonde : labrum ; en surface : AC).",
        None,
        true,
    ),
    t(
        "cross-arm",
        "Adduction horizontale (cross-arm)",
        &["cross body", "cross arm"],
        "epaule",
        "Acromio-claviculaire, labrum",
        "",
        &[
            "Bras à 90° de flexion.",
            "Adduction horizontale passive maximale.",
        ],
        "douleur de l'articulation acromio-claviculaire.",
        None,
        true,
    ),
    t(
        "apprehension",
        "Appréhension",
        &["apprehension"],
        "epaule",
        "Instabilité",
        "antérieure",
        &[
            "Décubitus, bras à 90° d'abduction et de flexion du coude.",
            "Rotation latérale progressive.",
        ],
        "appréhension du patient (sensation de luxation), pas seulement de la douleur.",
        None,
        true,
    ),
    t(
        "relocation",
        "Relocation",
        &["relocation", "jobe relocation"],
        "epaule",
        "Instabilité",
        "après appréhension positive",
        &["Même position, pousser la tête humérale vers l'arrière."],
        "l'appréhension disparaît.",
        None,
        true,
    ),
    t(
        "sulcus",
        "Sulcus",
        &["sulcus"],
        "epaule",
        "Instabilité",
        "inférieure, hyperlaxité",
        &["Bras le long du corps.", "Traction vers le bas."],
        "un sillon apparaît sous l'acromion (plus de 1 cm).",
        None,
        true,
    ),
    // ───────────── Hanche ─────────────
    t(
        "fadir",
        "FADIR",
        &["flexion adduction rotation interne", "impingement"],
        "hanche",
        "Intra-articulaire",
        "conflit fémoro-acétabulaire",
        &[
            "Hanche fléchie à 90°.",
            "Adduction puis rotation médiale passives.",
        ],
        "la douleur inguinale habituelle est reproduite.",
        None,
        true,
    ),
    t(
        "faber",
        "FABER (Patrick)",
        &["patrick", "flexion abduction rotation externe"],
        "hanche",
        "Intra-articulaire",
        "aine : hanche ; fesse : sacro-iliaque",
        &[
            "Pied posé sur le genou opposé.",
            "Laisser descendre le genou vers la table.",
        ],
        "la douleur est reproduite (aine : hanche ; fesse : sacro-iliaque).",
        None,
        true,
    ),
    t(
        "log-roll",
        "Log roll",
        &["log roll"],
        "hanche",
        "Intra-articulaire",
        "",
        &[
            "Décubitus, jambe tendue.",
            "Rouler passivement la jambe en rotation médiale et latérale.",
        ],
        "douleur inguinale ou clic.",
        None,
        true,
    ),
    t(
        "stinchfield",
        "Stinchfield",
        &["elevation jambe tendue resistee"],
        "hanche",
        "Intra-articulaire",
        "",
        &[
            "Décubitus, élévation active de la jambe tendue à 30°.",
            "Résistance vers le bas.",
        ],
        "douleur inguinale.",
        None,
        true,
    ),
    t(
        "scour",
        "Scour",
        &["compression rotation"],
        "hanche",
        "Arthrose (Sutlive)",
        "",
        &[
            "Hanche fléchie, appui axial sur le genou.",
            "Balayer l'arc de flexion-adduction.",
        ],
        "la douleur inguinale est reproduite.",
        acc(0.62, 0.75, "Sutlive et al., 2008"),
        true,
    ),
    t(
        "hip-ir",
        "Rotation médiale ≤ 25°",
        &["rotation interne hanche", "RI hanche"],
        "hanche",
        "Arthrose (Sutlive)",
        "",
        &[
            "Décubitus ventral, genou fléchi à 90°.",
            "Mesurer la rotation médiale passive.",
        ],
        "la rotation médiale est de 25° ou moins.",
        None,
        true,
    ),
    t(
        "squat",
        "Squat douloureux",
        &["accroupissement"],
        "hanche",
        "Arthrose (Sutlive)",
        "",
        &["Le patient s'accroupit autant qu'il peut."],
        "la douleur de hanche est reproduite.",
        None,
        true,
    ),
    t(
        "hip-flexion",
        "Flexion active : douleur latérale",
        &["flexion hanche"],
        "hanche",
        "Arthrose (Sutlive)",
        "",
        &["Décubitus, flexion active de la hanche."],
        "une douleur latérale de hanche apparaît.",
        None,
        true,
    ),
    t(
        "hip-extension",
        "Extension active douloureuse",
        &["extension hanche"],
        "hanche",
        "Arthrose (Sutlive)",
        "",
        &["Décubitus ventral, extension active de la hanche."],
        "la douleur de hanche est reproduite.",
        None,
        true,
    ),
    t(
        "thomas",
        "Thomas",
        &["thomas"],
        "hanche",
        "Muscles",
        "flexum de hanche (psoas, droit fémoral)",
        &["Décubitus au bord de la table, genou opposé tenu contre la poitrine."],
        "la cuisse testée se soulève de la table (psoas) ou le genou s'étend (droit fémoral).",
        None,
        true,
    ),
    t(
        "trendelenburg",
        "Trendelenburg",
        &["trendelenburg"],
        "hanche",
        "Muscles",
        "moyen fessier",
        &["Appui unipodal 30 secondes."],
        "le bassin s'abaisse du côté non porteur.",
        None,
        true,
    ),
    // ───────────── Genou ─────────────
    t(
        "lachman",
        "Lachman",
        &["lachmann"],
        "genou",
        "Ligament croisé antérieur",
        "",
        &[
            "Genou fléchi à 20–30°, patient détendu.",
            "Stabiliser le fémur, tirer le tibia vers l'avant.",
        ],
        "la translation est augmentée ou l'arrêt est mou.",
        acc(0.85, 0.94, "Benjaminse et al., 2006"),
        true,
    ),
    t(
        "knee-drawer",
        "Tiroir antérieur",
        &["tiroir", "anterior drawer"],
        "genou",
        "Ligament croisé antérieur",
        "",
        &[
            "Genou fléchi à 90°, pied stabilisé.",
            "Tirer le tibia vers l'avant.",
        ],
        "la translation antérieure est augmentée par rapport à l'autre genou.",
        acc(0.92, 0.91, "Benjaminse et al., 2006"),
        true,
    ),
    t(
        "pivot-shift",
        "Pivot shift",
        &["ressaut", "macintosh"],
        "genou",
        "Ligament croisé antérieur",
        "",
        &[
            "Genou en extension, rotation médiale du tibia, valgus.",
            "Fléchir progressivement le genou.",
        ],
        "un ressaut de réduction apparaît vers 30° de flexion.",
        acc(0.24, 0.98, "Benjaminse et al., 2006"),
        true,
    ),
    t(
        "posterior-drawer",
        "Tiroir postérieur",
        &["posterior drawer"],
        "genou",
        "Ligament croisé postérieur",
        "",
        &[
            "Genou fléchi à 90°, pied stabilisé.",
            "Pousser le tibia vers l'arrière.",
        ],
        "la translation postérieure est augmentée.",
        None,
        true,
    ),
    t(
        "sag",
        "Avalement de la TTA (sag)",
        &["sag", "godfrey"],
        "genou",
        "Ligament croisé postérieur",
        "",
        &[
            "Hanches et genoux fléchis à 90°, mollets soutenus.",
            "Regarder le profil des tubérosités tibiales.",
        ],
        "la tubérosité tibiale s'affaisse par rapport à l'autre genou.",
        None,
        true,
    ),
    t(
        "valgus-30",
        "Valgus forcé à 30°",
        &["valgus", "LCM", "LLI"],
        "genou",
        "Ligaments collatéraux",
        "ligament collatéral médial",
        &[
            "Genou fléchi à 30°.",
            "Contrainte en valgus ; refaire en extension complète.",
        ],
        "bâillement ou douleur médiale (en extension : atteinte plus grave).",
        None,
        true,
    ),
    t(
        "varus-30",
        "Varus forcé à 30°",
        &["varus", "LCL", "LLE"],
        "genou",
        "Ligaments collatéraux",
        "ligament collatéral latéral",
        &[
            "Genou fléchi à 30°.",
            "Contrainte en varus ; refaire en extension complète.",
        ],
        "bâillement ou douleur latérale.",
        None,
        true,
    ),
    t(
        "mcmurray",
        "McMurray",
        &["mac murray"],
        "genou",
        "Ménisques",
        "",
        &[
            "Flexion maximale du genou.",
            "Rotation du tibia puis extension progressive.",
        ],
        "un claquement douloureux est perçu sur l'interligne.",
        acc(0.61, 0.84, "Smith et al., 2015"),
        true,
    ),
    t(
        "joint-line",
        "Douleur à l'interligne",
        &["interligne", "joint line"],
        "genou",
        "Ménisques",
        "",
        &["Palper l'interligne fémoro-tibial médial et latéral, genou fléchi."],
        "la palpation reproduit la douleur habituelle.",
        acc(0.63, 0.77, "Hegedus et al., 2007"),
        true,
    ),
    t(
        "thessaly",
        "Thessaly 20°",
        &["thessaly"],
        "genou",
        "Ménisques",
        "",
        &[
            "Appui unipodal, genou fléchi à 20°, mains tenues.",
            "Rotations du tronc et du genou, trois fois de chaque côté.",
        ],
        "une douleur de l'interligne ou une sensation de blocage apparaît.",
        None,
        true,
    ),
    t(
        "apley",
        "Apley (grinding)",
        &["apley"],
        "genou",
        "Ménisques",
        "",
        &[
            "Procubitus, genou fléchi à 90°.",
            "Compression axiale et rotations du pied.",
        ],
        "douleur de l'interligne en compression (soulagée en traction).",
        None,
        true,
    ),
    t(
        "clarke",
        "Clarke (rabot)",
        &["rabot", "clarke"],
        "genou",
        "Fémoro-patellaire",
        "",
        &[
            "Genou tendu, bloquer la rotule vers le bas.",
            "Le patient contracte le quadriceps.",
        ],
        "douleur rétro-patellaire.",
        None,
        true,
    ),
    t(
        "patellar-apprehension",
        "Appréhension rotulienne (Smillie)",
        &["smillie", "fairbank"],
        "genou",
        "Fémoro-patellaire",
        "instabilité de la rotule",
        &["Genou fléchi à 30°.", "Pousser la rotule vers le dehors."],
        "appréhension, contraction de défense du quadriceps.",
        None,
        true,
    ),
    t(
        "ottawa-knee-age",
        "Ottawa : âge ≥ 55 ans",
        &["ottawa genou"],
        "genou",
        "Règle d'Ottawa (genou)",
        "",
        &["Après un traumatisme du genou."],
        "le patient a 55 ans ou plus.",
        None,
        false,
    ),
    t(
        "ottawa-knee-patella",
        "Ottawa : rotule douloureuse isolée",
        &[],
        "genou",
        "Règle d'Ottawa (genou)",
        "",
        &["Palper la rotule."],
        "douleur à la palpation de la rotule seule.",
        None,
        true,
    ),
    t(
        "ottawa-knee-fibula",
        "Ottawa : tête de la fibula",
        &[],
        "genou",
        "Règle d'Ottawa (genou)",
        "",
        &["Palper la tête de la fibula."],
        "douleur à la palpation.",
        None,
        true,
    ),
    t(
        "ottawa-knee-flexion",
        "Ottawa : flexion < 90°",
        &[],
        "genou",
        "Règle d'Ottawa (genou)",
        "",
        &["Flexion active du genou."],
        "flexion impossible jusqu'à 90°.",
        None,
        true,
    ),
    t(
        "ottawa-knee-weight",
        "Ottawa : appui impossible (genou)",
        &[],
        "genou",
        "Règle d'Ottawa (genou)",
        "",
        &["4 pas en appui, juste après le traumatisme et au cabinet."],
        "il ne peut pas faire 4 pas.",
        None,
        false,
    ),
    // ───────────── Cheville / pied ─────────────
    t(
        "ankle-drawer",
        "Tiroir antérieur de cheville",
        &["tiroir cheville", "LTFA"],
        "cheville",
        "Entorse latérale",
        "ligament talo-fibulaire antérieur",
        &[
            "À faire 4 à 5 jours après l'entorse.",
            "Légère flexion plantaire, stabiliser le tibia.",
            "Tirer le calcanéus vers l'avant.",
        ],
        "la translation est augmentée, avec un signe du creux.",
        acc(0.74, 0.38, "Croy et al., 2013"),
        true,
    ),
    t(
        "talar-tilt",
        "Varus forcé (tilt talien)",
        &["talar tilt", "LCF"],
        "cheville",
        "Entorse latérale",
        "ligament calcanéo-fibulaire",
        &["Cheville à angle droit.", "Varus forcé du calcanéus."],
        "bâillement latéral par rapport au côté sain.",
        None,
        true,
    ),
    t(
        "squeeze",
        "Squeeze test",
        &["squeeze", "compression jambe"],
        "cheville",
        "Syndesmose",
        "",
        &["Comprimer le tibia et la fibula à mi-jambe."],
        "douleur à la cheville (syndesmose).",
        None,
        true,
    ),
    t(
        "kleiger",
        "Rotation latérale (Kleiger)",
        &["kleiger", "external rotation"],
        "cheville",
        "Syndesmose",
        "",
        &[
            "Genou fléchi à 90°, cheville neutre.",
            "Rotation latérale du pied.",
        ],
        "douleur antéro-latérale de la cheville.",
        None,
        true,
    ),
    t(
        "thompson",
        "Thompson",
        &["thompson", "simmonds", "achille"],
        "cheville",
        "Tendon d'Achille",
        "rupture",
        &["Procubitus, pieds hors de la table.", "Presser le mollet."],
        "pas de flexion plantaire (rupture).",
        None,
        true,
    ),
    t(
        "ottawa-lat",
        "Ottawa : malléole latérale",
        &["ottawa malleole"],
        "cheville",
        "Règle d'Ottawa (cheville / pied)",
        "",
        &["Palper les 6 cm distaux du bord postérieur et la pointe de la malléole latérale."],
        "douleur à la palpation.",
        None,
        true,
    ),
    t(
        "ottawa-med",
        "Ottawa : malléole médiale",
        &[],
        "cheville",
        "Règle d'Ottawa (cheville / pied)",
        "",
        &["Palper les 6 cm distaux du bord postérieur et la pointe de la malléole médiale."],
        "douleur à la palpation.",
        None,
        true,
    ),
    t(
        "ottawa-5mt",
        "Ottawa : base du 5e métatarsien",
        &["5e metatarsien"],
        "cheville",
        "Règle d'Ottawa (cheville / pied)",
        "",
        &["Palper la base du 5e métatarsien."],
        "douleur à la palpation.",
        None,
        true,
    ),
    t(
        "ottawa-navicular",
        "Ottawa : naviculaire",
        &["naviculaire", "scaphoide"],
        "cheville",
        "Règle d'Ottawa (cheville / pied)",
        "",
        &["Palper le naviculaire."],
        "douleur à la palpation.",
        None,
        true,
    ),
    t(
        "ottawa-weight",
        "Ottawa : appui impossible",
        &["ottawa appui", "4 pas"],
        "cheville",
        "Règle d'Ottawa (cheville / pied)",
        "",
        &["4 pas en appui, juste après le traumatisme et au cabinet."],
        "il ne peut pas faire 4 pas.",
        None,
        false,
    ),
    // ───────────── Vertiges ─────────────
    t(
        "dix-hallpike",
        "Dix-Hallpike",
        &["hallpike"],
        "vertiges",
        "VPPB",
        "canal postérieur",
        &[
            "Patient assis, tête tournée de 45° du côté testé.",
            "Le basculer rapidement en décubitus, tête en légère extension.",
            "Observer les yeux pendant 30 secondes.",
        ],
        "vertige avec nystagmus torsionnel vers le haut, après une courte latence.",
        acc(0.79, 0.75, "Halker et al., 2008"),
        true,
    ),
    t(
        "supine-roll",
        "Test de roulis",
        &["supine roll", "pagnini", "mcclure"],
        "vertiges",
        "VPPB",
        "canal latéral",
        &[
            "Patient en décubitus, tête fléchie de 30°.",
            "Tourner la tête de 90° du côté testé.",
        ],
        "nystagmus horizontal (géotropique ou agéotropique).",
        None,
        true,
    ),
    t(
        "head-impulse",
        "Head impulse test",
        &["HIT", "halmagyi", "impulsion cephalique"],
        "vertiges",
        "HINTS (vertige aigu continu)",
        "positif = atteinte périphérique",
        &[
            "Le patient fixe le nez du praticien.",
            "Rotation rapide et brève de la tête de 10 à 20°.",
        ],
        "saccade de rattrapage. Un test normal dans un vertige aigu continu doit faire penser à une cause centrale.",
        None,
        true,
    ),
    t(
        "nystagmus-direction",
        "Nystagmus changeant de direction",
        &["nystagmus"],
        "vertiges",
        "HINTS (vertige aigu continu)",
        "signe central",
        &["Regard à droite puis à gauche."],
        "le nystagmus change de sens selon la direction du regard : cause centrale à éliminer en urgence.",
        None,
        false,
    ),
    t(
        "skew",
        "Skew (écran alterné)",
        &["skew", "test of skew", "ecran alterne"],
        "vertiges",
        "HINTS (vertige aigu continu)",
        "signe central",
        &[
            "Le patient fixe le nez du praticien.",
            "Couvrir un œil puis l'autre, alternativement.",
        ],
        "réalignement vertical de l'œil découvert : cause centrale à éliminer en urgence.",
        None,
        false,
    ),
];

pub static HYPOTHESES: &[Hypothesis] = &[
    Hypothesis {
        code: "radiculopathie-lombaire",
        name: "Radiculopathie lombaire",
        region: "lombaire",
        kind: HypothesisKind::Probability { prior: 0.30 },
        tests: &["slr", "slump", "cslr"],
        keywords: &[
            "mollet",
            "sous le genou",
            "jusqu'au pied",
            "toux",
            "eternu",
            "fourmill",
            "sciatique",
            "irradi",
        ],
    },
    Hypothesis {
        code: "laslett",
        name: "Douleur sacro-iliaque",
        region: "sacro-iliaque",
        kind: HypothesisKind::AtLeast {
            k: 3,
            labels: LIKELY,
            note: "règle de Laslett : 3 provocations positives sur 6 (Gaenslen D et G comptent à part) → probable (Se .91 · Sp .78)",
            per_side: &["gaenslen"],
        },
        tests: &[
            "thigh-thrust",
            "si-distraction",
            "gaenslen",
            "si-compression",
            "sacral-thrust",
        ],
        keywords: &["fesse", "sacro", "lever du lit", "fessier"],
    },
    Hypothesis {
        code: "wainner",
        name: "Radiculopathie cervicale",
        region: "cervical",
        kind: HypothesisKind::AtLeast {
            k: 3,
            labels: LIKELY,
            note: "groupe de Wainner : 3/4 → LR+ ≈ 6 · 4/4 → LR+ ≈ 30",
            per_side: &[],
        },
        tests: &["ultt-a", "c-rotation", "c-distraction", "spurling"],
        keywords: &[
            "dans le bras",
            "jusqu'a la main",
            "doigts",
            "nevralgie cervico",
        ],
    },
    Hypothesis {
        code: "park",
        name: "Conflit sous-acromial",
        region: "epaule",
        kind: HypothesisKind::AtLeast {
            k: 3,
            labels: LIKELY,
            note: "groupe de Park : Hawkins, arc douloureux, RE1 — 3/3 → LR+ ≈ 10",
            per_side: &[],
        },
        tests: &["hawkins", "painful-arc", "infraspinatus"],
        keywords: &["lever le bras", "au-dessus de la tete", "bras en l'air"],
    },
    Hypothesis {
        code: "sutlive",
        name: "Arthrose de hanche",
        region: "hanche",
        kind: HypothesisKind::AtLeast {
            k: 4,
            labels: LIKELY,
            note: "critères de Sutlive : 4/5 → LR+ ≈ 24",
            per_side: &[],
        },
        tests: &["squat", "hip-flexion", "scour", "hip-extension", "hip-ir"],
        keywords: &["aine", "chaussettes", "raideur matinale de hanche"],
    },
    Hypothesis {
        code: "lca",
        name: "Rupture du LCA",
        region: "genou",
        kind: HypothesisKind::Probability { prior: 0.30 },
        tests: &["lachman", "pivot-shift", "knee-drawer"],
        keywords: &["derobe", "craquement", "pivot", "genou lache"],
    },
    Hypothesis {
        code: "menisque",
        name: "Lésion méniscale",
        region: "genou",
        kind: HypothesisKind::Probability { prior: 0.30 },
        tests: &["mcmurray", "joint-line"],
        keywords: &["blocage", "bloque", "accroch", "torsion du genou"],
    },
    Hypothesis {
        code: "ottawa-genou",
        name: "Fracture du genou (Ottawa)",
        region: "genou",
        kind: HypothesisKind::AtLeast {
            k: 1,
            labels: XRAY,
            note: "règle d'Ottawa (genou) : un critère suffit pour demander une radiographie",
            per_side: &[],
        },
        tests: &[
            "ottawa-knee-age",
            "ottawa-knee-patella",
            "ottawa-knee-fibula",
            "ottawa-knee-flexion",
            "ottawa-knee-weight",
        ],
        keywords: &["chute sur le genou", "choc sur le genou"],
    },
    Hypothesis {
        code: "ottawa",
        name: "Fracture cheville / pied (Ottawa)",
        region: "cheville",
        kind: HypothesisKind::AtLeast {
            k: 1,
            labels: XRAY,
            note: "règles d'Ottawa : en cas de douleur malléolaire ou du médio-pied, un critère suffit pour demander une radiographie",
            per_side: &[],
        },
        tests: &[
            "ottawa-lat",
            "ottawa-med",
            "ottawa-5mt",
            "ottawa-navicular",
            "ottawa-weight",
        ],
        keywords: &["entorse", "s'est tordu", "chute", "traumatisme"],
    },
    Hypothesis {
        code: "vppb",
        name: "VPPB du canal postérieur",
        region: "vertiges",
        kind: HypothesisKind::Probability { prior: 0.30 },
        tests: &["dix-hallpike"],
        keywords: &[
            "vertige",
            "tete qui tourne",
            "en se couchant",
            "en se retournant",
        ],
    },
];

pub fn region(code: &str) -> Option<&'static Region> {
    REGIONS.iter().find(|r| r.code == code)
}

pub fn test(code: &str) -> Option<&'static ClinicalTest> {
    TESTS.iter().find(|t| t.code == code)
}

pub fn hypothesis(code: &str) -> Option<&'static Hypothesis> {
    HYPOTHESES.iter().find(|h| h.code == code)
}

/// Les tests d'une région, dans l'ordre du catalogue.
pub fn tests_of(region: &str) -> impl Iterator<Item = &'static ClinicalTest> + '_ {
    TESTS.iter().filter(move |t| t.region == region)
}

/// Les hypothèses d'une région, dans l'ordre du catalogue.
pub fn hypotheses_of(region: &str) -> impl Iterator<Item = &'static Hypothesis> + '_ {
    HYPOTHESES.iter().filter(move |h| h.region == region)
}

/// Les racines d'une région neurologique, dans l'ordre (L2, L3… ou C5, C6…).
pub fn roots_of(region: &str) -> Vec<&'static str> {
    let mut roots: Vec<&'static str> = Vec::new();
    for t in tests_of(region) {
        if let Some(r) = t.root
            && !roots.contains(&r)
        {
            roots.push(r);
        }
    }
    roots
}

/// L'élément d'une racine pour un type d'examen (réflexe, force, sensibilité).
pub fn root_test(region: &str, root: &str, kind: TestKind) -> Option<&'static ClinicalTest> {
    tests_of(region).find(|t| t.root == Some(root) && t.kind == kind)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::model::text::fold;

    #[test]
    fn codes_uniques() {
        let mut seen = HashSet::new();
        for t in TESTS {
            assert!(seen.insert(t.code), "test en double : {}", t.code);
        }
        for h in HYPOTHESES {
            assert!(seen.insert(h.code), "code en double : {}", h.code);
        }
        for r in &REGIONS {
            assert!(seen.insert(r.code), "code en double : {}", r.code);
        }
    }

    #[test]
    fn chaque_region_a_au_moins_trois_tests() {
        for r in &REGIONS {
            assert!(tests_of(r.code).count() >= 3, "{}", r.code);
        }
    }

    #[test]
    fn les_references_sont_valides() {
        for t in TESTS {
            assert!(region(t.region).is_some(), "{}", t.code);
            assert!(
                !t.steps.is_empty() && !t.positive_if.is_empty(),
                "{}",
                t.code
            );
            if let Some(a) = t.accuracy {
                assert!(
                    a.se > 0.0 && a.se < 1.0 && a.sp > 0.0 && a.sp < 1.0,
                    "{}",
                    t.code
                );
                assert!(!t.is_graded(), "{}", t.code);
            }
            // Un élément coté a sa racine et se fait des deux côtés.
            assert_eq!(t.is_graded(), t.root.is_some(), "{}", t.code);
            if t.is_graded() {
                assert!(t.bilateral, "{}", t.code);
            }
        }
        for h in HYPOTHESES {
            assert!(region(h.region).is_some(), "{}", h.code);
            assert!(!h.tests.is_empty(), "{}", h.code);
            for code in h.tests {
                let t = test(code).unwrap_or_else(|| panic!("{} → {code}", h.code));
                assert!(!t.is_graded(), "{} → {code}", h.code);
            }
            match h.kind {
                HypothesisKind::Probability { prior } => {
                    assert!(prior > 0.0 && prior < 1.0, "{}", h.code);
                    for code in h.tests {
                        assert!(
                            test(code).unwrap().accuracy.is_some(),
                            "{} → {code}",
                            h.code
                        );
                    }
                }
                HypothesisKind::AtLeast { k, per_side, .. } => {
                    assert!(k >= 1 && usize::from(k) <= h.items(), "{}", h.code);
                    for code in per_side {
                        assert!(h.tests.contains(code), "{} → {code}", h.code);
                        assert!(test(code).unwrap().bilateral, "{} → {code}", h.code);
                    }
                }
            }
        }
    }

    #[test]
    fn laslett_a_ses_cinq_tests_et_six_provocations() {
        let h = hypothesis("laslett").unwrap();
        assert_eq!(h.tests.len(), 5);
        assert!(h.tests.contains(&"gaenslen"));
        assert_eq!(h.items(), 6);
    }

    #[test]
    fn examen_neurologique_par_racine() {
        assert_eq!(roots_of("neuro-mi"), ["L2", "L3", "L4", "L5", "S1"]);
        assert_eq!(roots_of("neuro-ms"), ["C5", "C6", "C7", "C8", "T1"]);
        for region in ["neuro-mi", "neuro-ms"] {
            for root in roots_of(region) {
                // Chaque racine a sa force et son dermatome.
                assert!(
                    root_test(region, root, TestKind::Strength).is_some(),
                    "{root}"
                );
                let sens = root_test(region, root, TestKind::Sensation).unwrap();
                assert!(!sens.detail.is_empty(), "{root} : territoire");
            }
        }
        assert_eq!(
            root_test("neuro-mi", "S1", TestKind::Reflex).unwrap().code,
            "s1-ach"
        );
    }

    #[test]
    fn neurodynamique_du_membre_superieur_complete() {
        for code in ["ultt-a", "ultt-2a", "ultt-2b", "ultt-3"] {
            assert_eq!(test(code).unwrap().region, "cervical");
        }
    }

    #[test]
    fn epaule_par_structure() {
        for code in [
            "yocum",
            "jobe",
            "patte",
            "speed",
            "yergason",
            "lift-off",
            "belly-press",
            "bear-hug",
        ] {
            assert_eq!(test(code).unwrap().region, "epaule", "{code}");
        }
    }

    #[test]
    fn echelles() {
        assert_eq!(TestKind::Strength.scale().len(), 6);
        assert!(TestKind::Reflex.grade("n").unwrap().normal);
        assert!(!TestKind::Sensation.grade("hypo").unwrap().normal);
        assert!(TestKind::Binary.scale().is_empty());
    }

    #[test]
    fn les_mots_cles_sont_replies() {
        for h in HYPOTHESES {
            for k in h.keywords {
                assert_eq!(fold(k), *k, "{} : {k}", h.code);
            }
        }
    }

    #[test]
    fn sensible_et_specifique() {
        let slump = test("slump").unwrap();
        assert!(slump.is_sensitive() && slump.is_specific());
        let slr = test("slr").unwrap();
        assert!(slr.is_sensitive() && !slr.is_specific());
        let reflexe = test("s1-ach").unwrap();
        assert!(!reflexe.is_sensitive() && !reflexe.is_specific());
    }

    #[test]
    fn rapports_de_vraisemblance() {
        let a = test("slump").unwrap().accuracy.unwrap();
        assert!((a.lr_pos() - 0.84 / 0.17).abs() < 1e-9);
        assert!((a.lr_neg() - 0.16 / 0.83).abs() < 1e-9);
    }
}
