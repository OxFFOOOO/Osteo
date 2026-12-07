//! Le bloc « Tests cliniques » de l'examen clinique (contrat `log-line.md`).
//!
//! Un test par ligne, rangés par zone, puis les conclusions :
//!
//! ```text
//! Tests cliniques :
//! Lombaire
//! • Lasègue : + D à 40°, − G
//! • Slump : + D (douleur reproduite)
//! Neuro membre inf.
//! • Force L5 (extension de l'hallux…) : 4/5 D
//! • autres éléments testés : normaux
//! → Radiculopathie lombaire : probable (≈ 68 %, indicatif)
//! ```
//!
//! Le bloc va de son titre à la première ligne vide. Osteo l'écrit et le
//! tient à jour tant que le praticien ne l'a ni modifié ni supprimé :
//! `ClinicalExam.written` retient la dernière version écrite.

use super::reasoning::{self, Verdict};
use super::{ClinicalExam, Side, TestResult, catalogue};

/// Le titre du bloc.
pub const HEADER: &str = "Tests cliniques :";
/// L'ancien format, sur une seule ligne (consultations déjà saisies) : il
/// est remplacé par le bloc à la prochaine écriture.
const LEGACY: &str = "Tests :";

/// Ordre d'écriture des côtés d'un test.
fn side_rank(side: Side) -> u8 {
    match side {
        Side::Right => 0,
        Side::Left => 1,
        Side::Both => 2,
        Side::None => 3,
    }
}

/// Un résultat d'un côté : « + D (douleur reproduite) à 40° ».
fn result_text(r: &TestResult) -> String {
    let mut s = r.outcome.sign().to_string();
    if r.side != Side::None {
        s.push(' ');
        s.push_str(r.side.label());
    }
    if r.reproduces_pain {
        s.push_str(" (douleur reproduite)");
    }
    if !r.note.is_empty() {
        s.push(' ');
        s.push_str(&r.note);
    }
    s
}

/// « • Lasègue : + D à 40°, − G ».
fn test_line(name: &str, results: &[&TestResult]) -> String {
    let mut sorted = results.to_vec();
    sorted.sort_by_key(|r| side_rank(r.side));
    let parts: Vec<String> = sorted.iter().map(|r| result_text(r)).collect();
    format!("• {name} : {}", parts.join(", "))
}

/// Les lignes d'une zone neurologique : chaque anomalie, puis le reste.
fn neuro_lines(results: &[&TestResult]) -> Vec<String> {
    let mut lines = Vec::new();
    let mut normal = 0;
    for r in results {
        let (Some(t), Some(g)) = (catalogue::test(&r.test), r.grade()) else {
            continue;
        };
        if g.normal {
            normal += 1;
        } else {
            lines.push(
                format!(
                    "• {} ({}) : {} {}",
                    t.name,
                    t.detail,
                    g.long,
                    r.side.label()
                )
                .trim_end()
                .to_string(),
            );
        }
    }
    if normal > 0 {
        lines.push(if lines.is_empty() {
            format!(
                "• normal ({normal} élément{} testé{})",
                plural(normal),
                plural(normal)
            )
        } else {
            "• autres éléments testés : normaux".to_string()
        });
    }
    lines
}

fn plural(n: usize) -> &'static str {
    if n > 1 { "s" } else { "" }
}

