const tabs = ['Performance','GPU Passes','Frame Graph','Scene','Memory','Textures','Multiplayer','Log','Jobs','Terrain','Fields','World','ECS','Physics','Vibes','Parameters','Diagnostic'];
const colors = ['var(--flag-green-text)','var(--flag-gold-text)','var(--flag-blue-text)','var(--ui-text)','var(--ui-muted)','var(--flag-green-text)','var(--flag-gold-text)'];
const q = (id) => document.getElementById(id);
const root = q('render-inspector');
const query = new URLSearchParams(location.search);
let open = query.get('inspector') === '1' || query.has('inspector');
let activeTab = 'Performance';
const timeline = {};
const fmt = (v) => Number.isInteger(v) ? String(v) : Number(v).toFixed(Math.abs(v) > 100 ? 0 : 2);
const mibOf = (bytes) => bytes == null ? 'unsupported' : `${(bytes / 1048576).toFixed(1)} MiB`;
const esc = (s) => String(s).replace(/[&<>"]/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;'}[c]));
function setOpen(value) {
  open = value;
  root.dataset.inspector = open ? 'open' : 'closed';
  window.__BEVY_INSPECTOR_ENABLED = open;
  q('inspector-toggle').setAttribute('aria-pressed', String(open));
  if (open) render({});
}
function sparkline(values, color) {
  const max = Math.max(1, ...values.map(v => Math.abs(v || 0)));
  const pts = values.map((v, i) => `${(i / Math.max(1, values.length - 1)) * 82},${13 - Math.min(13, Math.abs(v || 0) / max * 12)}`).join(' ');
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
  q('inspector-strip').innerHTML = shown(snapshot, 'strip').map((m, i) => {
    const series = [...(timeline[m.name] || []), Number.isFinite(m.value) ? m.value : 0].slice(-48);
    timeline[m.name] = series;
    return `<span class="bucket" data-metric="${esc(m.name)}" title="${esc(m.source)}"><b>${esc(m.name)}</b> ${cell(m)} ${sparkline(series, colors[i % colors.length])}</span>`;
  }).join('');
}
function metrics(snapshot) {
  q('inspector-metrics').innerHTML = shown(snapshot, 'metric').map(m => `<div class="metric" data-metric="${esc(m.name)}" title="${esc(m.source)}"><b>${cell(m)}</b><small>${esc(m.name)}</small></div>`).join('');
}
function bars(snapshot) {
  q('inspector-bars').innerHTML = shown(snapshot, 'bar').map(m => {
    const width = Number.isFinite(m.value) && m.max > 0 ? Math.min(100, m.value / m.max * 100) : 0;
    return `<div data-bar="${esc(m.name)}" title="${esc(m.source)}"><span>${esc(m.name)}</span><span class="bar"><i style="width:${width}%"></i></span><span>${cell(m)}</span></div>`;
  }).join('');
}
function panel(snapshot) {
  const render = snapshot.renderDiagnostics || [];
  const ecs = snapshot.ecs || {}, assets = snapshot.assets || {}, memory = snapshot.memory || {}, gpu = snapshot.gpu || {};
  const gpuNote = gpu.timestampQueries
    ? (render.length ? render.map(x => `${x.path}: ${fmt(x.value)} ms`).join('\n') : 'unsupported: timestamp queries are enabled but no elapsed_gpu spans were recorded')
    : `unsupported: ${gpu.reason || 'TIMESTAMP_QUERY is not enabled on this device'}\ndevice features: ${gpu.deviceFeatures || 'unknown'}`;
  const attr = (name) => { try { return JSON.parse(document.getElementById('app-status')?.getAttribute(name) ?? 'null') } catch { return null } }
  const planetState = attr('data-planet-state'), frameSections = attr('data-frame-sections'), frameRender = attr('data-frame-render')
  const waiting = 'waiting for the first window (60 frames)'
  const lodTab = !planetState ? waiting : [
    `live patches=${planetState.lod.livePatches} highest level=${planetState.lod.highestLevel}`,
    `vertices=${planetState.lod.vertices} triangles=${planetState.lod.triangles}`,
    `vegetation resident chunks (grass,rock,tree): ${planetState.veg.residentChunks.join(', ')} refused=${planetState.veg.refusedChunks}`,
    `settled: ${planetState.unsettled.length === 0 ? 'yes' : 'no, waiting on ' + planetState.unsettled.join(', ')}`
  ].join('\n')
  const jobsTab = !planetState ? waiting : [
    `LOD tasks in flight: ${planetState.lod.tasksInFlight}`,
    `LOD waiting on climate: ${planetState.lod.waitingOnClimate}`,
    `LOD spawned this frame: ${planetState.lod.spawnedThisFrame} (max ${planetState.lod.maxSpawnedInFrame})`,
    `vegetation tasks in flight: ${planetState.veg.tasksInFlight}`,
    `vegetation queued chunks (grass,rock,tree): ${planetState.veg.queuedChunks.join(', ')}`,
    `vegetation ring work: ${planetState.veg.ringWork}`,
    `stillness budget scale: ${planetState.budgetScale}`
  ].join('\n')
  const frameGraphTab = !frameSections ? waiting : Object.entries(frameSections).map(([name, ms]) => `${name}: ${fmt(ms)} ms`).concat(frameRender ? Object.entries(frameRender).map(([name, v]) => `${name}: avg ${fmt(v.avg)} ms, max ${fmt(v.max)} ms`) : []).join('\n')
  const renderTab = frameRender ? Object.entries(frameRender).map(([name, v]) => `${name}: avg ${fmt(v.avg)} ms, max ${fmt(v.max)} ms`).join('\n') : waiting
  const tabData = {
    'GPU Passes': gpuNote + '\nper window (ms):\n' + renderTab + '\nGPU calls per frame (hooked, authoritative):\n' + ((snapshot && snapshot.gpuPassText) || 'unknown'),
    'Frame Graph': frameGraphTab,
    Scene: `cameras=${ecs.cameras} lights=${ecs.lights} meshEntities=${ecs.meshEntities} sprites=${ecs.sprites} uiNodes=${ecs.uiNodes}`,
    Memory: `wasm linear memory=${mibOf(memory.wasmBytes)}\nJS heap=${mibOf(memory.jsHeapBytes)}${memory.jsHeapBytes == null ? ' (performance.memory is Chromium-only)' : ''}`,
    Textures: `images=${assets.images} CPU image bytes=${mibOf(assets.imageBytes)}\nGPU texture memory: unsupported, Bevy exposes no GPU texture byte counter`,
    Multiplayer: 'unsupported: wasm viewer intentionally excludes Lightyear networking',
    Log: 'Bevy LogDiagnosticsPlugin is enabled; see browser console for diagnostic logs',
    Jobs: jobsTab,
    Terrain: lodTab,
    Fields: 'unsupported: no field diagnostics registered',
    World: 'unsupported: filesystem world runtime is native-only',
    ECS: JSON.stringify(ecs),
    Physics: 'unsupported: Avian is native-only in this build',
    Vibes: 'unsupported: native feature state is not linked into the wasm scene',
    Parameters: JSON.stringify({source: snapshot.source, plugins: snapshot.plugins, adapter: navigator.gpu ? 'WebGPU detected' : 'unsupported: navigator.gpu is absent'}),
  };
  const gpuMem = planetState?.gpu
  const memText = (bytes, count) => `${(bytes / 1048576).toFixed(1)} MiB in ${count} allocations since start`
  const r = planetState?.render
  tabData['Frame Graph'] = frameGraphTab + (r ? `\nmain draws=${r.mainDraws} triangles=${r.mainTriangles} shadow draws=${r.shadowDraws} shadow passes=${r.shadowPasses}` : '') + (frameRender && frameSections ? `\nuntimed Update remainder (sim minus the 17 timed sections): ${fmt(frameRender.sim.avg - Object.values(frameSections).reduce((a, b) => a + b, 0))} ms` : '')
  tabData.Textures = `images=${assets.images} CPU image bytes=${mibOf(assets.imageBytes)}\nGPU texture memory: ${gpuMem ? memText(gpuMem.textureBytes, gpuMem.textureCount) : waiting}`
  tabData.Memory = tabData.Memory + `\nGPU buffers: ${gpuMem ? memText(gpuMem.bufferBytes, gpuMem.bufferCount) : waiting}`
  tabData.World = planetState ? `floating origin=${planetState.origin.map(fmt).join(', ')}\ntick rate=${fmt(planetState.tickHz)} Hz` : waiting
  tabData.Fields = 'contact field cells: not published. The contact field was reverted and is not in the wasm build, so there are no cells to read.'
  tabData.Physics = 'native-only: Avian runs only in the native build. The wasm viewer links no physics step.'
  tabData.Vibes = 'native-only: feature state (src/features.rs) is not linked into the wasm viewer.'
  q('inspector-tab-title').textContent = activeTab;
  q('inspector-note').textContent = tabData[activeTab] || `Bevy DiagnosticsStore snapshot ${snapshot.time ?? 'unsupported'}`;
  q('inspector-json').textContent = JSON.stringify(snapshot.diagnostics || [], null, 2);
  q('inspector-source').textContent = `Source: ${snapshot.source || 'unsupported'} • Plugins: ${(snapshot.plugins || []).join(', ')} • Browser: ${navigator.gpu ? 'navigator.gpu available' : 'navigator.gpu unavailable'}`;
  bars(snapshot);
}
function applyGpuCalls(snapshot) {
  const shownList = (snapshot && snapshot.shown) || [];
  const setMetric = (name, value, source, reason) => {
    let metric = shownList.find((m) => m.name === name);
    if (!metric) { metric = { name, group: 'metric', value: null, unit: '', source: '', reason: null }; shownList.push(metric); }
    metric.value = value; metric.source = source; metric.reason = reason ?? null;
  };
  const gc = window.__gpuCallsSnapshot;
  const names = ['DRAWS', 'SHADOW-MAP DRAWS', 'TRIANGLES', 'SHADOW TRIS', 'DISPATCHES'];
  if (!gc || !gc.frames) {
    for (const name of names) setMetric(name, null, 'hooked GPU calls', 'unknown: the GPU call hooks report once inspector=1 has run for a second');
    if (snapshot) snapshot.gpuPassText = 'unknown: no hooked window yet';
    return;
  }
  const frames = gc.frames;
  const sum = (table, keep) => Object.entries(table).filter(([label]) => keep(label)).reduce((acc, [, row]) => {
    acc.calls += row.calls; acc.indirect += row.indirect; acc.instances += row.instances; acc.triangles += row.triangles; return acc;
  }, { calls: 0, indirect: 0, instances: 0, triangles: 0 });
  const isShadow = (label) => /shadow|prepass/i.test(label);
  const isVeg = (label) => /veg/i.test(label);
  const main = sum(gc.render, (label) => !isShadow(label));
  const shadow = sum(gc.render, isShadow);
  const compute = sum(gc.compute, () => true);
  const veg = (() => { try { return JSON.parse(document.getElementById('app-status')?.getAttribute('data-veg') ?? 'null'); } catch (_) { return null; } })();
  const vegTriangles = veg && Array.isArray(veg.slotTriangles) ? veg.slotTriangles.reduce((a, b) => a + Number(b), 0) : null;
  const nonVegIndirect = Object.entries(gc.render).filter(([label]) => !isVeg(label)).reduce((a, [, row]) => a + row.indirect, 0);
  const source = 'hooked GPU calls (boot hooks, per frame)';
  setMetric('DRAWS', main.calls / frames, source, null);
  setMetric('SHADOW-MAP DRAWS', shadow.calls / frames, source, null);
  if (nonVegIndirect > 0 || vegTriangles === null) {
    setMetric('TRIANGLES', null, source, 'unknown: indirect draws outside the vegetation readback have no readable vertex counts');
  } else {
    setMetric('TRIANGLES', (main.triangles / frames) + vegTriangles, source + ' + vegetation readback', null);
  }
  if (shadow.indirect > 0) {
    setMetric('SHADOW TRIS', null, source, 'unknown: shadow indirect draws have no readable vertex counts');
  } else {
    setMetric('SHADOW TRIS', shadow.triangles / frames, source, null);
  }
  setMetric('DISPATCHES', compute.calls / frames, source, null);
  const rows = (table, kind) => Object.entries(table).map(([label, row]) => `${kind} ${label}: calls/frame ${(row.calls / frames).toFixed(2)} (indirect ${(row.indirect / frames).toFixed(2)}), instances/frame ${(row.instances / frames).toFixed(1)}, triangles/frame ${(row.triangles / frames).toFixed(0)}`);
  if (snapshot) snapshot.gpuPassText = [...rows(gc.render, 'render'), ...rows(gc.compute, 'compute')].join('\n') || 'no passes recorded in the last window';
}

function render(snapshot) {
  applyGpuCalls(snapshot);
  strip(snapshot); metrics(snapshot); panel(snapshot);
  q('inspector-tabs').innerHTML = tabs.map(t => `<button role="tab" data-tab="${esc(t)}" aria-selected="${t === activeTab}">${esc(t)}</button>`).join('');
  q('inspector-tabs').querySelectorAll('button').forEach(b => b.onclick = () => { activeTab = b.dataset.tab; render(window.__BEVY_INSPECTOR_SNAPSHOT || {}); });
  root.dataset.ready = snapshot.kind === 'bevy-diagnostics' ? 'true' : 'false';
}
q('inspector-tabs').innerHTML = tabs.map(t => `<button role="tab" data-tab="${esc(t)}" aria-selected="${t === activeTab}">${esc(t)}</button>`).join('');
q('inspector-tabs').onclick = (e) => { const b = e.target.closest('button'); if (b) { activeTab = b.dataset.tab; render(window.__BEVY_INSPECTOR_SNAPSHOT || {}); } };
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
  render(window.__BEVY_INSPECTOR_SNAPSHOT);
}, 500);
window.__BEVY_INSPECTOR_CHECK = () => {
  let snapshot = window.__BEVY_INSPECTOR_SNAPSHOT;
  if (typeof snapshot === 'string') { try { snapshot = JSON.parse(snapshot); } catch (_) { snapshot = null; } }
  return { open, marker: root.dataset.inspector, tabs: tabs.length, shown: snapshot?.shown || [], snapshot: snapshot || null };
};
