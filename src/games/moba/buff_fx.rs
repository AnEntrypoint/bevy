use super::game::TICKS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub kind: &'static str,
    pub school: &'static str,
    pub radius_tenths: i64,
    pub motes: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Held {
    pub ability: &'static str,
    pub kind: &'static str,
    pub ticks: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Aura {
    pub kind: &'static str,
    pub school: &'static str,
    pub millis: i64,
}

pub fn look(kind: &str) -> Option<&'static Look> {
    KINDS.binary_search_by(|r| r.kind.cmp(kind)).ok().map(|i| &KINDS[i])
}

pub fn held(ability: &str) -> Option<&'static Held> {
    ABILITIES.binary_search_by(|r| r.ability.cmp(ability)).ok().map(|i| &ABILITIES[i])
}

pub fn aura_for(ability: &str) -> Option<Aura> {
    let held = held(ability)?;
    let look = look(held.kind)?;
    Some(Aura { kind: held.kind, school: look.school, millis: held.ticks * 1000 / TICKS })
}

pub static KINDS: [Look; 18] = [
    Look { kind: "behaviour_1", school: "nature", radius_tenths: 10, motes: 6 },
    Look { kind: "break", school: "poison", radius_tenths: 9, motes: 4 },
    Look { kind: "death_prevention", school: "holy", radius_tenths: 11, motes: 6 },
    Look { kind: "disarm", school: "physical", radius_tenths: 9, motes: 4 },
    Look { kind: "dot", school: "poison", radius_tenths: 9, motes: 5 },
    Look { kind: "hex", school: "arcane", radius_tenths: 10, motes: 7 },
    Look { kind: "invisibility", school: "shadow", radius_tenths: 9, motes: 4 },
    Look { kind: "invulnerable", school: "holy", radius_tenths: 13, motes: 10 },
    Look { kind: "mute", school: "shadow", radius_tenths: 9, motes: 4 },
    Look { kind: "physical_immunity", school: "earth", radius_tenths: 12, motes: 8 },
    Look { kind: "root", school: "nature", radius_tenths: 11, motes: 7 },
    Look { kind: "silence", school: "arcane", radius_tenths: 9, motes: 4 },
    Look { kind: "slow", school: "frost", radius_tenths: 10, motes: 5 },
    Look { kind: "spell_immunity", school: "holy", radius_tenths: 12, motes: 8 },
    Look { kind: "stat_down", school: "blood", radius_tenths: 9, motes: 4 },
    Look { kind: "stat_up", school: "wind", radius_tenths: 10, motes: 6 },
    Look { kind: "stun", school: "lightning", radius_tenths: 9, motes: 6 },
    Look { kind: "taunt", school: "blood", radius_tenths: 10, motes: 5 },
];

