struct PlanetAir {
  wind: WindPhases,
  weather: WeatherPhases,
  puffs: array<FieldPhase, 3>,
  front: WeatherSky,
  anchor: vec3<f32>,
  front_wind: f32,
  centre: vec3<f32>,
  salt: i32,
  sun: vec3<f32>,
  wetness: f32,
  moon: vec3<f32>,
  night: f32,
  star_turn: mat3x3<f32>,
  tick: u32,
  fraction: f32,
  radius_m: f32,
  amount: f32,
  overcast: f32,
  veil: f32,
  rain_here: f32,
  haze_here: f32,
  seat: vec3<f32>,
  under: f32,
}

const AIR_CLOUD_LOW_M: f32 = 820.0;
const AIR_CLOUD_HIGH_M: f32 = 1340.0;
const AIR_PUFF_BROAD_M: f32 = 900.0;
const AIR_PUFF_MIDDLE_M: f32 = 330.0;
const AIR_PUFF_FINE_M: f32 = 120.0;
const AIR_PUFF_SALT: i32 = 32;
const AIR_COVER_CLEAR: f32 = 0.74;
const AIR_COVER_FULL: f32 = 0.2;
const AIR_COVER_EDGE: f32 = 0.22;
const AIR_CLOUD_SHADE: f32 = 0.62;
const AIR_SUN_SLANT_MIN: f32 = 0.18;
const AIR_FOOT_PER_METRE: f32 = 1.2;
const AIR_LEAN_STEPS: f32 = 4095.0;
const AIR_LEAN_MASK: u32 = 8191u;
const AIR_SHADE_STEPS: f32 = 63.0;
const AIR_WET_DARKENING: f32 = 0.42;
const AIR_VEIL_CLEAR_M: f32 = 9000.0;
const AIR_VEIL_FOG_M: f32 = 170.0;
const AIR_TICKS_PER_SECOND: f32 = 16.0;
const AIR_RIPPLE_CELL_M: f32 = 0.34;
const AIR_RIPPLE_PERIOD_S: f32 = 0.9;
const AIR_RIPPLE_WAVES: f32 = 62.0;
const AIR_RIPPLE_TILT: f32 = 0.22;
const AIR_RIPPLE_NEAR_M: f32 = 9.0;
const AIR_RIPPLE_FAR_M: f32 = 32.0;
const AIR_VEIL_UNDER_M: f32 = 350.0;
const AIR_VEIL_OVER_M: f32 = 900.0;
const AIR_SHADE_UNDER_M: f32 = 1340.0;
const AIR_SHADE_OVER_M: f32 = 4000.0;
const AIR_OVERCAST_SUN: f32 = 0.3;
const AIR_OVERCAST_AMBIENT: f32 = 0.82;
const AIR_HAZE_SUN: f32 = 0.62;
const AIR_HAZE_CALM: f32 = 0.12;
const AIR_SKY_SATURATION: f32 = 1.3;
const AIR_WATER_DEEP: vec3<f32> = vec3<f32>(0.04, 0.34, 0.52);
const AIR_WATER_ABSORPTION: vec3<f32> = vec3<f32>(0.09, 0.028, 0.012);
const AIR_WATER_SCATTER: f32 = 0.06;
const AIR_WATER_DOWNWARD: f32 = 1.3;
const AIR_WATER_LINE_M: f32 = 0.3;
const AIR_RELIEF_FROM_M: f32 = 0.15;
const AIR_RELIEF_GONE_M: f32 = 0.9;
const AIR_LUMA: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);

var<private> AIR_FACES: array<vec3<f32>, 18> = array<vec3<f32>, 18>(
  vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, -1.0), vec3<f32>(0.0, 1.0, 0.0),
  vec3<f32>(-1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(0.0, 1.0, 0.0),
  vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, -1.0),
  vec3<f32>(0.0, -1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, 1.0),
  vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0),
  vec3<f32>(0.0, 0.0, -1.0), vec3<f32>(-1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0),
);

fn air_offset(place: vec3<f32>) -> vec3<f32> {
  let above = air.anchor - air.centre;
  let away = place - air.anchor;
  let height = length(above);
  let reach = length(above + away);
  let grown = (2.0 * dot(above, away) + dot(away, away)) / (height + reach);
  return (away - above * (grown / height)) * (air.radius_m / reach);
}

