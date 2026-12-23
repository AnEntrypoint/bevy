use super::action::RuleAction;
use super::bounty;
use super::game::{Game, PLAYERS, TICKS};
use super::item_words;

const SECONDS: i64 = 4;
const FIELD: char = ';';

pub const PING_EVENT: &str = "ping";
pub const ITEM: u8 = 3;

pub struct Kind {
    pub name: &'static str,
    pub colour: &'static str,
    pub route: bool,
}

const fn kind(name: &'static str, colour: &'static str, route: bool) -> Kind {
    Kind { name, colour, route }
}

pub static KINDS: [Kind; 9] = [
    kind("ping", "#ffffff", false),
    kind("danger", "#ff4d4d", false),
    kind("on_my_way", "#7cc7ff", true),
    kind("item", "#ffd54f", false),
    kind("attack", "#ff9800", false),
    kind("help", "#66bb6a", false),
    kind("retreat", "#ba68c8", false),
    kind("vision", "#4dd0e1", false),
    kind("missing", "#bdbdbd", false),
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Note {
    pub kind: String,
    pub seconds: i64,
    pub colour: String,
    pub from: Option<(i64, i64)>,
    pub text: String,
}

impl Note {
    pub fn encode(&self) -> String {
        let from = self.from.map_or_else(String::new, |(x, y)| format!("{x},{y}"));
        [self.kind.as_str(), &self.seconds.to_string(), &self.colour, &from, &self.text].join(&FIELD.to_string())
    }

    pub fn decode(text: &str) -> Option<Note> {
        let mut parts = text.splitn(5, FIELD);
        let (kind, seconds, colour, from, body) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?, parts.next()?);
        Some(Note {
            kind: kind.to_owned(),
            seconds: seconds.parse().ok()?,
            colour: colour.to_owned(),
            from: from.split_once(',').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?))),
            text: body.to_owned(),
        })
    }
}

pub fn index_of(name: &str) -> Option<u8> {
    KINDS.iter().position(|k| k.name == name).and_then(|i| u8::try_from(i).ok())
}

pub fn known(kind: &str) -> bool {
    index_of(kind).is_some()
}

pub fn to_allies(g: &mut Game, of_player: u8, with_owner: bool, x: i64, y: i64, note: &Note) {
    let text = note.encode();
    for p in 0..PLAYERS {
        if g.seat_start(p).is_some() && (p != of_player || with_owner) && !g.hostile(p, of_player) {
            g.ui_event(PING_EVENT, Some(p), x, y, &text);
        }
    }
}

fn send(g: &mut Game, who: u8, index: u8, x: i64, y: i64, sender: Option<usize>, text: String) {
    let Some(spec) = KINDS.get(usize::from(index)) else { return };
    let from = sender.filter(|_| spec.route).map(|u| g.position(u));
    let note = Note { kind: spec.name.to_owned(), seconds: SECONDS, colour: spec.colour.to_owned(), from, text };
    to_allies(g, who, true, x, y, &note);
}

pub fn at(g: &mut Game, who: u8, kind: u8, x: i64, y: i64, sender: Option<usize>) {
    send(g, who, kind, x, y, sender, String::new());
}

fn item_status(g: &Game, hero: usize, slot: usize) -> Option<String> {
    let row = g.unit_items(hero).into_iter().find(|row| row.slot == slot)?;
    let title = item_words::title(&row.name);
    let ability = g.w.cat.items.get(row.index).and_then(|item| g.w.cat.abilities.get(usize::from(item.ability)));
    let Some(ability) = ability else { return Some(format!("{title}: passive")) };
    if row.cooldown > 0 {
        return Some(format!("{title}: {}s cooldown", (row.cooldown + TICKS - 1) / TICKS));
    }
    let short = i64::from(ability.energy) - g.mana(hero);
    if short > 0 {
        return Some(format!("{title}: {short} mana short"));
    }
    Some(format!("{title}: ready"))
}

pub fn item(g: &mut Game, who: u8, hero: usize, slot: usize) {
    let Some(text) = item_status(g, hero, slot) else { return };
    let (x, y) = g.position(hero);
    send(g, who, ITEM, x, y, None, text);
}

pub fn on_action(g: &mut Game, player: u8, action: &RuleAction) {
    let RuleAction::Ping { kind, x, y } = *action else { return };
    let hero = bounty::hero_of(g, player);
    if kind == ITEM {
        if let (Some(hero), Ok(slot)) = (hero, usize::try_from(x)) {
            item(g, player, hero, slot);
        }
        return;
    }
    at(g, player, kind, x, y, hero);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::game::Out;
    use crate::games::moba::stats::fixture;

    fn heard(g: &Game) -> Vec<(u8, i64, i64, Note)> {
        g.r.out
            .iter()
            .filter_map(|out| match out {
                Out::Event { name, player: Some(p), x, y, text } if name == PING_EVENT => Note::decode(text).map(|n| (*p, *x, *y, n)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_ping_reaches_the_senders_side_only_and_draws_its_route() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        let kind = index_of("on_my_way").expect("known");
        on_action(g, 0, &RuleAction::Ping { kind, x: 65_536 * 3, y: 65_536 * 4 });
        let rows = heard(g);
        assert!(!rows.is_empty() && rows.iter().all(|r| !g.hostile(r.0, 0)));
        assert!(rows.iter().any(|r| r.0 == 0));
        assert_eq!((rows[0].1, rows[0].2, rows[0].3.from), (65_536 * 3, 65_536 * 4, Some(g.position(hero))));
        assert_eq!(rows[0].3.colour, "#7cc7ff");
    }

    #[test]
    fn an_unknown_ping_or_an_empty_slot_says_nothing() {
        let (mut w, mut r) = fixture::world(&[0]);
        let g = &mut Game { w: &mut w, r: &mut r };
        on_action(g, 0, &RuleAction::Ping { kind: 200, x: 0, y: 0 });
        on_action(g, 0, &RuleAction::Ping { kind: ITEM, x: 5, y: 0 });
        assert!(heard(g).is_empty());
        assert!(known("missing") && !known("wave"));
        assert_eq!(index_of("item"), Some(ITEM));
    }
}
