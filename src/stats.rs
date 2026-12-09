//! Les statistiques du tableau de bord.
//!
//! Ce module ne connaît ni Iced ni la base : il reçoit des listes
//! (consultations résumées, factures, patients) et renvoie des chiffres.
//! C'est ce qui le rend facile à tester : on fabrique des données à la main,
//! on appelle `compute`, on vérifie le résultat.
//!
//! Le périmètre est celui du **praticien connecté** : ses consultations et
//! ses factures, tous cabinets confondus.

use std::collections::{HashMap, HashSet};

use chrono::{Datelike, Days, Months, NaiveDate, NaiveDateTime, Timelike};

use crate::model::consultation::{Kind, Visit};
use crate::model::invoice::PaymentMethod;
use crate::model::patient::{Sex, age_on};
use crate::model::text::fold;
use crate::model::{Amount, Invoice, Patient};

pub(crate) const MONTHS: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];
const MONTHS_SHORT: [&str; 12] = [
    "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.",
    "déc.",
];
const WEEKDAYS: [&str; 7] = [
    "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche",
];
const WEEKDAYS_SHORT: [&str; 7] = ["lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."];

/// Tranches d'âge affichées (borne basse incluse).
const AGE_GROUPS: [(i32, &str); 5] = [
    (0, "0 – 2 ans"),
    (3, "3 – 17 ans"),
    (18, "18 – 39 ans"),
    (40, "40 – 64 ans"),
    (65, "65 ans et plus"),
];

/// La période observée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Period {
    Day,
    Week,
    #[default]
    Month,
    Year,
    AllTime,
}

impl Period {
    pub const ALL: [Period; 5] = [
        Period::Day,
        Period::Week,
        Period::Month,
        Period::Year,
        Period::AllTime,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Period::Day => "Jour",
            Period::Week => "Semaine",
            Period::Month => "Mois",
            Period::Year => "Année",
            Period::AllTime => "Depuis le début",
        }
    }

    /// Les dates couvertes : du premier jour inclus au dernier exclu.
    /// `None` pour « depuis le début » (aucune borne).
    pub fn range(self, anchor: NaiveDate) -> Option<(NaiveDate, NaiveDate)> {
        let start = self.start(anchor)?;
        Some((start, self.shift(start, 1)))
    }

    /// Premier jour de la période qui contient `anchor`.
    fn start(self, anchor: NaiveDate) -> Option<NaiveDate> {
        match self {
            Period::Day => Some(anchor),
            Period::Week => {
                Some(anchor - Days::new(anchor.weekday().num_days_from_monday().into()))
            }
            Period::Month => anchor.with_day(1),
            Period::Year => NaiveDate::from_ymd_opt(anchor.year(), 1, 1),
            Period::AllTime => None,
        }
    }

    /// Avance (`steps > 0`) ou recule de quelques périodes.
    ///
    /// On part du début de la période : reculer d'un mois depuis le 31 mars
    /// donnerait sinon un « 31 février » impossible.
    pub fn shift(self, anchor: NaiveDate, steps: i32) -> NaiveDate {
        let start = self.start(anchor).unwrap_or(anchor);
        let n = steps.unsigned_abs();
        let moved = match (self, steps >= 0) {
            (Period::Day, true) => start.checked_add_days(Days::new(n.into())),
            (Period::Day, false) => start.checked_sub_days(Days::new(n.into())),
            (Period::Week, true) => start.checked_add_days(Days::new(7 * u64::from(n))),
            (Period::Week, false) => start.checked_sub_days(Days::new(7 * u64::from(n))),
            (Period::Month, true) => start.checked_add_months(Months::new(n)),
            (Period::Month, false) => start.checked_sub_months(Months::new(n)),
            (Period::Year, true) => start.checked_add_months(Months::new(12 * n)),
            (Period::Year, false) => start.checked_sub_months(Months::new(12 * n)),
            (Period::AllTime, _) => None,
        };
        moved.unwrap_or(start)
    }

    /// Titre affiché : « Jeudi 27 novembre 2026 », « Novembre 2026 »…
    pub fn title(self, anchor: NaiveDate, today: NaiveDate) -> String {
        let Some((start, end)) = self.range(anchor) else {
            return "Depuis le début".into();
        };
        let last = end.pred_opt().unwrap_or(start);
        let month = |d: NaiveDate| MONTHS[d.month0() as usize];
        match self {
            Period::Day if start == today => format!("Aujourd'hui, {}", long_date(start)),
            Period::Day => capitalize(&long_date(start)),
            Period::Week if start.month() == last.month() => {
                format!(
                    "Semaine du {} au {} {} {}",
                    start.day(),
                    last.day(),
                    month(last),
                    last.year()
                )
            }
            Period::Week if start.year() == last.year() => {
                format!(
                    "Semaine du {} {} au {} {} {}",
                    start.day(),
                    month(start),
                    last.day(),
                    month(last),
                    last.year()
                )
            }
            Period::Week => format!("Semaine du {} au {}", short_date(start), short_date(last)),
            Period::Month => capitalize(&format!("{} {}", month(start), start.year())),
            _ => start.year().to_string(),
        }
    }
}

/// À quoi comparer la période affichée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Comparison {
    /// La même période un an plus tôt : neutralise les variations saisonnières.
    #[default]
    LastYear,
    /// La période juste avant.
    Previous,
    /// Une période choisie : un jour quelconque de celle-ci.
    Custom(NaiveDate),
}

