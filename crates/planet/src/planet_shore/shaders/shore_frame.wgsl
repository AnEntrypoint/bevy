struct Shore {
  centre_in_render: vec3<f32>,
  half_m: f32,
  east: vec3<f32>,
  cell_m: f32,
  north: vec3<f32>,
  strength: f32,
  up: vec3<f32>,
  radius: f32,
  origin: vec2<i32>,
  previous_origin: vec2<i32>,
  pattern: vec2<f32>,
  inward: vec2<f32>,
  wind: vec2<f32>,
  size: i32,
  covers: f32,
  step_s: f32,
  frame_s: f32,
  time: f32,
  tide: f32,
  spray_gain: f32,
  seed: u32,
  touches: u32,
}

fn wrap_cell(cell: vec2<i32>) -> vec2<i32> {
  return ((cell % vec2<i32>(shore.size)) + vec2<i32>(shore.size)) % vec2<i32>(shore.size);
}

fn clamp_cell(cell: vec2<i32>) -> vec2<i32> {
  return clamp(cell, shore.origin, shore.origin + vec2<i32>(shore.size - 1));
}
