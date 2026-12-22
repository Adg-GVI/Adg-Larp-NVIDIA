//! CGBJ C3FPV: a picture with transparency laid over the frame at each present (docs/topics/fpv.md
//! "Drawing"): the gauges and the menu of `larp-fpv`, which draws them on the CPU. The panels
//! beside this module are opaque and copied; this one is blended by a draw.
//!
//! The pixels go in an upload buffer the pixel shader reads by a root descriptor: no texture, no
//! descriptor heap, no copy. Colours are sRGB with straight alpha, turned into the back buffer's
//! own (SDR, HDR10 or scRGB) before the blend, so the gauges have the paper white asked for.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

/// Pixels to show: `rgba` has rows of `stride` pixels, of which `size` from `from` on go to `at`.
#[derive(Clone, Copy)]
pub struct Canvas<'a> {
    pub at: [u32; 2],
    pub size: [u32; 2],
    pub from: [u32; 2],
    pub stride: u32,
    pub rgba: &'a [u8],
    /// False: the same pixels at the same place as the last time.
    pub changed: bool,
    /// White, in nits, in an HDR picture.
    pub nits: f32,
}

/// Draws for a picture of the width and height given, and calls back with the canvas if there is
/// anything to show.
pub type Source = fn(u32, u32, &mut dyn FnMut(Canvas<'_>));

static SOURCE: OnceLock<Source> = OnceLock::new();

/// Sets what is laid over the frames, once.
pub fn set_source(source: Source) {
    let _ = SOURCE.set(source);
}

/// Asked again no sooner than this: generated frames show the last one's.
const EVERY: Duration = Duration::from_millis(12);

/// Presents with a canvas, buffers filled, their bytes, µs drawing on the CPU.
static COUNTS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

const HLSL: &str = r#"
ByteAddressBuffer pixels : register(t0);
cbuffer Where : register(b0) { int2 at; int2 size; uint mode; float nits; };
float4 corner(uint i : SV_VertexID) : SV_Position {
    float2 uv = float2(float(i & 1), float(i >> 1)) * 2.0;
    return float4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
}
float3 linear_of(float3 c) {
    return c <= 0.04045 ? c / 12.92 : pow(abs(c + 0.055) / 1.055, 2.4);
}
float4 texel(float4 pos : SV_Position) : SV_Target {
    // Pixels are shaded in blocks of 2x2: at the canvas's edges also those outside the scissor, and
    // nothing checks a root descriptor's bounds. Unclamped, such a read hung the card.
    uint2 p = uint2(clamp(int2(pos.xy) - at, 0, size - 1));
    uint v = pixels.Load(4 * (p.y * size.x + p.x));
    float4 c = float4(v & 255, (v >> 8) & 255, (v >> 16) & 255, v >> 24) / 255.0;
    if (mode == 1) {
        float3 l = linear_of(c.rgb);
        l = float3(dot(l, float3(0.6274040, 0.3292820, 0.0433136)),
                   dot(l, float3(0.0690970, 0.9195400, 0.0113612)),
                   dot(l, float3(0.0163916, 0.0880132, 0.8955950)));
        float3 y = pow(saturate(l * nits / 10000.0), 0.1593017578125);
        c.rgb = pow((0.8359375 + 18.8515625 * y) / (1.0 + 18.6875 * y), 78.84375);
    } else if (mode == 2) {
        c.rgb = linear_of(c.rgb) * nits / 80.0;
    }
    return c;
}
"#;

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
            .inspect_err(|e| tracing::warn!(error = %e, "canvas: nothing to draw it with, the gauges are not shown"))
            .ok()
    })
    .as_ref()
}

fn root(device: &ID3D12Device) -> windows::core::Result<ID3D12RootSignature> {
    let params = [
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_SRV,
            Anonymous: D3D12_ROOT_PARAMETER_0 { Descriptor: D3D12_ROOT_DESCRIPTOR { ShaderRegister: 0, RegisterSpace: 0 } },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
        },
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 0, RegisterSpace: 0, Num32BitValues: 6 },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
        },
    ];
    let desc = D3D12_ROOT_SIGNATURE_DESC { NumParameters: 2, pParameters: params.as_ptr(), ..Default::default() };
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
        let mut made = self.made.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, pipeline)) = made.iter().find(|m| m.0 == format.0) {
            return pipeline.clone();
        }
        let pipeline = self
            .make(device, format)
            .inspect_err(|e| tracing::warn!(error = %e, format = format.0, "canvas: no pipeline, the gauges are not shown"))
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
        // SAFETY: the description points at live data through the call; the root signature is
        // borrowed (the description never releases it).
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

/// The last canvas, on the card's side.
struct Sent {
    buffer: ID3D12Resource,
    at: [u32; 2],
    size: [u32; 2],
    nits: f32,
}

#[derive(Default)]
struct Last {
    asked: Option<(Instant, [u32; 2])>,
    sent: Option<Sent>,
}

