# AMD frame trace (high pose, 30 s from app-ready)

Chrome DevTools trace through the playwriter gate (scripts/gate-session-run.cjs trace), Radeon 680M. 610,909 events.

- Main-thread frame work: FireAnimationFrame up to 41.9 ms; FunctionCall up to 41.7 ms.
- Longest single events are three v8.wasm.compileDigestForCreate at 57.4, 55.8 and 54.9 ms, at trace times 24561, 24570 and 24580 ms: wasm-side pipeline or shader creation on the main thread, inside the first seconds of rendering. The frames of 42 ms sit in the same window.
- Graphics work (GPUTask, WebGPU, CommandBuffer::Flush) is about 5.5 s of GPU-process time over the 30 s window, with a 21 ms maximum.

Reading: the under-load hitch is first-use pipeline creation on the main thread, not the planet streaming. The fix is to create the pipelines before app-ready (warm them during loading), so no compile lands in a frame. Not yet measured after such a change.


## Warm-up check (same view, trace from 25 s after app-ready)

The 55 to 57 ms compiles are not a one-time first-use cost. With a 25-second warm-up before tracing, the trace still holds two v8.wasm.compileDigestForCreate events at 59.8 and 58.5 ms, and the longest frame is 46.8 ms (FireAnimationFrame). So the hitch recurs while the planet streams, most likely shader or pipeline creation for new tiles or chunks on the main thread. Next step: find which WebGPU create calls run during streaming (createShaderModule or createRenderPipeline per chunk) and move them off the frame path or cache them.