impl Comparison {
    /// Le libellé du bouton, selon la vue : « Mois dernier » dit mieux que
    /// « Période précédente » ce qu'on compare.
    pub fn label(self, period: Period) -> &'static str {
        match (self, period) {
            (Comparison::LastYear, Period::Week) => "Même semaine l'an dernier",
            (Comparison::LastYear, Period::Month) => "Même mois l'an dernier",
            (Comparison::LastYear, _) => "L'an dernier",
            (Comparison::Previous, Period::Week) => "Semaine dernière",
            (Comparison::Previous, Period::Month) => "Mois dernier",
            (Comparison::Previous, _) => "Période précédente",
            (Comparison::Custom(_), _) => "Période au choix",
        }
    }

    /// Les choix proposés pour une vue. En vue Année, « l'année d'avant » et
    /// « la même année l'an dernier » sont la même chose : un seul bouton.
    pub fn choices(period: Period, custom: NaiveDate) -> Vec<Comparison> {
        match period {
            Period::Year => vec![Comparison::LastYear, Comparison::Custom(custom)],
            _ => vec![
                Comparison::LastYear,
                Comparison::Previous,
                Comparison::Custom(custom),
            ],
        }
    }

    pub fn is_custom(self) -> bool {
        matches!(self, Comparison::Custom(_))
    }
}

/// Un jour de la période à laquelle comparer celle qui contient `anchor`.
/// `None` en vue Jour et « depuis le début » : on n'y compare rien.
pub fn compare_anchor(
    period: Period,
    anchor: NaiveDate,
    comparison: Comparison,
) -> Option<NaiveDate> {
    if matches!(period, Period::Day | Period::AllTime) {
        return None;
    }
    Some(match comparison {
        Comparison::Previous => period.shift(anchor, -1),
        Comparison::Custom(date) => date,
        Comparison::LastYear if period == Period::Week => {
            // Même numéro de semaine ISO, l'année d'avant (la 52 si la 53
            // n'existe pas cette année-là).
            let week = anchor.iso_week();
            let monday = chrono::Weekday::Mon;
            NaiveDate::from_isoywd_opt(week.year() - 1, week.week(), monday)
                .or_else(|| NaiveDate::from_isoywd_opt(week.year() - 1, 52, monday))?
        }
        // `checked_sub_months` ramène un 29 février au 28.
        Comparison::LastYear => anchor.checked_sub_months(Months::new(12))?,
    })
}

/// Écart en pourcentage de `now` par rapport à `before`, arrondi à l'unité.
/// Calcul en entiers (des centimes pour l'argent), sans flottant. `None` si
/// la base est nulle : un pourcentage n'aurait pas de sens.
pub fn delta_percent(now: i64, before: i64) -> Option<i64> {
    if before == 0 {
        return None;
    }
    // Diviser par la valeur absolue garde le bon signe même si la base est
    // négative (plus d'avoirs que de factures).
    let numerator = (now - before) * 100;
    let base = before.abs();
    let rounded = (numerator.abs() + base / 2) / base;
    Some(if numerator < 0 { -rounded } else { rounded })
}

/// Une période proposée dans le menu « Période au choix ».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeriodChoice {
    /// Premier jour de la période.
    pub anchor: NaiveDate,
    pub label: String,
}

/// `pick_list` affiche ses options avec `Display`.
impl std::fmt::Display for PeriodChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// Les périodes de même nature auxquelles comparer : de la période en cours
/// à celle de la première activité, la plus récente d'abord, sans celle qui
/// contient `shown` (comparer une période à elle-même n'apprend rien). Ni
/// période future, ni période d'avant la première activité.
pub fn comparable_periods(
    period: Period,
    first_activity: Option<NaiveDate>,
    today: NaiveDate,
    shown: NaiveDate,
) -> Vec<PeriodChoice> {
    if matches!(period, Period::Day | Period::AllTime) {
        return Vec::new();
    }
    let (Some(current), Some(shown_start)) = (period.start(today), period.start(shown)) else {
        return Vec::new();
    };
    let oldest = first_activity
        .and_then(|d| period.start(d))
        .unwrap_or(current);
    let mut choices = Vec::new();
    let mut start = current;
    while start >= oldest {
        if start != shown_start {
            choices.push(PeriodChoice {
                anchor: start,
                label: period.title(start, today),
            });
        }
        let before = period.shift(start, -1);
        if before == start {
            break; // Date minimale atteinte : on ne boucle pas indéfiniment.
        }
        start = before;
    }
    choices
}

/// Le jour de la toute première consultation ou facture.
pub fn first_activity(visits: &[Visit], invoices: &[Invoice]) -> Option<NaiveDate> {
    let visits = visits.iter().map(|v| v.date.date());
    let invoices = invoices.iter().map(|i| i.date.date());
    visits.chain(invoices).min()
}

/// « jeudi 27 novembre 2026 ».
fn long_date(d: NaiveDate) -> String {
    format!(
        "{} {} {} {}",
        WEEKDAYS[d.weekday().num_days_from_monday() as usize],
        d.day(),
        MONTHS[d.month0() as usize],
        d.year()
    )
}

/// « 30 décembre 2026 ».
fn short_date(d: NaiveDate) -> String {
    format!("{} {} {}", d.day(), MONTHS[d.month0() as usize], d.year())
}

pub(crate) fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Une barre du graphique d'activité.
#[derive(Debug, Clone, PartialEq)]
pub struct Bar {
    pub label: String,
    pub count: usize,
}

