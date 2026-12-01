use std::collections::BTreeSet;

use bevy::prelude::Resource;

use super::seam::{Order, PlayerId};

#[derive(Resource, Default, Debug)]
pub struct Selection(pub BTreeSet<u32>);

pub const MOVE: u8 = 0;

pub fn move_orders(selection: &Selection, owner_of: impl Fn(u32) -> Option<PlayerId>, player: PlayerId, x: i32, y: i32) -> Vec<Order> {
    selection
        .0
        .iter()
        .filter(|&&unit| owner_of(unit) == Some(player))
        .map(|&unit| Order { player, unit, kind: MOVE, x, y })
        .collect()
}

pub fn select_owned(units: &[u32], owner_of: impl Fn(u32) -> Option<PlayerId>, player: PlayerId) -> Selection {
    Selection(units.iter().copied().filter(|&u| owner_of(u) == Some(player)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_move_only_orders_the_players_own_selected_units() {
        let sel = Selection([1, 2, 3].into_iter().collect());
        let owner = |u: u32| Some(if u == 2 { 1 } else { 0 });
        let orders = move_orders(&sel, owner, 0, 10, 20);
        assert_eq!(orders.iter().map(|o| o.unit).collect::<Vec<_>>(), vec![1, 3]);
        assert!(orders.iter().all(|o| o.x == 10 && o.y == 20));
    }

    #[test]
    fn selecting_keeps_only_owned_units() {
        let sel = select_owned(&[4, 5], |u| Some(if u == 4 { 0 } else { 1 }), 0);
        assert_eq!(sel.0.into_iter().collect::<Vec<_>>(), vec![4]);
    }
}
