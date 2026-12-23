struct SkyFrame {
  view_to_planet: mat3x3<f32>,
  proj_diag: vec2<f32>,
  fade: f32,
  exposure: f32,
  cam_atm: vec3<f32>,
  aces: f32,
  sun_dir: vec3<f32>,
  cam_excess: f32,
  halo_lead: f32,
}

@group(0) @binding(0) var<uniform> sky: SkyFrame;

const SKY_TINT: vec3<f32> = vec3<f32>(0.82, 0.95, 1.22);
const SKY_EXPOSURE_HIGH_SUN: f32 = 14.0;
const SKY_EXPOSURE_LOW_SUN: f32 = 48.0;
const SKY_SATURATION: f32 = 1.3;
const SKY_HALO_COLOR: vec3<f32> = vec3<f32>(0.32, 0.55, 1.0);
const SKY_MARCH_STEPS: u32 = 8u;
const SKY_SUN_DISC_GAIN: f32 = 6.0;
const SKY_HALO_GAIN: f32 = 0.03;
const SKY_HALO_DIP_MIN: f32 = 0.0001;
const SKY_HALO_LEAD_DIPS: f32 = 2.0;
const SKY_HALO_LEAD_MAX: f32 = 0.09;

struct SkyVertexOut {
  @builtin(position) clip: vec4<f32>,
  @location(0) ndc: vec2<f32>,
}

@vertex
fn sky_vertex(@builtin(vertex_index) vid: u32) -> SkyVertexOut {
  var p: vec2<f32>;
  p.x = select(-1.0, 3.0, vid == 1u);
  p.y = select(-1.0, 3.0, vid == 2u);
  var out: SkyVertexOut;
  out.clip = vec4<f32>(p, 0.0, 1.0);
  out.ndc = p;
  return out;
}

#ifdef VEG_LIVING
const AIR_MARCH_STEPS: i32 = 7;
const AIR_JOINING: f32 = 20.0;
const AIR_NEARER_FIRST: f32 = 0.3;
const AIR_DOME: f32 = 0.34;
const AIR_BILLOW_MIDDLE: f32 = 0.3;
const AIR_BILLOW_FINE: f32 = 0.17;
const AIR_CLOUD_RIM: f32 = 0.125;
const AIR_LIT_RIM: f32 = 0.12;
const AIR_SUN_REACH_M: f32 = 170.0;
const AIR_BILLOW_REACH_M: f32 = 90.0;
const AIR_BILLOW_FROM_M: f32 = 1500.0;
const AIR_BILLOW_NEAREST_M: f32 = 300.0;
const AIR_BILLOW_LEAN: f32 = 0.6;
const AIR_BILLOW_TIGHT: f32 = 1.5;
const AIR_FINE_PIXEL_M: vec2<f32> = vec2<f32>(12.0, 45.0);
const AIR_MIDDLE_PIXEL_M: vec2<f32> = vec2<f32>(40.0, 160.0);
const AIR_PIXEL_SLOPE: f32 = 0.00193;
const AIR_CLOUD_FADE_NEAR_M: f32 = 5200.0;
const AIR_CLOUD_FADE_FAR_M: f32 = 10400.0;
const AIR_STAR_CELLS: f32 = 96.0;
const AIR_MOON_RADIUS: f32 = 0.0105;

struct CloudLight {
  light: vec3<f32>,
  through: f32,
}

fn air_shell(height: f32, mu: f32, shell: f32) -> f32 {
  let along = height * mu;
  return sqrt(max(along * along + (shell - height) * (shell + height), 0.0)) - along;
}

fn cloud_level(above: vec3<f32>, along: vec3<f32>) -> f32 {
  return clamp((length(above + along) - air.radius_m - AIR_CLOUD_LOW_M) / (AIR_CLOUD_HIGH_M - AIR_CLOUD_LOW_M), 0.0, 1.0);
}

fn cloud_offset(up: vec3<f32>, along: vec3<f32>, level: f32) -> vec3<f32> {
  return air_offset(air.anchor + along) + up * (level * (AIR_CLOUD_HIGH_M - AIR_CLOUD_LOW_M));
}

fn cloud_swell(offset: vec3<f32>, needed: f32, level: f32) -> f32 {
  return air_puff_broad(offset) - needed - AIR_DOME * level * level;
}

fn cloud_billow(layer: i32, offset: vec3<f32>, size_m: f32) -> f32 {
  return field_noise(air.puffs[layer], air.weather.turn * offset / size_m, air.salt + AIR_PUFF_SALT + layer) - 0.5;
}

