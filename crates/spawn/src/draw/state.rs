use std::num::NonZeroU32;

use bevy::render::render_resource::{
    BindGroupLayoutEntry, BindingType, BlendComponent, BlendFactor, BlendOperation, BlendState, BufferBindingType, ColorTargetState, ColorWrites, CompareFunction, DepthBiasState, DepthStencilState, Face, FrontFace,
    IndexFormat, PrimitiveState, PrimitiveTopology, SamplerBindingType, ShaderStages, StencilFaceState, StencilOperation, StencilState, StorageTextureAccess, TextureFormat, TextureSampleType, TextureViewDimension, VertexAttribute, VertexFormat,
    VertexStepMode,
};

#[derive(Debug, Clone, PartialEq)]
pub struct Lane {
    pub stride: u64,
    pub step: VertexStepMode,
    pub attributes: Vec<VertexAttribute>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    pub groups: [Vec<BindGroupLayoutEntry>; 2],
    pub lanes: Vec<Lane>,
    pub targets: Vec<Option<ColorTargetState>>,
    pub depth: Option<DepthStencilState>,
    pub shape: PrimitiveState,
    pub vertex: String,
    pub fragment: Option<String>,
    pub compute: Option<String>,
}

pub fn texture_format(name: &str) -> Option<TextureFormat> {
    use TextureFormat::*;
    Some(match name {
        "r8unorm" => R8Unorm,
        "r8snorm" => R8Snorm,
        "r8uint" => R8Uint,
        "r8sint" => R8Sint,
        "r16uint" => R16Uint,
        "r16sint" => R16Sint,
        "r16float" => R16Float,
        "r16unorm" => R16Unorm,
        "rg8unorm" => Rg8Unorm,
        "rg8snorm" => Rg8Snorm,
        "rg8uint" => Rg8Uint,
        "rg8sint" => Rg8Sint,
        "r32uint" => R32Uint,
        "r32sint" => R32Sint,
        "r32float" => R32Float,
        "rg16uint" => Rg16Uint,
        "rg16sint" => Rg16Sint,
        "rg16float" => Rg16Float,
        "rgba8unorm" => Rgba8Unorm,
        "rgba8unorm-srgb" => Rgba8UnormSrgb,
        "rgba8snorm" => Rgba8Snorm,
        "rgba8uint" => Rgba8Uint,
        "rgba8sint" => Rgba8Sint,
        "bgra8unorm" => Bgra8Unorm,
        "bgra8unorm-srgb" => Bgra8UnormSrgb,
        "rgb9e5ufloat" => Rgb9e5Ufloat,
        "rgb10a2uint" => Rgb10a2Uint,
        "rgb10a2unorm" => Rgb10a2Unorm,
        "rg11b10ufloat" => Rg11b10Ufloat,
        "rg32uint" => Rg32Uint,
        "rg32sint" => Rg32Sint,
        "rg32float" => Rg32Float,
        "rgba16uint" => Rgba16Uint,
        "rgba16sint" => Rgba16Sint,
        "rgba16float" => Rgba16Float,
        "rgba32uint" => Rgba32Uint,
        "rgba32sint" => Rgba32Sint,
        "rgba32float" => Rgba32Float,
        "depth16unorm" => Depth16Unorm,
        "depth24plus" => Depth24Plus,
        "depth24plus-stencil8" => Depth24PlusStencil8,
        "depth32float" => Depth32Float,
        "bc7-rgba-unorm" => Bc7RgbaUnorm,
        "bc7-rgba-unorm-srgb" => Bc7RgbaUnormSrgb,
        _ => return None,
    })
}

pub fn vertex_format(name: &str) -> Option<VertexFormat> {
    use VertexFormat::*;
    Some(match name {
        "uint8" => Uint8,
        "uint8x2" => Uint8x2,
        "uint8x4" => Uint8x4,
        "sint8" => Sint8,
        "sint8x2" => Sint8x2,
        "sint8x4" => Sint8x4,
        "unorm8" => Unorm8,
        "unorm8x2" => Unorm8x2,
        "unorm8x4" => Unorm8x4,
        "snorm8" => Snorm8,
        "snorm8x2" => Snorm8x2,
        "snorm8x4" => Snorm8x4,
        "uint16" => Uint16,
        "uint16x2" => Uint16x2,
        "uint16x4" => Uint16x4,
        "sint16" => Sint16,
        "sint16x2" => Sint16x2,
        "sint16x4" => Sint16x4,
        "unorm16" => Unorm16,
        "unorm16x2" => Unorm16x2,
        "unorm16x4" => Unorm16x4,
        "snorm16" => Snorm16,
        "snorm16x2" => Snorm16x2,
        "snorm16x4" => Snorm16x4,
        "float16" => Float16,
        "float16x2" => Float16x2,
        "float16x4" => Float16x4,
        "float32" => Float32,
        "float32x2" => Float32x2,
        "float32x3" => Float32x3,
        "float32x4" => Float32x4,
        "uint32" => Uint32,
        "uint32x2" => Uint32x2,
        "uint32x3" => Uint32x3,
        "uint32x4" => Uint32x4,
        "sint32" => Sint32,
        "sint32x2" => Sint32x2,
        "sint32x3" => Sint32x3,
        "sint32x4" => Sint32x4,
        "unorm10-10-10-2" => Unorm10_10_10_2,
        "unorm8x4-bgra" => Unorm8x4Bgra,
        _ => return None,
    })
}

