use std::collections::BTreeMap;

use crate::games::moba::chat::{CAMERA_DISTANCE_EVENT, CAMERA_LOCK_EVENT};
use crate::games::moba::hud::INFO_EVENT;
use crate::games::moba::scoreboard::{Panel, PANEL_CLOSED_EVENT, PANEL_EVENT};
use crate::games::moba::seat_colours::SEAT_EVENT;
use crate::shell::seam::{OutEvent, PlayerId};

type Subject = (&'static str, Option<PlayerId>, String);

fn subject(event: &OutEvent) -> Option<Subject> {
    let OutEvent::Event { name, player, x, text, .. } = event else { return None };
    let panel = || Panel::decode(text).map(|panel| panel.id);
    let (kind, which) = match name.as_str() {
        INFO_EVENT => (INFO_EVENT, panel()?),
        PANEL_EVENT => (PANEL_EVENT, panel()?),
        PANEL_CLOSED_EVENT => (PANEL_EVENT, text.clone()),
        SEAT_EVENT => (SEAT_EVENT, x.to_string()),
        CAMERA_DISTANCE_EVENT => (CAMERA_DISTANCE_EVENT, String::new()),
        CAMERA_LOCK_EVENT => (CAMERA_LOCK_EVENT, String::new()),
        _ => return None,
    };
    Some((kind, *player, which))
}

#[derive(Default)]
pub struct Standing {
    latest: BTreeMap<Subject, (u64, OutEvent)>,
    heard: u64,
}

impl Standing {
    pub fn keep(&mut self, events: Vec<OutEvent>) {
        for event in events {
            if let Some(subject) = subject(&event) {
                self.heard += 1;
                self.latest.insert(subject, (self.heard, event));
            }
        }
    }

    pub fn take(&mut self) -> Vec<OutEvent> {
        let mut events: Vec<(u64, OutEvent)> = std::mem::take(&mut self.latest).into_values().collect();
        events.sort_by_key(|&(at, _)| at);
        events.into_iter().map(|(_, event)| event).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(name: &str, player: Option<PlayerId>, x: i64, text: &str) -> OutEvent {
        OutEvent::Event { name: name.to_owned(), player, x, y: 0, text: text.to_owned() }
    }

    fn panel(name: &str, player: Option<PlayerId>, id: &str, title: &str) -> OutEvent {
        told(name, player, 0, &Panel { id: id.to_owned(), title: title.to_owned(), ..Panel::default() }.encode())
    }

    #[test]
    fn what_stays_on_the_screen_is_kept_once_in_its_last_form_and_a_moment_is_not() {
        let mut standing = Standing::default();
        standing.keep(vec![
            panel(INFO_EVENT, Some(1), "post", "first"),
            told("feedback", Some(1), 0, "no gold"),
            OutEvent::Message { to: None, text: "first blood".to_owned(), seconds: 3.0 },
            panel(PANEL_EVENT, Some(1), "scores", "open"),
            told(SEAT_EVENT, None, 3, "Player 4"),
            told(SEAT_EVENT, None, 4, "Player 5"),
        ]);
        standing.keep(vec![panel(INFO_EVENT, Some(2), "post", "other seat"), told(PANEL_CLOSED_EVENT, Some(1), 0, "scores"), panel(INFO_EVENT, Some(1), "post", "last")]);
        let expected = vec![
            told(SEAT_EVENT, None, 3, "Player 4"),
            told(SEAT_EVENT, None, 4, "Player 5"),
            panel(INFO_EVENT, Some(2), "post", "other seat"),
            told(PANEL_CLOSED_EVENT, Some(1), 0, "scores"),
            panel(INFO_EVENT, Some(1), "post", "last"),
        ];
        assert_eq!(standing.take(), expected);
        assert!(standing.take().is_empty());
    }
}
