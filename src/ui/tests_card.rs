//! La carte « Tests cliniques » de l'éditeur de consultation (spec 010) :
//! pastilles de régions, conclusions recalculées à chaque clic, puis une
//! ligne par test avec ses boutons de côté (D / G) et de résultat (− / +).
//!
//! Aucun menu déroulant : tout se fait en un clic ou au clavier.

use iced::widget::{Column, Row, button, column, container, row, space, text, text_input};
use iced::{Alignment, Color, Element, Length};

use super::consultation_editor::{ConsultationEditor, EditorMessage, TestsTab};
use super::flags_card::frame;
use super::{hline, style};
use crate::model::clinical::catalogue::{self, ClinicalTest, HypothesisKind, REGIONS};
use crate::model::clinical::reasoning::{self, Conclusion, Verdict};
use crate::model::clinical::{Outcome, Side};
use crate::theme::{Colors, SEMIBOLD};

pub fn view<'a>(
    c: &'static Colors,
    editor: &'a ConsultationEditor,
    closed: bool,
) -> Element<'a, EditorMessage> {
    let exam = editor.clinical();
    let count = exam.noted_count();

    let mut header =
        row![text("Tests cliniques").font(SEMIBOLD).color(c.text)].align_y(Alignment::Center);
    header = header.push(space::horizontal());
    if count > 0 {
        header = header.push(
            text(if count > 1 {
                format!("{count} tests notés")
            } else {
                "1 test noté".to_string()
            })
            .size(12)
            .color(c.muted),
        );
    }

    // Les pastilles des régions.
    let mut regions = Row::new().spacing(6);
    for r in &REGIONS {
        let on = exam.has_region(r.code);
        let mut chip =
            button(
                text(r.label)
                    .size(12)
                    .font(if on { SEMIBOLD } else { iced::Font::DEFAULT }),
            )
            .padding([4, 10])
            .style(style::choice(c, on));
        if !closed {
            chip = chip.on_press(EditorMessage::TestRegion(r.code));
        }
        regions = regions.push(chip);
    }

    let tab = |label: &'static str, which: TestsTab| {
        button(text(label).size(12))
            .padding([4, 12])
            .style(style::choice(c, editor.tests_tab == which))
            .on_press(EditorMessage::TestsTab(which))
    };
    let mut card = Column::new()
        .spacing(12)
        .push(header)
        .push(
            row![
                tab("Grille", TestsTab::Grid),
                tab("Hypothèses", TestsTab::Hypotheses)
            ]
            .spacing(6),
        )
        .push(regions.wrap().vertical_spacing(6));

    if editor.tests_tab == TestsTab::Hypotheses {
        card = card.push(hypotheses_view(c, editor, closed));
        return frame(c, card.into());
    }

    if exam.regions.is_empty() {
        card = card.push(
            text(
                "Cochez une région pour afficher ses tests. Les modèles de consultation \
                 peuvent en cocher d'office.",
            )
            .size(13)
            .color(c.muted),
        );
        return frame(c, card.into());
    }

    // Les conclusions.
    let conclusions = reasoning::conclusions(exam);
    if !conclusions.is_empty() {
        let mut list = Column::new().spacing(8);
        for conclusion in conclusions {
            list = list.push(conclusion_box(c, editor, conclusion, closed));
        }
        card = card.push(list);
    }

    // Les tests, région par région, rangés par structure.
    for code in &exam.regions {
        let Some(region) = catalogue::region(code) else {
            continue;
        };
        let mut group = Column::new().spacing(2).push(
            text(region.label.to_uppercase())
                .size(11)
                .font(SEMIBOLD)
                .color(c.muted),
        );
        group = group.push(hline(c));
        if !catalogue::roots_of(code).is_empty() {
            group = group.push(neuro_table(c, editor, region.code, closed));
        }
        let mut current = "";
        for test in catalogue::tests_of(code).filter(|t| !t.is_graded()) {
            if test.group != current && !test.group.is_empty() {
                group = group.push(
                    container(
                        text(test.group)
                            .size(12)
                            .font(SEMIBOLD)
                            .color(c.accent_text),
                    )
                    .padding(iced::Padding::ZERO.top(8).left(6)),
                );
            }
            current = test.group;
            group = group.push(test_row(c, editor, test, closed));
        }
        card = card.push(group);
    }

    // Le pied : aide clavier, et le bouton si la ligne a été touchée.
    let mut foot = Column::new().spacing(8).push(hline(c));
    if !closed && editor.tests_log_manual() {
        foot = foot.push(
            row![
                text("La ligne « Tests : » de l'examen a été modifiée à la main.")
                    .size(12)
                    .color(c.muted)
                    .width(Length::Fill),
                button(
                    text("Mettre à jour le texte des tests")
                        .size(12)
                        .font(SEMIBOLD)
                )
                .padding([4, 10])
                .style(style::secondary_button(c))
                .on_press(EditorMessage::TestsRewriteLog),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        );
    }
    if !closed {
        foot = foot.push(
            text(
                "Clavier, hors des champs : ↑ ↓ choisir · + / − résultat · D / G côté · \
                 Retour arrière efface",
            )
            .size(11)
            .color(c.muted),
        );
    }
    card = card.push(foot);

    frame(c, card.into())
}

