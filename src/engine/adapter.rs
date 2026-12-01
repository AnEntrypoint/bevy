use super::bots::Bots;
use super::data::reader;
use super::world::EngineWorld;
use crate::shell::seam::{bot_orders_from, Engine, Order, PlayerId, UnitView};

pub fn load_native(image: &[u8], rules: &str, max_units: usize) -> Result<EngineWorld, String> {
    let (cat, grid) = reader::parse(image).map_err(|e| format!("load: {e:?}"))?;
    let unit_names: Vec<(String, usize)> = cat.units.iter().enumerate().map(|(i, u)| (cat.name(u.name).to_owned(), i)).collect();
    let unit_count = cat.units.len();
    let mut w = EngineWorld::new(max_units, grid, cat);
    super::load::place_units(&mut w)?;
    let lookup = |name: &str| unit_names.iter().find(|(n, _)| n == name).map(|(_, i)| *i);
    if !w.attributed.load(&lookup, unit_count, rules) {
        return Err("the rules text is refused".to_owned());
    }
    Ok(w)
}

fn arg<T: std::str::FromStr>(tokens: &[String], i: usize) -> Result<T, String> {
    tokens.get(i).ok_or_else(|| format!("missing argument {i}"))?.parse::<T>().map_err(|_| format!("bad argument {i}: {}", tokens[i]))
}

pub fn apply_replay_command(w: &mut EngineWorld, tokens: &[String]) -> Result<(), String> {
    match tokens.first().map(String::as_str) {
        Some("o") => w.order_unit(arg(tokens, 1)?, arg(tokens, 2)?, arg(tokens, 3)?),
        Some("oa") => w.order_all(arg(tokens, 1)?, arg(tokens, 2)?, arg(tokens, 3)?),
        Some("ar") => {
            w.add_resources(arg(tokens, 1)?, arg(tokens, 2)?, arg(tokens, 3)?);
            Ok(())
        }
        Some("sc") => {
            let night: u8 = arg(tokens, 1)?;
            w.set_clock(night != 0, [arg(tokens, 2)?, arg(tokens, 3)?, arg(tokens, 4)?]);
            Ok(())
        }
        Some("ai") => {
            let name: String = arg(tokens, 1)?;
            let research = w.research_index(&name).ok_or_else(|| format!("unknown research {name}"))?;
            if w.apply_research(research, arg(tokens, 2)?) { Ok(()) } else { Err("research refused".to_owned()) }
        }
        Some("ss") => {
            w.set_speed_bounds(arg(tokens, 1)?, arg(tokens, 2)?, arg(tokens, 3)?);
            Ok(())
        }
        Some("sx") => {
            w.set_miss_chance(arg(tokens, 1)?, arg(tokens, 2)?);
            Ok(())
        }
        Some("sq") => {
            w.set_armour_scale(arg(tokens, 1)?, arg(tokens, 2)?);
            Ok(())
        }
        Some("dk") => {
            w.set_damage_keep(arg(tokens, 1)?, arg(tokens, 2)?);
            Ok(())
        }
        Some("mk") => {
            w.set_magic_keep(arg(tokens, 1)?, arg(tokens, 2)?);
            Ok(())
        }
        Some("rk") => {
            w.set_response_keep(arg(tokens, 1)?, arg(tokens, 2)?);
            Ok(())
        }
        Some("sf") => {
            let (player, kind, x, y): (PlayerId, u32, i32, i32) = (arg(tokens, 1)?, arg(tokens, 2)?, arg(tokens, 3)?, arg(tokens, 4)?);
            if w.spawn_for(player, kind, x, y).is_some() { Ok(()) } else { Err("spawn refused".to_owned()) }
        }
        Some("tk") => {
            w.take_resource(arg(tokens, 1)?, arg(tokens, 2)?);
            Ok(())
        }
        other => Err(format!("unsupported replay command {}", other.unwrap_or(""))),
    }
}

impl Engine for EngineWorld {
    fn tick(&mut self, accepted: &[Order]) -> Result<(), String> {
        self.tick_orders(accepted)
    }

    fn tick_number(&self) -> u32 {
        self.ticks
    }

    fn hash(&self) -> u64 {
        self.state_hash()
    }

    fn owner_of(&self, unit: u32) -> Option<PlayerId> {
        self.player.get(unit as usize).copied()
    }

    fn view(&self, player: PlayerId) -> Vec<UnitView> {
        self.unit_views(player)
    }

    fn units_of(&self, player: PlayerId) -> Vec<u32> {
        (0..self.n)
            .filter(|&i| self.alive[i] != 0 && self.player[i] == player)
            .map(|i| i as u32)
            .collect()
    }

    fn bot_orders(&mut self, bots: &mut Bots, ticks: u32) -> Vec<Order> {
        bot_orders_from(self, bots, ticks)
    }
}
