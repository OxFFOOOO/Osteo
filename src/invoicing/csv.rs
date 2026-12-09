//! Export CSV des factures, lisible tel quel par un tableur en français.
//!
//! Format (specs/004-invoice-export-period/contracts/csv-format.md) : UTF-8
//! avec marqueur (BOM), séparateur « ; », fins de ligne CRLF, montants
//! « 55,00 », dates JJ/MM/AAAA, ordre chronologique, ligne « Total » à la fin.

use std::collections::{HashMap, HashSet};

use crate::model::Invoice;
use crate::model::text::fold;

/// Marqueur UTF-8 : sans lui, Excel lit les accents de travers.
const BOM: &str = "\u{FEFF}";
const SEP: &str = ";";
const EOL: &str = "\r\n";

const PATIENT_COLUMNS: [&str; 7] = [
    "Nom",
    "Prénom",
    "Nom de naissance",
    "Adresse",
    "Complément",
    "Code postal",
    "Ville",
];

/// Un champ texte prêt pour le CSV : formules neutralisées, guillemets si
/// besoin.
fn text_field(value: &str) -> String {
    // Un tableur exécuterait « =… », « +… », « -… », « @… » comme une formule :
    // une apostrophe en tête l'en empêche.
    let value = if value.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{value}")
    } else {
        value.to_string()
    };
    quote(&value)
}

/// Met entre guillemets un champ qui contient le séparateur, un guillemet
/// ou un retour à la ligne (les guillemets internes sont doublés).
fn quote(value: &str) -> String {
    if value.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

fn status(i: &Invoice) -> &'static str {
    if i.is_credit_note() {
        "Avoir"
    } else if i.is_replaced() {
        "Remplacée"
    } else if i.is_cancelled() {
        "Annulée"
    } else if i.paid_on.is_some() {
        "Payée"
    } else {
        "Impayée"
    }
}

/// Les mots qui identifient le patient d'une facture (nom, prénom, nom de
/// naissance), sans accents ni majuscules, pour les retirer de la désignation.
fn name_words(i: &Invoice) -> HashSet<String> {
    let p = &i.snapshot.patient;
    [&p.family_name, &p.first_name, &p.birth_name]
        .iter()
        .flat_map(|n| n.split(|c: char| !c.is_alphanumeric()))
        .filter(|w| w.chars().count() >= 2)
        .map(fold)
        .collect()
}

