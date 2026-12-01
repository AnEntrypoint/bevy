use super::refusal::Refusal;
use super::status;
use super::world::EngineWorld;

impl EngineWorld {
    pub(crate) fn point_move_effect(&mut self, caster: usize, tx: i32, ty: i32) {
        if status::rooted(self, caster) {
            self.refuse(Refusal::Rooted);
            return;
        }
        if !self.teleport(caster, tx, ty) {
            self.refuse(Refusal::NoTeleport);
        }
    }
}
