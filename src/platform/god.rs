#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Fly,
    Walk,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Eye {
    pub pos: [f32; 3],
    pub yaw: f32,
    pub mode: Mode,
    pub ground: f32,
}

impl Eye {
    pub fn new(pos: [f32; 3]) -> Eye {
        Eye { pos, yaw: 0.0, mode: Mode::Fly, ground: pos[1] }
    }

    fn forward(&self) -> [f32; 3] {
        [-self.yaw.sin(), 0.0, -self.yaw.cos()]
    }

    fn right(&self) -> [f32; 3] {
        [self.yaw.cos(), 0.0, -self.yaw.sin()]
    }

    pub fn toggle(&mut self) {
        self.mode = match self.mode {
            Mode::Fly => Mode::Walk,
            Mode::Walk => Mode::Fly,
        };
        if self.mode == Mode::Walk {
            self.pos[1] = self.ground;
        }
    }

    fn step(&mut self, forward: f32, strafe: f32) {
        let f = self.forward();
        let r = self.right();
        for i in 0..3 {
            self.pos[i] += f[i] * forward + r[i] * strafe;
        }
    }

    pub fn fly(&mut self, forward: f32, up: f32, strafe: f32) -> Result<(), &'static str> {
        if self.mode != Mode::Fly {
            return Err("walk mode");
        }
        self.step(forward, strafe);
        self.pos[1] += up;
        Ok(())
    }

    pub fn walk(&mut self, forward: f32, strafe: f32) -> Result<(), &'static str> {
        if self.mode != Mode::Walk {
            return Err("fly mode");
        }
        self.step(forward, strafe);
        self.pos[1] = self.ground;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slider {
    pub min: f32,
    pub max: f32,
    pub value: f32,
}

impl Slider {
    pub fn new(min: f32, max: f32) -> Slider {
        Slider { min, max, value: min }
    }

    pub fn set(&mut self, v: f32) -> f32 {
        self.value = v.clamp(self.min, self.max);
        self.value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fly_moves_in_all_three_axes_and_walk_stays_on_the_ground() {
        let mut eye = Eye::new([0.0, 5.0, 0.0]);
        eye.fly(2.0, 3.0, 0.0).unwrap();
        assert_eq!(eye.pos, [0.0, 8.0, -2.0]);
        assert_eq!(eye.walk(1.0, 0.0), Err("fly mode"));
        eye.toggle();
        assert_eq!(eye.pos[1], 5.0, "walking snaps back to the ground height");
        eye.walk(1.0, 0.5).unwrap();
        assert_eq!(eye.pos[1], 5.0);
        assert_eq!(eye.pos, [0.5, 5.0, -3.0]);
        assert_eq!(eye.fly(1.0, 0.0, 0.0), Err("walk mode"));
    }

    #[test]
    fn a_slider_clamps_to_its_range() {
        let mut s = Slider::new(0.0, 10.0);
        assert_eq!(s.set(25.0), 10.0);
        assert_eq!(s.set(-3.0), 0.0);
        assert_eq!(s.set(4.5), 4.5);
    }
}
