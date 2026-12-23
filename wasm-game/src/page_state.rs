use std::collections::BTreeMap;
use std::time::Duration;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::text::TextLayoutInfo;
use bevy::ui::{CalculatedClip, ComputedNode, UiGlobalTransform};
use bevy::window::PrimaryWindow;
use bevy_jayzee::shell::chat_view::Notices;
use bevy_jayzee::shell::controls::{Aim, Controls, NextClick, Seen, Selection};
use bevy_jayzee::shell::draft::{hero_title, Mode};
use bevy_jayzee::shell::fx_view::Projector;
use bevy_jayzee::shell::hud::{pick_rect, FILL_RECT, MODE_RECT, START_RECT};
use bevy_jayzee::shell::lobby::{hero_at, Lobby};
use bevy_jayzee::shell::match_view::{BoardArea, LatestHud, LocalSeat, MapBounds, Outcome, SeenUnits};
use bevy_jayzee::shell::panels::{Click, PanelState, TextFocus, UiHover, Window as PanelWindow};
use bevy_jayzee::shell::pick3d::{SceneCamera, ScenePick};
use bevy_jayzee::shell::plugin::{AppState, GameOut, HashCheck};
use bevy_jayzee::shell::seam::{AbilityHud, CourierHud, EngineHandle, HeroHud, HudView, ItemHud, OutEvent};
use jayzee_engine::draft_data::Roster;
use jayzee_engine::spell::FLAG_PASSIVE;
use jayzee_engine::world::EngineWorld;
use serde_json::{json, Value};
use wasm_bindgen::JsValue;

const REQUEST: &str = "__watchHud";
const WATCHED: &str = "__watchPage";
const TEXTS: &str = "__watchTexts";
const REPORT: &str = "__hud";
const PUBLISH_EVERY: Duration = Duration::from_millis(100);
const UNIT_LIFT: f32 = 0.6;
const UNCLIPPED: f32 = 65_536.0;
const PANELS: [(PanelWindow, &str); 6] = [
    (PanelWindow::Shop, "shop"),
    (PanelWindow::Skills, "skills"),
    (PanelWindow::Scoreboard, "scoreboard"),
    (PanelWindow::NetWorth, "networth"),
    (PanelWindow::Settings, "settings"),
    (PanelWindow::Controls, "controls"),
];

fn asked(flag: &str) -> bool {
    web_sys::window().and_then(|window| js_sys::Reflect::get(&window, &JsValue::from_str(flag)).ok()).is_some_and(|flag| flag.is_truthy())
}

pub fn requested() -> bool {
    asked(REQUEST)
}

pub fn watched() -> bool {
    asked(REQUEST) || asked(WATCHED)
}

#[derive(Resource)]
pub struct Kits(BTreeMap<&'static str, Vec<u8>>);

impl Kits {
    pub fn of(world: &EngineWorld) -> Kits {
        Kits(Roster::of(&world.cat).heroes.iter().map(|&hero| (hero, basic_targets(world, hero))).collect())
    }
}

fn basic_targets(world: &EngineWorld, hero: &str) -> Vec<u8> {
    let Some(unit) = world.cat.unit_index(hero).and_then(|kind| world.cat.units.get(kind)) else { return Vec::new() };
    world
        .cat
        .uabl
        .iter()
        .skip(unit.abil_first as usize)
        .take(usize::from(unit.abil_count))
        .filter_map(|&index| {
            let index = usize::from(index);
            let ability = world.cat.abilities.get(index)?;
            let castable = world.ability_gate(index).is_some_and(|gate| gate.0 & FLAG_PASSIVE == 0);
            (castable && ability.skill.is_some_and(|skill| !skill.ultimate)).then_some(ability.target)
        })
        .collect()
}

pub struct PageStatePlugin;

impl Plugin for PageStatePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Heard>().add_systems(PostUpdate, (hear, publish).chain().after(bevy::ui::UiSystems::Layout));
    }
}

struct Last {
    count: u32,
    mine: u32,
    x: i64,
    y: i64,
    text: String,
}

#[derive(Resource, Default)]
struct Heard {
    events: BTreeMap<String, Last>,
    messages: u32,
    sounds: u32,
    effects: u32,
}