/// Une ligne d'une répartition (motif, tarif, moyen de paiement…).
#[derive(Debug, Clone, PartialEq)]
pub struct Share {
    pub label: String,
    pub count: usize,
    /// Montant associé (tarifs, paiements) ; zéro sinon.
    pub amount: Amount,
}

/// Ce qui attend une action, quelle que soit la période affichée.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ToDo {
    /// Consultations pas encore clôturées.
    pub in_progress: usize,
    /// Consultations clôturées sans facture en vigueur.
    pub unbilled: usize,
    /// Le détail des deux listes ci-dessus, de la plus récente à la plus
    /// ancienne, pour pouvoir les ouvrir depuis le tableau de bord.
    pub in_progress_list: Vec<Pending>,
    pub unbilled_list: Vec<Pending>,
    /// Factures pas encore réglées : nombre et total.
    pub unpaid: usize,
    pub unpaid_total: Amount,
}

/// Une séance qui attend une action, avec le nom du patient.
#[derive(Debug, Clone, PartialEq)]
pub struct Pending {
    pub visit: Visit,
    pub patient: String,
}

/// Tous les chiffres d'une période.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stats {
    // Activité
    pub consultations: usize,
    /// Même chiffre sur la période de comparaison (`None` : pas de comparaison
    /// pour cette vue ; `Some(0)` : la période comparée n'a aucune activité).
    pub compared_consultations: Option<usize>,
    /// Jours où au moins une consultation a eu lieu.
    pub days_worked: usize,
    /// Par type de séance, dans l'ordre de `Kind::ALL`.
    pub by_kind: [usize; Kind::ALL.len()],
    pub chart: Vec<Bar>,

    // Patientèle
    pub patients_seen: usize,
    /// Patients dont c'est la toute première consultation avec ce praticien.
    pub new_patients: usize,
    pub average_age: Option<f64>,
    pub age_groups: Vec<Share>,
    pub women: usize,
    pub men: usize,
    pub non_binary: usize,
    pub sex_unknown: usize,

    // Motifs, du plus fréquent au moins fréquent.
    pub reasons: Vec<Share>,
    pub without_reason: usize,

    // Argent
    /// Chiffre d'affaires : factures moins avoirs datés de la période.
    pub revenue: Amount,
    pub compared_revenue: Option<Amount>,
    /// Encaissé : factures réglées pendant la période.
    pub cashed: Amount,
    pub compared_cashed: Option<Amount>,
    /// Factures émises pendant la période et toujours en vigueur.
    pub invoices: usize,
    pub by_payment: Vec<Share>,
    pub by_rate: Vec<Share>,

    pub todo: ToDo,
}

/// La date est-elle dans la période ? (`None` : toujours.)
fn within(range: Option<(NaiveDate, NaiveDate)>, date: NaiveDate) -> bool {
    range.is_none_or(|(start, end)| start <= date && date < end)
}

/// Une facture en vigueur : ni un avoir, ni annulée.
fn is_current(i: &Invoice) -> bool {
    !i.is_credit_note() && !i.is_cancelled()
}

/// Calcule les chiffres de la période qui contient `anchor`.
///
/// `compare_to` : un jour de la période à laquelle comparer (`None` : aucune
/// comparaison). `visits` et `invoices` sont ceux du praticien ; `patients`, tous les
/// patients (pour l'âge et le sexe).
// Huit entrées, toutes indépendantes : les regrouper dans une structure
// n'apporterait rien à cette fonction pure, appelée à un seul endroit.
#[allow(clippy::too_many_arguments)]
pub fn compute(
    period: Period,
    anchor: NaiveDate,
    today: NaiveDate,
    compare_to: Option<NaiveDate>,
    visits: &[Visit],
    invoices: &[Invoice],
    patients: &[Patient],
    // Les séances antérieures (import d'un autre logiciel) ne sont pas
    // comptées « à facturer ».
    unbilled_since: Option<NaiveDateTime>,
) -> Stats {
    let range = period.range(anchor);
    let compared = compare_to.and_then(|a| period.range(a));
    let in_period: Vec<&Visit> = visits
        .iter()
        .filter(|v| within(range, v.date.date()))
        .collect();

    let mut stats = Stats {
        consultations: in_period.len(),
        compared_consultations: compared.map(|p| {
            visits
                .iter()
                .filter(|v| within(Some(p), v.date.date()))
                .count()
        }),
        days_worked: in_period
            .iter()
            .map(|v| v.date.date())
            .collect::<HashSet<_>>()
            .len(),
        chart: chart(period, range, today, visits, &in_period),
        todo: todo(visits, invoices, patients, unbilled_since),
        ..Stats::default()
    };
    for v in &in_period {
        let i = Kind::ALL.iter().position(|k| *k == v.kind).unwrap_or(0);
        stats.by_kind[i] += 1;
    }

    patientele(&mut stats, range, today, visits, &in_period, patients);
    stats.reasons = reasons(&in_period);
    stats.without_reason = in_period
        .iter()
        .filter(|v| v.reason.trim().is_empty())
        .count();
    money(&mut stats, range, compared, invoices);
    stats
}

