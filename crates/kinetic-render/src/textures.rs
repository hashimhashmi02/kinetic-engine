//! Image textures, decoded once and shared by every node showing the same image.

use std::collections::HashMap;

use kinetic_core::{ImageData, ImageFormat};

/// Draws a texture is kept after it was last used.
const KEEP: u64 = 120;

/// A texture ready to bind.
pub(crate) struct Texture {
    pub bind_group: wgpu::BindGroup,
    last_used: u64,
}

/// Textures by image hash, plus a white one for everything that is not an image.
pub(crate) struct TextureCache {
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    white: wgpu::BindGroup,
    images: HashMap<u64, Texture>,
    draws: u64,
    decoded: u64,
}

impl TextureCache {
    /// A cache whose bind groups follow `layout`: a texture at binding 0 and a filtering
    /// sampler at binding 1, both for the fragment stage.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, layout: wgpu::BindGroupLayout) -> Self {
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("kinetic image"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let white = upload(device, queue, &layout, &sampler, &[vec![255; 4]], (1, 1));
        Self { layout, sampler, white, images: HashMap::new(), draws: 0, decoded: 0 }
    }

    /// The bind group for non-image items.
    pub fn white(&self) -> &wgpu::BindGroup {
        &self.white
    }

    /// Starts a draw: textures unused for a while are dropped.
    pub fn begin(&mut self) {
        self.draws += 1;
        let now = self.draws;
        self.images.retain(|_, t| now - t.last_used <= KEEP);
    }

    /// Makes sure `image` is uploaded, decoding it on first use. An image that cannot be
    /// decoded shows as a magenta and black checkerboard, so a broken file is plain to see.
    pub fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, image: &ImageData) {
        let now = self.draws;
        if let Some(texture) = self.images.get_mut(&image.hash()) {
            texture.last_used = now;
            return;
        }
        let max = device.limits().max_texture_dimension_2d;
        let (levels, size) = match decode(image, max) {
            Some(decoded) => decoded,
            None => (vec![CHECKER.to_vec()], (2, 2)),
        };
        self.decoded += 1;
        let bind_group = upload(device, queue, &self.layout, &self.sampler, &levels, size);
        self.images.insert(image.hash(), Texture { bind_group, last_used: now });
    }

    /// The bind group for `image`, which [`Self::prepare`] must have seen this draw.
    pub fn get(&self, image: &ImageData) -> &wgpu::BindGroup {
        self.images.get(&image.hash()).map_or(&self.white, |t| &t.bind_group)
    }

    /// Images decoded since the cache was made.
    pub fn decoded(&self) -> u64 {
        self.decoded
    }

    /// Textures held.
    pub fn len(&self) -> usize {
        self.images.len()
    }
}

const CHECKER: [u8; 16] = [255, 0, 255, 255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 0, 255, 255];

/// The image's pixels as RGBA8 sRGB with straight alpha, and every mip level below them,
/// each half the size of the one before. Images larger than the device allows are scaled
/// down to fit.
/// Pixel data for every mip level, largest first, and the size of the largest.
type Levels = (Vec<Vec<u8>>, (u32, u32));

fn decode(image: &ImageData, max: u32) -> Option<Levels> {
    let format = match image.format() {
        ImageFormat::Png => image::ImageFormat::Png,
        ImageFormat::Jpeg => image::ImageFormat::Jpeg,
    };
    let mut rgba = image::load_from_memory_with_format(image.bytes(), format).ok()?.to_rgba8();
    if rgba.width() > max || rgba.height() > max {
        let scale = f64::from(max) / f64::from(rgba.width().max(rgba.height()));
        let (w, h) = (
            ((f64::from(rgba.width()) * scale) as u32).max(1),
            ((f64::from(rgba.height()) * scale) as u32).max(1),
        );
        rgba = image::imageops::resize(&rgba, w, h, image::imageops::FilterType::Triangle);
    }
    let size = rgba.dimensions();
    let mut levels = vec![rgba.clone().into_raw()];
    let mut level = rgba;
    while level.width() > 1 || level.height() > 1 {
        let (w, h) = ((level.width() / 2).max(1), (level.height() / 2).max(1));
        level = image::imageops::resize(&level, w, h, image::imageops::FilterType::Triangle);
        levels.push(level.clone().into_raw());
    }
    Some((levels, size))
}

fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    levels: &[Vec<u8>],
    size: (u32, u32),
) -> wgpu::BindGroup {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("kinetic image"),
        size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
        mip_level_count: levels.len() as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        // Sampling decodes sRGB, so the shader filters and blends in linear light.
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let (mut w, mut h) = size;
    for (level, pixels) in levels.iter().enumerate() {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: level as u32,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * w),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        (w, h) = ((w / 2).max(1), (h / 2).max(1));
    }
    let view = texture.create_view(&Default::default());
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("kinetic image"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
        ],
    })
}
