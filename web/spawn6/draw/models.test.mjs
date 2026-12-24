import test from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { registerHooks } from "node:module";

const STANDS_IN = "data:text/javascript," + encodeURIComponent("const f = () => { throw new Error('not here in this test'); }; export { f as waterKind, f as viewPicture, f as terrainNodes, f as shapeOf, f as lodsOf, f as makeLines, f as weather };");
registerHooks({ resolve(name, context, next) { if (/^\.\/\w+\.mjs$/.test(name) && context.parentURL?.includes("/spawn6/draw/") && !existsSync(new URL(name, context.parentURL))) return { url: STANDS_IN, shortCircuit: true }; return next(name, context); } });

const calls = { textures: 0 };
const engine = new Proxy({ draw_program: () => undefined, draw_program_state: () => 1, draw_group: () => true, draw_image: () => true, draw_texture: () => { calls.textures++; return true; } }, { get: (its, name) => its[name] ?? (() => undefined) });
globalThis.createImageBitmap = async () => ({ width: 4, height: 4, close() {} });

const { desk, faults, Budget } = await import("./desk.mjs");
Object.assign(desk, { engine, limits: { maxTextureDimension2D: 8192 }, quality: "high", place: "main", wide: 640, high: 360 });
const clips = await import("./clips.mjs"), pose = await import("./pose.mjs"), models = await import("./models.mjs");
const { shared, readyKinds } = await import("./materials.mjs"), { Buffer: Bytes, settlePrograms } = await import("./gpu.mjs"), rowsPart = await import("./rows.mjs"), { main } = await import("./view.mjs"), { ordered } = await import("./things.mjs");
readyKinds(); shared.bones = new Bytes(65536);
const { Skeleton, Clip, Mixer, turnXYZ, meaningOf, baked, inline, nearest } = clips;
const near = (a, b, by = 1e-3, note = "") => { for (let k = 0; k < b.length; k++) assert.ok(Math.abs(a[k] - b[k]) <= by, note + " " + [...a].map((v) => v.toFixed(4)) + " is not " + [...b].map((v) => v.toFixed(4))); };
const spotOf = (world, at) => [world[12 * at + 3], world[12 * at + 7], world[12 * at + 11]], minus = (a, b) => a.map((v, k) => v - b[k]), unit = (a) => { const long = Math.hypot(...a); return a.map((v) => v / long); };

const NAMES = { mixamo: { Hips: "mixamorig:Hips", Spine: "mixamorig:Spine", Head: "mixamorig:Head", Arm: "mixamorig:SArm", ForeArm: "mixamorig:SForeArm", Hand: "mixamorig:SHand", UpLeg: "mixamorig:SUpLeg", Leg: "mixamorig:SLeg", Foot: "mixamorig:SFoot" }, unreal: { Hips: "pelvis", Spine: "spine_01", Head: "head", Arm: "upperarm_s", ForeArm: "lowerarm_s", Hand: "hand_s", UpLeg: "thigh_s", Leg: "calf_s", Foot: "foot_s" } };
function human({ style = "mixamo", tall = 1, ahead = 1, drop = 0, scale = 1 } = {}) {
  const names = NAMES[style], sided = (name, side) => (style === "mixamo" ? names[name].replace(":S", side < 0 ? ":Right" : ":Left") : names[name].replace(/_s$/, side < 0 ? "_r" : "_l")), left = ahead, up = 1 / scale, list = [{ name: "Armature", parent: -1, size: [scale, scale, scale] }];
  const add = (name, parent, feet, turn) => list.push({ name, parent, feet: feet.map((v) => v * up * tall), turn }) - 1;
  const hips = add(names.Hips, 0, [0, 1, 0]), spine = add(names.Spine, hips, [0, 0.2, 0]);
  add(names.Head, spine, [0, 0.4, 0]);
  for (const side of [1, -1]) {
    const x = side * left, arm = add(sided("Arm", side), spine, [0.2 * x, 0.25, 0], turnXYZ(0, 0, -x * drop * 57.29578)), fore = add(sided("ForeArm", side), arm, [0.3 * x, 0, 0]);
    add(sided("Hand", side), fore, [0.25 * x, 0, 0]);
    const thigh = add(sided("UpLeg", side), hips, [0.1 * x, -0.05, 0]), calf = add(sided("Leg", side), thigh, [0, -0.45, 0]);
    add(sided("Foot", side), calf, [0, -0.42, 0]);
  }
  return new Skeleton(list);
}
const poseOf = (skeleton, clip, t) => { const mixer = new Mixer(skeleton, [clip]); mixer.set("main", { clip: clip.name, loop: "once", clampWhenFinished: true, time: t }); mixer.tick(0); const n = skeleton.count, feet = new Float32Array(3 * n), turn = new Float32Array(4 * n), size = new Float32Array(3 * n), world = new Float32Array(12 * n), whole = new Float32Array(4 * n); mixer.lay(feet, turn, size); clips.layWorld(skeleton, feet, turn, size, world, whole); return { feet, turn, world, whole }; };

test("bones of the known rigs mean the same", () => {
  for (const [name, meaning] of [["mixamorig:LeftUpLeg", "LeftUpLeg"], ["thigh_l", "LeftUpLeg"], ["Bip01 R Calf", "RightLeg"], ["J_Bip_L_UpperArm", "LeftArm"], ["CC_Base_R_Forearm", "RightForeArm"], ["upper_arm.L", "LeftArm"], ["forearm_stretch.r", "RightForeArm"], ["root.x", "Hips"], ["head.x", "Head"], ["LeftHandIndex1", "LeftHandIndex1"], ["index_02_r", "RightHandIndex2"], ["LeftThumbProximal", "LeftHandThumb1"], ["upperarm_twist_01_l", null], ["HeadTop_End", null], ["Sword", null]]) assert.equal(meaningOf(name), meaning, name);
  const meshy = new Skeleton(["Hips", "Spine02", "Spine01", "Spine", "neck", "Head"].map((name, i) => ({ name, parent: i - 1, feet: [0, 0.2, 0] })));
  assert.equal(meshy.find("Spine"), 3); assert.equal(meshy.find("spine_02"), 1); assert.equal(meshy.find("Neck"), 4); assert.equal(meshy.find("wing"), -1);
  assert.ok(human().isHuman); assert.ok(human({ style: "unreal" }).isHuman);
  near(human({ ahead: 1 }).ahead, [0, 0, 1]); near(human({ ahead: -1 }).ahead, [0, 0, -1]);
});

