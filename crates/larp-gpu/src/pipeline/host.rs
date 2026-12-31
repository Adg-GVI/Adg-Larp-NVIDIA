//! Host pipelines for title pipelines (decision 0007, step 3): the
//! title's graphics state with the translated shaders, under a root
//! signature of our own that the translated shaders' bindings define
//! (`larp_shader::emit`): per stage one block of root constants for the
//! user data, root views for the title's root views, static samplers for
//! the immediate samplers, and directly indexed heaps.

use std::ffi::{CStr, CString};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use larp_shader::emit::{ROOT_CBV_SPACE, SAMPLER_SPACE, USER_DATA_SPACE};
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::PCSTR;

use super::{Shader, Translated};
use crate::host::host;

/// C3LIGHT: the side, in texels, of a cascade of the sun's shadow map by the title's quality level, low to ultra
/// (title+0x63deff8); a level past them has [`SUN_SIDE_ELSE`] (`FUN_141ce8bb0`).
const SUN_SIDES: [u32; 4] = [1536, 1280, 2048, 4096];
const SUN_SIDE_ELSE: u32 = 1024;
/// The title's own level.
const SUN_HIGH: usize = 2;

/// C3LIGHT: the cascades' side this run's renderer makes at each reset, and the one a turn of the setting makes in between
/// (`LARP_SET_TURNS`; 0: none): what [`GraphicsState::shadow_after_reset`] goes by.
static SUN_MAPS: [AtomicU32; 2] = [AtomicU32::new(SUN_SIDES[SUN_HIGH]), AtomicU32::new(0)];

/// C3LIGHT: the two sides by the setting's numbers (`directional_shadow_quality`; `None`: the title's own level, no turn).
fn sun_sides(own: Option<f64>, turn: Option<f64>) -> [u32; 2] {
    let side = |level: f64| {
        SUN_SIDES.iter().enumerate().find(|(i, _)| *i as f64 == level).map_or(SUN_SIDE_ELSE, |(_, side)| *side)
    };
    [own.map_or(SUN_SIDES[SUN_HIGH], side), turn.map_or(0, side)]
}

/// C3LIGHT: says which levels of the sun's shadows this run has: its own, and the one its turns take. To be said before the
/// first pipelines are made ahead.
pub fn sun_shadows(own: Option<f64>, turn: Option<f64>) {
    let sides = sun_sides(own, turn);
    for (at, side) in SUN_MAPS.iter().zip(sides) {
        at.store(side, Relaxed);
    }
    tracing::info!(
        side = sides[0],
        turns = sides[1],
        "sun shadows: the texels of a cascade's side in this run, and in the setting's turns (0: none); their pipelines are \
         made ahead with 1024 / side of the bias the title's first ones have"
    );
}

/// A stream's graphics state, owned (the title's stream lives only for the
/// creation call). Subobjects the stream leaves out keep D3D12's defaults.
pub(crate) struct GraphicsState {
    blend: D3D12_BLEND_DESC,
    sample_mask: u32,
    rasterizer: D3D12_RASTERIZER_DESC,
    /// C3LMB: the bias as the title gives it, and whether its depth has 16 bits (`scale_bias`).
    title_bias: i32,
    d16: bool,
    depth: D3D12_DEPTH_STENCIL_DESC,
    depth_bounds: bool,
    /// Input elements, their names pointing into `names`.
    inputs: Vec<D3D12_INPUT_ELEMENT_DESC>,
    names: Vec<CString>,
    strip_cut: D3D12_INDEX_BUFFER_STRIP_CUT_VALUE,
    pub(crate) topology: D3D12_PRIMITIVE_TOPOLOGY_TYPE,
    pub(crate) targets: D3D12_RT_FORMAT_ARRAY,
    depth_format: DXGI_FORMAT,
    samples: DXGI_SAMPLE_DESC,
}

/// The console's 16-bit depth with stencil, hosted as D24_UNORM_S8_UINT (`resource::pc_format`).
const D16_S8: u32 = 118;

/// A step of the title's bias on 16-bit depth is 256 steps of the 24-bit depth that holds it here
/// (C3LMB, from larp-more-better v0.8.1, there from Beer; GPL-3.0-or-later).
fn d16_bias(bias: i32) -> i32 {
    bias.saturating_mul(256)
}

/// `LARP_D16_BIAS=0`: the bias as the title gives it.
fn d16_bias_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !matches!(std::env::var("LARP_D16_BIAS").ok().as_deref().map(str::trim), Some("0" | "off")))
}

impl Default for GraphicsState {
    fn default() -> Self {
        let target = D3D12_RENDER_TARGET_BLEND_DESC {
            SrcBlend: D3D12_BLEND_ONE,
            DestBlend: D3D12_BLEND_ZERO,
            BlendOp: D3D12_BLEND_OP_ADD,
            SrcBlendAlpha: D3D12_BLEND_ONE,
            DestBlendAlpha: D3D12_BLEND_ZERO,
            BlendOpAlpha: D3D12_BLEND_OP_ADD,
            LogicOp: D3D12_LOGIC_OP_NOOP,
            RenderTargetWriteMask: D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
            ..Default::default()
        };
        let keep = D3D12_DEPTH_STENCILOP_DESC {
            StencilFailOp: D3D12_STENCIL_OP_KEEP,
            StencilDepthFailOp: D3D12_STENCIL_OP_KEEP,
            StencilPassOp: D3D12_STENCIL_OP_KEEP,
            StencilFunc: D3D12_COMPARISON_FUNC_ALWAYS,
        };
        GraphicsState {
            title_bias: 0,
            d16: false,
            blend: D3D12_BLEND_DESC {
                RenderTarget: [target; 8],
                ..Default::default()
            },
            sample_mask: u32::MAX,
            rasterizer: D3D12_RASTERIZER_DESC {
                FillMode: D3D12_FILL_MODE_SOLID,
                CullMode: D3D12_CULL_MODE_BACK,
                DepthClipEnable: true.into(),
                ..Default::default()
            },
            depth: D3D12_DEPTH_STENCIL_DESC {
                DepthEnable: true.into(),
                DepthWriteMask: D3D12_DEPTH_WRITE_MASK_ALL,
                DepthFunc: D3D12_COMPARISON_FUNC_LESS,
                StencilReadMask: 0xff,
                StencilWriteMask: 0xff,
                FrontFace: keep,
                BackFace: keep,
                ..Default::default()
            },
            depth_bounds: false,
            inputs: Vec::new(),
            names: Vec::new(),
            strip_cut: D3D12_INDEX_BUFFER_STRIP_CUT_VALUE_DISABLED,
            topology: D3D12_PRIMITIVE_TOPOLOGY_TYPE_UNDEFINED,
            targets: D3D12_RT_FORMAT_ARRAY::default(),
            depth_format: DXGI_FORMAT_UNKNOWN,
            samples: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
        }
    }
}

/// Integer render target formats: D3D12 cannot blend into them.
fn integer_format(f: DXGI_FORMAT) -> bool {
    matches!(
        f,
        DXGI_FORMAT_R32G32B32A32_UINT
            | DXGI_FORMAT_R32G32B32A32_SINT
            | DXGI_FORMAT_R32G32B32_UINT
            | DXGI_FORMAT_R32G32B32_SINT
            | DXGI_FORMAT_R16G16B16A16_UINT
            | DXGI_FORMAT_R16G16B16A16_SINT
            | DXGI_FORMAT_R32G32_UINT
            | DXGI_FORMAT_R32G32_SINT
            | DXGI_FORMAT_R10G10B10A2_UINT
            | DXGI_FORMAT_R8G8B8A8_UINT
            | DXGI_FORMAT_R8G8B8A8_SINT
            | DXGI_FORMAT_R16G16_UINT
            | DXGI_FORMAT_R16G16_SINT
            | DXGI_FORMAT_R32_UINT
            | DXGI_FORMAT_R32_SINT
            | DXGI_FORMAT_R8G8_UINT
            | DXGI_FORMAT_R8G8_SINT
            | DXGI_FORMAT_R16_UINT
            | DXGI_FORMAT_R16_SINT
            | DXGI_FORMAT_R8_UINT
            | DXGI_FORMAT_R8_SINT
    )
}

/// The title's blend state as the host takes it: blending off on integer
/// render targets. The console ignores blending there, and titles leave it
/// on (the world sets it on an `R8_UINT` target), but D3D12 does not allow
/// it: vkd3d-proton refuses such a pipeline with `E_INVALIDARG` ("using
/// integer format is not supported"), and its draws are lost. With one
/// description for every target, each target gets its own copy so the
/// others keep theirs.
fn host_blend(blend: &D3D12_BLEND_DESC, targets: &D3D12_RT_FORMAT_ARRAY) -> D3D12_BLEND_DESC {
    let count = (targets.NumRenderTargets as usize).min(8);
    let per_target = blend.IndependentBlendEnable.as_bool();
    let blends = |i: usize| {
        blend.RenderTarget[if per_target { i } else { 0 }]
            .BlendEnable
            .as_bool()
    };
    if !(0..count).any(|i| integer_format(targets.RTFormats[i]) && blends(i)) {
        return *blend;
    }
    let mut host = *blend;
    if !per_target {
        host.IndependentBlendEnable = true.into();
        host.RenderTarget = [blend.RenderTarget[0]; 8];
    }
    for i in 0..count {
        if integer_format(targets.RTFormats[i]) {
            host.RenderTarget[i].BlendEnable = false.into();
        }
    }
    host
}

