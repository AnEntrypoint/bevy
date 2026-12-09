fn lambert(normal: vec3<f32>, light: vec3<f32>) -> f32 {
    return max(dot(normalize(normal), normalize(light)), 0.0);
}