fn patientele(
    stats: &mut Stats,
    range: Option<(NaiveDate, NaiveDate)>,
    today: NaiveDate,
    visits: &[Visit],
    in_period: &[&Visit],
    patients: &[Patient],
) {
    // Première consultation de chaque patient (les visites sont triées par
    // date : la première rencontrée est la plus ancienne).
    let mut first: HashMap<i64, NaiveDate> = HashMap::new();
    for v in visits {
        first.entry(v.patient_id).or_insert(v.date.date());
    }

    let seen: HashSet<i64> = in_period.iter().map(|v| v.patient_id).collect();
    stats.patients_seen = seen.len();
    stats.new_patients = seen
        .iter()
        .filter(|id| first.get(id).is_some_and(|d| within(range, *d)))
        .count();

    // L'âge est pris à la fin de la période (ou aujourd'hui si elle n'est
    // pas finie) : un patient vu en 2020 avait l'âge de 2020.
    let on = range
        .and_then(|(_, end)| end.pred_opt())
        .map_or(today, |last| last.min(today));
    let by_id: HashMap<i64, &Patient> = patients.iter().filter_map(|p| Some((p.id?, p))).collect();
    let mut ages = Vec::new();
    let mut groups = [0usize; AGE_GROUPS.len()];
    for p in seen.iter().filter_map(|id| by_id.get(id)) {
        let age = age_on(p.birth_date, on).max(0);
        ages.push(age);
        // Dernière tranche dont la borne basse est atteinte.
        let g = AGE_GROUPS
            .iter()
            .rposition(|(min, _)| age >= *min)
            .unwrap_or(0);
        groups[g] += 1;
        match p.sex {
            Some(Sex::Female) => stats.women += 1,
            Some(Sex::Male) => stats.men += 1,
            Some(Sex::NonBinary) => stats.non_binary += 1,
            None => stats.sex_unknown += 1,
        }
    }
    if !ages.is_empty() {
        stats.average_age = Some(f64::from(ages.iter().sum::<i32>()) / ages.len() as f64);
    }
    stats.age_groups = AGE_GROUPS
        .iter()
        .zip(groups)
        .map(|((_, label), count)| Share {
            label: (*label).into(),
            count,
            amount: Amount(0),
        })
        .collect();
}

/// Les motifs regroupés, du plus fréquent au moins fréquent. Le libellé
/// affiché est l'écriture la plus souvent utilisée dans le groupe.
fn reasons(in_period: &[&Visit]) -> Vec<Share> {
    // Clé de regroupement → (écriture → nombre d'emplois).
    let mut groups: HashMap<String, HashMap<&str, usize>> = HashMap::new();
    for v in in_period {
        let reason = v.reason.trim();
        if !reason.is_empty() {
            *groups
                .entry(fold(reason))
                .or_default()
                .entry(reason)
                .or_default() += 1;
        }
    }
    let shares = groups
        .into_values()
        .map(|spellings| {
            let count = spellings.values().sum();
            // À égalité, celle qui a gardé ses accents l'emporte (« aiguë »
            // plutôt que « aigue »).
            let accents = |s: &str| s.chars().filter(|c| !c.is_ascii()).count();
            let best = spellings
                .into_iter()
                .max_by_key(|(spelling, n)| {
                    (
                        *n,
                        accents(spelling),
                        std::cmp::Reverse(spelling.len()),
                        *spelling,
                    )
                })
                .map(|(spelling, _)| spelling)
                .unwrap_or_default();
            Share {
                label: capitalize(best),
                count,
                amount: Amount(0),
            }
        })
        .collect();
    sorted(shares)
}

/// Tri par fréquence décroissante, puis par ordre alphabétique.
fn sorted(mut shares: Vec<Share>) -> Vec<Share> {
    shares.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.label.cmp(&b.label)));
    shares
}

fn money(
    stats: &mut Stats,
    range: Option<(NaiveDate, NaiveDate)>,
    compared: Option<(NaiveDate, NaiveDate)>,
    invoices: &[Invoice],
) {
    let revenue_in = |r| {
        invoices
            .iter()
            // Une facture remplacée (sans avoir) ne compte plus.
            .filter(|i| !i.is_replaced() && within(r, i.date.date()))
            .map(|i| i.amount)
            .sum()
    };
    stats.revenue = revenue_in(range);
    stats.compared_revenue = compared.map(|p| revenue_in(Some(p)));
    let cashed_in = |r| {
        invoices
            .iter()
            .filter(|i| is_current(i) && i.paid_on.is_some_and(|d| within(r, d)))
            .map(|i| i.amount)
            .sum()
    };
    stats.cashed = cashed_in(range);
    stats.compared_cashed = compared.map(|p| cashed_in(Some(p)));

    let issued: Vec<&Invoice> = invoices
        .iter()
        .filter(|i| is_current(i) && within(range, i.date.date()))
        .collect();
    stats.invoices = issued.len();

    let mut payments: Vec<Share> = Vec::new();
    for method in PaymentMethod::ALL {
        let paid: Vec<&&Invoice> = issued
            .iter()
            .filter(|i| i.paid_on.is_some() && i.payment_method == method)
            .collect();
        if !paid.is_empty() {
            payments.push(Share {
                label: method.label().into(),
                count: paid.len(),
                amount: paid.iter().map(|i| i.amount).sum(),
            });
        }
    }
    let unpaid: Vec<&&Invoice> = issued.iter().filter(|i| i.paid_on.is_none()).collect();
    if !unpaid.is_empty() {
        payments.push(Share {
            label: "Pas encore réglé".into(),
            count: unpaid.len(),
            amount: unpaid.iter().map(|i| i.amount).sum(),
        });
    }
    stats.by_payment = payments;

    let mut rates: HashMap<String, Share> = HashMap::new();
    for i in &issued {
        let name = i
            .snapshot
            .rate
            .clone()
            .unwrap_or_else(|| "Sans tarif".into());
        let share = rates.entry(name.clone()).or_insert(Share {
            label: name,
            count: 0,
            amount: Amount(0),
        });
        share.count += 1;
        share.amount = share.amount + i.amount;
    }
    stats.by_rate = sorted(rates.into_values().collect());
}

