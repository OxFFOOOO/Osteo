use chrono::{Datelike, Local, NaiveDate};

/// Sexe du patient, tel qu'enregistré en base (`'F'`, `'M'` ou `'N'`).
/// L'absence de valeur (`None` côté `Patient`) veut dire « non renseigné ».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sex {
    Female,
    Male,
    NonBinary,
}

impl Sex {
    /// Dans l'ordre des boutons du formulaire.
    pub const ALL: [Sex; 3] = [Sex::Female, Sex::Male, Sex::NonBinary];

    pub fn code(self) -> &'static str {
        match self {
            Sex::Female => "F",
            Sex::Male => "M",
            Sex::NonBinary => "N",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "F" => Some(Sex::Female),
            "M" => Some(Sex::Male),
            "N" => Some(Sex::NonBinary),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Sex::Female => "Femme",
            Sex::Male => "Homme",
            Sex::NonBinary => "Non binaire",
        }
    }
}

/// Latéralité (`'L'` gaucher, `'R'` droitier), comme dans LibreOsteo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Laterality {
    Left,
    Right,
}

impl Laterality {
    pub const ALL: [Laterality; 2] = [Laterality::Right, Laterality::Left];

    pub fn code(self) -> &'static str {
        match self {
            Laterality::Left => "L",
            Laterality::Right => "R",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "L" => Some(Laterality::Left),
            "R" => Some(Laterality::Right),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Laterality::Left => "Gaucher",
            Laterality::Right => "Droitier",
        }
    }
}

/// Les rubriques d'antécédents, modifiables dans l'onglet du même nom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HistoryField {
    CurrentTreatment,
    Surgical,
    Medical,
    Family,
    Trauma,
    Reports,
}

/// Les textes libres du « Mode de vie », saisis sur plusieurs lignes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LongText {
    Job,
    Hobbies,
    ImportantInfo,
}

impl LongText {
    pub const ALL: [LongText; 3] = [LongText::Job, LongText::Hobbies, LongText::ImportantInfo];
}

impl HistoryField {
    pub const ALL: [HistoryField; 6] = [
        HistoryField::CurrentTreatment,
        HistoryField::Surgical,
        HistoryField::Medical,
        HistoryField::Family,
        HistoryField::Trauma,
        HistoryField::Reports,
    ];

    pub fn label(self) -> &'static str {
        match self {
            HistoryField::CurrentTreatment => "Traitement en cours",
            HistoryField::Surgical => "Chirurgicaux",
            HistoryField::Medical => "Médicaux",
            HistoryField::Family => "Familiaux",
            HistoryField::Trauma => "Traumatiques",
            HistoryField::Reports => "Comptes rendus médicaux",
        }
    }
}

/// Un patient.
///
/// Les champs texte facultatifs sont des `String` vides plutôt que des
/// `Option<String>` : un champ de formulaire vide, c'est simplement "".
#[derive(Debug, Clone, PartialEq)]
pub struct Patient {
    /// `None` tant que le patient n'a pas été enregistré en base.
    pub id: Option<i64>,
    pub family_name: String,
    /// Nom de naissance, s'il diffère du nom d'usage.
    pub birth_name: String,
    pub first_name: String,
    pub birth_date: NaiveDate,
    pub sex: Option<Sex>,
    pub laterality: Option<Laterality>,

    pub mobile_phone: String,
    pub phone: String,
    pub email: String,
    pub address_street: String,
    pub address_complement: String,
    pub address_zipcode: String,
    pub address_city: String,

    pub job: String,
    pub hobbies: String,
    pub smoker: bool,
    /// Information à afficher en évidence (allergie, contre-indication…).
    pub important_info: String,

    // Antécédents : édités dans l'onglet du même nom (étape suivante).
    pub current_treatment: String,
    pub surgical_history: String,
    pub medical_history: String,
    pub family_history: String,
    pub trauma_history: String,
    pub medical_reports: String,

    /// Date du recueil du consentement (RGPD).
    pub consent_date: Option<NaiveDate>,
    pub created_at: NaiveDate,
}

impl Patient {
    /// Un patient vierge, prêt à être rempli par le formulaire.
    pub fn new(family_name: &str, first_name: &str, birth_date: NaiveDate) -> Self {
        Self {
            id: None,
            family_name: family_name.to_string(),
            birth_name: String::new(),
            first_name: first_name.to_string(),
            birth_date,
            sex: None,
            laterality: None,
            mobile_phone: String::new(),
            phone: String::new(),
            email: String::new(),
            address_street: String::new(),
            address_complement: String::new(),
            address_zipcode: String::new(),
            address_city: String::new(),
            job: String::new(),
            hobbies: String::new(),
            smoker: false,
            important_info: String::new(),
            current_treatment: String::new(),
            surgical_history: String::new(),
            medical_history: String::new(),
            family_history: String::new(),
            trauma_history: String::new(),
            medical_reports: String::new(),
            consent_date: None,
            created_at: Local::now().date_naive(),
        }
    }

