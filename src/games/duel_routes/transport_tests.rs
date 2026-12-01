use sim::Sim;

use super::data::{IMAGE, RULES};
use super::transport::{Action, Refusal, Transport};

fn duel_sim() -> Sim {
    let mut sim = sim::load(IMAGE, 1024).expect("the duel image loads");
    assert!(sim.set_attr_rules_text(RULES), "the duel rules load");
    sim
}

#[test]
fn a_unit_cannot_be_loaded_into_itself_or_a_non_transport() {
    let mut sim = duel_sim();
    let mut transport = Transport::default();
    let mut out = Vec::new();
    assert_eq!(transport.act(&mut sim, &mut out, Action::Load { transport: 9, unit: 9 }), Err(Refusal::NoTarget));
    assert_eq!(transport.act(&mut sim, &mut out, Action::Load { transport: 9, unit: 10 }), Err(Refusal::InvalidOrderTarget));
    assert!(out.is_empty(), "a refused load records nothing");
}

#[test]
fn unloading_an_empty_transport_does_nothing() {
    let mut sim = duel_sim();
    let mut transport = Transport::default();
    let mut out = Vec::new();
    assert_eq!(transport.act(&mut sim, &mut out, Action::Unload { transport: 9, at: None }), Ok(0));
    assert_eq!(transport.act(&mut sim, &mut out, Action::Unload { transport: 9, at: Some((0, 0)) }), Ok(0));
    assert!(out.is_empty());
}

#[test]
fn unloading_a_dead_transport_is_refused() {
    let mut sim = duel_sim();
    let mut transport = Transport::default();
    let mut out = Vec::new();
    sim.remove_unit(9);
    assert_eq!(transport.act(&mut sim, &mut out, Action::Unload { transport: 9, at: None }), Err(Refusal::NoTarget));
}
