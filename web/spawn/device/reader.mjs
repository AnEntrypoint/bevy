const EVERY_MS = 200;

const slides = (said) => Number(said.max) > Number(said.min ?? 0);
const words = (...parts) => parts.filter((part) => part !== undefined && part !== null && part !== "").join(", ");

export function makeReader(things, faulted, doc = globalThis.document) {
  let holder = null, at = -Infinity;
  const rows = new Map();
  const set = (node, name, value) => { if (node.getAttribute(name) !== value) { if (value === null) node.removeAttribute(name); else node.setAttribute(name, value); } };

  function make(thing, kind) {
    if (holder === null) {
      holder = doc.createElement("div");
      holder.id = "spawn-reader";
      (doc.getElementById("spawn-shell") ?? doc.body).append(holder);
    }
    const node = doc.createElement(kind === "slider" ? "input" : "p");
    if (kind === "slider") {
      node.type = "range";
      node.addEventListener("input", () => {
        try {
          const said = thing.screenReader;
          if (said) said.value = Number(node.value);
        } catch (error) { faulted(error); }
      });
    }
    holder.append(node);
    return { node, kind };
  }

  function tell(row, thing, said) {
    const { node } = row, label = String(said.label ?? thing.text ?? "");
    set(node, "aria-live", said.live ? (said.live === "assertive" ? "assertive" : "polite") : null);
    if (row.kind === "slider") {
      set(node, "aria-label", label);
      for (const [name, value] of [["min", said.min ?? 0], ["max", said.max], ["step", said.step || "any"]]) set(node, name, String(value));
      set(node, "aria-valuetext", said.valuetext ? String(said.valuetext) : null);
      const value = String(said.value ?? said.min ?? 0);
      if (node.value !== value) node.value = value;
      return;
    }
    set(node, "aria-current", said.selected ? "true" : null);
    const text = words(label, said.valuetext || said.value);
    if (node.textContent !== text) node.textContent = text;
  }

  return {
    settle(now) {
      if (now - at < EVERY_MS) return;
      at = now;
      const seen = new Set();
      for (const thing of things()) {
        const said = thing.screenReader;
        if (said === null || typeof said !== "object") continue;
        const kind = slides(said) ? "slider" : "text";
        let row = rows.get(thing);
        if (row !== undefined && row.kind !== kind) { row.node.remove(); row = undefined; }
        if (row === undefined) rows.set(thing, (row = make(thing, kind)));
        seen.add(thing);
        tell(row, thing, said);
      }
      for (const [thing, row] of rows) if (!seen.has(thing)) { row.node.remove(); rows.delete(thing); }
    },
  };
}
