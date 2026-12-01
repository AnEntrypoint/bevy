use super::super::fixed;
use super::super::units::Shield;

pub fn absorb(shield: &mut Shield, dmg: i32) -> i32 {
    if shield.cur <= 0 {
        return dmg;
    }
    let taken = dmg.min(shield.cur);
    shield.cur -= taken;
    shield.timed = (shield.timed - taken).max(0);
    dmg - taken
}

pub fn expire(shield: &mut Shield, ticks: u32) {
    if shield.until != 0 && ticks >= shield.until {
        shield.cur = (shield.cur - shield.timed).max(0);
        shield.timed = 0;
        shield.until = 0;
    }
}

pub fn bonus(shield: &mut Shield, ticks: u32, amount: i32, duration: i32, lock: i32, attributed: bool) -> bool {
    if lock > 0 && attributed {
        if ticks < shield.lock {
            return false;
        }
        shield.lock = ticks.saturating_add(lock as u32);
    }
    if amount > 0 {
        let added = fixed::from_int(amount);
        shield.cur = shield.cur.saturating_add(added);
        if duration > 0 {
            shield.timed = shield.timed.saturating_add(added);
            shield.until = ticks.saturating_add(duration as u32);
        }
    }
    true
}

pub struct ShieldRegen {
    pub shield_per_tick: i32,
    pub delay: u32,
}

pub fn regen(shield: &mut Shield, rule: ShieldRegen, ticks: u32, last_hit: u32, alive: bool) {
    if !alive || rule.shield_per_tick <= 0 || shield.cur >= shield.max {
        return;
    }
    if ticks.wrapping_sub(last_hit) < rule.delay {
        return;
    }
    shield.cur = shield.cur.saturating_add(fixed::from_int(rule.shield_per_tick)).min(shield.max);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shield_absorbs_then_passes_the_rest_through() {
        let mut s = Shield { cur: 10, max: 10, ..Shield::default() };
        assert_eq!(absorb(&mut s, 4), 0);
        assert_eq!(s.cur, 6);
        assert_eq!(absorb(&mut s, 9), 3);
        assert_eq!(s.cur, 0);
    }

    #[test]
    fn a_timed_shield_loses_its_timed_part_at_expiry() {
        let mut s = Shield { cur: 8, max: 8, timed: 5, until: 100, ..Shield::default() };
        expire(&mut s, 99);
        assert_eq!(s.cur, 8);
        expire(&mut s, 100);
        assert_eq!(s.cur, 3);
        assert_eq!(s.until, 0);
    }
}