test("an authored clip gives the turns its baked twin holds", () => {
  near(turnXYZ(65, 0, 15), [0.5327, -0.07013, 0.11008, 0.83618]); near(turnXYZ(60, 0, 30), [0.48296, -0.12941, 0.22414, 0.83652]);
  const sit = Object.assign(() => ({ Hips: { position: [0, -0.5, 0] }, LeftUpLeg: { rotation: [-95, 0, 0] } }), { units: "hips", duration: 0.1 }), body = human({ scale: 0.01, tall: 1.5 }), got = poseOf(body, baked("sit", sit), 0.05);
  near(spotOf(got.world, body.find("Hips")), [0, 0.75, 0]);
});

test("a clip moves a body of other names, height, facing and rest pose the same way", () => {
  const from = human(), arm = from.find("LeftArm"), leg = from.find("RightUpLeg"), hips = from.find("Hips"), raised = turnXYZ(20, 10, 70), kicked = turnXYZ(-60, 0, 5);
  const clip = new Clip({ name: "wave", duration: 1, source: from, tracks: [{ at: arm, bone: "x", kind: "turn", times: new Float32Array([0, 1]), values: new Float32Array([0, 0, 0, 1, ...raised]) }, { at: leg, bone: "y", kind: "turn", times: new Float32Array([0, 1]), values: new Float32Array([0, 0, 0, 1, ...kicked]) }, { at: hips, bone: "z", kind: "feet", times: new Float32Array([0, 1]), values: new Float32Array([0, 1, 0, 0.1, 0.8, 0.2]) }] });
  for (const bone of ["LeftForeArm", "RightArm", "RightForeArm", "LeftUpLeg", "LeftLeg", "RightLeg"]) clip.tracks.push({ at: from.find(bone), bone, kind: "turn", times: new Float32Array([0]), values: new Float32Array([0, 0, 0, 1]) });
  const own = poseOf(from, clip, 1);
  for (const facts of [{ style: "unreal" }, { style: "unreal", tall: 1.7 }, { style: "unreal", ahead: -1 }, { style: "unreal", drop: 0.8 }, { style: "unreal", ahead: -1, drop: 0.6, scale: 0.01, tall: 0.6 }]) {
    const to = human(facts), got = poseOf(to, clip, 1), turned = facts.ahead === -1 ? ([x, y, z]) => [-x, y, -z] : (p) => p, way = (body, world, a, b) => unit(minus(spotOf(world, body.find(b)), spotOf(world, body.find(a)))), note = JSON.stringify(facts);
    for (const [a, b] of [["LeftArm", "LeftForeArm"], ["LeftForeArm", "LeftHand"], ["RightArm", "RightForeArm"], ["RightUpLeg", "RightLeg"], ["LeftLeg", "LeftFoot"]]) near(way(to, got.world, a, b), turned(way(from, own.world, a, b)), 2e-3, note + a);
    const tall = facts.tall ?? 1; near(spotOf(got.world, to.find("Hips")), turned([0.1 * tall, 0.8 * tall, 0.2 * tall]), 2e-3, note + "hips");
  }
});

test("channels fade, share bones by weight, keep to their mask, end and give way", () => {
  const body = human(), held = (name, bone, angle, duration = 1) => new Clip({ name, duration, source: body, tracks: [{ at: body.find(bone), bone, kind: "turn", times: new Float32Array([0, duration]), values: new Float32Array([...turnXYZ(angle, 0, 0), ...turnXYZ(angle, 0, 0)]) }] }), all = [held("Idle", "Spine", 0), held("Walking", "Spine", 40), held("Jump", "LeftArm", 90, 0.5)], ends = [], mixer = new Mixer(body, all, { onEnd: (channel) => ends.push(channel) }), n = body.count, feet = new Float32Array(3 * n), turn = new Float32Array(4 * n), size = new Float32Array(3 * n), angle = (bone) => { mixer.lay(feet, turn, size); const at = 4 * body.find(bone); return (2 * Math.atan2(turn[at], turn[at + 3]) * 180) / Math.PI; };
  assert.equal(nearest(["Armature|Idle", "Walking"], "Walk"), 1);
  mixer.sync({ main: { clip: "Walk", blendIn: 0.2 } }); mixer.tick(0.01); assert.ok(Math.abs(angle("Spine") - 40) < 0.1);
  mixer.sync({ main: { clip: "Idle", blendIn: 0.2 } }); mixer.tick(0.1); assert.ok(Math.abs(angle("Spine") - 20) < 3, "half way: " + angle("Spine")); mixer.tick(0.2); assert.ok(Math.abs(angle("Spine")) < 0.1);
  mixer.sync({ main: { clip: "Idle" }, gesture: { clip: "Walk", weight: 4, mask: { from: "LeftUpLeg" }, blendIn: 0 } }); mixer.tick(0.1); assert.ok(Math.abs(angle("Spine")) < 0.1);
  mixer.sync({ main: { clip: "Idle" }, gesture: { clip: "Walk", weight: 4, mask: { from: "Spine" }, blendIn: 0 } }); mixer.tick(0.1); assert.ok(Math.abs(angle("Spine") - 32) < 2, "four to one: " + angle("Spine"));
  mixer.sync({ main: { clip: "Idle" }, act: { clip: "Jump", blendIn: 0 } }); mixer.tick(0.4); assert.ok(Math.abs(angle("LeftArm") - 90) < 0.1); assert.deepEqual(ends, []); mixer.tick(0.2); assert.deepEqual(ends, ["act"]); mixer.tick(0.5); assert.ok(Math.abs(angle("LeftArm")) < 0.1);
  mixer.sync({ main: { clip: "Walk", blendIn: 0 } }); mixer.tick(1); mixer.sync({ main: { clip: "Walk", blendIn: 0 }, lean: { clip: { duration: 1, tracks: { Spine: { pitch: 10 } } }, blend: "additive", blendIn: 0 } }); mixer.tick(1); assert.ok(Math.abs(angle("Spine") - 50) < 0.5, "added: " + angle("Spine"));
  mixer.sync({}); for (let k = 0; k < 9; k++) mixer.tick(0.1); assert.equal(mixer.plays.length, 0); assert.equal(mixer.tick(0.1), false);
});