    pub fn history(&self, field: HistoryField) -> &str {
        match field {
            HistoryField::CurrentTreatment => &self.current_treatment,
            HistoryField::Surgical => &self.surgical_history,
            HistoryField::Medical => &self.medical_history,
            HistoryField::Family => &self.family_history,
            HistoryField::Trauma => &self.trauma_history,
            HistoryField::Reports => &self.medical_reports,
        }
    }

    pub fn history_mut(&mut self, field: HistoryField) -> &mut String {
        match field {
            HistoryField::CurrentTreatment => &mut self.current_treatment,
            HistoryField::Surgical => &mut self.surgical_history,
            HistoryField::Medical => &mut self.medical_history,
            HistoryField::Family => &mut self.family_history,
            HistoryField::Trauma => &mut self.trauma_history,
            HistoryField::Reports => &mut self.medical_reports,
        }
    }

    pub fn long_text(&self, field: LongText) -> &str {
        match field {
            LongText::Job => &self.job,
            LongText::Hobbies => &self.hobbies,
            LongText::ImportantInfo => &self.important_info,
        }
    }

    pub fn long_text_mut(&mut self, field: LongText) -> &mut String {
        match field {
            LongText::Job => &mut self.job,
            LongText::Hobbies => &mut self.hobbies,
            LongText::ImportantInfo => &mut self.important_info,
        }
    }

    /// Le nom affiché à l'écran : « DUPONT Camille » (nom d'abord, en
    /// capitales ; voir `model::name`). La fiche garde la saisie d'origine.
    pub fn display_name(&self) -> String {
        crate::model::name::screen(&self.family_name, &self.first_name)
    }

    /// « LM » pour Léa Martin.
    pub fn initials(&self) -> String {
        self.first_name
            .chars()
            .take(1)
            .chain(self.family_name.chars().take(1))
            .collect::<String>()
            .to_uppercase()
    }

    /// Âge à afficher à la date du jour : « 10 jours », « 6 semaines »,
    /// « 4 mois », « 35 ans ».
    pub fn age_text(&self) -> String {
        age_text_on(self.birth_date, Local::now().date_naive())
    }
}

/// Âge en années révolues à une date donnée (séparé pour être testable).
pub fn age_on(birth: NaiveDate, today: NaiveDate) -> i32 {
    let mut age = today.year() - birth.year();
    // Anniversaire pas encore passé cette année ? On retire un an.
    if (today.month(), today.day()) < (birth.month(), birth.day()) {
        age -= 1;
    }
    age
}

/// Âge à afficher à une date donnée, à l'échelle qui parle pour un bébé :
/// en jours les deux premières semaines, en semaines jusqu'à 3 mois, en
/// mois jusqu'à 2 ans (« 1 an » pile à 12 mois), en années ensuite.
pub fn age_text_on(birth: NaiveDate, today: NaiveDate) -> String {
    let Some(months) = months_on(birth, today) else {
        // Naissance dans le futur (saisie erronée) : on garde l'ancien affichage.
        return format!("{} ans", age_on(birth, today));
    };
    let days = (today - birth).num_days();
    match months {
        _ if days < 2 => format!("{days} jour"),
        _ if days < 14 => format!("{days} jours"),
        0..=2 => format!("{} semaines", days / 7),
        3..=23 => crate::model::template::age_label(months),
        _ => format!("{} ans", age_on(birth, today)),
    }
}

/// Âge en mois révolus à une date donnée ; `None` si la naissance est après
/// cette date (date incohérente). Un mois anniversaire qui n'existe pas
/// tombe le dernier jour du mois : né le 31 janvier, on a 1 mois le
/// 28 février.
pub fn months_on(birth: NaiveDate, on: NaiveDate) -> Option<u32> {
    if birth > on {
        return None;
    }
    let mut months = (on.year() - birth.year()) * 12 + on.month() as i32 - birth.month() as i32;
    // Jour anniversaire pas encore atteint ce mois-ci : un mois de moins.
    // `checked_add_months` recale le 31 sur le dernier jour du mois.
    let anniversary = birth.checked_add_months(chrono::Months::new(months.max(0) as u32));
    if anniversary.is_some_and(|d| d > on) {
        months -= 1;
    }
    u32::try_from(months).ok()
}

