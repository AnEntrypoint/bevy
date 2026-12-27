use super::frames::WireOrder;
use super::past::{Tick, TickLog};
use super::standing::Standing;
use crate::shell::seam::{Engine, Order, OutEvent};

pub const BULK_TICKS: u64 = 64;
const BULK_LEAST: u64 = 2;
const MENDS_MAX: u32 = 3;
const CUSHION_MAX: u64 = 32;
const CUSHION_STEP: u64 = 3;
const WINDOW_STEPS: u32 = 160;
const SLACK_TICKS: u64 = 4;
const HURRY_SHARE: u64 = 16;

pub fn order_of(w: &WireOrder) -> Order {
    Order { player: w.player, unit: w.unit, kind: w.cmd, x: w.x, y: w.y, aux: w.aux }
}

pub fn wire_of(o: &Order) -> WireOrder {
    WireOrder { player: o.player, cmd: o.kind, unit: o.unit, x: o.x, y: o.y, aux: o.aux }
}

pub fn advance(engine: &mut dyn Engine, orders: &[Order]) -> Option<String> {
    let before = engine.tick_number();
    let why = engine.tick(orders).err()?;
    if engine.tick_number() != before {
        return Some(why);
    }
    engine.tick(&[]).err().or(Some(why))
}

pub type Remake<'a> = &'a mut dyn FnMut() -> Option<Box<dyn Engine>>;
pub type Spare<'a> = &'a mut dyn FnMut() -> bool;

#[derive(Default)]
pub struct Ran {
    pub ticks: Vec<(u64, Vec<WireOrder>)>,
    pub out: Vec<OutEvent>,
    pub mismatches: u32,
    pub mended: u32,
    pub error: Option<String>,
}

#[derive(Default)]
struct Pace {
    cushion: u64,
    lowest: u64,
    steps: u32,
    dry: bool,
    rests: bool,
}

impl Pace {
    fn quota(&mut self, backlog: u64) -> u64 {
        if backlog == 0 {
            if !self.dry {
                self.cushion = (self.cushion + CUSHION_STEP).min(CUSHION_MAX);
            }
            self.dry = true;
            return 0;
        }
        self.dry = false;
        self.lowest = if self.steps == 0 { backlog } else { self.lowest.min(backlog) };
        self.steps += 1;
        if self.steps == WINDOW_STEPS {
            self.steps = 0;
            if self.lowest * 2 > self.cushion {
                self.cushion = self.cushion.saturating_sub(1);
            }
        }
        if backlog > self.cushion + SLACK_TICKS {
            return 2 + (backlog - self.cushion) / HURRY_SHARE;
        }
        if backlog * 2 < self.cushion {
            self.rests = !self.rests;
            return u64::from(!self.rests);
        }
        1
    }
}

struct Shadow {
    engine: Option<Box<dyn Engine>>,
    log: TickLog,
    standing: Standing,
}

pub struct Follow {
    first: u64,
    main: TickLog,
    standing: Standing,
    shadow: Option<Shadow>,
    pace: Pace,
    mends: u32,
    hopeless: bool,
    history_due: bool,
}

fn went_astray(engine: &dyn Engine, tick: u64, record: &Tick) -> bool {
    u64::from(engine.tick_number()) != tick + 1 || record.hash.is_some_and(|hash| hash != engine.hash())
}

fn play(engine: &mut dyn Engine, record: &Tick) -> Option<String> {
    let orders: Vec<Order> = record.orders.iter().map(order_of).collect();
    advance(engine, &orders)
}

impl Follow {
    pub fn new(first: u64) -> Follow {
        Follow { first, main: TickLog::new(first), standing: Standing::default(), shadow: None, pace: Pace::default(), mends: 0, hopeless: false, history_due: false }
    }

    pub fn stream(&mut self, tick: u64, record: Tick) {
        if let Some(shadow) = &mut self.shadow {
            shadow.log.stream(tick, record.clone());
        }
        self.main.stream(tick, record);
    }