impl GraphicsState {
    /// Takes in one subobject of a stream: its type, then its data at +4
    /// (+8 for those holding pointers). Whether it took anything from it.
    ///
    /// # Safety
    /// `at` points at a whole subobject of type `kind`.
    pub(crate) unsafe fn read(&mut self, kind: u32, at: *const u8) -> bool {
        // SAFETY: the caller passes a whole subobject.
        unsafe {
            let data = at.add(4);
            match kind {
                8 => self.blend = data.cast::<D3D12_BLEND_DESC>().read_unaligned(),
                9 => self.sample_mask = data.cast::<u32>().read_unaligned(),
                10 => {
                    self.rasterizer = data.cast::<D3D12_RASTERIZER_DESC>().read_unaligned();
                    self.title_bias = self.rasterizer.DepthBias;
                    self.scale_bias();
                }
                11 => {
                    self.depth = data.cast::<D3D12_DEPTH_STENCIL_DESC>().read_unaligned();
                    self.depth_bounds = false;
                }
                21 => {
                    let d = data.cast::<D3D12_DEPTH_STENCIL_DESC1>().read_unaligned();
                    self.depth_bounds = d.DepthBoundsTestEnable.as_bool();
                    self.depth = D3D12_DEPTH_STENCIL_DESC {
                        DepthEnable: d.DepthEnable,
                        DepthWriteMask: d.DepthWriteMask,
                        DepthFunc: d.DepthFunc,
                        StencilEnable: d.StencilEnable,
                        StencilReadMask: d.StencilReadMask,
                        StencilWriteMask: d.StencilWriteMask,
                        FrontFace: d.FrontFace,
                        BackFace: d.BackFace,
                    };
                }
                12 => {
                    let layout = at.add(8).cast::<D3D12_INPUT_LAYOUT_DESC>().read_unaligned();
                    if layout.pInputElementDescs.is_null() {
                        return false;
                    }
                    let elements = std::slice::from_raw_parts(
                        layout.pInputElementDescs,
                        layout.NumElements as usize,
                    );
                    self.names = elements
                        .iter()
                        .map(|e| CStr::from_ptr(e.SemanticName.0.cast()).to_owned())
                        .collect();
                    self.inputs = elements
                        .iter()
                        .zip(&self.names)
                        .map(|(e, name)| D3D12_INPUT_ELEMENT_DESC {
                            SemanticName: PCSTR(name.as_ptr().cast()),
                            Format: DXGI_FORMAT(
                                crate::resource::pc_format(e.Format.0 as u32) as i32
                            ),
                            ..*e
                        })
                        .collect();
                }
                13 => {
                    self.strip_cut =
                        D3D12_INDEX_BUFFER_STRIP_CUT_VALUE(data.cast::<i32>().read_unaligned())
                }
                14 => {
                    self.topology =
                        D3D12_PRIMITIVE_TOPOLOGY_TYPE(data.cast::<i32>().read_unaligned())
                }
                15 => {
                    self.targets = data.cast::<D3D12_RT_FORMAT_ARRAY>().read_unaligned();
                    for f in &mut self.targets.RTFormats {
                        f.0 = crate::resource::target_format(crate::resource::pc_format(
                            f.0 as u32,
                        )) as i32;
                    }
                }
                16 => {
                    let f = data.cast::<u32>().read_unaligned();
                    self.depth_format = DXGI_FORMAT(crate::resource::pc_format(f) as i32);
                    self.d16 = f == D16_S8;
                    self.scale_bias();
                }
                17 => self.samples = data.cast::<DXGI_SAMPLE_DESC>().read_unaligned(),
                _ => return false,
            }
        }
        true
    }

    /// The bias in steps of the host's depth; the rasterizer and the depth format come in either order.
    fn scale_bias(&mut self) {
        self.rasterizer.DepthBias = if self.d16 && d16_bias_on() { d16_bias(self.title_bias) } else { self.title_bias };
    }

    /// Everything the state holds, as text: part of a pipeline's name in
    /// its blob on disk and of the key a title pipeline has across runs.
    pub(crate) fn describe(&self) -> String {
        let inputs: Vec<String> = self
            .inputs
            .iter()
            .zip(&self.names)
            .map(|(e, name)| {
                format!(
                    "{name:?} {} {} {} {} {} {}",
                    e.SemanticIndex, e.Format.0, e.InputSlot, e.AlignedByteOffset, e.InputSlotClass.0, e.InstanceDataStepRate
                )
            })
            .collect();
        let bounds = if self.depth_bounds {
            " depth-bounds"
        } else {
            ""
        };
        format!(
            "{:?} {} {:?} {:?}{bounds} {inputs:?} {} {} {:?} {} {:?}",
            self.blend,
            self.sample_mask,
            self.rasterizer,
            self.depth,
            self.strip_cut.0,
            self.topology.0,
            self.targets,
            self.depth_format.0,
            self.samples
        )
    }

    /// The targets it draws to, as text: their formats and the depth
    /// format (`make::listed`'s choice of quad mask variants).
    pub(crate) fn target_set(&self) -> String {
        format!("{:?} {}", self.targets, self.depth_format.0)
    }

    // C3CPU (docs/topics/pipelines.md "The quad sample mask").
    /// Whether its sample mask leaves out no sample: a quad sample mask, which takes its place, can
    /// then be the pixel program's alone.
    pub(crate) fn enables_all_samples(&self) -> bool {
        let all = u32::MAX >> (32 - self.samples.Count.clamp(1, 32));
        self.sample_mask & all == all
    }

    // C3COLD (docs/topics/pipelines.md "The first launch").
    /// Whether it draws to a target set the title's fading draws (their quad
    /// sample mask, `make::listed`) are known to use: the eight sets all 862
    /// of the drawn quad mask variants of the play cache drew to.
    pub(crate) fn fades(&self) -> bool {
        const D32_FLOAT_S8: i32 = 20;
        const SETS: [&[u32]; 8] = [
            &[29, 28, 28, 28, 34, 28],
            &[29, 28, 28, 28, 28, 28],
            &[29, 28, 34],
            &[41, 61, 61],
            &[3],
            &[10],
            &[26],
            &[],
        ];
        let count = (self.targets.NumRenderTargets as usize).min(8);
        self.depth_format.0 == D32_FLOAT_S8
            && SETS.iter().any(|set| {
                set.len() == count
                    && self.targets.RTFormats.iter().zip(*set).all(|(f, &s)| crate::resource::stand_in(f.0 as u32) == s)
            })
    }

    /// Its description where every format with a stand-in has it
    /// (`resource::stand_in`), whether or not this host needs one: the same on
    /// every PC (`make::key_anywhere`). `None` where that is [`Self::describe`].
    pub(crate) fn describe_anywhere(&self) -> Option<String> {
        if self.targets.RTFormats.iter().all(|f| crate::resource::stand_in(f.0 as u32) == f.0 as u32) {
            return None;
        }
        let mut other = self.copy();
        for f in &mut other.targets.RTFormats {
            f.0 = crate::resource::stand_in(f.0 as u32) as i32;
        }
        Some(other.describe())
    }

    /// A copy, its input elements' names its own.
    pub(crate) fn copy(&self) -> GraphicsState {
        let names = self.names.clone();
        let inputs = self
            .inputs
            .iter()
            .zip(&names)
            .map(|(e, name)| D3D12_INPUT_ELEMENT_DESC { SemanticName: PCSTR(name.as_ptr().cast()), ..*e })
            .collect();
        GraphicsState { names, inputs, ..*self }
    }

    /// The sun's shadow pipeline the title makes in this one's place once its
    /// renderer is reset (a setting that needs it, a new output size): the
    /// same with part of the depth bias. The title's render phases are built with
    /// the bias of a 1024-texel shadow map (its scale is 1 until the renderer's
    /// settings are applied, 1024 / the map's size from then: 0.5 at the
    /// default quality), and at a reset it makes all 5,000 anew. `None` for
    /// any other pipeline: the four cascades' biases name these.
    ///
    /// C3LIGHT: the map's size is the run's own ([`sun_shadows`]: at `ultra` 4096 texels, a quarter of the bias). Where the
    /// run turns the setting, the pipeline at its own size has one after it too, at the turn's.
    pub(crate) fn shadow_after_reset(&self) -> Option<GraphicsState> {
        self.shadow_after(SUN_MAPS.each_ref().map(|side| side.load(Relaxed)))
    }

    /// [`Self::shadow_after_reset`] in a run whose cascades have `own` texels a side, and `turn` in the setting's turns (0:
    /// it has none).
    fn shadow_after(&self, [own, turn]: [u32; 2]) -> Option<GraphicsState> {
        /// The cascades' clamp and slope-scaled bias at scale 1.
        /// (The last clamp as the title's product rounds it, one unit above 0.00375.)
        const CASCADES: [(f32, f32); 4] =
            [(0.003, 1.8125), (0.00225, 2.084375), (0.003, 2.265625), (0.003 * 1.25, 2.265625)];
        let r = &self.rasterizer;
        if r.DepthBias != 0 {
            return None;
        }
        // Each bias is one product of the scale, rounded as the title's is (`FUN_145766c40`).
        let at = |(clamp, slope): (f32, f32), side: u32| (clamp * (1024.0 / side as f32), slope * (1024.0 / side as f32));
        let bias = (r.DepthBiasClamp, r.SlopeScaledDepthBias);
        let turn = if turn == 0 { own } else { turn };
        let (clamp, slope) = [(SUN_SIDE_ELSE, own), (own, turn)]
            .into_iter()
            .filter(|(from, to)| from != to && *to != SUN_SIDE_ELSE)
            .find_map(|(from, to)| Some(at(*CASCADES.iter().find(|c| at(**c, from) == bias)?, to)))?;
        let mut after = self.copy();
        after.rasterizer.DepthBiasClamp = clamp;
        after.rasterizer.SlopeScaledDepthBias = slope;
        Some(after)
    }

    fn depth1(&self) -> D3D12_DEPTH_STENCIL_DESC1 {
        let d = &self.depth;
        D3D12_DEPTH_STENCIL_DESC1 {
            DepthEnable: d.DepthEnable,
            DepthWriteMask: d.DepthWriteMask,
            DepthFunc: d.DepthFunc,
            StencilEnable: d.StencilEnable,
            StencilReadMask: d.StencilReadMask,
            StencilWriteMask: d.StencilWriteMask,
            FrontFace: d.FrontFace,
            BackFace: d.BackFace,
            DepthBoundsTestEnable: self.depth_bounds.into(),
        }
    }

    /// The depth test's comparison, none without a test, and whether depth is written.
    #[cfg(test)]
    pub(super) fn depth_test(&self) -> (Option<i32>, bool) {
        let on = self.depth.DepthEnable.as_bool();
        (on.then_some(self.depth.DepthFunc.0), on && self.depth.DepthWriteMask == D3D12_DEPTH_WRITE_MASK_ALL)
    }

    /// The vertex buffer slots the input layout reads.
    fn slots(&self) -> u32 {
        self.inputs
            .iter()
            .fold(0, |m, e| m | 1 << e.InputSlot.min(31))
    }

    /// The input elements with their byte offsets worked out.
    fn elements(&self) -> Vec<Input> {
        let mut next = [0u32; 32];
        self.inputs
            .iter()
            .map(|e| {
                let slot = e.InputSlot.min(31) as usize;
                let format = e.Format.0 as u32;
                let offset = if e.AlignedByteOffset == D3D12_APPEND_ALIGNED_ELEMENT {
                    next[slot]
                } else {
                    e.AlignedByteOffset
                };
                let bytes = crate::resource::element(format).map_or(0, |(b, _)| b as u32);
                next[slot] = offset + bytes;
                Input {
                    slot: slot as u32,
                    offset,
                    format,
                    per_instance: e.InputSlotClass == D3D12_INPUT_CLASSIFICATION_PER_INSTANCE_DATA,
                }
            })
            .collect()
    }
}

/// One input element: vertex buffer slot, byte offset, format.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Input {
    pub(crate) slot: u32,
    pub(crate) offset: u32,
    pub(crate) format: u32,
    pub(crate) per_instance: bool,
}

