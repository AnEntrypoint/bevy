const PLANT_THROUGH: vec3<f32> = vec3<f32>(0.86, 1.1, 0.34);
const LIVING_ROCK_GAIN: f32 = 0.8;

var<private> plant_sun: f32 = 1.0;
var<private> plant_through: f32 = 0.0;

fn light_surface(albedo: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    let damp = albedo * (1.0 - AIR_WET_DARKENING * air.wetness);
    let facing = dot(normal, light.sun_direction);
    let lit = vec3<f32>(max(facing, 0.0)) + PLANT_THROUGH * (plant_through * max(-facing, 0.0));
    let direct = damp * light.sun_irradiance * INV_PI * lit * plant_sun;
    let ambient = damp * light.ambient_mul + light.ambient_add;
    return reference_grade(direct + ambient);
}

fn plant_veiled(colour: vec3<f32>, clip: vec4<f32>) -> vec3<f32> {
    let across = (clip.xy - view.middle) * view.pixel_slope;
    let toward = vec3<f32>(across.x, -across.y, -1.0);
    let ray = normalize((view.world_from_view * vec4<f32>(toward, 0.0)).xyz);
    return air_veiled(colour, ray, length(toward) / max(clip.w, 1e-6));
}
