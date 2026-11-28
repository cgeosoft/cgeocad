//! Bind group layouts, shader modules and render pipelines.

use crate::context::Gpu;
use crate::instance::INSTANCE_LAYOUT;
use crate::mesh::MESH_LAYOUT;
use crate::overlay::PATH_LAYOUT;
use crate::target::{COLOR_FORMAT, DEPTH_FORMAT};
use wgpu::{CompareFunction as Cmp, StencilOperation as Op};

/// The format of the shadow map.
pub(crate) const SHADOW_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

const COMMON: &str = include_str!("shaders/common.wgsl");

fn module(gpu: &Gpu, label: &str, src: &str) -> wgpu::ShaderModule {
    gpu.device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(label),
            source: wgpu::ShaderSource::Wgsl(format!("{COMMON}\n{src}").into()),
        })
}

/// The layouts and shader modules. They do not depend on the target.
pub(crate) struct Layouts {
    pub globals: wgpu::BindGroupLayout,
    pub draw: wgpu::BindGroupLayout,
    pub segs: wgpu::BindGroupLayout,
    mesh_layout: wgpu::PipelineLayout,
    line_layout: wgpu::PipelineLayout,
    mesh: wgpu::ShaderModule,
    line: wgpu::ShaderModule,
    path: wgpu::ShaderModule,
    fill: wgpu::ShaderModule,
}

impl Layouts {
    pub fn new(gpu: &Gpu) -> Layouts {
        let dev = &gpu.device;
        let vf = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
        let globals = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: vf,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
            ],
        });
        let draw = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("draw"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: vf,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let segs = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("segments"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let mesh_layout = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("mesh"),
            bind_group_layouts: &[Some(&globals), Some(&draw)],
            immediate_size: 0,
        });
        let line_layout = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("line"),
            bind_group_layouts: &[Some(&globals), Some(&draw), Some(&segs)],
            immediate_size: 0,
        });
        Layouts {
            mesh: module(gpu, "mesh", include_str!("shaders/mesh.wgsl")),
            line: module(gpu, "line", include_str!("shaders/line.wgsl")),
            path: module(gpu, "path", include_str!("shaders/path.wgsl")),
            fill: module(gpu, "fill", include_str!("shaders/fill.wgsl")),
            globals,
            draw,
            segs,
            mesh_layout,
            line_layout,
        }
    }
}

/// The depth and stencil state of a pipeline.
#[derive(Clone, Copy)]
struct Depth {
    write: bool,
    compare: Cmp,
    /// Front and back stencil faces, and the write mask.
    stencil: Option<(wgpu::StencilFaceState, wgpu::StencilFaceState)>,
    bias: bool,
}

const DEPTH: Depth = Depth {
    write: true,
    compare: Cmp::LessEqual,
    stencil: None,
    bias: false,
};

fn depth_state(d: Depth, format: wgpu::TextureFormat) -> wgpu::DepthStencilState {
    let stencil = match d.stencil {
        Some((front, back)) => wgpu::StencilState {
            front,
            back,
            read_mask: 0xff,
            write_mask: 0xff,
        },
        None => wgpu::StencilState::default(),
    };
    wgpu::DepthStencilState {
        format,
        depth_write_enabled: Some(d.write),
        depth_compare: Some(d.compare),
        stencil,
        // The polygon offset of 0.8: the lines on the faces stay in front.
        bias: if d.bias {
            wgpu::DepthBiasState {
                constant: 2,
                slope_scale: 1.0,
                clamp: 0.0,
            }
        } else {
            wgpu::DepthBiasState::default()
        },
    }
}

fn face(compare: Cmp, fail: Op, depth_fail: Op, pass: Op) -> wgpu::StencilFaceState {
    wgpu::StencilFaceState {
        compare,
        fail_op: fail,
        depth_fail_op: depth_fail,
        pass_op: pass,
    }
}