/// The console's own primitive topology types.
const RECTANGLES: i32 = 19;
const QUADS: i32 = 32;

/// One stage of a host pipeline and where its bindings go.
pub(crate) struct Stage {
    pub(crate) shader: Arc<Shader>,
    /// The root parameter of its user data, and its size in dwords.
    pub(crate) user_data: Option<(u32, u32)>,
    /// Root parameters of its root views: (title root parameter, ours).
    pub(crate) root_cbvs: Vec<(u8, u32)>,
    pub(crate) root_srvs: Vec<(u8, u32)>,
    /// Root UAVs: one-view tables.
    pub(crate) root_uavs: Vec<(u8, u32)>,
    /// The program walks structures by the sites table
    /// (`larp_shader::emit::sites::listed`) and binds no host structure
    /// view: what `crate::rt::walks_bound` is told of at each bind.
    pub(crate) walks_listed: bool,
    /// Its replacement picks structures from the view heap
    /// (`crate::shader_replace::heap_structures`): each bind keeps what the
    /// heap's structure slots show (`crate::rt::heap_structures`).
    pub(crate) heap_structures: bool,
    /// The stage runs its program's quad mask variant (`Shader::quad_translated`).
    pub(crate) quad: bool,
    /// What a bind reads of the stage's program ([`Plan`]).
    pub(crate) plan: Plan,
    /// C3BV: what a bind reads of its translation, beside the stage.
    pub(crate) near: Near,
    /// C3NORT (`docs/topics/ray-tracing-off.md` "Inputs from other programs"): the inputs
    /// its replacement reads at `t<SLOT_INPUTS + k>` (`crate::shader_replace::Input`); and the
    /// places of its own tables whose views other programs' replacements read, which each bind
    /// keeps: (title root parameter of the table, its user-data dword, byte in it, whether a
    /// consumer the switch does not apply to reads it: kept in the switch's off windows too).
    pub(crate) inputs: &'static [crate::shader_replace::Input],
    pub(crate) input_sources: Vec<(u8, u32, u32, bool)>,
    /// C3NORT ("Counters" in the same topic): its replacement counts, and its root UAV
    /// `u<SLOT_RT_COUNTS> space1` is the layer's counters' buffer
    /// (`crate::shader_replace::counts_address`), not ray tracing's.
    pub(crate) counts: bool,
}

/// C3NORT: the places of `t`'s tables that replacements read as inputs
/// (`crate::shader_replace::input_wants`), with the title root parameter of each table: the one
/// whose user-data dword the translation numbers so. A place whose dword is no table of the
/// translation's is said once and left out.
fn input_sources(shader: &Shader, t: &Translated) -> Vec<(u8, u32, u32, bool)> {
    crate::shader_replace::input_wants(&shader.hash, shader.stage)
        .into_iter()
        .filter_map(|(table, byte, always)| {
            let at = t.host.user_data.iter().find(|u| u.index == table && u.root == larp_shader::RootType::Table);
            if at.is_none() {
                tracing::warn!(
                    hash = %shader.hash,
                    stage = shader.stage,
                    table,
                    "replacement input: its source's translation has no table at that user-data dword; the input stays \
                     null"
                );
            }
            at.map(|u| (u.slot, table, byte, always))
        })
        .collect()
}

/// C3NORT: the one-view table range of a replacement's input `t<slot> space1`
/// (`crate::shader_replace::SLOT_INPUTS`): a shader view the layer writes at each dispatch.
pub(crate) fn input_range(slot: u8) -> D3D12_DESCRIPTOR_RANGE1 {
    D3D12_DESCRIPTOR_RANGE1 {
        RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
        NumDescriptors: 1,
        BaseShaderRegister: u32::from(slot),
        RegisterSpace: ROOT_CBV_SPACE,
        Flags: D3D12_DESCRIPTOR_RANGE_FLAG_DESCRIPTORS_VOLATILE | D3D12_DESCRIPTOR_RANGE_FLAG_DATA_VOLATILE,
        OffsetInDescriptorsFromTableStart: 0,
    }
}

/// What a bind of a stage reads of its program alone, laid out once when
/// the host pipeline is made (`crate::draw`'s `bind` and `table_lists`).
pub(crate) struct Plan {
    /// It reads its view tables through lists (`t<SLOT_TABLES>`).
    pub(crate) lists: bool,
    /// It reads title memory by address (`t<SLOT_MEMORY>`); it traces a
    /// host structure (a structure view's root SRV).
    pub(crate) memory: bool,
    pub(crate) structures: bool,
    /// The root SRV slots whose raw view's early bytes the shader adds
    /// (`USER_VIEW_BIAS`), one bit per slot.
    pub(crate) biased: [u64; 4],
    /// The user-data entry that holds structure view k's title address:
    /// (root parameter, dword).
    pub(crate) structure_user: [Option<(u8, u32)>; larp_shader::emit::sites::RTAS_VIEWS as usize],
    /// The used-resource entries read through tables.
    pub(crate) table_used: Vec<larp_shader::UsedResource>,
    /// The tables whose user-data dword the stage reads or whose entries it
    /// names, by root parameter in order.
    pub(crate) tables: Vec<TablePlan>,
}

/// One table of a [`Plan`].
pub(crate) struct TablePlan {
    pub(crate) slot: u8,
    /// Its used-resource entries.
    pub(crate) used: Vec<larp_shader::UsedResource>,
    /// The kind the stage names entry k as (its first used-resource entry
    /// there), for k up to the highest entry it names.
    pub(crate) named: Vec<Option<larp_shader::ResourceType>>,
    /// The entries it names, a bit each (entry k: bit k % 64 of word
    /// k / 64): what a bind tests a list's owed entries against.
    pub(crate) named_bits: Vec<u64>,
    /// The views it picks by a root constant (`root_indexed_views`).
    pub(crate) indexed: Vec<larp_shader::resource::RootIndexedView>,
    /// The entries the shader moves halves through (`half_views`), in order,
    /// each once; and their dwords as the shader gives them.
    pub(crate) halves: Vec<u32>,
    pub(crate) half_dwords: Vec<u32>,
    /// The entries whose dword the shader takes as a view's slot alone
    /// (`slot_views`), as bits (entry k is bit k % 64 of word k / 64);
    /// `every_slot`: every entry of the table. At the others a buffer
    /// view's bytes may be named by their place.
    pub(crate) slot_bits: Vec<u64>,
    pub(crate) every_slot: bool,
    /// The constant views in the table the shader reads (`constant_reads`):
    /// dword of the view, end of its reads at fixed offsets, reads at
    /// computed ones. Diagnostics builds.
    #[cfg(feature = "diagnostics")]
    pub(crate) constant_reads: Vec<(u32, u32, u32)>,
}

impl Plan {
    fn of(t: &Translated) -> Plan {
        use larp_shader::RootType;
        use larp_shader::emit::{SLOT_MEMORY, SLOT_TABLES, USER_VIEW_BIAS, sites};
        let host = &t.host;
        let mut biased = [0u64; 4];
        for u in host.user_data.iter().filter(|u| u.root == RootType::Other(USER_VIEW_BIAS)) {
            biased[usize::from(u.slot / 64)] |= 1 << (u.slot % 64);
        }
        let mut structure_user = [None; sites::RTAS_VIEWS as usize];
        for (k, user) in structure_user.iter_mut().enumerate() {
            *user = host
                .user_data
                .iter()
                .find(|u| u.root == RootType::Other(sites::USER_RTAS + k as u32))
                .map(|u| (u.slot, u.dword));
        }
        let table_used: Vec<_> = t.used.iter().filter(|u| u.root == RootType::Table).copied().collect();
        let mut slots: Vec<u8> = host
            .user_data
            .iter()
            .filter(|u| u.root == RootType::Table)
            .map(|u| u.slot)
            .chain(table_used.iter().map(|u| u.slot))
            .collect();
        slots.sort_unstable();
        slots.dedup();
        let tables = slots
            .into_iter()
            .map(|slot| {
                let used: Vec<_> = table_used.iter().filter(|u| u.slot == slot).copied().collect();
                let mut named = Vec::new();
                for u in &used {
                    let k = (u.table_offset_dwords / 8) as usize;
                    if named.len() <= k {
                        named.resize(k + 1, None);
                    }
                    named[k].get_or_insert(u.kind);
                }
                let mut named_bits = vec![0u64; named.len().div_ceil(64)];
                for (k, _) in named.iter().enumerate().filter(|(_, kind)| kind.is_some()) {
                    named_bits[k / 64] |= 1 << (k % 64);
                }
                let half_dwords: Vec<u32> = host.half_views.iter().filter(|h| h.0 == slot).map(|h| h.1).collect();
                let mut halves: Vec<u32> = half_dwords.iter().map(|d| d / 8).collect();
                halves.sort_unstable();
                halves.dedup();
                TablePlan {
                    slot,
                    used,
                    named,
                    named_bits,
                    indexed: host.root_indexed_views.iter().filter(|v| v.table_slot == slot).copied().collect(),
                    halves,
                    half_dwords,
                    slot_bits: {
                        let mut bits = Vec::new();
                        for v in host.slot_views.iter().filter(|v| v.0 == slot && v.1 != larp_shader::emit::EVERY_ENTRY) {
                            let at = v.1 as usize / 64;
                            if bits.len() <= at {
                                bits.resize(at + 1, 0u64);
                            }
                            bits[at] |= 1 << (v.1 % 64);
                        }
                        bits
                    },
                    every_slot: host.slot_views.contains(&(slot, larp_shader::emit::EVERY_ENTRY)),
                    #[cfg(feature = "diagnostics")]
                    constant_reads: host
                        .constant_reads
                        .iter()
                        .filter(|r| r.0 == slot)
                        .map(|&(_, dword, end, computed)| (dword, end, computed))
                        .collect(),
                }
            })
            .collect();
        Plan {
            // (C4SECOND: or takes the place of constants from their words.)
            lists: host.root_srvs.contains(&SLOT_TABLES) || !host.rooted.is_empty(),
            memory: host.root_srvs.contains(&SLOT_MEMORY),
            structures: host.root_srvs.iter().any(|&s| sites::is_rtas_slot(s)),
            biased,
            structure_user,
            table_used,
            tables,
        }
    }

    /// Whether the shader adds the early bytes of root SRV `slot`'s raw view.
    pub(crate) fn biased(&self, slot: u8) -> bool {
        self.biased[usize::from(slot / 64)] & 1 << (slot % 64) != 0
    }
}

