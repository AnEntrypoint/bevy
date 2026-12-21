use super::RenderQueue;
use crate::render_resource::{
    BindGroup, BindGroupLayout, Buffer, ComputePipeline, RawMeshPipelineDescriptor,
    RawRenderPipelineDescriptor, RenderPipeline, Sampler, Texture,
};
use crate::renderer::wgpu_wrapper;
use bevy_ecs::resource::Resource;
use wgpu::{
    util::DeviceExt, BindGroupDescriptor, BindGroupEntry, BindGroupLayoutDescriptor,
    BindGroupLayoutEntry, BufferAsyncError, BufferBindingType, PollError, PollStatus,
};

wgpu_wrapper! {
    #[derive(Clone)]
    struct WgpuDevice(wgpu::Device);
}

/// This GPU device is responsible for the creation of most rendering and compute resources.
struct SamplerKey(wgpu::SamplerDescriptor<'static>, Option<String>);

impl SamplerKey {
    fn of(desc: &wgpu::SamplerDescriptor) -> Self {
        SamplerKey(wgpu::SamplerDescriptor { label: None, ..desc.clone() }, desc.label.map(String::from))
    }

    fn describes(&self, desc: &wgpu::SamplerDescriptor) -> bool {
        self.1.as_deref() == desc.label && self.0 == wgpu::SamplerDescriptor { label: None, ..desc.clone() }
    }
}

#[derive(Resource, Clone)]
pub struct RenderDevice {
    device: WgpuDevice,
    features: wgpu::Features,
    limits: wgpu::Limits,
    upload_queue: Option<RenderQueue>,
    reuse: Option<std::sync::Arc<std::sync::Mutex<ReuseCaches>>>,
    generation: u64,
}

static DEVICE_GENERATIONS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(1);

const REUSE_KEEP_FRAMES: u64 = 3;
const POOLED_BUFFER_MAX_BYTES: usize = 1 << 20;

#[derive(PartialEq, Eq, Hash)]
enum ResourceKey {
    Buffer(wgpu::Buffer, u64, Option<u64>),
    Buffers(Vec<(wgpu::Buffer, u64, Option<u64>)>),
    Sampler(wgpu::Sampler),
    Samplers(Vec<wgpu::Sampler>),
    View(wgpu::TextureView),
    Views(Vec<wgpu::TextureView>),
}

#[derive(PartialEq, Eq, Hash)]
struct BindGroupKey {
    label: Option<String>,
    layout: wgpu::BindGroupLayout,
    entries: Vec<(u32, ResourceKey)>,
}

fn buffer_key(binding: &wgpu::BufferBinding) -> (wgpu::Buffer, u64, Option<u64>) {
    (binding.buffer.clone(), binding.offset, binding.size.map(|size| size.get()))
}

fn resource_key(resource: &wgpu::BindingResource) -> Option<ResourceKey> {
    Some(match resource {
        wgpu::BindingResource::Buffer(binding) => {
            let (buffer, offset, size) = buffer_key(binding);
            ResourceKey::Buffer(buffer, offset, size)
        }
        wgpu::BindingResource::BufferArray(bindings) => ResourceKey::Buffers(bindings.iter().map(buffer_key).collect()),
        wgpu::BindingResource::Sampler(sampler) => ResourceKey::Sampler((*sampler).clone()),
        wgpu::BindingResource::SamplerArray(samplers) => ResourceKey::Samplers(samplers.iter().map(|sampler| (*sampler).clone()).collect()),
        wgpu::BindingResource::TextureView(view) => ResourceKey::View((*view).clone()),
        wgpu::BindingResource::TextureViewArray(views) => ResourceKey::Views(views.iter().map(|view| (*view).clone()).collect()),
        _ => return None,
    })
}

struct PooledBuffer {
    label: Option<String>,
    usage: wgpu::BufferUsages,
    size: u64,
    buffer: Buffer,
    lease: std::sync::Arc<()>,
    last_used: u64,
}

#[derive(Default)]
pub struct ReuseCaches {
    frame: u64,
    bind_groups: std::collections::HashMap<BindGroupKey, (BindGroup, u64)>,
    samplers: Vec<(SamplerKey, Sampler)>,
    buffers: Vec<PooledBuffer>,
}

impl From<wgpu::Device> for RenderDevice {
    fn from(device: wgpu::Device) -> Self {
        Self::new(device)
    }
}

impl RenderDevice {
    pub fn new(device: wgpu::Device) -> Self {
        Self {
            features: device.features(),
            limits: device.limits(),
            device: WgpuDevice::new(device),
            upload_queue: None,
            reuse: None,
            generation: DEVICE_GENERATIONS.fetch_add(1, core::sync::atomic::Ordering::Relaxed),
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn with_upload_queue(mut self, queue: &RenderQueue) -> Self {
        self.upload_queue = Some(queue.clone());
        self.reuse = Some(std::sync::Arc::default());
        self
    }

    pub fn end_frame(&self) {
        let Some(reuse) = &self.reuse else { return };
        let mut caches = reuse.lock().unwrap();
        caches.frame += 1;
        let frame = caches.frame;
        caches.bind_groups.retain(|_, (_, used)| *used + REUSE_KEEP_FRAMES >= frame);
        caches.buffers.retain(|pooled| std::sync::Arc::strong_count(&pooled.lease) > 1 || pooled.last_used + REUSE_KEEP_FRAMES >= frame);
    }

    pub fn reuse_counts(&self) -> (usize, usize, usize) {
        self.reuse.as_ref().map_or((0, 0, 0), |reuse| {
            let caches = reuse.lock().unwrap();
            (caches.bind_groups.len(), caches.samplers.len(), caches.buffers.len())
        })
    }

    fn write_initial(&self, queue: &RenderQueue, buffer: &wgpu::Buffer, contents: &[u8], size: usize) {
        if size == contents.len() {
            queue.write_buffer(buffer, 0, contents);
        } else {
            let mut padded = contents.to_vec();
            padded.resize(size, 0);
            queue.write_buffer(buffer, 0, &padded);
        }
    }

    pub fn upload_queue(&self) -> Option<&RenderQueue> {
        self.upload_queue.as_ref()
    }

    /// List all [`Features`](wgpu::Features) that may be used with this device.
    ///
    /// Functions may panic if you use unsupported features.
    #[inline]
    pub fn features(&self) -> wgpu::Features {
        self.features
    }

    /// List all [`Limits`](wgpu::Limits) that were requested of this device.
    ///
    /// If any of these limits are exceeded, functions may panic.
    #[inline]
    pub fn limits(&self) -> wgpu::Limits {
        self.limits.clone()
    }

    /// Creates a [`ShaderModule`](wgpu::ShaderModule) from either SPIR-V or WGSL source code.
    ///
    /// # Safety
    ///
    /// Creates a shader module with user-customizable runtime checks which allows shaders to
    /// perform operations which can lead to undefined behavior like indexing out of bounds,
    /// To avoid UB, ensure any unchecked shaders are sound!
    /// This method should never be called for user-supplied shaders.
    #[inline]
    pub unsafe fn create_shader_module(
        &self,
        desc: wgpu::ShaderModuleDescriptor,
    ) -> wgpu::ShaderModule {
        #[cfg(feature = "spirv_shader_passthrough")]
        match &desc.source {
            wgpu::ShaderSource::SpirV(source)
                if self
                    .features()
                    .contains(wgpu::Features::PASSTHROUGH_SHADERS) =>
            {
                // SAFETY:
                // This call passes binary data to the backend as-is and can potentially result in a driver crash or bogus behavior.
                // No attempt is made to ensure that data is valid SPIR-V.
                unsafe {
                    self.device.create_shader_module_passthrough(
                        wgpu::ShaderModuleDescriptorPassthrough {
                            label: desc.label,
                            spirv: Some(source.clone()),
                            ..Default::default()
                        },
                    )
                }
            }
            // SAFETY:
            //
            // This call passes binary data to the backend as-is and can potentially result in a driver crash or bogus behavior.
            // No attempt is made to ensure that data is valid SPIR-V.
            _ => unsafe {
                self.device
                    .create_shader_module_trusted(desc, wgpu::ShaderRuntimeChecks::unchecked())
            },
        }
        #[cfg(not(feature = "spirv_shader_passthrough"))]
        // SAFETY: the caller is responsible for upholding the safety requirements
        unsafe {
            self.device
                .create_shader_module_trusted(desc, wgpu::ShaderRuntimeChecks::unchecked())
        }
    }

    /// Creates and validates a [`ShaderModule`](wgpu::ShaderModule) from either SPIR-V or WGSL source code.
    ///
    /// See [`ValidateShader`](bevy_shader::ValidateShader) for more information on the tradeoffs involved with shader validation.
    #[inline]
    pub fn create_and_validate_shader_module(
        &self,
        desc: wgpu::ShaderModuleDescriptor,
    ) -> wgpu::ShaderModule {
        #[cfg(feature = "spirv_shader_passthrough")]
        match &desc.source {
            wgpu::ShaderSource::SpirV(_source) => panic!("no safety checks are performed for spirv shaders. use `create_shader_module` instead"),
            _ => self.device.create_shader_module(desc),
        }
        #[cfg(not(feature = "spirv_shader_passthrough"))]
        self.device.create_shader_module(desc)
    }

    /// Check for resource cleanups and mapping callbacks.
    ///
    /// Return `true` if the queue is empty, or `false` if there are more queue
    /// submissions still in flight. (Note that, unless access to the [`wgpu::Queue`] is
    /// coordinated somehow, this information could be out of date by the time
    /// the caller receives it. `Queue`s can be shared between threads, so
    /// other threads could submit new work at any time.)
    ///
    /// no-op on the web, device is automatically polled.
    #[inline]
    pub fn poll(&self, maintain: wgpu::PollType) -> Result<PollStatus, PollError> {
        self.device.poll(maintain)
    }

    /// Creates an empty [`CommandEncoder`](wgpu::CommandEncoder).
    #[inline]
    pub fn create_command_encoder(
        &self,
        desc: &wgpu::CommandEncoderDescriptor,
    ) -> wgpu::CommandEncoder {
        self.device.create_command_encoder(desc)
    }

    /// Creates an empty [`RenderBundleEncoder`](wgpu::RenderBundleEncoder).
    #[inline]
    pub fn create_render_bundle_encoder(
        &self,
        desc: &wgpu::RenderBundleEncoderDescriptor,
    ) -> wgpu::RenderBundleEncoder<'_> {
        self.device.create_render_bundle_encoder(desc)
    }

    /// Creates a new [`BindGroup`](wgpu::BindGroup).
    #[inline]
    pub fn create_bind_group<'a>(
        &self,
        label: impl Into<wgpu::Label<'a>>,
        layout: &'a BindGroupLayout,
        entries: &'a [BindGroupEntry<'a>],
    ) -> BindGroup {
        let label: wgpu::Label<'a> = label.into();
        let key = self.reuse.as_ref().and_then(|_| {
            let entries = entries.iter().map(|entry| resource_key(&entry.resource).map(|resource| (entry.binding, resource))).collect::<Option<Vec<_>>>()?;
            Some(BindGroupKey { label: label.map(str::to_owned), layout: (**layout).clone(), entries })
        });
        if let (Some(reuse), Some(key)) = (&self.reuse, &key) {
            let mut caches = reuse.lock().unwrap();
            let frame = caches.frame;
            if let Some((group, used)) = caches.bind_groups.get_mut(key) {
                *used = frame;
                return group.clone();
            }
        }
        let group = BindGroup::from(self.device.create_bind_group(&BindGroupDescriptor {
            label,
            layout,
            entries,
        }));
        if let (Some(reuse), Some(key)) = (&self.reuse, key) {
            let mut caches = reuse.lock().unwrap();
            let frame = caches.frame;
            caches.bind_groups.insert(key, (group.clone(), frame));
        }
        group
    }

    /// Creates a [`BindGroupLayout`](wgpu::BindGroupLayout).
    #[inline]
    pub fn create_bind_group_layout<'a>(
        &self,
        label: impl Into<wgpu::Label<'a>>,
        entries: &'a [BindGroupLayoutEntry],
    ) -> BindGroupLayout {
        BindGroupLayout::from(
            self.device
                .create_bind_group_layout(&BindGroupLayoutDescriptor {
                    label: label.into(),
                    entries,
                }),
        )
    }

    /// Creates a [`PipelineLayout`](wgpu::PipelineLayout).
    #[inline]
    pub fn create_pipeline_layout(
        &self,
        desc: &wgpu::PipelineLayoutDescriptor,
    ) -> wgpu::PipelineLayout {
        self.device.create_pipeline_layout(desc)
    }

    /// Creates a [`RenderPipeline`].
    #[inline]
    pub fn create_render_pipeline(&self, desc: &RawRenderPipelineDescriptor) -> RenderPipeline {
        let wgpu_render_pipeline = self.device.create_render_pipeline(desc);
        RenderPipeline::from(wgpu_render_pipeline)
    }

    /// Creates a [`ComputePipeline`].
    #[inline]
    pub fn create_compute_pipeline(
        &self,
        desc: &wgpu::ComputePipelineDescriptor,
    ) -> ComputePipeline {
        let wgpu_compute_pipeline = self.device.create_compute_pipeline(desc);
        ComputePipeline::from(wgpu_compute_pipeline)
    }

    /// Creates a [`RenderPipeline`] from a [`RawMeshPipelineDescriptor`].
    #[inline]
    pub fn create_mesh_pipeline(&self, desc: &RawMeshPipelineDescriptor) -> RenderPipeline {
        let wgpu_mesh_pipeline = self.device.create_mesh_pipeline(desc);
        RenderPipeline::from(wgpu_mesh_pipeline)
    }

    /// Creates a [`Buffer`].
    pub fn create_buffer(&self, desc: &wgpu::BufferDescriptor) -> Buffer {
        let wgpu_buffer = self.device.create_buffer(desc);
        super::gpu_memory::record_buffer(desc.size);
        Buffer::from(wgpu_buffer)
    }

    /// Creates a [`Buffer`] and initializes it with the specified data.
    pub fn create_buffer_with_data(&self, desc: &wgpu::util::BufferInitDescriptor) -> Buffer {
        let writable = !desc.contents.is_empty()
            && !desc
                .usage
                .intersects(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::MAP_WRITE);
        let wgpu_buffer = match &self.upload_queue {
            Some(queue) if writable => {
                let size = desc
                    .contents
                    .len()
                    .next_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT as usize);
                let usage = desc.usage | wgpu::BufferUsages::COPY_DST;
                if let Some(reuse) = self.reuse.as_ref().filter(|_| size <= POOLED_BUFFER_MAX_BYTES) {
                    let mut caches = reuse.lock().unwrap();
                    let frame = caches.frame;
                    let label = desc.label.map(str::to_owned);
                    if let Some(pooled) = caches.buffers.iter_mut().find(|pooled| pooled.size == size as u64 && pooled.usage == usage && pooled.label == label && std::sync::Arc::strong_count(&pooled.lease) == 1) {
                        pooled.last_used = frame;
                        self.write_initial(queue, &pooled.buffer, desc.contents, size);
                        return pooled.buffer.clone().with_lease(pooled.lease.clone());
                    }
                    let buffer = self.device.create_buffer(&wgpu::BufferDescriptor { label: desc.label, size: size as u64, usage, mapped_at_creation: false });
                    self.write_initial(queue, &buffer, desc.contents, size);
                    super::gpu_memory::record_buffer(desc.contents.len() as u64);
                    let lease = std::sync::Arc::new(());
                    let buffer = Buffer::from(buffer);
                    caches.buffers.push(PooledBuffer { label, usage, size: size as u64, buffer: buffer.clone(), lease: lease.clone(), last_used: frame });
                    return buffer.with_lease(lease);
                }
                let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: desc.label,
                    size: size as u64,
                    usage,
                    mapped_at_creation: false,
                });
                self.write_initial(queue, &buffer, desc.contents, size);
                buffer
            }
            _ => self.device.create_buffer_init(desc),
        };
        super::gpu_memory::record_buffer(desc.contents.len() as u64);
        Buffer::from(wgpu_buffer)
    }

    /// Creates a new [`Texture`] and initializes it with the specified data.
    ///
    /// `desc` specifies the general format of the texture.
    /// `data` is the raw data.
    pub fn create_texture_with_data(
        &self,
        render_queue: &RenderQueue,
        desc: &wgpu::TextureDescriptor,
        order: wgpu::util::TextureDataOrder,
        data: &[u8],
    ) -> Texture {
        let wgpu_texture = self
            .device
            .create_texture_with_data(render_queue, desc, order, data);
        super::gpu_memory::record_texture(desc);
        Texture::from(wgpu_texture)
    }

    /// Creates a new [`Texture`].
    ///
    /// `desc` specifies the general format of the texture.
    pub fn create_texture(&self, desc: &wgpu::TextureDescriptor) -> Texture {
        let wgpu_texture = self.device.create_texture(desc);
        super::gpu_memory::record_texture(desc);
        Texture::from(wgpu_texture)
    }

    /// Creates a new [`Sampler`].
    ///
    /// `desc` specifies the behavior of the sampler.
    pub fn create_sampler(&self, desc: &wgpu::SamplerDescriptor) -> Sampler {
        let Some(reuse) = &self.reuse else {
            return Sampler::from(self.device.create_sampler(desc));
        };
        let mut caches = reuse.lock().unwrap();
        if let Some((_, sampler)) = caches.samplers.iter().find(|(cached, _)| cached.describes(desc)) {
            return sampler.clone();
        }
        let sampler = Sampler::from(self.device.create_sampler(desc));
        caches.samplers.push((SamplerKey::of(desc), sampler.clone()));
        sampler
    }

    /// Initializes [`Surface`](wgpu::Surface) for presentation.
    ///
    /// # Panics
    ///
    /// - A old [`SurfaceTexture`](wgpu::SurfaceTexture) is still alive referencing an old surface.
    /// - Texture format requested is unsupported on the surface.
    pub fn configure_surface(&self, surface: &wgpu::Surface, config: &wgpu::SurfaceConfiguration) {
        surface.configure(&self.device, config);
    }

    /// Returns the wgpu [`Device`](wgpu::Device).
    pub fn wgpu_device(&self) -> &wgpu::Device {
        &self.device
    }

    pub fn map_buffer(
        &self,
        buffer: &wgpu::BufferSlice,
        map_mode: wgpu::MapMode,
        callback: impl FnOnce(Result<(), BufferAsyncError>) + Send + 'static,
    ) {
        buffer.map_async(map_mode, callback);
    }

    // Rounds up `row_bytes` to be a multiple of [`wgpu::COPY_BYTES_PER_ROW_ALIGNMENT`].
    pub const fn align_copy_bytes_per_row(row_bytes: usize) -> usize {
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize;

        // If row_bytes is aligned calculate a value just under the next aligned value.
        // Otherwise calculate a value greater than the next aligned value.
        let over_aligned = row_bytes + align - 1;

        // Round the number *down* to the nearest aligned value.
        (over_aligned / align) * align
    }

    pub fn get_supported_read_only_binding_type(
        &self,
        buffers_per_shader_stage: u32,
    ) -> BufferBindingType {
        if self.limits().max_storage_buffers_per_shader_stage >= buffers_per_shader_stage {
            BufferBindingType::Storage { read_only: true }
        } else {
            BufferBindingType::Uniform
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn align_copy_bytes_per_row() {
        // Test for https://github.com/bevyengine/bevy/issues/16992
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize;

        assert_eq!(RenderDevice::align_copy_bytes_per_row(0), 0);
        assert_eq!(RenderDevice::align_copy_bytes_per_row(1), align);
        assert_eq!(RenderDevice::align_copy_bytes_per_row(align + 1), align * 2);
        assert_eq!(RenderDevice::align_copy_bytes_per_row(align), align);
    }

    #[test]
    fn features_and_limits_are_the_wgpu_devices_read_once() {
        let (device, _queue) = crate::test_utils::create_dummy_device();
        assert_eq!(device.features(), device.wgpu_device().features());
        assert_eq!(device.limits(), device.wgpu_device().limits());
    }
}

#[cfg(test)]
mod upload_queue_tests {
    use crate::test_utils::create_dummy_device;
    use wgpu::{util::BufferInitDescriptor, BufferUsages};

    #[test]
    fn initial_data_is_written_through_the_queue_into_a_padded_copy_destination() {
        let (device, queue) = create_dummy_device();
        let device = device.with_upload_queue(&queue);
        let buffer = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("queue upload"),
            contents: &[1, 2, 3, 4, 5],
            usage: BufferUsages::STORAGE,
        });
        assert_eq!(buffer.size(), 8);
        assert_eq!(buffer.usage(), BufferUsages::STORAGE | BufferUsages::COPY_DST);
    }

    #[test]
    fn mappable_and_empty_buffers_keep_the_mapped_creation() {
        let (device, queue) = create_dummy_device();
        let device = device.with_upload_queue(&queue);
        let mappable = device.create_buffer_with_data(&BufferInitDescriptor {
            label: None,
            contents: &[0; 16],
            usage: BufferUsages::MAP_WRITE | BufferUsages::COPY_SRC,
        });
        assert_eq!(mappable.usage(), BufferUsages::MAP_WRITE | BufferUsages::COPY_SRC);
        let empty = device.create_buffer_with_data(&BufferInitDescriptor {
            label: None,
            contents: &[],
            usage: BufferUsages::UNIFORM,
        });
        assert_eq!(empty.usage(), BufferUsages::UNIFORM);
    }
}