/// Blending of the color as `glBlendFunc(SRC_ALPHA, ONE_MINUS_SRC_ALPHA)`
/// of 0.8. The alpha adds as "over", so an opaque background stays opaque
/// when egui shows the texture.
const BLEND: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::SrcAlpha,
        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
        operation: wgpu::BlendOperation::Add,
    },
};

/// The render pipelines for one sample count.
pub(crate) struct Pipelines {
    pub samples: u32,
    pub mesh: wgpu::RenderPipeline,
    pub mesh_clear: wgpu::RenderPipeline,
    pub count: wgpu::RenderPipeline,
    pub cap: wgpu::RenderPipeline,
    pub reset: wgpu::RenderPipeline,
    pub line: wgpu::RenderPipeline,
    pub line_over: wgpu::RenderPipeline,
    pub line_front: wgpu::RenderPipeline,
    pub edge: wgpu::RenderPipeline,
    /// The edges without the depth test: the hidden edges of a selected
    /// instance.
    pub edge_over: wgpu::RenderPipeline,
    pub path: wgpu::RenderPipeline,
    pub path_clear: wgpu::RenderPipeline,
    pub gradient: wgpu::RenderPipeline,
    pub ground: wgpu::RenderPipeline,
}

struct Spec<'a> {
    label: &'a str,
    layout: &'a wgpu::PipelineLayout,
    module: &'a wgpu::ShaderModule,
    vs: &'a str,
    fs: Option<&'a str>,
    buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
    depth: Depth,
    color: bool,
}

fn pipeline(gpu: &Gpu, s: Spec, samples: u32) -> wgpu::RenderPipeline {
    let mask = if s.color {
        wgpu::ColorWrites::ALL
    } else {
        wgpu::ColorWrites::empty()
    };
    let targets = [Some(wgpu::ColorTargetState {
        format: COLOR_FORMAT,
        blend: Some(BLEND),
        write_mask: mask,
    })];
    gpu.device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(s.label),
            layout: Some(s.layout),
            vertex: wgpu::VertexState {
                module: s.module,
                entry_point: Some(s.vs),
                compilation_options: Default::default(),
                buffers: s.buffers,
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(depth_state(s.depth, DEPTH_FORMAT)),
            multisample: wgpu::MultisampleState {
                count: samples,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            fragment: s.fs.map(|fs| wgpu::FragmentState {
                module: s.module,
                entry_point: Some(fs),
                compilation_options: Default::default(),
                targets: &targets,
            }),
            multiview_mask: None,
            cache: None,
        })
}

