//! La saisie « / » dans l'examen clinique (contrat `command-grammar.md`) :
//! `/slump +d! à 40°`, `/laslett +-+.`.

use super::catalogue::{self, ClinicalTest, Hypothesis, HypothesisKind};
use super::{Outcome, Side, TestResult};
use crate::model::text::fold;

/// Nombre maximal de propositions.
pub const MAX_MATCHES: usize = 6;

/// Le jeton « / » sous le curseur : sa position dans la ligne (en
/// caractères) et son texte, `/` compris.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub start: usize,
    pub end: usize,
    pub text: String,
}

/// Le jeton qui contient le curseur (`column`, en caractères), s'il y en a
/// un. Il commence par « / » en début de ligne ou après une espace ; il va
/// jusqu'au curseur (ce qui suit n'en fait pas partie).
pub fn token_at(line: &str, column: usize) -> Option<Token> {
    let chars: Vec<char> = line.chars().collect();
    let column = column.min(chars.len());
    // Le dernier « / » avant le curseur.
    let slash = chars[..column].iter().rposition(|c| *c == '/')?;
    if slash > 0 && !chars[slash - 1].is_whitespace() {
        return None;
    }
    let text: String = chars[slash..column].iter().collect();
    // Le nom ne doit pas commencer par un chiffre (« /2 » : une fraction).
    if text
        .chars()
        .nth(1)
        .is_some_and(|c| c.is_ascii_digit() || c.is_whitespace())
    {
        return None;
    }
    Some(Token {
        start: slash,
        end: column,
        text,
    })
}