static LAST: Mutex<Last> = Mutex::new(Last { asked: None, sent: None });

/// The canvas's part within the picture and its own rows, or `None` if nothing of it is.
fn clipped(c: &Canvas<'_>, picture: [u32; 2]) -> Option<[u32; 2]> {
    let rows = (c.rgba.len() / 4).checked_div(c.stride as usize)? as u32;
    let w = c.size[0].min(picture[0].checked_sub(c.at[0])?).min(c.stride.checked_sub(c.from[0])?);
    let h = c.size[1].min(picture[1].checked_sub(c.at[1])?).min(rows.checked_sub(c.from[1])?);
    (w > 0 && h > 0).then_some([w, h])
}

/// Records into `list` the canvas over `back`, a picture of `size` and `format`. `target` is called
/// before the draw and leaves `back` a render target; it is not called with nothing to show.
/// Returns the buffer the draw reads, for the caller to keep until the list has run.
pub(crate) fn record(
    host: &crate::host::Host,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
    size: [u32; 2],
    format: DXGI_FORMAT,
    target: impl FnOnce(),
) -> Option<ID3D12Resource> {
    let source = *SOURCE.get()?;
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    if last.asked.is_none_or(|(at, of)| of != size || now.duration_since(at) >= EVERY) {
        last.asked = Some((now, size));
        let before = last.sent.take();
        let mut next = None;
        source(size[0], size[1], &mut |canvas| next = send(host, &canvas, size, before.as_ref()));
        last.sent = next;
        COUNTS[3].fetch_add(now.elapsed().as_micros() as u64, Ordering::Relaxed);
    }
    let sent = last.sent.as_ref()?;
    let pass = pass(&host.device)?;
    let pipeline = pass.pipeline(&host.device, format)?;
    let mode = match format {
        DXGI_FORMAT_R16G16B16A16_FLOAT => 2,
        _ => u32::from(crate::hdr::presenting_pq()),
    };
    target();
    draw(list, pass, &pipeline, host.rtv(0, Some(back), None), size, sent, mode);
    COUNTS[0].fetch_add(1, Ordering::Relaxed);
    line();
    Some(sent.buffer.clone())
}

fn draw(
    list: &ID3D12GraphicsCommandList,
    pass: &Pass,
    pipeline: &ID3D12PipelineState,
    target: D3D12_CPU_DESCRIPTOR_HANDLE,
    size: [u32; 2],
    sent: &Sent,
    mode: u32,
) {
    let constants = [sent.at[0], sent.at[1], sent.size[0], sent.size[1], mode, sent.nits.to_bits()];
    let [x, y] = sent.at.map(|v| v as i32);
    // SAFETY: an open list; live objects; the buffer holds `size` pixels, which the shader keeps to.
    unsafe {
        list.SetGraphicsRootSignature(&pass.root);
        list.SetPipelineState(pipeline);
        list.SetGraphicsRootShaderResourceView(0, sent.buffer.GetGPUVirtualAddress());
        list.SetGraphicsRoot32BitConstants(1, 6, constants.as_ptr().cast(), 0);
        list.OMSetRenderTargets(1, Some(&target), false, None);
        list.RSSetViewports(&[D3D12_VIEWPORT { Width: size[0] as f32, Height: size[1] as f32, MaxDepth: 1.0, ..Default::default() }]);
        list.RSSetScissorRects(&[RECT { left: x, top: y, right: x + sent.size[0] as i32, bottom: y + sent.size[1] as i32 }]);
        list.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY(4));
        list.DrawInstanced(3, 1, 0, 0);
    }
}

/// The canvas in a buffer: `before`'s, if it is the same.
fn send(host: &crate::host::Host, canvas: &Canvas<'_>, picture: [u32; 2], before: Option<&Sent>) -> Option<Sent> {
    let size = clipped(canvas, picture)?;
    let (at, nits) = (canvas.at, canvas.nits);
    if let Some(b) = before.filter(|b| !canvas.changed && b.at == at && b.size == size) {
        return Some(Sent { buffer: b.buffer.clone(), at, size, nits });
    }
    let row = size[0] as usize * 4;
    let bytes = row * size[1] as usize;
    let (buffer, data) = host.upload_buffer(crate::hostmem::Pool::Upload, bytes as u64)?;
    let stride = canvas.stride as usize * 4;
    let first = canvas.from[1] as usize * stride + canvas.from[0] as usize * 4;
    for y in 0..size[1] as usize {
        let line = &canvas.rgba[first + y * stride..][..row];
        // SAFETY: a new buffer of `bytes` bytes, mapped, that nothing reads yet.
        unsafe { std::ptr::copy_nonoverlapping(line.as_ptr(), data.add(y * row), row) };
    }
    COUNTS[1].fetch_add(1, Ordering::Relaxed);
    COUNTS[2].fetch_add(bytes as u64, Ordering::Relaxed);
    Some(Sent { buffer, at, size, nits })
}