fn todo(
    visits: &[Visit],
    invoices: &[Invoice],
    patients: &[Patient],
    unbilled_since: Option<NaiveDateTime>,
) -> ToDo {
    let billed: HashSet<i64> = invoices
        .iter()
        .filter(|i| is_current(i))
        .filter_map(|i| i.consultation_id)
        .collect();
    let unpaid: Vec<&Invoice> = invoices
        .iter()
        .filter(|i| is_current(i) && i.paid_on.is_none())
        .collect();
    let names: HashMap<i64, String> = patients
        .iter()
        .filter_map(|p| Some((p.id?, p.display_name())))
        .collect();
    let list = |keep: &dyn Fn(&Visit) -> bool| -> Vec<Pending> {
        let mut list: Vec<Pending> = visits
            .iter()
            .filter(|v| keep(v))
            .map(|v| Pending {
                visit: v.clone(),
                patient: names.get(&v.patient_id).cloned().unwrap_or_default(),
            })
            .collect();
        // `Reverse` : la plus récente d'abord.
        list.sort_by_key(|p| std::cmp::Reverse(p.visit.date));
        list
    };
    let in_progress_list = list(&|v| !v.closed);
    // Une séance volontairement non facturée (motif saisi) n'est pas un oubli.
    let unbilled_list = list(&|v| {
        v.closed
            && !v.not_billed
            && !billed.contains(&v.id)
            && unbilled_since.is_none_or(|since| v.date >= since)
    });
    ToDo {
        in_progress: in_progress_list.len(),
        unbilled: unbilled_list.len(),
        in_progress_list,
        unbilled_list,
        unpaid: unpaid.len(),
        unpaid_total: unpaid.iter().map(|i| i.amount).sum(),
    }
}