const treading = (body, { stance = 0.5, stride = 0.5, travels = 0, both = false } = {}) => {
  const many = 120, at = Float32Array.from({ length: many + 1 }, (_, k) => k / many), tracks = [], angle = ([, y, z]) => (Math.atan2(-z, -y) * 180) / Math.PI;
  ["Left", "Right"].forEach((side, s) => {
    const thigh = new Float32Array(4 * at.length), calf = new Float32Array(4 * at.length);
    at.forEach((t, k) => {
      const now = (t + (both ? 0 : s / 2)) % 1, isDown = now < stance, share = isDown ? now / stance : (now - stance) / (1 - stance), z = isDown ? stride * (0.5 - share) : -stride / 2 * Math.cos(Math.PI * share), y = 0.12 + (isDown ? 0 : 0.12 * Math.sin(Math.PI * share)), its = pose.bent([0, 0.95, 0], [0, 0.5, 0], [0, 0.08, 0], [0, y, z], [0, 0.5, 5]), a = angle(minus(its.middle, [0, 0.95, 0])), b = angle(minus(its.end, its.middle));
      thigh.set(turnXYZ(a, 0, 0), 4 * k); calf.set(turnXYZ(b - a, 0, 0), 4 * k);
    });
    tracks.push({ at: body.find(side + "UpLeg"), bone: "a", kind: "turn", times: at, values: thigh }, { at: body.find(side + "Leg"), bone: "b", kind: "turn", times: at, values: calf });
  });
  if (travels) tracks.push({ at: body.find("Hips"), bone: "c", kind: "feet", times: new Float32Array([0, 1]), values: new Float32Array([0, 1, 0, 0, 1, travels]) });
  return new Clip({ name: "Walk", duration: 1, source: body, tracks });
};
test("the pace of a stepping clip is the speed of its planted foot under the body", () => {
  const body = human(), { paceOf } = clips, is = (got, want) => assert.ok(Math.abs(got - want) < 0.03 * want, got + " is not " + want);
  is(paceOf(body, treading(body)), 1); is(paceOf(body, treading(body, { stance: 0.25, stride: 0.4 })), 1.6);
  is(paceOf(human({ style: "unreal", tall: 1.7 }), treading(body)), 1.7); is(paceOf(human({ style: "unreal", ahead: -1, tall: 0.6 }), treading(body)), 0.6);
  is(paceOf(body, treading(body, { travels: 1 })), 1);
  assert.equal(paceOf(body, treading(body, { both: true })), 0); assert.equal(paceOf(body, treading(body, { stride: 0 })), 0);
  assert.equal(paceOf(body, new Clip({ name: "Idle", duration: 1, source: body, tracks: [{ at: body.find("Spine"), bone: "s", kind: "turn", times: new Float32Array([0, 1]), values: new Float32Array([...turnXYZ(0, 0, 0), ...turnXYZ(5, 0, 0)]) }] })), 0);
});

test("a channel overrides, turns back, starts at a moment of the world's clock, speaks and takes a bare weight", () => {
  const body = human(), at = 4 * body.find("Spine"), arm = 4 * body.find("LeftArm"), n = body.count, feet = new Float32Array(3 * n), turn = new Float32Array(4 * n), size = new Float32Array(3 * n), keys = new Float32Array(2), track = (bone, a, b) => ({ at: body.find(bone), bone, kind: "turn", times: new Float32Array([0, 1]), values: new Float32Array([...turnXYZ(a, 0, 0), ...turnXYZ(b, 0, 0)]) }), key = (bone, v) => ({ at: 0, bone, kind: "morph", times: new Float32Array([0]), values: new Float32Array([v]) });
  const all = [new Clip({ name: "Idle", duration: 1, source: body, tracks: [track("Spine", 10, 10), track("LeftArm", 30, 30), key("Smile", 0.2), key("Blink", 0.6)] }), new Clip({ name: "Lean", duration: 1, source: body, tracks: [track("Spine", 50, 50), key("Smile", 1)] }), new Clip({ name: "Sweep", duration: 1, source: body, tracks: [track("Spine", 0, 60)] })];
  let speaks = false;
  const make = () => new Mixer(body, all, { morphs: ["Smile", "Blink"], talks: () => speaks }), degrees = (mixer, o = at) => { mixer.lay(feet, turn, size, keys); return (2 * Math.atan2(turn[o], turn[o + 3]) * 180) / Math.PI; }, is = (got, want, by = 0.7) => assert.ok(Math.abs(got - want) < by, got + " is not " + want);
  const over = make(); over.sync({ main: { clip: "Idle", blendIn: 0, loop: "loop" }, act: { clip: "Lean", blend: "override", blendIn: 0, loop: "loop" } }); over.tick(0.1); is(degrees(over), 50); is(degrees(over, arm), 30); near(keys, [1, 0.6]);
  over.sync({ main: { clip: "Idle", blendIn: 0, loop: "loop" }, act: 0.5 }); over.tick(0.1); is(degrees(over), 30); near(keys, [0.6, 0.6]);
  const back = make(); back.sync({ main: { clip: "Sweep", direction: "reverse", loop: "once", clampWhenFinished: true } }); back.tick(0.25); is(degrees(back), 45); back.tick(2); is(degrees(back), 0);
  const sways = make(); sways.sync({ main: { clip: "Sweep", direction: "alternate", loop: "loop" } }); sways.tick(1.25); is(degrees(sways), 45);
  const had = desk.world; desk.world = { now: () => 5000 }; const late = make(); late.sync({ main: { clip: "Sweep", loop: "once", clampWhenFinished: true, time: 0.25, timeAt: 4500, speed: 0.5 } }); late.tick(0.01); is(degrees(late), 30); desk.world = had;
  const voice = make(); voice.sync({ main: { clip: "Idle", loop: "loop" }, mouth: { clip: "Lean", blend: "override", talking: true, loop: "loop", blendIn: 0 } }); for (let k = 0; k < 5; k++) voice.tick(0.1); is(degrees(voice), 10); speaks = true; for (let k = 0; k < 5; k++) voice.tick(0.1); is(degrees(voice), 50);
});

test("an inline clip spreads its keys over its length", () => {
  const legs = new Skeleton([{ name: "legL", parent: -1, feet: [0, 1, 0] }]), clip = inline({ duration: 2, loop: true, tracks: { legL: { pitch: [26, -26, 26] } } }), at = (t) => { const { turn } = poseOf(legs, clip, t); return (2 * Math.atan2(turn[0], turn[3]) * 180) / Math.PI; };
  assert.ok(Math.abs(at(0) - 26) < 0.3); const bound = clip.bind(legs).tracks[0], out = new Float32Array(4), pitch = (t) => { clips.sample(bound, t, 0, out); return (2 * Math.atan2(out[0], out[3]) * 180) / Math.PI; };
  for (const [t, want] of [[0, 26], [0.5, 0], [1, -26], [1.5, 0], [2, 26]]) assert.ok(Math.abs(pitch(t) - want) < 0.3, t + ": " + pitch(t));
  assert.throws(() => inline({ tracks: { legL: { bend: 3 } } }), /bend/);
});

test("two bones reach a point and bend toward the pole", () => {
  const a = [0, 0, 0], its = pose.bent(a, [1, 0, 0], [2, 0, 0], [1, 1, 0], [0, 5, 0]);
  near(its.end, [1, 1, 0], 1e-3); assert.ok(Math.abs(Math.hypot(...its.middle) - 1) < 1e-4); assert.ok(Math.abs(Math.hypot(...minus(its.end, its.middle)) - 1) < 1e-4); assert.ok(its.middle[1] > its.middle[0]);
  near(unit(pose.bent(a, [1, 0, 0], [2, 0, 0], [0, 9, 0], [1, 0, 0]).end), [0, 1, 0]);
});