/// Le bloc à écrire ; `None` quand aucun test n'est noté.
pub fn line(exam: &ClinicalExam) -> Option<String> {
    if exam.results.is_empty() {
        return None;
    }
    let mut out = vec![HEADER.to_string()];
    for region in &catalogue::REGIONS {
        let mut lines = Vec::new();
        let tests: Vec<_> = catalogue::tests_of(region.code).collect();
        if tests.iter().any(|t| t.is_graded()) {
            // Dans l'ordre du tableau : racine par racine.
            let results: Vec<&TestResult> = tests
                .iter()
                .flat_map(|t| {
                    let mut rs: Vec<&TestResult> = exam.results_of(t.code).collect();
                    rs.sort_by_key(|r| side_rank(r.side));
                    rs
                })
                .filter(|r| catalogue::test(&r.test).is_some_and(|t| t.is_graded()))
                .collect();
            lines.extend(neuro_lines(&results));
        }
        for t in tests.iter().filter(|t| !t.is_graded()) {
            let results: Vec<&TestResult> = exam.results_of(t.code).collect();
            if !results.is_empty() {
                lines.push(test_line(t.name, &results));
            }
        }
        if !lines.is_empty() {
            out.push(region.label.to_string());
            out.extend(lines);
        }
    }
    // Les tests qui ne sont plus au catalogue, sous leur code.
    let mut unknown: Vec<&str> = Vec::new();
    for r in &exam.results {
        if catalogue::test(&r.test).is_none() && !unknown.contains(&r.test.as_str()) {
            unknown.push(&r.test);
        }
    }
    if !unknown.is_empty() {
        out.push("Autres".to_string());
        for code in unknown {
            let results: Vec<&TestResult> = exam.results_of(code).collect();
            out.push(test_line(code, &results));
        }
    }
    for c in reasoning::conclusions(exam)
        .into_iter()
        .filter(|c| c.verdict != Verdict::ToTest)
    {
        out.push(match c.probability {
            Some(p) => format!(
                "→ {} : {} ({}, indicatif)",
                c.hypothesis.name,
                c.label,
                reasoning::format_pct(p)
            ),
            None => format!("→ {} : {}", c.hypothesis.name, c.label),
        });
    }
    Some(out.join("\n"))
}

/// Les lignes du bloc dans le texte : (début, fin exclue). Le dernier bloc
/// trouvé ; l'ancien format tient sur une ligne.
fn block_range(lines: &[&str]) -> Option<(usize, usize)> {
    let i = lines.iter().rposition(|l| {
        let l = l.trim();
        l == HEADER || l.starts_with(LEGACY)
    })?;
    if lines[i].trim() != HEADER {
        return Some((i, i + 1));
    }
    let end = lines[i + 1..]
        .iter()
        .position(|l| l.trim().is_empty())
        .map_or(lines.len(), |j| i + 1 + j);
    Some((i, end))
}

/// Le bloc présent dans le texte de l'examen, s'il y en a un.
pub fn current(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let (a, b) = block_range(&lines)?;
    Some(lines[a..b].join("\n"))
}

/// Ce qu'il faut faire du texte de l'examen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Write {
    /// Ajouter le bloc à la fin.
    Insert(String),
    /// Remplacer le bloc présent.
    Replace(String),
    /// Retirer le bloc (plus aucun test noté).
    Remove,
    /// Ne rien faire. `manual` : le bloc a été modifié ou supprimé à la
    /// main et diffère de ce qu'Osteo écrirait (le bouton est proposé).
    Leave { manual: bool },
}

/// La décision d'écriture (règles de `log-line.md`).
pub fn decide(text: &str, exam: &ClinicalExam) -> Write {
    let wanted = line(exam);
    let present = current(text);
    let written = exam.written.as_deref();
    match (present.as_deref(), written) {
        // Jamais écrit : on l'ajoute (s'il y a quelque chose à écrire).
        (None, None) => match wanted {
            Some(l) => Write::Insert(l),
            None => Write::Leave { manual: false },
        },
        // Écrit puis supprimé par le praticien : on n'y touche plus.
        (None, Some(_)) => Write::Leave {
            manual: wanted.is_some(),
        },
        (Some(p), Some(w)) if p.trim() == w.trim() => match wanted {
            Some(l) if l == w => Write::Leave { manual: false },
            Some(l) => Write::Replace(l),
            None => Write::Remove,
        },
        // Présent mais différent de ce qu'Osteo a écrit (ou écrit à la
        // main) : modifié à la main.
        (Some(p), _) => Write::Leave {
            manual: wanted.as_deref().is_some_and(|l| l != p.trim()),
        },
    }
}