/// Patients fictifs, proposés quand la base est vide.
pub fn demo_patients() -> Vec<Patient> {
    let date = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).expect("date valide");
    let p = |first: &str, family: &str, birth, sex, job: &str, city: &str| Patient {
        sex: Some(sex),
        job: job.to_string(),
        address_city: city.to_string(),
        mobile_phone: "06 12 34 56 78".to_string(),
        ..Patient::new(family, first, birth)
    };
    use Sex::{Female as F, Male as M};

    let mut lea = p(
        "Léa",
        "Martin",
        date(1992, 3, 12),
        F,
        "Développeuse",
        "Lyon",
    );
    lea.important_info = "Allergie : ibuprofène".to_string();
    lea.surgical_history = "Césarienne (2021)".to_string();
    lea.medical_history = "Migraines".to_string();

    vec![
        lea,
        p(
            "Hugo",
            "Bernard",
            date(1974, 5, 2),
            M,
            "Menuisier",
            "Villeurbanne",
        ),
        p("Camille", "Petit", date(2018, 1, 30), F, "", "Lyon"),
        p(
            "Nathalie",
            "Roux",
            date(1965, 9, 8),
            F,
            "Retraitée",
            "Caluire",
        ),
        p("Thomas", "Girard", date(1999, 7, 21), M, "Cycliste", "Lyon"),
        p("Inès", "Moreau", date(1981, 4, 17), F, "Infirmière", "Bron"),
        p("Julien", "Fournier", date(1987, 12, 3), M, "", "Lyon"),
        p(
            "Sophie",
            "Lambert",
            date(1956, 2, 25),
            F,
            "Retraitée",
            "Écully",
        ),
    ]
}

/// L'ordre de la liste des patients : nom, puis prénom, puis identifiant.
///
/// Il doit être **exactement** celui de la base
/// (`ORDER BY family_name COLLATE NOCASE, first_name COLLATE NOCASE, id`),
/// pour qu'un patient créé ou renommé soit rangé à la même place que si
/// l'on relisait toute la liste. Or `NOCASE` ne confond majuscules et
/// minuscules que pour les lettres sans accent (A–Z) et compare ensuite les
/// octets : « Élise » passe donc après « Zoé ». On fait pareil.
pub fn list_order(a: &Patient, b: &Patient) -> std::cmp::Ordering {
    fn nocase(text: &str) -> impl Iterator<Item = u8> + '_ {
        text.bytes().map(|b| b.to_ascii_lowercase())
    }
    nocase(&a.family_name)
        .cmp(nocase(&b.family_name))
        .then_with(|| nocase(&a.first_name).cmp(nocase(&b.first_name)))
        .then_with(|| a.id.cmp(&b.id))
}