impl Pipelines {
    pub fn new(gpu: &Gpu, l: &Layouts, samples: u32) -> Pipelines {
        let mesh_bufs = [Some(MESH_LAYOUT), Some(INSTANCE_LAYOUT)];
        let inst_bufs = [Some(INSTANCE_LAYOUT)];
        let path_bufs = [Some(PATH_LAYOUT)];
        let ground_bufs = [Some(wgpu::VertexBufferLayout {
            array_stride: 12,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3],
        })];
        let mesh = |label, depth, fs, color| Spec {
            label,
            layout: &l.mesh_layout,
            module: &l.mesh,
            vs: "vs_mesh",
            fs,
            buffers: &mesh_bufs,
            depth,
            color,
        };
        let line = |label, vs, buffers, depth| Spec {
            label,
            layout: &l.line_layout,
            module: &l.line,
            vs,
            fs: Some("fs_line"),
            buffers,
            depth,
            color: true,
        };
        let keep = Op::Keep;
        let count_depth = Depth {
            write: false,
            compare: Cmp::Always,
            stencil: Some((
                face(Cmp::Always, keep, keep, Op::IncrementWrap),
                face(Cmp::Always, keep, keep, Op::DecrementWrap),
            )),
            bias: false,
        };
        let not_zero = face(Cmp::NotEqual, keep, Op::Zero, Op::Zero);
        let cap_depth = Depth {
            stencil: Some((not_zero, not_zero)),
            bias: true,
            ..DEPTH
        };
        let zero = face(Cmp::Always, Op::Zero, Op::Zero, Op::Zero);
        let reset_depth = Depth {
            write: false,
            compare: Cmp::Always,
            stencil: Some((zero, zero)),
            bias: false,
        };
        let no_depth = Depth {
            write: false,
            compare: Cmp::Always,
            stencil: None,
            bias: false,
        };
        let test_only = Depth {
            write: false,
            ..DEPTH
        };
        let fill = |label, fs: Option<&'static str>, depth, color| Spec {
            label,
            layout: &l.mesh_layout,
            module: &l.fill,
            vs: "vs_fill",
            fs,
            buffers: &[],
            depth,
            color,
        };
        let biased = Depth {
            bias: true,
            ..DEPTH
        };
        let biased_clear = Depth {
            write: false,
            bias: true,
            ..DEPTH
        };
        Pipelines {
            samples,
            mesh: pipeline(gpu, mesh("mesh", biased, Some("fs_mesh"), true), samples),
            mesh_clear: pipeline(
                gpu,
                mesh("mesh clear", biased_clear, Some("fs_mesh"), true),
                samples,
            ),
            count: pipeline(
                gpu,
                mesh("cap count", count_depth, Some("fs_mesh"), false),
                samples,
            ),
            cap: pipeline(gpu, mesh("cap", cap_depth, Some("fs_mesh"), true), samples),
            reset: pipeline(
                gpu,
                fill("stencil reset", Some("fs_none"), reset_depth, false),
                samples,
            ),
            line: pipeline(gpu, line("line", "vs_seg", &[], DEPTH), samples),
            line_over: pipeline(gpu, line("line over", "vs_seg", &[], no_depth), samples),
            line_front: pipeline(gpu, line("line front", "vs_seg", &[], test_only), samples),
            edge: pipeline(gpu, line("edge", "vs_edge", &inst_bufs, DEPTH), samples),
            edge_over: pipeline(
                gpu,
                line("edge over", "vs_edge", &inst_bufs, no_depth),
                samples,
            ),
            path: pipeline(
                gpu,
                Spec {
                    label: "path",
                    layout: &l.mesh_layout,
                    module: &l.path,
                    vs: "vs_path",
                    fs: Some("fs_path"),
                    buffers: &path_bufs,
                    depth: DEPTH,
                    color: true,
                },
                samples,
            ),
            path_clear: pipeline(
                gpu,
                Spec {
                    label: "path clear",
                    layout: &l.mesh_layout,
                    module: &l.path,
                    vs: "vs_path",
                    fs: Some("fs_path"),
                    buffers: &path_bufs,
                    depth: test_only,
                    color: true,
                },
                samples,
            ),
            gradient: pipeline(
                gpu,
                fill("gradient", Some("fs_gradient"), no_depth, true),
                samples,
            ),
            ground: pipeline(
                gpu,
                Spec {
                    label: "ground",
                    layout: &l.mesh_layout,
                    module: &l.fill,
                    vs: "vs_ground",
                    fs: Some("fs_ground"),
                    buffers: &ground_bufs,
                    depth: test_only,
                    color: true,
                },
                samples,
            ),
        }
    }
}

/// The depth-only pipeline of the shadow map.
pub(crate) fn shadow_pipeline(gpu: &Gpu, l: &Layouts) -> wgpu::RenderPipeline {
    let bufs = [Some(MESH_LAYOUT), Some(INSTANCE_LAYOUT)];
    gpu.device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow"),
            layout: Some(&l.mesh_layout),
            vertex: wgpu::VertexState {
                module: &l.mesh,
                entry_point: Some("vs_shadow"),
                compilation_options: Default::default(),
                buffers: &bufs,
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: SHADOW_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(Cmp::LessEqual),
                stencil: Default::default(),
                bias: wgpu::DepthBiasState {
                    constant: 2,
                    slope_scale: 2.0,
                    clamp: 0.0,
                },
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &l.mesh,
                entry_point: Some("fs_shadow"),
                compilation_options: Default::default(),
                targets: &[],
            }),
            multiview_mask: None,
            cache: None,
        })
}
