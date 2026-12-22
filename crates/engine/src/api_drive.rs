use super::combat::issue;
use super::native_hooks::NativeHooks;
use super::orders::dispatch;
use super::refusal::Refusal;
use super::tick;
use super::waypoints;
use super::world::EngineWorld;
use crate::seam::{Order, ACT_ATTACK, ACT_BUY, ACT_CAST, ACT_CAST_POINT, ACT_ITEM, ACT_ITEM_POINT, ACT_RULE, ACT_SKILL, ORDER_ATTACK_MOVE, ORDER_HOLD, ORDER_MOVE, ORDER_STOP};

fn index_of(value: i32, what: &str) -> Result<usize, String> {
    usize::try_from(value).map_err(|_| format!("{what} {value} is negative"))
}

impl EngineWorld {
    pub fn tick_with_cadence(&mut self, run_paths: bool, run_vision: bool) {
        tick::tick_with_cadence(self, &mut NativeHooks, run_paths, run_vision);
    }

    pub fn tick_orders(&mut self, accepted: &[Order]) -> Result<(), String> {
        for order in accepted {
            self.apply_shell_order(order)?;
        }
        self.tick_with_cadence(true, true);
        Ok(())
    }

    pub fn unit_of_order(&self, order: &Order) -> Result<usize, String> {
        let unit = order.unit as usize;
        if unit >= self.n {
            return Err(format!("order unit {unit} is outside the {} live slots", self.n));
        }
        if self.player[unit] != order.player {
            return Err(format!("unit {unit} is not owned by seat {}", order.player));
        }
        Ok(unit)
    }

    pub fn apply_shell_order(&mut self, order: &Order) -> Result<(), String> {
        let unit = self.unit_of_order(order)?;
        match order.kind {
            ORDER_MOVE => self.order_unit(unit, order.x, order.y),
            ORDER_STOP | ORDER_ATTACK_MOVE | ORDER_HOLD => {
                let _ = self.issue_order_kind(unit, order.kind, order.x, order.y);
                Ok(())
            }
            ACT_ATTACK => {
                let target = index_of(order.aux, "target")?;
                let _ = self.order_attack_or_approach(unit, target);
                Ok(())
            }
            ACT_CAST => {
                self.cast_ability(unit, index_of(order.x, "slot")?, order.aux, 0, 0);
                Ok(())
            }
            ACT_CAST_POINT => {
                self.cast_ability(unit, index_of(order.aux, "slot")?, -1, order.x, order.y);
                Ok(())
            }
            ACT_RULE => Ok(()),
            ACT_ITEM => {
                self.use_item(unit, index_of(order.x, "slot")?, order.aux, 0, 0);
                Ok(())
            }
            ACT_ITEM_POINT => {
                self.use_item(unit, index_of(order.aux, "slot")?, -1, order.x, order.y);
                Ok(())
            }
            ACT_BUY => {
                self.buy_item(unit, index_of(order.aux, "item")?);
                Ok(())
            }
            ACT_SKILL => {
                let _ = self.rank_up(unit, index_of(order.x, "slot")?);
                Ok(())
            }
            other => Err(format!("order kind {other} is unknown")),
        }
    }

    pub fn issue_order_kind(&mut self, i: usize, kind: u8, x: i32, y: i32) -> Result<(), Refusal> {
        dispatch::issue_order_kind(self, &mut NativeHooks, i, kind, x, y).map_err(|r| self.reject(r))
    }

    pub fn order_attack_or_approach(&mut self, i: usize, target: usize) -> Result<bool, Refusal> {
        dispatch::order_attack_or_approach(self, &mut NativeHooks, i, target).map_err(|r| self.reject(r))
    }

    pub fn spawn_mod_unit(&mut self, player: u8, kind: u32, x: i32, y: i32, route: i32) -> Option<usize> {
        let unit = self.spawn_for(player, kind, x, y)?;
        if route != 0 {
            let id = route as u8;
            if let Some((wx, wy, _)) = waypoints::waypoint_at(&self.cat.routes, player, id, 0) {
                if self.issue_order_kind(unit, ORDER_ATTACK_MOVE, wx, wy).is_ok() {
                    self.dest_id[unit] = id;
                    self.dest_step[unit] = 0;
                    return Some(unit);
                }
            }
            waypoints::request_destination(self, unit, player);
        }
        Some(unit)
    }

    pub fn set_strike_target_now(&mut self, i: usize, target: i32) -> Result<(), &'static str> {
        issue::set_strike_target(self, i, target)?;
        if self.alive[i] != 0 && self.channel_left[i] == 0 && self.cooldown[i] == 0 {
            let walking = crate::movement_step::walking(self, i);
            issue::attack(self, &mut NativeHooks, i, walking);
        }
        Ok(())
    }
}