function glb({ joints = true, morph = false, strip = false, clip = true } = {}) {
  const chunks = [], views = [], accessors = [];
  let long = 0;
  const add = (data, type, kind, more = {}) => { const bytes = new Uint8Array(data.buffer, data.byteOffset, data.byteLength), wide = { SCALAR: 1, VEC2: 2, VEC3: 3, VEC4: 4, MAT4: 16 }[type]; chunks.push([long, bytes]); views.push({ buffer: 0, byteOffset: long, byteLength: bytes.length }); long += (bytes.length + 3) & ~3; return accessors.push({ bufferView: views.length - 1, componentType: kind, count: data.length / wide, type, ...more }) - 1; };
  const positions = new Float32Array([-0.5, 0, 0, 0.5, 0, 0, 0.5, 2, 0, -0.5, 2, 0]), attributes = { POSITION: add(positions, "VEC3", 5126), NORMAL: add(new Int8Array([0, 0, 127, 0, 0, 127, 0, 0, 127, 0, 0, 127]), "VEC3", 5120, { normalized: true }), TEXCOORD_0: add(new Uint16Array([0, 65535, 65535, 65535, 65535, 0, 0, 0]), "VEC2", 5123, { normalized: true }) };
  if (joints) { attributes.JOINTS_0 = add(new Uint8Array([0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0]), "VEC4", 5121); attributes.WEIGHTS_0 = add(new Uint8Array([255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0]), "VEC4", 5121, { normalized: true }); }
  const primitive = { attributes, indices: strip ? add(new Uint16Array([0, 1, 3, 2]), "SCALAR", 5123) : add(new Uint16Array([0, 1, 2, 0, 2, 3]), "SCALAR", 5123), material: 0 };
  if (strip) primitive.mode = 5;
  if (morph) { const seats = new Uint16Array([2]), by = new Float32Array([0, 1, 0]), first = add(seats, "SCALAR", 5123), second = add(by, "VEC3", 5126); accessors.push({ componentType: 5126, count: 4, type: "VEC3", sparse: { count: 1, indices: { bufferView: accessors[first].bufferView, componentType: 5123 }, values: { bufferView: accessors[second].bufferView } } }); primitive.targets = [{ POSITION: accessors.length - 1 }]; }
  const json = { asset: { version: "2.0" }, scene: 0, scenes: [{ nodes: [0, 1] }], meshes: [{ name: "flag", primitives: [primitive], ...(morph ? { extras: { targetNames: ["Smile"] } } : {}) }], materials: [{ name: "Cloth", doubleSided: true, alphaMode: "MASK", pbrMetallicRoughness: { baseColorFactor: [0.5, 1, 1, 1], baseColorTexture: { index: 0 } } }], textures: [{ source: 0 }], nodes: [{ name: "flag", mesh: 0, ...(joints ? { skin: 0 } : { scale: [2, 2, 2] }) }, { name: "Root", children: [2], translation: [0, 0, 0] }, { name: "Top", translation: [0, 1, 0] }] };
  chunks.push([long, new Uint8Array([1, 2, 3, 4])]); views.push({ buffer: 0, byteOffset: long, byteLength: 4 }); long += 4; json.images = [{ bufferView: views.length - 1, mimeType: "image/png" }];
  if (joints) { const inverse = new Float32Array(32); for (const k of [0, 5, 10, 15, 16, 21, 26, 31]) inverse[k] = 1; inverse[16 + 13] = -1; json.skins = [{ joints: [1, 2], inverseBindMatrices: add(inverse, "MAT4", 5126) }]; }
  if (joints && clip) { const at = add(new Float32Array([0, 1]), "SCALAR", 5126), values = add(new Float32Array([0, 0, 0, 1, 0, 0, Math.SQRT1_2, Math.SQRT1_2]), "VEC4", 5126); json.animations = [{ name: "Bend", channels: [{ sampler: 0, target: { node: 2, path: "rotation" } }], samplers: [{ input: at, output: values }] }]; }
  json.accessors = accessors; json.bufferViews = views; json.buffers = [{ byteLength: long }];
  let text = JSON.stringify(json); while (text.length % 4) text += " ";
  const out = new Uint8Array(28 + text.length + long), view = new DataView(out.buffer);
  view.setUint32(0, 0x46546c67, true); view.setUint32(4, 2, true); view.setUint32(8, out.length, true); view.setUint32(12, text.length, true); view.setUint32(16, 0x4e4f534a, true); out.set(new TextEncoder().encode(text), 20); view.setUint32(20 + text.length, long, true); view.setUint32(24 + text.length, 0x004e4942, true);
  for (const [at, bytes] of chunks) out.set(bytes, 28 + text.length + at);
  return out;
}
function packedGlb(json, chunks, long) {
  let text = JSON.stringify(json); while (text.length % 4) text += " ";
  const out = new Uint8Array(28 + text.length + long), view = new DataView(out.buffer);
  [0x46546c67, 2, out.length, text.length, 0x4e4f534a].forEach((word, k) => view.setUint32(4 * k, word, true)); out.set(new TextEncoder().encode(text), 20); view.setUint32(20 + text.length, long, true); view.setUint32(24 + text.length, 0x004e4942, true);
  for (const [at, bytes] of chunks) out.set(bytes, 28 + text.length + at);
  return out;
}
function bare(json) { let text = JSON.stringify(json); while (text.length % 4) text += " "; const out = new Uint8Array(20 + text.length), view = new DataView(out.buffer); [0x46546c67, 2, out.length, text.length, 0x4e4f534a].forEach((word, k) => view.setUint32(4 * k, word, true)); out.set(new TextEncoder().encode(text), 20); return out; }
const stock = { "cdn/flag.glb": glb(), "cdn/still.glb": glb({ joints: false, strip: true }), "cdn/face.glb": glb({ joints: false, morph: true }), "cdn/broken.glb": new Uint8Array(40), "cdn/empty.glb": bare({ asset: { version: "2.0" }, scene: 0, scenes: [{ nodes: [0] }], nodes: [{}] }), "cdn/clip-empty-loop.glb": bare({ asset: { version: "2.0" }, nodes: [{}] }) };
models.fetching.bytes = async (address) => stock[address];

