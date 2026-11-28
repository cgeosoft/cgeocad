//! The passes of one frame: the shadow pass and the main pass. The order of
//! the main pass is the order of 0.8: background, grid and lines, overlay
//! steps, opaque instances, cut faces, wireframe, transparent instances,
//! overlay items, section outlines.

use crate::caps::{self, CAP_SHADE, Placed};
use crate::context::Gpu;
use crate::draw::{DrawParams, Globals};
use crate::instance::{InstanceRaw, RAW_CAP, RAW_HOVER, RAW_SELECTED};
use crate::lines::{SEG_VERTICES, SegRaw, Segment};
use crate::mesh::MeshVertex;
use crate::renderer::{Background, Frame, FrameInfo, LabelSpot, Renderer};
use crate::shadow;
use crate::target::Target;
use glam::{Mat4, Vec2};

/// The color of the section plane outlines.
const OUTLINE: [f32; 3] = [0.35, 0.72, 1.0];

const INST_SIZE: u64 = std::mem::size_of::<InstanceRaw>() as u64;

/// A transparent instance or a cap instance of the tail of the instance
/// buffer.
struct Tail {
    raw: Vec<InstanceRaw>,
    /// (mesh index, slot) of each transparent instance, back to front.
    clear: Vec<(usize, u32)>,
}

