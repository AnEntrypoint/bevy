export function setup({ ctx, out, params, on }) {
  const tone = ctx.createOscillator(), loud = ctx.createGain();
  let updates = 0, disposed = false;
  tone.frequency.value = params.hertz;
  loud.gain.value = 0.3;
  tone.connect(loud).connect(out);
  tone.start();
  return { update(next) { updates += 1; tone.frequency.value = next.hertz; }, readout: () => ({ hertz: tone.frequency.value, updates, state: ctx.state }), dispose() { disposed = true; tone.stop(); globalThis.toneDisposed = disposed; } };
}