/// Écrit le bloc de force (bouton « Mettre à jour le texte des tests ») :
/// remplace le bloc présent ou l'ajoute.
pub fn force(text: &str, exam: &ClinicalExam) -> Write {
    match (line(exam), current(text)) {
        (Some(l), Some(_)) => Write::Replace(l),
        (Some(l), None) => Write::Insert(l),
        (None, Some(_)) => Write::Remove,
        (None, None) => Write::Leave { manual: false },
    }
}

/// Applique une décision au texte ; renvoie le nouveau texte et le bloc
/// désormais écrit par Osteo (à ranger dans `written`), ou `None` si rien
/// ne change.
pub fn apply(text: &str, write: &Write) -> Option<(String, Option<String>)> {
    let lines: Vec<&str> = text.lines().collect();
    match write {
        Write::Leave { .. } => None,
        Write::Insert(block) => {
            let body = text.trim_end();
            let out = if body.is_empty() {
                block.clone()
            } else {
                // Une ligne vide avant : le bloc se lit à part.
                format!("{body}\n\n{block}")
            };
            Some((out, Some(block.clone())))
        }
        Write::Replace(block) => {
            let (a, b) = block_range(&lines)?;
            let mut out: Vec<&str> = lines[..a].to_vec();
            out.extend(block.lines());
            out.extend(&lines[b..]);
            Some((out.join("\n"), Some(block.clone())))
        }
        Write::Remove => {
            let (a, b) = block_range(&lines)?;
            let mut out: Vec<&str> = lines[..a].to_vec();
            out.extend(&lines[b..]);
            Some((out.join("\n").trim_end().to_string(), None))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Outcome, TestResult};
    use super::*;

    fn exam() -> ClinicalExam {
        let mut e = ClinicalExam::default();
        e.toggle_region("lombaire");
        e
    }

    /// Simule l'éditeur : décide, applique, retient `written`.
    fn step(text: &str, e: &mut ClinicalExam) -> (String, Write) {
        let w = decide(text, e);
        match apply(text, &w) {
            Some((t, written)) => {
                e.written = written;
                (t, w)
            }
            None => (text.to_string(), w),
        }
    }

    #[test]
    fn un_test_par_ligne_range_par_zone() {
        let mut e = exam();
        assert_eq!(line(&e), None);
        let mut slump = TestResult::new("slump", Outcome::Positive, Side::Right);
        slump.reproduces_pain = true;
        e.put(slump);
        e.record("slr", Outcome::Negative, Side::Left);
        let mut slr = TestResult::new("slr", Outcome::Positive, Side::Right);
        slr.note = "à 40°".into();
        e.put(slr);
        e.record("cslr", Outcome::Negative, Side::None);
        e.record("si-distraction", Outcome::Positive, Side::None);
        assert_eq!(
            line(&e).unwrap(),
            "Tests cliniques :\n\
             Lombaire\n\
             • Lasègue : + D à 40°, − G\n\
             • Lasègue croisé : −\n\
             • Slump : + D (douleur reproduite)\n\
             Sacro-iliaque\n\
             • Distraction : +\n\
             → Radiculopathie lombaire : probable (≈ 68 %, indicatif)"
        );
    }

    #[test]
    fn examen_neurologique_ligne_par_ligne() {
        let mut e = ClinicalExam::default();
        // Force L5 : 4 à droite, 5 à gauche ; achilléen diminué à gauche.
        e.cycle_grade("l5-force", Side::Right);
        e.cycle_grade("l5-force", Side::Right);
        e.cycle_grade("l5-force", Side::Left);
        e.cycle_grade("s1-ach", Side::Left);
        e.cycle_grade("s1-ach", Side::Left);
        assert_eq!(
            line(&e).unwrap(),
            "Tests cliniques :\n\
             Neuro membre inf.\n\
             • Force L5 (extension de l'hallux, marche sur les talons) : 4/5 D\n\
             • Achilléen (S1) (réflexe achilléen) : diminué G\n\
             • autres éléments testés : normaux"
        );
        let mut e = ClinicalExam::default();
        e.cycle_grade("c6-sens", Side::Right);
        e.cycle_grade("c6-sens", Side::Left);
        assert_eq!(
            line(&e).unwrap(),
            "Tests cliniques :\nNeuro membre sup.\n• normal (2 éléments testés)"
        );
    }

    #[test]
    fn test_retire_du_catalogue_sous_son_code() {
        let mut e = ClinicalExam::default();
        e.record("patellar", Outcome::Positive, Side::Right);
        assert_eq!(
            line(&e).unwrap(),
            "Tests cliniques :\nAutres\n• patellar : + D"
        );
    }

    #[test]
    fn ajout_puis_remplacement_sans_toucher_au_reste() {
        let mut e = exam();
        let text = "Flexion limitée.\nContracture à droite.";
        e.record("slump", Outcome::Positive, Side::Right);
        let (text, w) = step(text, &mut e);
        assert!(matches!(w, Write::Insert(_)));
        assert_eq!(
            text,
            "Flexion limitée.\nContracture à droite.\n\nTests cliniques :\nLombaire\n• Slump : + D\n\
             → Radiculopathie lombaire : probable (≈ 68 %, indicatif)"
        );
        // Le praticien écrit après le bloc, séparé par une ligne vide.
        let text = format!("{text}\n\nÀ revoir dans 15 jours.");
        e.record("slr", Outcome::Positive, Side::Right);
        let (text, w) = step(&text, &mut e);
        assert!(matches!(w, Write::Replace(_)));
        assert!(text.starts_with("Flexion limitée.\nContracture à droite.\n\nTests cliniques :\nLombaire\n• Lasègue : + D\n• Slump : + D\n"));
        assert!(text.ends_with("\n\nÀ revoir dans 15 jours."));
    }

    #[test]
    fn ancien_format_remplace() {
        let mut e = exam();
        e.record("slump", Outcome::Positive, Side::Right);
        let old =
            "Avant.\nTests : Slump + D. → Radiculopathie lombaire : probable (≈ 68 %, indicatif).";
        e.written = Some(old.lines().nth(1).unwrap().to_string());
        let (text, w) = step(old, &mut e);
        assert!(matches!(w, Write::Replace(_)));
        assert!(text.starts_with("Avant.\nTests cliniques :\nLombaire\n• Slump : + D"));
    }

    #[test]
    fn bloc_modifie_a_la_main_respecte() {
        let mut e = exam();
        e.record("slump", Outcome::Positive, Side::Right);
        let (text, _) = step("", &mut e);
        let edited = text.replace("• Slump : + D", "• Slump : + D net");
        e.record("slr", Outcome::Negative, Side::Right);
        let (after, w) = step(&edited, &mut e);
        assert_eq!(w, Write::Leave { manual: true });
        assert_eq!(after, edited);
        // Le bouton réécrit.
        let (forced, written) = apply(&after, &force(&after, &e)).unwrap();
        assert!(forced.contains("• Lasègue : − D"));
        assert_eq!(written, current(&forced));
    }

    #[test]
    fn bloc_supprime_a_la_main_respecte() {
        let mut e = exam();
        e.record("slump", Outcome::Positive, Side::Right);
        let _ = step("Avant.", &mut e);
        e.record("slr", Outcome::Negative, Side::Right);
        let (after, w) = step("Avant.", &mut e);
        assert_eq!(w, Write::Leave { manual: true });
        assert_eq!(after, "Avant.");
    }

    #[test]
    fn retire_quand_plus_aucun_test() {
        let mut e = exam();
        e.record("slump", Outcome::Positive, Side::Right);
        let (text, _) = step("Avant.", &mut e);
        e.clear("slump");
        let (text, w) = step(&text, &mut e);
        assert_eq!(w, Write::Remove);
        assert_eq!(text, "Avant.");
        assert_eq!(e.written, None);
        assert_eq!(decide(&text, &e), Write::Leave { manual: false });
    }

    #[test]
    fn titre_tape_a_la_main_avant_tout() {
        let mut e = exam();
        e.record("slump", Outcome::Positive, Side::Right);
        let text = "Tests cliniques :\nà faire la prochaine fois";
        assert_eq!(decide(text, &e), Write::Leave { manual: true });
    }
}
