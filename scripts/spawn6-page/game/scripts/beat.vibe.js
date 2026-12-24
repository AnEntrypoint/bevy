import { s, stack, note } from '../../spawn6/builtin/vibe.mjs';
export const pattern = ({ setBpm }) => { setBpm(140); return stack(s('bd*4'), s('hh*8').gain(0.4), note('c3 e3 g3 b3').s('sawtooth').lpf(800)); };
