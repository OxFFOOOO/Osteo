//! Recherche de patients : mots dans n'importe quel ordre, sans accents.
//!
//! Le texte tapé est découpé en mots repliés (minuscules, sans accents). Un patient
//! correspond si **chaque** mot apparaît, n'importe où, dans son nom, son prénom ou
//! son nom de naissance : « martin lea » et « lea martin » donnent donc les mêmes
//! mots et le même résultat. Un mot qui contient des chiffres est aussi cherché
//! dans les téléphones ; un mot en forme de date (`23/04/1985`, `23/04`, `1985`)
//! est aussi comparé à la date de naissance.
//!
//! `highlights` donne les morceaux d'un nom affiché qui correspondent, pour les
//! surligner dans la liste.

use std::ops::Range;

use chrono::Datelike;

use super::Patient;
use super::text::{digits, push_searchable, words};

/// Le texte tapé dans le champ de recherche, analysé une fois pour toutes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchQuery {
    /// Rien d'utile tapé : tous les patients.
    All,
    /// Uniquement des chiffres et des séparateurs : un numéro de téléphone.
    Phone(String),
    /// Des mots repliés, qui doivent tous être trouvés chez le patient.
    Words(Vec<Word>),
}

/// Un mot tapé, replié, avec ses chiffres (vides s'il n'en a pas), calculés une
/// fois ici plutôt qu'une fois par patient.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    text: String,
    digits: String,
    /// Le mot a la forme d'une date (ou d'une année).
    date: Option<DateQuery>,
}

/// Une date de naissance cherchée : jour et mois, ou année, ou les trois.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DateQuery {
    day_month: Option<(u32, u32)>,
    year: Option<i32>,
}

impl DateQuery {
    /// « 23/04/1985 », « 23/04 », « 1985 » (année de 1900 à 2100) ; sinon `None`.
    fn parse(word: &str) -> Option<Self> {
        fn number(s: &str) -> Option<&str> {
            (!s.is_empty() && s.chars().all(|c| c.is_ascii_digit())).then_some(s)
        }
        let year = |s: &str| {
            number(s)
                .filter(|s| s.len() == 4)
                .and_then(|s| s.parse::<i32>().ok())
                .filter(|y| (1900..=2100).contains(y))
        };
        let day_month = |d: &str, m: &str| -> Option<(u32, u32)> {
            let d: u32 = number(d)?.parse().ok()?;
            let m: u32 = number(m)?.parse().ok()?;
            ((1..=31).contains(&d) && (1..=12).contains(&m)).then_some((d, m))
        };
        let parts: Vec<&str> = word.split('/').collect();
        match parts.as_slice() {
            [y] => year(y).map(|y| DateQuery {
                day_month: None,
                year: Some(y),
            }),
            [d, m] => day_month(d, m).map(|dm| DateQuery {
                day_month: Some(dm),
                year: None,
            }),
            [d, m, y] => Some(DateQuery {
                day_month: Some(day_month(d, m)?),
                year: Some(year(y)?),
            }),
            _ => None,
        }
    }

    fn matches(self, patient: &Patient) -> bool {
        let b = patient.birth_date;
        self.day_month.is_none_or(|dm| dm == (b.day(), b.month()))
            && self.year.is_none_or(|y| y == b.year())
    }
}

impl SearchQuery {
    /// Analyse la saisie. Aucune saisie n'est invalide.
    pub fn parse(query: &str) -> Self {
        // « 06 12 34 », « 06.12.34 » : un numéro, dont les chiffres doivent se
        // suivre. (Mêlés à des lettres, les chiffres sont des mots ordinaires.)
        let phone_like = query
            .chars()
            .all(|ch| ch.is_ascii_digit() || ch.is_whitespace() || matches!(ch, '.' | '-'));
        let number = digits(query);
        if phone_like && !number.is_empty() {
            return SearchQuery::Phone(number);
        }
        let words: Vec<Word> = words(query)
            .into_iter()
            .map(|text| Word {
                digits: digits(&text),
                date: DateQuery::parse(&text),
                text,
            })
            .collect();
        if words.is_empty() {
            SearchQuery::All
        } else {
            SearchQuery::Words(words)
        }
    }

