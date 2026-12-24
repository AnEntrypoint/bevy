'use strict';

const askedInPage = () => {
  if (typeof GPUDevice === 'undefined') return;
  const MOST = 4096, ALONE = 512, FRAME_WITHIN_MS = 90000, TOGETHER = 64, FARTHEST = { greater: 0, 'greater-equal': 0, less: 1, 'less-equal': 1, always: 0 }, PAPER_BYTES_MOST = 256 * 2 ** 20, TEXEL_BYTES = 16;
  let isReplaying = false, paperBytes = 0;
  const words = new WeakMap(), plans = new WeakMap(), froms = new WeakMap(), twins = new WeakMap();
  const wrap = (proto, name, make) => { const real = proto[name]; proto[name] = make(real); return () => { proto[name] = real; }; };
  wrap(GPUDevice.prototype, 'createShaderModule', (real) => function (given) { const made = real.call(this, given); words.set(made, given.code); return made; });
  wrap(GPUDevice.prototype, 'createRenderPipeline', (real) => function (given) { const made = real.call(this, given); plans.set(made, { given, device: this }); return made; });
  wrap(GPUDevice.prototype, 'createRenderPipelineAsync', (real) => function (given) { return real.call(this, given).then((made) => { plans.set(made, { given, device: this }); return made; }); });
  wrap(GPUTexture.prototype, 'createView', (real) => function (given) { const view = real.call(this, given); froms.set(view, { texture: this, format: given?.format ?? this.format, mip: given?.baseMipLevel ?? 0 }); return view; });

  const passes = new WeakMap(), ofEncoder = new WeakMap(), ofBuffer = new WeakMap();
  const watch = (hear) => {
    const undo = [], on = (proto, name, before) => undo.push(wrap(proto, name, (real) => function (...given) { const made = real.apply(this, given); before.call(this, given, made); return made; }));
    on(GPUCommandEncoder.prototype, 'beginRenderPass', function ([about], pass) {
      if (isReplaying) return;
      const state = { about, pipe: null, groups: [], lanes: [], index: null, viewport: null, scissor: null, blend: null, draws: [] };
      passes.set(pass, state);
      if (!ofEncoder.has(this)) ofEncoder.set(this, []);
      ofEncoder.get(this).push(state);
    });
    const pass = (name, take) => on(GPURenderPassEncoder.prototype, name, function (given) { const state = passes.get(this); if (state) take(state, given); });
    pass('setPipeline', (state, [pipe]) => { state.pipe = pipe; });
    pass('setBindGroup', (state, [at, group, offsets = [], from = 0, count = offsets.length]) => { state.groups[at] = [group, Array.prototype.slice.call(offsets, from, from + count)]; });
    pass('setVertexBuffer', (state, [at, ...rest]) => { state.lanes[at] = rest; });
    pass('setIndexBuffer', (state, given) => { state.index = given; });
    pass('setViewport', (state, given) => { state.viewport = given; });
    pass('setScissorRect', (state, given) => { state.scissor = given; });
    pass('setBlendConstant', (state, [colour]) => { state.blend = colour; });
    for (const call of ['draw', 'drawIndexed', 'drawIndirect', 'drawIndexedIndirect']) pass(call, (state, given) => state.draws.push({ call, given, pipe: state.pipe, groups: state.groups.slice(), lanes: state.lanes.slice(), index: state.index, viewport: state.viewport, scissor: state.scissor, blend: state.blend }));
    on(GPUCommandEncoder.prototype, 'finish', function (_, buffer) { if (ofEncoder.has(this)) ofBuffer.set(buffer, ofEncoder.get(this)); });
    on(GPUQueue.prototype, 'submit', function ([buffers]) {
      const seen = [...buffers].flatMap((buffer) => ofBuffer.get(buffer) ?? []).filter(({ about, draws }) => draws.length > 0 && [...about.colorAttachments].some(Boolean));
      if (seen.length > 0 && !isReplaying) hear(seen);
    });
    return () => { for (const one of undo.reverse()) one(); };
  };

  const oneFrame = (hear) => new Promise((done, fail) => {
    let isSeen = false;
    const stop = watch((seen) => {
      hear(seen);
      if (isSeen) return;
      isSeen = true;
      requestAnimationFrame(() => { clearTimeout(late); stop(); done(); });
    });
    const late = setTimeout(() => { stop(); fail(new Error('the page drew no picture within ' + FRAME_WITHIN_MS / 1000 + ' s')); }, FRAME_WITHIN_MS);
  });

  const twinOf = async (pipe) => {
    const plan = plans.get(pipe);
    if (!plan || twins.has(pipe)) return;
    const { given, device } = plan, compare = given.depthStencil?.depthCompare ?? 'always', clear = FARTHEST[compare];
    twins.set(pipe, clear === undefined ? { pipe: await device.createRenderPipelineAsync({ ...given, depthStencil: { ...given.depthStencil, depthCompare: 'always' } }), clear: 0 } : { pipe, clear });
  };

  const keep = (results, promise) => { promise.catch(() => {}); results.push(promise); };

  const again = (device, seen, results) => {
    const list = seen.flatMap(({ about, draws }) => draws.map((draw) => ({ about, draw }))).filter(({ draw }) => twins.has(draw.pipe)).slice(0, MOST);
    if (list.length === 0) return;
    let count = list.length;
    for (const one of list) {
      const { call, given } = one.draw, isDirect = !call.endsWith('Indirect');
      one.instances = isDirect ? given[1] ?? 1 : null;
      one.alone = isDirect && one.instances > 0 && one.instances <= ALONE && count + one.instances <= MOST ? count : null;
      if (one.alone !== null) count += one.instances;
    }
    const set = device.createQuerySet({ type: 'occlusion', count }), papers = [];
    const spare = new Map();
    const paper = (view, taken) => {
      const { texture, format, mip } = froms.get(view), key = [texture.width >> mip, texture.height >> mip, format, texture.sampleCount].join(' ');
      const nth = taken.get(key) ?? 0, held = spare.get(key) ?? [];
      taken.set(key, nth + 1);
      if (held[nth]) return held[nth];
      const bytes = Math.max(1, texture.width >> mip) * Math.max(1, texture.height >> mip) * texture.sampleCount * TEXEL_BYTES;
      if (paperBytes + bytes > PAPER_BYTES_MOST) throw new Error('the look would need more than ' + PAPER_BYTES_MOST / 2 ** 20 + ' MB of graphics memory');
      paperBytes += bytes;
      const made = device.createTexture({ size: [Math.max(1, texture.width >> mip), Math.max(1, texture.height >> mip)], format, sampleCount: texture.sampleCount, usage: GPUTextureUsage.RENDER_ATTACHMENT });
      papers.push(made);
      held[nth] = made.createView();
      spare.set(key, held);
      return held[nth];
    };
    const replay = (pass, { draw }, given) => {
      pass.setPipeline(twins.get(draw.pipe).pipe);
      draw.groups.forEach((one, at) => one && pass.setBindGroup(at, one[0], one[1]));
      draw.lanes.forEach((one, at) => one && pass.setVertexBuffer(at, ...one));
      if (draw.index) pass.setIndexBuffer(...draw.index);
      if (draw.viewport) pass.setViewport(...draw.viewport);
      if (draw.scissor) pass.setScissorRect(...draw.scissor);
      if (draw.blend) pass.setBlendConstant(draw.blend);
      pass[draw.call](...given);
    };
    const tasks = list.flatMap((one, at) => {
      const { call, given } = one.draw, first = given[call === 'draw' ? 3 : 4] ?? 0, its = (nth) => (call === 'draw' ? [given[0], 1, given[2] ?? 0, first + nth] : [given[0], 1, given[2] ?? 0, given[3] ?? 0, first + nth]);
      return [{ one, query: at, given }, ...(one.alone === null ? [] : Array.from({ length: one.instances }, (_, nth) => ({ one, query: one.alone + nth, given: its(nth) })))];
    });
    const wrongs = [], free = () => { for (const one of papers) one.destroy(); paperBytes -= papers.reduce((sum, one) => sum + one.width * one.height * one.sampleCount * TEXEL_BYTES, 0); set.destroy(); };
    try {
      for (let from = 0; from < tasks.length; from += TOGETHER) {
        const encoder = device.createCommandEncoder();
        device.pushErrorScope('validation');
        for (const { one, query, given } of tasks.slice(from, from + TOGETHER)) {
          const { about, draw } = one, taken = new Map(), depth = about.depthStencilAttachment, hasStencil = depth && /stencil/.test(froms.get(depth.view).format);
          const pass = encoder.beginRenderPass({
            colorAttachments: [...about.colorAttachments].map((its) => its && { view: paper(its.view, taken), loadOp: 'clear', storeOp: 'discard' }),
            ...(depth ? { depthStencilAttachment: { view: paper(depth.view, taken), depthLoadOp: 'clear', depthClearValue: twins.get(draw.pipe).clear, depthStoreOp: 'discard', ...(hasStencil ? { stencilLoadOp: 'clear', stencilStoreOp: 'discard' } : {}) } } : {}),
            occlusionQuerySet: set,
          });
          pass.beginOcclusionQuery(query);
          replay(pass, one, given);
          pass.endOcclusionQuery();
          pass.end();
        }
        device.queue.submit([encoder.finish()]);
        wrongs.push(device.popErrorScope());
      }
    } catch (error) {
      free();
      throw error;
    }
    const size = count * 8, told = device.createBuffer({ size, usage: GPUBufferUsage.QUERY_RESOLVE | GPUBufferUsage.COPY_SRC }), read = device.createBuffer({ size, usage: GPUBufferUsage.COPY_DST | GPUBufferUsage.MAP_READ }), encoder = device.createCommandEncoder();
    encoder.resolveQuerySet(set, 0, count, told, 0);
    encoder.copyBufferToBuffer(told, 0, read, 0, size);
    device.queue.submit([encoder.finish()]);
    keep(results, Promise.all([Promise.all(wrongs), read.mapAsync(GPUMapMode.READ)]).then(([faults]) => {
      const wrong = faults.find(Boolean);
      if (wrong) throw new Error('a draw could not be repeated: ' + wrong.message);
      const samples = new BigUint64Array(read.getMappedRange());
      const said = list.map((one, at) => {
        const plan = plans.get(one.draw.pipe).given;
        return { pass: one.about.label ?? '', words: [plan.vertex.module, plan.fragment?.module].filter(Boolean).map((its) => words.get(its)), instances: one.instances, isSeen: samples[at] > 0n, seen: one.alone === null ? null : Array.from({ length: one.instances }, (_, nth) => samples[one.alone + nth] > 0n).filter(Boolean).length };
      });
      return said;
    }).finally(() => { free(); told.destroy(); read.destroy(); }));
  };

  globalThis.__askedDraws = async () => {
    const pipes = new Set(), results = [];
    await oneFrame((seen) => { for (const { draws } of seen) for (const { pipe } of draws) pipes.add(pipe); });
    await Promise.all([...pipes].map(twinOf));
    await oneFrame((seen) => {
      isReplaying = true;
      try {
        again(plans.get(seen[0].draws[0].pipe).device, seen, results);
      } catch (error) {
        keep(results, Promise.reject(error));
      } finally {
        isReplaying = false;
      }
    });
    return (await Promise.all(results)).flat();
  };
};

