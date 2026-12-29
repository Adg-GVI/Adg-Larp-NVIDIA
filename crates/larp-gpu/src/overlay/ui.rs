//! C3MENU3: draws the interface's lists (`larp_ui::Draw`) over the frame at each present, on both paths a picture
//! reaches the swap chain by (docs/topics/ui.md "Drawing").
//!
//! A scene is made by whoever owns it, on its own thread, and handed over with [`show`]; the present draws the last one
//! of each layer with one instanced draw. A list goes into an upload buffer once, when it is new; until the next one a
//! present costs that draw and nothing else, and with no layer shown it reads one atomic. The letters' page is a buffer
//! of its own, sent again when letters were added.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use larp_ui::Draw;
use larp_ui::text::Page;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

/// Who draws, in the order they are drawn: a later one covers an earlier one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    /// The F3 stats.
    Stats = 0,
    /// The panels of text (the pipelines' progress, the benchmark's).
    Panels = 1,
    /// The Z-ROX menu.
    Mods = 2,
    /// The first-person add-on's menu.
    FirstPerson = 3,
    /// The F10 menu.
    Menu = 4,
}
const LAYERS: usize = 5;

static SCENES: [Mutex<Option<(u64, Arc<Draw>)>>; LAYERS] = [const { Mutex::new(None) }; LAYERS];
/// The layers shown, a bit each: the one thing a present reads while there are none.
static SHOWN: AtomicU32 = AtomicU32::new(0);
static SERIAL: AtomicU64 = AtomicU64::new(1);
/// The size of the picture last presented, width in the high half.
static PICTURE: AtomicU64 = AtomicU64::new(0);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Shows `scene` in `layer` from the next present on. One made for another size than the picture's is not drawn.
pub fn show(layer: Layer, scene: Arc<Draw>) {
    let mut held = lock(&SCENES[layer as usize]);
    *held = Some((SERIAL.fetch_add(1, Ordering::Relaxed), scene));
    SHOWN.fetch_or(1 << layer as u32, Ordering::Release);
}

/// Takes the layer's scene away.
pub fn hide(layer: Layer) {
    let mut held = lock(&SCENES[layer as usize]);
    *held = None;
    SHOWN.fetch_and(!(1 << layer as u32), Ordering::Release);
}

/// The size of the picture presented last, which scenes are to be made for; `None` before the first.
pub fn picture() -> Option<[u32; 2]> {
    let v = PICTURE.load(Ordering::Relaxed);
    (v != 0).then_some([(v >> 32) as u32, v as u32])
}

/// Pictures presented, with something of ours over them or not.
static PRESENTS: AtomicU64 = AtomicU64::new(0);

/// How many pictures were presented: what moves is drawn again for the next one. (Not [`counts`]' first: a menu that
/// fades in is not there in its first drawing, and with nothing else shown that one stood still.)
pub fn presents() -> u64 {
    PRESENTS.load(Ordering::Relaxed)
}

/// Presents drawn over, lists sent, their bytes, shapes drawn.
static COUNTS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// (presents with a layer, lists sent to the card, bytes sent, shapes drawn) so far.
pub fn counts() -> [u64; 4] {
    COUNTS.each_ref().map(|n| n.load(Ordering::Relaxed))
}

/// The interface's white in an HDR picture, in nits.
const NITS: f32 = 250.0;
const HLSL: &str = include_str!("ui.hlsl");

struct Pass {
    root: ID3D12RootSignature,
    made: Mutex<Vec<(i32, Option<ID3D12PipelineState>)>>,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Pass {}
// SAFETY: as above.
unsafe impl Sync for Pass {}

fn pass(device: &ID3D12Device) -> Option<&'static Pass> {
    static PASS: OnceLock<Option<Pass>> = OnceLock::new();
    PASS.get_or_init(|| {
        root(device)
            .map(|root| Pass { root, made: Mutex::default() })
            .inspect_err(|e| tracing::error!(error = %e, "ui: nothing to draw it with, the menu and the stats are not shown"))
            .ok()
    })
    .as_ref()
}