/// C3BV (cut `near`, docs/topics/bv-ports.md "The bind's reads"): the few fields of a [`Translated`] that a
/// bind reads, copied where the stage lies. The translation lies behind the shader's own allocation among fields no
/// bind reads, a few lines of memory cold at each of some 36,000 stages a frame. After bandaid's `Steps`
/// (`LARP_BIND_PLAN`: 1.3 ms a frame of the recording threads by its own count), GPL-3.0-or-later. The translation
/// does not change once the pipeline is made, so the copy says what it says.
pub(crate) struct Near {
    pub(crate) stores: bool,
    pub(crate) stores_by_address: bool,
    /// It moves halves (`half_views`).
    pub(crate) halves: bool,
    pub(crate) user_data: Box<[larp_shader::emit::UserData]>,
}

impl Near {
    fn of(t: &Translated) -> Near {
        Near {
            stores: t.stores,
            stores_by_address: t.stores_by_address,
            halves: !t.host.half_views.is_empty(),
            user_data: t.host.user_data.as_slice().into(),
        }
    }
}

impl Stage {
    pub(crate) fn translated(&self) -> &Translated {
        if self.quad { self.shader.quad_translated() } else { self.shader.translated() }
            .expect("host pipelines are made from translated shaders")
    }
}

pub(crate) struct HostPipeline {
    /// A compute pipeline (else graphics).
    pub(crate) compute: bool,
    /// A mesh pipeline (graphics without vertex input).
    pub(crate) mesh: bool,
    pub(crate) pso: ID3D12PipelineState,
    pub(crate) root: ID3D12RootSignature,
    /// Vertex, then pixel stage, or the compute stage.
    pub(crate) stages: Vec<Stage>,
    /// The vertex buffer slots it reads (bit per slot).
    pub(crate) slots: u32,
    pub(crate) inputs: Vec<Input>,
    /// Has the geometry stage that completes the console's rectangles
    /// (`larp_shader::emit::rect_list_gs`): its rectangle draws go out
    /// as the title gives them, three vertices a rectangle.
    pub(crate) rects: bool,
    /// Its shaders, for reports of slow submissions.
    pub(crate) name: String,
    /// Its depth, stencil, cull and blend state in short, for the frame
    /// listing (empty for compute).
    #[cfg_attr(not(feature = "capture"), allow(dead_code))]
    pub(crate) state: String,
    /// The title's sample count and sample mask for it (1 and all enabled for
    /// compute): what the quad sample mask is compared with
    /// (`crate::draw::State::quad_class`).
    pub(crate) samples: u32,
    pub(crate) sample_mask: u32,
    /// A quad mask variant (`super::quad_pipeline`) of a title pipeline with
    /// no pixel stage, which it was given (`super::quad_mask_stage`).
    pub(crate) quad_stage: bool,
    /// C3CPU: its pixel stage takes the quad sample mask itself (`masks_itself`): it draws
    /// with every mask, and no variant of it is made.
    pub(crate) masks_itself: bool,
    /// C3DROPIT: a mesh pipeline had its first draw (`crate::texcut::first_mesh`).
    pub(crate) mesh_drawn: std::sync::atomic::AtomicBool,
    /// C4MESH: a mesh pipeline whose program is a vertex program: how it draws a group.
    pub(crate) vertices: Option<crate::draw::meshverts::Vertices>,
    /// C3V9: whether a list has had it set.
    pub(crate) first_bind: FirstBind,
    /// What the card's time spent in it goes under (`crate::cardzones::pipeline`): made at its
    /// first mark and kept for the run.
    pub(crate) card_name: std::sync::OnceLock<&'static str>,
    /// C3SIXTY round 6: its program markers, one per kind of draw
    /// (`crate::draw`'s `program_mark`), made at the first and kept.
    #[cfg_attr(feature = "diagnostics", allow(dead_code))]
    pub(crate) marks: [std::sync::OnceLock<crate::host::Mark>; crate::draw::MARK_KINDS.len()],
    /// C3RAW: a program of the title's reflections, for raw ones (`crate::rrraw`).
    pub(crate) raw: Option<crate::rrraw::Part>,
    /// C3PT: a temporal resolve of the bounced light, which the path tracing's passes stand before, or a material's hit
    /// program, whose tables they read (`crate::pt`).
    pub(crate) pt: Option<crate::pt::Part>,
}

/// C3V9 (vodka 0.9, 42d8d12, GPL-3.0-or-later): a pipeline's first `SetPipelineState` ends before another thread
/// makes one of the same pipeline. D3D12 allows both at once; on NVIDIA's 621 drivers two recording threads that bound a
/// new pipeline together faulted in one object of the driver's (their users' reports, RTX 3080 to 5050; no run of ours
/// shows it). One acquire load once it is set.
#[derive(Default)]
pub(crate) struct FirstBind(std::sync::atomic::AtomicBool);

impl FirstBind {
    /// Runs `bind` for the pipeline at `key`: one at a time until the first has returned.
    #[inline]
    pub(crate) fn with(&self, key: usize, bind: impl FnOnce()) {
        if self.0.load(std::sync::atomic::Ordering::Acquire) {
            return bind();
        }
        self.first(key, bind);
    }

    #[cold]
    fn first(&self, key: usize, bind: impl FnOnce()) {
        static LOCKS: [std::sync::Mutex<()>; 64] = [const { std::sync::Mutex::new(()) }; 64];
        let lock = &LOCKS[(key as u64 >> 4).wrapping_mul(0x9E37_79B9_7F4A_7C15) as usize >> 58];
        let _one = lock.lock().unwrap_or_else(|e| e.into_inner());
        bind();
        self.0.store(true, std::sync::atomic::Ordering::Release);
    }
}

/// C3LIGHT: the sun's shadow pipelines after a reset follow the size a cascade gets.
#[cfg(test)]
mod sun_shadow_tests {
    use super::{GraphicsState, SUN_SIDES, sun_sides};

    /// The scale of each side, and the four cascades' clamps (their bits) and slopes at scale 1, as the title has them.
    const SCALES: [(u32, f32); 4] = [(1536, 2.0 / 3.0), (1280, 0.8), (2048, 0.5), (4096, 0.25)];
    const FIRST: [(u32, f32); 4] =
        [(0x3b44_9ba6, 1.8125), (0x3b13_74bc, 2.084375), (0x3b44_9ba6, 2.265625), (0x3b75_c290, 2.265625)];

    fn state(clamp: f32, slope: f32) -> Box<GraphicsState> {
        let raster = [3, 1, 0, 0, clamp.to_bits(), slope.to_bits(), 1, 0, 0, 0, 0];
        let bytes = raster.iter().flat_map(|w: &u32| w.to_le_bytes()).collect();
        crate::pipeline::created::graphics_of(&[(10, bytes)])
    }

    fn bias(g: &GraphicsState) -> (u32, u32) {
        (g.rasterizer.DepthBiasClamp.to_bits(), g.rasterizer.SlopeScaledDepthBias.to_bits())
    }

    #[test]
    fn the_bias_after_a_reset_follows_the_maps_size() {
        for (side, scale) in SCALES {
            for (clamp, slope) in FIRST.map(|(clamp, slope)| (f32::from_bits(clamp), slope)) {
                let after = state(clamp, slope).shadow_after([side, 0]).expect("a cascade's");
                assert_eq!(bias(&after), ((clamp * scale).to_bits(), (slope * scale).to_bits()), "{side} {slope}");
                assert!(after.shadow_after([side, 0]).is_none(), "{side} {slope}: it has none of its own");
            }
        }
        let ultra = state(0.003, 1.8125).shadow_after([4096, 0]).expect("a cascade's");
        assert_eq!((ultra.rasterizer.DepthBiasClamp, ultra.rasterizer.SlopeScaledDepthBias), (0.00075, 0.453125));
    }