/// Every 600 presents with a canvas: what they cost.
fn line() {
    static SAID: AtomicU32 = AtomicU32::new(0);
    if !SAID.fetch_add(1, Ordering::Relaxed).is_multiple_of(600) {
        return;
    }
    let [presents, buffers, bytes, us] = COUNTS.each_ref().map(|n| n.load(Ordering::Relaxed));
    tracing::info!(presents, buffers, mb = bytes >> 20, cpu_us_each = us / presents.max(1), "canvas: laid over the frames");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_canvas_is_cut_to_the_picture_and_its_rows() {
        let rgba = vec![0; 4 * 10 * 6];
        let c = Canvas { at: [95, 0], size: [10, 9], from: [2, 1], stride: 10, rgba: &rgba, changed: true, nits: 250.0 };
        assert_eq!(clipped(&c, [100, 50]), Some([5, 5]));
        assert_eq!(clipped(&c, [200, 50]), Some([8, 5]));
        assert_eq!(clipped(&c, [95, 50]), None);
        assert_eq!(clipped(&c, [50, 50]), None);
        assert_eq!(clipped(&Canvas { stride: 0, ..c }, [200, 50]), None);
    }

    /// On the card: two pixels, half clear and solid, over a grey picture; the rest stays. At an odd
    /// place, so that blocks of pixels stand over every edge (without the shader's clamp the card hangs).
    #[test]
    fn the_canvas_blends_over_the_picture_on_the_card() {
        let mut card = crate::ported::testcard::Card::new();
        let pass = Pass { root: root(&card.device).expect("a root signature"), made: Mutex::default() };
        let pipeline = pass.pipeline(&card.device, DXGI_FORMAT_R8G8B8A8_UNORM).expect("a pipeline");
        let texels = drawing(&mut card, |list, target, buffer| {
            let sent = Sent { buffer: buffer.clone(), at: [11, 5], size: [2, 1], nits: 250.0 };
            draw(list, &pass, &pipeline, target, [64, 32], &sent, 0);
        });
        let at = |x: usize, y: usize| texels[y * 64 + x].to_le_bytes();
        let near = |a: [u8; 4], b: [u8; 4]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 1);
        assert!(near(at(11, 5), [153, 25, 25, 255]), "half red: {:?}", at(11, 5));
        assert!(near(at(12, 5), [0, 255, 0, 255]), "green: {:?}", at(12, 5));
        for (x, y) in [(10, 5), (13, 5), (11, 4), (11, 6), (0, 0), (63, 31)] {
            assert!(near(at(x, y), [51, 51, 51, 255]), "{x},{y}: {:?}", at(x, y));
        }
    }

    /// `record` into a grey picture of 64x32, with a buffer of two pixels; the picture after.
    fn drawing(
        card: &mut crate::ported::testcard::Card,
        record: impl FnOnce(&ID3D12GraphicsCommandList, D3D12_CPU_DESCRIPTOR_HANDLE, &ID3D12Resource),
    ) -> Vec<u32> {
        const GREY: [f32; 4] = [0.2, 0.2, 0.2, 1.0];
        let format = DXGI_FORMAT_R8G8B8A8_UNORM;
        let size = [64u32, 32];
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_UPLOAD, ..Default::default() };
        let desc = crate::ported::testcard::buffer_desc(256, D3D12_RESOURCE_FLAG_NONE);
        let mut made: Option<ID3D12Resource> = None;
        let mut data = std::ptr::null_mut();
        // SAFETY: plain creation, mapped whole.
        unsafe {
            card.device
                .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_GENERIC_READ, None, &mut made)
                .expect("an upload buffer");
            made.as_ref().expect("a buffer").Map(0, None, Some(&mut data)).expect("mapped");
        }
        let buffer = made.expect("a buffer");
        let (read, texels, _) = card.shared(256 * 32);
        let red_half_green = [0x8000_00FFu32, 0xFF00_FF00];
        // SAFETY: objects of ours, alive until the list has run; the buffers hold what is copied.
        unsafe {
            data.cast::<[u32; 2]>().write(red_half_green);
            let mut desc = crate::ported::testcard::buffer_desc(64, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET);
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
            record(&card.list, target, &buffer);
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
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: format, Width: 64, Height: 32, Depth: 1, RowPitch: 256 },
                    },
                },
            };
            card.list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
            card.run();
        }
        (0..64 * 32).map(|k| crate::ported::testcard::word(texels, k)).collect()
    }

    #[test]
    fn the_shaders_compile() {
        use windows::core::s;
        crate::host::compile(HLSL, s!("corner"), s!("vs_5_1")).expect("vertex shader");
        crate::host::compile(HLSL, s!("texel"), s!("ps_5_1")).expect("pixel shader");
    }
}
