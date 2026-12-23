use super::air::{PlanetAir, feel_air};
use super::light::Sun;
use super::sky::{SkyPlanet, SkySun};
use crate::globe::align_lights_with_focus;
use bevy::light::{AmbientLight, GlobalAmbientLight};
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;
use std::f32::consts::PI;

const NIGHT_FLOOR: f32 = 0.18;
const TERMINATOR: f32 = 0.45;
const BOUNCE_COLOUR: Color = Color::linear_rgb(0.8, 0.72, 0.55);
const BOUNCE_SHARE: f32 = 0.45;
const VEIL_CLEAR_M: f32 = 9000.0;
const VEIL_FOG_M: f32 = 170.0;
const VEIL_UNDER_M: f32 = 350.0;
const VEIL_OVER_M: f32 = 900.0;
const SKY_SATURATION: f32 = 1.3;
const LUMA: Vec3 = Vec3::new(0.2126, 0.7152, 0.0722);
const CLEAR_GREY: Vec3 = Vec3::new(0.5, 0.58, 0.68);
const OVERCAST_GREY: Vec3 = Vec3::new(0.44, 0.46, 0.49);
const WATER_DEEP: Vec3 = Vec3::new(0.04, 0.34, 0.52);
const WATER_ABSORPTION: Vec3 = Vec3::new(0.09, 0.028, 0.012);
const WATER_SCATTER: f32 = 0.06;
const WATER_LINE_M: f32 = 0.3;
const WATER_LEVEL_GAZE: f32 = 0.725;
const OVERCAST_AMBIENT: f32 = 0.82;

mod word {
    pub const ANCHOR: usize = 92;
    pub const CENTRE: usize = 96;
    pub const SUN: usize = 100;
    pub const RADIUS: usize = 122;
    pub const AMOUNT: usize = 123;
    pub const OVERCAST: usize = 124;
    pub const VEIL: usize = 125;
    pub const RAIN: usize = 126;
    pub const HAZE: usize = 127;
    pub const UNDER: usize = 131;
}

pub const WHOLE_SKY_LIGHT: f32 = 1.0 / 0.4524;

#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct SkyLightGain(pub f32);

impl Default for SkyLightGain {
    fn default() -> Self {
        Self(1.0)
    }
}

#[derive(Component)]
pub struct GroundBounce;

fn smooth(from: f32, to: f32, value: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn blend(from: f32, to: f32, share: f32) -> f32 {
    from + (to - from) * share
}

pub fn day_shade(sun_height: f32) -> f32 {
    blend(NIGHT_FLOOR, 1.0, smooth(-TERMINATOR, TERMINATOR, sun_height))
}

fn drawn(c: Vec3) -> Vec3 {
    let curved = (c * (c * 2.51 + 0.03) / (c * (c * 2.43 + 0.59) + 0.14)).clamp(Vec3::ZERO, Vec3::ONE);
    Vec3::splat(curved.dot(LUMA)).lerp(curved, SKY_SATURATION).clamp(Vec3::ZERO, Vec3::ONE)
}

pub fn loose_veil(air: &PlanetAir) -> DistanceFog {
    let above = air.point(word::ANCHOR) - air.point(word::CENTRE);
    let sun_height = air.point(word::SUN).dot(above.normalize_or(Vec3::Y));
    let day = smooth(-0.12, 0.25, sun_height);
    let overcast = air.real(word::OVERCAST);
    let clear_m = VEIL_CLEAR_M * (VEIL_FOG_M / VEIL_CLEAR_M).powf(air.real(word::HAZE).clamp(0.0, 1.0));
    let low = 1.0 - smooth(VEIL_UNDER_M, VEIL_OVER_M, above.length() - air.real(word::RADIUS));
    let hazed = Vec3::splat(air.real(word::AMOUNT) * air.real(word::VEIL) * low / clear_m);
    let sky = drawn(CLEAR_GREY.lerp(OVERCAST_GREY, overcast) * (blend(0.018, 1.0, day) * (1.0 - 0.3 * air.real(word::RAIN))));
    let under = air.real(word::UNDER).max(0.0);
    let wet = smooth(0.0, WATER_LINE_M, under);
    let lit = blend(0.03, 1.0, day * (1.0 - overcast * (1.0 - OVERCAST_AMBIENT)));
    let sea = drawn(WATER_DEEP * (WATER_ABSORPTION * -under).exp() * (lit * WATER_LEVEL_GAZE));
    let colour = sky.lerp(sea, wet);
    let fading = hazed.lerp(WATER_ABSORPTION + WATER_SCATTER, wet);
    DistanceFog { color: Color::linear_rgb(colour.x, colour.y, colour.z), falloff: FogFalloff::Atmospheric { extinction: fading, inscattering: fading }, ..default() }
}

fn spawn_bounce(mut commands: Commands) {
    commands.spawn((GroundBounce, DirectionalLight { color: BOUNCE_COLOUR, illuminance: 0.0, shadow_maps_enabled: false, ..default() }, Transform::IDENTITY.looking_to(Vec3::Y, Vec3::Z)));
}

fn light_loose(
    mut commands: Commands,
    ambient: Res<GlobalAmbientLight>,
    gain: Res<SkyLightGain>,
    toward_sun: Res<SkySun>,
    planet: Res<SkyPlanet>,
    sun: Query<&DirectionalLight, (With<Sun>, Without<GroundBounce>)>,
    mut bounce: Query<(&mut DirectionalLight, &mut Transform), (With<GroundBounce>, Without<Sun>)>,
    mut cameras: Query<(Entity, &GlobalTransform, Option<&mut AmbientLight>), With<Camera3d>>,
) {
    for (camera, seat, held) in &mut cameras {
        let up = (seat.translation() - planet.centre).normalize_or(Vec3::Y);
        let sun_height = toward_sun.0.dot(up);
        let brightness = ambient.brightness * PI * gain.0 * day_shade(sun_height);
        match held {
            Some(mut held) => {
                held.color = ambient.color;
                held.brightness = brightness;
            }
            None => {
                commands.entity(camera).insert(AmbientLight { color: ambient.color, brightness, ..default() });
            }
        }
        let falling = sun.iter().next().map_or(0.0, |sun| sun.illuminance) * sun_height.max(0.0);
        for (mut light, mut transform) in &mut bounce {
            light.illuminance = falling * BOUNCE_SHARE;
            *transform = Transform::IDENTITY.looking_to(up, up.any_orthonormal_vector());
        }
    }
}

fn veil_loose(mut commands: Commands, air: Option<Res<PlanetAir>>, mut cameras: Query<(Entity, Option<&mut DistanceFog>), With<Camera3d>>) {
    let Some(air) = air else { return };
    for (camera, held) in &mut cameras {
        let veil = loose_veil(&air);
        match held {
            Some(mut held) => *held = veil,
            None => {
                commands.entity(camera).insert(veil);
            }
        }
    }
}

pub struct LooseLightPlugin;

impl Plugin for LooseLightPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SkyPlanet>()
            .init_resource::<SkySun>()
            .init_resource::<SkyLightGain>()
            .add_systems(Startup, spawn_bounce)
            .add_systems(PostUpdate, (light_loose.after(align_lights_with_focus).before(TransformSystems::Propagate), veil_loose.after(feel_air)));
    }
}