    /// Le patient correspond-il à la recherche ?
    pub fn matches(&self, patient: &Patient) -> bool {
        // Ces chiffres se suivent-ils dans le portable ou le fixe ?
        let in_phones = |number: &str| {
            [&patient.mobile_phone, &patient.phone]
                .iter()
                .any(|phone| digits(phone).contains(number))
        };
        match self {
            SearchQuery::All => true,
            // « 1985 » seul : un bout de numéro, ou l'année de naissance.
            SearchQuery::Phone(number) => {
                in_phones(number) || DateQuery::parse(number).is_some_and(|d| d.matches(patient))
            }
            SearchQuery::Words(wanted) => {
                // Nom, prénom et nom de naissance repliés dans un seul texte,
                // séparés par un saut de ligne : un mot tapé n'en contient
                // jamais, il ne peut donc pas chevaucher deux champs.
                let mut names = String::with_capacity(64);
                for field in [
                    &patient.family_name,
                    &patient.first_name,
                    &patient.birth_name,
                ] {
                    push_searchable(&mut names, field);
                    names.push('\n');
                }
                wanted.iter().all(|word| {
                    names.contains(word.text.as_str())
                        || (!word.digits.is_empty() && in_phones(&word.digits))
                        || word.date.is_some_and(|d| d.matches(patient))
                })
            }
        }
    }