fn hear(mut out: MessageReader<GameOut>, seat: Res<LocalSeat>, mut heard: ResMut<Heard>) {
    for GameOut(event) in out.read() {
        match event {
            OutEvent::Message { .. } => heard.messages += 1,
            OutEvent::Sound { .. } => heard.sounds += 1,
            OutEvent::Effect(_) => heard.effects += 1,
            OutEvent::Event { name, player, x, y, text } => {
                let last = heard.events.entry(name.clone()).or_insert_with(|| Last { count: 0, mine: 0, x: 0, y: 0, text: String::new() });
                last.count += 1;
                last.mine += u32::from(*player == Some(seat.0));
                last.x = *x;
                last.y = *y;
                last.text.clone_from(text);
            }
            OutEvent::Camera { .. } => {}
        }
    }
}

#[derive(SystemParam)]
struct Board<'w, 's> {
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    projector: Projector<'w, 's>,
    area: Res<'w, BoardArea>,
    bounds: Res<'w, MapBounds>,
    camera: Res<'w, SceneCamera>,
    pick: Res<'w, ScenePick>,
    hover: Res<'w, UiHover>,
}

#[derive(SystemParam)]
struct Match<'w> {
    state: Res<'w, State<AppState>>,
    engine: Res<'w, EngineHandle>,
    seat: Res<'w, LocalSeat>,
    latest: Res<'w, LatestHud>,
    seen: Res<'w, SeenUnits>,
    selection: Res<'w, Selection>,
    controls: Res<'w, Controls>,
    panels: Res<'w, PanelState>,
    notices: Res<'w, Notices>,
    outcome: Res<'w, Outcome>,
    check: Res<'w, HashCheck>,
    lobby: Res<'w, Lobby>,
    kits: Res<'w, Kits>,
    heard: Res<'w, Heard>,
}