    pub fn past(&mut self, tick: u64, orders: Vec<WireOrder>) {
        if let Some(shadow) = &mut self.shadow {
            shadow.log.past(tick, orders.clone());
        }
        self.main.past(tick, orders);
    }

    pub fn past_until(&mut self, from: u64, until: u64, hash: Option<u64>) {
        if let Some(shadow) = &mut self.shadow {
            shadow.log.past_until(from, until, hash);
        }
        self.main.past_until(from, until, hash);
    }

    pub fn known_until(&self) -> u64 {
        self.shadow.as_ref().map_or(self.main.complete(), |shadow| shadow.log.complete().min(self.main.complete()))
    }

    pub fn next(&self) -> u64 {
        self.main.next()
    }

    pub fn heard_until(&self) -> u64 {
        self.main.heard_until()
    }

    pub fn behind(&self) -> u64 {
        self.main.backlog()
    }

    pub fn is_mending(&self) -> bool {
        self.shadow.is_some()
    }

    pub fn take_history_due(&mut self) -> bool {
        std::mem::take(&mut self.history_due)
    }

    pub fn step(&mut self, engine: &mut Box<dyn Engine>, remake: Remake, spare: Spare) -> Ran {
        let mut ran = Ran::default();
        let backlog = self.main.backlog();
        let bulk = backlog > BULK_TICKS;
        let quota = self.pace.quota(backlog).min(if bulk { BULK_LEAST } else { BULK_TICKS });
        let mut done = 0;
        while done < quota || (bulk && spare()) {
            let Some((tick, record)) = self.main.take() else { break };
            done += 1;
            ran.error = play(engine.as_mut(), &record).or(ran.error.take());
            let events = engine.take_out();
            if self.main.backlog() <= BULK_TICKS {
                ran.out.extend(self.standing.take());
                ran.out.extend(events);
            } else {
                self.standing.keep(events);
            }
            if self.shadow.is_none() && !self.hopeless && went_astray(engine.as_ref(), tick, &record) {
                ran.mismatches += 1;
                self.begin_mend(&mut ran);
            }
            ran.ticks.push((tick, record.orders));
        }
        self.mend(engine, remake, spare, &mut ran);
        ran
    }

    fn begin_mend(&mut self, ran: &mut Ran) {
        if self.mends == MENDS_MAX {
            return self.give_up(ran, "this device computes a different match than the host");
        }
        self.mends += 1;
        self.shadow = Some(Shadow { engine: None, log: TickLog::new(self.first), standing: Standing::default() });
        self.history_due = true;
    }

    fn give_up(&mut self, ran: &mut Ran, why: &str) {
        self.hopeless = true;
        self.shadow = None;
        ran.error = Some(why.to_owned());
    }

