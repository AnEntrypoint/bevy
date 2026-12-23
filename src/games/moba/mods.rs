use super::{
    aegis,
    announce,
    announce_sounds,
    area_spells,
    attack_spells,
    bottle,
    bounty,
    camps,
    chat,
    courier,
    deny_mark,
    effects,
    forms,
    glyph,
    hero_spells,
    hero_stats,
    heroes,
    hud,
    leave,
    levelup,
    match_stats,
    mines,
    mode_rules,
    modes,
    night_stalker,
    observer,
    projectile_spells,
    protection,
    questlog,
    recap,
    respawn_terms,
    runes,
    scoreboard,
    seat_colours,
    spells,
    stack_spells,
    store,
    super_creeps,
    toggle_spells,
    trees,
    trigger_huskar,
    trigger_jakiro,
    trigger_lycan,
    trigger_spells,
    trigger_spells_a_b,
    trigger_spells_c_d,
    trigger_spells_hero,
    units,
    upgrades,
    win,
};

#[derive(Default)]
pub struct Mods {
    pub aegis: aegis::State,
    pub announce: announce::State,
    pub announce_sounds: announce_sounds::State,
    pub area_spells: area_spells::State,
    pub attack_spells: attack_spells::State,
    pub bottle: bottle::State,
    pub bounty: bounty::State,
    pub camps: camps::State,
    pub chat: chat::State,
    pub courier: courier::State,
    pub deny_mark: deny_mark::State,
    pub effects: effects::State,
    pub forms: forms::State,
    pub glyph: glyph::State,
    pub hero_spells: hero_spells::State,
    pub hero_stats: hero_stats::State,
    pub heroes: heroes::State,
    pub hud: hud::State,
    pub leave: leave::State,
    pub levelup: levelup::State,
    pub match_stats: match_stats::State,
    pub mines: mines::State,
    pub mode_rules: mode_rules::State,
    pub modes: modes::State,
    pub night_stalker: night_stalker::State,
    pub observer: observer::State,
    pub projectile_spells: projectile_spells::State,
    pub protection: protection::State,
    pub questlog: questlog::State,
    pub recap: recap::State,
    pub respawn_terms: respawn_terms::State,
    pub runes: runes::State,
    pub scoreboard: scoreboard::State,
    pub seat_colours: seat_colours::State,
    pub spells: spells::State,
    pub stack_spells: stack_spells::State,
    pub store: store::State,
    pub super_creeps: super_creeps::State,
    pub toggle_spells: toggle_spells::State,
    pub trees: trees::State,
    pub trigger_huskar: trigger_huskar::State,
    pub trigger_jakiro: trigger_jakiro::State,
    pub trigger_lycan: trigger_lycan::State,
    pub trigger_spells: trigger_spells::State,
    pub trigger_spells_a_b: trigger_spells_a_b::State,
    pub trigger_spells_c_d: trigger_spells_c_d::State,
    pub trigger_spells_hero: trigger_spells_hero::State,
    pub units: units::State,
    pub upgrades: upgrades::State,
    pub win: win::State,
}

impl Mods {
    pub fn forget_unit(&mut self, unit: usize) {
        let Mods {
            aegis,
            announce,
            announce_sounds,
            area_spells,
            attack_spells,
            bottle,
            bounty: _,
            camps,
            chat: _,
            courier,
            deny_mark,
            effects,
            forms,
            glyph: _,
            hero_spells,
            hero_stats,
            heroes,
            hud: _,
            leave: _,
            levelup,
            match_stats: _,
            mines,
            mode_rules: _,
            modes: _,
            night_stalker,
            observer: _,
            projectile_spells,
            protection,
            questlog: _,
            recap,
            respawn_terms,
            runes,
            scoreboard: _,
            seat_colours: _,
            spells,
            stack_spells,
            store,
            super_creeps: _,
            toggle_spells,
            trees,
            trigger_huskar,
            trigger_jakiro,
            trigger_lycan,
            trigger_spells,
            trigger_spells_a_b,
            trigger_spells_c_d,
            trigger_spells_hero,
            units: _,
            upgrades,
            win: _,
        } = self;
        aegis.forget_unit(unit);
        announce.forget_unit(unit);
        announce_sounds.forget_unit(unit);
        area_spells.forget_unit(unit);
        attack_spells.forget_unit(unit);
        bottle.forget_unit(unit);
        camps.forget_unit(unit);
        courier.forget_unit(unit);
        deny_mark.forget_unit(unit);
        effects.forget_unit(unit);
        forms.forget_unit(unit);
        hero_spells.forget_unit(unit);
        hero_stats.forget_unit(unit);
        heroes.forget_unit(unit);
        levelup.forget_unit(unit);
        mines.forget_unit(unit);
        night_stalker.forget_unit(unit);
        projectile_spells.forget_unit(unit);
        protection.forget_unit(unit);
        recap.forget_unit(unit);
        respawn_terms.forget_unit(unit);
        runes.forget_unit(unit);
        spells.forget_unit(unit);
        stack_spells.forget_unit(unit);
        store.forget_unit(unit);
        toggle_spells.forget_unit(unit);
        trees.forget_unit(unit);
        trigger_huskar.forget_unit(unit);
        trigger_jakiro.forget_unit(unit);
        trigger_lycan.forget_unit(unit);
        trigger_spells.forget_unit(unit);
        trigger_spells_a_b.forget_unit(unit);
        trigger_spells_c_d.forget_unit(unit);
        trigger_spells_hero.forget_unit(unit);
        upgrades.forget_unit(unit);
    }
}