pub fn view_dimension(name: &str) -> Option<TextureViewDimension> {
    Some(match name {
        "2d" => TextureViewDimension::D2,
        "2d-array" => TextureViewDimension::D2Array,
        "3d" => TextureViewDimension::D3,
        _ => return None,
    })
}

fn compare(name: &str) -> Option<CompareFunction> {
    use CompareFunction::*;
    Some(match name {
        "never" => Never,
        "less" => Less,
        "equal" => Equal,
        "less-equal" => LessEqual,
        "greater" => Greater,
        "not-equal" => NotEqual,
        "greater-equal" => GreaterEqual,
        "always" => Always,
        _ => return None,
    })
}

fn factor(name: &str) -> Option<BlendFactor> {
    use BlendFactor::*;
    Some(match name {
        "zero" => Zero,
        "one" => One,
        "src" => Src,
        "one-minus-src" => OneMinusSrc,
        "src-alpha" => SrcAlpha,
        "one-minus-src-alpha" => OneMinusSrcAlpha,
        "dst" => Dst,
        "one-minus-dst" => OneMinusDst,
        "dst-alpha" => DstAlpha,
        "one-minus-dst-alpha" => OneMinusDstAlpha,
        "src-alpha-saturated" => SrcAlphaSaturated,
        "constant" => Constant,
        "one-minus-constant" => OneMinusConstant,
        _ => return None,
    })
}

fn component(words: &[&str]) -> Option<BlendComponent> {
    let [operation, src, dst] = words else { return None };
    let operation = match *operation {
        "add" => BlendOperation::Add,
        "subtract" => BlendOperation::Subtract,
        "reverse-subtract" => BlendOperation::ReverseSubtract,
        "min" => BlendOperation::Min,
        "max" => BlendOperation::Max,
        _ => return None,
    };
    Some(BlendComponent { src_factor: factor(src)?, dst_factor: factor(dst)?, operation })
}

fn stencil_operation(name: &str) -> Option<StencilOperation> {
    use StencilOperation::*;
    Some(match name {
        "keep" => Keep,
        "zero" => Zero,
        "replace" => Replace,
        "invert" => Invert,
        "increment-clamp" => IncrementClamp,
        "decrement-clamp" => DecrementClamp,
        "increment-wrap" => IncrementWrap,
        "decrement-wrap" => DecrementWrap,
        _ => return None,
    })
}

fn stencil_face(words: &[&str]) -> Option<StencilFaceState> {
    let [test, fail, depth_fail, pass] = words else { return None };
    Some(StencilFaceState { compare: compare(test)?, fail_op: stencil_operation(fail)?, depth_fail_op: stencil_operation(depth_fail)?, pass_op: stencil_operation(pass)? })
}

fn binding(words: &[&str]) -> Option<BindingType> {
    let buffer = |ty, has_dynamic_offset| BindingType::Buffer { ty, has_dynamic_offset, min_binding_size: None };
    Some(match words {
        ["uniform"] => buffer(BufferBindingType::Uniform, false),
        ["dynamic"] => buffer(BufferBindingType::Uniform, true),
        ["read"] => buffer(BufferBindingType::Storage { read_only: true }, false),
        ["write"] => buffer(BufferBindingType::Storage { read_only: false }, false),
        ["sampler", kind] => BindingType::Sampler(match *kind {
            "filtering" => SamplerBindingType::Filtering,
            "nearest" => SamplerBindingType::NonFiltering,
            "comparison" => SamplerBindingType::Comparison,
            _ => return None,
        }),
        ["texture", sample, dimension] => BindingType::Texture {
            sample_type: match *sample {
                "f32" => TextureSampleType::Float { filterable: true },
                "loaded" => TextureSampleType::Float { filterable: false },
                "u32" => TextureSampleType::Uint,
                "i32" => TextureSampleType::Sint,
                "depth" => TextureSampleType::Depth,
                _ => return None,
            },
            view_dimension: view_dimension(dimension)?,
            multisampled: false,
        },
        ["storage", format, dimension] => BindingType::StorageTexture { access: StorageTextureAccess::WriteOnly, format: texture_format(format)?, view_dimension: view_dimension(dimension)? },
        _ => return None,
    })
}

