//! Tab et Maj+Tab : passer d'un champ de saisie à l'autre.
//!
//! Iced sait déjà donner le focus au champ suivant (`focus_next`), mais ne
//! boucle pas : après le dernier champ, plus rien n'a le focus. On écrit donc
//! notre propre « opération » sur l'arbre des widgets :
//! 1. compter les champs focalisables et repérer celui qui a le focus ;
//! 2. parcourir à nouveau l'arbre et donner le focus au bon champ.
//!
//! Seuls les champs de saisie (`text_input`, `text_editor`) sont
//! focalisables dans Iced : ce sont exactement les « zones où écrire ».
//! L'ordre est celui de l'affichage, sans rien à déclarer écran par écran.

use iced::advanced::widget::operation::focusable::{Count, Focusable, count};
use iced::advanced::widget::operation::{self, Operation};
use iced::advanced::widget::{Id, operate};
use iced::keyboard::{self, Key, key::Named};
use iced::{Event, Rectangle, Task, event, window};

use crate::app::Message;
use crate::model::clinical::{Outcome, Side};
use crate::ui::consultation_editor::TestKey;

/// L'index du champ qui doit recevoir le focus, parmi `total` champs.
/// `None` : aucun champ à l'écran.
pub fn next_index(focused: Option<usize>, total: usize, forward: bool) -> Option<usize> {
    if total == 0 {
        return None;
    }
    Some(match (focused, forward) {
        (None, true) => 0,
        (None, false) => total - 1,
        // `% total` : après le dernier, on revient au premier.
        (Some(i), true) => (i + 1) % total,
        (Some(i), false) => (i + total - 1) % total,
    })
}

/// Seconde passe : seul le champ numéro `target` garde (ou prend) le focus.
struct FocusAt {
    target: Option<usize>,
    current: usize,
}

impl Operation for FocusAt {
    fn focusable(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
        if Some(self.current) == self.target {
            state.focus();
        } else {
            state.unfocus();
        }
        self.current += 1;
    }

    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }
}

fn forward(count: Count) -> FocusAt {
    FocusAt {
        target: next_index(count.focused, count.total, true),
        current: 0,
    }
}

fn backward(count: Count) -> FocusAt {
    FocusAt {
        target: next_index(count.focused, count.total, false),
        current: 0,
    }
}

/// Donne le focus au champ suivant (`forward`) ou précédent, en bouclant.
pub fn cycle<T: Send + 'static>(forward_: bool) -> Task<T> {
    // `then` attend une fonction simple (pas de variable capturée) : d'où
    // les deux fonctions `forward` et `backward`.
    let next: fn(Count) -> FocusAt = if forward_ { forward } else { backward };
    operate(operation::then(count(), next)).discard()
}

/// Une touche de caractère de la grille des tests cliniques.
fn test_key(ch: &str) -> Option<TestKey> {
    Some(match ch.to_lowercase().as_str() {
        "+" | "=" => TestKey::Outcome(Outcome::Positive),
        "-" | "−" => TestKey::Outcome(Outcome::Negative),
        "?" => TestKey::Outcome(Outcome::Inconclusive),
        "d" => TestKey::Side(Side::Right),
        "g" => TestKey::Side(Side::Left),
        "b" => TestKey::Side(Side::Both),
        "i" => TestKey::Sheet,
        _ => return None,
    })
}