    #[test]
    fn a_turn_of_the_setting_has_its_pipelines_behind_the_runs_own() {
        let first = state(0.003, 2.265625);
        let own = first.shadow_after([2048, 4096]).expect("the run's own");
        assert_eq!(bias(&own), (0.0015f32.to_bits(), 1.1328125f32.to_bits()));
        let turn = own.shadow_after([2048, 4096]).expect("the turn's");
        assert_eq!(bias(&turn), (0.00075f32.to_bits(), 0.56640625f32.to_bits()));
        assert!(turn.shadow_after([2048, 4096]).is_none(), "and no more");
        // The turn's size the run's own: one step. Neither any with the first ones' size.
        assert!(own.shadow_after([2048, 2048]).is_none());
        assert!(first.shadow_after([1024, 0]).is_none());
        assert!(own.shadow_after([2048, 1024]).is_none(), "the title's first ones are there already");
        // No run of these goes on for ever, whatever the two sizes are.
        for own in SUN_SIDES {
            for turn in SUN_SIDES {
                for (clamp, slope) in FIRST {
                    let mut last = state(f32::from_bits(clamp), slope);
                    let mut steps = 0;
                    while let Some(after) = last.shadow_after([own, turn]) {
                        last = Box::new(after);
                        steps += 1;
                        assert!(steps <= 2, "{own} {turn} {slope}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_settings_numbers_name_the_sides() {
        assert_eq!(sun_sides(None, None), [2048, 0], "the title's own level, no turn");
        assert_eq!(sun_sides(Some(3.0), None), [4096, 0]);
        assert_eq!(sun_sides(Some(0.0), Some(1.0)), [1536, 1280]);
        assert_eq!(sun_sides(None, Some(3.0)), [2048, 4096]);
        assert_eq!(sun_sides(Some(7.0), Some(-1.0)), [1024, 1024], "no level of the title's");
    }
}

#[cfg(test)]
mod c3v9_tests {
    use super::FirstBind;
    use std::sync::atomic::{AtomicU32, Ordering::SeqCst};

    /// Eight threads bind a new pipeline at once: no bind overlaps another until the first has returned.
    #[test]
    fn c3v9_the_first_bind_of_a_pipeline_is_alone() {
        for key in 0..50usize {
            let (first, inside, binds) = (FirstBind::default(), AtomicU32::new(0), AtomicU32::new(0));
            let gate = std::sync::Barrier::new(8);
            std::thread::scope(|s| {
                for _ in 0..8 {
                    s.spawn(|| {
                        gate.wait();
                        first.with(key << 6, || {
                            if binds.load(SeqCst) == 0 {
                                assert_eq!(inside.fetch_add(1, SeqCst), 0, "two first binds at once");
                                std::thread::sleep(std::time::Duration::from_micros(200));
                                inside.fetch_sub(1, SeqCst);
                            }
                            binds.fetch_add(1, SeqCst);
                        });
                    });
                }
            });
            assert_eq!(binds.load(SeqCst), 8);
            assert!(first.0.load(SeqCst));
        }
    }
}

/// Logs a pipeline that gets no host pipeline, once per reason.
fn refuse(reason: &'static str, shaders: &[Arc<Shader>]) -> Option<HostPipeline> {
    static SEEN: std::sync::Mutex<Vec<&str>> = std::sync::Mutex::new(Vec::new());
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if !seen.contains(&reason) {
        seen.push(reason);
        tracing::warn!(?shaders, "host pipeline: none for this pipeline, {reason}");
    }
    None
}

impl HostPipeline {
    /// A host pipeline for vertex and pixel shaders with the graphics
    /// state `g`, or for one compute shader. With `quad`, the quad mask
    /// variant of the graphics one (`super::quad_pipeline`).
    pub(crate) fn new(shaders: &[Arc<Shader>], g: Option<&GraphicsState>, quad: bool) -> Option<HostPipeline> {
        let _zone = larp_tracy::zone!("host pipeline", "{shaders:?}");
        // For the report when the host device is removed: what this thread
        // has on disk from here on.
        super::blobs::label(format!("{shaders:?}"));
        let find = |stage| shaders.iter().find(|s| s.stage == stage);
        let compute = match shaders {
            [cs] if cs.stage == "compute" => Some(cs),
            _ => None,
        };
        if compute.is_none()
            && shaders
                .iter()
                .any(|s| !matches!(s.stage, "vertex" | "pixel" | "mesh"))
        {
            return refuse(
                "only vertex, mesh, pixel and compute stages are translated",
                shaders,
            );
        }
        let mesh = find("mesh");
        if quad && compute.is_some() {
            return refuse("a quad mask variant of a compute pipeline", shaders);
        }
        // The variant's pixel stage where the pipeline has none.
        let quad_stage = match (quad, find("pixel"), mesh.or(find("vertex"))) {
            (true, None, Some(first)) => Some(super::quad_mask_stage(first)?),
            _ => None,
        };
        // C4MESH: the mesh program's translation is a vertex program.
        let corners = mesh.and_then(|ms| larp_shader::emit::mesh_corners(&ms.container, &ms.translated()?.host.dxil));
        let vertices = match corners.map(crate::draw::meshverts::Vertices::of) {
            Some(None) => return refuse("no memory for the draws of a mesh program as vertices", shaders),
            v => v.flatten(),
        };
        // Each stage, and whether it runs its program's quad mask variant.
        let stages = if let Some(cs) = compute {
            vec![(cs, D3D12_SHADER_VISIBILITY_ALL, false)]
        } else {
            let first = match (mesh, find("vertex")) {
                (Some(ms), _) if vertices.is_some() => (ms, D3D12_SHADER_VISIBILITY_VERTEX, false),
                (Some(ms), _) => (ms, D3D12_SHADER_VISIBILITY_MESH, false),
                (None, Some(vs)) => (vs, D3D12_SHADER_VISIBILITY_VERTEX, false),
                (None, None) => return refuse("no vertex or mesh shader", shaders),
            };
            let mut stages = vec![first];
            stages.extend(find("pixel").map(|ps| (ps, D3D12_SHADER_VISIBILITY_PIXEL, quad)));
            stages.extend(quad_stage.as_ref().map(|ps| (ps, D3D12_SHADER_VISIBILITY_PIXEL, false)));
            stages
        };
        if mesh.is_some() && !host()?.mesh_shaders() {
            return refuse("the host GPU has no mesh shaders (or no shader model 6.6)", shaders);
        }
        fn translation(s: &Shader, quad: bool) -> Option<&Translated> {
            if quad { s.quad_translated() } else { s.translated() }
        }
        for &(s, _, quad) in &stages {
            crate::sway::made(&translation(s, quad)?.host); // C3LIGHT
            crate::farcut::made(&translation(s, quad)?.host);
        }
        let host = host()?;

        // The root signature the translated shaders' bindings define.
        let mut params: Vec<D3D12_ROOT_PARAMETER1> = Vec::new();
        // The ranges table parameters point at, alive until the root
        // signature is made.
        let mut ranges: Vec<Box<D3D12_DESCRIPTOR_RANGE1>> = Vec::new();
        let mut samplers = Vec::new();
        let mut bound = Vec::new();
        for &(shader, visibility, quad) in &stages {
            let translated = translation(shader, quad)?;
            let t = &translated.host;
            let mut stage = Stage {
                shader: shader.clone(),
                user_data: None,
                root_cbvs: Vec::new(),
                root_srvs: Vec::new(),
                root_uavs: Vec::new(),
                walks_listed: !t.root_srvs.iter().any(|&s| larp_shader::emit::sites::is_rtas_slot(s))
                    && u64::from_str_radix(&shader.hash, 16).is_ok_and(larp_shader::emit::sites::listed),
                heap_structures: crate::shader_replace::heap_structures(&shader.hash),
                quad,
                plan: Plan::of(translated),
                near: Near::of(translated),
                // C3NORT
                inputs: if t.root_srvs.iter().any(|&s| crate::shader_replace::is_input_slot(s)) {
                    crate::shader_replace::inputs_of(&shader.hash, shader.stage)
                } else {
                    &[]
                },
                input_sources: input_sources(shader, translated),
                counts: t.root_uavs.contains(&larp_shader::emit::sites::SLOT_RT_COUNTS)
                    && crate::shader_replace::counts_declared(&shader.hash, shader.stage),
            };
            // C3DROPIT: what the builds' barriers name of the graphics stages.
            if compute.is_none() && (stage.plan.structures || stage.heap_structures || stage.walks_listed) {
                crate::cardwaits::graphics_traces();
            }
            let dwords = t.user_data_dwords();
            if dwords > 0 {
                stage.user_data = Some((params.len() as u32, dwords));
                params.push(D3D12_ROOT_PARAMETER1 {
                    ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                    Anonymous: D3D12_ROOT_PARAMETER1_0 {
                        Constants: D3D12_ROOT_CONSTANTS {
                            ShaderRegister: 0,
                            RegisterSpace: USER_DATA_SPACE,
                            Num32BitValues: dwords,
                        },
                    },
                    ShaderVisibility: visibility,
                });
            }
            for (slots, kind, out) in [
                (
                    &t.root_cbvs,
                    D3D12_ROOT_PARAMETER_TYPE_CBV,
                    &mut stage.root_cbvs,
                ),
                (
                    &t.root_srvs,
                    D3D12_ROOT_PARAMETER_TYPE_SRV,
                    &mut stage.root_srvs,
                ),
                (
                    &t.root_uavs,
                    D3D12_ROOT_PARAMETER_TYPE_UAV,
                    &mut stage.root_uavs,
                ),
            ] {
                for &slot in slots {
                    let uav = kind == D3D12_ROOT_PARAMETER_TYPE_UAV;
                    // A one-view table: the title's root UAVs, a view of
                    // the buffer's host copy whose size bounds the shader's
                    // writes, and our table lists (`SLOT_TABLES`), which the
                    // view of the scratch chunk bounds. Everything else is a
                    // root descriptor: the title's root SRVs and constant
                    // views, at their bytes in the host copy
                    // (`crate::draw`), and ours (the tables of strides and
                    // of raw view shifts, the directory of title memory by
                    // address and its fault notes, ray tracing's).
                    let tabled = if uav {
                        !(slot == larp_shader::emit::SLOT_FAULTS
                            || slot == larp_shader::emit::sites::SLOT_RT_COUNTS
                            || crate::rt::is_positions_slot(slot))
                    } else {
                        kind == D3D12_ROOT_PARAMETER_TYPE_SRV && slot == larp_shader::emit::SLOT_TABLES
                    };
                    // C3NORT: a replacement's input, a texture's shader view: a one-view table.
                    let input = kind == D3D12_ROOT_PARAMETER_TYPE_SRV && crate::shader_replace::is_input_slot(slot);
                    if input {
                        ranges.push(Box::new(input_range(slot)));
                        let range: *const D3D12_DESCRIPTOR_RANGE1 = &**ranges.last()?;
                        out.push((slot, params.len() as u32));
                        params.push(D3D12_ROOT_PARAMETER1 {
                            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                            Anonymous: D3D12_ROOT_PARAMETER1_0 {
                                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE1 {
                                    NumDescriptorRanges: 1,
                                    pDescriptorRanges: range,
                                },
                            },
                            ShaderVisibility: visibility,
                        });
                        continue;
                    }
                    if tabled {
                        ranges.push(Box::new(D3D12_DESCRIPTOR_RANGE1 {
                            RangeType: if uav {
                                D3D12_DESCRIPTOR_RANGE_TYPE_UAV
                            } else {
                                D3D12_DESCRIPTOR_RANGE_TYPE_SRV
                            },
                            NumDescriptors: 1,
                            BaseShaderRegister: u32::from(slot),
                            RegisterSpace: ROOT_CBV_SPACE,
                            Flags: D3D12_DESCRIPTOR_RANGE_FLAG_DESCRIPTORS_VOLATILE
                                | D3D12_DESCRIPTOR_RANGE_FLAG_DATA_VOLATILE,
                            OffsetInDescriptorsFromTableStart: 0,
                        }));
                        let range: *const D3D12_DESCRIPTOR_RANGE1 = &**ranges.last()?;
                        out.push((slot, params.len() as u32));
                        params.push(D3D12_ROOT_PARAMETER1 {
                            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                            Anonymous: D3D12_ROOT_PARAMETER1_0 {
                                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE1 {
                                    NumDescriptorRanges: 1,
                                    pDescriptorRanges: range,
                                },
                            },
                            ShaderVisibility: visibility,
                        });
                        continue;
                    }
                    out.push((slot, params.len() as u32));
                    params.push(D3D12_ROOT_PARAMETER1 {
                        ParameterType: kind,
                        Anonymous: D3D12_ROOT_PARAMETER1_0 {
                            Descriptor: D3D12_ROOT_DESCRIPTOR1 {
                                ShaderRegister: u32::from(slot),
                                RegisterSpace: ROOT_CBV_SPACE,
                                Flags: D3D12_ROOT_DESCRIPTOR_FLAG_DATA_VOLATILE,
                            },
                        },
                        ShaderVisibility: visibility,
                    });
                }
            }
            for (n, s) in t.static_samplers.iter().enumerate() {
                samplers.push(static_sampler(s, n as u32, visibility));
            }
            bound.push(stage);
        }
        let (root, root_blob) = match root_signature(&host.device, &params, &samplers, compute.is_some()) {
            Ok(root) => root,
            Err(e) => {
                tracing::warn!(error = %e, ?shaders, "host root signature: refused");
                return None;
            }
        };
        // The name on disk: none with a sampler this start does not know (`super::samplers`).
        let places = super::samplers::places(&samplers);
        let named = |kind: &str, code: &[&[u8]], state: &str| match &places {
            Some(places) => {
                if !places.is_empty() {
                    super::blobs::older(super::blobs::name(kind, &root_blob, code, state));
                }
                super::blobs::name(kind, &root_blob, code, &format!("{state}{places}"))
            }
            None => String::new(),
        };
        let code = |i: usize| {
            stages.get(i).and_then(|&(s, _, quad)| translation(s, quad)).map_or(
                D3D12_SHADER_BYTECODE::default(),
                |t| D3D12_SHADER_BYTECODE {
                    pShaderBytecode: t.host.dxil.as_ptr().cast(),
                    BytecodeLength: t.host.dxil.len(),
                },
            )
        };
        if compute.is_some() {
            let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                // SAFETY: a borrowed pointer the description never releases.
                pRootSignature: unsafe { std::mem::transmute_copy(&root) },
                CS: code(0),
                ..Default::default()
            };
            let name = named("compute", &[&code_bytes(&code(0))], "");
            // Before the host compiles it: a crash in the driver's compiler
            // leaves this line without the "made" line after it.
            tracing::trace!(?shaders, "host pipeline: creating");
            let made = super::blobs::pipeline(
                &name,
                "compute",
                // SAFETY: the description points at live data; the cached
                // blob outlives the call.
                |cached| unsafe {
                    host.device.CreateComputePipelineState(&*with_cached(&desc, cached, |d, c| d.CachedPSO = c))
                },
            );
            let pso = match made {
                Ok(pso) => pso,
                Err(e) => {
                    tracing::warn!(error = %e, ?shaders, "host pipeline: refused");
                    host.log_messages();
                    return None;
                }
            };
            tracing::trace!(?shaders, "host pipeline: made");
            crate::host::name(&pso, || format!("{shaders:?}"));
            return Some(HostPipeline {
                compute: true,
                mesh: false,
                vertices: None,
                pso,
                root,
                stages: bound,
                name: format!("{shaders:?}"),
                slots: 0,
                inputs: Vec::new(),
                rects: false,
                state: String::new(),
                samples: 1,
                sample_mask: u32::MAX,
                quad_stage: false,
                masks_itself: false,
                mesh_drawn: Default::default(),
                first_bind: Default::default(),
                card_name: std::sync::OnceLock::new(),
                marks: Default::default(),
                raw: shaders.iter().find_map(|s| crate::rrraw::part(s.stage, &s.hash)),
                pt: shaders.iter().find_map(|s| crate::pt::part(s.stage, &s.hash)), // C3PT
            });
        }
        let Some(g) = g else {
            return refuse("graphics state not kept (plain description)", shaders);
        };
        let depth_bounds = if g.depth_bounds {
            if host.depth_bounds() {
                true
            } else {
                static SEEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                if SEEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 4 {
                    tracing::warn!(
                        "depth bounds test: a pipeline enables it and the host GPU does not support it, its draws pass \
                         at every depth"
                    );
                }
                false
            }
        } else {
            false
        };
        // C3CPU: by what the stage really runs (a replacement takes no mask).
        let masks_itself = !quad
            && g.enables_all_samples()
            && find("pixel").and_then(|s| s.translated()).is_some_and(|t| {
                !t.replaced
                    && t.host.user_data.iter().any(|u| u.root == larp_shader::RootType::Other(larp_shader::emit::USER_QUAD_MASK))
            });
        // The variant's sample mask: all enabled, the quad mask in its place.
        let sample_mask = if quad { u32::MAX } else { g.sample_mask };
        let state = if quad { format!("{} quad mask", g.describe()) } else { g.describe() };
        if mesh.is_some() && vertices.is_none() {
            // "triangles": the stream names its topology (`mesh_pipeline`).
            let name = named(
                "mesh triangles",
                &[&code_bytes(&code(0)), &code_bytes(&code(1))],
                &state,
            );
            // Before the host compiles it: a crash in the driver's compiler
            // leaves this line without the "made" line after it.
            tracing::trace!(?shaders, "host pipeline: creating");
            let pso = match mesh_pipeline(&host.device, &root, code(0), code(1), g, sample_mask, depth_bounds, &name) {
                Ok(pso) => pso,
                // Its blob is on disk: not made now (`super::blobs::unless_on_disk`).
                Err(_) if super::blobs::passed_over() => return None,
                Err(e) => {
                    tracing::warn!(error = %e, ?shaders, "host mesh pipeline: refused");
                    host.log_messages();
                    return None;
                }
            };
            tracing::trace!(?shaders, "host mesh pipeline: made");
            crate::host::name(&pso, || format!("{shaders:?}"));
            return Some(HostPipeline {
                compute: false,
                mesh: true,
                vertices: None,
                pso,
                root,
                stages: bound,
                name: format!("{shaders:?}"),
                slots: 0,
                inputs: Vec::new(),
                rects: false,
                state: String::new(),
                samples: g.samples.Count.max(1),
                sample_mask: g.sample_mask,
                quad_stage: quad_stage.is_some(),
                masks_itself,
                mesh_drawn: Default::default(),
                first_bind: Default::default(),
                card_name: std::sync::OnceLock::new(),
                marks: Default::default(),
                raw: shaders.iter().find_map(|s| crate::rrraw::part(s.stage, &s.hash)),
                pt: shaders.iter().find_map(|s| crate::pt::part(s.stage, &s.hash)), // C3PT
            });
        }

        // A pipeline the title makes for rectangles gets a geometry stage
        // that completes each one from the three vertices the vertex
        // shader made. Without it (refused here or by the host) the draws
        // fall back on what `draw` does for rectangles.
        let mut rect_gs = None;
        if g.topology.0 == RECTANGLES && vertices.is_none() {
            let ps = stages.get(1).and_then(|&(s, _, quad)| translation(s, quad));
            let vs = &stages[0].0.translated()?.host.dxil;
            match larp_shader::emit::rect_list_gs(vs, ps.map(|t| &t.host.dxil[..])) {
                Ok(gs) => rect_gs = Some(gs),
                Err(e) => tracing::warn!(error = %e, ?shaders, "rectangle geometry stage: not made, the draws fall back"),
            }
        }
        // (A mesh program as vertices reads its group's number alone.)
        let group = [crate::draw::meshverts::input()];
        let inputs: &[_] = if vertices.is_some() { &group } else { &g.inputs };
        let mut desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
            // SAFETY: a borrowed pointer the description never releases.
            pRootSignature: unsafe { std::mem::transmute_copy(&root) },
            VS: code(0),
            PS: code(1),
            GS: rect_gs.as_ref().map_or(D3D12_SHADER_BYTECODE::default(), |gs| {
                D3D12_SHADER_BYTECODE {
                    pShaderBytecode: gs.as_ptr().cast(),
                    BytecodeLength: gs.len(),
                }
            }),
            BlendState: host_blend(&g.blend, &g.targets),
            SampleMask: sample_mask,
            RasterizerState: g.rasterizer,
            DepthStencilState: g.depth,
            InputLayout: D3D12_INPUT_LAYOUT_DESC {
                pInputElementDescs: inputs.as_ptr(),
                NumElements: inputs.len() as u32,
            },
            IBStripCutValue: g.strip_cut,
            // The console's rectangle and quad types draw as triangles on
            // the host (see `draw`).
            PrimitiveTopologyType: match g.topology.0 {
                _ if vertices.is_some() => D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                RECTANGLES | QUADS => D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                _ => g.topology,
            },
            NumRenderTargets: g.targets.NumRenderTargets,
            RTVFormats: g.targets.RTFormats,
            DSVFormat: g.depth_format,
            SampleDesc: g.samples,
            ..Default::default()
        };
        // A pipeline with the geometry stage has a name of its own on
        // disk; the others keep theirs.
        let name = |gs: Option<&Vec<u8>>| match gs {
            Some(gs) => named(
                "graphics rectangles",
                &[&code_bytes(&code(0)), &code_bytes(&code(1)), &gs[..]],
                &state,
            ),
            None => named(
                "graphics",
                &[&code_bytes(&code(0)), &code_bytes(&code(1))],
                &state,
            ),
        };
        let make = |desc: &D3D12_GRAPHICS_PIPELINE_STATE_DESC, name: &str| {
            if depth_bounds {
                return graphics_depth_bounds_pipeline(&host.device, &root, desc, g.depth1(), name);
            }
            super::blobs::pipeline(
                name,
                "graphics",
                // SAFETY: the description points at live data; the cached
                // blob outlives the call.
                |cached| unsafe {
                    host.device.CreateGraphicsPipelineState(&*with_cached(desc, cached, |d, c| d.CachedPSO = c))
                },
            )
        };
        // Before the host compiles it: a crash in the driver's compiler
        // leaves this line without the "made" line after it.
        tracing::trace!(?shaders, "host pipeline: creating");
        let mut made = make(&desc, &name(rect_gs.as_ref()));
        if made.is_err() && super::blobs::passed_over() {
            // Its blob is on disk: not made now (`super::blobs::unless_on_disk`).
            return None;
        }
        if made.is_err() && rect_gs.is_some() {
            // The host refused the geometry stage: once more without it.
            tracing::warn!(?shaders, "host pipeline: refused with the rectangle geometry stage, made again without it");
            host.log_messages();
            desc.GS = D3D12_SHADER_BYTECODE::default();
            rect_gs = None;
            made = make(&desc, &name(None));
        }
        let pso = match made {
            Ok(pso) => pso,
            Err(e) => {
                tracing::warn!(error = %e, ?shaders, "host pipeline: refused");
                host.log_messages();
                return None;
            }
        };
        tracing::trace!(?shaders, "host pipeline: made");
        crate::host::name(&pso, || format!("{shaders:?}"));
        tracing::trace!(
            ?shaders,
            depth = ?g.depth,
            depth_bounds,
            dsv = g.depth_format.0,
            targets = ?&g.targets.RTFormats[..g.targets.NumRenderTargets.min(8) as usize],
            blend = ?g.blend.RenderTarget[0],
            cull = g.rasterizer.CullMode.0,
            "host pipeline: graphics state"
        );
        Some(HostPipeline {
            compute: false,
            mesh: vertices.is_some(),
            vertices,
            pso,
            root,
            stages: bound,
            name: format!("{shaders:?}"),
            slots: if vertices.is_some() { 0 } else { g.slots() },
            inputs: if vertices.is_some() { Vec::new() } else { g.elements() },
            rects: rect_gs.is_some(),
            samples: g.samples.Count.max(1),
            sample_mask: g.sample_mask,
            quad_stage: quad_stage.is_some(),
            masks_itself,
            mesh_drawn: Default::default(),
            first_bind: Default::default(),
            card_name: std::sync::OnceLock::new(),
            marks: Default::default(),
            raw: shaders.iter().find_map(|s| crate::rrraw::part(s.stage, &s.hash)),
            pt: shaders.iter().find_map(|s| crate::pt::part(s.stage, &s.hash)), // C3PT
            state: {
                let (d, r, b) = (&g.depth, &g.rasterizer, &g.blend.RenderTarget[0]);
                let face = |f: &D3D12_DEPTH_STENCILOP_DESC| {
                    format!(
                        "fail {} depth-fail {} pass {} func {}",
                        f.StencilFailOp.0, f.StencilDepthFailOp.0, f.StencilPassOp.0, f.StencilFunc.0
                    )
                };
                let bounds = if depth_bounds { " bounds true" } else { "" };
                let bias = match (r.DepthBias, r.DepthBiasClamp, r.SlopeScaledDepthBias) {
                    (0, _, 0.0) => String::new(),
                    (steps, clamp, slope) => format!(" bias {steps} clamp {clamp} slope {slope}"),
                };
                format!(
                    "depth {} write {} func {}{bounds}{bias}; stencil {} read {:#x} write {:#x} front [{}] back [{}]; cull {} front-ccw {}; blend {} src {} dst {} op {} mask {:#x}",
                    d.DepthEnable.as_bool(),
                    d.DepthWriteMask.0,
                    d.DepthFunc.0,
                    d.StencilEnable.as_bool(),
                    d.StencilReadMask,
                    d.StencilWriteMask,
                    face(&d.FrontFace),
                    face(&d.BackFace),
                    r.CullMode.0,
                    r.FrontCounterClockwise.as_bool(),
                    b.BlendEnable.as_bool(),
                    b.SrcBlend.0,
                    b.DestBlend.0,
                    b.BlendOp.0,
                    b.RenderTargetWriteMask
                )
            },
        })
    }
}

/// The host's cached pipeline in `cached` (none: an empty one), as a
/// description or a stream gives it at creation (`pipeline::blobs`).
fn cached_pso(cached: Option<&[u8]>) -> D3D12_CACHED_PIPELINE_STATE {
    cached.map_or(D3D12_CACHED_PIPELINE_STATE::default(), |bytes| D3D12_CACHED_PIPELINE_STATE {
        pCachedBlob: bytes.as_ptr().cast(),
        CachedBlobSizeInBytes: bytes.len(),
    })
}

/// A copy of `desc` with `cached` set in it by `set` (`pipeline::blobs`).
/// Bit for bit, and never dropped: the description's root signature is a
/// borrowed pointer that neither copy releases.
fn with_cached<D>(
    desc: &D,
    cached: Option<&[u8]>,
    set: impl FnOnce(&mut D, D3D12_CACHED_PIPELINE_STATE),
) -> std::mem::ManuallyDrop<D> {
    // SAFETY: a plain description; the copy is never dropped (above).
    let mut copy = std::mem::ManuallyDrop::new(unsafe { std::ptr::read(desc) });
    set(&mut copy, cached_pso(cached));
    copy
}

/// A stream subobject: its type, then its description, pointer-aligned.
#[repr(C, align(8))]
struct Sub<T>(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE, T);

fn stream_pipeline<S>(
    device: &ID3D12Device,
    stream: &mut S,
    name: &str,
    kind: &str,
) -> windows::core::Result<ID3D12PipelineState> {
    use windows::core::Interface;
    /// The stream with a cached pipeline after its subobjects
    /// (`pipeline::blobs`).
    #[repr(C)]
    struct Cached<S> {
        stream: std::mem::ManuallyDrop<S>,
        cached: Sub<D3D12_CACHED_PIPELINE_STATE>,
    }
    let desc = D3D12_PIPELINE_STATE_STREAM_DESC {
        SizeInBytes: size_of::<S>(),
        pPipelineStateSubobjectStream: std::ptr::from_mut(stream).cast(),
    };
    let device = device.cast::<ID3D12Device2>()?;
    super::blobs::pipeline(
        name,
        kind,
        |cached| match cached {
            // SAFETY: the stream holds whole subobjects pointing at live data.
            None => unsafe { device.CreatePipelineState(&desc) },
            Some(_) => {
                let mut with = Cached {
                    // SAFETY: subobjects of plain data and borrowed
                    // pointers, copied bit for bit and never dropped.
                    stream: std::mem::ManuallyDrop::new(unsafe { std::ptr::read(&*stream) }),
                    cached: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_CACHED_PSO, cached_pso(cached)),
                };
                let desc = D3D12_PIPELINE_STATE_STREAM_DESC {
                    SizeInBytes: size_of::<Cached<S>>(),
                    pPipelineStateSubobjectStream: std::ptr::from_mut(&mut with).cast(),
                };
                // SAFETY: as above; the cached blob outlives the call.
                unsafe { device.CreatePipelineState(&desc) }
            }
        },
    )
}

/// A graphics pipeline enabling the depth bounds test: `D3D12_GRAPHICS_PIPELINE_STATE_DESC`
/// has no field for `DepthBoundsTestEnable`, so it is created and loaded as a
/// pipeline-state stream with `DEPTH_STENCIL1`.
fn graphics_depth_bounds_pipeline(
    device: &ID3D12Device,
    root: &ID3D12RootSignature,
    d: &D3D12_GRAPHICS_PIPELINE_STATE_DESC,
    depth: D3D12_DEPTH_STENCIL_DESC1,
    name: &str,
) -> windows::core::Result<ID3D12PipelineState> {
    use windows::core::Interface;
    #[repr(C)]
    struct Stream {
        root: Sub<*mut std::ffi::c_void>,
        vs: Sub<D3D12_SHADER_BYTECODE>,
        ps: Sub<D3D12_SHADER_BYTECODE>,
        blend: Sub<D3D12_BLEND_DESC>,
        mask: Sub<u32>,
        raster: Sub<D3D12_RASTERIZER_DESC>,
        depth: Sub<D3D12_DEPTH_STENCIL_DESC1>,
        input: Sub<D3D12_INPUT_LAYOUT_DESC>,
        strip_cut: Sub<D3D12_INDEX_BUFFER_STRIP_CUT_VALUE>,
        topology: Sub<D3D12_PRIMITIVE_TOPOLOGY_TYPE>,
        targets: Sub<D3D12_RT_FORMAT_ARRAY>,
        dsv: Sub<DXGI_FORMAT>,
        samples: Sub<DXGI_SAMPLE_DESC>,
    }
    #[repr(C)]
    struct StreamGs {
        base: Stream,
        gs: Sub<D3D12_SHADER_BYTECODE>,
    }
    let targets = D3D12_RT_FORMAT_ARRAY {
        RTFormats: d.RTVFormats,
        NumRenderTargets: d.NumRenderTargets,
    };
    let base = Stream {
        root: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_ROOT_SIGNATURE, root.as_raw()),
        vs: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_VS, d.VS),
        ps: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_PS, d.PS),
        blend: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_BLEND, d.BlendState),
        mask: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_SAMPLE_MASK, d.SampleMask),
        raster: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RASTERIZER, d.RasterizerState),
        depth: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL1, depth),
        input: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_INPUT_LAYOUT, d.InputLayout),
        strip_cut: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_IB_STRIP_CUT_VALUE, d.IBStripCutValue),
        topology: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_PRIMITIVE_TOPOLOGY, d.PrimitiveTopologyType),
        targets: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RENDER_TARGET_FORMATS, targets),
        dsv: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL_FORMAT, d.DSVFormat),
        samples: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_SAMPLE_DESC, d.SampleDesc),
    };
    if d.GS.pShaderBytecode.is_null() {
        let mut stream = base;
        stream_pipeline(device, &mut stream, name, "graphics")
    } else {
        let mut stream = StreamGs {
            base,
            gs: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_GS, d.GS),
        };
        stream_pipeline(device, &mut stream, name, "graphics")
    }
}