    /// Les morceaux de `text` (un nom affiché) trouvés par la recherche, en
    /// octets du texte d'origine, triés et sans chevauchement : de quoi les
    /// surligner. Accents et majuscules sont ignorés comme pour `matches`.
    pub fn highlights(&self, text: &str) -> Vec<Range<usize>> {
        let SearchQuery::Words(wanted) = self else {
            return Vec::new();
        };
        // Le texte replié, et pour chaque octet replié la place du caractère
        // d'origine dont il vient (« œ » donne deux octets, un seul caractère).
        let mut folded = String::with_capacity(text.len());
        let mut origin: Vec<Range<usize>> = Vec::with_capacity(text.len());
        for (i, ch) in text.char_indices() {
            let before = folded.len();
            push_searchable(&mut folded, ch.encode_utf8(&mut [0; 4]));
            origin.extend((before..folded.len()).map(|_| i..i + ch.len_utf8()));
        }
        let mut found: Vec<Range<usize>> = Vec::new();
        for word in wanted.iter().filter(|w| !w.text.is_empty()) {
            let mut from = 0;
            while let Some(at) = folded[from..].find(word.text.as_str()) {
                let start = from + at;
                let end = start + word.text.len();
                found.push(origin[start].start..origin[end - 1].end);
                from = end;
            }
        }
        found.sort_by_key(|r| r.start);
        let mut merged: Vec<Range<usize>> = Vec::with_capacity(found.len());
        for r in found {
            match merged.last_mut() {
                Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
                _ => merged.push(r),
            }
        }
        merged
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    /// La base de référence de `contracts/search-query.md`.
    fn base() -> Vec<Patient> {
        let birth = NaiveDate::from_ymd_opt(1990, 1, 1).unwrap();
        let p = |family: &str, first: &str| Patient::new(family, first, birth);
        let mut lea = p("Martin", "Léa");
        lea.mobile_phone = "06 12 34 56 78".into();
        let mut claire = p("Durand", "Claire");
        claire.birth_name = "Moreau".into();
        vec![
            lea,
            p("Martin", "Lucas"),
            p("Le Gall", "Jean-Pierre"),
            claire,
            p("Dupré", "Hélène"),
            p("Lœuillet", "François"),
            p("Martin", "Leo"),
            p("D'Almeida", "Anaïs"),
        ]
    }

    /// Les « Prénom Nom » trouvés par la recherche, dans l'ordre de la base.
    fn found(query: &str) -> Vec<String> {
        let query = SearchQuery::parse(query);
        base()
            .iter()
            .filter(|p| query.matches(p))
            .map(Patient::display_name)
            .collect()
    }

    #[test]
    fn surlignage_sur_le_nom_en_capitales() {
        let query = SearchQuery::parse("lefevre jean");
        let texte = "LEFÈVRE Jean-Pierre";
        let marques: Vec<&str> = query
            .highlights(texte)
            .iter()
            .map(|r| &texte[r.clone()])
            .collect();
        assert_eq!(marques, ["LEFÈVRE", "Jean"]);
    }

    #[test]
    fn saisie_vide_tous_les_patients() {
        assert_eq!(found("").len(), 8);
        assert_eq!(found("  ").len(), 8);
    }

    #[test]
    fn nom_et_prenom_dans_les_deux_ordres() {
        for q in ["martin lea", "lea martin", "Martin Léa", " martin  lea "] {
            assert_eq!(found(q), ["MARTIN Léa"], "{q}");
        }
    }

    #[test]
    fn morceaux_de_mots() {
        let martins = ["MARTIN Léa", "MARTIN Lucas", "MARTIN Leo"];
        assert_eq!(found("martin"), martins);
        assert_eq!(found("martin l"), martins);
        assert_eq!(found("martin le"), ["MARTIN Léa", "MARTIN Leo"]);
        // N'importe où dans le mot, comme avant.
        assert_eq!(found("tin"), martins);
    }

    #[test]
    fn noms_composes() {
        for q in ["pierre", "le gall jean", "gall jean-pierre"] {
            assert_eq!(found(q), ["LE GALL Jean-Pierre"], "{q}");
        }
        for q in ["almeida", "d almeida", "d'almeida"] {
            assert_eq!(found(q), ["D'ALMEIDA Anaïs"], "{q}");
        }
    }

    #[test]
    fn nom_de_naissance() {
        for q in ["moreau claire", "claire moreau", "durand"] {
            assert_eq!(found(q), ["DURAND Claire"], "{q}");
        }
    }

    #[test]
    fn telephone() {
        for q in ["06 12 34", "061234", "06.12.34", "06-12-34", "0612"] {
            assert_eq!(found(q), ["MARTIN Léa"], "{q}");
        }
        // Les chiffres se suivent : « 06 34 » n'est pas dans le numéro.
        assert!(found("06 34").is_empty());
    }

    #[test]
    fn nom_et_telephone_meles() {
        assert_eq!(found("martin 0612"), ["MARTIN Léa"]);
        assert_eq!(found("martin 06.12"), ["MARTIN Léa"]);
    }

    #[test]
    fn telephone_fixe() {
        let mut p = Patient::new(
            "Kerjean",
            "Yann",
            NaiveDate::from_ymd_opt(1980, 5, 2).unwrap(),
        );
        p.phone = "02 98 11 22 33".into();
        assert!(SearchQuery::parse("0298").matches(&p));
        assert!(SearchQuery::parse("yann 02.98").matches(&p));
    }

    #[test]
    fn accents_et_majuscules_ignores() {
        for q in ["léo", "LEO"] {
            assert_eq!(found(q), ["MARTIN Leo"], "{q}");
        }
        for q in ["helene dupre", "dupre helene", "HÉLÈNE", "dupré", "HELENE"] {
            assert_eq!(found(q), ["DUPRÉ Hélène"], "{q}");
        }
        assert_eq!(found("loeuillet francois"), ["LŒUILLET François"]);
        assert_eq!(found("anais"), ["D'ALMEIDA Anaïs"]);
    }

    #[test]
    fn tous_les_mots_doivent_correspondre() {
        assert!(found("martin bernard").is_empty());
        assert_eq!(found("martin martin").len(), 3);
    }

    #[test]
    fn pas_de_jokers() {
        assert!(found("le*").is_empty());
        assert!(found("mart?n").is_empty());
    }

    /// SC-002 : 5 000 patients filtrés en moins de 100 ms à chaque frappe.
    #[test]
    fn recherche_rapide_sur_5000_patients() {
        let birth = NaiveDate::from_ymd_opt(1990, 1, 1).unwrap();
        let families = ["Le Gall", "Martin", "Lœuillet", "D'Almeida", "Kerbellec"];
        let firsts = ["Léa", "Hélène", "François", "Jean-Pierre", "Océane"];
        let patients: Vec<Patient> = (0..5_000)
            .map(|i| {
                let mut p = Patient::new(
                    &format!("{} {i}", families[i % families.len()]),
                    firsts[(i / 5) % firsts.len()],
                    birth,
                );
                p.mobile_phone = format!("06 {:02} {:02} 00 00", i % 100, i / 100);
                p
            })
            .collect();
        for typed in [
            "m",
            "ma",
            "mar",
            "martin le",
            "lea martin",
            "06 12",
            "gall jean",
            "zzz",
        ] {
            // Le meilleur de trois essais : on mesure le coût du filtrage, pas
            // la charge de la machine (les autres tests tournent en parallèle).
            let elapsed = (0..3)
                .map(|_| {
                    let start = std::time::Instant::now();
                    let query = SearchQuery::parse(typed);
                    let count = patients.iter().filter(|p| query.matches(p)).count();
                    std::hint::black_box(count);
                    start.elapsed()
                })
                .min()
                .unwrap();
            assert!(elapsed.as_millis() < 100, "« {typed} » : {elapsed:?}");
        }
    }

    fn born(day: u32, month: u32, year: i32) -> Patient {
        Patient::new(
            "Dubois",
            "Julie",
            NaiveDate::from_ymd_opt(year, month, day).unwrap(),
        )
    }

    #[test]
    fn date_de_naissance() {
        let p = born(23, 4, 1985);
        for q in ["23/04/1985", "23/04", "1985", "dubois 1985", "23/04 julie"] {
            assert!(SearchQuery::parse(q).matches(&p), "{q}");
        }
        for q in ["04/23/1985", "23/04/1986", "1986", "32/04"] {
            assert!(!SearchQuery::parse(q).matches(&p), "{q}");
        }
        // Un numéro de téléphone reste un numéro.
        let mut p = born(1, 1, 1980);
        p.mobile_phone = "06 12 19 85 00".into();
        assert!(SearchQuery::parse("1985").matches(&p));
        assert!(SearchQuery::parse("06 12").matches(&p));
    }

    #[test]
    fn morceaux_surlignes() {
        let q = SearchQuery::parse("bois");
        assert_eq!(
            q.highlights("Julie Dubois"),
            vec![Range { start: 8, end: 12 }]
        );
        // Accents : « hele » trouve « Hélè », en octets d'origine.
        let parts = |query: &str, text: &'static str| -> Vec<&'static str> {
            SearchQuery::parse(query)
                .highlights(text)
                .into_iter()
                .map(|r| &text[r])
                .collect()
        };
        assert_eq!(parts("hele dupre", "Hélène Dupré"), ["Hélè", "Dupré"]);
        // Ligature : « oe » couvre « œ » entier.
        assert_eq!(parts("loeu", "François Lœuillet"), ["Lœu"]);
        // Plusieurs occurrences, chevauchements fusionnés, rien trouvé.
        assert_eq!(
            SearchQuery::parse("an").highlights("Anan"),
            vec![Range { start: 0, end: 4 }]
        );
        assert!(SearchQuery::parse("zzz").highlights("Martin").is_empty());
        assert!(SearchQuery::parse("").highlights("Martin").is_empty());
        assert!(SearchQuery::parse("0612").highlights("Martin").is_empty());
    }

    #[test]
    fn un_mot_ne_chevauche_pas_deux_champs() {
        // « léa » + « martin » collés ne forment pas un mot du patient.
        assert!(found("leamartin").is_empty());
    }
}
