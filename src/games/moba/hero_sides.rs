pub const SENTINEL: u8 = 0;
pub const SCOURGE: u8 = 1;

pub const HERO_SIDES: &[(&str, u8)] = &[];

pub fn side_of(hero: &str) -> Option<u8> {
    HERO_SIDES.iter().find(|(name, _)| *name == hero).map(|&(_, side)| side)
}