/// Couleurs d'un verdict : (texte et barre, fond de l'étiquette, fond de
/// la boîte, bordure de la boîte).
fn verdict_colors(c: &'static Colors, v: Verdict) -> (Color, Color, Color, Color) {
    match v {
        Verdict::Likely => (c.warning, c.surface, c.warning_soft, c.warning_soft),
        Verdict::Unlikely => (c.success, c.surface, c.success_soft, c.success_soft),
        _ => (c.text, c.chip, c.surface_alt, c.border),
    }
}

/// Une conclusion : titre, verdict écrit, barre, détail.
fn conclusion_box<'a>(
    c: &'static Colors,
    editor: &'a ConsultationEditor,
    conclusion: Conclusion,
    closed: bool,
) -> Element<'a, EditorMessage> {
    let h = conclusion.hypothesis;
    let (fg, badge_bg, box_bg, border) = verdict_colors(c, conclusion.verdict);
    let badge = container(text(conclusion.label).size(12).font(SEMIBOLD).color(fg))
        .padding([2, 9])
        .style(style::tag(c, badge_bg));
    let title = row![
        text(h.name)
            .size(13)
            .font(SEMIBOLD)
            .color(c.text)
            .width(Length::Fill),
        badge,
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    // La barre : remplie selon la probabilité ou les positifs.
    let fill = conclusion.fill.clamp(0.0, 1.0);
    let filled = (fill * 1000.0).round() as u16;
    let mut bar = Row::new().height(6);
    if filled > 0 {
        bar = bar.push(
            container(space::horizontal())
                .width(Length::FillPortion(filled))
                .height(6)
                .style(style::rounded_fill(
                    if fg == c.text { c.muted } else { fg },
                    3.0,
                )),
        );
    }
    if filled < 1000 {
        bar = bar.push(space::horizontal().width(Length::FillPortion(1000 - filled)));
    }
    let bar = container(bar)
        .width(Length::Fill)
        .style(style::bar_track(c));

    // Le détail ; pour une probabilité, l'a priori se modifie d'un clic.
    let detail: Element<'a, EditorMessage> = match (conclusion.prior, &editor.prior_edit) {
        (Some(_), Some((editing, value))) if *editing == h.code => row![
            text("a priori").size(12).color(c.text),
            text_input("30", value)
                .size(12)
                .width(44)
                .padding([2, 6])
                .style(style::input(c))
                .on_input(EditorMessage::TestPriorInput)
                .on_submit(EditorMessage::TestPriorSubmit),
            text("% · Entrée valide").size(12).color(c.muted),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into(),
        (Some(prior), _) => {
            let pct = format!("a priori {:.0} %", prior * 100.0);
            let mut start = button(text(pct).size(12).color(c.text))
                .padding([1, 6])
                .style(style::secondary_button(c));
            if !closed {
                start = start.on_press(EditorMessage::TestPriorEdit(h.code));
            }
            let mut line = row![start].spacing(6).align_y(Alignment::Center);
            if let Some(p) = conclusion.probability {
                line = line.push(
                    text(format!("→ {} · indicatif", reasoning::format_pct(p)))
                        .size(12)
                        .color(c.text),
                );
            }
            if !closed && editor.clinical().priors.contains_key(h.code) {
                line = line.push(space::horizontal()).push(
                    button(text("défaut").size(11).color(c.accent_text))
                        .padding(0)
                        .style(style::tab(c, true))
                        .on_press(EditorMessage::TestPriorReset(h.code)),
                );
            }
            line.into()
        }
        (None, _) => {
            let mut col = column![text(conclusion.detail).size(12).color(c.text)].spacing(2);
            if let HypothesisKind::AtLeast { note, .. } = h.kind {
                col = col.push(text(note).size(11).color(c.muted));
            }
            col.into()
        }
    };

    container(column![title, bar, detail].spacing(6))
        .padding([8, 10])
        .width(Length::Fill)
        .style(style::verdict_box(c, box_bg, border))
        .into()
}

