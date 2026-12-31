export function marksOf(store, id) {
  try {
    const said = JSON.parse(store().getItem("spawn:" + id + ":marks") ?? "{}");
    return said && typeof said === "object" ? said : {};
  } catch { return {}; }
}

function clock(seconds) {
  const hundredths = Math.round(Math.abs(seconds) * 100), hours = Math.floor(hundredths / 360000), minutes = Math.floor(hundredths / 6000) % 60;
  const rest = ((hundredths % 6000) / 100).toFixed(2).padStart(5, "0"), sign = seconds < 0 && hundredths > 0 ? "-" : "";
  return sign + (hours > 0 ? hours + ":" + String(minutes).padStart(2, "0") : minutes) + ":" + rest;
}

export function scoreText(value, format) {
  const number = Number(value);
  if (!Number.isFinite(number)) return String(value);
  return format === "time" ? clock(number) : number.toLocaleString();
}

export function boardsOf(config, marks) {
  const reached = marks.milestones ?? {}, scores = marks.scores ?? {}, said = config?.achievements ?? {}, told = config?.leaderboards ?? {};
  const achievements = Object.entries(said)
    .map(([key, its]) => ({ name: String(its?.name ?? key), description: String(its?.description ?? ""), earned: Object.hasOwn(reached, key), hidden: !!its?.hidden }))
    .filter((one) => one.earned || !one.hidden);
  const boards = [...new Set([...Object.keys(told), ...Object.keys(scores)])]
    .map((key) => ({ name: String(told[key]?.name ?? key), best: Object.hasOwn(scores, key) ? scoreText(scores[key], told[key]?.format) : null }));
  return achievements.length > 0 || boards.length > 0 ? { achievements, boards } : null;
}
