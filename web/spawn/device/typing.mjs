const low = (n) => n & 65535, high = (n) => n >>> 16;
const TAP_TRAVEL = 12, GIVEN_IN = 600;

export function makeTyping(boxes, faulted) {
  let field = null, box = null, text = "", lentAt = 0, start = 0, end = 0, leaving = false;
  const active = () => box !== null || lentAt !== 0;
  const asked = (t) => t.textInput;

  function build() {
    field = document.createElement("textarea");
    field.id = "spawn-typing";
    field.rows = 1;
    for (const [name, value] of [["autocomplete", "off"], ["spellcheck", "false"], ["aria-label", "Text"], ["wrap", "off"]]) field.setAttribute(name, value);
    field.style.cssText = "position:fixed;left:0;top:0;width:1px;height:16px;margin:0;padding:0;border:0;outline:0;resize:none;overflow:hidden;opacity:0;background:none;color:transparent;caret-color:transparent;font-size:16px;pointer-events:none;z-index:-1";
    field.tabIndex = -1;
    document.body.append(field);
    field.addEventListener("input", takes);
    document.addEventListener("selectionchange", chosen);
    field.addEventListener("select", chosen);
    field.addEventListener("keydown", (event) => {
      if (event.isComposing) return;
      if (event.key === "Escape") { event.preventDefault(); ends(true); }
      else if (event.key === "Enter" && !lines()) event.preventDefault();
    });
    field.addEventListener("blur", () => { if (!leaving && box !== null && document.hasFocus()) ends(true); });
    globalThis.addEventListener("focus", () => { if (box !== null) focus(); });
  }
  const lines = () => box !== null && (asked(box)?.rows ?? 1) > 1;
  const focus = () => { if (document.activeElement !== field) field.focus({ preventScroll: true }); };
  const leave = () => { leaving = true; field?.blur(); leaving = false; };

  function takes() {
    if (box === null) return;
    const said = lines() ? field.value : field.value.replace(/[\r\n]+/g, " ");
    if (said !== field.value) { const at = field.selectionStart; field.value = said; field.setSelectionRange(at, at); }
    if (said !== text) { text = said; box.text = said; }
    chosen();
  }
  function chosen() {
    const s = box === null ? undefined : asked(box);
    if (s === undefined || document.activeElement !== field) return;
    const a = field.selectionStart, z = field.selectionEnd, back = field.selectionDirection === "backward";
    if (a !== start || z !== end) { start = a; end = z; if (s.start !== a) s.start = a; if (s.end !== z) s.end = z; }
    if (s.backward !== back) s.backward = back;
  }
  function ends(quit) {
    const s = box === null ? undefined : asked(box);
    box = null; lentAt = 0;
    if (s !== undefined) { s.focused = false; s.held = false; s.tapped = false; s.quit = quit; }
    leave();
  }
  function begins(t, s) {
    if (box !== null && box !== t) { const was = asked(box); if (was !== undefined) { was.held = false; was.focused = false; } }
    if (field === null) build();
    box = t; lentAt = 0;
    text = t.text ?? "";
    field.value = text;
    field.setAttribute("enterkeyhint", (s.rows ?? 1) > 1 ? "enter" : "done");
    start = Math.min(s.start, text.length); end = Math.min(s.end, text.length);
    focus();
    field.setSelectionRange(start, end, s.backward ? "backward" : "forward");
    s.held = true; s.quit = false;
    if (s.tapped) s.tapped = false;
  }
  function lies(s) {
    const tall = low(s.tall) || 16, foot = high(s.tall) || high(s.spot), left = low(s.spot) || low(s.wide);
    const style = field.style, top = Math.max(0, foot - tall) + "px", at = left + "px", deep = tall + "px";
    if (style.left !== at) style.left = at;
    if (style.top !== top) style.top = top;
    if (style.height !== deep) style.height = deep;
  }

  function settle(now) {
    let wants = null;
    for (const t of boxes()) {
      const s = asked(t);
      if (s === undefined || !s.focused) continue;
      if (t !== box) { wants = t; break; }
      wants ??= t;
    }
    if (wants === null) {
      if (box !== null) ends(false);
      else if (lentAt !== 0 && now - lentAt > GIVEN_IN) { lentAt = 0; leave(); }
      return;
    }
    const s = asked(wants);
    if (wants !== box || s.tapped || !s.held) begins(wants, s);
    if (document.hasFocus() && document.activeElement !== field) focus();
    const said = wants.text ?? "";
    if (said !== text) { text = said; field.value = said; start = end = -1; }
    if (s.start !== start || s.end !== end) {
      start = Math.min(s.start, said.length); end = Math.min(s.end, said.length);
      field.setSelectionRange(start, end, s.backward ? "backward" : "forward");
    }
    lies(s);
  }

  let landX = 0, landY = 0, landId = -1;
  function lands(event) { if (event.pointerType !== "mouse") { landX = event.clientX; landY = event.clientY; landId = event.pointerId; } }
  function lifts(event, now) {
    if (event.pointerType === "mouse" || event.pointerId !== landId || Math.hypot(event.clientX - landX, event.clientY - landY) > TAP_TRAVEL) return;
    try {
      for (const t of boxes()) {
        const s = asked(t);
        if (s === undefined || s.tall === 0 || s.wide === 0) continue;
        const left = low(s.wide), foot = high(s.tall);
        if (event.clientX < left || event.clientX > left + high(s.wide) || event.clientY > foot || event.clientY < foot - low(s.tall)) continue;
        if (field === null) build();
        if (t !== box) { field.value = t.text ?? ""; lentAt = now; }
        focus();
        return;
      }
    } catch (error) { faulted(error); }
  }
  return { settle, lands, lifts, active: () => active() && document.activeElement === field, ends: () => ends(false) };
}