/// A mesh pipeline from the title's graphics state: the pipeline-state
/// stream form (no input layout).
///
/// The stream names a triangle topology, which D3D12 does not need for a
/// mesh shader but the debug layer wants to agree with the shader (1323).
/// The translation makes triangle mesh shaders only (`mesh_prologue`
/// refuses others).
fn mesh_pipeline(
    device: &ID3D12Device,
    root: &ID3D12RootSignature,
    ms: D3D12_SHADER_BYTECODE,
    ps: D3D12_SHADER_BYTECODE,
    g: &GraphicsState,
    sample_mask: u32,
    depth_bounds: bool,
    name: &str,
) -> windows::core::Result<ID3D12PipelineState> {
    use windows::core::Interface;
    #[repr(C)]
    struct Stream<D> {
        root: Sub<*mut std::ffi::c_void>,
        ms: Sub<D3D12_SHADER_BYTECODE>,
        ps: Sub<D3D12_SHADER_BYTECODE>,
        blend: Sub<D3D12_BLEND_DESC>,
        mask: Sub<u32>,
        raster: Sub<D3D12_RASTERIZER_DESC>,
        depth: Sub<D>,
        targets: Sub<D3D12_RT_FORMAT_ARRAY>,
        dsv: Sub<DXGI_FORMAT>,
        samples: Sub<DXGI_SAMPLE_DESC>,
        topology: Sub<D3D12_PRIMITIVE_TOPOLOGY_TYPE>,
    }
    let build = |depth: Sub<_>| {
        let mut stream = Stream {
            root: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_ROOT_SIGNATURE, root.as_raw()),
            ms: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_MS, ms),
            ps: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_PS, ps),
            blend: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_BLEND, host_blend(&g.blend, &g.targets)),
            mask: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_SAMPLE_MASK, sample_mask),
            raster: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RASTERIZER, g.rasterizer),
            depth,
            targets: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RENDER_TARGET_FORMATS, g.targets),
            dsv: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL_FORMAT, g.depth_format),
            samples: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_SAMPLE_DESC, g.samples),
            topology: Sub(
                D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_PRIMITIVE_TOPOLOGY,
                D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
            ),
        };
        stream_pipeline(device, &mut stream, name, "mesh")
    };
    if depth_bounds {
        let mut stream = Stream {
            root: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_ROOT_SIGNATURE, root.as_raw()),
            ms: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_MS, ms),
            ps: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_PS, ps),
            blend: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_BLEND, host_blend(&g.blend, &g.targets)),
            mask: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_SAMPLE_MASK, sample_mask),
            raster: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RASTERIZER, g.rasterizer),
            depth: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL1, g.depth1()),
            targets: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RENDER_TARGET_FORMATS, g.targets),
            dsv: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL_FORMAT, g.depth_format),
            samples: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_SAMPLE_DESC, g.samples),
            topology: Sub(
                D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_PRIMITIVE_TOPOLOGY,
                D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
            ),
        };
        stream_pipeline(device, &mut stream, name, "mesh")
    } else {
        build(Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL, g.depth))
    }
}

