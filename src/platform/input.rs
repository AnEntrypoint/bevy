use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Key(String),
    Mouse { dx: f32, dy: f32 },
    Pad { pad: u8, button: String },
    PadStick { pad: u8, x: f32, y: f32 },
    Touch { id: u32, x: f32, y: f32, phase: TouchPhase },
    Head { yaw: f32, pitch: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchPhase {
    Start,
    Move,
    End,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub look_sensitivity: f32,
    pub invert_y: bool,
    pub fov: f32,
    pub reduce_motion: bool,
    pub reduce_flashing: bool,
    pub detail: Detail,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SettingsError {
    OutOfRange(&'static str),
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { look_sensitivity: 1.0, invert_y: false, fov: 70.0, reduce_motion: false, reduce_flashing: false, detail: Detail::Medium }
    }
}

impl Settings {
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), SettingsError> {
        match key {
            "me.lookSensitivity" => {
                let v: f32 = value.parse().map_err(|_| SettingsError::OutOfRange("me.lookSensitivity"))?;
                if !(0.05..=5.0).contains(&v) {
                    return Err(SettingsError::OutOfRange("me.lookSensitivity"));
                }
                self.look_sensitivity = v;
            }
            "me.invertY" => self.invert_y = value == "true",
            "me.fov" => {
                let v: f32 = value.parse().map_err(|_| SettingsError::OutOfRange("me.fov"))?;
                if !(40.0..=110.0).contains(&v) {
                    return Err(SettingsError::OutOfRange("me.fov"));
                }
                self.fov = v;
            }
            "me.reduceMotion" => self.reduce_motion = value == "true",
            "me.reduceFlashing" => self.reduce_flashing = value == "true",
            "me.detail" => self.detail = Detail::parse(value).ok_or(SettingsError::OutOfRange("me.detail"))?,
            _ => return Err(SettingsError::OutOfRange("unknown setting")),
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    Low,
    Medium,
    High,
}

impl Detail {
    pub fn parse(s: &str) -> Option<Detail> {
        match s {
            "low" => Some(Detail::Low),
            "medium" => Some(Detail::Medium),
            "high" => Some(Detail::High),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fields {
    pub stick: (f32, f32),
    pub aim: (f32, f32),
    pub buttons: BTreeMap<String, bool>,
}

#[derive(Clone, Debug, Default)]
pub struct Input {
    pub bindings: BTreeMap<String, String>,
    pub fields: Fields,
    pub settings: Settings,
    pub touches: BTreeMap<u32, (f32, f32)>,
    pub haptics: Vec<u32>,
}

impl Input {
    pub fn with_defaults() -> Input {
        let mut input = Input::default();
        for (key, button) in [("KeyE", "button"), ("Space", "jump")] {
            input.bindings.insert(format!("key:{key}"), button.to_owned());
        }
        input.bindings.insert("pad:Pad:A".to_owned(), "button".to_owned());
        input.bindings.insert("pad:Pad:B".to_owned(), "jump".to_owned());
        input
    }

    pub fn apply(&mut self, source: &Source) {
        match source {
            Source::Key(code) => {
                if let Some(name) = self.bindings.get(&format!("key:{code}")).cloned() {
                    self.fields.buttons.insert(name, true);
                }
            }
            Source::Mouse { dx, dy } => {
                let y = if self.settings.invert_y { -dy } else { *dy };
                self.fields.aim = (self.fields.aim.0 + dx * self.settings.look_sensitivity, self.fields.aim.1 + y * self.settings.look_sensitivity);
            }
            Source::Pad { pad, button } => {
                let key = format!("pad:{}:{}", pad_name(*pad), button);
                if let Some(name) = self.bindings.get(&key).cloned() {
                    self.fields.buttons.insert(name, true);
                }
            }
            Source::PadStick { pad: _, x, y } => {
                self.fields.stick = (*x, *y);
            }
            Source::Touch { id, x, y, phase } => match phase {
                TouchPhase::Start | TouchPhase::Move => {
                    self.touches.insert(*id, (*x, *y));
                    if *x < 0.5 {
                        self.fields.stick = (*x * 2.0 - 1.0, *y * 2.0 - 1.0);
                    }
                }
                TouchPhase::End => {
                    self.touches.remove(id);
                    self.fields.stick = (0.0, 0.0);
                }
            },
            Source::Head { yaw, pitch } => {
                self.fields.aim = (*yaw, if self.settings.invert_y { -pitch } else { *pitch });
            }
        }
    }

    pub fn haptic(&mut self, strength: u32) {
        self.haptics.push(strength);
    }

    pub fn release(&mut self) {
        self.fields.buttons.values_mut().for_each(|v| *v = false);
    }
}

fn pad_name(pad: u8) -> &'static str {
    match pad {
        1 => "Pad",
        2 => "Pad2",
        3 => "Pad3",
        _ => "Pad4",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_and_a_pad_button_drive_the_same_thing_field() {
        let mut input = Input::with_defaults();
        input.apply(&Source::Key("KeyE".to_owned()));
        assert_eq!(input.fields.buttons.get("button"), Some(&true));
        input.release();
        input.apply(&Source::Pad { pad: 1, button: "A".to_owned() });
        assert_eq!(input.fields.buttons.get("button"), Some(&true));
    }

    #[test]
    fn a_pad_stick_and_a_touch_stick_set_the_stick_field() {
        let mut input = Input::with_defaults();
        input.apply(&Source::PadStick { pad: 2, x: 0.25, y: -0.5 });
        assert_eq!(input.fields.stick, (0.25, -0.5));
        input.apply(&Source::Touch { id: 1, x: 0.1, y: 0.75, phase: TouchPhase::Start });
        assert_eq!(input.fields.stick, (0.1 * 2.0 - 1.0, 0.75 * 2.0 - 1.0));
        input.apply(&Source::Touch { id: 1, x: 0.1, y: 0.75, phase: TouchPhase::End });
        assert_eq!(input.fields.stick, (0.0, 0.0));
    }

    #[test]
    fn mouse_and_headset_aim_follow_the_settings() {
        let mut input = Input::with_defaults();
        input.settings.set("me.lookSensitivity", "2").unwrap();
        input.settings.set("me.invertY", "true").unwrap();
        input.apply(&Source::Mouse { dx: 1.0, dy: 1.0 });
        assert_eq!(input.fields.aim, (2.0, -2.0));
        input.apply(&Source::Head { yaw: 0.5, pitch: 0.25 });
        assert_eq!(input.fields.aim, (0.5, -0.25));
    }

    #[test]
    fn settings_are_range_checked_and_haptics_are_recorded() {
        let mut s = Settings::default();
        assert!(s.set("me.fov", "200").is_err());
        assert!(s.set("me.lookSensitivity", "0").is_err());
        s.set("me.reduceMotion", "true").unwrap();
        s.set("me.reduceFlashing", "true").unwrap();
        assert!(s.reduce_motion && s.reduce_flashing);
        let mut input = Input::with_defaults();
        input.haptic(40);
        assert_eq!(input.haptics, vec![40]);
        let mut detail = Settings::default();
        detail.set("me.detail", "high").unwrap();
        assert_eq!(detail.detail, Detail::High);
        assert!(detail.set("me.detail", "ultra").is_err());
    }
}
