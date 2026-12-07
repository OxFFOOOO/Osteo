//! Les conclusions : probabilité après tests (a priori × rapports de
//! vraisemblance) et règles de groupe (au moins k positifs).
//!
//! Le produit des rapports de vraisemblance suppose des tests indépendants,
//! ce qui est faux en pratique : les pourcentages sont toujours affichés
//! arrondis, précédés de « ≈ » et accompagnés de « indicatif ».

use super::catalogue::{self, Hypothesis, HypothesisKind};
use super::{ClinicalExam, Outcome, Side};

/// Seuil « probable » (FR-012).
pub const LIKELY_FROM: f64 = 0.60;
/// Seuil « peu probable » (FR-012).
pub const UNLIKELY_UNTIL: f64 = 0.15;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Aucun test de l'hypothèse noté.
    ToTest,
    /// Règle de groupe : seuil encore atteignable, pas encore atteint.
    ToComplete,
    Uncertain,
    /// Probable, ou le libellé « oui » de la règle (« radiographie indiquée »).
    Likely,
    /// Peu probable, ou le libellé « non » de la règle.
    Unlikely,
}

/// La conclusion d'une hypothèse, prête à afficher.
#[derive(Debug, Clone, PartialEq)]
pub struct Conclusion {
    pub hypothesis: &'static Hypothesis,
    pub verdict: Verdict,
    /// Le verdict en toutes lettres.
    pub label: &'static str,
    /// « a priori 30 % → ≈ 68 % · indicatif », « 1 positif sur 2 testés · seuil : 2 sur 4 ».
    pub detail: String,
    /// Remplissage de la barre, de 0 à 1.
    pub fill: f32,
    /// Probabilité après tests (hypothèses par probabilité seulement).
    pub probability: Option<f64>,
    /// A priori utilisé, de 0 à 1 (hypothèses par probabilité seulement).
    pub prior: Option<f64>,
}

/// L'a priori en vigueur : celui de la consultation, sinon le catalogue.
pub fn prior(exam: &ClinicalExam, h: &Hypothesis) -> Option<f64> {
    let HypothesisKind::Probability { prior } = h.kind else {
        return None;
    };
    Some(
        exam.priors
            .get(h.code)
            .map(|p| f64::from(*p) / 100.0)
            .unwrap_or(prior),
    )
}

/// Applique un résultat à une probabilité.
fn update(p: f64, test: &str, outcome: Outcome) -> f64 {
    let Some(acc) = catalogue::test(test).and_then(|t| t.accuracy) else {
        return p;
    };
    let lr = match outcome {
        Outcome::Positive => acc.lr_pos(),
        Outcome::Negative => acc.lr_neg(),
        Outcome::Inconclusive => return p,
    };
    let odds = p / (1.0 - p) * lr;
    odds / (1.0 + odds)
}

/// Probabilité après les tests notés de l'hypothèse.
pub fn post_probability(exam: &ClinicalExam, h: &Hypothesis, prior: f64) -> f64 {
    h.tests
        .iter()
        .fold(prior, |p, test| match exam.effective(test) {
            Some(outcome) => update(p, test, outcome),
            None => p,
        })
}

/// Verdict d'une probabilité (FR-012).
pub fn verdict(p: f64) -> Verdict {
    if p >= LIKELY_FROM {
        Verdict::Likely
    } else if p <= UNLIKELY_UNTIL {
        Verdict::Unlikely
    } else {
        Verdict::Uncertain
    }
}

/// « ≈ 68 % », « < 5 % », « > 95 % » (FR-014).
pub fn format_pct(p: f64) -> String {
    let pct = (p * 100.0).round();
    if pct < 5.0 {
        "< 5 %".into()
    } else if pct > 95.0 {
        "> 95 %".into()
    } else {
        format!("≈ {pct:.0} %")
    }
}

fn plural(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n > 1 { "s" } else { "" })
}

