export const shader = `
fn sky(direction: vec3f) -> vec3f { return mix(vec3f(0.62, 0.74, 0.86), vec3f(0.12, 0.3, 0.66), pow(saturate(direction.y), 0.6)); }
`;
