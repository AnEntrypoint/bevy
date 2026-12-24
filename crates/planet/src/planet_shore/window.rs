use super::bed::{BedFill, BedJob, BedOutcome, Disturbed, ShoreObstacles, ShoreSand, Texel, build_bed, disturbed_cells};
use super::chart::{CellRect, HALF_M, Seat, exposed};
use super::coast::Coast;
use super::gpu::{BedWrite, ShoreAssets, ShoreFrame, ShoreParams, ShoreReport, ShoreTier, ShoreUploads};
use super::material::{CutSea, CutSeaProbe, ShoreDrawn, cut_the_sea};
use super::pace::{LATE_LONG_S, Pace};
use super::touch::{ShoreInbox, TOUCHES_PER_FRAME, Touch, chosen};
use super::view::{LowestBed, Placed, Planes, Sight, planes_of};
use crate::height::Planet;
use crate::planet_lod::origin::FloatingOrigin;
use crate::planet_lod::yield_slice::sliced;
use crate::planet_veg::gpu::draw::FrozenAnimation;
use crate::planet_water::leaves::LandCache;
use crate::planet_water::surface::WaterMaterial;
use crate::planet_water::world_clock::WorldClockNow;
use bevy::math::{DVec2, DVec3, IVec2};
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, futures::check_ready};
use jayzee_world::{surf, tide, wind};
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::Ordering;

pub const PATTERN_M: f64 = 1024.0;
pub const CLOCK_WRAP_S: f64 = 3600.0;
pub const FROZEN_STEPS: u32 = 360;
const SEAT_ALTITUDE_M: f64 = 45.0;
const LEAVE_ALTITUDE_M: f64 = 60.0;
const SEAT_SPEED_MPS: f64 = 20.0;
const LEAVE_OFFSET_M: f64 = 18.0;
const RETRY_MOVE_M: f64 = 4.0;
const RETRY_TIDE_M: f64 = 0.1;
const RISE_S: f64 = 1.6;
const FALL_S: f64 = 0.5;
const GIVE_WAY_S: f64 = 4.0;
const SETTLE_BEFORE_SHOWN_S: f64 = 1.0;
const FRAMES_BEFORE_CUT: u32 = 3;
const SPEED_SETTLE_S: f64 = 0.3;
const WATCHED_FOR_S: f64 = 1.0;
const STALE_TIDE_M: f64 = 0.1;
pub const KEEP_FIELDS_S: f64 = 10.0;
pub const UPLOAD_BYTES_PER_FRAME: usize = 1 << 20;
const UPLOAD_ROWS: i32 = 32;