/// Largeur des boutons de résultat d'une ligne (D − + · G − +).
const RESULTS_W: f32 = 164.0;

/// Une ligne de test : nom, précision, Se · Sp ; puis D − + et G − +
/// (ou − + seuls pour un test sans côté).
fn test_row<'a>(
    c: &'static Colors,
    editor: &'a ConsultationEditor,
    test: &'static ClinicalTest,
    closed: bool,
) -> Element<'a, EditorMessage> {
    let exam = editor.clinical();

    let mut name = Row::new()
        .spacing(6)
        .align_y(Alignment::Center)
        .push(text(test.name).size(13).font(SEMIBOLD).color(c.text));
    // La fiche du test : comment le faire, ce que le résultat change.
    name = name.push(
        button(
            container(text("i").size(11).font(SEMIBOLD).color(c.accent_text))
                .center_x(Length::Fill)
                .center_y(Length::Fill),
        )
        .width(18)
        .height(18)
        .padding(0)
        .style(style::info_button(c))
        .on_press(EditorMessage::OpenTestSheet(test.code)),
    );
    if !test.detail.is_empty() {
        name = name.push(text(test.detail).size(11).color(c.muted));
    }

    // Se · Sp et étiquettes, toujours sur une ligne à part : des lignes de
    // même hauteur.
    let mut stats = Row::new().spacing(6).align_y(Alignment::Center);
    stats = stats.push(
        text(match test.accuracy {
            Some(a) => format!("Se {} · Sp {}", fraction(a.se), fraction(a.sp)),
            None => "Se · Sp : —".to_string(),
        })
        .size(11)
        .color(c.muted),
    );
    let tag = |label: &'static str| {
        container(text(label).size(10).font(SEMIBOLD).color(c.text))
            .padding([1, 5])
            .style(style::tag(c, c.chip))
    };
    if test.is_sensitive() {
        stats = stats.push(tag("sensible"));
    }
    if test.is_specific() {
        stats = stats.push(tag("spécifique"));
    }
    let mut left = Column::new()
        .spacing(2)
        .push(name.wrap())
        .push(stats.wrap());

    // Douleur reproduite, note, la dernière fois.
    let results: Vec<_> = exam.results_of(test.code).collect();
    let mut notes: Vec<String> = Vec::new();
    if results.iter().any(|r| r.reproduces_pain) {
        notes.push("douleur reproduite".into());
    }
    for r in &results {
        if !r.note.is_empty() {
            notes.push(r.note.clone());
        }
    }
    if !notes.is_empty() {
        left = left.push(text(notes.join(" · ")).size(11).color(c.text));
    }
    if let Some(prev) = editor.previous_tests.get(test.code) {
        let summary = prev
            .iter()
            .map(|r| {
                format!("{} {}", r.outcome.sign(), r.side.label())
                    .trim_end()
                    .to_string()
            })
            .collect::<Vec<_>>()
            .join(" · ");
        left = left.push(
            text(format!("la dernière fois : {summary}"))
                .size(11)
                .color(c.muted),
        );
    }

    let button_for = |label: &'static str, side: Side, o: Outcome| {
        let noted = (editor.outcome_at(test.code, side) == Some(o)).then_some(o);
        let mut btn = button(
            container(text(label).size(15).font(SEMIBOLD))
                .center_x(Length::Fill)
                .center_y(Length::Fill),
        )
        .width(28)
        .height(26)
        .padding(0)
        .style(style::outcome_button(c, noted));
        if !closed {
            btn = btn.on_press(EditorMessage::TestOutcome(test.code, side, o));
        }
        btn
    };
    let pair = |side: Side| {
        row![
            button_for("−", side, Outcome::Negative),
            button_for("+", side, Outcome::Positive)
        ]
        .spacing(3)
    };
    let side_label = |label: &'static str, side: Side| {
        let chosen = editor.pending_side(test.code) == Some(side);
        text(label)
            .size(11)
            .font(SEMIBOLD)
            .color(if chosen { c.accent_text } else { c.muted })
    };
    let results: Element<'a, EditorMessage> = if test.bilateral {
        row![
            side_label("D", Side::Right),
            pair(Side::Right),
            space::horizontal().width(6),
            side_label("G", Side::Left),
            pair(Side::Left),
        ]
        .spacing(4)
        .align_y(Alignment::Center)
        .into()
    } else {
        pair(Side::None).into()
    };

    let line = row![
        left.width(Length::Fill),
        container(results).width(RESULTS_W).align_x(Alignment::End),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    container(line)
        .padding([5, 6])
        .width(Length::Fill)
        .style(style::active_row(c, editor.tests_cursor == Some(test.code)))
        .into()
}

