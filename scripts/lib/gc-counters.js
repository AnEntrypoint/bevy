(() => {
  const s = { msgsIn: 0, bytesIn: 0, msgsOut: 0, bytesOut: 0, calls: {}, samples: [] };
  window.__memStats = s;
  const sizeOf = (d) => { let n = 0; const visit = (v, depth) => { if (!v || depth > 3) return; if (v instanceof ArrayBuffer) n += v.byteLength; else if (ArrayBuffer.isView(v)) n += v.byteLength; else if (typeof v === 'object') for (const k in v) visit(v[k], depth + 1); }; visit(d, 0); return n; };
  const count = (proto, name, label) => { if (!proto || !proto[name]) return; const original = proto[name]; proto[name] = function (...args) { s.calls[label] = (s.calls[label] || 0) + 1; return original.apply(this, args); }; };
  const post = Worker.prototype.postMessage;
  Worker.prototype.postMessage = function (m, t) { s.msgsOut++; s.bytesOut += sizeOf(m); return post.call(this, m, t); };
  const add = Worker.prototype.addEventListener;
  Worker.prototype.addEventListener = function (type, fn, o) { if (type === 'message') { const f = fn; fn = function (e) { s.msgsIn++; s.bytesIn += sizeOf(e.data); return f.call(this, e); }; } return add.call(this, type, fn, o); };
  const desc = Object.getOwnPropertyDescriptor(Worker.prototype, 'onmessage');
  Object.defineProperty(Worker.prototype, 'onmessage', { configurable: true, set(fn) { desc.set.call(this, function (e) { s.msgsIn++; s.bytesIn += sizeOf(e.data); return fn.call(this, e); }); }, get() { return desc.get.call(this); } });
  if (window.GPUDevice) {
    for (const name of ['createBuffer', 'createBindGroup', 'createTexture', 'createSampler', 'createCommandEncoder', 'createShaderModule', 'createRenderPipeline', 'createComputePipeline']) count(GPUDevice.prototype, name, name);
    for (const name of ['writeBuffer', 'writeTexture', 'submit', 'onSubmittedWorkDone']) count(GPUQueue.prototype, name, name);
    for (const name of ['beginRenderPass', 'beginComputePass', 'finish', 'copyBufferToBuffer', 'copyBufferToTexture', 'resolveQuerySet']) count(GPUCommandEncoder.prototype, name, name);
    count(GPUCanvasContext.prototype, 'getCurrentTexture', 'getCurrentTexture');
    count(GPUTexture.prototype, 'createView', 'createView');
    count(GPUBuffer.prototype, 'mapAsync', 'mapAsync');
    count(GPUBuffer.prototype, 'getMappedRange', 'getMappedRange');
    count(GPUBuffer.prototype, 'destroy', 'bufferDestroy');
  }
  count(MessagePort.prototype, 'postMessage', 'portPost');
  count(window, 'requestAnimationFrame', 'raf');
  count(window, 'setTimeout', 'setTimeout');
  setInterval(() => { const m = window.__wasmMemory; s.samples.push([Math.round(performance.now()), m && m.buffer ? m.buffer.byteLength : -1, s.msgsIn, s.bytesIn, s.msgsOut, s.bytesOut, JSON.stringify(s.calls)]); }, 5000);
})();
