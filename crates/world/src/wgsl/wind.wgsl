const WIND_AXIS_X: f32 = 0.3219858940164285;
const WIND_AXIS_Y: f32 = -0.7662537477830229;
const WIND_AXIS_Z: f32 = 0.5560398169761881;
const WIND_CALM_SINE: f32 = 0.1;
const WIND_MEAN_MPS: f32 = 7.0;
const WIND_GUST_SHARE: f32 = 0.7;
const WIND_BROAD_SHARE: f32 = 0.68;
const WIND_VEER_RAD: f32 = 0.45;
const WIND_BROAD_M: f32 = 70.0;
const WIND_FINE_M: f32 = 21.0;
const WIND_VEER_M: f32 = 260.0;

struct WindPhases {
  turn: mat3x3<f32>,
  broad: FieldPhase,
  fine: FieldPhase,
  veer: FieldPhase,
}

fn wind_field(phases: WindPhases, direction: vec3<f32>, offset_m: vec3<f32>, salt: i32, front_wind: f32, gust: f32) -> vec3<f32> {
  let offset = phases.turn * offset_m;
  let broad = field_noise(phases.broad, offset / WIND_BROAD_M, salt);
  let fine = field_noise(phases.fine, offset / WIND_FINE_M, salt + 1);
  let veer = (field_noise(phases.veer, offset / WIND_VEER_M, salt + 2) * 2.0 - 1.0) * WIND_VEER_RAD;
  let swell = (broad * WIND_BROAD_SHARE + fine * (1.0 - WIND_BROAD_SHARE)) * 2.0 - 1.0;
  let around = cross(vec3<f32>(WIND_AXIS_X, WIND_AXIS_Y, WIND_AXIS_Z), direction);
  let sine = length(around);
  let ahead = around / max(sine, 1e-6);
  let speed = max(WIND_MEAN_MPS * front_wind * (1.0 + gust * WIND_GUST_SHARE * swell), 0.0) * smoothstep(0.0, WIND_CALM_SINE, sine);
  return speed * (ahead * cos(veer) + cross(direction, ahead) * sin(veer));
}

fn wind_on_face(blown: vec3<f32>, direction: vec3<f32>, axis_u: vec3<f32>, axis_v: vec3<f32>, axis_n: vec3<f32>) -> vec2<f32> {
  let d = vec3<f32>(dot(direction, axis_u), dot(direction, axis_v), dot(direction, axis_n));
  let w = vec3<f32>(dot(blown, axis_u), dot(blown, axis_v), dot(blown, axis_n));
  let rate = (w.xy * d.z - w.z * d.xy) / (d.z * d.z + d.xy * d.xy);
  return rate / max(length(rate), 1e-6) * length(blown);
}
