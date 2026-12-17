const tabs = ['Performance','GPU Passes','Frame Graph','Scene','Memory','Textures','Multiplayer','Log','Jobs','Terrain','Fields','World','ECS','Physics','Vibes','Parameters','Diagnostic'];
const colors = ['var(--flag-green-text)','var(--flag-gold-text)','var(--flag-blue-text)','var(--ui-text)','var(--ui-muted)','var(--flag-green-text)','var(--flag-gold-text)'];
const elementCache = new Map();
const q = (id) => { let found = elementCache.get(id); if (!found) { found = document.getElementById(id); if (found) elementCache.set(id, found); } return found; };
const written = new WeakMap();
const setHtml = (node, html) => { if (written.get(node) !== html) { written.set(node, html); node.innerHTML = html; } };
const setText = (node, text) => { if (node.textContent !== text) node.textContent = text; };
const statusEl = () => q('app-status');
const root = q('render-inspector');
const query = new URLSearchParams(location.search);
let open = query.get('inspector') === '1' || query.has('inspector');
let activeTab = 'Performance';
const timeline = {};
let sampleSerial = 0;
let pushedSerial = -1;
const NOT_MEASURED = new Set(['pre_fixed', 'update', 'post_update', 'after_propagate', 'after_visibility']);
const BAKE = /veg_atlas|atlas_capture|atlas_mip|bake/i;
const SHADOW = /shadow|prepass/i;
const VEG = /^veg_draw/;
const CASCADE = /cascade/;
const KINDS = ['tree', 'rock', 'grass'];
const TIME = { hook: 'GPU call hooks, 1 s average', frame: 'render-world frame, sampled at 2 Hz', window: '60-frame average', atlas: 'atlas cull, sampled every 0.5 s' };
const fmt = (v) => Number.isInteger(v) ? String(v) : Number(v).toFixed(Math.abs(v) > 100 ? 0 : 2);
const mibOf = (bytes) => bytes == null ? 'unsupported' : `${(bytes / 1048576).toFixed(1)} MiB`;
const esc = (s) => String(s).replace(/[&<>"]/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;'}[c]));
const attr = (name) => { try { return JSON.parse(statusEl()?.getAttribute(name) ?? 'null'); } catch (_) { return null; } };
const perFrame = (value, frames) => (value / frames).toFixed(2);
function gpuTotals(gc) {
  const empty = () => ({ calls: 0, indirect: 0, instances: 0, triangles: 0 });
  const t = { main: empty(), shadow: empty(), veg: empty(), bake: empty(), compute: empty(), cascades: new Set() };
  const add = (into, row) => { into.calls += row.calls; into.indirect += row.indirect || 0; into.instances += row.instances || 0; into.triangles += row.triangles || 0; };
  for (const [label, row] of Object.entries(gc.render || {})) {
    if (BAKE.test(label)) add(t.bake, row);
    else if (SHADOW.test(label)) { add(t.shadow, row); if (CASCADE.test(label)) t.cascades.add(label); }
    else if (VEG.test(label)) add(t.veg, row);
    else add(t.main, row);
  }
  for (const row of Object.values(gc.compute || {})) add(t.compute, row);
  return t;
}
function vegTriangles(veg) {
  if (!veg || !Array.isArray(veg.slotTriangles)) return null;
  return KINDS.reduce((sum, kind, i) => sum + (Number(veg[kind]) > 0 ? Number(veg.slotTriangles[i]) : 0), 0);
}
function parsedSnapshot() {
  const raw = window.__BEVY_INSPECTOR_SNAPSHOT;
  if (typeof raw !== 'string') return raw || null;
  try { return JSON.parse(raw); } catch (_) { return null; }
}
function setOpen(value) {
  open = value;
  root.dataset.inspector = open ? 'open' : 'closed';
  window.__BEVY_INSPECTOR_ENABLED = open;
  q('inspector-toggle').setAttribute('aria-pressed', String(open));
  if (open) { window.__installGpuHooks?.(); render({}); }
}
function sparkline(values, color) {
  const known = values.filter(v => v !== null);
  const max = Math.max(1, ...known.map(v => Math.abs(v)));
  const pts = values.map((v, i) => v === null ? null : `${(i / Math.max(1, values.length - 1)) * 82},${13 - Math.min(13, Math.abs(v) / max * 12)}`).filter(Boolean).join(' ');
  return `<svg class="spark" viewBox="0 0 82 14" role="img" aria-label="sparkline"><polyline points="${pts}" style="fill:none;stroke:${color};stroke-width:1.5"/></svg>`;
}
function shown(snapshot, group) {
  return (snapshot.shown || []).filter(m => m.group === group);
}
function cell(m) {
  if (Number.isFinite(m.value)) return `<span class="value">${fmt(m.value)}${m.unit ? ` ${esc(m.unit)}` : ''}</span>`;
  return `<span class="value"><span class="unavailable" title="${esc(m.reason || 'no reason given')}">unsupported</span></span>`;
}
function strip(snapshot) {
  const fresh = sampleSerial !== pushedSerial;
  pushedSerial = sampleSerial;
  setHtml(q('inspector-strip'), shown(snapshot, 'strip').map((m, i) => {
    const value = Number.isFinite(m.value) ? m.value : null;
    if (fresh) timeline[m.name] = [...(timeline[m.name] || []), value].slice(-48);
    const series = timeline[m.name] || [];
    return `<span class="bucket" data-metric="${esc(m.name)}" title="${esc(m.source)}"><b>${esc(m.name)}</b> ${cell(m)} ${sparkline(series, colors[i % colors.length])}</span>`;
  }).join(''));
}
function metrics(snapshot) {
  setHtml(q('inspector-metrics'), shown(snapshot, 'metric').map(m => `<div class="metric" data-metric="${esc(m.name)}" title="${esc(m.source)}"><b>${cell(m)}</b><small>${esc(m.name)}</small></div>`).join(''));
}
function bars(snapshot) {
  setHtml(q('inspector-bars'), shown(snapshot, 'bar').map(m => {
    const width = Number.isFinite(m.value) && m.max > 0 ? Math.min(100, m.value / m.max * 100) : 0;
    return `<div data-bar="${esc(m.name)}" title="${esc(m.source)}"><span>${esc(m.name)}</span><span class="bar"><i style="width:${width}%"></i></span><span>${cell(m)}</span></div>`;
  }).join(''));
}
function applyGpuCalls(snapshot) {
  const shownList = snapshot.shown || (snapshot.shown = []);
  const setMetric = (name, value, source, reason) => {
    let metric = shownList.find(m => m.name === name);
    if (!metric) { metric = { name, group: 'metric', value: null, unit: '', source: '', reason: null }; shownList.push(metric); }
    metric.value = value; metric.source = source; metric.reason = reason ?? null;
  };
  const gc = window.__gpuCallsSnapshot;
  const source = `GPU call hooks, ${TIME.hook}`;
  if (!gc || !gc.frames) {
    const reason = 'unknown: the GPU call hooks have not completed a one-second window';
    for (const name of ['DRAWS', 'SHADOW-MAP DRAWS', 'TRIANGLES', 'SHADOW TRIS', 'DISPATCHES']) setMetric(name, null, source, reason);
    snapshot.gpuPassText = 'unknown: no hooked window yet';
    return;
  }
  const frames = gc.frames;
  const t = gpuTotals(gc);
  const vt = vegTriangles(attr('data-veg'));
  setMetric('DRAWS', (t.main.calls + t.veg.calls) / frames, `${source} (main and vegetation, bake excluded)`, null);
  setMetric('SHADOW-MAP DRAWS', t.shadow.calls / frames, `${source} (shadow views, bake excluded)`, null);
  if (vt === null) {
    setMetric('TRIANGLES', null, source, 'unknown: no vegetation readback has been published yet');
  } else {
    const clustering = t.main.indirect > 0 ? `; excludes ${t.main.indirect / frames} indirect draws per frame whose vertex counts are not readable` : '';
    setMetric('TRIANGLES', t.main.triangles / frames + vt, `${source} + vegetation readback (${TIME.frame})${clustering}`, null);
  }
  if (t.shadow.indirect > 0) {
    setMetric('SHADOW TRIS', null, source, 'unknown: shadow indirect draws have no readable vertex counts');
  } else {
    setMetric('SHADOW TRIS', t.shadow.triangles / frames, `${source} (shadow views, bake excluded)`, null);
  }
  setMetric('DISPATCHES', t.compute.calls / frames, `${source} (compute passes)`, null);
  const renderRow = (label, row) => {
    const direct = row.calls - row.indirect;
    const pieces = [`draws/frame ${perFrame(direct, frames)}`, `indirect/frame ${perFrame(row.indirect, frames)}`];
    if (row.indirect > 0) pieces.push('instances/frame unknown', 'triangles/frame unknown');
    else pieces.push(`instances/frame ${perFrame(row.instances, frames)}`, `triangles/frame ${perFrame(row.triangles, frames)}`);
    return `${label}: ${pieces.join(', ')}`;
  };
  const computeRow = (label, row) => `${label}: dispatches/frame ${perFrame(row.calls, frames)}, indirect/frame ${perFrame(row.indirect, frames)}`;
  const mainRows = Object.entries(gc.render).filter(([label]) => !BAKE.test(label)).map(([label, row]) => renderRow(label, row));
  const bakeRows = Object.entries(gc.render).filter(([label]) => BAKE.test(label)).map(([label, row]) => renderRow(label, row));
  const computeRows = Object.entries(gc.compute || {}).map(([label, row]) => computeRow(label, row));
  snapshot.gpuPassText = [...mainRows, ...(bakeRows.length ? ['bake passes (excluded from DRAWS, TRIANGLES and SHADOW TRIS):', ...bakeRows] : []), ...computeRows].join('\n') || 'no passes recorded in the last window';
  snapshot.gpuTotals = { frames, draws: (t.main.calls + t.veg.calls) / frames, shadowDraws: t.shadow.calls / frames, dispatches: t.compute.calls / frames, triangles: vt === null ? null : t.main.triangles / frames + vt, cascades: t.cascades.size };
}
function panel(snapshot) {
  const lazy = (make) => { let done = false, value; return () => { if (!done) { value = make(); done = true; } return value; }; };
  const renderRows = snapshot.renderDiagnostics || [];
  const ecs = snapshot.ecs || {}, assets = snapshot.assets || {}, memory = snapshot.memory || {}, gpu = snapshot.gpu || {};
  const planetOf = lazy(() => attr('data-planet-state'));
  const sectionsOf = lazy(() => attr('data-frame-sections'));
  const frameRenderOf = lazy(() => attr('data-frame-render'));
  const atlasOf = lazy(() => attr('data-atlas-cull'));
  const waiting = 'waiting for the first window (60 frames)';
  const gpuPasses = () => {
    const frameRender = frameRenderOf();
    const features = Array.isArray(window.__adapterFeatures) ? window.__adapterFeatures : null;
    const innerPasses = features ? features.includes('timestamp-query-inside-passes') : null;
    const gpuNote = renderRows.length
      ? renderRows.map(x => `${x.path}: ${fmt(x.value)} ms`).join('\n')
      : innerPasses === false
        ? 'unsupported: this adapter lacks timestamp-query-inside-passes, which Bevy RenderDiagnosticsPlugin needs for pass spans'
        : `unsupported: ${gpu.reason || 'no elapsed_gpu spans recorded'}`;
    const renderTab = frameRender ? Object.entries(frameRender).map(([name, v]) => `${name}: avg ${fmt(v.avg)} ms, max ${fmt(v.max)} ms`).join('\n') : waiting;
    return [gpuNote, '', 'CPU timings per window (ms, render schedule; not GPU time):', renderTab, '', 'GPU calls per frame (hooks, 1 s average):', snapshot.gpuPassText || 'unknown'].join('\n');
  };
  const frameGraph = () => {
    const sections = sectionsOf(), frameRender = frameRenderOf(), planet = planetOf();
    if (!sections || !frameRender) return waiting;
    const lines = Object.entries(sections).map(([name, ms]) => NOT_MEASURED.has(name) ? `${name}: not measured in the wasm viewer (native bench only)` : `${name}: ${fmt(ms)} ms (${TIME.window})`);
    lines.push(...Object.entries(frameRender).map(([name, v]) => `${name}: avg ${fmt(v.avg)} ms, max ${fmt(v.max)} ms (${TIME.frame})`));
    const measured = Object.entries(sections).filter(([name]) => !NOT_MEASURED.has(name)).reduce((a, [, ms]) => a + ms, 0);
    lines.push(`Update remainder (sim minus measured sections): ${fmt(frameRender.sim.avg - measured)} ms`);
    const g = snapshot.gpuTotals;
    lines.push(g ? `draws, main and vegetation (${TIME.hook}): ${fmt(g.draws)}` : `draws, main and vegetation (${TIME.hook}): unknown (no hooked window yet)`);
    lines.push(g && g.triangles !== null ? `triangles, main and vegetation (${TIME.hook}): ${fmt(g.triangles)}` : `triangles, main and vegetation (${TIME.hook}): unknown`);
    lines.push(g ? `shadow draws (${TIME.hook}): ${fmt(g.shadowDraws)}` : `shadow draws (${TIME.hook}): unknown`);
    if (planet) lines.push(`shadow passes (ViewLightEntities, ${TIME.frame}): ${planet.render.shadowPasses}`);
    return lines.join('\n');
  };
  const terrain = () => {
    const planet = planetOf(), atlas = atlasOf();
    const drawnMain = atlas && atlas.hasView && atlas.gridIndices ? atlas.visible * atlas.gridIndices / 3 : null;
    const cascadeCounts = atlas && atlas.gridIndices ? (Array.isArray(atlas.cascadeVisible) ? atlas.cascadeVisible : atlas.hasView && !('cascadeVisible' in atlas) ? [atlas.total, atlas.total] : null) : null;
    const drawnCascade = cascadeCounts ? cascadeCounts.map(n => Math.round(n * atlas.gridIndices / 3)) : null;
    const cascades = snapshot.gpuTotals ? snapshot.gpuTotals.cascades : null;
    return !planet ? waiting : [
      `live patches=${planet.lod.livePatches} highest level=${planet.lod.highestLevel}`,
      `drawn triangles, main view (${TIME.atlas}): ${drawnMain === null ? 'unknown' : Math.round(drawnMain)}`,
      `drawn triangles per shadow cascade (${TIME.atlas}): ${drawnCascade === null ? 'unknown' : drawnCascade[0] === drawnCascade[1] ? drawnCascade[0] : `${drawnCascade[0]} to ${drawnCascade[1]}`}, cascades: ${cascades === null ? 'unknown' : cascades}`,
      `resident triangles of live patches (not drawn): ${planet.lod.triangles}`,
      `resident vertices of live patches (not drawn): ${planet.lod.vertices}`,
      `vegetation resident chunks (grass,rock,tree): ${planet.veg.residentChunks.join(', ')} refused=${planet.veg.refusedChunks}`,
      `settled: ${planet.unsettled.length === 0 ? 'yes' : 'no, waiting on ' + planet.unsettled.join(', ')}`
    ].join('\n');
  };
  const jobs = () => {
    const planet = planetOf();
    return !planet ? waiting : [
      `LOD tasks in flight: ${planet.lod.tasksInFlight}`,
      `LOD waiting on climate: ${planet.lod.waitingOnClimate}`,
      `LOD spawned this frame: ${planet.lod.spawnedThisFrame} (max ${planet.lod.maxSpawnedInFrame} since start)`,
      `vegetation tasks in flight: ${planet.veg.tasksInFlight}`,
      `vegetation queued chunks (grass,rock,tree): ${planet.veg.queuedChunks.join(', ')}`,
      `vegetation ring work: ${planet.veg.ringWork}`,
      `stillness budget scale: ${planet.budgetScale}`
    ].join('\n');
  };
  const cumulative = (bytes, count) => `${(bytes / 1048576).toFixed(1)} MiB allocated in ${count} allocations since start (cumulative; frees not subtracted)`;
  const gpuMem = () => { const planet = planetOf(); return planet && planet.gpu; };
  const tabData = {
    'GPU Passes': gpuPasses,
    'Frame Graph': frameGraph,
    Scene: () => `cameras=${ecs.cameras} directional lights=${ecs.lights} proxy mesh entities=${ecs.meshEntities} sprites=${ecs.sprites} uiNodes=${ecs.uiNodes}`,
    Memory: () => { const mem = gpuMem(); return [`wasm linear memory (high-water, never shrinks)=${mibOf(memory.wasmBytes)}`, `JS heap=${mibOf(memory.jsHeapBytes)}${memory.jsHeapBytes == null ? ' (performance.memory is Chromium-only; excludes GPU)' : ' (excludes GPU)'}`, `GPU buffers: ${mem ? cumulative(mem.bufferBytes, mem.bufferCount) : waiting}`].join('\n'); },
    Textures: () => { const mem = gpuMem(); return [`CPU asset handles (Assets<Image>)=${assets.images}`, `CPU image bytes (Image.data; 0 for images dropped after upload)=${mibOf(assets.imageBytes)}`, 'device textures: unknown (Bevy publishes no device texture count; atlas rows and impostor captures are not enumerated)', `GPU texture memory: ${mem ? cumulative(mem.textureBytes, mem.textureCount) : waiting}`].join('\n'); },
    Multiplayer: () => 'unsupported: wasm viewer intentionally excludes Lightyear networking',
    Log: () => 'unsupported: the wasm viewer adds no LogDiagnosticsPlugin (its 1 Hz console log of every diagnostic cost main-thread time); every diagnostic is in the snapshot',
    Jobs: jobs,
    Terrain: terrain,
    Fields: () => 'unsupported: no field diagnostics registered',
    World: () => { const planet = planetOf(); return planet ? `floating origin=${planet.origin.map(fmt).join(', ')}\ntick rate (configured timestep)=${fmt(planet.tickHz)} Hz` : waiting; },
    ECS: () => JSON.stringify(ecs),
    Physics: () => 'Avian PhysicsPlugins are added in the wasm viewer (lib.rs add_planet). No body, contact or step counters are published, so this tab shows no physics figures.',
    Vibes: () => 'native-only: feature state (src/features.rs) is not linked into the wasm viewer.',
    Parameters: () => JSON.stringify({source: snapshot.source, plugins: snapshot.plugins, adapter: navigator.gpu ? 'WebGPU detected' : 'unsupported: navigator.gpu is absent'}),
  };
  setText(q('inspector-tab-title'), activeTab);
  setText(q('inspector-note'), tabData[activeTab] ? tabData[activeTab]() : `Bevy DiagnosticsStore snapshot ${snapshot.time ?? 'unsupported'}`);
  if (diagnosticsShown !== snapshot.diagnostics) {
    diagnosticsShown = snapshot.diagnostics;
    setText(q('inspector-json'), JSON.stringify(snapshot.diagnostics || [], null, 2));
  }
  setText(q('inspector-source'), `Source: ${snapshot.source || 'unsupported'} • Plugins: ${(snapshot.plugins || []).join(', ')} • Browser: ${navigator.gpu ? 'navigator.gpu available' : 'navigator.gpu unavailable'}`);
  bars(snapshot);
}
let diagnosticsShown;
function render(snapshot) {
  applyGpuCalls(snapshot);
  applyGpuBar(snapshot);
  strip(snapshot); metrics(snapshot); panel(snapshot);
  for (const button of q('inspector-tabs').children) { const selected = String(button.dataset.tab === activeTab); if (button.getAttribute('aria-selected') !== selected) button.setAttribute('aria-selected', selected); }
  root.dataset.ready = snapshot.kind === 'bevy-diagnostics' ? 'true' : 'false';
}
q('inspector-tabs').innerHTML = tabs.map(t => `<button role="tab" data-tab="${esc(t)}" aria-selected="${t === activeTab}">${esc(t)}</button>`).join('');
q('inspector-tabs').onclick = (e) => { const b = e.target.closest('button'); if (b) { activeTab = b.dataset.tab; render(parsedSnapshot() || {}); } };
q('inspector-toggle').onclick = () => setOpen(!open);
q('inspector-close').onclick = () => setOpen(false);
q('inspector-collapse').onclick = () => { root.dataset.collapsed = root.dataset.collapsed === 'true' ? 'false' : 'true'; };
window.addEventListener('keydown', (e) => { if (e.key.toLowerCase() === 'i' && !/input|textarea/i.test(document.activeElement.tagName)) setOpen(!open); });
window.addEventListener('bevy-inspector', (e) => render(e.detail || {}));
setOpen(open);
let lastSnapshotText = null;
setInterval(() => {
  if (!open || document.hidden) return;
  const raw = window.__BEVY_INSPECTOR_SNAPSHOT;
  if (raw === lastSnapshotText) return;
  lastSnapshotText = raw;
  let snapshot = raw;
  if (typeof snapshot === 'string') { try { snapshot = JSON.parse(snapshot); } catch (_) { snapshot = {}; } }
  window.__BEVY_INSPECTOR_SNAPSHOT = snapshot || {};
  sampleSerial += 1;
  render(window.__BEVY_INSPECTOR_SNAPSHOT);
}, 500);
window.__BEVY_INSPECTOR_CHECK = () => {
  const snapshot = parsedSnapshot();
  return { open, marker: root.dataset.inspector, tabs: tabs.length, shown: snapshot?.shown || [], snapshot: snapshot || null };
};
function applyGpuBar(snapshot) {
  const bar = (snapshot.shown || []).find((m) => m.name === 'GPU');
  const gc = window.__gpuCallsSnapshot;
  if (!bar) return;
  if (!gc || !gc.frames) { bar.value = null; bar.reason = 'unknown: no hooked window yet'; return; }
  if (!gc.gpuTimingEnabled) {
    bar.value = null;
    bar.source = 'per-pass timestampWrites (boot hook)';
    bar.reason = 'unsupported: the device has no timestamp-query, so per-pass timestampWrites cannot be set';
    return;
  }
  const frames = gc.frames;
  const total = Object.values(gc.gpuMs || {}).reduce((a, b) => a + b, 0) / frames;
  bar.value = total;
  bar.source = 'per-pass timestampWrites summed (boot hook), ${TIME.hook}';
  bar.reason = null;
  const lines = Object.entries(gc.gpuMs || {}).map(([label, ms]) => `${label}: ${(ms / frames).toFixed(3)} ms GPU per frame (timestampWrites)`);
  snapshot.gpuPassText = [snapshot.gpuPassText || '', 'GPU time per pass (timestamp writes):', ...lines].join('\n');
}