fn line(state: &mut State, words: &[&str]) -> Option<()> {
    match words {
        ["bind", group, at, stages, what @ ..] => {
            let stages: u32 = stages.parse().ok()?;
            let mut visibility = ShaderStages::empty();
            for (bit, stage) in [(1, ShaderStages::VERTEX), (2, ShaderStages::FRAGMENT), (4, ShaderStages::COMPUTE)] {
                if stages & bit != 0 {
                    visibility |= stage;
                }
            }
            state.groups.get_mut(group.parse::<usize>().ok()?)?.push(BindGroupLayoutEntry { binding: at.parse().ok()?, visibility, ty: binding(what)?, count: None::<NonZeroU32> });
        }
        ["lane", stride, step, attributes @ ..] => {
            let mut lane = Lane { stride: stride.parse().ok()?, step: if *step == "instance" { VertexStepMode::Instance } else { VertexStepMode::Vertex }, attributes: Vec::new() };
            for attribute in attributes {
                let mut parts = attribute.split(':');
                let shader_location = parts.next()?.parse().ok()?;
                let format = vertex_format(parts.next()?)?;
                lane.attributes.push(VertexAttribute { format, offset: parts.next()?.parse().ok()?, shader_location });
            }
            state.lanes.push(lane);
        }
        ["target", format, mask, blend @ ..] => {
            let blend = match blend {
                [] => None,
                [a, b, c, d, e, f] => Some(BlendState { color: component(&[a, b, c])?, alpha: component(&[d, e, f])? }),
                _ => return None,
            };
            state.targets.push(Some(ColorTargetState { format: texture_format(format)?, blend, write_mask: ColorWrites::from_bits(mask.parse().ok()?)? }));
        }
        ["depth", format, write, test, bias, slope, clamp] => {
            state.depth = Some(DepthStencilState {
                format: texture_format(format)?,
                depth_write_enabled: Some(*write == "1"),
                depth_compare: Some(compare(test)?),
                stencil: StencilState::default(),
                bias: DepthBiasState { constant: bias.parse().ok()?, slope_scale: slope.parse().ok()?, clamp: clamp.parse().ok()? },
            });
        }
        ["stencil", read, write, faces @ ..] if faces.len() == 8 => {
            let depth = state.depth.as_mut()?;
            depth.stencil = StencilState { front: stencil_face(&faces[..4])?, back: stencil_face(&faces[4..])?, read_mask: read.parse().ok()?, write_mask: write.parse().ok()? };
        }
        ["shape", topology, strip, front, cull] => {
            state.shape = PrimitiveState {
                topology: match *topology {
                    "point-list" => PrimitiveTopology::PointList,
                    "line-list" => PrimitiveTopology::LineList,
                    "line-strip" => PrimitiveTopology::LineStrip,
                    "triangle-list" => PrimitiveTopology::TriangleList,
                    "triangle-strip" => PrimitiveTopology::TriangleStrip,
                    _ => return None,
                },
                strip_index_format: (*strip == "1").then_some(IndexFormat::Uint32),
                front_face: if *front == "cw" { FrontFace::Cw } else { FrontFace::Ccw },
                cull_mode: match *cull {
                    "front" => Some(Face::Front),
                    "back" => Some(Face::Back),
                    _ => None,
                },
                ..PrimitiveState::default()
            };
        }
        ["vertex", name] => state.vertex = (*name).to_string(),
        ["fragment", name] => state.fragment = Some((*name).to_string()),
        ["compute", name] => state.compute = Some((*name).to_string()),
        _ => return None,
    }
    Some(())
}

impl State {
    pub fn read(text: &str) -> Result<Self, String> {
        let mut state = Self::default();
        for own in text.lines() {
            let words: Vec<&str> = own.split_ascii_whitespace().collect();
            if !words.is_empty() && line(&mut state, &words).is_none() {
                return Err(format!("no pipeline state is known of: {own}"));
            }
        }
        Ok(state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_state_is_read_line_by_line() {
        let state = State::read(
            "bind 0 0 3 dynamic\nbind 1 2 2 texture f32 2d-array\nlane 24 vertex 0:float32x3:0 1:snorm8x4:12\nlane 0 instance 2:uint32x2:0\ntarget rgba16float 15 add one one-minus-src-alpha add one one\ndepth depth32float 1 less-equal 0 0 0\nshape triangle-list 0 ccw back\nvertex vertex_\nfragment fragment_",
        )
        .unwrap();
        assert_eq!(state.groups[0].len(), 1);
        assert_eq!(state.lanes[0].attributes[1].offset, 12);
        assert_eq!(state.lanes[1].stride, 0);
        assert!(state.targets[0].as_ref().unwrap().blend.is_some());
        assert_eq!(state.depth.unwrap().depth_compare, Some(CompareFunction::LessEqual));
        assert_eq!(state.shape.cull_mode, Some(Face::Back));
    }

    #[test]
    fn a_line_nobody_knows_is_an_error_that_names_it() {
        assert!(State::read("target rgba9unorm 15").unwrap_err().contains("rgba9unorm"));
    }
}