impl Renderer {
    /// Records the frame into `enc`. The caller submits it.
    pub fn encode(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        frame: &Frame,
    ) -> FrameInfo {
        let size = target.size();
        let pi = self.pipes_for(gpu, target.samples());
        let planes = &frame.section.planes[..frame.section.planes.len().min(crate::MAX_PLANES)];
        let np = planes.len();
        let all = (1u32 << np) - 1;
        self.lay_out(gpu, frame.mesh_alpha);

        // The opaque instances with their world bounds.
        let layout = self.layout.as_ref().expect("laid out");
        let opaque_len = layout.slots.len() as u32;
        let need_caps = frame.show_mesh && frame.caps && np > 0;
        let placed: Vec<Placed> = if need_caps || frame.shadow.is_some() {
            (layout.slots.iter().zip(&layout.bounds).enumerate())
                .map(|(slot, (&i, &(min, max)))| Placed {
                    slot: slot as u32,
                    inst: &self.instances[i as usize],
                    min,
                    max,
                })
                .collect()
        } else {
            Vec::new()
        };

        // The transparent instances, from back to front.
        let mut clear: Vec<(f32, usize)> = (self.instances.iter().enumerate())
            .filter(|(_, i)| {
                let a = i.alpha_in(frame.mesh_alpha);
                i.visible() && a > 0.0 && a < 1.0 && self.mesh(i.mesh).is_some()
            })
            .map(|(k, i)| {
                let m = self.mesh(i.mesh).unwrap();
                let at = i.transform.transform_point3((m.min + m.max) * 0.5);
                (at.distance_squared(frame.eye), k)
            })
            .collect();
        clear.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut tail = Tail {
            raw: Vec::new(),
            clear: Vec::new(),
        };
        for (n, &(_, k)) in clear.iter().enumerate() {
            let inst = &self.instances[k];
            tail.raw
                .push(InstanceRaw::of(inst, inst.alpha_in(frame.mesh_alpha)));
            tail.clear
                .push((inst.mesh.0 as usize, opaque_len + n as u32));
        }

        // The selected instances that show: (mesh index, slot).
        let mut selected: Vec<(usize, u32)> = Vec::new();
        for &(mesh, a, b) in &layout.runs {
            for slot in a..b {
                let inst = &self.instances[layout.slots[slot as usize] as usize];
                if inst.flags.has(crate::Flags::SELECTED) {
                    selected.push((mesh.0 as usize, slot));
                }
            }
        }
        for (n, &(_, k)) in clear.iter().enumerate() {
            let inst = &self.instances[k];
            if inst.flags.has(crate::Flags::SELECTED) {
                selected.push((inst.mesh.0 as usize, opaque_len + n as u32));
            }
        }

        // The cut faces.
        let groups = if need_caps {
            caps::groups(&placed, planes)
        } else {
            Vec::new()
        };
        let mut quads: Vec<MeshVertex> = Vec::new();
        let cap_first = opaque_len + tail.raw.len() as u32;
        for g in &groups {
            let c = caps::shifted(planes[g.plane], g.inst.clip_shift);
            caps::cap_quad(c, g.min, g.max, &mut quads);
            let mut f = RAW_CAP;
            if g.inst.flags.has(crate::Flags::SELECTED) {
                f |= RAW_SELECTED;
            }
            if g.inst.flags.has(crate::Flags::HOVER) {
                f |= RAW_HOVER;
            }
            let dark = g.inst.color.map(|c| c * CAP_SHADE);
            tail.raw.push(InstanceRaw::new(
                Mat4::IDENTITY,
                dark,
                1.0,
                g.inst.clip_shift,
                f,
            ));
        }
        let shadow_bounds = frame.shadow.and_then(|s| {
            let mut it = placed
                .iter()
                .filter(|p| !p.inst.flags.has(crate::Flags::GHOST));
            let first = it.next()?;
            let (mut lo, mut hi) = (first.min, first.max);
            for p in it {
                lo = lo.min(p.min);
                hi = hi.max(p.max);
            }
            lo.z = lo.z.min(s.ground_z);
            Some((lo, hi, s))
        });
        drop(placed);

        let at = opaque_len as u64 * INST_SIZE;
        if self
            .inst_buf
            .write(gpu, at, bytemuck::cast_slice(&tail.raw))
        {
            self.layout = None;
            self.lay_out(gpu, frame.mesh_alpha);
            self.inst_buf
                .write(gpu, at, bytemuck::cast_slice(&tail.raw));
        }
        self.caps_buf.write(gpu, 0, bytemuck::cast_slice(&quads));

        // The globals.
        let mut plane_arr = [[0.0f32; 4]; 3];
        for (k, p) in planes.iter().enumerate() {
            plane_arr[k] = p.to_array();
        }
        let light_vp =
            shadow_bounds.map_or(Mat4::IDENTITY, |(lo, hi, _)| shadow::light_matrix(lo, hi));
        let sun = shadow::sun();
        let g = Globals {
            view_proj: frame.view_proj.to_cols_array_2d(),
            light_vp: light_vp.to_cols_array_2d(),
            eye: frame.eye.extend(1.0).to_array(),
            viewport: [size.0 as f32, size.1 as f32, frame.line_scale, 0.0],
            planes: plane_arr,
            light: sun
                .extend(if shadow_bounds.is_some() { 1.0 } else { 0.0 })
                .to_array(),
            info: [np as u32, (frame.caps && np > 0) as u32, 0, 0],
            ground: [
                frame.shadow.map_or(0.0, |s| s.ground_z),
                frame.shadow.map_or(0.0, |s| s.strength),
                1.0 / shadow::SHADOW_SIZE as f32,
                0.0,
            ],
        };
        gpu.queue
            .write_buffer(&self.globals, 0, bytemuck::bytes_of(&g));
        if let Some((lo, hi, s)) = shadow_bounds {
            let q = shadow::ground_quad(lo, hi, s.ground_z);
            gpu.queue
                .write_buffer(&self.ground_buf, 0, bytemuck::cast_slice(&q));
        }

        // The lines of the frame, then the outlines.
        let mut segs: Vec<SegRaw> = frame.lines.iter().map(SegRaw::new).collect();
        let lines_end = segs.len() as u32;
        for r in &frame.section.outlines {
            for k in 0..4 {
                segs.push(SegRaw::new(&Segment::new(
                    r[k],
                    r[(k + 1) % 4],
                    OUTLINE,
                    1.0,
                )));
            }
        }
        let outline_range = lines_end..segs.len() as u32;
        self.frame_segs.write(gpu, &self.layouts.segs, &segs);

        // The draw slots.
        self.slots.clear();
        let plain = self.slots.push(DrawParams::plain(0));
        let cut = self.slots.push(DrawParams::plain(np));
        let background = match frame.background {
            Background::Gradient(top, bottom) => Some(self.slots.push(DrawParams {
                color: [top[0], top[1], top[2], 1.0],
                color2: [bottom[0], bottom[1], bottom[2], 1.0],
                ..DrawParams::plain(0)
            })),
            _ => None,
        };
        let old_steps = self.slots.push(DrawParams {
            tint: 0.8,
            ..DrawParams::plain(np)
        });
        let new_steps = self.slots.push(DrawParams {
            tint: 1.1,
            ..DrawParams::plain(np)
        });
        let faces = self.slots.push(DrawParams {
            mode: 1,
            ..DrawParams::plain(0)
        });
        let edges = self.slots.push(DrawParams {
            alpha: 0.6,
            ..DrawParams::plain(np)
        });
        let behind = self.slots.push(DrawParams {
            alpha: 0.35,
            ..DrawParams::plain(0)
        });
        let front = self.slots.push(DrawParams {
            alpha: 0.6,
            ..DrawParams::plain(0)
        });
        // The outline of the selected instances: white lines with a dark
        // border show on a part of any color. The hidden edges are faint.
        let outline = |color: [f32; 4], width: f32| DrawParams {
            mode: 2,
            color,
            color2: [width, 0.0, 0.0, 0.0],
            ..DrawParams::plain(np)
        };
        let select_hidden = self.slots.push(outline([1.0, 1.0, 1.0, 0.2], 1.5));
        let select_border = self.slots.push(outline([0.0, 0.0, 0.0, 0.55], 4.5));
        let select_line = self.slots.push(outline([1.0, 1.0, 1.0, 1.0], 2.0));
        let cap_slots: Vec<(u32, u32)> = groups
            .iter()
            .map(|g| {
                let only = self.slots.push(DrawParams {
                    mask: 1 << g.plane,
                    ..DrawParams::plain(np)
                });
                let others = self.slots.push(DrawParams {
                    mask: all & !(1 << g.plane),
                    ..DrawParams::plain(np)
                });
                (only, others)
            })
            .collect();
        self.slots.upload(gpu, &self.layouts.draw);

        let mut draws = 0u32;
        let layout = self.layout.as_ref().expect("laid out");

        // The shadow pass.
        if shadow_bounds.is_some() {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadow"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow.view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.shadow_pipe);
            pass.set_bind_group(0, &self.globals_plain, &[]);
            pass.set_bind_group(1, &self.slots.bind, &[cut]);
            pass.set_vertex_buffer(1, self.inst_buf.buf.slice(..));
            for &(mesh, a, b) in &layout.runs {
                let m = self.meshes[mesh.0 as usize].as_ref().unwrap();
                let ghosts = (a..b).any(|s| {
                    self.instances[layout.slots[s as usize] as usize]
                        .flags
                        .has(crate::Flags::GHOST)
                });
                pass.set_vertex_buffer(0, m.vertices.slice(..));
                if ghosts {
                    for s in a..b {
                        let inst = &self.instances[layout.slots[s as usize] as usize];
                        if !inst.flags.has(crate::Flags::GHOST) {
                            pass.draw(0..m.count, s..s + 1);
                            draws += 1;
                        }
                    }
                } else {
                    pass.draw(0..m.count, a..b);
                    draws += 1;
                }
            }
        }

        // The main pass.
        let (color_view, resolve) = target.color_attachment();
        let clear = match frame.background {
            Background::Solid(c) => wgpu::Color {
                r: c[0] as f64,
                g: c[1] as f64,
                b: c[2] as f64,
                a: c[3] as f64,
            },
            _ => wgpu::Color::TRANSPARENT,
        };
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("view"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color_view,
                depth_slice: None,
                resolve_target: resolve,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(clear),
                    store: if resolve.is_some() {
                        wgpu::StoreOp::Discard
                    } else {
                        wgpu::StoreOp::Store
                    },
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: target.depth_view(),
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0),
                    store: wgpu::StoreOp::Discard,
                }),
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        let p = &self.pipes[pi];
        let globals = if shadow_bounds.is_some() {
            &self.globals_bind
        } else {
            &self.globals_plain
        };
        pass.set_bind_group(0, globals, &[]);

        if let Some(slot) = background {
            pass.set_pipeline(&p.gradient);
            pass.set_bind_group(1, &self.slots.bind, &[slot]);
            pass.draw(0..3, 0..1);
            draws += 1;
        }

        // Grid and lines.
        if lines_end > 0 {
            pass.set_pipeline(&p.line);
            pass.set_bind_group(1, &self.slots.bind, &[plain]);
            pass.set_bind_group(2, &self.frame_segs.bind, &[]);
            pass.draw(0..lines_end * SEG_VERTICES, 0..1);
            draws += 1;
        }

        // The ground shadow.
        if shadow_bounds.is_some() {
            pass.set_pipeline(&p.ground);
            pass.set_bind_group(1, &self.slots.bind, &[plain]);
            pass.set_vertex_buffer(0, self.ground_buf.slice(..));
            pass.draw(0..6, 0..1);
            draws += 1;
        }

        // The overlay steps.
        if let (Some(o), Some(step)) = (&self.overlay, frame.overlay_step)
            && let (Some(v), Some(ix)) = (&o.vertices, &o.indices)
            && !o.step_ends.is_empty()
        {
            let step = step.min(o.step_ends.len() - 1);
            let end = o.step_ends[step];
            let start = if step == 0 { 0 } else { o.step_ends[step - 1] };
            pass.set_pipeline(&p.path);
            pass.set_vertex_buffer(0, v.slice(..));
            pass.set_index_buffer(ix.slice(..), wgpu::IndexFormat::Uint32);
            for (range, slot) in [(0..start, old_steps), (start..end, new_steps)] {
                if !range.is_empty() {
                    pass.set_bind_group(1, &self.slots.bind, &[slot]);
                    pass.draw_indexed(range, 0, 0..1);
                    draws += 1;
                }
            }
        }

        if frame.show_mesh {
            pass.set_vertex_buffer(1, self.inst_buf.buf.slice(..));
            // Opaque instances, one draw for each mesh.
            pass.set_pipeline(&p.mesh);
            pass.set_bind_group(1, &self.slots.bind, &[cut]);
            for &(mesh, a, b) in &layout.runs {
                let m = self.meshes[mesh.0 as usize].as_ref().unwrap();
                pass.set_vertex_buffer(0, m.vertices.slice(..));
                pass.draw(0..m.count, a..b);
                draws += 1;
            }

            // The cut faces.
            for (k, g) in groups.iter().enumerate() {
                let (only, others) = cap_slots[k];
                let [x, y, w, h] = caps::screen_rect(frame.view_proj, g.min, g.max, size);
                if w == 0 || h == 0 {
                    continue;
                }
                pass.set_scissor_rect(x, y, w, h);
                pass.set_pipeline(&p.reset);
                pass.set_bind_group(1, &self.slots.bind, &[plain]);
                pass.draw(0..3, 0..1);
                pass.set_pipeline(&p.count);
                pass.set_bind_group(1, &self.slots.bind, &[only]);
                let mut members = g.members.clone();
                members.sort_unstable();
                let mut n = 0;
                while n < members.len() {
                    let s = members[n];
                    let mesh = self.instances[layout.slots[s as usize] as usize].mesh;
                    let mut e = n + 1;
                    while e < members.len()
                        && members[e] == members[e - 1] + 1
                        && self.instances[layout.slots[members[e] as usize] as usize].mesh == mesh
                    {
                        e += 1;
                    }
                    let m = self.meshes[mesh.0 as usize].as_ref().unwrap();
                    pass.set_vertex_buffer(0, m.vertices.slice(..));
                    pass.draw(0..m.count, s..members[e - 1] + 1);
                    draws += 1;
                    n = e;
                }
                pass.set_pipeline(&p.cap);
                pass.set_bind_group(1, &self.slots.bind, &[others]);
                pass.set_vertex_buffer(0, self.caps_buf.buf.slice(..));
                let ci = cap_first + k as u32;
                pass.draw(k as u32 * 6..k as u32 * 6 + 6, ci..ci + 1);
                draws += 3;
            }
            if !groups.is_empty() {
                pass.set_scissor_rect(0, 0, size.0, size.1);
            }

            // The wireframe of the opaque instances.
            if frame.wireframe {
                pass.set_pipeline(&p.edge);
                pass.set_bind_group(1, &self.slots.bind, &[edges]);
                pass.set_vertex_buffer(0, self.inst_buf.buf.slice(..));
                for &(mesh, a, b) in &layout.runs {
                    let m = self.meshes[mesh.0 as usize].as_ref().unwrap();
                    pass.set_bind_group(2, &m.edges.bind, &[]);
                    pass.draw(0..m.edges.len * SEG_VERTICES, a..b);
                    draws += 1;
                }
                pass.set_vertex_buffer(1, self.inst_buf.buf.slice(..));
            }

            // Transparent instances, back to front, without depth writes.
            if !tail.clear.is_empty() {
                pass.set_pipeline(&p.mesh_clear);
                pass.set_bind_group(1, &self.slots.bind, &[cut]);
                pass.set_vertex_buffer(1, self.inst_buf.buf.slice(..));
                for &(mesh, slot) in &tail.clear {
                    let m = self.meshes[mesh].as_ref().unwrap();
                    pass.set_vertex_buffer(0, m.vertices.slice(..));
                    pass.draw(0..m.count, slot..slot + 1);
                    draws += 1;
                }
            }

            // The outline of the selected instances, over all the meshes.
            if frame.show_mesh && !selected.is_empty() {
                pass.set_vertex_buffer(0, self.inst_buf.buf.slice(..));
                let steps = [
                    (&p.edge_over, select_hidden),
                    (&p.edge, select_border),
                    (&p.edge, select_line),
                ];
                for (pipe, slot) in steps {
                    pass.set_pipeline(pipe);
                    pass.set_bind_group(1, &self.slots.bind, &[slot]);
                    for &(mesh, at) in &selected {
                        let m = self.meshes[mesh].as_ref().unwrap();
                        pass.set_bind_group(2, &m.outline.bind, &[]);
                        pass.draw(0..m.outline.len * SEG_VERTICES, at..at + 1);
                        draws += 1;
                    }
                }
            }
        }

        // The overlay items.
        let mut labels = Vec::new();
        if let Some(o) = &self.overlay {
            if let (Some(v), Some(ix)) = (&o.vertices, &o.indices) {
                pass.set_vertex_buffer(0, v.slice(..));
                pass.set_index_buffer(ix.slice(..), wgpu::IndexFormat::Uint32);
                pass.set_bind_group(1, &self.slots.bind, &[faces]);
                for (range, pipe) in [
                    (o.faces.clone(), &p.path),
                    (o.clear_faces.clone(), &p.path_clear),
                ] {
                    if !range.is_empty() {
                        pass.set_pipeline(pipe);
                        pass.draw_indexed(range, 0, 0..1);
                        draws += 1;
                    }
                }
            }
            if o.segs.len > 0 {
                pass.set_pipeline(&p.line);
                pass.set_bind_group(1, &self.slots.bind, &[plain]);
                pass.set_bind_group(2, &o.segs.bind, &[]);
                pass.draw(0..o.segs.len * SEG_VERTICES, 0..1);
                draws += 1;
            }
            for (text, at) in &o.labels {
                let c = frame.view_proj * at.extend(1.0);
                if c.w <= 1e-6 {
                    continue;
                }
                let ndc = c.truncate() / c.w;
                labels.push(LabelSpot {
                    text: text.clone(),
                    pos: Vec2::new(
                        (ndc.x * 0.5 + 0.5) * size.0 as f32,
                        (0.5 - ndc.y * 0.5) * size.1 as f32,
                    ),
                    depth: ndc.z,
                });
            }
        }

        // The section outlines: faint behind the model, brighter in front.
        if !outline_range.is_empty() {
            pass.set_bind_group(2, &self.frame_segs.bind, &[]);
            let range = outline_range.start * SEG_VERTICES..outline_range.end * SEG_VERTICES;
            pass.set_pipeline(&p.line_over);
            pass.set_bind_group(1, &self.slots.bind, &[behind]);
            pass.draw(range.clone(), 0..1);
            pass.set_pipeline(&p.line_front);
            pass.set_bind_group(1, &self.slots.bind, &[front]);
            pass.draw(range, 0..1);
            draws += 2;
        }
        drop(pass);
        FrameInfo { labels, draws }
    }
}
