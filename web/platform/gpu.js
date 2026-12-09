(function () {
  async function drawTerrainQuad(wgsl) {
    if (!navigator.gpu) return { error: 'navigator.gpu is missing' };
    const adapter = await navigator.gpu.requestAdapter();
    if (!adapter) return { error: 'no WebGPU adapter' };
    const device = await adapter.requestDevice();
    const module = device.createShaderModule({ code: wgsl });
    const info = await module.getCompilationInfo();
    const errors = info.messages.filter((m) => m.type === 'error').map((m) => m.message);
    if (errors.length) return { error: 'shader: ' + errors.join('; ') };
    const verts = new Float32Array([
      -1, -1, 0, 0, 1, 0,
      1, -1, 0, 0, 1, 0,
      -1, 1, 0, 0, 1, 0,
      -1, 1, 0, 0, 1, 0,
      1, -1, 0, 0, 1, 0,
      1, 1, 0, 0, 1, 0,
    ]);
    const vb = device.createBuffer({ size: verts.byteLength, usage: GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST });
    device.queue.writeBuffer(vb, 0, verts);
    const pipeline = device.createRenderPipeline({
      layout: 'auto',
      vertex: {
        module,
        entryPoint: 'vs_main',
        buffers: [{ arrayStride: 24, attributes: [{ shaderLocation: 0, offset: 0, format: 'float32x3' }, { shaderLocation: 1, offset: 12, format: 'float32x3' }] }],
      },
      fragment: { module, entryPoint: 'fs_main', targets: [{ format: 'rgba8unorm' }] },
      primitive: { topology: 'triangle-list' },
    });
    const size = 64;
    const tex = device.createTexture({ size: [size, size], format: 'rgba8unorm', usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.COPY_SRC });
    const encoder = device.createCommandEncoder();
    const pass = encoder.beginRenderPass({
      colorAttachments: [{ view: tex.createView(), clearValue: { r: 0, g: 0, b: 0, a: 1 }, loadOp: 'clear', storeOp: 'store' }],
    });
    pass.setPipeline(pipeline);
    pass.setVertexBuffer(0, vb);
    pass.draw(6);
    pass.end();
    const readBuf = device.createBuffer({ size: 256 * size, usage: GPUBufferUsage.COPY_DST | GPUBufferUsage.MAP_READ });
    encoder.copyTextureToBuffer({ texture: tex }, { buffer: readBuf, bytesPerRow: 256, rowsPerImage: size }, [size, size]);
    device.queue.submit([encoder.finish()]);
    await readBuf.mapAsync(GPUMapMode.READ);
    const data = new Uint8Array(readBuf.getMappedRange().slice(0));
    readBuf.unmap();
    const i = 32 * 256 + 32 * 4;
    const adapterInfo = adapter.info || {};
    return { pixel: [data[i], data[i + 1], data[i + 2], data[i + 3]], adapter: { vendor: adapterInfo.vendor, architecture: adapterInfo.architecture, device: adapterInfo.device, description: adapterInfo.description } };
  }
  window.PlatformGpu = { drawTerrainQuad: drawTerrainQuad };
})();
