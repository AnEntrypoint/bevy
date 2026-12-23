struct Thing { row: u32 }
@group(0) @binding(0) var<storage, read> fields_: array<u32>;
fn at_word_(k: Thing) -> u32 { return fields_[149760u + (k.row >> 8u)] + 8u + (k.row & 255u) * 8u; }
fn at(k: Thing) -> vec3f { let a = at_word_(k) + 0u; return vec3f((f32(bitcast<i32>(fields_[a + 2u])) * 8.0 + bitcast<f32>(fields_[a + 5u])), (f32(bitcast<i32>(fields_[a + 3u])) * 8.0 + bitcast<f32>(fields_[a + 6u])), (f32(bitcast<i32>(fields_[a + 4u])) * 8.0 + bitcast<f32>(fields_[a + 7u]))); }
fn at_x(k: Thing) -> f32 { let a = at_word_(k) + 0u; return (f32(bitcast<i32>(fields_[a + 2u])) * 8.0 + bitcast<f32>(fields_[a + 5u])); }
fn at_y(k: Thing) -> f32 { let a = at_word_(k) + 0u; return (f32(bitcast<i32>(fields_[a + 3u])) * 8.0 + bitcast<f32>(fields_[a + 6u])); }
fn at_z(k: Thing) -> f32 { let a = at_word_(k) + 0u; return (f32(bitcast<i32>(fields_[a + 4u])) * 8.0 + bitcast<f32>(fields_[a + 7u])); }
fn at_space(k: Thing) -> f32 { let a = at_word_(k) + 0u; return f32(fields_[a]); }
fn at_parent(k: Thing) -> Thing { let a = at_word_(k) + 0u; return thing_of_(fields_[a + 1u]); }
fn at_cell(k: Thing) -> vec3i { let a = at_word_(k) + 0u; return bitcast<vec3i>(vec3u(fields_[a + 2u], fields_[a + 3u], fields_[a + 4u])); }
fn at_spot(k: Thing) -> vec3f { let a = at_word_(k) + 0u; return vec3f(bitcast<f32>(fields_[a + 5u]), bitcast<f32>(fields_[a + 6u]), bitcast<f32>(fields_[a + 7u])); }
fn rotation_word_(k: Thing) -> u32 { return fields_[150784u + (k.row >> 8u)] + 8u + (k.row & 255u) * 7u; }
fn rotation(k: Thing) -> vec4f { let a = rotation_word_(k) + 0u; return select(vec4f(bitcast<f32>(fields_[a + 3u]), bitcast<f32>(fields_[a + 4u]), bitcast<f32>(fields_[a + 5u]), bitcast<f32>(fields_[a + 6u])), vec4f(0.0, 0.0, 0.0, 1.0), all(vec4f(bitcast<f32>(fields_[a + 3u]), bitcast<f32>(fields_[a + 4u]), bitcast<f32>(fields_[a + 5u]), bitcast<f32>(fields_[a + 6u])) == vec4f(0.0))); }
fn rotation_y(k: Thing) -> f32 { let a = rotation_word_(k) + 0u; return bitcast<f32>(fields_[a + 1u]); }
fn rotation_quat(k: Thing) -> vec4f { let a = rotation_word_(k) + 0u; return vec4f(bitcast<f32>(fields_[a + 3u]), bitcast<f32>(fields_[a + 4u]), bitcast<f32>(fields_[a + 5u]), bitcast<f32>(fields_[a + 6u])); }
fn sight_from_word_(k: Thing) -> u32 { return fields_[154368u + (k.row >> 8u)] + 8u + (k.row & 255u) * 8u; }
fn sight_from_space(k: Thing) -> u32 { let a = sight_from_word_(k) + 0u; return fields_[a]; }
fn sight_from_by(k: Thing) -> vec3f { let a = sight_from_word_(k) + 1u; return vec3f(bitcast<f32>(fields_[a + 0u]), bitcast<f32>(fields_[a + 1u]), bitcast<f32>(fields_[a + 2u])); }
fn size_word_(k: Thing) -> u32 { return fields_[150272u + (k.row >> 8u)] + 8u + (k.row & 255u) * 3u; }
fn size(k: Thing) -> vec3f { let a = size_word_(k) + 0u; return vec3f(bitcast<f32>(fields_[a + 0u]), bitcast<f32>(fields_[a + 1u]), bitcast<f32>(fields_[a + 2u])); }
fn size_y(k: Thing) -> f32 { let a = size_word_(k) + 0u; return bitcast<f32>(fields_[a + 1u]); }
fn color_word_(k: Thing) -> u32 { return fields_[151296u + (k.row >> 8u)] + 8u + (k.row & 255u) * 3u; }
fn color_l(k: Thing) -> f32 { let a = color_word_(k) + 0u; return bitcast<f32>(fields_[a + 0u]); }
fn bone_rest_word_(k: Thing) -> u32 { return fields_[153856u + (k.row >> 8u)] + 8u + (k.row & 255u) * 3u; }
fn velocity_word_(k: Thing) -> u32 { return fields_[151808u + (k.row >> 8u)] + 8u + (k.row & 255u) * 3u; }
fn velocity_z(k: Thing) -> f32 { let a = velocity_word_(k) + 0u; return bitcast<f32>(fields_[a + 2u]); }
fn way_walks_word_(k: Thing) -> u32 { return fields_[154880u + (k.row >> 8u)] + 8u + (k.row & 255u) * 36u; }
fn way_walks_pace(k: Thing) -> f32 { let a = way_walks_word_(k) + 9u; return bitcast<f32>(fields_[a + 0u]); }
fn way_walks_to(k: Thing) -> vec3f { let a = way_walks_word_(k) + 0u; return vec3f((f32(bitcast<i32>(fields_[a + 2u])) * 8.0 + bitcast<f32>(fields_[a + 5u])), (f32(bitcast<i32>(fields_[a + 3u])) * 8.0 + bitcast<f32>(fields_[a + 6u])), (f32(bitcast<i32>(fields_[a + 4u])) * 8.0 + bitcast<f32>(fields_[a + 7u]))); }
fn way_walks_to_x(k: Thing) -> f32 { let a = way_walks_word_(k) + 0u; return (f32(bitcast<i32>(fields_[a + 2u])) * 8.0 + bitcast<f32>(fields_[a + 5u])); }
fn way_walks_after(k: Thing) -> Thing { let a = way_walks_word_(k) + 8u; return thing_of_(fields_[a]); }
fn way_walks_steps(k: Thing) -> f32 { let a = way_walks_word_(k) + 10u; return f32(fields_[a]); }
fn way_walks_signed(k: Thing) -> f32 { let a = way_walks_word_(k) + 11u; return f32(bitcast<i32>(fields_[a])); }
fn way_walks_kind(k: Thing) -> f32 { let a = way_walks_word_(k) + 12u; return f32(fields_[a]); }
fn way_walks_legs(k: Thing, i: u32) -> f32 { let a = way_walks_word_(k) + 13u + min(i, 3u) * 1u; return bitcast<f32>(fields_[a + 0u]); }
fn way_walks_legs_count(k: Thing) -> f32 { return 4.0; }
fn way_walks_stops(k: Thing, i: u32) -> Thing { let l = way_walks_word_(k) + 17u; let a = select(0u, fields_[l + 1u] + i * 1u, i < fields_[l]); return thing_of_(fields_[a]); }
fn way_walks_stops_count(k: Thing) -> f32 { return f32(fields_[way_walks_word_(k) + 17u]); }
fn way_walks_since(k: Thing) -> f32 { let a = way_walks_word_(k) + 23u; return bitcast<f32>(fields_[a + 0u]); }
fn way_walks_turn(k: Thing) -> vec4f { let a = way_walks_word_(k) + 26u; return vec4f(bitcast<f32>(fields_[a + 0u]), bitcast<f32>(fields_[a + 1u]), bitcast<f32>(fields_[a + 2u]), bitcast<f32>(fields_[a + 3u])); }
fn way_walks_spots(k: Thing, i: u32) -> vec3f { let a = way_walks_word_(k) + 30u + min(i, 1u) * 3u; return vec3f(bitcast<f32>(fields_[a + 0u]), bitcast<f32>(fields_[a + 1u]), bitcast<f32>(fields_[a + 2u])); }
fn way_walks_spots_y(k: Thing, i: u32) -> f32 { let a = way_walks_word_(k) + 30u + min(i, 1u) * 3u; return bitcast<f32>(fields_[a + 1u]); }
fn way_walks_count() -> u32 { return fields_[fields_[149195u]]; }
fn way_walks_k(i: u32) -> Thing { let l = fields_[149195u]; return Thing(select(0u, fields_[l + 1u + i], i < fields_[l])); }
fn way_word_(k: Thing) -> u32 { return fields_[155392u + (k.row >> 8u)] + 8u + (k.row & 255u) * 1u; }
fn way_on(k: Thing) -> f32 { let a = way_word_(k) + 0u; return f32(min(fields_[a], 1u)); }
fn steer_word_(k: Thing) -> u32 { return fields_[155904u + (k.row >> 8u)] + 8u + (k.row & 255u) * 17u; }
fn steer_move_right(k: Thing) -> f32 { let a = steer_word_(k) + 4u; return bitcast<f32>(fields_[a + 0u]); }
fn steer_jump_held(k: Thing) -> f32 { let a = steer_word_(k) + 7u; return f32(fields_[a]); }
fn player_word_(k: Thing) -> u32 { return fields_[149248u + (k.row >> 8u)] + 8u + (k.row & 255u) * 1u; }
fn player(k: Thing) -> f32 { let a = player_word_(k) + 0u; return f32(fields_[a]); }
fn has_size(k: Thing) -> bool { let p = fields_[150272u + (k.row >> 8u)]; let n = k.row & 255u; return p != 0u && ((fields_[p + (n >> 5u)] >> (n & 31u)) & 1u) != 0u; }
fn has_color(k: Thing) -> bool { let p = fields_[151296u + (k.row >> 8u)]; let n = k.row & 255u; return p != 0u && ((fields_[p + (n >> 5u)] >> (n & 31u)) & 1u) != 0u; }
fn has_way_walks(k: Thing) -> bool { let p = fields_[154880u + (k.row >> 8u)]; let n = k.row & 255u; return p != 0u && ((fields_[p + (n >> 5u)] >> (n & 31u)) & 1u) != 0u; }
fn has(k: Thing) -> bool { return k.row != 0u && fields_[18112u + k.row] != 0u; }
fn thing_of_(h: u32) -> Thing { let r = h & 131071u; return Thing(select(0u, r, h != 0u && fields_[18112u + r] == h)); }
fn turn_(k: Thing) -> vec4f { let a = rotation_word_(k); let q = vec4f(bitcast<f32>(fields_[a + 3u]), bitcast<f32>(fields_[a + 4u]), bitcast<f32>(fields_[a + 5u]), bitcast<f32>(fields_[a + 6u])); return select(q, vec4f(0.0, 0.0, 0.0, 1.0), all(q == vec4f(0.0))); }
fn spin_(q: vec4f, v: vec3f) -> vec3f { let t = 2.0 * cross(q.xyz, v); return v + q.w * t + cross(q.xyz, t); }
fn rest_(k: Thing) -> vec3f { let a = bone_rest_word_(k); return vec3f(bitcast<f32>(fields_[a + 0u]), bitcast<f32>(fields_[a + 1u]), bitcast<f32>(fields_[a + 2u])); }
fn space_(k: Thing) -> u32 { var on = k; for (var i = 0u; i < 32u; i++) { let a = at_word_(on); if (fields_[a + 1u] == 0u) { return fields_[a]; } on = thing_of_(fields_[a + 1u]); } return 0u; }
fn turned_(k: Thing) -> vec4f { var q = turn_(k); var on = k; for (var i = 0u; i < 32u; i++) { let h = fields_[at_word_(on) + 1u]; if (h == 0u) { break; } on = thing_of_(h); let p = turn_(on); q = vec4f(p.w * q.xyz + q.w * p.xyz + cross(p.xyz, q.xyz), p.w * q.w - dot(p.xyz, q.xyz)); } return q; }
fn place_(k: Thing, origin: vec3i) -> vec3f { var on = k; var p = vec3f(0.0); for (var i = 0u; i < 33u; i++) { let a = at_word_(on); let c = bitcast<vec3i>(vec3u(fields_[a + 2u], fields_[a + 3u], fields_[a + 4u])) * 8; let s = vec3f(bitcast<f32>(fields_[a + 5u]), bitcast<f32>(fields_[a + 6u]), bitcast<f32>(fields_[a + 7u])) + rest_(on) + p; if (fields_[a + 1u] == 0u) { return vec3f(c - origin) + s; } on = thing_of_(fields_[a + 1u]); p = spin_(turn_(on), vec3f(c) + s); } return p; }
fn sized_(k: Thing) -> vec3f { let a = size_word_(k); return select(vec3f(1.0), vec3f(bitcast<f32>(fields_[a + 0u]), bitcast<f32>(fields_[a + 1u]), bitcast<f32>(fields_[a + 2u])), has_size(k)); }
fn tone_(k: Thing) -> vec4f { let a = color_word_(k); return vec4f(bitcast<f32>(fields_[a + 0u]), bitcast<f32>(fields_[a + 1u]), bitcast<f32>(fields_[a + 2u]), select(0.0, 1.0, has_color(k))); }