#[cfg(test)]
mod tests {
    use super::super::air::tests::on_the_gpu;
    use super::super::air::{AirLook, AirPlace, planet_air, source};
    use super::super::light::{LightPlugin, Quality, TimeOfDayClock};
    use super::*;
    use crate::globe::GlobeFocus;
    use crate::offscreen::render_lock;
    use crate::planet_water::world_clock::WorldClockNow;
    use crate::{map_place, map_sky};
    use jayzee_world::clock::WorldClock;
    use jayzee_world::weather::Front;

    const RADIUS_M: f32 = 63_600.0;

    fn lit_at(fraction: f64) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).add_plugins((LightPlugin { quality: Quality::Ultra }, LooseLightPlugin));
        app.world_mut().spawn(Camera3d::default());
        *app.world_mut().resource_mut::<TimeOfDayClock>() = TimeOfDayClock { fraction, paused: true, ..default() };
        app.update();
        app.update();
        app
    }

    #[test]
    fn the_shaded_side_of_a_crate_gets_the_sky_light_of_the_plants_beside_it() {
        let mut app = lit_at(0.5);
        let plants = {
            let global = app.world().resource::<GlobalAmbientLight>();
            global.color.to_linear().to_vec3() * global.brightness * PI
        };
        let ambient = app.world_mut().query_filtered::<&AmbientLight, With<Camera3d>>().single(app.world()).expect("loose things fall back to the dim scene light");
        let loose = ambient.color.to_linear().to_vec3() * ambient.brightness;
        assert!((loose - plants).length() < 0.02 * plants.length(), "loose {loose} plants {plants}");
        let (bounce, transform) = app.world_mut().query_filtered::<(&DirectionalLight, &Transform), With<GroundBounce>>().single(app.world()).unwrap();
        assert!(bounce.illuminance > 0.3 && !bounce.shadow_maps_enabled && transform.forward().dot(Vec3::Y) > 0.999, "{} {:?}", bounce.illuminance, transform.forward());
    }

    #[test]
    fn at_midnight_the_ground_throws_nothing_back_and_the_sky_light_falls_to_the_night_floor() {
        let mut app = lit_at(0.0);
        let bounce = app.world_mut().query_filtered::<&DirectionalLight, With<GroundBounce>>().single(app.world()).unwrap().illuminance;
        let brightness = app.world_mut().query_filtered::<&AmbientLight, With<Camera3d>>().single(app.world()).unwrap().brightness;
        let global = app.world().resource::<GlobalAmbientLight>().brightness * PI;
        assert_eq!(bounce, 0.0);
        assert!((brightness / global - NIGHT_FLOOR).abs() < 1e-3, "{brightness} of {global}");
    }

    fn map_lit_at(ticks: f64) -> App {
        let globe = map_place::globe();
        let origin = map_place::origin(&globe);
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins((LightPlugin { quality: Quality::Medium }, LooseLightPlugin))
            .insert_resource(SkyPlanet { centre: (globe.center.as_dvec3() - origin).as_vec3(), radius: globe.radius })
            .insert_resource(GlobeFocus(origin.as_vec3()))
            .insert_resource(globe)
            .insert_resource(SkyLightGain(WHOLE_SKY_LIGHT))
            .insert_resource(TimeOfDayClock { fraction: map_sky::light_fraction(ticks), paused: true, ..default() })
            .add_systems(PostUpdate, align_lights_with_focus.before(TransformSystems::Propagate));
        app.world_mut().spawn(Camera3d::default());
        app.update();
        app.update();
        app
    }

    #[test]
    fn shaded_ground_of_the_map_keeps_half_the_light_of_sunny_ground_through_a_whole_match() {
        for minute in 0..40 {
            let ticks = f64::from(minute * 60) * f64::from(jayzee_world::clock::TICKS_PER_SECOND);
            let mut app = map_lit_at(ticks);
            let up = -app.world().resource::<SkyPlanet>().centre.normalize();
            let sky = app.world_mut().query_filtered::<&AmbientLight, With<Camera3d>>().single(app.world()).map(|light| light.color.to_linear().to_vec3() * light.brightness / WHOLE_SKY_LIGHT).unwrap();
            let (mut shaded, mut sunny) = (sky.dot(LUMA), sky.dot(LUMA));
            for (light, at) in app.world_mut().query::<(&DirectionalLight, &Transform)>().iter(app.world()) {
                let falling = light.color.to_linear().to_vec3().dot(LUMA) * light.illuminance * (-at.forward().dot(up)).max(0.0) / PI;
                sunny += falling;
                shaded += if light.shadow_maps_enabled { 0.0 } else { falling };
            }
            assert!(shaded > 0.45 * sunny && shaded < 0.85 * sunny, "minute {minute}: {shaded} in the shade, {sunny} in the sun");
        }
    }

    #[test]
    fn the_whole_sky_light_undoes_what_bevy_keeps_of_a_rough_surface() {
        let text = include_str!("../../../../vendor/bevy_pbr/src/render/pbr_lighting.wesl");
        for line in ["let c0 = vec4<f32>(-1.0, -0.0275, -0.572, 0.022);", "let c1 = vec4<f32>(1.0, 0.0425, 1.04, -0.04);", "return max(vec2<f32>(-1.04, 1.04) * a004 + r.zw, vec2<f32>(f_ab_epsilon));"] {
            assert!(text.contains(line), "bevy's surface approximation changed: {line}");
        }
        let kept = -1.04 * (0.0425 - 0.0275) + (1.04 - 0.572);
        assert!((kept * WHOLE_SKY_LIGHT - 1.0).abs() < 1e-3, "{kept}");
    }

    fn fogged(veil: &DistanceFog, distance_m: f32) -> Vec3 {
        let FogFalloff::Atmospheric { inscattering, .. } = veil.falloff else { panic!("the veil fades each colour alike") };
        veil.color.to_linear().to_vec3() * (Vec3::ONE - (inscattering * -distance_m).exp())
    }

    #[test]
    fn a_crate_fades_into_the_haze_and_the_sea_like_the_ground_beside_it() {
        let _guard = render_lock();
        let text = format!(
            "{}@group(0) @binding(1) var<storage, read_write> cases: array<vec4<f32>>;\n@compute @workgroup_size(1) fn veil(@builtin(global_invocation_id) id: vec3<u32>) {{ let one = cases[id.x]; cases[id.x] = vec4<f32>(air_veiled(vec3<f32>(0.0), one.xyz, one.w), air.under); }}\n",
            source(0, 0)
        );
        let sun = Vec3::new(0.0, 0.8, 0.6);
        for (under_m, kind, distances) in [(0.0f32, 3u8, [40.0f32, 400.0]), (0.0, 0, [400.0, 3000.0]), (0.6, 1, [5.0, 40.0]), (6.0, 1, [5.0, 40.0])] {
            let now = WorldClockNow { clock: WorldClock { seed: 1337, tick: 230_400 }, fraction: 0.0, front: Front::steady(kind) };
            let place = AirPlace { anchor: Vec3::ZERO, centre: Vec3::NEG_Y * (RADIUS_M - under_m), radius_m: RADIUS_M, sun, day_fraction: 0.5, under_m };
            let air = planet_air(&now, &place, false, AirLook::default());
            let shown = on_the_gpu(&text, "veil", &air, &distances.map(|distance| [1.0, 0.0, 0.0, distance]));
            for (distance, ground) in distances.iter().zip(&shown) {
                assert_eq!(ground[3], under_m);
                let (ground, loose) = (Vec3::new(ground[0], ground[1], ground[2]), fogged(&loose_veil(&air), *distance));
                assert!((ground - loose).abs().max_element() < 0.03, "{under_m} m under, {distance} m away: ground {ground} loose {loose}");
            }
        }
    }
}