/// La conclusion d'une hypothèse.
pub fn conclude(exam: &ClinicalExam, h: &'static Hypothesis) -> Conclusion {
    let noted = h
        .tests
        .iter()
        .filter(|t| exam.effective(t).is_some())
        .count();
    match h.kind {
        HypothesisKind::Probability { .. } => {
            let prior = prior(exam, h).unwrap_or(0.3);
            let start = format!("a priori {:.0} %", prior * 100.0);
            if noted == 0 {
                return Conclusion {
                    hypothesis: h,
                    verdict: Verdict::ToTest,
                    label: "à tester",
                    detail: start,
                    fill: prior as f32,
                    probability: None,
                    prior: Some(prior),
                };
            }
            let p = post_probability(exam, h, prior);
            let v = verdict(p);
            Conclusion {
                hypothesis: h,
                verdict: v,
                label: match v {
                    Verdict::Likely => "probable",
                    Verdict::Unlikely => "peu probable",
                    _ => "incertain",
                },
                detail: format!("{start} → {} · indicatif", format_pct(p)),
                fill: p as f32,
                probability: Some(p),
                prior: Some(prior),
            }
        }
        HypothesisKind::AtLeast {
            k,
            labels,
            per_side,
            ..
        } => {
            let k = usize::from(k);
            let n = h.items();
            let (positives, noted) = rule_items(exam, h.tests, per_side);
            let left = n - noted;
            let (verdict, label) = if noted == 0 {
                (Verdict::ToTest, "à tester")
            } else if positives >= k {
                (Verdict::Likely, labels.yes)
            } else if positives + left < k {
                (Verdict::Unlikely, labels.no)
            } else {
                (Verdict::ToComplete, "à compléter")
            };
            Conclusion {
                hypothesis: h,
                verdict,
                label,
                detail: format!(
                    "{} sur {} · seuil : {k} sur {n}",
                    plural(positives, "positif"),
                    plural(noted, "testé"),
                ),
                fill: positives as f32 / n as f32,
                probability: None,
                prior: None,
            }
        }
    }
}

/// Éléments positifs et éléments notés d'une règle de groupe. Un test de
/// `per_side` compte pour deux éléments (D et G) ; « non concluant » ne
/// compte pas comme noté.
fn rule_items(exam: &ClinicalExam, tests: &[&str], per_side: &[&str]) -> (usize, usize) {
    let mut positives = 0;
    let mut noted = 0;
    let mut count = |o: Option<Outcome>| match o {
        Some(Outcome::Positive) => {
            positives += 1;
            noted += 1;
        }
        Some(Outcome::Negative) => noted += 1,
        _ => {}
    };
    for test in tests {
        if per_side.contains(test) {
            for side in [Side::Right, Side::Left] {
                // « D et G » vaut pour chaque côté ; sans côté : un seul élément.
                let o = exam
                    .results_of(test)
                    .find(|r| {
                        r.side == side
                            || r.side == Side::Both
                            || (side == Side::Right && r.side == Side::None)
                    })
                    .map(|r| r.outcome);
                count(o);
            }
        } else {
            count(exam.effective(test));
        }
    }
    (positives, noted)
}

/// Les hypothèses à afficher : celles des régions cochées (dans leur
/// ordre) et celles ajoutées à la main, sauf les retirées.
pub fn hypotheses(exam: &ClinicalExam) -> Vec<&'static Hypothesis> {
    let mut out: Vec<&'static Hypothesis> = Vec::new();
    for region in &exam.regions {
        out.extend(catalogue::hypotheses_of(region));
    }
    for code in &exam.added {
        if let Some(h) = catalogue::hypothesis(code)
            && !out.iter().any(|o| o.code == h.code)
        {
            out.push(h);
        }
    }
    out.retain(|h| !exam.dismissed.iter().any(|d| d == h.code));
    out
}

/// Les conclusions de toutes les hypothèses affichées.
pub fn conclusions(exam: &ClinicalExam) -> Vec<Conclusion> {
    hypotheses(exam)
        .into_iter()
        .map(|h| conclude(exam, h))
        .collect()
}

/// Le test non noté qui ferait le plus bouger la probabilité (FR-016).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NextBest {
    pub test: &'static str,
    pub if_positive: f64,
    pub if_negative: f64,
}