// Les tests vivent à côté du code qu'ils testent. `cargo test` les lance.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nom_affiche_identique_quelle_que_soit_la_saisie() {
        let date = NaiveDate::from_ymd_opt(1990, 1, 1).unwrap();
        for (nom, prenom) in [
            ("dupont", "camille"),
            ("DUPONT", "CAMILLE"),
            ("Dupont", "Camille"),
        ] {
            assert_eq!(
                Patient::new(nom, prenom, date).display_name(),
                "DUPONT Camille"
            );
        }
    }

    #[test]
    fn ordre_de_liste_identique_a_sqlite() {
        let db = crate::db::Db::open_in_memory().unwrap();
        let noms = [
            ("Dupont", "Camille"),
            ("dupont", "Camille"),
            ("DUPONT", "camille"),
            ("Élise", "Anne"),
            ("Eloise", "Anne"),
            ("Zoé", "Anne"),
            ("de la Tour", "Paul"),
            ("De La Tour", "Paul"),
            ("Martin", "Léa"),
            ("Martinez", "Léa"),
            ("Martin", ""),
            ("Martin", "léa"),
            ("Œuvre", "Jean"),
            ("oeuvre", "Jean"),
        ];
        for (nom, prenom) in noms {
            let date = NaiveDate::from_ymd_opt(1990, 1, 1).unwrap();
            db.insert_patient(&Patient::new(nom, prenom, date)).unwrap();
        }
        let selon_la_base = db.patients().unwrap();
        let mut selon_list_order = selon_la_base.clone();
        selon_list_order.reverse();
        selon_list_order.sort_by(list_order);
        assert_eq!(selon_list_order, selon_la_base);
    }

    #[test]
    fn textes_longs_du_mode_de_vie() {
        let mut p = Patient::new("Martin", "Léa", Local::now().date_naive());
        for (i, f) in LongText::ALL.into_iter().enumerate() {
            *p.long_text_mut(f) = format!("texte {i}");
        }
        assert_eq!(p.job, "texte 0");
        assert_eq!(p.hobbies, "texte 1");
        assert_eq!(p.important_info, "texte 2");
        assert_eq!(p.long_text(LongText::Hobbies), "texte 1");
    }
    use crate::model::search::SearchQuery;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn codes_et_libelles_du_sexe() {
        assert_eq!(Sex::ALL, [Sex::Female, Sex::Male, Sex::NonBinary]);
        for sex in Sex::ALL {
            assert_eq!(Sex::from_code(sex.code()), Some(sex));
        }
        assert_eq!(Sex::NonBinary.code(), "N");
        assert_eq!(Sex::NonBinary.label(), "Non binaire");
        assert_eq!(Sex::from_code(""), None);
        assert_eq!(Sex::from_code("X"), None);
    }

    #[test]
    fn age_avant_et_apres_anniversaire() {
        assert_eq!(age_on(d(1992, 3, 12), d(2026, 3, 11)), 33);
        assert_eq!(age_on(d(1992, 3, 12), d(2026, 3, 12)), 34);
    }

    #[test]
    fn age_affiche_a_l_echelle_du_bebe() {
        let birth = d(2026, 1, 31);
        let on = |y, m, day| age_text_on(birth, d(y, m, day));
        assert_eq!(on(2026, 1, 31), "0 jour");
        assert_eq!(on(2026, 2, 1), "1 jour");
        assert_eq!(on(2026, 2, 13), "13 jours");
        assert_eq!(on(2026, 2, 14), "2 semaines");
        assert_eq!(on(2026, 3, 14), "6 semaines");
        assert_eq!(on(2026, 4, 29), "12 semaines", "veille des 3 mois");
        assert_eq!(on(2026, 4, 30), "3 mois", "le 31 recalé au 30 avril");
        assert_eq!(on(2026, 5, 31), "4 mois");
        assert_eq!(on(2027, 1, 31), "1 an");
        assert_eq!(on(2027, 8, 15), "18 mois");
        assert_eq!(on(2028, 1, 30), "23 mois");
        assert_eq!(on(2028, 1, 31), "2 ans");
        assert_eq!(age_text_on(d(1992, 3, 12), d(2026, 3, 12)), "34 ans");
        assert_eq!(age_text_on(d(2027, 1, 1), d(2026, 1, 1)), "-1 ans");
    }

    #[test]
    fn initiales() {
        assert_eq!(
            Patient::new("martin", "léa", d(1992, 3, 12)).initials(),
            "LM"
        );
    }

    #[test]
    fn recherche_sans_casse_et_par_telephone() {
        let mut p = Patient::new("Martin", "Léa", d(1992, 3, 12));
        p.mobile_phone = "06 12 34 56 78".into();
        let matches = |query: &str| SearchQuery::parse(query).matches(&p);
        assert!(matches("MART"));
        assert!(matches("0612"));
        assert!(!matches("Bernard"));
    }

    #[test]
    fn age_en_mois_revolus() {
        let d = |y, m, j| NaiveDate::from_ymd_opt(y, m, j).unwrap();
        assert_eq!(months_on(d(2026, 1, 31), d(2026, 1, 31)), Some(0));
        assert_eq!(months_on(d(2026, 1, 31), d(2026, 2, 27)), Some(0));
        assert_eq!(months_on(d(2026, 1, 31), d(2026, 2, 28)), Some(1));
        assert_eq!(months_on(d(2026, 1, 31), d(2026, 3, 30)), Some(1));
        assert_eq!(months_on(d(2026, 1, 31), d(2026, 3, 31)), Some(2));
        assert_eq!(months_on(d(2026, 1, 15), d(2026, 2, 14)), Some(0));
        assert_eq!(months_on(d(2026, 1, 15), d(2026, 2, 15)), Some(1));
        assert_eq!(months_on(d(2024, 6, 10), d(2026, 6, 9)), Some(23));
        assert_eq!(
            months_on(d(2024, 6, 10), d(2026, 6, 10)),
            Some(24),
            "2 ans révolus"
        );
        assert_eq!(
            months_on(d(2026, 6, 10), d(2026, 6, 9)),
            None,
            "naissance après la date"
        );
    }
}