fn root(device: &ID3D12Device) -> windows::core::Result<ID3D12RootSignature> {
    let buffer = |register, visibility| D3D12_ROOT_PARAMETER {
        ParameterType: D3D12_ROOT_PARAMETER_TYPE_SRV,
        Anonymous: D3D12_ROOT_PARAMETER_0 { Descriptor: D3D12_ROOT_DESCRIPTOR { ShaderRegister: register, RegisterSpace: 0 } },
        ShaderVisibility: visibility,
    };
    let params = [
        buffer(0, D3D12_SHADER_VISIBILITY_VERTEX),
        buffer(1, D3D12_SHADER_VISIBILITY_PIXEL),
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 0, RegisterSpace: 0, Num32BitValues: 5 },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        },
    ];
    let desc = D3D12_ROOT_SIGNATURE_DESC { NumParameters: 3, pParameters: params.as_ptr(), ..Default::default() };
    // SAFETY: the description points at live parameters; the blob outlives the use of its bytes.
    unsafe {
        let mut blob = None;
        D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)?;
        let blob = blob.ok_or_else(windows::core::Error::empty)?;
        let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
        device.CreateRootSignature(0, bytes)
    }
}

impl Pass {
    fn pipeline(&self, device: &ID3D12Device, format: DXGI_FORMAT) -> Option<ID3D12PipelineState> {
        let mut made = lock(&self.made);
        if let Some((_, pipeline)) = made.iter().find(|m| m.0 == format.0) {
            return pipeline.clone();
        }
        let pipeline = self
            .make(device, format)
            .inspect_err(|e| tracing::error!(error = %e, format = format.0, "ui: no pipeline, the menu and the stats are not shown"))
            .ok();
        made.push((format.0, pipeline.clone()));
        pipeline
    }

    fn make(&self, device: &ID3D12Device, format: DXGI_FORMAT) -> windows::core::Result<ID3D12PipelineState> {
        use windows::core::s;
        let vs = crate::host::compile(HLSL, s!("corner"), s!("vs_5_1"))?;
        let ps = crate::host::compile(HLSL, s!("texel"), s!("ps_5_1"))?;
        let code = |bytes: &[u8]| D3D12_SHADER_BYTECODE { pShaderBytecode: bytes.as_ptr().cast(), BytecodeLength: bytes.len() };
        let mut blending = D3D12_BLEND_DESC::default();
        blending.RenderTarget[0] = D3D12_RENDER_TARGET_BLEND_DESC {
            BlendEnable: true.into(),
            SrcBlend: D3D12_BLEND_SRC_ALPHA,
            DestBlend: D3D12_BLEND_INV_SRC_ALPHA,
            BlendOp: D3D12_BLEND_OP_ADD,
            SrcBlendAlpha: D3D12_BLEND_ONE,
            DestBlendAlpha: D3D12_BLEND_INV_SRC_ALPHA,
            BlendOpAlpha: D3D12_BLEND_OP_ADD,
            LogicOp: D3D12_LOGIC_OP_NOOP,
            RenderTargetWriteMask: D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
            ..Default::default()
        };
        let mut targets = [DXGI_FORMAT_UNKNOWN; 8];
        targets[0] = format;
        // SAFETY: the description points at live data through the call; the root signature is borrowed (the description
        // never releases it).
        unsafe {
            device.CreateGraphicsPipelineState(&D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&self.root),
                VS: code(&vs),
                PS: code(&ps),
                BlendState: blending,
                SampleMask: u32::MAX,
                RasterizerState: D3D12_RASTERIZER_DESC {
                    FillMode: D3D12_FILL_MODE_SOLID,
                    CullMode: D3D12_CULL_MODE_NONE,
                    DepthClipEnable: true.into(),
                    ..Default::default()
                },
                PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                NumRenderTargets: 1,
                RTVFormats: targets,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            })
        }
    }
}