const LEAST_PIXELS = 4;

const sumDraws = (draws, isIts) => {
  const its = draws.filter((draw) => draw.words.some(isIts));
  return { draws: its.length, isSeen: its.some((draw) => draw.isSeen), instances: its.reduce((sum, draw) => sum + (draw.seen === null ? 0 : draw.instances), 0), seen: its.reduce((sum, draw) => sum + (draw.seen ?? 0), 0) };
};

const factsOf7 = ({ frame, units, meshes, models, textures, desk, memory, site, mend }, draws, leastPixels, sumDraws) => {
  const { main } = frame.live, spot = new Float64Array(7), out = [], isWaiting = (desk.desk.owed ?? 0) > 0;
  const addressOf = (path) => site.site.media[site.placeOf(path).name] ?? path;
  const isInView = (reach) => {
    if (spot[0] !== main.at.space) return false;
    const away = [spot[1] - main.at.x, spot[2] - main.at.y, spot[3] - main.at.z], { see } = main;
    for (let k = 10; k + 3 < see.length; k += 4) if (see[k] * away[0] + see[k + 1] * away[1] + see[k + 2] * away[2] + see[k + 3] < 0) return false;
    return 2 * reach * see[7] / (main.fov === 0 ? 1 : Math.max(Math.hypot(...away), 1e-3)) >= leastPixels;
  };
  const isColour = ({ p }) => p.entry === 'fragment' || p.entry === 'overlay' || p.targets.some((name) => name === 'surface' || name === 'display' || (textures.textures.has(name) && !/^depth/.test(textures.formatOf(textures.textures.get(name)))));
  for (const part of meshes.parts.values()) {
    if (part.isHidden || (part.property !== null && !part.prop)) continue;
    const its = [...units.units].filter((unit) => unit.part?.path === part.path && !unit.pick), shown = its.filter(isColour), one = { name: part.path, asked: 0, faults: [], reads: [], isMany: part.e.instances !== undefined };
    const forms = new Set(), fault = (said, thing = null) => { if (one.faults.length < 5) one.faults.push(said + (thing === null ? '' : ' (' + thing + ')')); };
    if (part.prop) memory.eachRow(part.prop, (row) => {
      const thing = memory.thingAt(row);
      if (!thing || memory.hiddenRow[row] || (part.isBool && memory.open(thing, part.prop) === false) || !memory.worldPlace(row, spot)) return;
      if (spot[0] !== main.at.space) return;
      const size = [0, 1, 2].map((k) => thing.size?.['xyz'[k]] ?? 1), name = memory.keyOf(row) ?? 'row ' + row;
      if (![...spot, ...size].every(Number.isFinite)) { fault('its place, turn or size is no number', name); return; }
      if (size.every((side) => side === 0)) return;
      const form = part.rows.get(row) ?? part.one, reach = Math.hypot(...(form?.reach ?? [1]).map((side, k) => side * size[k]));
      if (!isInView(reach)) return;
      one.asked += 1;
      if (form) forms.add(form);
    }); else if (part.one) { one.isEverywhere = true; forms.add(part.one); }
    if (one.asked === 0 && one.faults.length === 0 && !one.isEverywhere) continue;
    for (const form of forms) {
      const model = part.e.model === undefined ? null : models.models.get(form.path);
      if (model?.is === false) fault('its model did not come', form.path);
      else if (part.kind !== 'quads' && !isWaiting && form.levels.every((level) => level === null)) fault('its mesh was never made');
      if (form.path) one.reads.push(addressOf(form.path));
    }
    const isEmpty = part.kind !== 'quads' && [...forms].every((form) => form.levels.every((level) => level === null || (level.count === 0 && level.placed.length === 0)));
    if (!isEmpty && !isWaiting && its.length === 0) fault('no pass draws it');
    for (const unit of shown) {
      if (unit.lost !== '' && unit.now === null) fault("its program for the pass '" + unit.p.label + "' was refused");
      for (const name of unit.now?.reads ?? []) {
        const picture = textures.textures.get(name);
        if (!picture) continue;
        if (picture.isLost) fault('its picture ' + name + ' did not come');
        const { source } = picture.said;
        for (const path of Array.isArray(source) ? source : [source]) if (typeof path === 'string') one.reads.push(addressOf(desk.joinPath(picture.path, path)));
      }
    }
    const ready = shown.filter((unit) => unit.isReady), codes = new Set(ready.flatMap(({ now: { program } }) => [program.wgsl, mend.mend(program.wgsl)]));
    Object.assign(one, sumDraws(draws, (code) => codes.has(code)));
    const hasSomething = () => ready.some((unit) => { const words = units.entryOf(unit, null, part.id); return words !== null; });
    if (!isEmpty && !isWaiting && !one.isEverywhere && ready.length > 0 && one.draws === 0 && hasSomething()) fault('it reaches no draw');
    one.reads = [...new Set(one.reads)];
    out.push(one);
  }
  for (const unit of units.units) if (!unit.part && !unit.pick && unit.lost !== '' && unit.now === null) out.push({ name: "the pass '" + unit.p.label + "'", asked: 0, faults: ['its program was refused'], reads: [], isMany: false, ...sumDraws([], () => false) });
  return out;
};