fn air_direction(place: vec3<f32>) -> vec3<f32> {
  return normalize((air.anchor - air.centre) + (place - air.anchor));
}

fn air_wind(place: vec3<f32>) -> vec3<f32> {
  let offset = air_offset(place);
  let here = weather_sky(air.weather, offset, air.salt, air.front);
  return wind_field(air.wind, air_direction(place), offset, air.salt, air.front_wind, here.gust);
}

fn air_face(direction: vec3<f32>) -> u32 {
  let size = abs(direction);
  if (size.x >= size.y && size.x >= size.z) {
    return select(1u, 0u, direction.x > 0.0);
  }
  if (size.y >= size.z) {
    return select(3u, 2u, direction.y > 0.0);
  }
  return select(5u, 4u, direction.z > 0.0);
}

fn air_from_face(blown: vec2<f32>, direction: vec3<f32>, axis_u: vec3<f32>, axis_v: vec3<f32>, axis_n: vec3<f32>) -> vec3<f32> {
  let slope = vec2<f32>(dot(direction, axis_u), dot(direction, axis_v)) / dot(direction, axis_n);
  let slant = axis_u * ((1.0 + slope.x * slope.x) * blown.x) + axis_v * ((1.0 + slope.y * slope.y) * blown.y);
  let level = slant - direction * dot(slant, direction);
  return level / max(length(level), 1e-9) * length(blown);
}

fn air_sway(place: vec3<f32>, cycles: vec2<u32>, phase: f32, stiffness: f32) -> vec3<f32> {
  let direction = air_direction(place);
  let face = air_face(direction) * 3u;
  let axis_n = AIR_FACES[face];
  let axis_u = AIR_FACES[face + 1u];
  let axis_v = AIR_FACES[face + 2u];
  let blown = wind_on_face(air_wind(place), direction, axis_u, axis_v, axis_n);
  let bent = sway_bend(blown, cycles, air.tick, air.fraction, phase, stiffness);
  return air_from_face(bent, direction, axis_u, axis_v, axis_n);
}

fn air_pack(lean: vec2<f32>, shade: f32) -> u32 {
  let steps = vec2<u32>(round((clamp(lean, vec2<f32>(-1.0), vec2<f32>(1.0)) + 1.0) * AIR_LEAN_STEPS));
  return steps.x | (steps.y << 13u) | (u32(round(clamp(shade, 0.0, 1.0) * AIR_SHADE_STEPS)) << 26u);
}

fn air_unpack_lean(packed: u32) -> vec2<f32> {
  return vec2<f32>(f32(packed & AIR_LEAN_MASK), f32((packed >> 13u) & AIR_LEAN_MASK)) / AIR_LEAN_STEPS - 1.0;
}

fn air_unpack_shade(packed: u32) -> f32 {
  return f32(packed >> 26u) / AIR_SHADE_STEPS;
}

fn air_leaned(lean: vec2<f32>, height_m: f32) -> vec3<f32> {
  let height = max(height_m, 0.0);
  let carried = height * (1.0 - exp(-AIR_FOOT_PER_METRE * height));
  return vec3<f32>(lean.x, -0.5 * dot(lean, lean), lean.y) * carried;
}

fn air_puff_blurred(offset: vec3<f32>, fine: f32, middle: f32, needed: f32) -> f32 {
  let carried = air.weather.turn * offset;
  var puff = 0.22 + 0.56 * field_noise(air.puffs[0], carried / AIR_PUFF_BROAD_M, air.salt + AIR_PUFF_SALT);
  if (puff + 0.145 * middle + 0.075 * fine <= needed) {
    return 0.0;
  }
  puff += 0.29 * middle * (field_noise(air.puffs[1], carried / AIR_PUFF_MIDDLE_M, air.salt + AIR_PUFF_SALT + 1) - 0.5);
  if (fine > 0.0) {
    puff += 0.15 * fine * (field_noise(air.puffs[2], carried / AIR_PUFF_FINE_M, air.salt + AIR_PUFF_SALT + 2) - 0.5);
  }
  return puff;
}

fn air_puff_broad(offset: vec3<f32>) -> f32 {
  return 0.17 + 0.66 * field_noise(air.puffs[0], air.weather.turn * offset / AIR_PUFF_BROAD_M, air.salt + AIR_PUFF_SALT);
}