fn air_clouds(ray: vec3<f32>, sun_colour: vec3<f32>, sky_colour: vec3<f32>) -> CloudLight {
  let above = air.anchor - air.centre;
  let height = length(above);
  let up = above / height;
  let mu = dot(ray, up);
  let near = air_shell(height, mu, air.radius_m + AIR_CLOUD_LOW_M);
  let far = min(air_shell(height, mu, air.radius_m + AIR_CLOUD_HIGH_M), near + 2600.0);
  let seen = air.amount * (1.0 - smoothstep(AIR_CLOUD_FADE_NEAR_M, AIR_CLOUD_FADE_FAR_M, near)) * (1.0 - smoothstep(350.0, 760.0, height - air.radius_m));
  if (seen <= 0.0) {
    return CloudLight(vec3<f32>(0.0), 1.0);
  }
  let middle = air_offset(air.anchor + ray * mix(near, far, 0.35));
  let needed = mix(AIR_COVER_CLEAR, AIR_COVER_FULL, weather_sky(air.weather, middle, air.salt, air.front).cloud);
  let stride = (far - near) / f32(AIR_MARCH_STEPS);
  var joined = 0.0;
  var reached = 0.0;
  for (var step_index = 0; step_index <= AIR_MARCH_STEPS; step_index++) {
    let distance_m = near + stride * f32(step_index);
    let level = cloud_level(above, ray * distance_m);
    let swell = cloud_swell(cloud_offset(up, ray * distance_m, level), needed, level);
    let share = exp(AIR_JOINING * swell - AIR_NEARER_FIRST * f32(step_index));
    joined += share;
    reached += share * distance_m;
  }
  let swell = log(joined) / AIR_JOINING;
  if (swell + 0.5 * (AIR_BILLOW_MIDDLE + AIR_BILLOW_FINE) <= 0.0) {
    return CloudLight(vec3<f32>(0.0), 1.0);
  }

  let face_m = reached / joined;
  let level = cloud_level(above, ray * face_m);
  let face = cloud_offset(up, ray * face_m, level);
  let aside_m = max(face_m * sqrt(max(1.0 - mu * mu, 0.0)), AIR_BILLOW_NEAREST_M);
  let drawn_in = AIR_BILLOW_TIGHT * pow(aside_m / AIR_BILLOW_FROM_M, AIR_BILLOW_LEAN - 1.0);
  let pixel_m = face_m * face_m / AIR_CLOUD_LOW_M * (AIR_PIXEL_SLOPE * AIR_BILLOW_LEAN * drawn_in);
  let billowed = face * drawn_in;
  let middle_share = AIR_BILLOW_MIDDLE * (1.0 - 0.7 * smoothstep(AIR_MIDDLE_PIXEL_M.x, AIR_MIDDLE_PIXEL_M.y, pixel_m));
  let fine_share = AIR_BILLOW_FINE * (1.0 - smoothstep(AIR_FINE_PIXEL_M.x, AIR_FINE_PIXEL_M.y, pixel_m));
  var depth = swell + middle_share * cloud_billow(1, billowed, AIR_PUFF_MIDDLE_M);
  if (fine_share > 0.0) {
    depth += fine_share * cloud_billow(2, billowed, AIR_PUFF_FINE_M);
  }
  let cover = seen * smoothstep(0.0, AIR_CLOUD_RIM, depth);
  if (cover <= 0.0) {
    return CloudLight(vec3<f32>(0.0), 1.0);
  }

  let sunward_level = clamp(level + dot(air.sun, up) * (AIR_SUN_REACH_M / (AIR_CLOUD_HIGH_M - AIR_CLOUD_LOW_M)), 0.0, 1.4);
  let sunward = cloud_swell(face + air.sun * AIR_SUN_REACH_M, needed, sunward_level)
    + middle_share * cloud_billow(1, billowed + air.sun * AIR_BILLOW_REACH_M, AIR_PUFF_MIDDLE_M);
  let turned = smoothstep(-AIR_LIT_RIM, AIR_LIT_RIM, depth - sunward - 0.02);
  let facing = max(dot(ray, air.sun), 0.0);
  let silver = exp(-16.0 * max(depth, 0.0)) * (0.25 + 1.3 * pow(facing, 6.0) + 1.5 * pow(facing, 48.0));
  let sunlit = mix(0.06, 1.0, turned) * mix(0.3, 1.0, min(1.6 * level, 1.0)) + silver;
  return CloudLight((sun_colour * (0.75 * sunlit) + sky_colour * mix(0.45, 1.0, level)) * cover, 1.0 - cover);
}

