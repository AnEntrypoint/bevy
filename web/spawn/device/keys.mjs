const letters = [..."ABCDEFGHIJKLMNOPQRSTUVWXYZ"].map((c) => "Key" + c);
const digits = [..."0123456789"].map((c) => "Digit" + c);
const numpad = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "Add", "Subtract", "Multiply", "Divide", "Decimal", "Enter", "Equal", "Comma"].map((c) => "Numpad" + c);
const functions = Array.from({ length: 24 }, (_, i) => "F" + (i + 1));
export const MOUSE_CODES = ["Mouse0", "Mouse1", "Mouse2", "Mouse3", "Mouse4"];
export const PAD_PARTS = ["A", "B", "X", "Y", "LB", "RB", "LT", "RT", "Back", "Start", "L3", "R3", "Up", "Down", "Left", "Right"];
const pad = (name) => PAD_PARTS.map((part) => name + part);

export const KEYS = [
  "",
  ...letters,
  ...digits,
  "ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown",
  "Space", "Enter", "Escape", "Tab", "Backspace", "Delete", "Insert", "Home", "End", "PageUp", "PageDown",
  "ShiftLeft", "ShiftRight", "ControlLeft", "ControlRight", "AltLeft", "AltRight", "MetaLeft", "MetaRight", "CapsLock", "ContextMenu",
  "Minus", "Equal", "BracketLeft", "BracketRight", "Backslash", "Semicolon", "Quote", "Backquote", "Comma", "Period", "Slash",
  "IntlBackslash", "IntlRo", "IntlYen", "Lang1", "Lang2", "Convert", "NonConvert", "KanaMode",
  "NumLock", "ScrollLock", "PrintScreen", "Pause",
  ...numpad,
  ...functions,
  "BrowserBack", "BrowserForward", "BrowserHome", "BrowserRefresh", "BrowserSearch",
  "MediaPlayPause", "MediaStop", "MediaTrackNext", "MediaTrackPrevious", "AudioVolumeUp", "AudioVolumeDown", "AudioVolumeMute",
  ...MOUSE_CODES,
  ...pad("Pad"),
  "Pad2", ...pad("Pad2"),
  "Pad3", ...pad("Pad3"),
  "Pad4", ...pad("Pad4"),
];
if (KEYS.length > 256 || new Set(KEYS).size !== KEYS.length) throw new Error("device/keys.mjs: the key table must hold at most 256 different codes");

const indexes = new Map(KEYS.map((code, index) => [code, index]));
export const keyIndex = (code) => indexes.get(code) ?? -1;
export const MOUSE0 = keyIndex("Mouse0");
export const PAD0 = keyIndex("PadA");
export const PAD2 = keyIndex("Pad2");
export const PAD_STRIDE = PAD_PARTS.length + 1;

export function keyWord(codes) {
  const list = Array.isArray(codes) ? codes : [codes];
  if (list.length > 4) throw new Error("a key field holds at most 4 keys, not " + list.length);
  let word = 0;
  list.forEach((code, i) => {
    if (code === "" || code === null || code === undefined) return;
    const index = keyIndex(code);
    if (index < 1) throw new Error('"' + code + '" is no key: a key is a KeyboardEvent code, Mouse0 to Mouse4, or a Pad part');
    word |= index << (8 * i);
  });
  return word >>> 0;
}
