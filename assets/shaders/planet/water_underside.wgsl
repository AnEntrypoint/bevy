const UNDERSIDE_INDEX: f32 = 1.333;
const UNDERSIDE_SKY_REACH_M: f32 = 60.0;
const UNDERSIDE_FLOOR_REACH_M: f32 = 40.0;
#ifdef VEG_LIVING
const UNDERSIDE_SUN: vec3<f32> = vec3<f32>(1.0, 0.92, 0.70);
#else
const UNDERSIDE_LIT: f32 = 0.3;
#endif

fn underside_glimpse(rel: vec3<f32>) -> vec4<f32> {
  let clip = view.clip_from_world * vec4<f32>(rel + water.camera_in_render, 1.0);
  if (clip.w <= 0.01) {
    return vec4<f32>(0.0);
  }
  let uv = clip.xy / clip.w * vec2<f32>(0.5, -0.5) + 0.5;
  let inner = min(min(uv.x, uv.y), min(1.0 - uv.x, 1.0 - uv.y));
  let scene = textureSampleLevel(view_transmission_texture, view_transmission_sampler, clamp(uv, vec2<f32>(0.001), vec2<f32>(0.999)), 0.0).rgb;
  return vec4<f32>(scene_linear_to_display_referred(scene, water.exposure, water.aces > 0.5), smoothstep(0.0, 0.08, inner));
}

fn underside_sky(ray: vec3<f32>, up: vec3<f32>) -> vec3<f32> {
  let clear = mix(SKY_ZENITH, SKY_HORIZON, pow(1.0 - clamp(dot(ray, up), 0.0, 1.0), 3.0));
#ifdef VEG_LIVING
  let day = mix(0.018, 1.0, smoothstep(-0.12, 0.25, dot(water.air.sun, up)));
  let sun = UNDERSIDE_SUN * (pow(max(dot(ray, water.air.sun), 0.0), 180.0) * 1.6 * air_sun_share());
  return aces_display(mix((clear * air_ambient_share() + sun) * day, air_veil_colour(ray), water.air.overcast));
#else
  return aces_display(clear);
#endif
}

fn underside_deep(ray: vec3<f32>) -> vec3<f32> {
#ifdef VEG_LIVING
  return scene_linear_to_display_referred(air_drawn(air_water_colour(ray)), water.exposure, water.aces > 0.5);
#else
  return aces_display(DEEP_COLOR * UNDERSIDE_LIT);
#endif
}

fn water_underside(rel: vec3<f32>, up: vec3<f32>, normal: vec3<f32>, depth: f32, foam: f32) -> vec3<f32> {
  let along = length(rel);
  let ray = rel / max(along, 1e-4);
  let facing = clamp(dot(ray, normal), 0.001, 1.0);
  let mirrored = ray - normal * (2.0 * facing);
  let deep = underside_deep(mirrored);
  let path = min(max(depth, 0.1) / max(-dot(mirrored, up), 0.02), UNDERSIDE_FLOOR_REACH_M);
  let sea_floor = underside_glimpse(rel + mirrored * path);
  var color = mix(deep, sea_floor.rgb, exp(-ABSORPTION * path) * sea_floor.a);
  let spread = UNDERSIDE_INDEX * UNDERSIDE_INDEX * (1.0 - facing * facing);
  if (spread < 1.0) {
    let leaving = sqrt(1.0 - spread);
    let bent = ray * UNDERSIDE_INDEX + normal * (leaving - UNDERSIDE_INDEX * facing);
    let across = (UNDERSIDE_INDEX * facing - leaving) / (UNDERSIDE_INDEX * facing + leaving);
    let upright = (facing - UNDERSIDE_INDEX * leaving) / (facing + UNDERSIDE_INDEX * leaving);
    let mirror = 0.5 * (across * across + upright * upright);
    let above = underside_glimpse(rel + bent * UNDERSIDE_SKY_REACH_M);
#ifdef VEG_LIVING
    let clear_share = above.a * (1.0 - air_under_water());
#else
    let clear_share = above.a;
#endif
    color = mix(mix(underside_sky(bent, up), above.rgb, clear_share), color, mirror);
  }
  color = mix(color, deep * 1.5, foam * 0.6);
#ifdef VEG_LIVING
  return mix(color, mix(deep, color, exp(-ABSORPTION * along)), 1.0 - air_under_water());
#else
  return mix(deep, color, exp(-ABSORPTION * along));
#endif
}