fn air_puff_soft(offset: vec3<f32>) -> f32 {
  let carried = air.weather.turn * offset;
  return 0.66 * field_noise(air.puffs[0], carried / AIR_PUFF_BROAD_M, air.salt + AIR_PUFF_SALT)
    + 0.34 * field_noise(air.puffs[1], carried / AIR_PUFF_MIDDLE_M, air.salt + AIR_PUFF_SALT + 1);
}

fn air_density(puff: f32, cloud: f32, level: f32) -> f32 {
  let rim = 2.0 * level - 0.7;
  let from_here = mix(AIR_COVER_CLEAR, AIR_COVER_FULL, cloud) + 0.16 * rim * rim;
  return air.amount * smoothstep(from_here, from_here + AIR_COVER_EDGE, puff);
}

fn air_density_spread(puff: f32, cloud: f32, level: f32, spread: f32) -> f32 {
  let rim = 2.0 * level - 0.7;
  let from_here = mix(AIR_COVER_CLEAR, AIR_COVER_FULL, cloud) + 0.16 * rim * rim;
  return air.amount * smoothstep(from_here - spread, from_here + AIR_COVER_EDGE + spread, puff);
}

fn air_relief_share(pixel_m: f32) -> f32 {
  return 1.0 - air.amount * smoothstep(AIR_RELIEF_FROM_M, AIR_RELIEF_GONE_M, pixel_m);
}

fn air_height() -> f32 {
  return length(air.anchor - air.centre) - air.radius_m;
}

fn air_damp() -> f32 {
  return air.wetness;
}

fn air_sun_share() -> f32 {
  let murk = clamp((air.front.haze - AIR_HAZE_CALM) / (1.0 - AIR_HAZE_CALM), 0.0, 1.0);
  return mix(1.0, (1.0 - air.overcast * (1.0 - AIR_OVERCAST_SUN)) * (1.0 - murk * (1.0 - AIR_HAZE_SUN)), air.amount);
}

fn air_ambient_share() -> f32 {
  return 1.0 - air.overcast * (1.0 - AIR_OVERCAST_AMBIENT);
}

fn air_shade(place: vec3<f32>) -> f32 {
  let up = air_direction(place);
  let slant = dot(up, air.sun);
  if (air.amount <= 0.0 || slant <= 0.0) {
    return 1.0;
  }
  let risen = (AIR_CLOUD_LOW_M + AIR_CLOUD_HIGH_M) * 0.5 / max(slant, AIR_SUN_SLANT_MIN);
  let offset = air_offset(place) + (air.sun - up * slant) * risen;
  let cloud = weather_sky(air.weather, offset, air.salt, air.front).cloud;
  let cover = air_density(air_puff_soft(offset), cloud, 0.35);
  let under = 1.0 - smoothstep(AIR_SHADE_UNDER_M, AIR_SHADE_OVER_M, air_height());
  return 1.0 - AIR_CLOUD_SHADE * cover * under * (1.0 - air.overcast) * smoothstep(0.0, 0.12, slant);
}

fn air_veil_share(distance_m: f32) -> f32 {
  let clear_m = AIR_VEIL_CLEAR_M * pow(AIR_VEIL_FOG_M / AIR_VEIL_CLEAR_M, clamp(air.haze_here, 0.0, 1.0));
  let under = 1.0 - smoothstep(AIR_VEIL_UNDER_M, AIR_VEIL_OVER_M, air_height());
  return air.amount * air.veil * under * (1.0 - exp(-max(distance_m, 0.0) / clear_m));
}

fn air_veil_colour(ray: vec3<f32>) -> vec3<f32> {
  let up = normalize(air.anchor - air.centre);
  let elevation = dot(air.sun, up);
  let day = smoothstep(-0.12, 0.25, elevation);
  let grey = mix(vec3<f32>(0.5, 0.58, 0.68), vec3<f32>(0.44, 0.46, 0.49), air.overcast);
  let glow = pow(max(dot(ray, air.sun), 0.0), 8.0) * (1.0 - air.overcast);
  let warm = mix(vec3<f32>(1.0, 0.52, 0.24), vec3<f32>(1.0, 0.95, 0.86), smoothstep(0.0, 0.4, elevation));
  return grey * mix(0.018, 1.0, day) + warm * (0.35 * glow * day);
}

