const CUTS_IN_A_ROW = 8;
const REFUSALS = 2;
const MOST_PAUSE_MS = 15000;

const heldByBrowser = new WeakSet();

export const markAsHeld = (answer) => heldByBrowser.add(answer);

export class LostLine extends Error {}

const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

const plainTag = (headers) => headers.get('etag')?.replace(/^W\//, '').replace(/-(gzip|br|zstd)"$/, '"') ?? null;

const isSameFile = (before, now) => {
  const [changed, tag] = [before.get('last-modified'), plainTag(before)];
  if (changed && now.get('last-modified')) return changed === now.get('last-modified');
  return tag !== null && tag === plainTag(now);
};

const joined = ({ parts, length }) => {
  const whole = new Uint8Array(length);
  let at = 0;
  for (const part of parts) {
    whole.set(part, at);
    at += part.byteLength;
  }
  return whole;
};

async function collect(answer, held) {
  const reader = answer.body.getReader();
  try {
    for (let read = await reader.read(); !read.done; read = await reader.read()) {
      held.parts.push(read.value);
      held.length += read.value.byteLength;
    }
    held.whole = held.total === null || held.length >= held.total;
  } catch (error) {
    held.cut = error;
  }
  return held;
}

const heldOf = (answer) => ({ parts: [], length: 0, total: null, whole: false, cut: null, headers: answer.headers });

async function askRest(address, held, get) {
  const answer = await get(address, { headers: { Range: 'bytes=' + held.length + '-' }, cache: 'no-store' });
  const [, first, total] = /^bytes (\d+)-\d+\/(\d+)$/.exec(answer.headers.get('content-range') ?? '') ?? [];
  if (answer.status !== 206 || Number(first) !== held.length || !isSameFile(held.headers, answer.headers)) {
    await answer.body?.cancel();
    if (answer.status >= 500) throw new Error('the site answered ' + answer.status);
    return null;
  }
  Object.assign(held, { total: Number(total), cut: null });
  return collect(answer, held);
}

const isCheaperToResume = ([raw, packed] = [], held, startedOver) => startedOver || !raw || raw - held.length <= packed;

export async function compileWhole(address, { get, sizes = async () => ({}), retryMs = 1000, pause = wait, streaming = WebAssembly.compileStreaming, compile = WebAssembly.compile } = {}) {
  const name = new URL(address).pathname.split('/').pop();
  let held = null;
  let [cuts, most, refusals, startedOver, cache] = [0, 0, 0, false, 'default'];
  for (;;) {
    let lost = null;
    try {
      if (held?.length && isCheaperToResume((await sizes())[name], held, startedOver)) {
        held = await askRest(address, held, get);
        if (held === null) startedOver = true;
      } else {
        startedOver ||= held !== null;
        held = null;
        const answer = await get(address, { cache });
        if (!answer.ok) throw new Error('the site answered ' + answer.status);
        const copy = heldByBrowser.has(answer) ? null : collect(answer.clone(), heldOf(answer));
        try {
          return await streaming(answer);
        } catch (error) {
          held = await copy;
          if (!held) {
            cache = 'reload';
            throw error;
          }
        }
      }
      if (held?.whole) {
        try {
          return await compile(joined(held));
        } catch (error) {
          if (refusals === REFUSALS) throw Object.assign(error, { refused: true });
          [held, cache, refusals] = [null, 'reload', refusals + 1];
        }
      }
      if (held) lost = held.cut ?? new Error('the line was cut');
    } catch (error) {
      if (error.refused) throw error;
      lost = error;
    }
    if (lost === null) continue;
    const length = held?.length ?? 0;
    cuts = length > most ? 1 : cuts + 1;
    most = Math.max(most, length);
    if (cuts === CUTS_IN_A_ROW) throw new LostLine(name + ' did not come whole: ' + lost.message);
    await pause(Math.min(MOST_PAUSE_MS, retryMs * 2 ** (cuts - 1)));
  }
}

export async function importAgain(load, { retryMs = 1000, pause = wait } = {}) {
  for (let tries = 0; ; tries += 1) {
    try {
      return await load(tries === 0 ? '' : '?again=' + tries);
    } catch (error) {
      if (tries === CUTS_IN_A_ROW - 1) throw new LostLine(String(error?.message ?? error));
      await pause(Math.min(MOST_PAUSE_MS, retryMs * 2 ** tries));
    }
  }
}