/// A page as the card has it.
struct SentPage {
    page: Arc<Page>,
    letters: usize,
    buffer: ID3D12Resource,
    len: u32,
}

/// A layer's list as the card has it.
struct Sent {
    serial: u64,
    /// `None`: the scene is not for this picture's size, or empty.
    list: Option<(ID3D12Resource, u32, SentPage)>,
}

impl Clone for SentPage {
    fn clone(&self) -> SentPage {
        SentPage { page: self.page.clone(), letters: self.letters, buffer: self.buffer.clone(), len: self.len }
    }
}

#[derive(Default)]
struct State {
    size: [u32; 2],
    sent: [Option<Sent>; LAYERS],
    pages: Vec<SentPage>,
}

static STATE: Mutex<State> = Mutex::new(State { size: [0; 2], sent: [const { None }; LAYERS], pages: Vec::new() });

/// The buffers a list reads, for the caller to keep until it has run.
pub(crate) type Kept = Vec<ID3D12Resource>;

/// Records into `list` the layers over `back`, a picture of `size` and `format`. `target` is called before the draw
/// and leaves `back` a render target; it is not called with nothing to show.
pub(crate) fn record(
    host: &crate::host::Host,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
    size: [u32; 2],
    format: DXGI_FORMAT,
    target: impl FnOnce(),
) -> Option<Kept> {
    PRESENTS.fetch_add(1, Ordering::Relaxed);
    let picture = u64::from(size[0]) << 32 | u64::from(size[1]);
    if PICTURE.swap(picture, Ordering::Relaxed) != picture {
        super::stats::resized();
    }
    if SHOWN.load(Ordering::Acquire) == 0 {
        return None;
    }
    let mut state = lock(&STATE);
    let mut upload = |bytes: u64| host.upload_buffer(crate::hostmem::Pool::Upload, bytes);
    let draws = state.take(size, &mut upload);
    if draws.is_empty() {
        return None;
    }
    let pass = pass(&host.device)?;
    let pipeline = pass.pipeline(&host.device, format)?;
    let mode = match format {
        DXGI_FORMAT_R16G16B16A16_FLOAT => 2,
        _ => u32::from(crate::hdr::presenting_pq()),
    };
    target();
    let kept = record_lists(list, pass, &pipeline, host.rtv(0, Some(back), None), size, mode, &draws);
    COUNTS[0].fetch_add(1, Ordering::Relaxed);
    Some(kept)
}

type Upload<'a> = dyn FnMut(u64) -> Option<(ID3D12Resource, *mut u8)> + 'a;

impl State {
    /// The layers' lists on the card, in their order, sent where they changed.
    fn take(&mut self, size: [u32; 2], upload: &mut Upload<'_>) -> Vec<(ID3D12Resource, u32, SentPage)> {
        if self.size != size {
            self.size = size;
            self.sent = [const { None }; LAYERS];
        }
        let mut draws = Vec::new();
        for (i, scene) in SCENES.iter().enumerate() {
            let held = lock(scene).clone();
            let Some((serial, scene)) = held else {
                self.sent[i] = None;
                continue;
            };
            if self.sent[i].as_ref().is_none_or(|s| s.serial != serial) {
                let list = if scene.size == size { self.send(&scene, upload) } else { None };
                self.sent[i] = Some(Sent { serial, list });
            }
            draws.extend(self.sent[i].as_ref().and_then(|s| s.list.clone()));
        }
        // Pages no shown list has any more.
        self.pages.retain(|p| draws.iter().any(|d| Arc::ptr_eq(&d.2.page, &p.page)));
        draws
    }