/// A translated shader's static sampler `n` for the stages of `visibility`.
pub(super) fn static_sampler(
    s: &larp_shader::emit::StaticSampler,
    n: u32,
    visibility: D3D12_SHADER_VISIBILITY,
) -> D3D12_STATIC_SAMPLER_DESC {
    D3D12_STATIC_SAMPLER_DESC {
        Filter: D3D12_FILTER(s.filter as i32),
        AddressU: D3D12_TEXTURE_ADDRESS_MODE(s.address[0] as i32),
        AddressV: D3D12_TEXTURE_ADDRESS_MODE(s.address[1] as i32),
        AddressW: D3D12_TEXTURE_ADDRESS_MODE(s.address[2] as i32),
        MipLODBias: s.mip_lod_bias,
        MaxAnisotropy: s.max_anisotropy,
        ComparisonFunc: D3D12_COMPARISON_FUNC(s.comparison as i32),
        BorderColor: D3D12_STATIC_BORDER_COLOR(s.border as i32),
        MinLOD: s.min_lod,
        MaxLOD: s.max_lod,
        ShaderRegister: n,
        RegisterSpace: SAMPLER_SPACE,
        ShaderVisibility: visibility,
    }
}

/// The bytes of shader code (none for an absent stage).
fn code_bytes(code: &D3D12_SHADER_BYTECODE) -> Vec<u8> {
    if code.pShaderBytecode.is_null() {
        return Vec::new();
    }
    // SAFETY: a translation's own bytes, alive while its shader is.
    unsafe { std::slice::from_raw_parts(code.pShaderBytecode.cast::<u8>(), code.BytecodeLength) }.to_vec()
}

