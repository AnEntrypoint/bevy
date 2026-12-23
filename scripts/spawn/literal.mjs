const word = /^[A-Za-z_$][\w$]*$/;

export class NotData extends Error {}

export function literal(v, deep = 0) {
  if (v === undefined) return "undefined";
  if (v === null || typeof v === "boolean") return String(v);
  if (typeof v === "string") return JSON.stringify(v).replace(/[\u2028\u2029]/g, (c) => (c === "\u2028" ? "\\u2028" : "\\u2029"));
  if (typeof v === "number") return Object.is(v, -0) ? "-0" : Number.isFinite(v) ? String(v) : Number.isNaN(v) ? "NaN" : v < 0 ? "-Infinity" : "Infinity";
  if (typeof v === "bigint") return `${v}n`;
  if (deep > 40) throw new NotData("a value that holds itself");
  if (Array.isArray(v)) return `[${v.map((x) => literal(x, deep + 1)).join(",")}]`;
  if (ArrayBuffer.isView(v) && !(v instanceof DataView)) return `new ${v.constructor.name}([${[...v].map((x) => literal(x)).join(",")}])`;
  if (typeof v === "object" && [Object.prototype, null].includes(Object.getPrototypeOf(v))) return `{${Object.entries(v).map(([k, x]) => `${word.test(k) && k !== "__proto__" ? k : k === "__proto__" ? "[\"__proto__\"]" : JSON.stringify(k)}:${literal(x, deep + 1)}`).join(",")}}`;
  throw new NotData(`a ${typeof v}`);
}