pub fn next_best(exam: &ClinicalExam, h: &Hypothesis) -> Option<NextBest> {
    let prior = prior(exam, h)?;
    let p = post_probability(exam, h, prior);
    let mut best: Option<(f64, NextBest)> = None;
    for test in h.tests {
        if exam.effective(test).is_some() {
            continue;
        }
        let pos = update(p, test, Outcome::Positive);
        let neg = update(p, test, Outcome::Negative);
        let gain = (pos - p).abs().max((neg - p).abs());
        // Strictement meilleur : à égalité, l'ordre du catalogue l'emporte.
        if best.is_none_or(|(g, _)| gain > g) {
            best = Some((
                gain,
                NextBest {
                    test,
                    if_positive: pos,
                    if_negative: neg,
                },
            ));
        }
    }
    best.map(|(_, b)| b)
}

/// Ce qu'un résultat changerait à l'hypothèse, depuis son état actuel
/// (fiche d'un test) : (si positif, si négatif).
pub fn effect_of(exam: &ClinicalExam, h: &Hypothesis, test: &str) -> Option<(f64, f64, f64)> {
    let prior = prior(exam, h)?;
    // L'état actuel sans ce test.
    let mut without = exam.clone();
    without.clear(test);
    let p = post_probability(&without, h, prior);
    Some((
        p,
        update(p, test, Outcome::Positive),
        update(p, test, Outcome::Negative),
    ))
}

#[cfg(test)]
mod tests {
    use super::super::Side;
    use super::*;

