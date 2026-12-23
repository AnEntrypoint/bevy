use super::action::RuleAction;
use super::game::Game;
use super::units;

pub const TALENT_LEVELS: [i64; 4] = [10, 15, 20, 25];
const TALENT_SIDES: u8 = 2;
const FIRST_TALENT_BIT: u8 = 2;
const TALENT_CARRIER: &str = "_talents";

pub fn is_carrier(ability: &str) -> bool {
    ability.ends_with(TALENT_CARRIER)
}

fn open_bit(bits: i64, character_level: i64, tier: u8, side: u8) -> Option<u8> {
    let needed = *TALENT_LEVELS.get(usize::from(tier))?;
    if side >= TALENT_SIDES || character_level < needed {
        return None;
    }
    let first = FIRST_TALENT_BIT + 2 * tier;
    let taken = (bits >> first) & 0b11 != 0;
    (!taken).then_some(first + side)
}

pub fn taken(bits: i64, tier: u8) -> Option<u8> {
    (0..TALENT_SIDES).find(|side| (bits >> (FIRST_TALENT_BIT + 2 * tier + side)) & 1 == 1)
}

pub fn on_action(g: &mut Game, player: u8, action: &RuleAction) {
    let RuleAction::Talent { unit, tier, side } = *action else { return };
    if !units::own(g, unit, player) {
        return;
    }
    let bits = i64::from(g.upgrade_bits(unit));
    if let Some(bit) = open_bit(bits, g.character_level(unit), tier, side) {
        g.set_upgrade_bit(unit, bit.into(), true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_talent_opens_at_its_level_and_a_tier_is_chosen_once() {
        assert_eq!(open_bit(0, 9, 0, 0), None, "the first tier waits for level ten");
        assert_eq!(open_bit(0, 10, 0, 1), Some(3));
        assert_eq!(open_bit(1 << 2, 10, 0, 1), None, "the tier's other side is taken");
        assert_eq!(open_bit(1 << 2, 25, 3, 0), Some(8));
        assert_eq!(open_bit(0, 25, 4, 0), None);
        assert_eq!(open_bit(0, 25, 0, 2), None);
        assert_eq!(taken(1 << 3, 0), Some(1));
        assert_eq!(taken(1 << 3, 1), None);
    }
}