const factsOf6 = ({ things, view, counts }, draws, sumDraws) => {
  const { main } = view, out = new Map(), hides = things.HIDDEN | things.UNSEEN, isWaiting = counts.owed > 0;
  for (const its of things.ordered) {
    if (its.place !== null && its.place !== main.place) continue;
    const { kind } = its.look, name = kind.where, one = out.get(name) ?? { name, asked: 0, faults: [], reads: [], isMany: false, codes: new Set() };
    const fault = (said) => { if (one.faults.length < 5 && !one.faults.includes(said)) one.faults.push(said); };
    let asked = 0;
    things.eachBlock(its, ({ flags, layers, first, count, ball, near, far }) => {
      if (flags & hides || !(layers & main.layers)) return;
      const rows = things.rows.data.subarray(first * 20, (first + count) * 20);
      for (let k = 0; k < count; k += 1) if (!rows.subarray(k * 20, k * 20 + 12).every(Number.isFinite)) { fault('its matrix is no number'); return; }
      if (!ball.every(Number.isFinite)) { fault('its reach is no number'); return; }
      if (rows.length === 0 || [0, 1, 2, 4, 5, 6, 8, 9, 10].every((k) => rows[k] === 0)) return;
      const [x, y, z, reach] = ball, away = Math.hypot(x - main.eye[0], y - main.eye[1], z - main.eye[2]);
      for (let k = 0; k < main.planes.length; k += 4) if (main.planes[k] * x + main.planes[k + 1] * y + main.planes[k + 2] * z + main.planes[k + 3] < 0) return;
      if (away < near || away > far || reach < 2 * main.small * away) return;
      asked += count;
    });
    if (asked === 0 && one.faults.length === 0) continue;
    one.asked += asked;
    const held = Object.entries(its.entries).filter(([key]) => !key.startsWith('shade')).map(([, one]) => one.entry), made = held.filter((entry) => entry?.program), isEmpty = its.mesh.levels.every(({ parts }) => parts.every((part) => part.count === 0));
    for (const entry of held) if (entry?.fault || entry?.program?.lost) fault('its program was refused');
    const codes = new Set(made.map((entry) => entry.program.words));
    for (const code of codes) one.codes.add(code);
    if (asked > 0 && !isEmpty && !isWaiting && !one.faults.length && made.every((entry) => entry.program.ready) && !draws.some((draw) => draw.words.some((code) => codes.has(code)))) fault('it reaches no draw');
    out.set(name, one);
  }
  return [...out.values()].map(({ codes, ...one }) => ({ ...one, ...sumDraws(draws, (code) => codes.has(code)) }));
};

