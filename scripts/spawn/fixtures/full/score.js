const label = spawn({ style: "position:absolute;left:20px;top:20px;font:600 20px sans-serif;color:white", text: "" });
const again = spawn({ style: "position:absolute;right:20px;top:20px;padding:8px 14px;background:#0008;color:white", text: "Clear", press: {} });
export function step() {
  let n = 0;
  for (const t of near([1, 0, 0, 0], 12, "crate")) n++;
  for (const t of changed("crate")) t.crate.pushed += 1;
  label.text = n + " crates";
  if (again.press.pressed) for (const t of having("crate")) if (t.at.y < 2) destroy(t);
}
