const QUICK_MS = 100;
const QUICK_FRAMES = 3;

export function paceDrawing(rest, { Adapter = globalThis.GPUAdapter, now = () => performance.now() } = {}) {
  if (!Adapter) return;
  let [unfinished, lastedMs, resting] = [0, Infinity, false];
  const settle = () => {
    const full = unfinished >= (lastedMs <= QUICK_MS ? QUICK_FRAMES : 1);
    if (full === resting) return;
    resting = full;
    rest(resting);
  };
  const watch = (queue) => {
    const submit = queue.submit;
    let marked = false;
    const mark = () => {
      marked = false;
      const began = now();
      unfinished += 1;
      settle();
      const finish = () => {
        unfinished -= 1;
        lastedMs = now() - began;
        settle();
      };
      queue.onSubmittedWorkDone().then(finish, finish);
    };
    queue.submit = (buffers) => {
      submit.call(queue, buffers);
      if (marked || resting) return;
      marked = true;
      queueMicrotask(mark);
    };
  };
  const requestDevice = Adapter.prototype.requestDevice;
  Adapter.prototype.requestDevice = async function (...args) {
    const device = await requestDevice.apply(this, args);
    watch(device.queue);
    return device;
  };
}