pub(crate) fn root_signature(
    device: &ID3D12Device,
    params: &[D3D12_ROOT_PARAMETER1],
    samplers: &[D3D12_STATIC_SAMPLER_DESC],
    compute: bool,
) -> windows::core::Result<(ID3D12RootSignature, Vec<u8>)> {
    let input = if compute {
        D3D12_ROOT_SIGNATURE_FLAG_NONE
    } else {
        D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT
    };
    let desc = D3D12_VERSIONED_ROOT_SIGNATURE_DESC {
        Version: windows::Win32::Graphics::Direct3D12::D3D_ROOT_SIGNATURE_VERSION_1_1,
        Anonymous: D3D12_VERSIONED_ROOT_SIGNATURE_DESC_0 {
            Desc_1_1: D3D12_ROOT_SIGNATURE_DESC1 {
                NumParameters: params.len() as u32,
                pParameters: params.as_ptr(),
                NumStaticSamplers: samplers.len() as u32,
                pStaticSamplers: samplers.as_ptr(),
                Flags: input
                    | D3D12_ROOT_SIGNATURE_FLAG_CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED
                    | D3D12_ROOT_SIGNATURE_FLAG_SAMPLER_HEAP_DIRECTLY_INDEXED,
            },
        },
    };
    // SAFETY: the description points at live arrays; the blob is read in
    // full before it is released.
    unsafe {
        let mut blob: Option<ID3DBlob> = None;
        let mut error: Option<ID3DBlob> = None;
        if let Err(e) = D3D12SerializeVersionedRootSignature(&desc, &mut blob, Some(&mut error)) {
            if let Some(error) = error {
                let text = std::slice::from_raw_parts(
                    error.GetBufferPointer().cast::<u8>(),
                    error.GetBufferSize(),
                );
                tracing::warn!("host root signature: not serialized: {}", String::from_utf8_lossy(text));
            }
            return Err(e);
        }
        let blob = blob.ok_or_else(windows::core::Error::empty)?;
        let bytes =
            std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
        // C3FPS (docs/topics/core3-lessons.md "Frame time (C3FPS)"): made
        // and counted with its layout (the runtime gives identical bytes one
        // object: `c3fps_tests`).
        Ok((crate::ported::root_signature(device, bytes)?, bytes.to_vec()))
    }
}

/// C3FPS (docs/topics/core3-lessons.md "Frame time (C3FPS)"): root
/// signatures of one layout are one object, as core 2's shared roots made
/// them (`crate::ported` "root signatures"). On the card.
#[cfg(test)]
mod c3fps_tests {
    use windows::Win32::Graphics::Direct3D12::*;
    use windows::core::Interface as _;

    use super::root_signature;
    use crate::ported::testcard::Card;

    /// A pipeline's parameters as `pipeline::host` makes them: root
    /// constants of `dwords` and one root view.
    fn params(dwords: u32) -> Vec<D3D12_ROOT_PARAMETER1> {
        vec![
            D3D12_ROOT_PARAMETER1 {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                Anonymous: D3D12_ROOT_PARAMETER1_0 {
                    Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 0, RegisterSpace: 0, Num32BitValues: dwords },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
            D3D12_ROOT_PARAMETER1 {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_SRV,
                Anonymous: D3D12_ROOT_PARAMETER1_0 {
                    Descriptor: D3D12_ROOT_DESCRIPTOR1 {
                        ShaderRegister: 1,
                        RegisterSpace: 0,
                        Flags: D3D12_ROOT_DESCRIPTOR_FLAG_DATA_VOLATILE,
                    },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
        ]
    }

    /// The runtime gives one object for identical bytes (measured on the
    /// RTX 5090, 2026-12-06), so pipelines of one layout share their root
    /// signature and a bind does not set it again between them; core 2's
    /// `VICTORY_CORE2_SHARED_ROOTS` had to make that itself.
    #[test]
    fn identical_root_layouts_are_one_object_by_the_runtime() {
        let card = Card::new();
        let (a, a_bytes) = root_signature(&card.device, &params(8), &[], true).expect("made");
        let (b, b_bytes) = root_signature(&card.device, &params(8), &[], true).expect("made");
        assert_eq!(a_bytes, b_bytes);
        assert_eq!(a.as_raw(), b.as_raw(), "identical bytes are one object");
        let (e, e_bytes) = root_signature(&card.device, &params(12), &[], true).expect("made");
        assert_ne!(e.as_raw(), a.as_raw(), "another layout is another object");
        assert_ne!(e_bytes, a_bytes);
        let (g, _) = root_signature(&card.device, &params(8), &[], false).expect("made");
        assert_ne!(g.as_raw(), a.as_raw(), "a graphics layout (input assembler flag) is another object");
    }

    /// Two compute pipelines made with root signatures of one layout run one
    /// after the other with the root signature set once and the root view
    /// kept: each writes its own constant where the view points.
    #[test]
    fn two_pipelines_of_one_layout_run_with_the_root_set_once() {
        let mut card = Card::new();
        let root_params = vec![
            D3D12_ROOT_PARAMETER1 {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                Anonymous: D3D12_ROOT_PARAMETER1_0 {
                    Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 0, RegisterSpace: 0, Num32BitValues: 1 },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
            D3D12_ROOT_PARAMETER1 {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_UAV,
                Anonymous: D3D12_ROOT_PARAMETER1_0 {
                    Descriptor: D3D12_ROOT_DESCRIPTOR1 {
                        ShaderRegister: 0,
                        RegisterSpace: 0,
                        Flags: D3D12_ROOT_DESCRIPTOR_FLAG_DATA_VOLATILE,
                    },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
        ];
        let (root_a, _) = root_signature(&card.device, &root_params, &[], true).expect("made");
        let (root_b, _) = root_signature(&card.device, &root_params, &[], true).expect("made");
        assert_eq!(root_a.as_raw(), root_b.as_raw());
        // Two programs over the same bindings: word 0 and word 1.
        let program = |word: u32| {
            crate::ported::testcard::compute_program(&format!(
                "cbuffer C : register(b0) {{ uint v; }}\nRWByteAddressBuffer o : register(u0);\n\
                 [numthreads(1, 1, 1)] void main() {{ o.Store({}, v + {word}); }}",
                4 * word
            ))
        };
        let pso = |root: &ID3D12RootSignature, code: &[u8]| -> ID3D12PipelineState {
            let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                // SAFETY: a borrowed pointer the description never releases.
                pRootSignature: unsafe { std::mem::transmute_copy(root) },
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                ..Default::default()
            };
            // SAFETY: a live description.
            unsafe { card.device.CreateComputePipelineState(&desc) }.expect("a pipeline")
        };
        let (code0, code1) = (program(0), program(1));
        let (p0, p1) = (pso(&root_a, &code0), pso(&root_b, &code1));
        let (buffer, data, gpu) = card.shared(256);
        // SAFETY: an open list; the buffer lives until the list ran.
        unsafe {
            card.list.SetComputeRootSignature(&root_a);
            card.list.SetComputeRoot32BitConstant(0, 40, 0);
            card.list.SetComputeRootUnorderedAccessView(1, gpu);
            card.list.SetPipelineState(&p0);
            card.list.Dispatch(1, 1, 1);
            // The second pipeline on the same root: no root signature set,
            // the arguments kept (what `crate::draw`'s `Sent` assumes).
            card.list.SetPipelineState(&p1);
            card.list.Dispatch(1, 1, 1);
        }
        card.run();
        assert_eq!(crate::ported::testcard::word(data, 0), 40);
        assert_eq!(crate::ported::testcard::word(data, 1), 41);
        drop(buffer);
    }
}

#[cfg(test)]
mod d16_tests {
    use super::*;
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_D24_UNORM_S8_UINT;

    #[test]
    fn d16_bias_uses_the_title_format_in_either_stream_order() {
        #[repr(C)]
        struct Raster {
            kind: u32,
            desc: D3D12_RASTERIZER_DESC,
        }
        let raster = Raster {
            kind: 10,
            desc: D3D12_RASTERIZER_DESC {
                DepthBias: -4,
                DepthBiasClamp: 0.5,
                SlopeScaledDepthBias: 1.5,
                ..Default::default()
            },
        };
        assert_eq!(std::mem::offset_of!(Raster, desc), 4);
        let d16 = [16, D16_S8];
        let d24 = [16, 45]; // The title's native D24_UNORM_S8_UINT.
        let subobjects = [(10, std::ptr::from_ref(&raster).cast()), (16, d16.as_ptr().cast())];
        for order in [subobjects, [subobjects[1], subobjects[0]]] {
            let mut g = GraphicsState::default();
            for (kind, data) in order {
                assert!(unsafe { g.read(kind, data) });
            }
            assert_eq!(g.depth_format, DXGI_FORMAT_D24_UNORM_S8_UINT);
            let host = g.rasterizer;
            assert_eq!(host.DepthBias, if d16_bias_on() { -1024 } else { -4 });
            assert_eq!(host.DepthBiasClamp, 0.5);
            assert_eq!(host.SlopeScaledDepthBias, 1.5);
            assert!(unsafe { g.read(16, d24.as_ptr().cast()) });
            assert_eq!(g.depth_format, DXGI_FORMAT_D24_UNORM_S8_UINT);
            assert_eq!(g.rasterizer.DepthBias, -4);
        }
    }
}