/// Largeur d'une case de cotation et d'un groupe D + G.
const CELL_W: f32 = 32.0;
const CELLS_W: f32 = CELL_W * 2.0 + 3.0;

/// L'examen neurologique d'une région : une ligne par racine, avec réflexe,
/// force et sensibilité de chaque côté. Un clic sur une case fait défiler
/// l'échelle (vide → normal → … → vide).
fn neuro_table<'a>(
    c: &'static Colors,
    editor: &'a ConsultationEditor,
    region: &'static str,
    closed: bool,
) -> Element<'a, EditorMessage> {
    use crate::model::clinical::catalogue::TestKind;
    let kinds = [
        (TestKind::Reflex, "Réflexe"),
        (TestKind::Strength, "Force"),
        (TestKind::Sensation, "Sensibilité"),
    ];
    let head = |label: &'static str| {
        column![
            text(label).size(11).font(SEMIBOLD).color(c.muted),
            row![
                container(text("D").size(10).color(c.muted))
                    .width(CELL_W)
                    .center_x(CELL_W),
                container(text("G").size(10).color(c.muted))
                    .width(CELL_W)
                    .center_x(CELL_W),
            ]
            .spacing(3),
        ]
        .align_x(Alignment::Center)
        .width(CELLS_W)
    };
    let mut header = Row::new().spacing(8).align_y(Alignment::End).push(
        text("Racine")
            .size(11)
            .font(SEMIBOLD)
            .color(c.muted)
            .width(Length::Fill),
    );
    for (_, label) in kinds {
        header = header.push(head(label));
    }
    let mut table = Column::new().spacing(4).push(header);

    let exam = editor.clinical();
    for root in catalogue::roots_of(region) {
        let mut label = Column::new()
            .spacing(1)
            .push(text(root).size(13).font(SEMIBOLD).color(c.text));
        for (kind, prefix) in [
            (TestKind::Strength, "force"),
            (TestKind::Sensation, "dermatome"),
        ] {
            if let Some(t) = catalogue::root_test(region, root, kind) {
                label = label.push(
                    text(format!("{prefix} : {}", t.detail))
                        .size(10)
                        .color(c.muted),
                );
            }
        }
        let mut line = Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(label.width(Length::Fill));
        for (kind, _) in kinds {
            let cells: Element<'a, EditorMessage> = match catalogue::root_test(region, root, kind) {
                None => container(text("—").size(12).color(c.muted))
                    .width(CELLS_W)
                    .center_x(CELLS_W)
                    .into(),
                Some(t) => {
                    let cell = |side: Side| {
                        let g = exam.grade_of(t.code, side);
                        let shown = g.map_or("·", |g| g.short);
                        let look = g.map(|g| {
                            if g.normal {
                                Outcome::Inconclusive
                            } else {
                                Outcome::Positive
                            }
                        });
                        let mut btn = button(
                            container(text(shown).size(12).font(SEMIBOLD))
                                .center_x(Length::Fill)
                                .center_y(Length::Fill),
                        )
                        .width(CELL_W)
                        .height(26)
                        .padding(0)
                        .style(style::outcome_button(c, look));
                        if !closed {
                            btn = btn.on_press(EditorMessage::TestGrade(t.code, side));
                        }
                        btn
                    };
                    row![cell(Side::Right), cell(Side::Left)].spacing(3).into()
                }
            };
            line = line.push(cells);
        }
        table = table.push(container(line).padding([3, 6]));
    }
    table = table.push(
        text(
            "Un clic fait défiler : réflexe N ↓ 0 ↑ · force 5 → 0 · sensibilité N, hypo, \
             an(esthésie), dys(esthésie). Le muscle et le dermatome de chaque racine sont \
             sous son nom.",
        )
        .size(10)
        .color(c.muted),
    );
    table.into()
}