    fn mend(&mut self, engine: &mut Box<dyn Engine>, remake: Remake, spare: Spare, ran: &mut Ran) {
        let Some(mut shadow) = self.shadow.take() else { return };
        if shadow.log.backlog() == 0 {
            self.shadow = Some(shadow);
            return;
        }
        let Some(mut fresh) = shadow.engine.take().or_else(remake) else {
            return self.give_up(ran, "the match differs from the host's and no second engine is at hand");
        };
        while shadow.log.next() < self.main.next() && spare() {
            let Some((tick, record)) = shadow.log.take() else { break };
            play(fresh.as_mut(), &record);
            shadow.standing.keep(fresh.take_out());
            if went_astray(fresh.as_ref(), tick, &record) {
                ran.mismatches += 1;
                return self.give_up(ran, "replaying the host's orders gives a different match than the host's");
            }
        }
        if shadow.log.next() == self.main.next() {
            *engine = fresh;
            ran.mended += 1;
            self.standing.keep(shadow.standing.take());
            if self.main.backlog() <= BULK_TICKS {
                ran.out.extend(self.standing.take());
            }
            return;
        }
        shadow.engine = Some(fresh);
        self.shadow = Some(shadow);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::seam::{PlayerId, UnitView, ORDER_MOVE};
    use jayzee_engine::bots::Bots;

    #[derive(Clone, Default)]
    struct Adder {
        ticks: u32,
        sum: u64,
    }

    impl Engine for Adder {
        fn tick(&mut self, accepted: &[Order]) -> Result<(), String> {
            for order in accepted {
                if order.kind != ORDER_MOVE {
                    return Err("only moves add up".to_owned());
                }
                self.sum = self.sum.wrapping_mul(31).wrapping_add(order.x as u64);
            }
            self.ticks += 1;
            Ok(())
        }
        fn tick_number(&self) -> u32 { self.ticks }
        fn hash(&self) -> u64 { self.sum.wrapping_mul(31).wrapping_add(u64::from(self.ticks)) }
        fn owner_of(&self, _: u32) -> Option<PlayerId> { None }
        fn view(&self, _: PlayerId) -> Vec<UnitView> { Vec::new() }
        fn units_of(&self, _: PlayerId) -> Vec<u32> { Vec::new() }
        fn bot_orders(&mut self, _: &mut Bots, _: u32) -> Vec<Order> { Vec::new() }
    }

    fn adder() -> Option<Box<dyn Engine>> {
        Some(Box::new(Adder::default()))
    }

    fn history(ticks: u64) -> (Vec<Tick>, u64) {
        let mut engine = Adder::default();
        let records = (0..ticks)
            .map(|tick| {
                let orders: Vec<Order> = (0..tick % 3).map(|k| Order::new(0, 1, ORDER_MOVE, (tick * 7 + k) as i32, 0)).collect();
                engine.tick(&orders).unwrap();
                Tick { orders: orders.iter().map(wire_of).collect(), hash: (tick % 8 == 7).then(|| engine.hash()) }
            })
            .collect();
        (records, engine.hash())
    }

    #[test]
    fn a_refused_order_still_ends_the_tick() {
        let mut engine = Adder::default();
        let orders = [Order::new(0, 1, ORDER_MOVE, 5, 0), Order::new(0, 1, 99, 0, 0)];
        assert!(advance(&mut engine, &orders).is_some());
        assert_eq!((engine.ticks, engine.sum), (1, 5));
        assert!(advance(&mut engine, &orders[..1]).is_none());
        assert_eq!(engine.ticks, 2);
    }

    #[test]
    fn a_follower_that_went_astray_replays_the_history_beside_the_match_and_swaps() {
        let (records, hash) = history(400);
        let mut engine: Box<dyn Engine> = Box::new(Adder { ticks: 0, sum: 1 });
        let mut follow = Follow::new(0);
        for (tick, record) in records.iter().enumerate().take(300) {
            follow.stream(tick as u64, record.clone());
        }
        let ran = follow.step(&mut engine, &mut adder, &mut || true);
        assert_eq!((ran.ticks.len(), ran.mismatches, ran.mended), (300, 1, 0));
        assert!(follow.is_mending() && follow.take_history_due() && !follow.take_history_due());
        assert_eq!(follow.known_until(), 0);
        for (tick, record) in records.iter().enumerate().skip(300) {
            follow.stream(tick as u64, record.clone());
        }
        for (tick, record) in records.iter().enumerate().take(350) {
            follow.past(tick as u64, record.orders.clone());
        }
        follow.past_until(0, 350, None);
        let (mut mended, mut steps) = (0, 0);
        while mended == 0 {
            let mut left = 40;
            let ran = follow.step(&mut engine, &mut adder, &mut || {
                left -= 1;
                left > 0
            });
            assert_eq!(ran.mismatches, 0);
            mended += ran.mended;
            steps += 1;
            assert!(steps < 200, "the second engine catches up");
        }
        while engine.tick_number() < 400 {
            follow.step(&mut engine, &mut adder, &mut || true);
        }
        assert_eq!(engine.hash(), hash);
        assert!(!follow.is_mending());
    }

    #[test]
    fn a_long_history_is_replayed_inside_the_budget_and_always_faster_than_the_match_goes_on() {
        let (records, hash) = history(5000);
        let mut engine: Box<dyn Engine> = Box::new(Adder::default());
        let mut follow = Follow::new(0);
        for (tick, record) in records.iter().enumerate() {
            follow.past(tick as u64, record.orders.clone());
        }
        follow.past_until(0, 5000, Some(hash));
        assert_eq!(follow.step(&mut engine, &mut adder, &mut || false).ticks.len() as u64, BULK_LEAST, "a page without a moment to spare still gains");
        let mut left = 100;
        let ran = follow.step(&mut engine, &mut adder, &mut || {
            left -= 1;
            left >= 0
        });
        assert_eq!(ran.ticks.len() as u64, BULK_LEAST + 100);
        assert_eq!((follow.next(), follow.heard_until()), (2 * BULK_LEAST + 100, 5000));
        while follow.behind() > 0 {
            assert_eq!(follow.step(&mut engine, &mut adder, &mut || true).mismatches, 0);
        }
        assert_eq!(engine.hash(), hash);
    }

    #[test]
    fn the_report_of_a_match_that_ended_in_the_past_reaches_the_page_that_catches_up() {
        use crate::games::moba::hud::{INFO_EVENT, ITEMS};
        use crate::games::moba::live::MobaEngine;
        use crate::games::moba::post_view::REPORT;
        use crate::games::moba::scoreboard::Panel;
        use crate::games::moba::witness::MOBA;
        let mut ended = MobaEngine::new(jayzee_engine::adapter::load_native(MOBA.image, MOBA.rules, 1024).expect("the pack loads"));
        ended.draft_heroes(&[0, 1]);
        ended.world.declare_winner(1);
        let mut engine: Box<dyn Engine> = Box::new(ended);
        let mut follow = Follow::new(0);
        let ticks = BULK_TICKS + 40;
        (0..ticks).for_each(|tick| follow.past(tick, Vec::new()));
        follow.past_until(0, ticks, None);
        let (mut during, mut after) = (Vec::new(), Vec::new());
        while follow.behind() > 0 {
            engine.hud(0);
            let bulk = follow.behind() > BULK_TICKS + BULK_LEAST;
            let ran = follow.step(&mut engine, &mut || None, &mut || false);
            if bulk { &mut during } else { &mut after }.extend(ran.out);
        }
        let reports = |events: &[OutEvent]| {
            let panels = events.iter().filter_map(|event| match event {
                OutEvent::Event { name, player: Some(0), text, .. } if name == INFO_EVENT => Panel::decode(text),
                _ => None,
            });
            panels.filter(|panel| panel.id == REPORT || panel.id == ITEMS).map(|panel| panel.id).collect::<std::collections::BTreeSet<String>>()
        };
        assert!(during.is_empty(), "nothing is shown while the past runs: {during:?}");
        assert_eq!(reports(&after).into_iter().collect::<Vec<_>>(), [ITEMS, REPORT]);
    }

    #[test]
    fn an_empty_buffer_stops_the_follower_and_then_widens_its_cushion() {
        let mut pace = Pace::default();
        assert_eq!(pace.quota(1), 1);
        assert_eq!((pace.quota(0), pace.quota(0), pace.cushion), (0, 0, CUSHION_STEP));
        assert_eq!(pace.quota(1) + pace.quota(1), 1, "half speed while the cushion refills");
        assert_eq!(pace.quota(3), 1);
        assert!(pace.quota(40) > 2);
        for _ in 0..WINDOW_STEPS * 8 {
            pace.quota(4);
        }
        assert!(pace.cushion < CUSHION_STEP);
    }
}