const ended = [], world = { columns: { drawnFeet: new Float64Array(300), drawnTurn: new Float64Array(400), size: new Float64Array(300).fill(1) }, rows: new Map(), row: (id) => world.rows.get(id) ?? null, clipEnded: (row, channel) => ended.push(row.id + "." + channel), now: () => 0 };
for (let k = 0; k < 100; k++) world.columns.drawnTurn[4 * k + 3] = 1;
Object.assign(desk, { world, site: { media: (name) => (stock[name] ? name : null), assets: {} }, kit: {} });
main.look({ x: 0, y: 1, z: 6 }, { x: 0, y: 0, z: 0, w: 1 }, { wide: 640, high: 360 }); main.place = "main";
const stage = models.install(desk.kit);
let num = 1;
const batch = (more) => rowsPart.onBatch({ tick: ++desk.tick, spawned: [], destroyed: [], changed: [], moved: [], ...more });
function row(id, data, parent = null, feet = [0, 0, 0]) { const its = { num: num++, id, kind: "object", place: "main", parent, children: [], data, alive: true }; parent?.children.push(its); world.columns.drawnFeet.set(feet, 3 * its.num); world.rows.set(id, its); batch({ spawned: [its] }); return its; }
const change = (its, path, value) => { const parts = path.split("."); let at = its.data; for (const key of parts.slice(0, -1)) at = at[key] ??= {}; if (value === undefined) delete at[parts.at(-1)]; else at[parts.at(-1)] = value; batch({ changed: [{ row: its, path, value }] }); };
const frame = (dt = 1 / 60) => { desk.frame++; desk.dt = dt; desk.time += dt; settlePrograms(() => {}); rowsPart.placeRows(); stage.before(dt, 1, new Budget(1000)); stage.compute(); };
const settled = async () => { for (let k = 0; k < 12; k++) { await new Promise((done) => setTimeout(done, 1)); frame(); } };
const shownOf = (its) => rowsPart.shown[its.num], at7 = new Float64Array(7), socket = (its, name) => { assert.ok(models.socket(shownOf(its), name, at7), name); return [...at7]; };

test("a rigged file is drawn, moved by its clip and followed by what hangs on it", async () => {
  const heard = [], stop = models.onModel((its) => heard.push(its.id)), flag = row("flag", { model: "/cdn/flag.glb" }, null, [3, 0, 0]), lamp = row("lamp", { attachment: { bone: "Top" }, model: "cdn/still.glb" }, flag, [0, 0.5, 0]);
  near(shownOf(lamp).matrix.elements.slice(12, 15), [3, 0.5, 0]);
  await settled();
  assert.deepEqual(faults, []); assert.deepEqual(heard.sort(), ["flag", "lamp"]); stop();
  assert.deepEqual(models.boneNames(shownOf(flag)), ["flag", "Root", "Top"]); assert.deepEqual(models.clipNames(shownOf(flag)), ["Bend"]); assert.equal(models.clipLength(shownOf(flag), "bend"), 1);
  near(shownOf(flag).box().max, [0.5, 2, 0]); near(shownOf(lamp).matrix.elements.slice(12, 15), [3, 1.5, 0]);
  near(models.posed(shownOf(flag)).positions, [-0.5, 0, 0, 0.5, 0, 0, 0.5, 2, 0, -0.5, 2, 0]);
  change(flag, "anim.main", { clip: "Bend", loop: "once", clampWhenFinished: true });
  for (let k = 0; k < 70; k++) frame();
  assert.deepEqual(ended, ["flag.main"]);
  near(models.posed(shownOf(flag)).positions, [-0.5, 0, 0, 0.5, 0, 0, -1, 1.5, 0, -1, 0.5, 0], 2e-3);
  near(shownOf(lamp).matrix.elements.slice(12, 15), [2.5, 1, 0], 2e-3); near(socket(flag, "top").slice(0, 3), [3, 1, 0]);
  const list = models.skeleton(shownOf(flag)); assert.equal(list.bones[2].parent, "Root"); near(list[2].feet, [3, 1, 0]);
  const awake = pose.rigCounts().awake; assert.equal(awake, 0, "a body at rest is not visited");
  world.columns.drawnFeet[3 * flag.num] = 5; batch({ moved: [flag] }); frame(); near(shownOf(lamp).matrix.elements.slice(12, 15), [4.5, 1, 0], 2e-3);
  const many = ordered.length; batch({ destroyed: [lamp] }); flag.children.length = 0; lamp.alive = false; batch({ destroyed: [flag] }); assert.ok(ordered.length < many); assert.equal(pose.rigs.size, 0);
});

test("a page that draws nothing learns the paces from the bytes alone", async () => {
  const body = human(), nodes = body.names.map((name, i) => ({ name, translation: [...body.feet.slice(3 * i, 3 * i + 3)], children: body.names.flatMap((_, k) => (body.parent[k] === i ? [k] : [])) })), chunks = [], views = [], accessors = [];
  let long = 0;
  const add = (data, type) => { const bytes = new Uint8Array(data.buffer, data.byteOffset, data.byteLength); chunks.push([long, bytes]); views.push({ buffer: 0, byteOffset: long, byteLength: bytes.length }); long += bytes.length; return accessors.push({ bufferView: views.length - 1, componentType: 5126, type, count: data.length / { SCALAR: 1, VEC4: 4 }[type] }) - 1; };
  const file = (name) => { const its = treading(body), samplers = its.tracks.map(({ times, values }) => ({ input: add(times, "SCALAR"), output: add(values, "VEC4") })); return packedGlb({ asset: { version: "2.0" }, scene: 0, scenes: [{ nodes: [0] }], nodes, animations: [{ name, samplers, channels: its.tracks.map(({ at }, sampler) => ({ sampler, target: { node: at, path: "rotation" } })) }], accessors, bufferViews: views, buffers: [{ byteLength: long }] }, chunks, long); };
  const known = [];
  world.gaitKnown = (name, gait) => known.push([name, Object.keys(gait).length]);
  stock["cdn/walker.glb"] = file("Armature|Walking"); stock["cdn/clip-stroll-loop.glb"] = stock["cdn/clip-sprint-loop.glb"] = stock["cdn/walker.glb"];
  assert.equal(models.gaitOf("/cdn/walker.glb"), null); await new Promise((done) => setTimeout(done, 5));
  models.gaitOf("cdn/walker.glb", ["/cdn/clip-stroll-loop.glb"]); await new Promise((done) => setTimeout(done, 5));
  const gait = models.gaitOf("cdn/walker.glb", ["/cdn/clip-stroll-loop.glb"]);
  assert.deepEqual(Object.keys(gait).sort(), ["/cdn/clip-stroll-loop.glb", "Armature|Walking", "Sprint", "Walk"]); for (const pace of Object.values(gait)) assert.ok(Math.abs(pace - 1) < 0.03, pace);
  assert.equal(models.gaitOf("cdn/walker.glb"), gait); assert.equal(known.length, 4); assert.ok(Math.abs((await models.gaitIn(stock["cdn/walker.glb"])).Walk - 1) < 0.03); assert.equal(models.gaitOf("cdn/broken.glb"), null);
  delete world.gaitKnown;
});