fn air_stars(ray: vec3<f32>, spread: f32) -> vec3<f32> {
  let turned = air.star_turn * ray;
  let cell = vec3<i32>(floor(turned * AIR_STAR_CELLS));
  let chance = field_hash(cell, 611);
  if (chance < 0.984) {
    return vec3<f32>(0.0);
  }
  let seat = vec3<f32>(field_hash(cell, 613), field_hash(cell, 617), field_hash(cell, 619)) * 0.5 + 0.25;
  let away = length(normalize(vec3<f32>(cell) + seat) - turned);
  let size = max(0.0011, spread * 0.8);
  let size_share = 0.0011 / size;
  let bright = pow((chance - 0.984) / 0.016, 5.0) * 2.4 + 0.16;
  let hue = mix(vec3<f32>(1.0, 0.8, 0.62), vec3<f32>(0.7, 0.82, 1.0), field_hash(cell, 631));
  return hue * (bright * size_share * (1.0 - smoothstep(0.2 * size, size, away)));
}

fn air_moon(ray: vec3<f32>, spread: f32) -> vec3<f32> {
  let facing = dot(ray, air.moon);
  if (facing < 0.9) {
    return vec3<f32>(0.0);
  }
  let across = ray - air.moon * facing;
  let reach = length(across);
  let disc = 1.0 - smoothstep(AIR_MOON_RADIUS - spread, AIR_MOON_RADIUS + spread, reach);
  let bulge = sqrt(max(1.0 - reach * reach / (AIR_MOON_RADIUS * AIR_MOON_RADIUS), 0.0));
  let normal = across / AIR_MOON_RADIUS - air.moon * bulge;
  let maria = field_noise(FieldPhase(vec3<f32>(0.0), vec3<i32>(64)), (air.star_turn * normal) * 2.6, 641);
  let face = smoothstep(-0.06, 0.3, dot(normal, air.sun)) * mix(0.62, 1.05, smoothstep(0.3, 0.62, maria));
  let glow = 0.05 * exp(-reach * 26.0) + 0.02 * exp(-reach * 7.0);
  return vec3<f32>(0.93, 0.95, 1.0) * (disc * face * 1.5 + glow * air.night) * mix(0.22, 1.0, air.night);
}

const AIR_PALE: vec3<f32> = vec3<f32>(1.12, 1.0, 0.82);
const AIR_PALE_SHARE: f32 = 0.8;
const AIR_PALE_SHORT_OF_BLUE: vec2<f32> = vec2<f32>(0.0, 0.35);
const AIR_PALE_SUN: vec2<f32> = vec2<f32>(0.1, 0.35);

fn air_paled(clear: vec3<f32>, elevation: f32) -> vec3<f32> {
  let short_of_blue = 1.0 - clear.b / max(max(clear.r, clear.g), 1e-5);
  let share = smoothstep(AIR_PALE_SHORT_OF_BLUE.x, AIR_PALE_SHORT_OF_BLUE.y, short_of_blue) * smoothstep(AIR_PALE_SUN.x, AIR_PALE_SUN.y, elevation);
  return mix(clear, AIR_PALE * (AIR_PALE_SHARE * dot(clear, AIR_LUMA)), share);
}

fn air_sky(clear: vec3<f32>, ray: vec3<f32>, spread: f32) -> vec3<f32> {
  let up = normalize(air.anchor - air.centre);
  let mu = dot(ray, up);
  let elevation = dot(air.sun, up);
  let camera_r = length(sky.cam_atm);
  let sun_through = atm_transmittance(clamp(camera_r, ATM_BOTTOM, ATM_TOP), elevation) * smoothstep(-0.06, 0.02, elevation);
  let day = smoothstep(-0.16, 0.22, elevation);
  let sun_colour = sun_through * vec3<f32>(2.5, 2.4, 2.25) * mix(3.2, 1.0, smoothstep(0.0, 0.45, elevation)) * (1.0 - 0.72 * air.overcast);
  let moon_colour = vec3<f32>(0.02, 0.025, 0.036) * air.night * max(dot(air.moon, up), 0.0);
  let sky_colour = mix(vec3<f32>(0.0045, 0.006, 0.0105), vec3<f32>(0.4, 0.49, 0.64), day) * (1.0 - 0.3 * air.overcast) + moon_colour;
  let sunward = max(dot(ray, air.sun), 0.0);
  let aureole = vec3<f32>(1.0, 0.74, 0.46) * (0.09 * pow(sunward, 23.0) + 0.3 * pow(sunward, 355.0) + 0.8 * pow(sunward, 4500.0));
  var c = air_paled(clear, elevation) + sun_through * aureole * (1.0 - air.overcast);
  c += air_stars(ray, spread) * air.night * smoothstep(-0.02, 0.12, mu);
  c += air_moon(ray, spread) * smoothstep(-0.05, 0.02, mu);
  let clouds = air_clouds(ray, sun_colour, sky_colour);
  c = c * clouds.through + clouds.light;
  let murk = clamp(air.haze_here * 1.25 * exp(-max(mu, 0.0) * mix(9.0, 1.3, air.haze_here)), 0.0, 0.97);
  c = mix(c, air_veil_colour(ray), murk * (1.0 - smoothstep(350.0, 900.0, length(air.anchor - air.centre) - air.radius_m)));
  c *= 1.0 - 0.3 * air.rain_here;
  return mix(c, air_water_colour(ray), air_under_water());
}
#endif

