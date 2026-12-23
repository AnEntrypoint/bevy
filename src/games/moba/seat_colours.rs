use super::game::{Game, PLAYERS};

const SENTINEL: [u32; 5] = [0x0042ff, 0x1ce6b9, 0x540081, 0xfffc01, 0xff8000];
const SCOURGE: [u32; 5] = [0xe55bb0, 0x959697, 0x7ebff1, 0x106246, 0x4e2a04];
const UNSEATED: u32 = 0xffffff;
pub const SIDE_COLOURS: [u32; 2] = [0x8cbfff, 0xff9980];
pub const SIDE_OPEN: [&str; 2] = ["|c008cbfff", "|c00ff9980"];

pub const SEAT_EVENT: &str = "seat";

#[derive(Default)]
pub struct State {
    applied: bool,
}

pub fn colour_of(player: u8) -> u32 {
    let side = if player % 2 == 0 { &SENTINEL } else { &SCOURGE };
    side.get(usize::from(player / 2)).copied().unwrap_or(UNSEATED)
}

pub fn colour_text(player: u8) -> String {
    format!("#{:06x}", colour_of(player))
}

pub fn name_of(player: u8) -> String {
    format!("Player {}", u16::from(player) + 1)
}

pub fn on_tick(g: &mut Game) {
    if g.r.m.seat_colours.applied || g.ticks() < 1 {
        return;
    }
    g.r.m.seat_colours.applied = true;
    for player in 0..PLAYERS {
        if g.seat_start(player).is_some() {
            g.ui_event(SEAT_EVENT, None, i64::from(player), i64::from(colour_of(player)), &name_of(player));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::stats::fixture;

    #[test]
    fn even_seats_take_the_first_sides_colours_and_odd_seats_the_others() {
        assert_eq!([0, 1, 2, 9].map(colour_text), ["#0042ff", "#e55bb0", "#1ce6b9", "#4e2a04"]);
        assert_eq!(name_of(9), "Player 10");
    }

    #[test]
    fn the_code_that_colours_a_side_in_a_message_is_the_colour_of_the_side() {
        assert_eq!(SIDE_COLOURS.map(|colour| format!("|c00{colour:06x}")), SIDE_OPEN);
    }

    #[test]
    fn seats_are_named_once() {
        let (mut w, mut r) = fixture::world(&[]);
        let g = &mut Game { w: &mut w, r: &mut r };
        on_tick(g);
        let named = g.r.out.len();
        assert_eq!(named, (0..PLAYERS).filter(|&p| g.seat_start(p).is_some()).count());
        on_tick(g);
        assert_eq!(g.r.out.len(), named);
    }
}