#[cfg(test)]
mod reuse_tests {
    use crate::render_resource::BindGroupEntries;
    use crate::test_utils::create_dummy_device;
    use wgpu::{util::BufferInitDescriptor, BindGroupLayoutEntry, BindingType, BufferBindingType, BufferUsages, SamplerDescriptor, ShaderStages};

    #[test]
    fn identical_bind_groups_and_samplers_are_reused_and_new_resources_are_not() {
        let (device, queue) = create_dummy_device();
        let device = device.with_upload_queue(&queue);
        let entry = BindGroupLayoutEntry { binding: 0, visibility: ShaderStages::FRAGMENT, ty: BindingType::Buffer { ty: BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None };
        let layout = device.create_bind_group_layout("reuse", &[entry]);
        let uniform = |value: u8| device.create_buffer_with_data(&BufferInitDescriptor { label: Some("reuse uniform"), contents: &[value; 16], usage: BufferUsages::UNIFORM });
        let first = uniform(1);
        let second = uniform(2);
        assert_ne!(first.id(), second.id(), "a live pooled buffer is not handed out twice");
        let group = |buffer: &crate::render_resource::Buffer| device.create_bind_group("reuse group", &layout, &BindGroupEntries::single(buffer.as_entire_binding()));
        assert_eq!(group(&first).id(), group(&first).id());
        assert_ne!(group(&first).id(), group(&second).id());
        let sampler = |mode: wgpu::AddressMode| device.create_sampler(&SamplerDescriptor { address_mode_u: mode, ..Default::default() }).id();
        assert_eq!(sampler(wgpu::AddressMode::Repeat), sampler(wgpu::AddressMode::Repeat));
        assert_ne!(sampler(wgpu::AddressMode::Repeat), sampler(wgpu::AddressMode::ClampToEdge));
        let first_id = first.id();
        drop(first);
        device.end_frame();
        assert_eq!(uniform(3).id(), first_id, "a dropped pooled buffer of the same label, usage and size is reused");
        for _ in 0..5 {
            device.end_frame();
        }
        assert_eq!(device.reuse_counts().0, 0, "bind groups unused for a few frames are released");
    }
}