test("many rows of one model share its mesh and look", async () => {
  const list = Array.from({ length: 5 }, (_, k) => row("still " + k, { model: "cdn/still.glb" }, null, [k, 0, 0]));
  await settled();
  assert.equal(ordered.filter((its) => its.count === 5).length, 1);
  assert.equal(models.boneNames(shownOf(list[0])).length, 0);
  near(shownOf(list[0]).box().max, [1, 4, 0]); assert.equal(rowsPart.shown[list[0].num].parts.get("model").triangles().indices.length, 6);
  change(list[0], "material", { color: "#ff0000" }); assert.equal(ordered.filter((its) => its.count === 4 || its.count === 5).length, 1);
  change(list[1], "layout", { box: { min: { y: 0 }, max: { y: 2 } } }); near(shownOf(list[1]).box().max, [0.5, 2, 0]);
  near(rowsPart.shown[list[1].num].parts.get("model").triangles({ source: true }).positions.slice(6, 9), [1, 4, 0]);
  for (const its of list) { its.alive = false; batch({ destroyed: [its] }); }
});

test("a file that cannot be read and names that are not there are told", async () => {
  faults.length = 0;
  const broken = row("broken", { model: "cdn/broken.glb" }), none = row("none", { model: "cdn/none.glb" }), empty = row("empty", { model: "cdn/empty.glb" }), still2 = row("walker", { model: "cdn/flag.glb", anim: { main: { clip: "cdn/clip-empty-loop.glb", loop: true } } }), still = row("odd", { model: { id: "cdn/still.glb", materials: { Brass: { color: "red" } } } });
  const warned = [], { warn } = console;
  console.warn = (words) => warned.push(words);
  await settled(); await settled();
  console.warn = warn;
  assert.equal(warned.filter((words) => /empty\.glb' is not drawn/.test(words)).length, 1); assert.equal(warned.filter((words) => /clip-empty-loop\.glb' is an empty stand-in/.test(words)).length, 1);
  const text = faults.map((fault) => fault.message).join("\n");
  assert.match(text, /broken\.glb' is not drawn: it is no \.glb/); assert.doesNotMatch(text, /empty/); assert.match(text, /none\.glb' is not drawn: it is not on this site/); assert.match(text, /no material 'Brass'; it has Cloth/);
  for (const its of [broken, none, still, empty, still2]) { its.alive = false; batch({ destroyed: [its] }); }
  faults.length = 0;
});

test("a shape key moves the points it names", async () => {
  const face = row("face", { model: "cdn/face.glb", morph: { Smile: 0.5 } });
  await settled();
  assert.deepEqual(faults, []); assert.deepEqual(models.morphNames(shownOf(face)), ["Smile"]);
  const { shaped } = shownOf(face).parts.get("model"); near(shaped.positions.slice(6, 9), [1, 5, 0]); near(shaped.positions.slice(0, 3), [-1, 0, 0]);
  change(face, "morph.Smile", 0); frame(); near(shaped.positions.slice(6, 9), [1, 4, 0]);
  face.alive = false; batch({ destroyed: [face] });
});

test("a scripted body turns, reaches and springs by its own bones", () => {
  const facts = { positions: new Float32Array([0, 0, 0, 0, 1, 0, 0, 2, 0]), joints: new Uint8Array([0, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0]), weights: new Float32Array([1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0]), indices: new Uint32Array([0, 1, 2]), box: { min: [0, 0, 0], max: [0, 2, 0] }, bones: { hips: { pivot: [0, 0, 0] }, arm: { parent: "hips", pivot: [0, 1, 0] }, hand: { parent: "arm", pivot: [0, 2, 0] } } };
  const its = row("doll", { anim: { walk: { clip: { duration: 1, loop: true, tracks: { arm: { roll: [90, 90] } } }, loop: true } } }), rig = pose.bodyOf(shownOf(its), facts);
  frame(); near(models.posed(shownOf(its)).positions, [0, 0, 0, 0, 1, 0, -1, 1, 0], 2e-3); assert.equal(rig.offset % 3, 0);
  change(its, "anim.walk", undefined); for (let k = 0; k < 30; k++) frame(); near(models.posed(shownOf(its)).positions.slice(6), [0, 2, 0], 2e-3);
  change(its, "bones", { arm: { pitch: 90 } }); frame(); near(models.posed(shownOf(its)).positions.slice(6), [0, 1, 1], 2e-3);
  const skin = models.posed(shownOf(its)); assert.equal(skin.boneAt(0), "hips"); assert.equal(skin.boneAt(5), null); assert.equal(models.posed(shownOf(its), { positions: null }).boneAt(0), "hips");
  facts.weights.set([0.4, 0.6], 0); facts.joints.set([0, 2], 0); assert.equal(skin.boneAt(0), "hand"); facts.weights.set([1, 0], 0); facts.joints.set([0, 0], 0);
  change(its, "bones", { hand: { reach: { x: 1.2, y: 0.6, z: 0, }, ground: 0 } }); for (let k = 0; k < 30; k++) frame(); near(socket(its, "hand").slice(0, 3), [1.2, 0.6, 0], 5e-3);
  change(its, "bones", { hand: { reach: null } }); for (let k = 0; k < 30; k++) frame(); near(socket(its, "hand").slice(0, 3), [0, 2, 0], 2e-3); assert.equal(pose.rigCounts().awake, 0);
  change(its, "jiggle", { bones: ["arm"], bounce: 0.8 }); for (let k = 0; k < 200; k++) frame();
  for (let k = 0; k < 6; k++) { world.columns.drawnFeet[3 * its.num] += 0.1; batch({ moved: [its] }); rig.place(); frame(); }
  assert.ok(socket(its, "hand")[0] < world.columns.drawnFeet[3 * its.num] - 0.02, "the arm lags behind"); for (let k = 0; k < 900; k++) frame(); near(socket(its, "hand").slice(0, 3), [world.columns.drawnFeet[3 * its.num], 2, 0], 1e-2);
  rig.drop(); its.alive = false; batch({ destroyed: [its] }); assert.deepEqual(faults, []);
});

