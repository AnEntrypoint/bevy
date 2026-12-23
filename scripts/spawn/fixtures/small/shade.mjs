export const shade = `fn shaded(color: vec3f, normal: vec3f) -> vec4f {
  let sun = max(dot(normalize(normal), normalize(vec3f(0.4, 0.8, 0.45))), 0.0);
  return vec4f(color * (0.25 + 0.9 * sun), 1.0);
}`;
