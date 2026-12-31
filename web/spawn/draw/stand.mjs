const HEAD = "@fragment fn fragment_(";

export function standingIn(wgsl) {
  const at = wgsl.indexOf(HEAD), drawn = /\bstruct Drawn_ \{([^}]*)\}/.exec(wgsl);
  if (at < 0 || !drawn || !/\bstruct Passed_ \{\s*@builtin\(position\) place_\b/.test(wgsl)) return null;
  const open = wgsl.indexOf("{", at + HEAD.length);
  let end = open;
  for (let deep = 0; end < wgsl.length; end++) {
    if (wgsl[end] === "{") deep++;
    else if (wgsl[end] === "}" && --deep === 0) break;
  }
  const colour = /\b(c0)\s*:\s*vec4f\b/.exec(drawn[1]);
  if (!colour || /frag_depth/.test(drawn[1])) return null;
  const body = "@fragment fn fragment_(i_: Passed_) -> Drawn_ { let far_ = 1.0 / i_.place_.w; let slope_ = length(vec2f(dpdx(far_), dpdy(far_))) / max(far_, 0.001); var o_: Drawn_; o_.c0 = vec4f(vec3f(0.02 + 0.12 / (1.0 + 300.0 * slope_)), 1.0); return o_; }";
  return wgsl.slice(0, at) + body + wgsl.slice(end + 1);
}
