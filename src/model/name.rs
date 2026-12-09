//! L'écriture des noms de personnes, à la française.
//!
//! Usage administratif (état civil, listes, documents officiels) :
//! - le **nom de famille** en capitales, accents compris : « LEFÈVRE » ;
//! - le **prénom** avec une majuscule au début de chaque élément :
//!   « Jean-Pierre », « Marie-Ève », « Anne Sophie ».
//!
//! Ces règles ne servent qu'à **afficher** : la base garde le nom tel qu'il a
//! été tapé (ou importé). Seules les factures figent le nom mis en forme au
//! moment de leur émission.

/// Nom de famille en capitales, accents conservés :
/// « lefèvre » → « LEFÈVRE », « de la tour » → « DE LA TOUR ».
/// (`to_uppercase` garde les accents ; « ß » devient « SS ».)
pub fn family(s: &str) -> String {
    s.trim().to_uppercase()
}

/// Prénom avec une majuscule au début de chaque élément :
/// « jean-pierre » → « Jean-Pierre », « MARIE-ÈVE » → « Marie-Ève ».
///
/// Seulement si le prénom a été tapé **tout en minuscules ou tout en
/// majuscules** : une casse mixte (« DeShawn », « McKenzie ») est un choix
/// volontaire, qu'on respecte tel quel.
pub fn given(s: &str) -> String {
    let s = s.trim();
    let has_lower = s.chars().any(char::is_lowercase);
    let has_upper = s.chars().any(char::is_uppercase);
    if has_lower && has_upper && !is_capitalized(s) {
        return s.to_string();
    }
    capitalize_parts(s)
}

/// Les éléments d'un prénom composé sont séparés par un trait d'union, une
/// espace ou une apostrophe (droite ou typographique).
fn is_separator(ch: char) -> bool {
    matches!(ch, '-' | ' ' | '\'' | '’')
}

/// Majuscule au début de chaque élément, minuscules ensuite.
fn capitalize_parts(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut start = true;
    for ch in s.chars() {
        if is_separator(ch) {
            out.push(ch);
            start = true;
        } else if start {
            // `to_uppercase` peut donner plusieurs caractères : on les ajoute tous.
            out.extend(ch.to_uppercase());
            start = false;
        } else {
            out.extend(ch.to_lowercase());
        }
    }
    out
}

/// Déjà écrit « à la française » (« Camille », « Jean-Pierre ») : on le
/// reconnaît pour ne pas le prendre pour une casse mixte volontaire.
fn is_capitalized(s: &str) -> bool {
    capitalize_parts(s) == s
}

/// Assemble deux morceaux avec une espace, sans espace en trop si l'un des
/// deux est vide.
fn join(first: String, second: String) -> String {
    match (first.is_empty(), second.is_empty()) {
        (true, _) => second,
        (_, true) => first,
        _ => format!("{first} {second}"),
    }
}

/// À l'écran (listes, recherche, dossier) : nom d'abord, « DUPONT Camille »,
/// dans l'ordre du tri.
pub fn screen(family_name: &str, given_name: &str) -> String {
    join(family(family_name), given(given_name))
}

/// Dans un document remis au patient (facture, e-mail) : prénom d'abord,
/// « Camille DUPONT ».
pub fn document(given_name: &str, family_name: &str) -> String {
    join(given(given_name), family(family_name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nom_en_capitales_accents_conserves() {
        assert_eq!(family("lefèvre"), "LEFÈVRE");
        assert_eq!(family("François"), "FRANÇOIS");
        assert_eq!(family("de la tour"), "DE LA TOUR");
        assert_eq!(family("d'almeida"), "D'ALMEIDA");
        assert_eq!(family("Strauß"), "STRAUSS");
        assert_eq!(family("  œuvray "), "ŒUVRAY");
    }

    #[test]
    fn prenom_tout_minuscules_ou_majuscules_corrige() {
        assert_eq!(given("jean-pierre"), "Jean-Pierre");
        assert_eq!(given("MARIE-ÈVE"), "Marie-Ève");
        assert_eq!(given("anne sophie"), "Anne Sophie");
        assert_eq!(given("élise"), "Élise");
        assert_eq!(given("o’neil"), "O’Neil");
        assert_eq!(given(" camille "), "Camille");
    }

    #[test]
    fn prenom_casse_mixte_garde() {
        assert_eq!(given("DeShawn"), "DeShawn");
        assert_eq!(given("McKenzie"), "McKenzie");
        assert_eq!(given("Camille"), "Camille");
        assert_eq!(given("Jean-Pierre"), "Jean-Pierre");
    }

    #[test]
    fn prenom_vide_reste_vide() {
        assert_eq!(given(""), "");
        assert_eq!(given("   "), "");
    }

    #[test]
    fn ordre_ecran_et_document() {
        assert_eq!(screen("dupont", "camille"), "DUPONT Camille");
        assert_eq!(document("camille", "dupont"), "Camille DUPONT");
        assert_eq!(screen("dupont", ""), "DUPONT");
        assert_eq!(document("", "dupont"), "DUPONT");
        assert_eq!(screen("", "camille"), "Camille");
        assert_eq!(screen("", ""), "");
    }
}
