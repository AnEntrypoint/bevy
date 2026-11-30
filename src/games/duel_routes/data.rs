use bevy::prelude::*;

pub const FILES: [(&str, &str); 10] = [
    ("0_names.osd", include_str!("../../../testdata/duel-routes/0_names.osd")),
    ("abilities.osd", include_str!("../../../testdata/duel-routes/abilities.osd")),
    ("attr_rules.txt", include_str!("../../../testdata/duel-routes/attr_rules.txt")),
    ("behaviours.osd", include_str!("../../../testdata/duel-routes/behaviours.osd")),
    ("economy.osd", include_str!("../../../testdata/duel-routes/economy.osd")),
    ("map.osd", include_str!("../../../testdata/duel-routes/map.osd")),
    ("tuning.osd", include_str!("../../../testdata/duel-routes/tuning.osd")),
    ("units.osd", include_str!("../../../testdata/duel-routes/units.osd")),
    ("units_extra.osd", include_str!("../../../testdata/duel-routes/units_extra.osd")),
    ("manifest.json", include_str!("../../../testdata/duel-routes/manifest.json")),
];

#[derive(Resource, Clone, Debug)]
pub struct DuelData {
    pub files: Vec<(&'static str, &'static str)>,
    pub seed: u64,
}

impl DuelData {
    pub fn load(seed: u64) -> Self {
        Self { files: FILES.to_vec(), seed }
    }

    pub fn text(&self, name: &str) -> Option<&'static str> {
        self.files.iter().find(|(file, _)| *file == name).map(|(_, text)| *text)
    }
}
