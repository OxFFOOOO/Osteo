//! Amener un élément à l'écran dans un défilement.
//!
//! Iced sait faire défiler jusqu'à une position (`scroll_to`), mais pas
//! jusqu'à un élément. On écrit donc une « opération » sur l'arbre des
//! widgets (comme `focus.rs`) : en un seul parcours, elle relève la zone
//! visible du défilement et la place de l'élément, puis calcule la position
//! où défiler. Rien ne bouge si l'élément est déjà en vue.

use iced::advanced::widget::operation::{Operation, Outcome, Scrollable};
use iced::advanced::widget::{Id, operate};
use iced::widget::operation::{AbsoluteOffset, scroll_to};
use iced::{Rectangle, Task, Vector};

/// Espace laissé au-dessus de l'élément une fois amené à l'écran.
const MARGIN: f32 = 16.0;

/// La position verticale où défiler pour voir le haut de `target`, ou
/// `None` s'il est déjà visible.
///
/// `view` : la zone visible du défilement ; `content` : son contenu (non
/// décalé) ; `offset` : le décalage actuel ; `target` : l'élément, dans les
/// coordonnées du contenu (non décalées), comme Iced les donne.
pub fn offset_to_show(
    view: Rectangle,
    content: Rectangle,
    offset: f32,
    target: Rectangle,
) -> Option<f32> {
    // Ce qu'on voit du contenu : de `offset` à `offset + hauteur visible`.
    let top = target.y - content.y;
    let visible = offset..offset + view.height;
    // Assez visible : son haut est dans la zone, avec la marge.
    if top >= visible.start && top + MARGIN <= visible.end {
        return None;
    }
    let max = (content.height - view.height).max(0.0);
    Some((top - MARGIN).clamp(0.0, max))
}

/// L'opération : relève le défilement `page` et l'élément `target`.
struct Measure {
    page: Id,
    target: Id,
    view: Option<(Rectangle, Rectangle, f32)>,
    found: Option<Rectangle>,
}

impl Operation<Option<f32>> for Measure {
    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        content_bounds: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        if id == Some(&self.page) {
            self.view = Some((bounds, content_bounds, translation.y));
        }
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&self.target) {
            self.found = Some(bounds);
        }
    }

    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<Option<f32>>)) {
        operate(self);
    }

    fn finish(&self) -> Outcome<Option<f32>> {
        match (self.view, self.found) {
            (Some((view, content, offset)), Some(target)) => {
                Outcome::Some(offset_to_show(view, content, offset, target))
            }
            _ => Outcome::Some(None),
        }
    }
}

/// Fait défiler `page` pour que le haut de `target` soit visible.
pub fn reveal<T: Send + 'static>(page: impl Into<Id>, target: impl Into<Id>) -> Task<T> {
    let page = page.into();
    let measure = Measure {
        page: page.clone(),
        target: target.into(),
        view: None,
        found: None,
    };
    operate(measure).then(move |offset| match offset {
        Some(y) => scroll_to(
            page.clone(),
            AbsoluteOffset {
                x: None,
                y: Some(y),
            },
        ),
        None => Task::none(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(y: f32, height: f32) -> Rectangle {
        Rectangle {
            x: 0.0,
            y,
            width: 100.0,
            height,
        }
    }

    #[test]
    fn deja_visible_rien_ne_bouge() {
        // Vue de 500 px en haut d'un contenu de 2000 px ; carte à 200 px.
        assert_eq!(
            offset_to_show(
                rect(60.0, 500.0),
                rect(60.0, 2000.0),
                0.0,
                rect(260.0, 300.0)
            ),
            None
        );
    }

    #[test]
    fn plus_bas_on_defile_jusqu_a_elle() {
        // Carte à 1200 px du haut du contenu : on défile à 1200 − marge.
        assert_eq!(
            offset_to_show(
                rect(60.0, 500.0),
                rect(60.0, 2000.0),
                0.0,
                rect(1260.0, 300.0)
            ),
            Some(1200.0 - MARGIN)
        );
        // Déjà passée (on a défilé au-delà) : on remonte.
        assert_eq!(
            offset_to_show(
                rect(60.0, 500.0),
                rect(60.0, 2000.0),
                1500.0,
                rect(1260.0, 300.0)
            ),
            Some(1200.0 - MARGIN)
        );
    }

    #[test]
    fn jamais_au_dela_de_la_fin() {
        // Carte tout en bas : on s'arrête à la fin du contenu.
        assert_eq!(
            offset_to_show(
                rect(0.0, 500.0),
                rect(0.0, 2000.0),
                0.0,
                rect(1900.0, 100.0)
            ),
            Some(1500.0)
        );
    }
}
