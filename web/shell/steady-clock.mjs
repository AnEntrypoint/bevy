export function steady(fn, ms) {
  let last = -Infinity;
  const beat = () => {
    const now = performance.now();
    if (now - last < ms / 2) return;
    last = now;
    fn();
  };
  let stopFallback = () => {};
  const fallBack = () => {
    const id = setInterval(beat, ms);
    stopFallback = () => clearInterval(id);
  };
  let worker = null;
  try {
    const url = URL.createObjectURL(new Blob([`setInterval(() => postMessage(0), ${Number(ms)});`], { type: 'text/javascript' }));
    worker = new Worker(url);
    worker.onmessage = beat;
    worker.onerror = () => {
      worker.terminate();
      worker = null;
      fallBack();
    };
  } catch {
    fallBack();
  }
  return () => {
    worker?.terminate();
    stopFallback();
  };
}
