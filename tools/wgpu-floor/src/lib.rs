use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

fn query_number(name: &str, default: u32) -> u32 {
    web_sys::window()
        .and_then(|window| window.location().search().ok())
        .and_then(|search| web_sys::UrlSearchParams::new_with_str(&search).ok())
        .and_then(|params| params.get(name))
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

struct Churn {
    bind_groups: u32,
    writes: u32,
    encoders: u32,
    views: u32,
}

struct Held {
    _modules: Vec<wgpu::ShaderModule>,
    _pipelines: Vec<wgpu::RenderPipeline>,
    _buffers: Vec<wgpu::Buffer>,
    _textures: Vec<wgpu::Texture>,
}

fn shader_source(index: u32) -> String {
    let mut source = format!("struct U {{ v: vec4<f32> }}\n@group(0) @binding(0) var<uniform> u: U;\nconst SEED: f32 = {index}.0;\n");
    for helper in 0..query_number("modulefns", 200) {
        source.push_str(&format!("fn helper{helper}(x: vec4<f32>) -> vec4<f32> {{ return x * {helper}.5 + vec4<f32>(SEED, 1.0, 2.0, 3.0); }}\n"));
    }
    source.push_str("@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> { return vec4<f32>(f32(i % 2u), f32(i / 2u), 0.0, 1.0); }\n");
    source.push_str("@fragment fn fs() -> @location(0) vec4<f32> { return helper0(u.v); }\n");
    source
}

fn hold(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, format: wgpu::TextureFormat) -> Held {
    let modules: Vec<wgpu::ShaderModule> = (0..query_number("modules", 0)).map(|index| device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(shader_source(index).into()) })).collect();
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(layout)], immediate_size: 0 });
    let pipelines = modules
        .iter()
        .take(query_number("pipelines", 0) as usize)
        .map(|module| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState { module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
                fragment: Some(wgpu::FragmentState { module, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(format.into())] }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        })
        .collect();
    let buffer_bytes = u64::from(query_number("bufferbytes", 65536));
    let usage = if query_number("mapread", 0) == 1 { wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST } else { wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST };
    let buffers = (0..query_number("buffers", 0)).map(|_| device.create_buffer(&wgpu::BufferDescriptor { label: None, size: buffer_bytes, usage, mapped_at_creation: false })).collect();
    let side = query_number("texturepx", 256);
    let textures = (0..query_number("textures", 0))
        .map(|_| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        })
        .collect();
    Held { _modules: modules, _pipelines: pipelines, _buffers: buffers, _textures: textures }
}

struct Gpu {
    _held: Held,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    layout: wgpu::BindGroupLayout,
    buffer: wgpu::Buffer,
    texture: wgpu::Texture,
    scratch: Vec<u8>,
    churn: Churn,
}

impl Gpu {
    fn frame(&self) {
        let (wgpu::CurrentSurfaceTexture::Success(frame) | wgpu::CurrentSurfaceTexture::Suboptimal(frame)) = self.surface.get_current_texture() else { return };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        for _ in 0..self.churn.bind_groups {
            drop(self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: self.buffer.as_entire_binding() }],
            }));
        }
        for _ in 0..self.churn.views {
            drop(self.texture.create_view(&wgpu::TextureViewDescriptor::default()));
        }
        for index in 0..self.churn.writes {
            let offset = (index as usize % 4) * 256;
            self.queue.write_buffer(&self.buffer, 0, &self.scratch[offset..offset + 256]);
        }
        let mut buffers = Vec::new();
        for index in 0..self.churn.encoders.max(1) {
            let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            if index == 0 {
                drop(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: None,
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.1, g: 0.2, b: 0.3, a: 1.0 }), store: wgpu::StoreOp::Store },
                    })],
                    ..Default::default()
                }));
            }
            buffers.push(encoder.finish());
        }
        self.queue.submit(buffers);
        self.queue.present(frame);
    }
}

fn animate(mut step: impl FnMut() + 'static) {
    let slot: Rc<RefCell<Option<Closure<dyn FnMut()>>>> = Rc::new(RefCell::new(None));
    let again = slot.clone();
    *slot.borrow_mut() = Some(Closure::new(move || {
        step();
        if let (Some(window), Some(callback)) = (web_sys::window(), again.borrow().as_ref()) {
            let _ = window.request_animation_frame(callback.as_ref().unchecked_ref());
        }
    }));
    if let (Some(window), Some(callback)) = (web_sys::window(), slot.borrow().as_ref()) {
        let _ = window.request_animation_frame(callback.as_ref().unchecked_ref());
    }
}

async fn gpu() -> Option<Gpu> {
    let canvas: web_sys::HtmlCanvasElement = web_sys::window()?.document()?.get_element_by_id("c")?.dyn_into().ok()?;
    let (width, height) = (canvas.width(), canvas.height());
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends: wgpu::Backends::BROWSER_WEBGPU, ..wgpu::InstanceDescriptor::new_without_display_handle() });
    let surface = instance.create_surface(wgpu::SurfaceTarget::Canvas(canvas)).ok()?;
    let adapter = instance.request_adapter(&wgpu::RequestAdapterOptions { compatible_surface: Some(&surface), ..Default::default() }).await.ok()?;
    let full = query_number("fulldevice", 0) == 1;
    let descriptor = if full { wgpu::DeviceDescriptor { required_features: adapter.features(), required_limits: adapter.limits(), ..Default::default() } } else { wgpu::DeviceDescriptor::default() };
    let (device, queue) = adapter.request_device(&descriptor).await.ok()?;
    let mut config = surface.get_default_config(&adapter, width, height)?;
    if full {
        config.view_formats = vec![config.format.add_srgb_suffix()];
    }
    surface.configure(&device, &config);
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        }],
    });
    let buffer = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 256, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: 64, height: 64, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let held = hold(&device, &layout, config.format);
    let churn = Churn { bind_groups: query_number("bindgroups", 0), writes: query_number("writes", 0), encoders: query_number("encoders", 1), views: query_number("views", 0) };
    Some(Gpu { _held: held, device, queue, surface, layout, buffer, texture, scratch: (0..1024).map(|i| i as u8).collect(), churn })
}

#[wasm_bindgen(start)]
pub fn start() {
    let held: &'static mut [u8] = Box::leak(vec![1u8; (query_number("memmb", 0) as usize) << 20].into_boxed_slice());
    let sum = Rc::new(RefCell::new(0u64));
    if query_number("gpu", 1) == 0 {
        animate(move || {
            let mut total = sum.borrow_mut();
            *total = total.wrapping_add(held.iter().step_by(4096).map(|&b| u64::from(b)).sum::<u64>());
        });
        return;
    }
    wasm_bindgen_futures::spawn_local(async move {
        let Some(gpu) = gpu().await else {
            web_sys::console::error_1(&"wgpu-floor: no WebGPU device".into());
            return;
        };
        let _ = &held;
        animate(move || gpu.frame());
    });
}