const lookInPage = async ([generation, leastPixels, sumText, factsText]) => {
  const load = (file) => import(new URL(file, location.href.replace(/[?#].*$/, '')).href), read = (text) => (0, eval)('(' + text + ')');
  const files = generation === '6'
    ? { things: 'spawn6/draw/things.mjs', view: 'spawn6/draw/view.mjs', desk: 'spawn6/draw/desk.mjs' }
    : { frame: 'spawn/draw/frame.mjs', units: 'spawn/draw/units.mjs', meshes: 'spawn/draw/meshes.mjs', models: 'spawn/draw/models.mjs', textures: 'spawn/draw/textures.mjs', desk: 'spawn/draw/desk.mjs', memory: 'spawn/core/memory.mjs', site: 'spawn/device/site.mjs', mend: 'spawn/draw/mend.mjs' };
  const kit = Object.fromEntries(await Promise.all(Object.entries(files).map(async ([name, file]) => [name, await load(file)])));
  if (generation === '6') kit.counts = kit.things.counts;
  const draws = await globalThis.__askedDraws(), sum = read(sumText), facts = read(factsText);
  return generation === '6' ? facts(kit, draws, sum) : facts(kit, draws, leastPixels, sum);
};

module.exports = { askedInPage, factsOf6, factsOf7, sumDraws, lookArguments: (generation) => [generation, LEAST_PIXELS, String(sumDraws), String(generation === '6' ? factsOf6 : factsOf7)], lookInPage };
