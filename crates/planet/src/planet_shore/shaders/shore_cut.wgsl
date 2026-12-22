@group(3) @binding(1) var<storage, read> shore: Shore;

fn shore_covers(rel: vec3<f32>) -> bool {
  if (shore.covers < 0.5) {
    return false;
  }
  let q = rel - (shore.centre_in_render - water.camera_in_render);
  return length(vec2<f32>(dot(q, shore.east), dot(q, shore.north))) < SHORE_CUT_SHARE * shore.half_m && dot(q, shore.up) > SHORE_FAR_SIDE_M;
}

@fragment
fn shored_sea_fragment(in: WaterVertexOut) -> @location(0) vec4<f32> {
  if (shore_covers(in.rel)) {
    discard;
  }
  var shored = shore_none();
  shored.below = select(0.0, 1.0, water.cam_alt < water.tide && dot(in.rel, in.dir) > 0.0);
  return far_water(in, shored);
}
