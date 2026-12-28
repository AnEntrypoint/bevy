use jayzee_engine::facing::{angle_diff, angle_of, FACE_TOLERANCE};
use jayzee_engine::hits::HitRecord;

use super::announce;
use super::game::{Out, WHOLE};
use super::live::MobaEngine;
use super::spells::field::Field;
use crate::shell::seam::{Engine, Order, OutEvent, ACT_ATTACK};

const WAIT_TICKS: usize = 96;
const MELEE: &str = "sven";
const RANGED: &str = "sniper";
const ENEMY: &str = "axe";
const TURN_DEGREES_PER_SECOND: i64 = 720;

struct Seen {
    tick: u32,
    point: i32,
    recover: i32,
    windup: i32,
    started: Option<u32>,
    arrows: Vec<f64>,
    bursts: usize,
    hurt: bool,
    heard: usize,
}

fn attacking(kind: &str) -> (MobaEngine, usize, usize) {
    let mut field = Field::of(kind, ENEMY);
    let (hero, foe) = (field.caster, field.foe);
    field.toughen(hero);
    field.toughen(foe);
    let (x, y) = (field.w.pos_x[foe], field.w.pos_y[foe]);
    assert!(field.w.teleport(foe, x, y), "the foe stands its ground instead of walking home");
    (MobaEngine { world: field.w, rules: field.r }, hero, foe)
}

fn step(engine: &mut MobaEngine, hero: usize, foe: usize, orders: &[Order]) -> Seen {
    Engine::take_out(engine);
    Engine::tick(engine, orders).expect("tick");
    let mut seen = Seen {
        tick: engine.world.ticks,
        point: engine.world.swing.point[hero],
        recover: engine.world.swing.recover[hero],
        windup: engine.world.swing.windup[hero],
        started: jayzee_engine::combat::swing::under_way(&engine.world, hero).map(|swing| swing.started),
        arrows: Vec::new(),
        bursts: 0,
        hurt: false,
        heard: 0,
    };
    for out in Engine::take_out(engine) {
        match out {
            OutEvent::Effect(fx) if fx.kind == "attack_arrow" && fx.source == Some(hero) => seen.arrows.push(fx.seconds),
            OutEvent::Effect(fx) if fx.kind == "melee_hit" && fx.source == Some(hero) => seen.bursts += 1,
            OutEvent::Effect(fx) if fx.kind == "damage_text" && fx.target == Some(foe) => seen.hurt = true,
            OutEvent::Sound { to: Some(0), name, .. } if name.starts_with("hit_") => seen.heard += 1,
            _ => {}
        }
    }
    seen
}

fn order(hero: usize, foe: usize) -> Order {
    Order { player: 0, unit: hero as u32, kind: ACT_ATTACK, x: 0, y: 0, aux: foe as i32 }
}

fn first_attack(kind: &str) -> Vec<Seen> {
    let (mut engine, hero, foe) = attacking(kind);
    let mut seen = vec![step(&mut engine, hero, foe, &[order(hero, foe)])];
    for _ in 0..WAIT_TICKS {
        seen.push(step(&mut engine, hero, foe, &[]));
    }
    seen
}

fn release(seen: &[Seen]) -> usize {
    1 + seen.windows(2).position(|pair| pair[0].point > 0 && pair[1].point == 0).expect("a swing is released")
}

#[test]
fn a_ranged_attack_shoots_its_arrow_on_release_and_sounds_when_it_lands() {
    let seen = first_attack(RANGED);
    let released = release(&seen);
    let hit = seen.iter().position(|seen| seen.hurt).expect("the missile lands");
    assert!(hit > released, "released at {released}, hit at {hit}");
    assert_eq!(seen.iter().position(|seen| !seen.arrows.is_empty()), Some(released));
    assert_eq!(seen[released].arrows.len(), 1);
    assert!(seen[released].arrows[0] > 0.0);
    assert!(seen[hit].arrows.is_empty());
    assert_eq!(seen.iter().position(|seen| seen.heard > 0), Some(hit));
    assert_eq!(seen[released].heard, 0);
    assert!(seen.iter().all(|seen| seen.bursts == 0));
}

#[test]
fn a_melee_attack_sounds_on_its_attack_point() {
    let seen = first_attack(MELEE);
    let released = release(&seen);
    let before = &seen[released - 1];
    let started = before.started.expect("the windup is shown");
    let windup = u32::try_from(before.windup).expect("a windup");
    let heard = seen.iter().position(|seen| seen.heard > 0).expect("the blow is heard");
    assert_eq!(heard, released);
    assert_eq!(seen[heard].tick, started + windup + 1);
    assert!(seen[heard].hurt);
    assert_eq!(seen[heard].bursts, 1);
    assert!(seen.iter().all(|seen| seen.arrows.is_empty()));
}

#[test]
fn only_an_attack_makes_the_sound_of_a_hit() {
    let (mut engine, hero, foe) = attacking(MELEE);
    let mut hit = HitRecord { attacker: hero as i32, victim: foe as u32, dealt: WHOLE as i32, attack: false };
    let heard = |engine: &MobaEngine| engine.rules.out.iter().filter(|out| matches!(out, Out::Sound { .. })).count();
    Engine::take_out(&mut engine);
    announce::on_hit(&mut super::game::Game { w: &mut engine.world, r: &mut engine.rules }, &hit);
    assert_eq!(heard(&engine), 0);
    hit.attack = true;
    announce::on_hit(&mut super::game::Game { w: &mut engine.world, r: &mut engine.rules }, &hit);
    assert_eq!(heard(&engine), 1);
}

#[test]
fn a_unit_pushed_during_its_swing_keeps_facing_its_target() {
    let (mut engine, hero, foe) = attacking(MELEE);
    step(&mut engine, hero, foe, &[]);
    assert!(super::game::Game { w: &mut engine.world, r: &mut engine.rules }.set_turn_rate(hero, TURN_DEGREES_PER_SECOND), "the hero turns at a rate");
    let mut seen = step(&mut engine, hero, foe, &[order(hero, foe)]);
    for _ in 0..WAIT_TICKS {
        if seen.point > 1 {
            break;
        }
        seen = step(&mut engine, hero, foe, &[]);
    }
    assert!(seen.point > 1, "the windup is under way");
    let held = engine.world.heading[hero];
    let (x, y) = (i64::from(engine.world.pos_x[hero]), i64::from(engine.world.pos_y[hero]));
    let crowd = super::game::Game { w: &mut engine.world, r: &mut engine.rules }.spawn(1, "creep", x + WHOLE / 8, y + WHOLE / 8);
    assert!(crowd.is_some(), "a creep crowds the hero");
    let mut pushed = false;
    while seen.point > 0 || seen.recover > 0 {
        let before = (engine.world.pos_x[hero], engine.world.pos_y[hero]);
        seen = step(&mut engine, hero, foe, &[]);
        let after = (engine.world.pos_x[hero], engine.world.pos_y[hero]);
        pushed |= before != after;
        let w = &engine.world;
        let bearing = angle_of(i64::from(w.pos_x[foe]) - i64::from(w.pos_x[hero]), i64::from(w.pos_y[foe]) - i64::from(w.pos_y[hero])).expect("a bearing");
        let heading = w.heading[hero];
        assert!(heading == held || angle_diff(bearing, heading).abs() <= FACE_TOLERANCE, "tick {}: heading {heading} left {held} for {bearing}", seen.tick);
    }
    assert!(pushed, "the creep pushed the swinging hero");
}
