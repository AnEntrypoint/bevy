import { sound } from "lib/sound";

export const schema = { move: "stick", jump: "button", throws: "button", look: "aim" };
export const starts = { jump: ["Space", "PadA"], throws: ["KeyE", "PadX"] };
const LEAP = 5;
let eye = null;
export function step(t, dt) {
  if (t.player !== me) return;
  const go = t.motion.move, w = t.walk, s = Math.sin(w.look.turn), c = Math.cos(w.look.turn);
  go.x = (w.move.right * c - w.move.forward * s) * 4;
  go.z = (-w.move.right * s - w.move.forward * c) * 4;
  t.rotation.y = w.look.turn;
  if (w.jump.pressed && !go.airborne) go.vy = LEAP;
  if (w.throws.pressed) {
    spawn({ crate: {}, at: [t.at.space, t.at.x - s, t.at.y + 1, t.at.z - c], velocity: [-s * 6, 3, -c * 6], "physics/body": {} });
    sound("knock.wav", t, { gain: .6 });
  }
  eye ??= spawn({ eyes: true, camera: 1.1, at: [1, 0, 0, 0], rotation: [0, 0, 0] });
  eye.at.space = t.at.space;
  eye.at.x = t.at.x + s * 6;
  eye.at.y = t.at.y + 3;
  eye.at.z = t.at.z + c * 6;
  eye.rotation.x = -.3 + w.look.tilt;
  eye.rotation.y = w.look.turn;
}