    fn send(&mut self, scene: &Draw, upload: &mut Upload<'_>) -> Option<(ID3D12Resource, u32, SentPage)> {
        if scene.prims.is_empty() {
            return None;
        }
        let page = self.page(&scene.page, upload)?;
        let bytes = std::mem::size_of_val(scene.prims.as_slice());
        let (buffer, data) = upload(bytes as u64)?;
        // SAFETY: a new buffer of `bytes` bytes, mapped, that nothing reads yet; the shapes are plain numbers.
        unsafe { std::ptr::copy_nonoverlapping(scene.prims.as_ptr().cast::<u8>(), data, bytes) };
        COUNTS[1].fetch_add(1, Ordering::Relaxed);
        COUNTS[2].fetch_add(bytes as u64, Ordering::Relaxed);
        COUNTS[3].fetch_add(scene.prims.len() as u64, Ordering::Relaxed);
        Some((buffer, scene.prims.len() as u32, page))
    }

    /// The page's letters on the card, sent again if any were added.
    fn page(&mut self, page: &Arc<Page>, upload: &mut Upload<'_>) -> Option<SentPage> {
        let known = self.pages.iter().position(|p| Arc::ptr_eq(&p.page, page));
        if let Some(i) = known.filter(|&i| self.pages[i].letters == page.count()) {
            return Some(self.pages[i].clone());
        }
        let sent = page.read(|bytes, letters| {
            let len = bytes.len().max(4);
            let (buffer, data) = upload(len as u64)?;
            // SAFETY: a new buffer of at least that many bytes, mapped, that nothing reads yet.
            unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), data, bytes.len()) };
            COUNTS[2].fetch_add(len as u64, Ordering::Relaxed);
            Some(SentPage { page: page.clone(), letters, buffer, len: len as u32 })
        })?;
        match known {
            Some(i) => self.pages[i] = sent.clone(),
            None => self.pages.push(sent.clone()),
        }
        Some(sent)
    }
}

