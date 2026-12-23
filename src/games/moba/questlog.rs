use std::collections::BTreeSet;

use super::action::{RuleAction, SettingKey};
use super::game::Game;
use super::scoreboard::{close_panel, Panel};

const PANEL: &str = "quest_log";
const TITLE: &str = "Credits and Contacts";
const CREDITS: &str = "This version producted by: DracoL1ch, Santy Keller
Special thanks to BlinD-HuNTeR, quq_CCCP, xpforever, K.U.R.T. and Kuarinofu.
It could never happen without oldschool stuff: ResQ, LordShinjo, Lemon.
Tons of people worked here before, including IceFrog.";

#[derive(Default)]
pub struct State {
    open: BTreeSet<u8>,
}

pub fn set_open(g: &mut Game, player: u8, open: bool) {
    if !open {
        if g.r.m.questlog.open.remove(&player) {
            close_panel(g, PANEL, Some(player));
        }
        return;
    }
    if g.r.m.questlog.open.insert(player) {
        Panel { id: PANEL.to_owned(), title: TITLE.to_owned(), text: CREDITS.to_owned(), ..Panel::default() }.show(g, Some(player));
    }
}

pub fn on_action(g: &mut Game, player: u8, action: &RuleAction) {
    if let RuleAction::Setting { key: SettingKey::QuestLog, value } = action {
        set_open(g, player, *value != 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::game::Out;
    use crate::games::moba::stats::fixture;

    #[test]
    fn the_log_opens_and_closes_for_the_player_who_asked() {
        let (mut w, mut r) = fixture::world(&[]);
        let g = &mut Game { w: &mut w, r: &mut r };
        for value in [1, 1, 0, 0] {
            on_action(g, 3, &RuleAction::Setting { key: SettingKey::QuestLog, value });
        }
        assert_eq!(g.r.out.len(), 2);
        let shown = g.r.out.iter().find_map(|out| if let Out::Event { text, .. } = out { Panel::decode(text) } else { None }).expect("the panel");
        assert!(["DracoL1ch", "BlinD-HuNTeR", "LordShinjo", "IceFrog"].iter().all(|name| shown.text.contains(name)));
        assert!(g.r.m.questlog.open.is_empty());
    }
}