fn sky_radiance(ndc: vec2<f32>) -> vec3<f32> {
  let view_dir = normalize(vec3<f32>(ndc.x / sky.proj_diag.x, ndc.y / sky.proj_diag.y, -1.0));
  let ray = normalize(sky.view_to_planet * view_dir);
  let sun = sky.sun_dir;
  let cam_in = sky.cam_atm;
  let r_in = length(cam_in);
  let dt_in = atm_dist_to_top(r_in, dot(cam_in, ray) / r_in);
  var camera = cam_in;
  if (r_in > ATM_TOP && dt_in > 0.0) {
    camera = cam_in + ray * dt_in;
  }
  let r = length(camera);
  let dr = dot(camera, ray);
  let mu = dr / r;
  let moved = r_in > ATM_TOP && dt_in > 0.0;
  let excess = select(sky.cam_excess, r * r - ATM_BOTTOM2, moved);
  let mu_tangent = -sqrt(max(excess, 0.0)) / r;
  let w_sky = smoothstep(mu_tangent - ATM_HORIZON_BLEND_MU, mu_tangent + ATM_HORIZON_BLEND_MU, mu);
  let d_top = atm_dist_to_top(r, mu);
  let d_ground = -dr - sqrt(max(dr * dr - excess, 0.0));
  let d_end = mix(max(d_ground, 1e-3), d_top, w_sky);
  let marched = atm_march_steps(camera, ray, sun, d_end, SKY_MARCH_STEPS);
  let sky_visible = d_top > 0.0 && (r_in <= ATM_TOP || dt_in >= 0.0);
  var radiance_base = vec3<f32>(0.0);
  var trans = vec3<f32>(1.0);
  if (sky_visible) {
    radiance_base = marched.radiance;
    trans = mix(vec3<f32>(0.0), marched.trans, w_sky);
  }

  let rc = length(cam_in);
  let muc = dot(cam_in, ray) / rc;
  let b = rc * sqrt(max(1.0 - muc * muc, 0.0));
  let t0 = (b - ATM_BOTTOM) / (ATM_TOP - ATM_BOTTOM);
  let dip = max(sqrt(max(sky.cam_excess, 0.0)) / rc, SKY_HALO_DIP_MIN);
  let lead = min(SKY_HALO_LEAD_DIPS * dip, SKY_HALO_LEAD_MAX);
  let leading = 1.0 - smoothstep(0.0, lead, muc);
  let trailing = smoothstep(ATM_BOTTOM, ATM_TOP, rc) * smoothstep(0.0, dip, -muc);
  let halo_view = select(trailing, leading, sky.halo_lead > 0.5);
  let halo = halo_view * smoothstep(0.0, 0.06, t0) * (1.0 - smoothstep(0.25, 1.6, t0));
  let limb_dir = normalize(cam_in + ray * (-rc * muc));
  let lit = smoothstep(-0.5, 0.6, dot(limb_dir, sun)) * 0.75 + 0.25;
  var sun_disc = vec3<f32>(0.0);
  if (dot(ray, sun) > cos(ATM_SUN_ANGULAR_RADIUS)) {
    sun_disc = trans * ATM_SOLAR_IRRADIANCE * SKY_SUN_DISC_GAIN;
  }
  return radiance_base + SKY_HALO_COLOR * (halo * lit * SKY_HALO_GAIN) + sun_disc;
}