fn record_lists(
    list: &ID3D12GraphicsCommandList,
    pass: &Pass,
    pipeline: &ID3D12PipelineState,
    target: D3D12_CPU_DESCRIPTOR_HANDLE,
    size: [u32; 2],
    mode: u32,
    draws: &[(ID3D12Resource, u32, SentPage)],
) -> Kept {
    let mut kept = Vec::with_capacity(draws.len() * 2);
    let [w, h] = size;
    // SAFETY: an open list; live objects; every draw reads as many shapes as its buffer holds, and the pixel shader
    // keeps to the page's length.
    unsafe {
        list.SetGraphicsRootSignature(&pass.root);
        list.SetPipelineState(pipeline);
        list.OMSetRenderTargets(1, Some(&target), false, None);
        list.RSSetViewports(&[D3D12_VIEWPORT { Width: w as f32, Height: h as f32, MaxDepth: 1.0, ..Default::default() }]);
        list.RSSetScissorRects(&[RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 }]);
        list.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
        for (buffer, count, page) in draws {
            let constants = [(w as f32).to_bits(), (h as f32).to_bits(), mode, NITS.to_bits(), page.len];
            list.SetGraphicsRootShaderResourceView(0, buffer.GetGPUVirtualAddress());
            list.SetGraphicsRootShaderResourceView(1, page.buffer.GetGPUVirtualAddress());
            list.SetGraphicsRoot32BitConstants(2, 5, constants.as_ptr().cast(), 0);
            list.DrawInstanced(4, *count, 0, 0);
            kept.extend([buffer.clone(), page.buffer.clone()]);
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ported::testcard::{Card, buffer_desc};

    /// On the card: the sheet of every kind of shape is what the CPU's drawing by the same formulas is.
    #[test]
    fn the_card_draws_what_the_cpu_draws() {
        let size = [960u32, 600];
        let scene = larp_ui::soft::sheet(size);
        let mut card = Card::new();
        let got = over_grey(&mut card, &scene);
        let mut want: Vec<u8> = [51u8, 51, 51, 255].repeat((size[0] * size[1]) as usize);
        larp_ui::soft::draw(&scene, &mut want);
        let mut off = 0;
        let mut worst = (0, 0);
        for (i, (a, b)) in got.chunks_exact(4).zip(want.chunks_exact(4)).enumerate() {
            let d = (0..3).map(|k| a[k].abs_diff(b[k])).max().unwrap_or(0);
            off += usize::from(d > 3);
            worst = worst.max((d, i));
        }
        let at = (worst.1 % size[0] as usize, worst.1 / size[0] as usize);
        assert!(off < 60, "{off} pixels differ by more than 3, the worst by {} at {at:?}", worst.0);
        assert!(got.chunks_exact(4).filter(|p| p[0] != 51).count() > 100_000, "something was drawn");
    }

    fn over_grey(card: &mut Card, scene: &Draw) -> Vec<u8> {
        const GREY: [f32; 4] = [0.2, 0.2, 0.2, 1.0];
        let format = DXGI_FORMAT_R8G8B8A8_UNORM;
        let size = scene.size;
        let pitch = (size[0] * 4).next_multiple_of(256);
        let device = card.device.clone();
        let mut upload = |bytes: u64| {
            let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_UPLOAD, ..Default::default() };
            let desc = buffer_desc(bytes, D3D12_RESOURCE_FLAG_NONE);
            let mut made: Option<ID3D12Resource> = None;
            let mut data = std::ptr::null_mut();
            // SAFETY: plain creation, mapped whole.
            unsafe {
                device
                    .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_GENERIC_READ, None, &mut made)
                    .expect("an upload buffer");
                made.as_ref().expect("a buffer").Map(0, None, Some(&mut data)).expect("mapped");
            }
            made.map(|m| (m, data.cast::<u8>()))
        };
        let mut state = State::default();
        let sent = state.send(scene, &mut upload).expect("a list");
        let pass = Pass { root: root(&card.device).expect("a root signature"), made: Mutex::default() };
        let pipeline = pass.pipeline(&card.device, format).expect("a pipeline");
        let (read, texels, _) = card.shared(u64::from(pitch * size[1]));
        // SAFETY: objects of ours, alive until the list has run; the buffers hold what is copied.
        unsafe {
            let mut desc = buffer_desc(u64::from(size[0]), D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET);
            desc.Dimension = D3D12_RESOURCE_DIMENSION_TEXTURE2D;
            desc.Height = size[1];
            desc.Format = format;
            desc.Layout = D3D12_TEXTURE_LAYOUT_UNKNOWN;
            let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
            let clear = D3D12_CLEAR_VALUE { Format: format, Anonymous: D3D12_CLEAR_VALUE_0 { Color: GREY } };
            let mut made: Option<ID3D12Resource> = None;
            card.device
                .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_RENDER_TARGET, Some(&clear), &mut made)
                .expect("a picture");
            let picture = made.expect("a picture");
            let views: ID3D12DescriptorHeap = card
                .device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
                    NumDescriptors: 1,
                    ..Default::default()
                })
                .expect("a heap");
            let target = views.GetCPUDescriptorHandleForHeapStart();
            card.device.CreateRenderTargetView(&picture, None, target);
            card.list.ClearRenderTargetView(target, &GREY, None);
            let _kept = record_lists(&card.list, &pass, &pipeline, target, size, 0, &[sent]);
            card.list.ResourceBarrier(&[crate::host::transition(
                &picture,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            )]);
            let from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&picture),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            let to = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&read),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: format, Width: size[0], Height: size[1], Depth: 1, RowPitch: pitch },
                    },
                },
            };
            card.list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
            card.run();
            let all = std::slice::from_raw_parts(texels, (pitch * size[1]) as usize);
            all.chunks_exact(pitch as usize).flat_map(|row| &row[..size[0] as usize * 4]).copied().collect()
        }
    }
}