/// Le graphique d'activité : une barre par heure (jour), par jour (semaine,
/// mois), par mois (année) ou par année (depuis le début).
fn chart(
    period: Period,
    range: Option<(NaiveDate, NaiveDate)>,
    today: NaiveDate,
    visits: &[Visit],
    in_period: &[&Visit],
) -> Vec<Bar> {
    let bar = |label: String, count: usize| Bar { label, count };
    let count_if = |f: &dyn Fn(&Visit) -> bool| in_period.iter().filter(|v| f(v)).count();

    match (period, range) {
        (Period::Day, _) => {
            // De 8 h à 19 h, élargi si des séances ont eu lieu plus tôt ou plus tard.
            let hours = in_period.iter().map(|v| v.date.hour());
            let first = hours.clone().min().unwrap_or(8).min(8);
            let last = hours.max().unwrap_or(19).max(19);
            (first..=last)
                .map(|h| bar(format!("{h} h"), count_if(&|v| v.date.hour() == h)))
                .collect()
        }
        (Period::Week | Period::Month, Some((start, end))) => start
            .iter_days()
            .take_while(|d| *d < end)
            .map(|d| {
                let label = if period == Period::Week {
                    format!(
                        "{} {}",
                        WEEKDAYS_SHORT[d.weekday().num_days_from_monday() as usize],
                        d.day()
                    )
                } else {
                    d.day().to_string()
                };
                bar(label, count_if(&|v| v.date.date() == d))
            })
            .collect(),
        (Period::Year, _) => (0..12u32)
            .map(|m| {
                bar(
                    MONTHS_SHORT[m as usize].into(),
                    count_if(&|v| v.date.month0() == m),
                )
            })
            .collect(),
        _ => {
            let first = visits.first().map_or(today.year(), |v| v.date.year());
            let last = visits
                .last()
                .map_or(today.year(), |v| v.date.year())
                .max(today.year());
            (first..=last)
                .map(|y| bar(y.to_string(), count_if(&|v| v.date.year() == y)))
                .collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::invoice::{InvoiceKind, Issuer, PatientSnapshot, Snapshot};

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn visit(id: i64, patient_id: i64, date: NaiveDate, reason: &str) -> Visit {
        Visit {
            id,
            patient_id,
            date: date.and_hms_opt(10, 0, 0).unwrap(),
            kind: Kind::Normal,
            reason: reason.into(),
            closed: true,
            not_billed: false,
        }
    }

    fn patient(id: i64, birth: NaiveDate, sex: Option<Sex>) -> Patient {
        let mut p = Patient::new("Martin", "Léa", birth);
        p.id = Some(id);
        p.sex = sex;
        p
    }

    fn invoice(id: i64, consultation: i64, date: NaiveDate, cents: i64, paid: bool) -> Invoice {
        Invoice {
            id: Some(id),
            practitioner_id: 1,
            cabinet_id: None,
            kind: InvoiceKind::Invoice,
            year: date.year(),
            sequence: id,
            date: date.and_hms_opt(10, 0, 0).unwrap(),
            patient_id: 1,
            consultation_id: Some(consultation),
            amount: Amount(cents),
            payment_method: PaymentMethod::Card,
            paid_on: paid.then_some(date),
            cancels: None,
            cancelled_by: None,
            cancelled_by_kind: None,
            snapshot: Snapshot {
                issuer: Issuer::default(),
                patient: PatientSnapshot::from(&Patient::new("Martin", "Léa", d(1990, 1, 1))),
                label: "Consultation".into(),
                service_date: date,
                rate: Some("Consultation".into()),
                original_number: None,
                replaces: None,
            },
        }
    }

    #[test]
    fn bornes_des_periodes() {
        let jeudi = d(2026, 11, 26);
        assert_eq!(Period::Day.range(jeudi), Some((jeudi, d(2026, 11, 27))));
        assert_eq!(
            Period::Week.range(jeudi),
            Some((d(2026, 11, 23), d(2026, 11, 30)))
        );
        assert_eq!(
            Period::Month.range(jeudi),
            Some((d(2026, 11, 1), d(2026, 12, 1)))
        );
        assert_eq!(
            Period::Year.range(jeudi),
            Some((d(2026, 1, 1), d(2027, 1, 1)))
        );
        assert_eq!(Period::AllTime.range(jeudi), None);
    }

    #[test]
    fn reculer_d_un_mois_depuis_le_31() {
        assert_eq!(Period::Month.shift(d(2026, 3, 31), -1), d(2026, 2, 1));
        assert_eq!(Period::Week.shift(d(2026, 1, 1), -1), d(2025, 12, 22));
    }

    #[test]
    fn titres() {
        let today = d(2026, 11, 27);
        assert_eq!(
            Period::Day.title(today, today),
            "Aujourd'hui, vendredi 27 novembre 2026"
        );
        assert_eq!(
            Period::Week.title(today, today),
            "Semaine du 23 au 29 novembre 2026"
        );
        assert_eq!(
            Period::Week.title(d(2026, 12, 1), today),
            "Semaine du 30 novembre au 6 décembre 2026"
        );
        assert_eq!(Period::Month.title(today, today), "Novembre 2026");
    }

    #[test]
    fn motifs_regroupes_sans_accents_ni_casse() {
        let today = d(2026, 11, 27);
        let visits = [
            visit(1, 1, today, "Lombalgie aiguë"),
            visit(2, 2, today, "lombalgie  aigue"),
            visit(5, 2, today, "Lombalgie aiguë"),
            visit(3, 3, today, "Cervicalgie"),
            visit(4, 3, today, ""),
        ];
        let s = compute(Period::Day, today, today, None, &visits, &[], &[], None);
        assert_eq!(s.reasons[0].label, "Lombalgie aiguë");
        assert_eq!(
            s.reasons[0].count, 3,
            "l'écriture la plus fréquente l'emporte"
        );
        assert_eq!(s.reasons[1].label, "Cervicalgie");
        assert_eq!(s.without_reason, 1);
    }

    #[test]
    fn repartition_par_sexe_avec_non_binaire() {
        let today = d(2026, 11, 27);
        let sexes = [
            Some(Sex::Female),
            Some(Sex::Female),
            Some(Sex::Male),
            Some(Sex::NonBinary),
            None,
        ];
        let patients: Vec<Patient> = (1..)
            .zip(sexes)
            .map(|(id, sex)| patient(id, d(1990, 1, 1), sex))
            .collect();
        let visits: Vec<_> = (1..=5)
            .map(|id| visit(id, id, d(2026, 11, 3), "Lombalgie"))
            .collect();
        let s = compute(
            Period::Month,
            today,
            today,
            None,
            &visits,
            &[],
            &patients,
            None,
        );
        assert_eq!((s.women, s.men, s.non_binary, s.sex_unknown), (2, 1, 1, 1));
        assert_eq!(
            s.women + s.men + s.non_binary + s.sex_unknown,
            s.patients_seen
        );
    }

    #[test]
    fn patients_vus_nouveaux_et_age_moyen() {
        let today = d(2026, 11, 27);
        let patients = [
            patient(1, d(1986, 1, 1), Some(Sex::Female)), // 40 ans
            patient(2, d(2025, 6, 1), Some(Sex::Male)),   // 1 an
            patient(3, d(1956, 1, 1), None),              // 70 ans
        ];
        let visits = [
            visit(1, 1, d(2026, 10, 2), "Lombalgie"),
            visit(2, 1, d(2026, 11, 3), "Lombalgie"),
            visit(3, 2, d(2026, 11, 4), "Plagiocéphalie"),
            visit(4, 3, d(2026, 11, 5), "Cervicalgie"),
            visit(5, 3, d(2026, 11, 5), "Cervicalgie"),
        ];
        let october = Some(d(2026, 10, 1));
        let s = compute(
            Period::Month,
            today,
            today,
            october,
            &visits,
            &[],
            &patients,
            None,
        );
        assert_eq!(s.consultations, 4);
        assert_eq!(s.compared_consultations, Some(1));
        assert_eq!(s.days_worked, 3);
        assert_eq!(s.patients_seen, 3);
        assert_eq!(s.new_patients, 2, "la patiente 1 venait déjà en octobre");
        assert_eq!(s.average_age, Some(37.0));
        assert_eq!((s.women, s.men, s.sex_unknown), (1, 1, 1));
        assert_eq!(s.age_groups[0].count, 1, "le nourrisson");
        assert_eq!(s.age_groups[4].count, 1, "le patient de 70 ans");
        // Le 5 novembre, deux séances : la barre du 5 (index 4) vaut 2.
        assert_eq!(s.chart.len(), 30);
        assert_eq!(s.chart[4].count, 2);
    }

    #[test]
    fn chiffre_d_affaires_avoirs_et_a_faire() {
        let today = d(2026, 11, 27);
        let visits = [
            visit(1, 1, today, "A"),
            visit(2, 1, today, "B"),
            visit(3, 1, today, "C"),
        ];
        let annulee = Invoice {
            cancelled_by: Some(3),
            ..invoice(1, 1, today, 6000, false)
        };
        let avoir = Invoice {
            kind: InvoiceKind::CreditNote,
            cancels: Some(1),
            amount: Amount(-6000),
            consultation_id: Some(1),
            ..invoice(3, 1, today, 6000, false)
        };
        let invoices = [
            annulee,
            invoice(2, 2, today, 5000, true),
            avoir,
            invoice(4, 3, d(2026, 10, 1), 4000, false),
        ];

        let october = Some(d(2026, 10, 1));
        let s = compute(
            Period::Month,
            today,
            today,
            october,
            &visits,
            &invoices,
            &[],
            None,
        );
        assert_eq!(
            s.revenue,
            Amount(5000),
            "la facture annulée et son avoir s'annulent"
        );
        assert_eq!(s.compared_revenue, Some(Amount(4000)));
        assert_eq!(s.cashed, Amount(5000));
        assert_eq!(s.invoices, 1);
        assert_eq!(s.by_rate[0].count, 1);
        // À faire : la séance 1 n'a plus de facture en vigueur ; la facture
        // d'octobre (séance 3) reste à encaisser.
        assert_eq!(s.todo.unbilled, 1);
        assert_eq!(s.todo.unpaid, 1);
        assert_eq!(s.todo.unpaid_total, Amount(4000));
    }

    #[test]
    fn depuis_le_debut_une_barre_par_annee() {
        let today = d(2026, 11, 27);
        let visits = [visit(1, 1, d(2024, 5, 1), ""), visit(2, 1, today, "")];
        let s = compute(Period::AllTime, today, today, None, &visits, &[], &[], None);
        assert_eq!(s.compared_consultations, None);
        let labels: Vec<_> = s.chart.iter().map(|b| b.label.as_str()).collect();
        assert_eq!(labels, ["2024", "2025", "2026"]);
    }

    #[test]
    fn facture_remplacee_sans_avoir() {
        // Ancien mode LibreOsteo : une facture annulée par une autre facture.
        let today = d(2026, 11, 27);
        let remplacee = Invoice {
            cancelled_by: Some(2),
            cancelled_by_kind: Some(InvoiceKind::Invoice),
            ..invoice(1, 1, today, 6000, true)
        };
        let remplacante = Invoice {
            cancels: Some(1),
            ..invoice(2, 1, today, 5500, true)
        };
        let invoices = [remplacee, remplacante];
        let s = compute(Period::Month, today, today, None, &[], &invoices, &[], None);
        assert_eq!(
            s.revenue,
            Amount(5500),
            "la facture remplacée ne compte pas deux fois"
        );
        assert_eq!(s.invoices, 1);
    }

    #[test]
    fn seance_non_facturee_hors_alerte() {
        let today = d(2026, 11, 27);
        let mut offerte = visit(1, 1, today, "A");
        offerte.not_billed = true;
        let visits = [offerte, visit(2, 1, today, "B")];
        let s = compute(Period::Month, today, today, None, &visits, &[], &[], None);
        assert_eq!(s.todo.unbilled, 1, "seul l'oubli est signalé");
        assert_eq!(s.todo.unbilled_list[0].visit.id, 2);
    }

    #[test]
    fn l_historique_importe_n_est_pas_a_facturer() {
        let today = d(2026, 11, 27);
        let visits = [visit(1, 1, d(2020, 1, 1), "A"), visit(2, 1, today, "B")];
        let since = d(2026, 11, 1).and_hms_opt(0, 0, 0);
        let s = compute(Period::Month, today, today, None, &visits, &[], &[], since);
        assert_eq!(
            s.todo.unbilled, 1,
            "seule la séance faite après l'import compte"
        );
        let s = compute(Period::Month, today, today, None, &visits, &[], &[], None);
        assert_eq!(s.todo.unbilled, 2);
    }

    // ─────────────────────────── Comparaisons ───────────────────────────

    #[test]
    fn comparaison_meme_periode_l_an_dernier() {
        let last_year = |period, anchor| compare_anchor(period, anchor, Comparison::LastYear);
        let nov = last_year(Period::Month, d(2026, 11, 15)).unwrap();
        assert_eq!(
            Period::Month.range(nov),
            Period::Month.range(d(2025, 11, 1))
        );
        let year = last_year(Period::Year, d(2026, 6, 1)).unwrap();
        assert_eq!(year.year(), 2025);
        // 29 février : ramené au 28 février de l'année d'avant.
        let feb = last_year(Period::Month, d(2028, 2, 29)).unwrap();
        assert_eq!(Period::Month.range(feb), Period::Month.range(d(2027, 2, 1)));
    }

    #[test]
    fn comparaison_semaine_iso() {
        let last_year =
            |anchor| compare_anchor(Period::Week, anchor, Comparison::LastYear).unwrap();
        // 2026 compte 53 semaines ISO, 2025 n'en a que 52.
        let w53 = d(2026, 12, 28);
        assert_eq!(w53.iso_week().week(), 53);
        let before = last_year(w53);
        assert_eq!(
            (before.iso_week().year(), before.iso_week().week()),
            (2025, 52)
        );
        // Semaine 10 de 2026 → semaine 10 de 2025, un lundi.
        let w10 = NaiveDate::from_isoywd_opt(2026, 10, chrono::Weekday::Wed).unwrap();
        let before = last_year(w10);
        assert_eq!(
            (before.iso_week().year(), before.iso_week().week()),
            (2025, 10)
        );
    }

    #[test]
    fn comparaison_periode_precedente() {
        let previous =
            |period, anchor| compare_anchor(period, anchor, Comparison::Previous).unwrap();
        assert_eq!(previous(Period::Month, d(2026, 11, 15)), d(2026, 10, 1));
        assert_eq!(previous(Period::Week, d(2026, 11, 25)), d(2026, 11, 16));
        assert_eq!(previous(Period::Year, d(2026, 11, 25)), d(2025, 1, 1));
    }

    #[test]
    fn comparaison_au_choix() {
        let chosen = d(2025, 3, 1);
        assert_eq!(
            compare_anchor(Period::Month, d(2026, 11, 15), Comparison::Custom(chosen)),
            Some(chosen)
        );
    }

    #[test]
    fn comparaison_absente_en_jour_et_depuis_le_debut() {
        for comparison in [
            Comparison::LastYear,
            Comparison::Previous,
            Comparison::Custom(d(2025, 1, 1)),
        ] {
            assert_eq!(
                compare_anchor(Period::Day, d(2026, 11, 15), comparison),
                None
            );
            assert_eq!(
                compare_anchor(Period::AllTime, d(2026, 11, 15), comparison),
                None
            );
        }
    }

    #[test]
    fn ecart_en_pourcentage_sans_flottant() {
        assert_eq!(delta_percent(110, 100), Some(10));
        assert_eq!(delta_percent(90, 100), Some(-10));
        assert_eq!(delta_percent(1, 3), Some(-67));
        assert_eq!(delta_percent(2, 3), Some(-33));
        assert_eq!(delta_percent(5, 0), None);
        assert_eq!(delta_percent(0, 0), None);
        // Base négative (plus d'avoirs que de factures) : on remonte de 50 %.
        assert_eq!(delta_percent(-50, -100), Some(50));
    }

    #[test]
    fn periodes_comparables() {
        let today = d(2026, 11, 28);
        let choices = comparable_periods(Period::Month, Some(d(2025, 3, 12)), today, today);
        let anchors: Vec<NaiveDate> = choices.iter().map(|c| c.anchor).collect();
        assert_eq!(
            anchors.first(),
            Some(&d(2026, 10, 1)),
            "sans le mois affiché"
        );
        assert_eq!(anchors.last(), Some(&d(2025, 3, 1)));
        assert_eq!(
            anchors.len(),
            20,
            "mars à décembre 2025, puis janvier à octobre 2026"
        );
        assert!(
            choices
                .iter()
                .all(|c| c.label == Period::Month.title(c.anchor, today))
        );
        assert_eq!(choices[0].to_string(), "Octobre 2026");

        // Mois affiché dans le passé : le mois en cours est proposé.
        let choices = comparable_periods(Period::Month, Some(d(2026, 9, 1)), today, d(2026, 10, 5));
        let anchors: Vec<NaiveDate> = choices.iter().map(|c| c.anchor).collect();
        assert_eq!(anchors, [d(2026, 11, 1), d(2026, 9, 1)]);

        // Aucune activité : seul le mois en cours existerait, et c'est celui affiché.
        assert!(comparable_periods(Period::Month, None, today, today).is_empty());
        assert!(comparable_periods(Period::Day, Some(d(2025, 1, 1)), today, today).is_empty());
    }

    #[test]
    fn stats_comparees() {
        let today = d(2026, 11, 27);
        let visits = [visit(1, 1, d(2025, 11, 3), "A"), visit(2, 1, today, "B")];
        let invoices = [
            invoice(1, 1, d(2025, 11, 3), 4000, true),
            invoice(2, 2, today, 6000, true),
        ];
        let last_year = Some(d(2025, 11, 1));
        let s = compute(
            Period::Month,
            today,
            today,
            last_year,
            &visits,
            &invoices,
            &[],
            None,
        );
        assert_eq!(s.compared_consultations, Some(1));
        assert_eq!(s.compared_revenue, Some(Amount(4000)));
        assert_eq!(s.compared_cashed, Some(Amount(4000)));
        let s = compute(
            Period::Month,
            today,
            today,
            None,
            &visits,
            &invoices,
            &[],
            None,
        );
        assert_eq!(
            (
                s.compared_consultations,
                s.compared_revenue,
                s.compared_cashed
            ),
            (None, None, None)
        );
    }

    #[test]
    fn premiere_activite() {
        let visits = [visit(1, 1, d(2024, 5, 1), "")];
        let invoices = [invoice(1, 1, d(2023, 1, 9), 4000, true)];
        assert_eq!(first_activity(&visits, &invoices), Some(d(2023, 1, 9)));
        assert_eq!(first_activity(&visits, &[]), Some(d(2024, 5, 1)));
        assert_eq!(first_activity(&[], &[]), None);
    }

    #[test]
    fn libelles_des_comparaisons() {
        let labels = |period| -> Vec<&str> {
            Comparison::choices(period, d(2025, 1, 1))
                .into_iter()
                .map(|c| c.label(period))
                .collect()
        };
        assert_eq!(
            labels(Period::Week),
            [
                "Même semaine l'an dernier",
                "Semaine dernière",
                "Période au choix"
            ]
        );
        assert_eq!(
            labels(Period::Month),
            ["Même mois l'an dernier", "Mois dernier", "Période au choix"]
        );
        assert_eq!(labels(Period::Year), ["L'an dernier", "Période au choix"]);
    }
}