@fragment
fn sky_fragment(in: SkyVertexOut) -> @location(0) vec4<f32> {
  let radiance = sky_radiance(in.ndc);
  let sun_elev_dot = clamp(dot(sky.sun_dir, normalize(sky.cam_atm)), 0.0, 1.0);
#ifdef VEG_LIVING
  var c = radiance * SKY_TINT * mix(SKY_EXPOSURE_LOW_SUN, SKY_EXPOSURE_HIGH_SUN, sun_elev_dot);
  let ray = normalize(sky.view_to_planet * vec3<f32>(in.ndc.x / sky.proj_diag.x, in.ndc.y / sky.proj_diag.y, -1.0));
  let spread = max(length(dpdx(ray)), length(dpdy(ray)));
  if (air.amount > 0.0) {
    c = air_sky(c, ray, spread);
  }
#else
  let c = radiance * SKY_TINT * mix(SKY_EXPOSURE_LOW_SUN, SKY_EXPOSURE_HIGH_SUN, sun_elev_dot);
#endif
  let aces = aces_display_curve(c);
  let mapped = clamp(mix(vec3<f32>(dot(aces, LUMA)), aces, SKY_SATURATION), vec3<f32>(0.0), vec3<f32>(1.0));
  let display = pow(mapped, vec3<f32>(DISPLAY_GAMMA_INV)) * sky.fade;
  return vec4<f32>(display_referred_to_scene_linear(display, sky.exposure, sky.aces > 0.5), 1.0);
}

const PROBE_COLUMNS: f32 = 40.0;
const PROBE_ROWS: f32 = 180.0;
const PROBE_MU_S_COUNT: f32 = 8.0;
const PROBE_MU_S_RANGE: vec2<f32> = vec2<f32>(-0.9, 0.9);
const PROBE_AERIAL_DISTANCE_KM: f32 = 20.0;
const PROBE_DISPLAY_SCALE: f32 = 3.0;

fn probe_r(frag: vec2<f32>) -> f32 {
  return ATM_BOTTOM + (ATM_TOP - ATM_BOTTOM) * (frag.x % PROBE_COLUMNS) / PROBE_COLUMNS;
}

fn probe_mu(frag: vec2<f32>) -> f32 {
  return -1.0 + 2.0 * frag.y / PROBE_ROWS;
}

fn probe_mu_s(frag: vec2<f32>) -> f32 {
  return mix(PROBE_MU_S_RANGE.x, PROBE_MU_S_RANGE.y, floor(frag.x / PROBE_COLUMNS) / (PROBE_MU_S_COUNT - 1.0));
}

@fragment
fn probe_transmittance(in: SkyVertexOut) -> @location(0) vec4<f32> {
  return vec4<f32>(atm_transmittance(probe_r(in.clip.xy), probe_mu(in.clip.xy)), 1.0);
}

@fragment
fn probe_scattering(in: SkyVertexOut) -> @location(0) vec4<f32> {
  return atm_scattering(probe_r(in.clip.xy), probe_mu(in.clip.xy), probe_mu_s(in.clip.xy));
}

fn probe_aerial(frag: vec2<f32>) -> AtmRadiance {
  let r = probe_r(frag);
  let mu = probe_mu(frag);
  let mu_s = probe_mu_s(frag);
  let camera = vec3<f32>(0.0, r, 0.0);
  let ray = vec3<f32>(sqrt(max(1.0 - mu * mu, 0.0)), mu, 0.0);
  let sun = vec3<f32>(sqrt(max(1.0 - mu_s * mu_s, 0.0)), mu_s, 0.0);
  return atm_march_radiance(camera, ray, sun, PROBE_AERIAL_DISTANCE_KM);
}

@fragment
fn probe_aerial_radiance(in: SkyVertexOut) -> @location(0) vec4<f32> {
  return vec4<f32>(probe_aerial(in.clip.xy).radiance, 1.0);
}

@fragment
fn probe_aerial_transmittance(in: SkyVertexOut) -> @location(0) vec4<f32> {
  return vec4<f32>(probe_aerial(in.clip.xy).trans, 1.0);
}

@fragment
fn probe_radiance(in: SkyVertexOut) -> @location(0) vec4<f32> {
  return vec4<f32>(sky_radiance(in.ndc), 1.0);
}

@fragment
fn probe_display(in: SkyVertexOut) -> @location(0) vec4<f32> {
  let frag = in.clip.xy;
  let scene = vec3<f32>(frag.x / PROBE_COLUMNS / PROBE_MU_S_COUNT, frag.y / PROBE_ROWS, 1.0 - frag.x / PROBE_COLUMNS / PROBE_MU_S_COUNT) * PROBE_DISPLAY_SCALE;
  return vec4<f32>(scene_linear_to_display_referred(scene, sky.exposure, sky.aces > 0.5), 1.0);
}