type Buttons<'w, 's> = Query<'w, 's, (&'static Click, &'static ComputedNode, &'static UiGlobalTransform, &'static InheritedVisibility, Option<&'static CalculatedClip>)>;

type Roots<'w, 's> = Query<'w, 's, (Entity, &'static ComputedNode, &'static UiGlobalTransform, &'static InheritedVisibility, Option<&'static BackgroundColor>, Option<&'static GlobalZIndex>), Without<ChildOf>>;
type Lines<'w, 's> = Query<'w, 's, (Entity, &'static Text, &'static TextLayoutInfo, &'static ComputedNode, &'static UiGlobalTransform, &'static InheritedVisibility, Option<&'static CalculatedClip>)>;

#[derive(SystemParam)]
struct Written<'w, 's> {
    roots: Roots<'w, 's>,
    lines: Lines<'w, 's>,
    parents: Query<'w, 's, &'static ChildOf>,
    kids: Query<'w, 's, &'static Children>,
    spans: Query<'w, 's, &'static TextSpan>,
}

impl Written<'_, '_> {
    fn whole(&self, entity: Entity, head: &str) -> String {
        let tail = self.kids.get(entity).into_iter().flat_map(|kids| kids.iter()).filter_map(|kid| self.spans.get(kid).ok());
        tail.fold(head.to_owned(), |text, span| text + &span.0)
    }

    fn layers(&self) -> Vec<Value> {
        let mut held: BTreeMap<Entity, Vec<Value>> = BTreeMap::new();
        for (entity, text, layout, node, transform, visible, clip) in &self.lines {
            let whole = self.whole(entity, &text.0);
            if !visible.get() || whole.trim().is_empty() || node.size().x <= 0.0 {
                continue;
            }
            let Some(open) = open_part(clip) else { continue };
            let area = Rect::from_center_size(transform.translation, node.size());
            let ink = Rect::from_corners(area.min, area.min + layout.size);
            let (scale, shown) = (node.inverse_scale_factor(), area.intersect(open));
            held.entry(self.parents.root_ancestor(entity)).or_default().push(json!({
                "text": whole,
                "rect": sides(area, scale),
                "ink": sides(ink, scale),
                "shown": (!shown.is_empty()).then(|| sides(shown, scale)),
                "box": clip.map(|_| sides(held_to(open, area.union(ink)), scale)),
            }));
        }
        self.roots
            .iter()
            .filter(|(_, node, _, visible, ..)| visible.get() && node.size().x > 0.0 && node.size().y > 0.0)
            .map(|(entity, node, transform, _, fill, layer)| {
                json!({
                    "layer": layer.map_or(0, |layer| layer.0),
                    "fill": fill.map_or(0.0, |fill| fill.0.alpha()),
                    "rect": sides(Rect::from_center_size(transform.translation, node.size()), node.inverse_scale_factor()),
                    "texts": held.remove(&entity).unwrap_or_default(),
                })
            })
            .collect()
    }
}

fn publish(time: Res<Time<Real>>, mut last: Local<Option<Duration>>, mut serial: Local<u32>, board: Board, game: Match, buttons: Buttons, written: Written) {
    let now = time.elapsed();
    if last.is_some_and(|last| now.saturating_sub(last) < PUBLISH_EVERY) {
        return;
    }
    *last = Some(now);
    *serial = serial.wrapping_add(1);
    let Some(page) = web_sys::window() else { return };
    let mut report = report(*serial, &board, &game, &buttons);
    if asked(TEXTS) {
        report["layers"] = json!(written.layers());
    }
    if let Ok(value) = js_sys::JSON::parse(&report.to_string()) {
        let _ = js_sys::Reflect::set(&page, &JsValue::from_str(REPORT), &value);
    }
}

fn report(serial: u32, board: &Board, game: &Match, buttons: &Buttons) -> Value {
    let hud = &game.latest.0;
    let window = board.windows.single().ok();
    json!({
        "serial": serial,
        "state": format!("{:?}", game.state.get()),
        "tick": game.engine.0.tick_number(),
        "seat": game.seat.0,
        "outcome": game.outcome.0,
        "window": window.map(|w| json!({ "width": w.width(), "height": w.height(), "focused": w.focused })),
        "hover": board.hover.0,
        "pickUnit": board.pick.unit,
        "pickGround": board.pick.ground.map(|(x, y)| [x, y]),
        "camera": { "x": board.camera.centre.x, "y": board.camera.centre.y, "distance": board.camera.distance },
        "board": { "rect": board.area.rect, "full": board.area.full, "bounds": board.bounds.0 },
        "lobby": lobby_report(&game.lobby, &game.kits, game.seat.0),
        "clock": hud.clock_s,
        "night": hud.night,
        "gold": hud.gold,
        "reliable": hud.reliable,
        "buyback": { "cost": hud.buyback_cost, "ready": hud.buyback_ready, "wait": hud.buyback_wait_s },
        "glyphLeft": hud.glyph_left_s,
        "winner": hud.winner,
        "kills": hud.kills,
        "fight": hud.fight.as_ref().map(|fight| &fight.lines),
        "recap": hud.recap,
        "hero": hud.hero.as_ref().map(|hero| hero_report(hero, &game.seen.units)),
        "courier": hud.courier.as_ref().map(|courier| courier_report(courier, &game.seen.units)),
        "shop": shop_report(hud),
        "stash": game.panels.info.stash().map(|held| json!({ "slot": held.slot, "name": held.name, "count": held.count })).collect::<Vec<_>>(),
        "scoreboard": score_report(hud),
        "selected": game.selection.0,
        "armed": game.controls.armed.map(|armed| json!({ "item": armed.item, "slot": armed.slot, "aim": aim_name(armed.aim) })),
        "next": next_report(game.controls.next),
        "open": PANELS.iter().filter(|(window, _)| game.panels.is_open(*window)).map(|(_, name)| *name).collect::<Vec<_>>(),
        "focus": game.panels.focus.map(|focus| match focus {
            TextFocus::Chat(_) => "chat",
            TextFocus::Search => "search",
        }),
        "draft": game.panels.draft,
        "search": game.panels.search,
        "notices": game.notices.lines.iter().map(|line| line.spans.iter().map(|span| span.text.as_str()).collect::<String>()).collect::<Vec<_>>(),
        "heard": {
            "messages": game.heard.messages,
            "sounds": game.heard.sounds,
            "effects": game.heard.effects,
            "events": game.heard.events.iter().map(|(name, last)| (name.clone(), json!({ "count": last.count, "mine": last.mine, "x": last.x, "y": last.y, "text": last.text }))).collect::<serde_json::Map<String, Value>>(),
        },
        "hash": {
            "checked": game.check.checked,
            "mismatches": game.check.mismatches,
            "refused": game.check.refused,
            "last": format!("{:016x}", game.check.last_hash),
            "error": game.check.last_error,
        },
        "units": game.seen.units.iter().map(|unit| unit_report(unit, board, game)).collect::<Vec<_>>(),
        "buttons": buttons.iter().filter_map(button_report).collect::<Vec<_>>(),
    })
}

fn lobby_report(lobby: &Lobby, kits: &Kits, seat: u8) -> Value {
    let offers: Vec<Value> = lobby
        .offers
        .get(usize::from(seat))
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(slot, &code)| {
            let hero = hero_at(lobby.pack(), code)?;
            Some(json!({ "slot": slot, "hero": hero, "targets": kits.0.get(hero), "rect": pick_rect(slot) }))
        })
        .collect();
    let assigned = lobby.assigned.get(usize::from(seat)).and_then(|&code| hero_at(lobby.pack(), code));
    json!({
        "mode": lobby.mode,
        "pack": lobby.pack().title(),
        "refused": lobby.refused_host,
        "modeName": Mode::from_code(lobby.mode).label(),
        "drafting": lobby.drafting,
        "started": lobby.started,
        "clock": lobby.draft_clock,
        "offers": offers,
        "assigned": assigned,
        "assignedTitle": assigned.map(|hero| hero_title(lobby.pack(), hero)),
        "fill": FILL_RECT,
        "start": START_RECT,
        "modeRect": MODE_RECT,
    })
}

fn place_of(unit: u32, units: &[Seen]) -> Option<[f32; 2]> {
    units.iter().find(|seen| seen.id == unit).map(|seen| [seen.x, seen.y])
}

fn hero_report(hero: &HeroHud, units: &[Seen]) -> Value {
    json!({
        "unit": hero.unit,
        "name": hero.name,
        "level": hero.level,
        "xp": hero.xp,
        "hp": hero.hp,
        "hpMax": hero.hp_max,
        "mana": hero.mana,
        "manaMax": hero.mana_max,
        "alive": hero.alive,
        "respawn": hero.respawn_s,
        "points": hero.skill_points,
        "abilities": hero.abilities.iter().map(ability_report).collect::<Vec<_>>(),
        "items": hero.items.iter().map(item_report).collect::<Vec<_>>(),
        "statuses": hero.statuses.iter().map(|(name, _)| name).collect::<Vec<_>>(),
        "at": place_of(hero.unit, units),
    })
}

fn ability_report(ability: &AbilityHud) -> Value {
    let key = if ability.key == char::default() { String::new() } else { ability.key.to_ascii_lowercase().to_string() };
    json!({
        "slot": ability.slot,
        "name": ability.name,
        "key": key,
        "rank": ability.rank,
        "max": ability.max,
        "cooldown": ability.cooldown_s,
        "mana": ability.mana,
        "target": ability.target,
        "passive": ability.passive,
        "learnable": ability.learnable,
        "ready": ability.ready,
    })
}

fn item_report(item: &ItemHud) -> Value {
    json!({ "slot": item.slot, "name": item.name, "count": item.count, "cooldown": item.cooldown_s, "target": item.target, "locked": item.locked })
}

fn courier_report(courier: &CourierHud, units: &[Seen]) -> Value {
    json!({ "unit": courier.unit, "alive": courier.alive, "respawn": courier.respawn_s, "items": courier.items.iter().map(item_report).collect::<Vec<_>>(), "at": place_of(courier.unit, units) })
}

fn shop_report(hud: &HudView) -> Vec<Value> {
    hud.shop.iter().map(|row| json!({ "index": row.index, "name": row.name, "cost": row.cost, "affordable": row.affordable, "inReach": row.in_reach, "stock": row.stock })).collect()
}

fn score_report(hud: &HudView) -> Vec<Value> {
    hud.scoreboard.iter().map(|row| json!({ "seat": row.seat, "team": row.team, "hero": row.hero, "level": row.level, "kills": row.kills, "deaths": row.deaths, "assists": row.assists, "lastHits": row.last_hits, "respawn": row.respawn_s })).collect()
}

fn aim_name(aim: Aim) -> &'static str {
    match aim {
        Aim::Unit => "unit",
        Aim::Point => "point",
        Aim::UnitOrPoint => "either",
    }
}