/// « .84 » : une valeur entre 0 et 1, sans le zéro.
fn fraction(x: f64) -> String {
    let s = format!("{x:.2}");
    s.strip_prefix('0').unwrap_or(&s).to_string()
}

/// L'onglet « Hypothèses » : pistes repérées dans l'anamnèse, puis, pour
/// chaque hypothèse, ses tests rangés en « pour écarter » et « pour
/// confirmer », et le test suivant le plus utile.
fn hypotheses_view<'a>(
    c: &'static Colors,
    editor: &'a ConsultationEditor,
    closed: bool,
) -> Element<'a, EditorMessage> {
    use crate::model::clinical::keywords;
    use crate::model::consultation::TextField;

    let exam = editor.clinical();
    let shown = reasoning::hypotheses(exam);
    let is_shown = |code: &str| shown.iter().any(|h| h.code == code);
    let mut view = Column::new().spacing(12);

    // Les pistes repérées dans l'anamnèse.
    let anamnesis = editor.text(TextField::Anamnesis);
    let found = keywords::suggestions(&anamnesis, exam);
    let mut leads = Column::new().spacing(6).push(
        text("PISTES REPÉRÉES DANS L'ANAMNÈSE")
            .size(11)
            .font(SEMIBOLD)
            .color(c.muted),
    );
    if found.is_empty() {
        leads = leads.push(
            text("Rien de repéré pour l'instant : les pistes apparaissent au fil de l'anamnèse.")
                .size(12)
                .color(c.muted),
        );
    }
    for s in &found {
        let mut line = row![
            column![
                text(s.hypothesis.name)
                    .size(13)
                    .font(SEMIBOLD)
                    .color(c.text),
                text(s.found.join(" · ")).size(11).color(c.muted),
            ]
            .spacing(1)
            .width(Length::Fill)
        ]
        .align_y(Alignment::Center);
        line = line.push(if is_shown(s.hypothesis.code) {
            Element::from(text("affichée").size(12).color(c.accent_text))
        } else {
            let mut add = button(text("Ajouter").size(12).font(SEMIBOLD))
                .padding([3, 10])
                .style(style::secondary_button(c));
            if !closed {
                add = add.on_press(EditorMessage::HypothesisAdd(s.hypothesis.code));
            }
            add.into()
        });
        leads = leads.push(line);
    }
    // Les autres hypothèses, en un clic.
    let mut others = Row::new().spacing(6);
    for h in catalogue::HYPOTHESES.iter().filter(|h| !is_shown(h.code)) {
        let mut chip = button(text(format!("+ {}", h.name)).size(12))
            .padding([3, 10])
            .style(style::choice(c, false));
        if !closed {
            chip = chip.on_press(EditorMessage::HypothesisAdd(h.code));
        }
        others = others.push(chip);
    }
    leads = leads.push(others.wrap().vertical_spacing(6));
    view = view.push(
        container(leads)
            .padding([10, 12])
            .width(Length::Fill)
            .style(style::verdict_box(c, c.surface_alt, c.border)),
    );

    if shown.is_empty() {
        return view
            .push(
                text("Cochez une région ou ajoutez une hypothèse.")
                    .size(13)
                    .color(c.muted),
            )
            .into();
    }

    for h in shown {
        let conclusion = reasoning::conclude(exam, h);
        let mut boxed =
            Column::new()
                .spacing(8)
                .push(conclusion_box(c, editor, conclusion.clone(), closed));
        let section = |label: &'static str| {
            container(text(label).size(11).font(SEMIBOLD).color(c.muted))
                .padding(iced::Padding::ZERO.top(4))
        };
        match h.kind {
            HypothesisKind::Probability { .. } => {
                let tests: Vec<&'static ClinicalTest> =
                    h.tests.iter().filter_map(|t| catalogue::test(t)).collect();
                let rule_out: Vec<_> = tests.iter().filter(|t| t.is_sensitive()).collect();
                let rule_in: Vec<_> = tests.iter().filter(|t| t.is_specific()).collect();
                let rest: Vec<_> = tests
                    .iter()
                    .filter(|t| !t.is_sensitive() && !t.is_specific())
                    .collect();
                for (label, list) in [
                    (
                        "POUR ÉCARTER · sensibles, parlants s'ils sont négatifs",
                        rule_out,
                    ),
                    (
                        "POUR CONFIRMER · spécifiques, parlants s'ils sont positifs",
                        rule_in,
                    ),
                    ("AUTRES TESTS", rest),
                ] {
                    if list.is_empty() {
                        continue;
                    }
                    boxed = boxed.push(section(label));
                    for t in list {
                        boxed = boxed.push(test_row(c, editor, t, closed));
                    }
                }
                if let Some(next) = reasoning::next_best(exam, h)
                    && let Some(t) = catalogue::test(next.test)
                {
                    boxed = boxed.push(
                        container(
                            column![
                                text("Test suivant le plus utile")
                                    .size(12)
                                    .font(SEMIBOLD)
                                    .color(c.accent_text),
                                text(format!(
                                    "{} : s'il est positif {}, négatif {}.",
                                    t.name,
                                    reasoning::format_pct(next.if_positive),
                                    reasoning::format_pct(next.if_negative)
                                ))
                                .size(13)
                                .color(c.text),
                            ]
                            .spacing(2),
                        )
                        .padding([8, 10])
                        .width(Length::Fill)
                        .style(style::verdict_box(
                            c,
                            c.accent_soft,
                            c.accent_soft,
                        )),
                    );
                }
            }
            HypothesisKind::AtLeast { k, .. } => {
                let k = usize::from(k);
                // La jauge : une case par positif nécessaire.
                let positives = ((conclusion.fill * h.items() as f32).round() as usize).min(k);
                let mut gauge = Row::new().spacing(4);
                for i in 0..k {
                    let filled = i < positives;
                    gauge = gauge.push(
                        container(
                            text(if filled { "+" } else { "" })
                                .size(12)
                                .font(SEMIBOLD)
                                .color(c.on_accent),
                        )
                        .center_x(Length::Fill)
                        .height(20)
                        .width(Length::Fill)
                        .style(style::rounded_fill(
                            if filled { c.warning } else { c.chip },
                            4.0,
                        )),
                    );
                }
                boxed = boxed.push(gauge);
                if positives < k {
                    boxed = boxed.push(
                        text(format!(
                            "Il en faut encore {} positif{} sur {} élément{}.",
                            k - positives,
                            if k - positives > 1 { "s" } else { "" },
                            h.items(),
                            if h.items() > 1 { "s" } else { "" },
                        ))
                        .size(12)
                        .color(c.muted),
                    );
                }
                boxed = boxed.push(section("LES TESTS · dans l'ordre conseillé"));
                for t in h.tests.iter().filter_map(|t| catalogue::test(t)) {
                    boxed = boxed.push(test_row(c, editor, t, closed));
                }
            }
        }
        if !closed {
            boxed = boxed.push(
                button(text("Retirer cette hypothèse").size(12).color(c.muted))
                    .padding(0)
                    .style(style::tab(c, false))
                    .on_press(EditorMessage::HypothesisDismiss(h.code)),
            );
        }
        view = view.push(boxed).push(hline(c));
    }
    view.into()
}
