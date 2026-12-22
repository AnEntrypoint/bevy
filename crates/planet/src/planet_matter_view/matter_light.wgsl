const SHEEN_POWER: f32 = 22.0;

fn matter_hash(p: vec3<f32>) -> f32 {
    let q = bitcast<vec3<u32>>(vec3<i32>(p));
    var h = (q.x * 0x9e3779b1u) ^ (q.y * 0x85ebca77u) ^ (q.z * 0xc2b2ae3du);
    h = (h ^ (h >> 15u)) * 0x85ebca6bu;
    h = (h ^ (h >> 13u)) * 0xc2b2ae35u;
    return f32((h ^ (h >> 16u)) >> 8u) / 16777216.0;
}

fn matter_noise(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    let x00 = mix(matter_hash(i), matter_hash(i + vec3<f32>(1.0, 0.0, 0.0)), u.x);
    let x10 = mix(matter_hash(i + vec3<f32>(0.0, 1.0, 0.0)), matter_hash(i + vec3<f32>(1.0, 1.0, 0.0)), u.x);
    let x01 = mix(matter_hash(i + vec3<f32>(0.0, 0.0, 1.0)), matter_hash(i + vec3<f32>(1.0, 0.0, 1.0)), u.x);
    let x11 = mix(matter_hash(i + vec3<f32>(0.0, 1.0, 1.0)), matter_hash(i + vec3<f32>(1.0, 1.0, 1.0)), u.x);
    return mix(mix(x00, x10, u.y), mix(x01, x11, u.y), u.z);
}

#ifdef VEG_LIVING
fn matter_shade(world: vec3<f32>) -> f32 {
    return air_shade(world);
}

fn matter_lit(albedo: vec3<f32>, normal: vec3<f32>, through: f32, shade: f32) -> vec3<f32> {
    plant_sun = shade;
    plant_through = through * air.amount;
    return light_surface(albedo, normal);
}

fn matter_veiled(colour: vec3<f32>, clip: vec4<f32>) -> vec3<f32> {
    return plant_veiled(colour, clip);
}
#else
fn matter_shade(world: vec3<f32>) -> f32 {
    return 1.0;
}

fn matter_lit(albedo: vec3<f32>, normal: vec3<f32>, through: f32, shade: f32) -> vec3<f32> {
    return light_surface(albedo, normal);
}

fn matter_veiled(colour: vec3<f32>, clip: vec4<f32>) -> vec3<f32> {
    return colour;
}
#endif

fn matter_sheen(normal: vec3<f32>, world: vec3<f32>, strength: f32, shade: f32) -> vec3<f32> {
    if (light.grade_mode != 0u) {
        return vec3<f32>(0.0);
    }
    let between = normalize(light.sun_direction + normalize(view.eye - world));
    let facing = smoothstep(0.0, 0.2, dot(normal, light.sun_direction));
    return light.sun_irradiance * (INV_PI * strength * shade * facing * pow(max(dot(normal, between), 0.0), SHEEN_POWER));
}