#[derive(Resource, Clone)]
pub struct ShoreGround {
    pub planet: Arc<Planet>,
    pub centre: DVec3,
    pub radius: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Purpose {
    Seat(Seat),
    Shift(IVec2),
    Refill,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Seated {
    seat: Seat,
    previous_origin: IVec2,
    inward: DVec2,
    coast: Coast,
    strength: f64,
    steps: u32,
    frames: u32,
    due: bool,
    leaving: bool,
}

struct Arriving {
    seat: Seat,
    inward: DVec2,
    coast: Coast,
    writes: VecDeque<BedWrite>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye {
    pub dir: DVec3,
    pub altitude_m: f64,
}

#[derive(Resource)]
pub struct ShoreWindow {
    tier: ShoreTier,
    seated: Option<Seated>,
    arriving: Option<Arriving>,
    idle_s: f64,
    pace: Pace,
    wave_stands: bool,
    driven_s: Option<f64>,
    time_s: f64,
    serial: u64,
    speed: f64,
    last_eye: Option<DVec3>,
    inland: Option<(DVec3, f64)>,
    task: Option<(Purpose, Task<(BedOutcome, LandCache)>)>,
    tiles: LandCache,
    disturbed: Vec<Disturbed>,
    lowest: LowestBed,
    sight: Sight,
    unseen_s: f64,
    watched: bool,
    paused_tide_m: Option<f64>,
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct ShoreState {
    pub stage: &'static str,
    pub strength: f64,
    pub drawn: bool,
    pub watched: bool,
}

pub fn eased(strength: f64) -> f64 {
    let s = strength.clamp(0.0, 1.0);
    s * s * (3.0 - 2.0 * s)
}

pub fn nowhere(origin: IVec2, size: i32) -> IVec2 {
    origin + IVec2::splat(size * 4)
}

pub fn bed_writes(fill: &BedFill, size: i32) -> Vec<BedWrite> {
    let split = |low: i32, high: i32, longest: i32| {
        let mut runs = Vec::new();
        let mut from = low;
        while from < high {
            let until = ((from.div_euclid(size) + 1) * size).min(high).min(from + longest);
            runs.push((from, until));
            from = until;
        }
        runs
    };
    let rect = &fill.rect;
    let width = rect.width();
    let mut writes = Vec::new();
    for (bottom, top) in split(rect.low.y, rect.high.y, UPLOAD_ROWS) {
        for &(left, right) in &split(rect.low.x, rect.high.x, size) {
            let texels: Vec<Texel> = (bottom..top)
                .flat_map(|y| {
                    let start = ((y - rect.low.y) * width + left - rect.low.x) as usize;
                    fill.texels[start..start + (right - left) as usize].iter().copied()
                })
                .collect();
            writes.push(BedWrite {
                at: UVec2::new(left.rem_euclid(size) as u32, bottom.rem_euclid(size) as u32),
                size: UVec2::new((right - left) as u32, (top - bottom) as u32),
                texels,
            });
        }
    }
    writes
}

impl Seated {
    fn new(seat: Seat, inward: DVec2, coast: Coast) -> Seated {
        Seated { seat, previous_origin: nowhere(seat.origin, seat.size), inward, coast, strength: 0.0, steps: 0, frames: 0, due: true, leaving: false }
    }

    fn start_over(&mut self) {
        let Seated { seat, inward, coast, frames, leaving, .. } = *self;
        *self = Seated { frames, leaving, ..Seated::new(seat, inward, coast) };
    }

    fn covers(&self) -> bool {
        self.frames >= FRAMES_BEFORE_CUT && self.steps > 0
    }
}

impl ShoreWindow {
    pub fn new(tier: ShoreTier) -> ShoreWindow {
        ShoreWindow {
            tier,
            seated: None,
            arriving: None,
            idle_s: f64::INFINITY,
            pace: Pace::new(tier),
            wave_stands: false,
            driven_s: None,
            time_s: 0.0,
            serial: 0,
            speed: 0.0,
            last_eye: None,
            inland: None,
            task: None,
            tiles: LandCache::default(),
            disturbed: Vec::new(),
            lowest: LowestBed::new(tier.cells() as i32),
            sight: Sight::default(),
            unseen_s: 0.0,
            watched: true,
            paused_tide_m: None,
        }
    }

    pub fn state(&self, warm: bool) -> ShoreState {
        let stage = match &self.seated {
            _ if !warm => "compiling",
            Some(seated) if seated.leaving => "leaving",
            Some(_) if !self.watched => "out of view",
            Some(_) if self.pace.rests() => "too slow",
            Some(seated) if seated.strength >= 1.0 => "shown",
            Some(seated) if seated.strength > 0.0 => "rising",
            Some(_) => "settling",
            None if self.arriving.is_some() => "arriving",
            None if self.task.is_some() => "surveying",
            None if self.inland.is_some() => "no coast",
            None => "waiting",
        };
        ShoreState { stage, strength: self.strength(), drawn: self.is_drawn(), watched: self.seated.is_some() && self.watched }
    }

    pub fn is_drawn(&self) -> bool {
        self.sight.drawn && self.seated.is_some_and(|seated| seated.covers())
    }

    pub fn seat(&self) -> Option<Seat> {
        self.seated.map(|seated| seated.seat)
    }

    pub fn strength(&self) -> f64 {
        self.seated.map_or(0.0, |seated| seated.strength)
    }

    pub fn wants_fields(&self) -> bool {
        self.idle_s < KEEP_FIELDS_S
    }

    fn track(&mut self, eye: Eye, delta_s: f64, radius: f64) {
        if let Some(last) = self.last_eye.filter(|_| delta_s > 0.0) {
            let speed = (eye.dir - last).length() * radius / delta_s;
            self.speed += (speed - self.speed) * (1.0 - (-delta_s / SPEED_SETTLE_S).exp());
        }
        self.last_eye = Some(eye.dir);
        self.idle_s = if self.seated.is_some() || self.arriving.is_some() { 0.0 } else { self.idle_s + delta_s };
    }

    fn finish(&mut self, eye: Eye, tide_m: f64) -> Vec<BedWrite> {
        let Some((_, task)) = self.task.as_mut() else { return Vec::new() };
        let Some((outcome, tiles)) = check_ready(task) else { return Vec::new() };
        self.tiles = tiles;
        let Some((purpose, _)) = self.task.take() else { return Vec::new() };
        self.settle(purpose, outcome, eye, tide_m)
    }

    fn settle(&mut self, purpose: Purpose, outcome: BedOutcome, eye: Eye, tide_m: f64) -> Vec<BedWrite> {
        let (fills, inward, coast) = match outcome {
            BedOutcome::Inland => {
                self.inland = Some((eye.dir, tide_m));
                if let Some(seated) = self.seated.as_mut() {
                    seated.leaving = true;
                }
                return Vec::new();
            }
            BedOutcome::Filled { fills, inward, coast } => (fills, inward, coast),
        };
        let size = self.tier.cells() as i32;
        for fill in &fills {
            self.lowest.note(fill);
        }
        let writes = fills.iter().flat_map(|fill| bed_writes(fill, size));
        match (purpose, self.seated.as_mut()) {
            (Purpose::Seat(seat), _) => {
                self.idle_s = 0.0;
                self.arriving = Some(Arriving { seat, inward, coast, writes: writes.collect() });
                return Vec::new();
            }
            (Purpose::Shift(origin), Some(seated)) => {
                seated.seat.origin = origin;
                seated.inward = inward;
                seated.coast = coast;
                seated.due = true;
            }
            (Purpose::Refill, Some(_)) => {}
            (_, None) => return Vec::new(),
        }
        writes.collect()
    }

    fn land(&mut self, ready: bool, eye: Eye, radius: f64) -> Vec<BedWrite> {
        let Some(arriving) = self.arriving.as_mut() else { return Vec::new() };
        let astray = arriving.seat.offset_m(eye.dir, radius).is_none_or(|offset| offset.length() > LEAVE_OFFSET_M);
        if astray || eye.altitude_m > LEAVE_ALTITUDE_M {
            self.arriving = None;
            return Vec::new();
        }
        if !ready {
            return Vec::new();
        }
        let mut sent = Vec::new();
        let mut bytes = 0;
        while let Some(write) = arriving.writes.pop_front() {
            let more = size_of_val(write.texels.as_slice());
            if bytes > 0 && bytes + more > UPLOAD_BYTES_PER_FRAME {
                arriving.writes.push_front(write);
                return sent;
            }
            bytes += more;
            sent.push(write);
        }
        self.seated = Some(Seated::new(arriving.seat, arriving.inward, arriving.coast));
        self.pace.forget();
        self.arriving = None;
        self.unseen_s = f64::INFINITY;
        self.paused_tide_m = None;
        sent
    }

    fn watch(&mut self, planes: Option<&Planes>, centre: DVec3, origin: &FloatingOrigin, tide_m: f64, delta_s: f64, radius: f64) {
        let Some(seated) = self.seated.as_mut() else {
            self.sight = Sight::default();
            return;
        };
        let frame = seated.seat.anchor.moved(seated.seat.centre_m(), radius);
        let placed = Placed { frame, centre: centre + frame.up * radius };
        self.sight = planes.map_or(Sight { drawn: true, near: true }, |planes| self.lowest.sight(planes, seated.seat.origin, &placed, origin.position, tide_m));
        self.unseen_s = if self.sight.near { 0.0 } else { self.unseen_s + delta_s };
        self.watched = self.unseen_s < WATCHED_FOR_S;
        if !self.watched {
            self.paused_tide_m.get_or_insert(tide_m);
        } else if self.paused_tide_m.take().is_some_and(|paused| (paused - tide_m).abs() > STALE_TIDE_M) {
            seated.start_over();
        }
    }

    fn judge(&mut self, eye: Eye, delta_s: f64, radius: f64) {
        let step_s = self.tier.step_s();
        let (idle, running) = (self.task.is_none(), self.running());
        let Some(seated) = self.seated.as_mut() else { return };
        let astray = seated.seat.offset_m(eye.dir, radius).is_none_or(|offset| offset.length() > LEAVE_OFFSET_M);
        seated.leaving |= astray || eye.altitude_m > LEAVE_ALTITUDE_M;
        if seated.leaving {
            seated.strength -= delta_s / FALL_S;
            if seated.strength <= 0.0 && idle {
                self.seated = None;
                self.pace.forget();
                self.disturbed.clear();
                return;
            }
        } else if self.pace.yields() {
            if !self.wave_stands || self.pace.behind_s() > LATE_LONG_S {
                seated.strength -= delta_s / GIVE_WAY_S;
            }
        } else if seated.covers() && f64::from(seated.steps) * step_s >= SETTLE_BEFORE_SHOWN_S {
            seated.strength += delta_s / RISE_S;
        }
        seated.strength = seated.strength.clamp(0.0, 1.0);
        if idle && !(seated.due && running)
            && let Some((seat, shift)) = seated.seat.reanchored(radius)
        {
            seated.seat = seat;
            seated.previous_origin -= shift;
        }
    }

    fn plan(&mut self, eye: Eye, tide_m: f64, radius: f64) -> Option<(Purpose, Seat, Vec<CellRect>)> {
        if self.task.is_some() {
            return None;
        }
        let Some(seated) = self.seated else {
            if self.arriving.is_some() {
                return None;
            }
            self.disturbed.clear();
            let settled = self.inland.is_some_and(|(dir, tide)| (eye.dir - dir).length() * radius < RETRY_MOVE_M && (tide - tide_m).abs() < RETRY_TIDE_M);
            if settled || eye.altitude_m > SEAT_ALTITUDE_M || self.speed > SEAT_SPEED_MPS {
                return None;
            }
            let seat = Seat::at(eye.dir, self.tier.cells() as i32);
            return Some((Purpose::Seat(seat), seat, vec![CellRect::window(seat.origin, seat.size)]));
        };
        if seated.leaving || (seated.due && self.running()) {
            return None;
        }
        let torn = std::mem::take(&mut self.disturbed);
        if let Some(rect) = torn.iter().filter_map(|disturbed| disturbed_cells(disturbed, &seated.seat, radius)).reduce(|a, b| a.joined(&b)) {
            return Some((Purpose::Refill, seated.seat, vec![rect]));
        }
        let origin = seated.seat.aimed(seated.seat.offset_m(eye.dir, radius)?);
        (origin != seated.seat.origin).then(|| (Purpose::Shift(origin), Seat { origin, ..seated.seat }, exposed(seated.seat.origin, origin, seated.seat.size)))
    }

    fn running(&self) -> bool {
        self.watched && !self.pace.rests()
    }

    fn passed(&mut self, sea_s: f64) -> f64 {
        self.driven_s.replace(sea_s).map_or(0.0, |before| sea_s - before)
    }

    fn step(&mut self, delta_s: f64, frozen: bool) -> u32 {
        let step_s = self.tier.step_s();
        if frozen {
            self.pace.wake();
        } else if !self.watched {
            self.pace.forget();
        }
        let watched = self.watched;
        let Some(seated) = self.seated.as_mut().filter(|_| watched) else { return 0 };
        let steps = if !frozen {
            let rested = self.pace.rests();
            let paced = self.pace.steps(delta_s, seated.due, seated.strength);
            if rested || paced.is_none() {
                seated.start_over();
            }
            paced.unwrap_or(0)
        } else if seated.steps < FROZEN_STEPS {
            self.tier.most_steps()
        } else {
            u32::from(seated.due)
        };
        seated.steps = seated.steps.saturating_add(steps);
        self.time_s = (self.time_s + f64::from(steps) * step_s) % CLOCK_WRAP_S;
        steps
    }

    fn params(&self, steps: u32, ground: &ShoreGround, origin: &FloatingOrigin, now: &WorldClockNow, tide_m: f64, touches: usize, passed_s: f64) -> ShoreParams {
        let Some(seated) = &self.seated else { return ShoreParams { size: self.tier.cells() as i32, half_m: HALF_M as f32, cell_m: self.tier.cell_m() as f32, ..default() } };
        let seat = &seated.seat;
        let frame = seat.anchor.moved(seat.centre_m(), ground.radius);
        let blown = wind_over(frame.up, now);
        let (coast_at, coast_turn) = seated.coast.placed(&frame, ground.radius);
        let sea_s = now.seconds() - self.pace.behind_s();
        let waves = surf::breakers(now.clock.seed, sea_s, now.front.climate(now.clock, now.fraction).sea);
        let height = |wave: surf::Breaker| if super::draws_the_earlier_sea() { 0.0 } else { wave.height_m() as f32 };
        ShoreParams {
            centre_in_render: origin.to_local(ground.centre + frame.up * ground.radius),
            half_m: HALF_M as f32,
            east: frame.east.as_vec3(),
            cell_m: self.tier.cell_m() as f32,
            north: frame.north.as_vec3(),
            strength: eased(seated.strength) as f32,
            up: frame.up.as_vec3(),
            radius: ground.radius as f32,
            origin: seat.origin,
            previous_origin: seated.previous_origin,
            pattern: seat.pattern(PATTERN_M).as_vec2(),
            inward: seated.inward.as_vec2(),
            wind: Vec2::new(blown.dot(frame.east) as f32, blown.dot(frame.north) as f32),
            size: seat.size,
            covers: f32::from(seated.covers()),
            step_s: self.tier.step_s() as f32,
            frame_s: (f64::from(steps) * self.tier.step_s()) as f32,
            time: self.time_s as f32,
            tide: tide_m as f32,
            spray_gain: self.tier.spray_gain(),
            seed: self.serial as u32,
            touches: touches as u32,
            surf_passed: passed_s as f32,
            coast_turn,
            coast_at,
            coast_low: seated.coast.low,
            waves: waves.map(|wave| Vec2::new(wave.due_s(sea_s) as f32, height(wave))),
            coast: seated.coast.nodes,
        }
    }

    fn touched(&self, inbox: &mut ShoreInbox, steps: u32, radius: f64) -> Vec<Touch> {
        let Some(seated) = self.seated.as_ref().filter(|_| self.running()) else {
            inbox.touches.clear();
            return Vec::new();
        };
        if steps == 0 || inbox.touches.is_empty() {
            return Vec::new();
        }
        let frame = seated.seat.anchor.moved(seated.seat.centre_m(), radius);
        let touches = chosen(&inbox.touches, &seated.seat, &frame, radius);
        inbox.touches.clear();
        touches
    }

    fn stepped(&mut self, steps: u32) {
        let Some(seated) = self.seated.as_mut() else { return };
        seated.frames = seated.frames.saturating_add(1);
        if steps > 0 {
            seated.previous_origin = seated.seat.origin;
            seated.due = false;
        }
    }
}

pub fn wind_over(up: DVec3, now: &WorldClockNow) -> DVec3 {
    let blown = DVec3::from_array(wind::over(now.clock, now.fraction, now.front, up.to_array()));
    blown - up * blown.dot(up)
}

#[allow(clippy::too_many_arguments)]
pub fn drive_window(
    mut window: ResMut<ShoreWindow>,
    ground: Res<ShoreGround>,
    origin: Res<FloatingOrigin>,
    now: Res<WorldClockNow>,
    time: Res<Time>,
    frozen: Option<Res<FrozenAnimation>>,
    report: Res<ShoreReport>,
    cameras: Query<(&Transform, Option<&Projection>), With<Camera3d>>,
    mut sand: ResMut<ShoreSand>,
    mut obstacles: ResMut<ShoreObstacles>,
    mut uploads: ResMut<ShoreUploads>,
    mut frame: ResMut<ShoreFrame>,
    assets: Res<ShoreAssets>,
    mut inbox: ResMut<ShoreInbox>,
) {
    if !sand.disturbed.is_empty() {
        window.disturbed.append(&mut sand.disturbed);
    }
    if !obstacles.disturbed.is_empty() {
        window.disturbed.append(&mut obstacles.disturbed);
    }
    let Some((camera, projection)) = cameras.iter().next() else { return };
    let from_centre = origin.to_world(camera.translation) - ground.centre;
    let Some(dir) = from_centre.try_normalize() else { return };
    let (delta_s, radius) = (time.delta_secs_f64(), ground.radius);
    let tide_m = tide::level_m(now.clock, now.fraction);
    let eye = Eye { dir, altitude_m: from_centre.length() - radius - tide_m };
    window.track(eye, delta_s, radius);
    window.pace.measure(delta_s, now.seconds());
    if !report.0.warm.load(Ordering::Relaxed) {
        return;
    }
    let written = window.finish(eye, tide_m);
    uploads.0.extend(written);
    let ready = assets.is_whole() && report.0.fitted.load(Ordering::Relaxed) == assets.cells;
    let landed = window.land(ready, eye, radius);
    uploads.0.extend(landed);
    let planes = projection.map(|projection| planes_of(camera, projection));
    window.watch(planes.as_ref(), ground.centre, &origin, tide_m, delta_s, radius);
    window.wave_stands = window.seated.as_ref().is_some_and(|seated| {
        let sea_s = now.seconds() - window.pace.behind_s();
        let slope = seated.coast.slope_at_the_middle();
        surf::breakers(now.clock.seed, sea_s, now.front.climate(now.clock, now.fraction).sea).iter().any(|wave| surf::stands(slope, wave.due_s(sea_s), wave.height_m()))
    });
    window.judge(eye, delta_s, radius);
    if let Some((purpose, seat, rects)) = window.plan(eye, tide_m, radius) {
        let job = BedJob { seat, rects, radius, tide_m, sand: sand.chunks(), obstacles: obstacles.standing() };
        let (planet, tiles) = (ground.planet.clone(), std::mem::take(&mut window.tiles));
        window.task = Some((purpose, AsyncComputeTaskPool::get().spawn(sliced(build_bed(planet, job, tiles)))));
    }
    let steps = window.step(delta_s, frozen.is_some());
    if steps > 0 {
        window.serial += 1;
    }
    let behind_s = window.pace.behind_s();
    let passed_s = if steps > 0 { window.passed(now.seconds() - behind_s) } else { 0.0 };
    let given = window.touched(&mut inbox, steps, radius);
    let mut touches = [Touch::default(); TOUCHES_PER_FRAME];
    touches[..given.len()].copy_from_slice(&given);
    let next = ShoreFrame { params: window.params(steps, &ground, &origin, &now, tide_m, given.len(), passed_s), steps, serial: window.serial, behind_s, passed_s, touches };
    window.stepped(steps);
    frame.set_if_neq(next);
}

pub fn show_window(
    mut commands: Commands,
    window: Res<ShoreWindow>,
    report: Res<ShoreReport>,
    cut: Option<Res<CutSea>>,
    seas: Query<Entity, With<MeshMaterial3d<WaterMaterial>>>,
    probes: Query<Entity, With<CutSeaProbe>>,
    mut drawn: Query<&mut Visibility, With<ShoreDrawn>>,
    mut state: ResMut<ShoreState>,
) {
    let warm = report.0.warm.load(Ordering::Relaxed);
    if warm && let Some(cut) = cut {
        cut_the_sea(&mut commands, &cut, &seas, &probes);
    }
    state.set_if_neq(window.state(warm));
    let wanted = if !warm || window.is_drawn() { Visibility::Inherited } else { Visibility::Hidden };
    for mut visibility in &mut drawn {
        visibility.set_if_neq(wanted);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet_shore::bed::BedFill;
    use crate::planet_shore::chart::Anchor;
    use crate::planet_shore::pace::LATE_MOST_S;

    const RADIUS: f64 = 63_600.0;
    const TIER: ShoreTier = ShoreTier::Low;
    const SIZE: i32 = 256;

    fn eye(dir: DVec3) -> Eye {
        Eye { dir: dir.normalize(), altitude_m: 2.0 }
    }

    fn filled(rects: &[CellRect]) -> BedOutcome {
        let fills = rects.iter().map(|rect| BedFill { rect: *rect, texels: rect.cells().map(|cell| [cell.x as f32, cell.y as f32, 0.0, 0.0]).collect() }).collect();
        BedOutcome::Filled { fills, inward: DVec2::X, coast: Coast::default() }
    }

    fn stamp(texture: &mut [[f32; 4]], writes: &[BedWrite]) {
        for write in writes {
            for (index, texel) in write.texels.iter().enumerate() {
                let (x, y) = (write.at.x as usize + index % write.size.x as usize, write.at.y as usize + index / write.size.x as usize);
                texture[y * SIZE as usize + x] = *texel;
            }
        }
    }

    fn walk(window: &mut ShoreWindow, texture: &mut [[f32; 4]], eye: Eye) -> u32 {
        window.track(eye, 1.0 / 60.0, RADIUS);
        window.judge(eye, 1.0 / 60.0, RADIUS);
        if let Some((purpose, _, rects)) = window.plan(eye, 0.0, RADIUS) {
            let writes = window.settle(purpose, filled(&rects), eye, 0.0);
            stamp(texture, &writes);
        }
        let landed = window.land(true, eye, RADIUS);
        stamp(texture, &landed);
        let steps = window.step(1.0 / 60.0, false);
        window.stepped(steps);
        steps
    }

    #[test]
    fn every_cell_of_a_moving_window_finds_its_own_bed_in_the_wrapped_texture() {
        let mut window = ShoreWindow::new(TIER);
        let mut texture = vec![[f32::NAN; 4]; (SIZE * SIZE) as usize];
        let path = Anchor::at(DVec3::new(0.3, 0.5, 0.8));
        let mut moves = 0;
        let mut last = None;
        for n in 0..900 {
            let at = DVec2::new(f64::from(n) * 0.03, f64::from(n) * -0.017);
            walk(&mut window, &mut texture, eye(path.dir(at, RADIUS)));
            let seat = window.seat().expect("a slow low walker keeps its window");
            moves += i32::from(last.is_some_and(|origin| origin != seat.origin));
            last = Some(seat.origin);
            if n % 90 == 0 {
                for cell in CellRect::window(seat.origin, SIZE).cells() {
                    let slot = (cell.y.rem_euclid(SIZE) * SIZE + cell.x.rem_euclid(SIZE)) as usize;
                    assert_eq!([texture[slot][0], texture[slot][1]], [cell.x as f32, cell.y as f32], "frame {n}");
                }
            }
        }
        assert!(moves > 5, "the window moved {moves} times");
    }

    #[test]
    fn a_new_anchor_keeps_every_cell_in_its_texel_and_in_its_place() {
        let mut seat = Seat::at(DVec3::new(0.3, 0.5, 0.8), SIZE);
        seat.origin += IVec2::new(SIZE * 3 + 40, -SIZE * 3 - 72);
        let (moved, shift) = seat.reanchored(RADIUS).expect("three spans out is far enough");
        assert_eq!(shift % IVec2::splat(SIZE), IVec2::ZERO);
        for corner in [IVec2::ZERO, IVec2::new(SIZE, 0), IVec2::new(0, SIZE), IVec2::splat(SIZE)] {
            let before = seat.anchor.dir(seat.cell_centre_m(seat.origin + corner), RADIUS) * RADIUS;
            let after = moved.anchor.dir(moved.cell_centre_m(moved.origin + corner), RADIUS) * RADIUS;
            assert!((before - after).length() < 0.01, "a cell moved {} m", (before - after).length());
        }
        assert!((seat.pattern(PATTERN_M) - moved.pattern(PATTERN_M)).length() < 1e-6);
        assert!(moved.reanchored(RADIUS).is_none());
    }

    #[test]
    fn a_window_that_moved_always_steps_and_tells_the_shader_where_it_was() {
        let mut window = ShoreWindow::new(TIER);
        let mut texture = vec![[0.0; 4]; (SIZE * SIZE) as usize];
        let path = Anchor::at(DVec3::Z);
        assert_eq!(walk(&mut window, &mut texture, eye(DVec3::Z)).max(1), 1);
        let first = window.seated.unwrap();
        assert_eq!(first.previous_origin, first.seat.origin);
        window.pace.forget();
        let away = eye(path.dir(DVec2::new(4.0, 0.0), RADIUS));
        let (purpose, _, rects) = window.plan(away, 0.0, RADIUS).expect("four metres is more than eight cells");
        window.settle(purpose, filled(&rects), away, 0.0);
        let held = window.seated.unwrap();
        assert_ne!(held.previous_origin, held.seat.origin);
        assert_eq!(window.step(0.0, false), 1, "a moved window has to fill its new cells even in a frame with no time");
    }

    #[test]
    fn the_window_leaves_before_the_camera_reaches_its_faded_edge_and_never_flies() {
        let mut window = ShoreWindow::new(TIER);
        let mut texture = vec![[0.0; 4]; (SIZE * SIZE) as usize];
        for _ in 0..600 {
            walk(&mut window, &mut texture, eye(DVec3::Z));
        }
        assert_eq!(window.strength(), 1.0);
        let jump = eye(Anchor::at(DVec3::Z).dir(DVec2::new(30.0, 0.0), RADIUS));
        let mut before = 1.0;
        while window.seated.is_some_and(|seated| seated.strength > 0.0) {
            window.judge(jump, 1.0 / 60.0, RADIUS);
            assert!(before - window.strength() < 0.05, "the window vanished in one frame");
            before = window.strength();
        }
        window.judge(jump, 1.0 / 60.0, RADIUS);
        assert!(window.seat().is_none());
        assert!(window.plan(Eye { altitude_m: 80.0, ..jump }, 0.0, RADIUS).is_none());
    }

    #[test]
    fn no_coast_means_no_steps_and_no_second_look_from_the_same_spot() {
        let mut window = ShoreWindow::new(TIER);
        let here = eye(DVec3::Z);
        let (purpose, ..) = window.plan(here, 0.0, RADIUS).unwrap();
        window.settle(purpose, BedOutcome::Inland, here, 0.0);
        assert!(window.seat().is_none() && window.plan(here, 0.0, RADIUS).is_none());
        assert_eq!(window.step(0.1, false), 0);
        assert!(window.plan(eye(Anchor::at(DVec3::Z).dir(DVec2::new(9.0, 0.0), RADIUS)), 0.0, RADIUS).is_some());
    }

    #[test]
    fn the_first_bed_waits_for_its_textures_and_then_arrives_in_small_pieces() {
        let mut window = ShoreWindow::new(ShoreTier::High);
        let here = eye(DVec3::Z);
        window.track(here, 1.0 / 60.0, RADIUS);
        assert!(!window.wants_fields(), "no coast was found, so nothing may be allocated");
        let (purpose, _, rects) = window.plan(here, 0.0, RADIUS).unwrap();
        assert!(window.settle(purpose, filled(&rects), here, 0.0).is_empty());
        assert!(window.wants_fields());
        assert!(window.land(false, here, RADIUS).is_empty() && window.seat().is_none());
        assert!(window.plan(here, 0.0, RADIUS).is_none(), "a second survey ran while the first bed was arriving");
        let (mut frames, mut texels) = (0, 0);
        while window.seat().is_none() {
            let sent: usize = window.land(true, here, RADIUS).iter().map(|write| write.texels.len()).sum();
            assert!(sent > 0 && sent * size_of::<Texel>() <= UPLOAD_BYTES_PER_FRAME);
            texels += sent;
            frames += 1;
        }
        assert_eq!(texels, 512 * 512);
        assert!((4..=6).contains(&frames), "the bed took {frames} frames");
        window.seated = None;
        for _ in 0..(KEEP_FIELDS_S as i32 + 1) {
            window.track(here, 1.0, RADIUS);
        }
        assert!(!window.wants_fields(), "the textures stay after the coast is gone");
    }

    #[test]
    fn a_camera_that_turned_away_never_seats_the_bed_it_asked_for() {
        let mut window = ShoreWindow::new(TIER);
        let here = eye(DVec3::Z);
        let (purpose, _, rects) = window.plan(here, 0.0, RADIUS).unwrap();
        window.settle(purpose, filled(&rects), here, 0.0);
        let gone = eye(Anchor::at(DVec3::Z).dir(DVec2::new(30.0, 0.0), RADIUS));
        assert!(window.land(true, gone, RADIUS).is_empty() && window.seat().is_none() && window.arriving.is_none());
    }

    #[test]
    fn a_frozen_page_settles_after_a_fixed_number_of_steps() {
        let mut window = ShoreWindow::new(TIER);
        let here = eye(DVec3::Z);
        let (purpose, _, rects) = window.plan(here, 0.0, RADIUS).unwrap();
        window.settle(purpose, filled(&rects), here, 0.0);
        window.land(true, here, RADIUS);
        let mut steps = 0;
        for _ in 0..1000 {
            steps += window.step(0.0, true);
            window.stepped(1);
        }
        assert_eq!(steps, FROZEN_STEPS);
    }

    const COAST_EAST_M: f64 = 20.0;
    const FRAME_S: f64 = 1.0 / 60.0;

    fn coast(rects: &[CellRect]) -> BedOutcome {
        let bed = |cell: IVec2| if (f64::from(cell.x) + 0.5) * TIER.cell_m() > COAST_EAST_M { -3.0 } else { 8.0 };
        let fills = rects.iter().map(|rect| BedFill { rect: *rect, texels: rect.cells().map(|cell| [bed(cell), bed(cell), bed(cell), 0.0]).collect() }).collect();
        BedOutcome::Filled { fills, inward: DVec2::NEG_X, coast: Coast::default() }
    }

    fn glance(window: &mut ShoreWindow, north_m: f64, eastward: f64, tide_m: f64) -> u32 {
        let path = Anchor::at(DVec3::Z);
        let eye = eye(path.dir(DVec2::new(0.0, north_m), RADIUS));
        let origin = FloatingOrigin { position: eye.dir * (RADIUS + 3.0) };
        let camera = Transform::IDENTITY.looking_to((path.east * eastward - path.up * 0.2).as_vec3(), path.up.as_vec3());
        let projection = Projection::Perspective(PerspectiveProjection { aspect_ratio: 16.0 / 9.0, ..default() });
        window.track(eye, FRAME_S, RADIUS);
        window.land(true, eye, RADIUS);
        window.watch(Some(&planes_of(&camera, &projection)), DVec3::ZERO, &origin, tide_m, FRAME_S, RADIUS);
        window.judge(eye, FRAME_S, RADIUS);
        if let Some((purpose, _, rects)) = window.plan(eye, tide_m, RADIUS) {
            window.settle(purpose, coast(&rects), eye, tide_m);
        }
        let steps = window.step(FRAME_S, false);
        window.stepped(steps);
        steps
    }

    fn shown_coast() -> ShoreWindow {
        let mut window = ShoreWindow::new(TIER);
        for _ in 0..400 {
            glance(&mut window, 0.0, 1.0, 0.0);
        }
        assert_eq!(window.state(true), ShoreState { stage: "shown", strength: 1.0, drawn: true, watched: true });
        window
    }

    #[test]
    fn a_coast_behind_the_camera_costs_no_step_and_no_draw_until_the_camera_turns() {
        let mut window = ShoreWindow::new(TIER);
        let steps: u32 = (0..300).map(|_| glance(&mut window, 0.0, -1.0, 0.0)).sum();
        assert_eq!(steps, 0);
        assert_eq!(window.state(true), ShoreState { stage: "out of view", strength: 0.0, drawn: false, watched: false });
        assert!(glance(&mut window, 0.0, 1.0, 0.0) > 0, "the coast came into view and stood still");
        for _ in 0..300 {
            glance(&mut window, 0.0, 1.0, 0.0);
        }
        assert!(window.is_drawn() && window.strength() == 1.0);
    }

    #[test]
    fn a_coast_that_comes_back_into_view_goes_on_from_where_it_paused() {
        let mut window = shown_coast();
        let turned: Vec<u32> = (0..90).map(|_| glance(&mut window, 0.0, -1.0, 0.0)).collect();
        assert!(turned[..30].iter().sum::<u32>() > 0, "a short glance away stopped the water");
        assert_eq!(turned[70..].iter().sum::<u32>(), 0);
        let paused = window.seated.unwrap();
        for n in 0..400 {
            assert_eq!(glance(&mut window, f64::from(n) * 0.03, -1.0, 0.0), 0);
            assert!(!window.is_drawn());
        }
        let waiting = window.seated.unwrap();
        assert_ne!(waiting.seat.origin, paused.seat.origin, "the window has to follow the camera while it waits");
        assert_eq!(waiting.previous_origin, paused.seat.origin, "the water still lies where the last step left it");
        let steps = glance(&mut window, 12.0, 1.0, 0.0);
        assert!((1..=TIER.most_steps()).contains(&steps), "{steps} steps on the first frame back");
        assert!(window.is_drawn() && window.strength() == 1.0, "the shore has to be there on the first frame back");
        assert_eq!(window.seated.unwrap().previous_origin, window.seated.unwrap().seat.origin);
    }

    #[test]
    fn a_shore_paused_at_another_tide_rises_again_from_the_far_sea() {
        let mut window = shown_coast();
        for _ in 0..120 {
            glance(&mut window, 0.0, -1.0, 0.0);
        }
        let mut before = window.strength();
        assert_eq!(before, 1.0);
        glance(&mut window, 0.0, 1.0, STALE_TIDE_M * 3.0);
        assert_eq!(window.strength(), 0.0, "water of the old tide was shown");
        before = before.min(window.strength());
        for _ in 0..300 {
            glance(&mut window, 0.0, 1.0, STALE_TIDE_M * 3.0);
            assert!(window.strength() - before < 0.05);
            before = window.strength();
        }
        assert_eq!(before, 1.0);
    }

    fn seated(tier: ShoreTier) -> ShoreWindow {
        let mut window = ShoreWindow::new(tier);
        window.seated = Some(Seated::new(Seat::at(DVec3::Z, tier.cells() as i32), DVec2::X, Coast::default()));
        window.stepped(1);
        window
    }

    fn page_frame(window: &mut ShoreWindow, delta_s: f64, sea_s: f64) -> u32 {
        let here = eye(DVec3::Z);
        window.track(here, delta_s, RADIUS);
        window.pace.measure(delta_s, sea_s);
        window.judge(here, delta_s, RADIUS);
        let steps = window.step(delta_s, false);
        window.stepped(steps);
        steps
    }

    fn page_seconds(window: &mut ShoreWindow, sea_s: &mut f64, rate: f64, seconds: f64, mut seen: impl FnMut(&ShoreWindow, u32, f64)) {
        for frame in 0..(rate * seconds).round() as u32 {
            *sea_s += 1.0 / rate;
            let steps = page_frame(window, 1.0 / rate, *sea_s);
            seen(window, steps, f64::from(frame + 1) / rate);
        }
    }

    #[test]
    fn a_page_too_slow_for_the_near_water_fades_to_the_open_sea_and_comes_back() {
        for tier in ShoreTier::ALL {
            for rate in [20.0, 10.0] {
                let (mut window, mut sea_s) = (seated(tier), 0.0);
                page_seconds(&mut window, &mut sea_s, 60.0, 5.0, |_, _, _| {});
                assert_eq!(window.strength(), 1.0);
                let (mut before, mut latest) = (1.0, 0.0f64);
                page_seconds(&mut window, &mut sea_s, rate, 60.0, |window, steps, at_s| {
                    let strength = window.strength();
                    assert!(before - strength <= 1.0 / rate / GIVE_WAY_S + 1e-9, "{tier:?} at {rate} frames a second cut from {before} to {strength}");
                    before = strength;
                    if strength > 0.0 {
                        latest = latest.max(window.pace.behind_s());
                    }
                    if at_s > 12.0 {
                        assert_eq!((strength, steps, window.state(true).stage), (0.0, 0, "too slow"), "{tier:?} at {rate} frames a second after {at_s} s");
                    }
                });
                assert!(latest > 1.4 && latest <= 2.0 * LATE_LONG_S, "{tier:?} at {rate} frames a second showed water {latest} s late");
                page_seconds(&mut window, &mut sea_s, 60.0, 4.0, |_, _, _| {});
                assert_eq!(window.strength(), 1.0, "{tier:?} stayed away after the page was fast again");
            }
        }
    }

    #[test]
    fn a_short_slow_spell_never_takes_the_near_water_away() {
        for tier in ShoreTier::ALL {
            let (mut window, mut sea_s) = (seated(tier), 0.0);
            page_seconds(&mut window, &mut sea_s, 60.0, 5.0, |_, _, _| {});
            for _ in 0..3 {
                page_seconds(&mut window, &mut sea_s, 18.0, 2.5, |window, steps, at_s| assert!(window.strength() == 1.0 && steps > 0, "{tier:?} lost its water {at_s} s into a slow spell"));
                page_seconds(&mut window, &mut sea_s, 60.0, 12.0, |window, _, at_s| assert_eq!(window.strength(), 1.0, "{tier:?} lost its water {at_s} s after a slow spell"));
            }
        }
    }

    #[test]
    fn a_wave_that_stands_is_drawn_to_its_end_before_the_water_gives_way() {
        for tier in ShoreTier::ALL {
            let (mut window, mut sea_s) = (seated(tier), 0.0);
            page_seconds(&mut window, &mut sea_s, 60.0, 5.0, |_, _, _| {});
            window.wave_stands = true;
            page_seconds(&mut window, &mut sea_s, 18.0, 8.0, |window, _, at_s| assert_eq!(window.strength(), 1.0, "{tier:?} let go of a standing wave after {at_s} s"));
            assert!(window.pace.yields());
            window.wave_stands = false;
            page_seconds(&mut window, &mut sea_s, 18.0, GIVE_WAY_S + 0.2, |_, _, _| {});
            assert_eq!(window.strength(), 0.0, "{tier:?} never gave way");
        }
    }

    #[test]
    fn water_that_had_begun_to_give_way_rises_again_when_the_page_recovers() {
        for tier in ShoreTier::ALL {
            let (mut window, mut sea_s) = (seated(tier), 0.0);
            page_seconds(&mut window, &mut sea_s, 60.0, 5.0, |_, _, _| {});
            let mut slow_s = 0.0;
            while window.strength() > 0.7 {
                page_seconds(&mut window, &mut sea_s, 18.0, 1.0 / 18.0, |_, _, _| {});
                slow_s += 1.0 / 18.0;
                assert!(slow_s < 20.0);
            }
            let mut least = 1.0f64;
            page_seconds(&mut window, &mut sea_s, 60.0, 6.0, |window, _, _| least = least.min(window.strength()));
            assert!(least > 0.4 && window.strength() == 1.0, "{tier:?} fell to {least} after {slow_s} s of slow frames");
        }
    }

    #[test]
    fn a_page_that_starts_too_slow_never_shows_the_near_water() {
        for tier in ShoreTier::ALL {
            for rate in [20.0, 10.0] {
                let (mut window, mut sea_s) = (seated(tier), 0.0);
                page_seconds(&mut window, &mut sea_s, rate, 60.0, |window, _, at_s| assert_eq!(window.strength(), 0.0, "{tier:?} at {rate} frames a second after {at_s} s"));
            }
        }
    }

    #[test]
    fn a_five_second_freeze_shows_the_open_sea_at_once_and_the_near_water_rises_again() {
        for tier in ShoreTier::ALL {
            for told_s in [5.0, 0.25] {
                let (mut window, mut sea_s) = (seated(tier), 0.0);
                page_seconds(&mut window, &mut sea_s, 60.0, 5.0, |_, _, _| {});
                sea_s += 5.0;
                assert_eq!(page_frame(&mut window, told_s, sea_s), 0);
                assert_eq!((window.strength(), window.pace.behind_s(), window.seated.unwrap().covers()), (0.0, 0.0, false), "{tier:?} drew water of five seconds ago");
                let mut before = 0.0;
                page_seconds(&mut window, &mut sea_s, 60.0, 4.5, |window, _, _| {
                    assert!(window.strength() - before < 0.05 && window.pace.behind_s() < 0.1);
                    before = window.strength();
                });
                assert_eq!(before, 1.0, "{tier:?} did not come back");
            }
        }
    }

    #[test]
    fn a_window_that_waits_for_a_faster_page_still_follows_the_camera() {
        let mut window = shown_coast();
        assert_eq!(window.step(LATE_MOST_S * 3.0, false), 0);
        let first = window.seated.unwrap().seat.origin;
        for n in 0..30 {
            glance(&mut window, f64::from(n) * 0.2, 1.0, 0.0);
        }
        let waiting = window.seated.unwrap();
        assert_ne!(waiting.seat.origin, first);
        assert_eq!(waiting.previous_origin, nowhere(waiting.seat.origin, waiting.seat.size), "water of another place was kept");
    }

    #[test]
    fn a_frozen_window_holds_no_delay_and_a_frozen_sea_does_not_rise() {
        let mut window = seated(ShoreTier::High);
        window.step(0.4, false);
        assert!(window.pace.behind_s() > 0.3);
        assert_eq!(window.step(0.2, true), ShoreTier::High.most_steps());
        assert_eq!(window.pace.behind_s(), 0.0);
        assert_eq!([window.passed(7.0), window.passed(7.0), window.passed(7.5)], [0.0, 0.0, 0.5]);
    }
}