pub static ABILITIES: [Held; 102] = [
    Held { ability: "antimage_mana_void", kind: "stun", ticks: 5 },
    Held { ability: "axe_battle_hunger", kind: "dot", ticks: 160 },
    Held { ability: "axe_berserkers_call", kind: "taunt", ticks: 32 },
    Held { ability: "axe_culling_blade", kind: "stat_up", ticks: 96 },
    Held { ability: "clinkz_strafe", kind: "stat_up", ticks: 64 },
    Held { ability: "clinkz_wind_walk", kind: "invisibility", ticks: 320 },
    Held { ability: "courier_burst", kind: "stat_up", ticks: 64 },
    Held { ability: "crystal_maiden_brilliance_aura", kind: "stat_up", ticks: 32 },
    Held { ability: "crystal_maiden_crystal_nova", kind: "slow", ticks: 72 },
    Held { ability: "crystal_maiden_freezing_field", kind: "slow", ticks: 16 },
    Held { ability: "crystal_maiden_frostbite", kind: "root", ticks: 24 },
    Held { ability: "dazzle_shallow_grave", kind: "death_prevention", ticks: 80 },
    Held { ability: "entangle", kind: "root", ticks: 40 },
    Held { ability: "frost_slow", kind: "slow", ticks: 48 },
    Held { ability: "hex_silence", kind: "silence", ticks: 64 },
    Held { ability: "item_abyssal_blade", kind: "stun", ticks: 26 },
    Held { ability: "item_ancient_janggo", kind: "stat_up", ticks: 96 },
    Held { ability: "item_ancient_janggo_aura", kind: "stat_up", ticks: 32 },
    Held { ability: "item_assault_aura", kind: "stat_up", ticks: 32 },
    Held { ability: "item_black_king_bar", kind: "spell_immunity", ticks: 160 },
    Held { ability: "item_black_king_bar_5", kind: "spell_immunity", ticks: 80 },
    Held { ability: "item_black_king_bar_6", kind: "spell_immunity", ticks: 96 },
    Held { ability: "item_black_king_bar_7", kind: "spell_immunity", ticks: 112 },
    Held { ability: "item_black_king_bar_8", kind: "spell_immunity", ticks: 128 },
    Held { ability: "item_black_king_bar_9", kind: "spell_immunity", ticks: 144 },
    Held { ability: "item_blood_grenade", kind: "slow", ticks: 80 },
    Held { ability: "item_bloodthorn", kind: "silence", ticks: 80 },
    Held { ability: "item_boots_of_bearing", kind: "stat_up", ticks: 96 },
    Held { ability: "item_buckler", kind: "stat_up", ticks: 32 },
    Held { ability: "item_clarity", kind: "stat_up", ticks: 720 },
    Held { ability: "item_cyclone", kind: "invulnerable", ticks: 40 },
    Held { ability: "item_desolator", kind: "stat_down", ticks: 112 },
    Held { ability: "item_dust", kind: "slow", ticks: 192 },
    Held { ability: "item_ethereal_blade", kind: "slow", ticks: 64 },
    Held { ability: "item_ghost", kind: "physical_immunity", ticks: 64 },
    Held { ability: "item_glimmer_cape", kind: "invisibility", ticks: 80 },
    Held { ability: "item_guardian_greaves_aura", kind: "stat_up", ticks: 32 },
    Held { ability: "item_gungir", kind: "root", ticks: 32 },
    Held { ability: "item_headdress", kind: "stat_up", ticks: 32 },
    Held { ability: "item_heavens_halberd", kind: "disarm", ticks: 56 },
    Held { ability: "item_invis_sword", kind: "invisibility", ticks: 272 },
    Held { ability: "item_mask_of_madness", kind: "stat_up", ticks: 96 },
    Held { ability: "item_mekansm", kind: "stat_up", ticks: 400 },
    Held { ability: "item_mekansm_aura", kind: "stat_up", ticks: 32 },
    Held { ability: "item_meteor_hammer", kind: "stun", ticks: 12 },
    Held { ability: "item_nullifier", kind: "mute", ticks: 64 },
    Held { ability: "item_orb_of_venom", kind: "dot", ticks: 64 },
    Held { ability: "item_orb_of_venom_ranged", kind: "dot", ticks: 64 },
    Held { ability: "item_orchid", kind: "silence", ticks: 80 },
    Held { ability: "item_phase_boots", kind: "stat_up", ticks: 48 },
    Held { ability: "item_pipe_aura", kind: "stat_up", ticks: 32 },
    Held { ability: "item_ring_of_aquila", kind: "stat_up", ticks: 32 },
    Held { ability: "item_ring_of_aquila_normal", kind: "stat_up", ticks: 32 },
    Held { ability: "item_ring_of_basilius", kind: "stat_up", ticks: 32 },
    Held { ability: "item_ring_of_basilius_normal", kind: "stat_up", ticks: 32 },
    Held { ability: "item_rod_of_atos", kind: "root", ticks: 32 },
    Held { ability: "item_satanic", kind: "stat_up", ticks: 96 },
    Held { ability: "item_shadow_amulet", kind: "invisibility", ticks: 56 },
    Held { ability: "item_sheepstick", kind: "hex", ticks: 45 },
    Held { ability: "item_shivas_guard", kind: "slow", ticks: 64 },
    Held { ability: "item_shivas_guard_aura", kind: "stat_down", ticks: 32 },
    Held { ability: "item_silver_edge", kind: "invisibility", ticks: 272 },
    Held { ability: "item_skadi", kind: "slow", ticks: 80 },
    Held { ability: "item_skadi_ranged", kind: "slow", ticks: 48 },
    Held { ability: "item_smoke_of_deceit", kind: "invisibility", ticks: 720 },
    Held { ability: "item_solar_crest", kind: "stat_up", ticks: 112 },
    Held { ability: "item_vladmir", kind: "stat_up", ticks: 32 },
    Held { ability: "item_wind_waker", kind: "invulnerable", ticks: 40 },
    Held { ability: "juggernaut_blade_fury", kind: "spell_immunity", ticks: 80 },
    Held { ability: "juggernaut_omni_slash", kind: "invulnerable", ticks: 19 },
    Held { ability: "lich_frost_armor_lich", kind: "stat_up", ticks: 640 },
    Held { ability: "lich_frost_nova", kind: "slow", ticks: 64 },
    Held { ability: "lina_light_strike_array_pulse", kind: "stun", ticks: 26 },
    Held { ability: "lion_impale_line", kind: "stun", ticks: 8 },
    Held { ability: "lion_voodoo", kind: "hex", ticks: 40 },
    Held { ability: "mend_field", kind: "behaviour_1", ticks: 3 },
    Held { ability: "necronomicon_endurance_aura_1", kind: "stat_up", ticks: 32 },
    Held { ability: "necronomicon_endurance_aura_2", kind: "stat_up", ticks: 32 },
    Held { ability: "necronomicon_endurance_aura_3", kind: "stat_up", ticks: 32 },
    Held { ability: "omniknight_degen_aura", kind: "stat_down", ticks: 32 },
    Held { ability: "omniknight_guardian_angel", kind: "physical_immunity", ticks: 96 },
    Held { ability: "omniknight_repel", kind: "spell_immunity", ticks: 64 },
    Held { ability: "phantom_lancer_spirit_lance", kind: "slow", ticks: 52 },
    Held { ability: "slardar_amplify_damage", kind: "stat_down", ticks: 400 },
    Held { ability: "slardar_bash", kind: "stun", ticks: 16 },
    Held { ability: "slardar_slithereen_crush", kind: "slow", ticks: 48 },
    Held { ability: "slardar_sprint", kind: "stat_up", ticks: 192 },
    Held { ability: "smoke_veil", kind: "invisibility", ticks: 80 },
    Held { ability: "sniper_assassinate", kind: "stun", ticks: 1 },
    Held { ability: "sniper_headshot", kind: "slow", ticks: 8 },
    Held { ability: "sniper_shrapnel_pulse", kind: "slow", ticks: 32 },
    Held { ability: "stun_bolt", kind: "stun", ticks: 24 },
    Held { ability: "sven_gods_strength", kind: "stat_up", ticks: 400 },
    Held { ability: "sven_storm_bolt", kind: "stun", ticks: 22 },
    Held { ability: "sven_warcry", kind: "stat_up", ticks: 128 },
    Held { ability: "tidehunter_anchor_smash", kind: "stat_down", ticks: 96 },
    Held { ability: "tidehunter_gush", kind: "slow", ticks: 64 },
    Held { ability: "tidehunter_ravage", kind: "stun", ticks: 24 },
    Held { ability: "vengefulspirit_command_aura", kind: "stat_up", ticks: 32 },
    Held { ability: "vengefulspirit_magic_missile", kind: "stun", ticks: 23 },
    Held { ability: "vengefulspirit_wave_of_terror", kind: "stat_down", ticks: 240 },
    Held { ability: "zuus_lightning_bolt", kind: "stun", ticks: 1 },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_status_shows_the_look_of_its_kind_for_as_long_as_it_holds() {
        assert!(KINDS.windows(2).all(|w| w[0].kind < w[1].kind));
        assert!(ABILITIES.windows(2).all(|w| w[0].ability < w[1].ability));
        assert!(ABILITIES.iter().all(|a| look(a.kind).is_some()));
        assert_eq!(aura_for("sven_storm_bolt"), Some(Aura { kind: "stun", school: "lightning", millis: 1375 }));
        assert_eq!(aura_for("no_such_ability"), None);
    }
}