/// Ce que désigne un nom tapé.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Target {
    Test(&'static ClinicalTest),
    Group(&'static Hypothesis),
}

impl Target {
    /// Le nom complet, tel qu'il complète la saisie.
    pub fn keyword(&self) -> String {
        match self {
            Target::Test(t) => slug(t.name),
            Target::Group(h) => h.code.to_string(),
        }
    }
}

/// Un nom sans accents ni espaces, tapable : « Lasègue croisé » → « lasegue-croise ».
fn slug(name: &str) -> String {
    fold(name)
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

/// Les noms reconnus d'un test (repliés, espaces en tirets).
fn names(t: &ClinicalTest) -> Vec<String> {
    let mut out = vec![slug(t.name), t.code.to_string()];
    out.extend(t.aliases.iter().map(|a| slug(a)));
    out
}

/// Les règles de groupe, saisissables d'un coup.
fn groups() -> impl Iterator<Item = &'static Hypothesis> {
    catalogue::HYPOTHESES
        .iter()
        .filter(|h| matches!(h.kind, HypothesisKind::AtLeast { .. }))
}

/// Les propositions pour un début de nom (sans le « / »).
pub fn matches(query: &str) -> Vec<Target> {
    let q = slug(query);
    if q.is_empty() {
        return Vec::new();
    }
    // Rang : 0 préfixe du nom, 1 préfixe d'un autre nom, 2 sous-chaîne.
    let mut ranked: Vec<(u8, usize, Target)> = Vec::new();
    // Les tests cotés (examen neurologique) se notent dans leur tableau.
    for (i, t) in catalogue::TESTS
        .iter()
        .enumerate()
        .filter(|(_, t)| !t.is_graded())
    {
        let names = names(t);
        let rank = if names[0].starts_with(&q) {
            Some(0)
        } else if names[1..].iter().any(|n| n.starts_with(&q)) {
            Some(1)
        } else if names.iter().any(|n| n.contains(&q)) {
            Some(2)
        } else {
            None
        };
        if let Some(r) = rank {
            ranked.push((r, i, Target::Test(t)));
        }
    }
    ranked.sort_by_key(|(r, i, _)| (*r, *i));
    let mut out: Vec<Target> = ranked.into_iter().map(|(_, _, t)| t).collect();
    // Les groupes en dernier.
    out.extend(
        groups()
            .filter(|h| h.code.starts_with(&q))
            .map(Target::Group),
    );
    out.truncate(MAX_MATCHES);
    out
}

/// Une commande complète.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Test(TestResult),
    /// Un résultat par test du groupe (`None` : non fait).
    Group(&'static Hypothesis, Vec<Option<Outcome>>),
}

fn outcome(c: char) -> Option<Outcome> {
    match c {
        '+' => Some(Outcome::Positive),
        '-' | '−' => Some(Outcome::Negative),
        '?' => Some(Outcome::Inconclusive),
        _ => None,
    }
}

/// Trouve le test ou le groupe désigné exactement par `name`.
pub fn resolve(name: &str) -> Option<Target> {
    let q = slug(name);
    if let Some(h) = groups().find(|h| h.code == q) {
        return Some(Target::Group(h));
    }
    catalogue::TESTS
        .iter()
        .filter(|t| !t.is_graded())
        .find(|t| names(t).contains(&q))
        .map(Target::Test)
}

/// Analyse une commande (avec son « / ») ; `None` si elle est incomplète
/// ou illisible.
pub fn parse(command: &str) -> Option<Command> {
    let body = command.strip_prefix('/')?;
    // Le nom va jusqu'à la première espace (« /sacral-thrust + ») ; s'il
    // n'est pas reconnu, jusqu'au premier signe collé (« /slump+d »).
    let word_end = body.find(char::is_whitespace).unwrap_or(body.len());
    let split = if resolve(&body[..word_end]).is_some() {
        word_end
    } else {
        body.find(|c: char| outcome(c).is_some() || c == '.')
            .unwrap_or(body.len())
    };
    let (name, rest) = body.split_at(split);
    let target = resolve(name)?;
    let rest = rest.trim_start();
    match target {
        Target::Group(h) => {
            let mut signs = Vec::new();
            for c in rest.chars().filter(|c| !c.is_whitespace()) {
                signs.push(match c {
                    '.' => None,
                    other => Some(outcome(other)?),
                });
            }
            if signs.is_empty() || signs.len() > h.tests.len() {
                return None;
            }
            signs.resize(h.tests.len(), None);
            Some(Command::Group(h, signs))
        }
        Target::Test(t) => {
            let mut chars = rest.chars().peekable();
            let result = outcome(*chars.peek()?)?;
            chars.next();
            let mut side = Side::None;
            let mut pain = false;
            // Côté et « ! », collés au signe, dans n'importe quel ordre.
            while let Some(&c) = chars.peek() {
                match c.to_ascii_lowercase() {
                    'd' if side == Side::None => side = Side::Right,
                    'g' if side == Side::None => side = Side::Left,
                    'b' if side == Side::None => side = Side::Both,
                    '!' => pain = true,
                    _ => break,
                }
                chars.next();
            }
            let note: String = chars.collect();
            // Après le côté, il faut une espace avant le texte libre.
            if !note.is_empty() && !note.starts_with(char::is_whitespace) {
                return None;
            }
            if !t.bilateral && matches!(side, Side::Right | Side::Left) {
                // Un test axial n'a pas de côté : on l'ignore.
                side = Side::None;
            }
            Some(Command::Test(TestResult {
                test: t.code.to_string(),
                outcome: result,
                side,
                reproduces_pain: pain,
                note: super::clean_note(&note),
                grade: None,
            }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jeton_sous_le_curseur() {
        let line = "Flexion limitée. /sl";
        let t = token_at(line, line.chars().count()).unwrap();
        assert_eq!(t.text, "/sl");
        assert_eq!(t.start, 17);
        assert_eq!(token_at("/slump +d", 9).unwrap().text, "/slump +d");
        // Pas après une lettre ou un chiffre, ni « /2 ».
        assert_eq!(token_at("le 12/05", 8), None);
        assert_eq!(token_at("et/ou", 5), None);
        assert_eq!(token_at("1 /2", 4), None);
        assert_eq!(token_at("sans barre", 10), None);
    }

    #[test]
    fn propositions() {
        let names: Vec<String> = matches("sl").iter().map(Target::keyword).collect();
        assert_eq!(names[0], "slump");
        assert!(names.contains(&"lasegue".to_string()), "{names:?}");
        assert!(names.contains(&"lasegue-croise".to_string()), "{names:?}");
        assert!(names.len() <= MAX_MATCHES);
        assert!(matches("zzz").is_empty());
        let names: Vec<String> = matches("lasl").iter().map(Target::keyword).collect();
        assert_eq!(names, ["laslett"]);
    }

    #[test]
    fn commandes_d_un_test() {
        let Some(Command::Test(r)) = parse("/slump +d!") else {
            panic!()
        };
        assert_eq!(
            (r.outcome, r.side, r.reproduces_pain),
            (Outcome::Positive, Side::Right, true)
        );

        let Some(Command::Test(r)) = parse("/lasègue +d à 40°") else {
            panic!()
        };
        assert_eq!(
            (r.test.as_str(), r.side, r.note.as_str()),
            ("slr", Side::Right, "à 40°")
        );
        let Some(Command::Test(r)) = parse("/spurling -") else {
            panic!()
        };
        assert_eq!((r.outcome, r.side), (Outcome::Negative, Side::None));
        let Some(Command::Test(r)) = parse("/SLR ?") else {
            panic!()
        };
        assert_eq!((r.test.as_str(), r.outcome), ("slr", Outcome::Inconclusive));
        // Test axial : le côté est ignoré.
        let Some(Command::Test(r)) = parse("/sacral-thrust +d") else {
            panic!()
        };
        assert_eq!(r.side, Side::None);
    }

    #[test]
    fn commande_d_un_groupe() {
        let c = parse("/laslett +-+.").unwrap();
        let Command::Group(h, signs) = &c else {
            panic!()
        };
        assert_eq!(h.code, "laslett");
        assert_eq!(
            signs,
            &[
                Some(Outcome::Positive),
                Some(Outcome::Negative),
                Some(Outcome::Positive),
                None,
                None
            ]
        );
        // Plus de signes que de tests : refusé.
        assert_eq!(parse("/laslett ++++++"), None);
    }

    #[test]
    fn commandes_incompletes_ou_illisibles() {
        assert_eq!(parse("/slump"), None);
        assert_eq!(parse("/zzz +"), None);
        assert_eq!(parse("/slump +dx"), None);
        assert_eq!(parse("slump +"), None);
    }
}
