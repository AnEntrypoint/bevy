const SIDE: u32 = 32u;
const SLOTS: u32 = 12u;
const PINS: i32 = 4;
const PUSHERS: i32 = 4;
const PATCH_SIDE: i32 = 5;

const T_ORIGIN: i32 = 0;
const T_AXIS_X: i32 = 1;
const T_AXIS_UP: i32 = 2;
const T_AXIS_Z: i32 = 3;
const T_GRID: i32 = 4;
const T_WIND: i32 = 5;
const T_GUST: i32 = 6;
const T_SEA: i32 = 7;
const T_SLOPE: i32 = 8;
const T_MOTION: i32 = 9;
const T_STEP: i32 = 10;
const T_MAP: i32 = 11;
const T_STUFF: i32 = 12;
const T_KNOCK: i32 = 13;
const T_KICK: i32 = 14;
const T_LOOK: i32 = 15;
const T_PINS: i32 = 16;
const T_PATCH: i32 = 20;
const T_PUSHERS: i32 = 27;
const TEXELS: i32 = 35;

const S_SUN: i32 = 0;
const S_IRRADIANCE: i32 = 1;
const S_AMBIENT: i32 = 2;
const S_FILL: i32 = 3;
const S_NIGHT: i32 = 4;
const S_EYE: i32 = 5;
const S_FORWARD: i32 = 6;
const S_CLOCK: i32 = 7;

const KIND_FLAG: f32 = 2.0;
const KIND_NET: f32 = 3.0;
const KIND_JELLY: f32 = 4.0;
const KIND_AFLOAT: f32 = 5.0;
const BELL_SHARE: f32 = 0.55;

fn texel(row: u32, column: i32) -> vec4<f32> {
  return textureLoad(params, vec2<i32>(column, i32(row)), 0);
}

fn shared_texel(column: i32) -> vec4<f32> {
  return texel(SLOTS, column);
}