fn next_report(next: NextClick) -> Value {
    match next {
        NextClick::None => Value::Null,
        NextClick::Move => json!({ "kind": "move" }),
        NextClick::AttackMove => json!({ "kind": "attack" }),
        NextClick::Patrol => json!({ "kind": "patrol" }),
        NextClick::Drop(slot) => json!({ "kind": "drop", "slot": slot }),
    }
}

fn unit_report(unit: &Seen, board: &Board, game: &Match) -> Value {
    json!({
        "id": unit.id,
        "x": unit.x,
        "y": unit.y,
        "owner": unit.owner,
        "hostile": unit.hostile,
        "mobile": unit.mobile,
        "structure": game.engine.0.is_structure(unit.id),
        "hp": unit.hp,
        "hpMax": unit.hp_max,
        "pixel": board.projector.pixel(unit.x, unit.y, UNIT_LIFT).map(|at| [at.x, at.y]),
    })
}

fn sides(area: Rect, scale: f32) -> [f32; 4] {
    [area.min.x * scale, area.min.y * scale, area.width() * scale, area.height() * scale]
}

fn open_part(clip: Option<&CalculatedClip>) -> Option<Rect> {
    let whole = Rect::from_corners(Vec2::splat(-UNCLIPPED), Vec2::splat(UNCLIPPED));
    let Some(clip) = clip else { return Some(whole) };
    Some(clip.rects()?.iter().fold(whole, |open, held| {
        let to_world = held.world_to_clip_local.inverse();
        let known = held.rect.intersect(Rect::from_corners(Vec2::splat(-2.0 * UNCLIPPED), Vec2::splat(2.0 * UNCLIPPED)));
        open.intersect(Rect::from_corners(to_world.transform_point2(known.min), to_world.transform_point2(known.max)))
    }))
}