/// Traduit une touche en message : Tab → suivant, Maj+Tab → précédent.
///
/// Le statut de l'événement est ignoré exprès : aucun champ d'Iced n'insère
/// de tabulation, et un champ qui « capturerait » la touche ne doit pas
/// empêcher de changer de champ.
pub fn key_to_message(event: Event, status: event::Status, _window: window::Id) -> Option<Message> {
    match event {
        // Échap ferme la fenêtre ouverte (envoi d'une facture).
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Named(Named::Escape),
            ..
        }) => Some(Message::Escape),
        // Ctrl K, de n'importe où (même dans un champ) : la recherche.
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Character(ref ch),
            modifiers,
            ..
        }) if modifiers.control() && !modifiers.alt() && ch.eq_ignore_ascii_case("k") => {
            Some(Message::OpenPatientSearch)
        }
        // ↑ / ↓ qu'aucun champ n'a pris : la ligne mise en avant dans la
        // recherche (sans effet ailleurs).
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Named(Named::ArrowDown),
            ..
        }) if status == event::Status::Ignored => Some(Message::SearchMove(1)),
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Named(Named::ArrowUp),
            ..
        }) if status == event::Status::Ignored => Some(Message::SearchMove(-1)),
        // Les touches de la grille des tests cliniques, quand aucun champ
        // n'a pris la touche (l'application ne s'en sert que si une
        // consultation est affichée).
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Named(Named::Backspace | Named::Delete),
            ..
        }) if status == event::Status::Ignored => Some(Message::TestKey(TestKey::Clear)),
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Character(ref ch),
            modifiers,
            ..
        }) if status == event::Status::Ignored
            && !modifiers.control()
            && !modifiers.alt()
            && !modifiers.logo() =>
        {
            test_key(ch).map(Message::TestKey)
        }
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Named(Named::Tab),
            modifiers,
            ..
        }) => Some(if modifiers.shift() {
            Message::FocusPrevious
        } else {
            Message::FocusNext
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::keyboard::{Location, Modifiers, key::Physical};

    #[test]
    fn champ_suivant_et_precedent_en_boucle() {
        assert_eq!(next_index(None, 0, true), None);
        assert_eq!(next_index(None, 5, true), Some(0));
        assert_eq!(next_index(None, 5, false), Some(4));
        assert_eq!(next_index(Some(1), 5, true), Some(2));
        assert_eq!(
            next_index(Some(4), 5, true),
            Some(0),
            "après le dernier : le premier"
        );
        assert_eq!(
            next_index(Some(0), 5, false),
            Some(4),
            "avant le premier : le dernier"
        );
        assert_eq!(next_index(Some(0), 1, true), Some(0));
    }

    fn press(key: Key, modifiers: Modifiers) -> Event {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
            location: Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        })
    }

    #[test]
    fn touches_reconnues() {
        let tab = Key::Named(Named::Tab);
        for status in [event::Status::Ignored, event::Status::Captured] {
            let msg = key_to_message(
                press(tab.clone(), Modifiers::empty()),
                status,
                window::Id::unique(),
            );
            assert!(matches!(msg, Some(Message::FocusNext)));
            let msg = key_to_message(
                press(tab.clone(), Modifiers::SHIFT),
                status,
                window::Id::unique(),
            );
            assert!(matches!(msg, Some(Message::FocusPrevious)));
        }
        let enter = press(Key::Named(Named::Enter), Modifiers::empty());
        assert!(key_to_message(enter, event::Status::Ignored, window::Id::unique()).is_none());
        let a = press(Key::Character("a".into()), Modifiers::empty());
        assert!(key_to_message(a, event::Status::Ignored, window::Id::unique()).is_none());
    }

    #[test]
    fn ctrl_k_et_fleches_de_la_recherche() {
        let id = window::Id::unique;
        // Ctrl K, même quand un champ a pris la touche ; « K » majuscule aussi.
        for (key, status) in [
            ("k", event::Status::Ignored),
            ("k", event::Status::Captured),
            ("K", event::Status::Ignored),
        ] {
            let msg = key_to_message(
                press(Key::Character(key.into()), Modifiers::CTRL),
                status,
                id(),
            );
            assert!(matches!(msg, Some(Message::OpenPatientSearch)), "{key}");
        }
        // K seul ou Ctrl+Alt+K (AltGr) : rien.
        let k = press(Key::Character("k".into()), Modifiers::empty());
        assert!(key_to_message(k, event::Status::Ignored, id()).is_none());
        let altgr = press(Key::Character("k".into()), Modifiers::CTRL | Modifiers::ALT);
        assert!(key_to_message(altgr, event::Status::Ignored, id()).is_none());
        // Flèches : seulement si aucun champ ne les a prises.
        let down = || press(Key::Named(Named::ArrowDown), Modifiers::empty());
        assert!(matches!(
            key_to_message(down(), event::Status::Ignored, id()),
            Some(Message::SearchMove(1))
        ));
        assert!(key_to_message(down(), event::Status::Captured, id()).is_none());
        let up = press(Key::Named(Named::ArrowUp), Modifiers::empty());
        assert!(matches!(
            key_to_message(up, event::Status::Ignored, id()),
            Some(Message::SearchMove(-1))
        ));
    }
}