/// Remplace dans `text` chaque mot de `names` par `code`.
fn scrub(text: &str, names: &HashSet<String>, code: &str) -> String {
    let mut out = String::new();
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if !word.is_empty() {
            out.push_str(if names.contains(&fold(word)) {
                code
            } else {
                word
            });
            word.clear();
        }
    };
    for c in text.chars() {
        if c.is_alphanumeric() {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

/// Le CSV des pièces `rows`. `all` (toutes les factures du praticien) sert à
/// retrouver le numéro des pièces annulées ou annulantes. `anonymized` :
/// patients remplacés par « Patient 001 »…, sans adresse.
pub fn to_csv(rows: &[&Invoice], all: &[Invoice], anonymized: bool) -> String {
    let numbers: HashMap<i64, String> = all
        .iter()
        .filter_map(|i| Some((i.id?, i.number())))
        .collect();
    let number_of = |id: Option<i64>| {
        id.and_then(|id| numbers.get(&id).cloned())
            .unwrap_or_default()
    };

    // Ordre chronologique : c'est celui qu'attend un comptable.
    let mut rows: Vec<&Invoice> = rows.to_vec();
    rows.sort_by(|a, b| a.date.cmp(&b.date).then_with(|| a.id.cmp(&b.id)));

    let mut header: Vec<&str> = vec!["Numéro", "Type", "Date", "Date de la séance"];
    if anonymized {
        header.push("Patient");
    } else {
        header.extend(PATIENT_COLUMNS);
    }
    let amount_column = header.len() + 1; // après « Désignation »
    header.extend([
        "Désignation",
        "Montant",
        "Mode de règlement",
        "Date de règlement",
        "Statut",
        "Annule la pièce",
        "Annulée par",
        "Praticien",
        "Cabinet",
    ]);

    let mut out = String::from(BOM);
    out.push_str(&header.join(SEP));
    out.push_str(EOL);

    // Codes anonymes, dans l'ordre d'apparition (recalculés à chaque export).
    let mut codes: HashMap<i64, String> = HashMap::new();
    for i in &rows {
        let s = &i.snapshot;
        let mut fields: Vec<String> = vec![
            text_field(&i.number()),
            (if i.is_credit_note() {
                "Avoir"
            } else {
                "Facture"
            })
            .into(),
            i.date.format("%d/%m/%Y").to_string(),
            s.service_date.format("%d/%m/%Y").to_string(),
        ];
        let label = if anonymized {
            let next = codes.len() + 1;
            let code = codes
                .entry(i.patient_id)
                .or_insert_with(|| format!("Patient {next:03}"))
                .clone();
            fields.push(code.clone());
            scrub(&s.label, &name_words(i), &code)
        } else {
            let p = &s.patient;
            for value in [
                &p.family_name,
                &p.first_name,
                &p.birth_name,
                &p.address_street,
                &p.address_complement,
                &p.address_zipcode,
                &p.address_city,
            ] {
                fields.push(text_field(value));
            }
            s.label.clone()
        };
        let paid = !i.is_credit_note() && i.paid_on.is_some();
        let cabinet = if s.issuer.header.trim().is_empty() {
            &s.issuer.office_name
        } else {
            &s.issuer.header
        };
        fields.extend([
            text_field(&label),
            // Montant en centimes, mis en forme par entiers : « -55,00 ».
            i.amount.to_input(),
            if paid {
                i.payment_method.label().into()
            } else {
                String::new()
            },
            if paid {
                i.paid_on
                    .map(|d| d.format("%d/%m/%Y").to_string())
                    .unwrap_or_default()
            } else {
                String::new()
            },
            status(i).into(),
            text_field(&number_of(i.cancels)),
            text_field(&number_of(i.cancelled_by)),
            text_field(&s.issuer.practitioner_name()),
            text_field(cabinet),
        ]);
        out.push_str(&fields.join(SEP));
        out.push_str(EOL);
    }

    // Ligne de total, alignée sous la colonne Montant.
    let mut total_line = vec![String::new(); header.len()];
    total_line[0] = "Total".into();
    total_line[amount_column] = super::total(&rows).to_input();
    out.push_str(&total_line.join(SEP));
    out.push_str(EOL);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::invoicing::tests::{d, invoice, paid};
    use crate::model::Amount;
    use crate::model::invoice::InvoiceKind;

    /// Les lignes du CSV (sans BOM), découpées en champs.
    fn lines(csv: &str) -> Vec<Vec<String>> {
        csv.trim_start_matches(BOM)
            .split(EOL)
            .filter(|l| !l.is_empty())
            .map(|l| l.split(SEP).map(String::from).collect())
            .collect()
    }

    fn sample() -> Vec<Invoice> {
        let a = paid(invoice(1, 5500, d(2026, 11, 3)));
        let mut imported = invoice(2, 6000, d(2026, 11, 1));
        imported.snapshot.original_number = Some("F10234".into());
        let cancelled = Invoice {
            cancelled_by: Some(4),
            cancelled_by_kind: Some(InvoiceKind::CreditNote),
            ..paid(invoice(3, 5000, d(2026, 11, 5)))
        };
        let credit = Invoice {
            kind: InvoiceKind::CreditNote,
            cancels: Some(3),
            ..invoice(4, -5000, d(2026, 11, 6))
        };
        let replaced = Invoice {
            cancelled_by: Some(6),
            cancelled_by_kind: Some(InvoiceKind::Invoice),
            ..invoice(5, 7000, d(2026, 11, 7))
        };
        let replacement = Invoice {
            cancels: Some(5),
            ..invoice(6, 6500, d(2026, 11, 7))
        };
        vec![a, imported, cancelled, credit, replaced, replacement]
    }

    #[test]
    fn format_de_l_export() {
        let all = sample();
        let rows: Vec<&Invoice> = all.iter().collect();
        let csv = to_csv(&rows, &all, false);
        assert!(csv.starts_with(BOM));
        assert!(csv.contains("\r\n"));
        let l = lines(&csv);
        assert_eq!(
            l[0].join(";"),
            "Numéro;Type;Date;Date de la séance;Nom;Prénom;Nom de naissance;Adresse;Complément;Code postal;Ville;\
             Désignation;Montant;Mode de règlement;Date de règlement;Statut;Annule la pièce;Annulée par;Praticien;Cabinet"
        );
        // Ordre chronologique : la facture importée du 01/11 d'abord.
        assert_eq!(l[1][0], "F10234");
        assert_eq!(l[1][2], "01/11/2026");
        assert_eq!(l[1][15], "Impayée");
        assert_eq!(
            l[1][13], "",
            "pas de mode de règlement tant que ce n'est pas réglé"
        );
        let a = &l[2];
        assert_eq!(
            (a[0].as_str(), a[1].as_str(), a[4].as_str(), a[5].as_str()),
            ("2026-0001", "Facture", "MARTIN", "Léa")
        );
        assert_eq!((a[7].as_str(), a[10].as_str()), ("3 rue des Lilas", "Lyon"));
        assert_eq!(
            (
                a[12].as_str(),
                a[13].as_str(),
                a[14].as_str(),
                a[15].as_str()
            ),
            ("55,00", "Chèque", "03/11/2026", "Payée")
        );
        assert_eq!(
            (a[18].as_str(), a[19].as_str()),
            ("Camille Dupont", "Cabinet Bellecour")
        );
        let statuses: Vec<&str> = l[1..7].iter().map(|r| r[15].as_str()).collect();
        assert_eq!(
            statuses,
            [
                "Impayée",
                "Payée",
                "Annulée",
                "Avoir",
                "Remplacée",
                "Impayée"
            ]
        );
        assert_eq!(l[3][17], "2026-0004", "annulée par l'avoir");
        assert_eq!(
            (l[4][12].as_str(), l[4][16].as_str()),
            ("-50,00", "2026-0003")
        );
        // Total : comme à l'écran (remplacée exclue).
        let total = l.last().unwrap();
        assert_eq!(total[0], "Total");
        assert_eq!(total[12], crate::invoicing::total(&rows).to_input());
        assert_eq!(total[12], "180,00");
        assert_eq!(total.len(), l[0].len());
    }

    #[test]
    fn caracteres_speciaux_et_formules() {
        let mut i = invoice(1, 5500, d(2026, 11, 3));
        i.snapshot.label = "=1+1".into();
        i.snapshot.patient.address_street = "3; rue \"des\" Lilas\nbât. B".into();
        let all = [i];
        let csv = to_csv(&all.iter().collect::<Vec<_>>(), &all, false);
        assert!(csv.contains(";'=1+1;"), "formule neutralisée");
        assert!(
            csv.contains("\"3; rue \"\"des\"\" Lilas\nbât. B\""),
            "champ entre guillemets"
        );
        // Montant négatif : pas d'apostrophe (c'est un nombre).
        let credit = Invoice {
            kind: InvoiceKind::CreditNote,
            ..invoice(2, -5500, d(2026, 11, 4))
        };
        let all = [credit];
        assert!(to_csv(&all.iter().collect::<Vec<_>>(), &all, false).contains(";-55,00;"));
    }

    #[test]
    fn export_anonymise() {
        let mut all = sample();
        all[0].snapshot.label = "Séance pour MARTIN Léa".into();
        let mut other = paid(invoice(7, 4500, d(2026, 11, 2)));
        other.patient_id = 2;
        other.snapshot.patient.family_name = "Bernard".into();
        other.snapshot.patient.first_name = "Tom".into();
        other.snapshot.patient.address_city = "Villeurbanne".into();
        all.push(other);
        let rows: Vec<&Invoice> = all.iter().collect();
        let normal = to_csv(&rows, &all, false);
        let anonymous = to_csv(&rows, &all, true);

        for secret in [
            "Martin",
            "MARTIN",
            "Léa",
            "Bernard",
            "Tom",
            "Lilas",
            "Lyon",
            "Villeurbanne",
            "69003",
        ] {
            assert!(
                !anonymous.contains(secret),
                "{secret} ne doit pas apparaître"
            );
        }
        let l = lines(&anonymous);
        assert_eq!(l[0][4], "Patient");
        assert!(!l[0].contains(&"Adresse".to_string()));
        // Ordre d'apparition : F10234 (Martin, 01/11) puis Bernard (02/11).
        assert_eq!(l[1][4], "Patient 001");
        assert_eq!(l[2][4], "Patient 002");
        assert!(
            l[3..]
                .iter()
                .filter(|r| r[0] != "Total")
                .all(|r| r[4] == "Patient 001"),
            "même patient, même code"
        );
        assert!(anonymous.contains("Séance pour Patient 001 Patient 001"));
        // Mêmes lignes, même total.
        let n = lines(&normal);
        assert_eq!(l.len(), n.len());
        assert_eq!(
            l.last().unwrap()[l[0].len() - 9 + 1],
            n.last().unwrap()[n[0].len() - 9 + 1]
        );
        assert_eq!(
            Amount::parse(&l.last().unwrap()[6]).unwrap(),
            crate::invoicing::total(&rows)
        );
    }

    /// Mesure de volume (SC-005), à lancer à la main :
    /// `cargo test --release volume_export -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn volume_export() {
        let all: Vec<Invoice> = (1..=1000)
            .map(|n| {
                let mut i = paid(invoice(
                    n,
                    5500,
                    d(2026, (n % 12 + 1) as u32, (n % 28 + 1) as u32),
                ));
                i.patient_id = n % 300;
                i
            })
            .collect();
        let start = std::time::Instant::now();
        let selection = crate::invoicing::Selection {
            period: crate::invoicing::InvoicePeriod::year(d(2026, 6, 1)),
            ..crate::invoicing::Selection::new(d(2026, 6, 1))
        };
        let rows = selection.apply(&all);
        let normal = to_csv(&rows, &all, false);
        let anonymous = to_csv(&rows, &all, true);
        let elapsed = start.elapsed();
        println!(
            "1 000 factures : {elapsed:?} ({} + {} octets)",
            normal.len(),
            anonymous.len()
        );
        assert_eq!(rows.len(), 1000);
        assert!(elapsed < std::time::Duration::from_secs(2));
    }
}
