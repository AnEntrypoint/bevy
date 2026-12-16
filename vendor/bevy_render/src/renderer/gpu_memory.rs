use core::sync::atomic::{AtomicU64, Ordering};

static BUFFER_BYTES: AtomicU64 = AtomicU64::new(0);
static BUFFER_COUNT: AtomicU64 = AtomicU64::new(0);
static TEXTURE_BYTES: AtomicU64 = AtomicU64::new(0);
static TEXTURE_COUNT: AtomicU64 = AtomicU64::new(0);

pub fn record_buffer(bytes: u64) {
    BUFFER_BYTES.fetch_add(bytes, Ordering::Relaxed);
    BUFFER_COUNT.fetch_add(1, Ordering::Relaxed);
}

pub fn record_texture(desc: &wgpu::TextureDescriptor) {
    let (block_w, block_h) = desc.format.block_dimensions();
    let block_bytes = u64::from(desc.format.block_copy_size(None).unwrap_or(4));
    let blocks_w = u64::from(desc.size.width).div_ceil(u64::from(block_w));
    let blocks_h = u64::from(desc.size.height).div_ceil(u64::from(block_h));
    let base = blocks_w * blocks_h * block_bytes * u64::from(desc.size.depth_or_array_layers) * u64::from(desc.sample_count);
    let mips = if desc.mip_level_count > 1 { base * 4 / 3 } else { base };
    TEXTURE_BYTES.fetch_add(mips, Ordering::Relaxed);
    TEXTURE_COUNT.fetch_add(1, Ordering::Relaxed);
}

pub fn snapshot() -> [u64; 4] {
    [
        BUFFER_BYTES.load(Ordering::Relaxed),
        BUFFER_COUNT.load(Ordering::Relaxed),
        TEXTURE_BYTES.load(Ordering::Relaxed),
        TEXTURE_COUNT.load(Ordering::Relaxed),
    ]
}