test("a hand of a standing person holds a point and feet stand on a step", () => {
  const body = human({ style: "unreal", ahead: -1 }), entries = { nodes: Uint16Array.from({ length: body.count }, (_, i) => i), inverse: Float32Array.from({ length: 12 * body.count }, (_, i) => (i % 12 === 0 || i % 12 === 5 || i % 12 === 10 ? 1 : 0)) }, its = row("guard", { physics: "character", bones: { RightHand: { reach: { to: { x: 0.35, y: 1.3, z: -0.3 }, pole: { x: 1, y: 0, z: 0 } } } } });
  const rig = new pose.Rig(shownOf(its), body, entries);
  for (let k = 0; k < 30; k++) frame();
  near(socket(its, "RightHand").slice(0, 3), [0.35, 1.3, -0.3], 5e-3);
  const before = socket(its, "LeftFoot")[1];
  desk.kit.physics = { raycast: (place, from) => ({ position: { x: from.x, y: from.x < 0 ? 0.2 : 0, z: from.z } }) };
  for (let k = 0; k < 90; k++) frame();
  assert.ok(Math.abs(socket(its, "LeftFoot")[1] - before - 0.2) < 0.01, "left foot " + (socket(its, "LeftFoot")[1] - before)); near([socket(its, "RightFoot")[1]], [before], 5e-3);
  change(its, "bones", { LeftFoot: { ground: 0 } }); for (let k = 0; k < 90; k++) frame(); near([socket(its, "LeftFoot")[1]], [before], 5e-3);
  delete desk.kit.physics; rig.drop(); its.alive = false; batch({ destroyed: [its] }); assert.deepEqual(faults, []);
});

test("a garment follows the rig that wears it, and a limp body takes the turns physics gives", async () => {
  const wearer = row("wearer", { model: "cdn/flag.glb", anim: { main: { clip: "Bend", loop: "once", clampWhenFinished: true } } }, null, [2, 0, 0]), cape = row("cape", { model: "cdn/flag.glb", attachment: { skin: true } }, wearer, [0, 7, 0]);
  await settled(); for (let k = 0; k < 70; k++) frame();
  assert.ok(pose.rigs.get(shownOf(cape)).leader === pose.rigs.get(shownOf(wearer)));
  const points = models.posed(shownOf(wearer)).positions, worn = pose.rigs.get(shownOf(cape)); near(points.slice(6, 9), [-1, 1.5, 0], 2e-3); near(worn.world, pose.rigs.get(shownOf(wearer)).world, 1e-5); near(worn.toPlace.elements.slice(12, 15), [2, 0, 0]);
  cape.alive = false; batch({ destroyed: [cape] }); wearer.children.length = 0; change(wearer, "anim", {});
  for (let k = 0; k < 40; k++) frame();
  desk.kit.physics = { ragdoll: () => ({ blend: 1, settled: false, serial: 1, bones: [{ name: "Root", feet: [2, 0.5, 0], turn: [0, 0, 0, 1] }, { name: "Top", feet: [2, 1.5, 0], turn: [0, 0, -Math.SQRT1_2, Math.SQRT1_2] }] }) };
  change(wearer, "ragdoll", {}); for (let k = 0; k < 4; k++) frame();
  near(models.posed(shownOf(wearer)).positions.slice(6, 12), [1, 1, 0, 1, 2, 0], 2e-3);
  delete desk.kit.physics; change(wearer, "ragdoll", null); for (let k = 0; k < 40; k++) frame(); near(models.posed(shownOf(wearer)).positions.slice(6, 9), [0.5, 2, 0], 2e-3);
  wearer.alive = false; batch({ destroyed: [wearer] }); assert.deepEqual(faults, []);
});

const packed = "/data/workspace/assets/Inside__FillingCabinet3.cluster.glb";
test("a packed file gives whole triangles and its pictures", { skip: !existsSync(packed) }, async () => {
  stock["cdn/cabinet.glb"] = new Uint8Array(readFileSync(packed));
  const its = row("cabinet", { model: "cdn/cabinet.glb", material: { outline: { color: "#000000", width: 0.02 } } });
  for (let k = 0; k < 20 && !models.modelOf("cdn/cabinet.glb").ready; k++) await settled();
  assert.deepEqual(faults, []);
  const { positions, indices } = shownOf(its).parts.get("model").triangles(), { min, max } = shownOf(its).box();
  assert.ok(indices.length > 30 && indices.every((at) => at < positions.length / 3)); assert.ok(positions.every(Number.isFinite)); assert.ok(max.every((v, k) => v > min[k] && v - min[k] < 100), min + " " + max);
  its.alive = false; batch({ destroyed: [its] });
});

test("a wisp is a small built figure", () => {
  const its = row("wisp", { wisp: { color: "#ffaa33", size: 0.6 } });
  frame(); near([shownOf(its).box().max[1]], [0.6]); change(its, "wisp.state", "sleeping"); frame();
  its.alive = false; batch({ destroyed: [its] }); assert.deepEqual(faults, []);
});