fn air_drawn(c: vec3<f32>) -> vec3<f32> {
  let curved = clamp(c * (c * 2.51 + 0.03) / (c * (c * 2.43 + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
  return clamp(mix(vec3<f32>(dot(curved, AIR_LUMA)), curved, AIR_SKY_SATURATION), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn air_veil_drawn(ray: vec3<f32>) -> vec3<f32> {
  return air_drawn(air_veil_colour(ray) * (1.0 - 0.3 * air.rain_here));
}

fn air_under_water() -> f32 {
  return smoothstep(0.0, AIR_WATER_LINE_M, air.under);
}

fn air_water_colour(ray: vec3<f32>) -> vec3<f32> {
  let up = normalize(air.anchor - air.centre);
  let day = smoothstep(-0.12, 0.25, dot(air.sun, up)) * air_ambient_share();
  let lifted = smoothstep(-0.9, 0.9, dot(ray, up));
  return AIR_WATER_DEEP * exp(-AIR_WATER_ABSORPTION * max(air.under, 0.0)) * (mix(0.03, 1.0, day) * mix(0.45, 1.0, lifted));
}

fn air_watered(colour: vec3<f32>, ray: vec3<f32>, distance_m: f32) -> vec3<f32> {
  let through = exp(-(AIR_WATER_ABSORPTION + AIR_WATER_SCATTER) * max(distance_m, 0.0));
  let lit = colour * exp(-AIR_WATER_ABSORPTION * (AIR_WATER_DOWNWARD * max(air.under, 0.0)));
  return mix(air_drawn(air_water_colour(ray)), lit, through);
}

fn air_veiled(colour: vec3<f32>, ray: vec3<f32>, distance_m: f32) -> vec3<f32> {
  if (air.under > 0.0) {
    return mix(colour, air_watered(colour, ray, distance_m), air_under_water());
  }
  let share = air_veil_share(distance_m);
  if (share <= 0.0) {
    return colour;
  }
  return mix(colour, air_veil_drawn(ray), share);
}

fn air_ripple(plane_m: vec2<f32>) -> vec2<f32> {
  if (air.rain_here <= 0.0) {
    return vec2<f32>(0.0);
  }
  let clock = (f32(air.tick) + air.fraction) / (AIR_TICKS_PER_SECOND * AIR_RIPPLE_PERIOD_S);
  var slope = vec2<f32>(0.0);
  for (var layer = 0; layer < 2; layer++) {
    let scaled = plane_m / AIR_RIPPLE_CELL_M + vec2<f32>(0.47, 0.31) * f32(layer);
    let cell = vec2<i32>(floor(scaled));
    let born = field_hash(vec3<i32>(cell, 0), air.salt + 41 + layer);
    let beat = floor(clock + born);
    let age = clock + born - beat;
    let seat = vec3<i32>(cell, i32(beat));
    let wet = step(field_hash(seat, air.salt + 43 + layer), air.rain_here);
    let centre = 0.3 + 0.4 * vec2<f32>(field_hash(seat, air.salt + 45 + layer), field_hash(seat, air.salt + 47 + layer));
    let away = (scaled - floor(scaled) - centre) * AIR_RIPPLE_CELL_M;
    let reach = length(away);
    let front = age * 0.1;
    let ring = sin((reach - front) * AIR_RIPPLE_WAVES) * exp(-900.0 * (reach - front) * (reach - front));
    slope += away / max(reach, 1e-4) * (ring * wet * (1.0 - age) * (1.0 - age));
  }
  return slope;
}

fn air_ripple_tilt(place: vec3<f32>, up: vec3<f32>, distance_m: f32) -> vec3<f32> {
  let near = 1.0 - smoothstep(AIR_RIPPLE_NEAR_M, AIR_RIPPLE_FAR_M, distance_m);
  if (air.rain_here <= 0.0 || near <= 0.0) {
    return vec3<f32>(0.0);
  }
  let aside = normalize(cross(select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), abs(up.y) < 0.99), up));
  let ahead = cross(up, aside);
  let seat = air.seat + (place - air.anchor);
  let slope = air_ripple(vec2<f32>(dot(seat, aside), dot(seat, ahead))) * (near * AIR_RIPPLE_TILT);
  return aside * slope.x + ahead * slope.y;
}
