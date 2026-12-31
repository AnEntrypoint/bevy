const CAME = "spawn-crossed", OPEN = "spawn-open:";

export function queryOf(search) {
  const { linkQuery, [CAME]: came, ...rest } = Object.fromEntries(new URLSearchParams(search));
  return { ...rest, ...Object.fromEntries(new URLSearchParams(linkQuery ?? "")) };
}

export function arrives(win) {
  const url = new URL(win.location.href);
  if (!url.searchParams.has(CAME)) return;
  url.searchParams.delete(CAME);
  win.history.replaceState({ ...win.history.state, [CAME]: true }, "", url.href);
}

export function endedBefore(win) {
  let left = false;
  try {
    const key = OPEN + win.location.pathname, store = win.sessionStorage;
    left = store.getItem(key) !== null;
    store.setItem(key, "1");
    win.addEventListener("pagehide", () => store.removeItem(key));
    win.addEventListener("pageshow", () => store.setItem(key, "1"));
  } catch { left = false; }
  return (win.matchMedia?.("(pointer: coarse)").matches ?? false) && (left || win.document?.wasDiscarded === true);
}

export function makeTravel({ win, portals, away }) {
  let going = false;
  win.addEventListener?.("pageshow", () => { going = false; });
  function addressOf(name) {
    const map = portals() ?? {};
    if (!Object.hasOwn(map, name) || typeof map[name] !== "string") return null;
    try {
      const url = new URL(map[name], win.location.href);
      return /^https?:$/.test(url.protocol) ? url : null;
    } catch { return null; }
  }
  return {
    cross(name) {
      if (going) return null;
      const url = addressOf(String(name));
      if (url === null) { away(); return null; }
      url.searchParams.set(CAME, "1");
      going = true;
      win.location.assign(url.href);
      return null;
    },
    back() {
      if (going) return null;
      if (!win.history?.state?.[CAME] || win.history.length < 2) { away(); return null; }
      going = true;
      win.history.back();
      return null;
    },
  };
}
