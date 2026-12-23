use std::collections::BTreeMap;

pub const IN_FLIGHT: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Need {
    OwnHero,
    InView,
    Hero,
    Building,
    Creep,
    Prop,
    Later,
}

impl Need {
    pub fn opens_the_match(self) -> bool {
        self <= Need::Creep
    }
}

pub fn creep_need(kind: &str) -> Option<Need> {
    match kind.strip_prefix("sentinel_").unwrap_or(kind) {
        "creep" | "creep_ranged" => Some(Need::Creep),
        "creep_siege" | "creep_super" | "creep_ranged_super" | "creep_siege_super" | "creep_mega" | "creep_ranged_mega" => Some(Need::Later),
        _ => None,
    }
}

#[derive(Clone, Debug, Default)]
pub struct ModelQueue {
    wanted: BTreeMap<String, (Need, u32)>,
    asked: u32,
}

impl ModelQueue {
    pub fn want(&mut self, name: &str, need: Need) {
        if let Some((held, _)) = self.wanted.get_mut(name) {
            *held = need.min(*held);
            return;
        }
        self.wanted.insert(name.to_owned(), (need, self.asked));
        self.asked += 1;
    }

    pub fn repick(&mut self, picks: &BTreeMap<String, Need>) {
        self.wanted.retain(|name, (need, _)| !matches!(need, Need::OwnHero | Need::Hero) || picks.contains_key(name));
        for (name, need) in picks {
            if let Some((held, _)) = self.wanted.get_mut(name).filter(|(held, _)| matches!(held, Need::OwnHero | Need::Hero)) {
                *held = *need;
            }
        }
    }

    pub fn next(&mut self, in_flight: usize) -> Option<(String, Need)> {
        if in_flight >= IN_FLIGHT {
            return None;
        }
        let name = self.wanted.iter().min_by_key(|(_, rank)| **rank)?.0.clone();
        let (need, _) = self.wanted.remove(&name)?;
        Some((name, need))
    }

    pub fn waiting(&self) -> impl Iterator<Item = (&str, Need)> {
        self.wanted.iter().map(|(name, (need, _))| (name.as_str(), *need))
    }

    pub fn len(&self) -> usize {
        self.wanted.len()
    }

    pub fn is_empty(&self) -> bool {
        self.wanted.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drained(queue: &mut ModelQueue) -> Vec<String> {
        std::iter::from_fn(|| queue.next(0)).map(|(name, _)| name).collect()
    }

    #[test]
    fn the_most_needed_model_is_fetched_first_and_equals_in_the_order_asked() {
        let mut queue = ModelQueue::default();
        for (name, need) in [("tree", Need::Prop), ("rock", Need::Prop), ("mega", Need::Later), ("creep", Need::Creep), ("tower", Need::Building), ("axe", Need::Hero), ("lina", Need::OwnHero)] {
            queue.want(name, need);
        }
        queue.want("rock", Need::InView);
        queue.want("lina", Need::Later);
        assert_eq!(drained(&mut queue), ["lina", "rock", "axe", "tower", "creep", "tree", "mega"]);
        assert!(queue.is_empty());
    }

    #[test]
    fn only_a_few_models_share_the_connection() {
        let mut queue = ModelQueue::default();
        queue.want("tower", Need::Building);
        assert_eq!(queue.next(IN_FLIGHT), None);
        assert_eq!(queue.next(IN_FLIGHT - 1), Some(("tower".to_owned(), Need::Building)));
    }

    #[test]
    fn a_hero_nobody_holds_any_more_is_not_fetched() {
        let mut queue = ModelQueue::default();
        queue.want("axe", Need::OwnHero);
        queue.want("lina", Need::Hero);
        queue.want("tower", Need::Building);
        queue.repick(&BTreeMap::from([("lina".to_owned(), Need::OwnHero)]));
        assert_eq!(queue.waiting().collect::<Vec<_>>(), [("lina", Need::OwnHero), ("tower", Need::Building)]);
    }

    #[test]
    fn the_first_creeps_of_both_sides_open_the_match_and_the_stronger_ones_come_later() {
        for kind in ["creep", "creep_ranged", "sentinel_creep", "sentinel_creep_ranged"] {
            assert!(creep_need(kind).is_some_and(Need::opens_the_match), "{kind}");
        }
        for kind in ["creep_mega", "sentinel_creep_siege", "sentinel_creep_ranged_super"] {
            assert_eq!(creep_need(kind), Some(Need::Later), "{kind}");
        }
        assert_eq!(creep_need("tower"), None);
    }
}