fn held_to(open: Rect, area: Rect) -> Rect {
    let side = |at: f32, own: f32| if at.abs() >= UNCLIPPED { own } else { at };
    Rect {
        min: Vec2::new(side(open.min.x, area.min.x), side(open.min.y, area.min.y)),
        max: Vec2::new(side(open.max.x, area.max.x), side(open.max.y, area.max.y)),
    }
}

fn button_report((click, node, transform, visible, clip): (&Click, &ComputedNode, &UiGlobalTransform, &InheritedVisibility, Option<&CalculatedClip>)) -> Option<Value> {
    let size = node.size();
    if !visible.get() || size.x <= 0.0 || size.y <= 0.0 {
        return None;
    }
    let area = Rect::from_center_size(transform.translation, size);
    let open = open_part(clip)?;
    let scale = node.inverse_scale_factor();
    let shown = area.intersect(open);
    Some(json!({
        "act": format!("{:?}", click.0),
        "rect": sides(area, scale),
        "shown": (!shown.is_empty()).then(|| sides(shown, scale)),
        "box": clip.map(|_| sides(held_to(open, area), scale)),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::Affine2;

    fn column_clip(top: f32, bottom: f32) -> CalculatedClip {
        let mut clip = CalculatedClip::default();
        let half = (bottom - top) / 2.0;
        let rect = Rect { min: Vec2::new(f32::NEG_INFINITY, -half), max: Vec2::new(f32::INFINITY, half) };
        clip.push_rect(rect, Affine2::from_translation(Vec2::new(300.0, top + half)).inverse());
        clip
    }

    #[test]
    fn a_line_under_the_fold_of_a_scrolled_column_is_not_shown() {
        let clip = column_clip(100.0, 400.0);
        let open = open_part(Some(&clip)).expect("part of the column is open");
        assert_eq!((open.min.y, open.max.y), (100.0, 400.0));
        let row = |top: f32| Rect::new(200.0, top, 260.0, top + 20.0);
        assert!(row(390.0).intersect(open).height() == 10.0 && row(410.0).intersect(open).is_empty());
        assert_eq!(held_to(open, row(410.0)), Rect::new(200.0, 100.0, 260.0, 400.0));
        assert_eq!(open_part(None).map(|open| row(410.0).intersect(open)), Some(row(410.0)));
        assert_eq!(open_part(Some(&CalculatedClip::FullyClipped)), None);
    }

    #[test]
    fn nested_columns_leave_what_both_show() {
        let mut clip = column_clip(100.0, 400.0);
        clip.push_rect(Rect::from_center_size(Vec2::ZERO, Vec2::new(100.0, 100.0)), Affine2::from_translation(Vec2::new(230.0, 420.0)).inverse());
        assert_eq!(open_part(Some(&clip)), Some(Rect::new(180.0, 370.0, 280.0, 400.0)));
    }
}
