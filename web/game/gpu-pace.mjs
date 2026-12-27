const QUICK_MS = 100;
const QUICK_FRAMES = 3;
const CRAWL_MS = 1000;

export function paceDrawing(rest, { Adapter = globalThis.GPUAdapter, now = () => performance.now(), later = (run, ms) => setTimeout(run, ms) } = {}) {
  if (!Adapter) return;
  let [unfinished, lastedMs, resting, breathing] = [0, Infinity, false, false];
  const settle = () => {
    const full = breathing || unfinished >= (lastedMs <= QUICK_MS ? QUICK_FRAMES : 1);
    if (full === resting) return;
    resting = full;
    rest(resting);
  };
  const breathe = (ms) => {
    breathing = true;
    later(() => {
      breathing = false;
      settle();
    }, ms);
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
        if (lastedMs >= CRAWL_MS) breathe(lastedMs);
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