test("a wisp opens its mouth, throws embers, wears its style and is told about words it does not know", async () => {
  const { Wisp } = await import("./wisps.mjs"), its = row("singer", { wisp: { color: "#ffaa33", state: "weaving", mouth: 0 } });
  frame();
  const wisp = shownOf(its).parts.get("wisp");
  assert.ok(wisp instanceof Wisp); assert.equal(wisp.size, 0.8); assert.equal(wisp.lips, "smile"); assert.ok(wisp.count > 60);
  change(its, "wisp.mouth", 0.4); wisp.live(); assert.equal(wisp.lips, "small"); change(its, "wisp.mouth", 1); wisp.live(); assert.equal(wisp.lips, "tall");
  let most = 0; for (let k = 0; k < 40; k++) { desk.time += 0.1; wisp.live(); most = Math.max(most, wisp.sparks); } assert.ok(most > 0, "embers rise");
  change(its, "wisp.state", "sleeping"); wisp.live(); assert.equal(wisp.lips, "shut"); assert.equal(wisp.sparks, 0);
  const tops = (style) => { change(its, "wisp", { state: "idle", burnStyle: style, seed: 4 }); const now = shownOf(its).parts.get("wisp"); now.live(); return Array.from(now.cells.subarray(0, 9 * now.count)).join(); }, seen = ["calm", "crackle", "pulse", "wave"].map(tops); assert.equal(new Set(seen).size, 4);
  assert.equal(tops("calm"), seen[0], "a seed gives the same flame");
  assert.deepEqual(faults, []); change(its, "wisp", { state: "burning" }); assert.match(faults.at(-1).message, /a wisp's state is unlit, idle/); faults.length = 0;
  its.alive = false; batch({ destroyed: [its] });
});

const real = "/data/workspace/tmp/bevy-scratch/rigged/npc-skinned.glb";
test("a person from a real file is read whole", { skip: !existsSync(real) }, async () => {
  stock["cdn/person.glb"] = new Uint8Array(readFileSync(real));
  const its = row("person", { model: { id: "cdn/person.glb", forward: "+z" } });
  await settled();
  assert.deepEqual(faults, []);
  const rig = pose.rigs.get(shownOf(its)); assert.ok(rig.skeleton.isHuman, rig.skeleton.means.join()); near(rig.skeleton.ahead, [0, 0, 1], 0.2);
  assert.ok(Math.abs(shownOf(its).box().max[1] - 1.1514) < 0.02, "high: " + shownOf(its).box().max[1]);
  its.alive = false; batch({ destroyed: [its] });
});

test("a pose is written per bone, a hand bends as a wrist does, and shape keys go by number and down to what is worn", async () => {
  faults.length = 0;
  const facts = { positions: new Float32Array([0, 0, 0, 0, 1, 0, 0, 2, 0]), joints: new Uint8Array([0, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0]), weights: new Float32Array([1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0]), indices: new Uint32Array([0, 1, 2]), bones: { hips: { pivot: [0, 0, 0] }, arm: { parent: "hips", pivot: [0, 1, 0] }, hand: { parent: "arm", pivot: [0, 2, 0] } } };
  const its = row("posed", { bones: { arm: { pitch: 90, yaw: 90, x: 0.5 }, wing: { pitch: 3 } } }), body = pose.bodyOf(shownOf(its), facts); frame();
  const way = clips.turnBy(turnXYZ(90, 90, 0), 0, 0, 1, 0, [0, 0, 0]); near(models.posed(shownOf(its)).positions.slice(3, 6), [0.5, 1, 0]); near(models.posed(shownOf(its)).positions.slice(6, 9), [0.5 + way[0], 1 + way[1], way[2]]); assert.deepEqual(faults, [], "a bone that is not there is passed over"); body.drop();
  const man = row("man", {}), skeleton = human(), rig = new pose.Rig(shownOf(man), skeleton, { nodes: new Uint16Array(1), inverse: new Float32Array([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0]) }), hand = skeleton.find("LeftHand"), fore = skeleton.find("LeftForeArm"), goal = [0.45, 1.45, 0.1];
  rig.locate(); rig.reach(hand, { spot: goal, turn: turnXYZ(0, 0, 170) }, 1); near(rig.spot(hand), goal, 2e-3);
  const line = unit(minus(rig.spot(hand), rig.spot(fore))), own = clips.turnBy(rig.whole, 4 * hand, 1, 0, 0, [0, 0, 0]), bend = (Math.acos(line[0] * own[0] + line[1] * own[1] + line[2] * own[2]) * 180) / Math.PI; assert.ok(bend < 75.5, "the wrist bends " + bend); rig.drop();
  const face = row("face2", { model: "cdn/face.glb", morph: { 0: 0.5 } }), mask = row("mask", { model: "cdn/face.glb", attachment: { bone: "flag" } }, face); await settled(); frame();
  const key = (one) => shownOf(one).parts.get("model").shaped?.positions[7]; near([key(face), key(mask)], [5, 5]); change(mask, "morph", { Smile: 0 }); frame(); near([key(mask)], [4]);
  const post = row("post", { primitive: { sockets: { tip: { position: { x: 0, y: 2, z: 0 }, direction: [1, 0, 0] }, foot: [0, 0.5, 0] } } }, null, [1, 0, 0]); near(socket(post, "foot").slice(0, 3), [1, 0.5, 0]); near(clips.turnBy(socket(post, "tip"), 3, 0, 0, -1, [0, 0, 0]), [1, 0, 0]);
  for (const one of [its, man, mask, face, post]) { one.alive = false; batch({ destroyed: [one] }); }
});

test("physical, toon, phong, lambert and matcap materials and a shadow taken from elsewhere are woven", async () => {
  faults.length = 0;
  const THREE = await import("./three.mjs"), { takeOver, scriptedKind } = await import("./dress.mjs"), { layoutOf } = await import("./weave.mjs"), { TSL } = THREE, { allPrograms } = await import("./gpu.mjs"), words = [], picture = new THREE.Texture();
  const physical = { coat: { clearcoat: 1, clearcoatRoughness: 0.2 }, sheen: { sheen: 1, sheenColor: new THREE.Color(1, 0, 0) }, film: { iridescenceNode: TSL.float(1) }, brushed: { anisotropy: 0.7, anisotropyRotation: 1 }, clear: { transmission: 1, thickness: 0.2, dispersion: 2, attenuationDistance: 1 }, all: { clearcoatNode: TSL.float(1), sheenNode: TSL.vec3(1), iridescence: 1, anisotropyNode: TSL.vec2(1, 0), transmissionNode: TSL.float(1), specularColorNode: TSL.vec3(1), ior: 1.33 }, mapped: { clearcoat: 1, clearcoatMap: picture, clearcoatNormalMap: picture, roughnessMap: picture, bumpMap: picture, lightMap: picture } };
  const makes = { ...Object.fromEntries(Object.entries(physical).map(([name, given]) => [name, () => Object.assign(new THREE.MeshPhysicalNodeMaterial(), given)])), flesh: () => Object.assign(new THREE.MeshSSSNodeMaterial(), { thicknessColorNode: TSL.vec3(1, 0.2, 0.1) }), toon: () => new THREE.MeshToonNodeMaterial(), phong: () => new THREE.MeshPhongNodeMaterial(), lambert: () => new THREE.MeshLambertNodeMaterial(), matcap: () => new THREE.MeshMatcapNodeMaterial(), moved: () => Object.assign(new THREE.MeshStandardNodeMaterial(), { receivedShadowPositionNode: TSL.positionWorld.add(TSL.vec3(0, 1, 0)), castShadowPositionNode: TSL.positionLocal.mul(2), maskShadowNode: TSL.positionLocal.y.greaterThan(0) }) };
  for (const name in makes) { const { kind } = scriptedKind({ default: makes[name] }, name + ".js", {}, { side: "front" }); if (["clear", "all"].includes(name)) { assert.equal(kind.phase, "glass"); assert.ok(kind.shades && kind.write); } for (const variant of ["main", "shade"]) kind.entry(layoutOf([["position", "float32x3"], ["normal", "snorm16x4"], ["uv", "float32x2"]]), variant, false, null); }
  assert.deepEqual(faults, []);
  for (const program of allPrograms().values()) words.push([program.where, program.words]);
  for (const name of Object.keys(makes)) assert.ok(words.some(([where]) => where.startsWith(name + ".js")), name);
  const checker = process.env.WGSL_CHECK ?? "/data/workspace/tmp/bevy-scratch/draw6/wgsl-check";
  if (!existsSync(checker)) return;
  const { mkdtempSync, writeFileSync, rmSync } = await import("node:fs"), { tmpdir } = await import("node:os"), { execFileSync } = await import("node:child_process"), folder = mkdtempSync(tmpdir() + "/models-");
  words.forEach(([where, text], k) => writeFileSync(folder + "/" + k + "-" + where.replace(/\W+/g, "-") + ".wgsl", text));
  let said = ""; try { said = execFileSync(checker, [folder], { encoding: "utf8" }); } catch (error) { said = String(error.stdout) + error.stderr; }
  assert.match(said, /WRONG 0/, said.slice(0, 3000)); rmSync(folder, { recursive: true });
});