    fn hyp(code: &str) -> &'static Hypothesis {
        catalogue::hypothesis(code).unwrap()
    }

    /// Le calcul fait à la main, pour comparer.
    fn by_hand(prior: f64, lrs: &[f64]) -> f64 {
        let odds = prior / (1.0 - prior) * lrs.iter().product::<f64>();
        odds / (1.0 + odds)
    }

    fn lumbar(results: &[(&str, Outcome)]) -> ClinicalExam {
        let mut exam = ClinicalExam::default();
        exam.toggle_region("lombaire");
        for (t, o) in results {
            exam.record(t, *o, Side::Right);
        }
        exam
    }

    #[test]
    fn exemple_68_pour_cent() {
        use Outcome::*;
        let exam = lumbar(&[("slump", Positive), ("slr", Positive), ("cslr", Negative)]);
        let expected = by_hand(0.30, &[0.84 / 0.17, 0.91 / 0.74, 0.71 / 0.88]);
        let c = conclude(&exam, hyp("radiculopathie-lombaire"));
        let p = c.probability.unwrap();
        assert!((p - expected).abs() < 1e-9);
        assert_eq!(format_pct(p), "≈ 68 %");
        assert_eq!(c.verdict, Verdict::Likely);
        assert_eq!(c.label, "probable");
        assert_eq!(c.detail, "a priori 30 % → ≈ 68 % · indicatif");
    }

    #[test]
    fn exemples_8_72_86_pour_cent() {
        use Outcome::*;
        let h = hyp("radiculopathie-lombaire");
        let neg = lumbar(&[("slump", Negative)]);
        assert_eq!(format_pct(post_probability(&neg, h, 0.3)), "≈ 8 %");
        assert_eq!(conclude(&neg, h).verdict, Verdict::Unlikely);
        let two = lumbar(&[("slump", Positive), ("slr", Positive)]);
        assert_eq!(format_pct(post_probability(&two, h, 0.3)), "≈ 72 %");
        let next = next_best(&two, h).unwrap();
        assert_eq!(next.test, "cslr");
        assert_eq!(format_pct(next.if_positive), "≈ 86 %");
        assert_eq!(format_pct(next.if_negative), "≈ 68 %");
    }

    #[test]
    fn a_tester_puis_a_priori_modifie() {
        let mut exam = lumbar(&[]);
        let h = hyp("radiculopathie-lombaire");
        let c = conclude(&exam, h);
        assert_eq!(c.verdict, Verdict::ToTest);
        assert_eq!(c.detail, "a priori 30 %");
        exam.set_prior(h.code, 50);
        exam.record("slr", Outcome::Positive, Side::None);
        let c = conclude(&exam, h);
        assert!((c.probability.unwrap() - by_hand(0.5, &[0.91 / 0.74])).abs() < 1e-9);
        assert_eq!(c.verdict, Verdict::Uncertain);
        assert_eq!(c.detail, "a priori 50 % → ≈ 55 % · indicatif");
    }

    #[test]
    fn non_concluant_et_cote_positif() {
        let h = hyp("radiculopathie-lombaire");
        let mut exam = lumbar(&[]);
        exam.record("slump", Outcome::Inconclusive, Side::None);
        assert_eq!(conclude(&exam, h).verdict, Verdict::ToTest);
        exam.record("slump", Outcome::Negative, Side::Left);
        exam.record("slump", Outcome::Positive, Side::Right);
        let p = post_probability(&exam, h, 0.3);
        assert!((p - by_hand(0.3, &[0.84 / 0.17])).abs() < 1e-9);
    }

    #[test]
    fn bornes_d_affichage() {
        assert_eq!(format_pct(0.001), "< 5 %");
        assert_eq!(format_pct(0.999), "> 95 %");
        assert_eq!(format_pct(0.05), "≈ 5 %");
    }

    #[test]
    fn regle_de_laslett() {
        use Outcome::*;
        let h = hyp("laslett");
        let mut exam = ClinicalExam::default();
        exam.toggle_region("sacro-iliaque");
        assert_eq!(conclude(&exam, h).verdict, Verdict::ToTest);
        exam.record("thigh-thrust", Positive, Side::Right);
        exam.record("si-distraction", Negative, Side::None);
        let c = conclude(&exam, h);
        assert_eq!(c.verdict, Verdict::ToComplete);
        assert_eq!(c.detail, "1 positif sur 2 testés · seuil : 3 sur 6");
        // Gaenslen D et G : deux provocations.
        exam.record("gaenslen", Positive, Side::Right);
        assert_eq!(conclude(&exam, h).verdict, Verdict::ToComplete);
        exam.record("gaenslen", Positive, Side::Left);
        let c = conclude(&exam, h);
        assert_eq!(c.verdict, Verdict::Likely);
        assert_eq!(c.detail, "3 positifs sur 4 testés · seuil : 3 sur 6");

        // Seuil devenu inatteignable : 4 négatifs, 2 restants.
        let mut exam = ClinicalExam::default();
        for t in ["si-distraction", "si-compression", "sacral-thrust"] {
            exam.record(t, Negative, Side::None);
        }
        assert_eq!(conclude(&exam, h).verdict, Verdict::ToComplete);
        exam.record("thigh-thrust", Negative, Side::Right);
        let c = conclude(&exam, h);
        assert_eq!(c.verdict, Verdict::Unlikely);
        assert_eq!(c.label, "peu probable");
        // « D et G » compte deux éléments.
        let mut exam = ClinicalExam::default();
        exam.record("gaenslen", Positive, Side::Both);
        exam.record("thigh-thrust", Positive, Side::Right);
        assert_eq!(conclude(&exam, h).verdict, Verdict::Likely);
    }

    #[test]
    fn regle_d_ottawa() {
        let h = hyp("ottawa");
        let mut exam = ClinicalExam::default();
        exam.record("ottawa-lat", Outcome::Positive, Side::Right);
        assert_eq!(conclude(&exam, h).label, "radiographie indiquée");
        let mut exam = ClinicalExam::default();
        for t in h.tests {
            exam.record(t, Outcome::Negative, Side::Right);
        }
        assert_eq!(conclude(&exam, h).label, "fracture très peu probable");
    }

    #[test]
    fn hypotheses_affichees() {
        let mut exam = ClinicalExam::default();
        exam.toggle_region("genou");
        exam.added.push("vppb".into());
        let codes: Vec<_> = hypotheses(&exam).iter().map(|h| h.code).collect();
        assert_eq!(codes, ["lca", "menisque", "ottawa-genou", "vppb"]);
        exam.dismissed.push("lca".into());
        let codes: Vec<_> = conclusions(&exam)
            .iter()
            .map(|c| c.hypothesis.code)
            .collect();
        assert_eq!(codes, ["menisque", "ottawa-genou", "vppb"]);
    }

    #[test]
    fn effet_d_un_test() {
        let exam = lumbar(&[]);
        let (p, pos, neg) = effect_of(&exam, hyp("radiculopathie-lombaire"), "slump").unwrap();
        assert_eq!(format_pct(p), "≈ 30 %");
        assert_eq!(format_pct(pos), "≈ 68 %");
        assert_eq!(format_pct(neg), "≈ 8 %");
        assert!(effect_of(&exam, hyp("laslett"), "thigh-thrust").is_none());
    }
}
