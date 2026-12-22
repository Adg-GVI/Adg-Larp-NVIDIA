//! CGBJ C3XEFG: [`super`] on the card, with a window of the test's own and
//! Intel's libraries (`LARP_XESS_PATH`, else the SDK in `E:\CGBJ-deps`).

use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Interface, w};

use super::*;
use crate::host::transition;
use crate::ported::testcard::Card;

const W: usize = 960;
const H: usize = 540;
/// The scene moves this many pixels to the left each frame.
const PAN: usize = 12;

/// The libraries' folder, before the first call.
fn libraries() {
    if std::env::var_os("LARP_XESS_PATH").is_none() {
        // SAFETY: the tests of this file run one at a time ([`ONE`]).
        unsafe { std::env::set_var("LARP_XESS_PATH", r"E:\CGBJ-deps\xess-sdk-3.0.2\bin") };
    }
}

/// One XeSS-FG swap chain at a time (developer guide).
static ONE: Mutex<()> = Mutex::new(());

unsafe extern "system" fn procedure(window: HWND, message: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    // SAFETY: the default handling.
    unsafe { DefWindowProcW(window, message, a, b) }
}

/// A window over the others that takes no focus, in the screen's own pixels.
fn window() -> HWND {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
    // SAFETY: user32's call by its name (per-monitor awareness, version 2);
    // plain window making.
    unsafe {
        let user = GetModuleHandleA(c"user32.dll".as_ptr().cast());
        if let Some(f) = GetProcAddress(user, c"SetThreadDpiAwarenessContext".as_ptr().cast()) {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn(isize) -> isize>(f)(-4);
        }
        let class = WNDCLASSW { lpfnWndProc: Some(procedure), lpszClassName: w!("larp xess test"), ..Default::default() };
        RegisterClassW(&class);
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            w!("larp xess test"),
            w!("larp xess test"),
            WS_POPUP | WS_VISIBLE,
            40,
            40,
            W as i32,
            H as i32,
            None,
            None,
            None,
            None,
        )
        .expect("a window")
    }
}

fn pump() {
    let mut message = MSG::default();
    // SAFETY: this thread's messages.
    unsafe {
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&message);
        }
    }
}

/// The scene's grey at a place: smooth noise, 24 pixels to a cell.
fn scene(x: usize, y: usize) -> u8 {
    let cell = |i: usize, j: usize| {
        let n = (i as u32).wrapping_mul(0x9E37_79B1) ^ (j as u32).wrapping_mul(0x85EB_CA77);
        let n = (n ^ (n >> 15)).wrapping_mul(0x2C1B_3C6D);
        f32::from((n >> 20) as u8)
    };
    let (i, j) = (x / 24, y / 24);
    let (u, v) = ((x % 24) as f32 / 24.0, (y % 24) as f32 / 24.0);
    let row = |j| cell(i, j) * (1.0 - u) + cell(i + 1, j) * u;
    (row(j) * (1.0 - v) + row(j + 1) * v) as u8
}

struct Rig {
    card: Card,
    factory: IDXGIFactory2,
    window: HWND,
    upload: (ID3D12Resource, *mut u8, u64),
    depth: ID3D12Resource,
    vectors: ID3D12Resource,
    /// A picture of the window's size, given as the HUD-less one if `hudless`.
    picture: ID3D12Resource,
    hudless: bool,
    /// Waited after each present, before its status is read.
    pause: Duration,
}

const REST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;

fn footprint(format: DXGI_FORMAT, width: usize, height: usize, pitch: usize) -> D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
    D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
        Offset: 0,
        Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
            Format: format,
            Width: width as u32,
            Height: height as u32,
            Depth: 1,
            RowPitch: pitch as u32,
        },
    }
}

impl Rig {
    fn new() -> Rig {
        let mut card = Card::new();
        let upload = card.shared((W * H * 4) as u64);
        // SAFETY: plain creation.
        let factory: IDXGIFactory2 = unsafe { CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)) }.expect("a factory");
        // Depth 0.5 everywhere, at half the picture's size.
        let depth = Rig::filled(&mut card, &upload, DXGI_FORMAT_R32_FLOAT, [W / 2, H / 2], 0.5f32.to_le_bytes());
        // Vectors from this frame to the last, in render pixels: what is at x
        // now was PAN further right (half as many here): (6.0, 0.0) as halves.
        let vectors = Rig::filled(&mut card, &upload, DXGI_FORMAT_R16G16_FLOAT, [W / 2, H / 2], [0x00, 0x46, 0, 0]);
        let picture = Rig::filled(&mut card, &upload, DXGI_FORMAT_R8G8B8A8_UNORM, [W, H], [90, 90, 90, 255]);
        let pause = Duration::from_millis(12);
        Rig { card, factory, window: window(), upload, depth, vectors, picture, hudless: false, pause }
    }

    fn filled(card: &mut Card, upload: &(ID3D12Resource, *mut u8, u64), format: DXGI_FORMAT, [width, height]: [usize; 2], texel: [u8; 4]) -> ID3D12Resource {
        let pitch = (width * 4).next_multiple_of(256);
        // SAFETY: a mapped buffer of W x H x 4 bytes, more than these rows.
        let bytes = unsafe { std::slice::from_raw_parts_mut(upload.1, pitch * height) };
        bytes.chunks_exact_mut(4).for_each(|t| t.copy_from_slice(&texel));
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: width as u64,
            Height: height as u32,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        };
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let mut made: Option<ID3D12Resource> = None;
        // SAFETY: plain creation, then a copy on the card's open list.
        unsafe {
            card.device
                .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut made)
                .expect("a texture");
        }
        let made = made.expect("a texture");
        copy(&card.list, &upload.0, footprint(format, width, height, pitch), &made);
        // SAFETY: the open list.
        unsafe { card.list.ResourceBarrier(&[transition(&made, D3D12_RESOURCE_STATE_COPY_DEST, REST)]) };
        card.run();
        made
    }

    fn desc() -> DXGI_SWAP_CHAIN_DESC1 {
        DXGI_SWAP_CHAIN_DESC1 {
            Width: W as u32,
            Height: H as u32,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            Flags: DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING.0 as u32,
            ..Default::default()
        }
    }

    /// The scene of frame `n` into the swap chain's buffer, on the open list.
    fn draw(&self, chain: &IDXGISwapChain3, n: usize) {
        // SAFETY: the mapped buffer, W x H x 4 bytes; the swap chain's current
        // buffer on the open list.
        unsafe {
            let bytes = std::slice::from_raw_parts_mut(self.upload.1, W * H * 4);
            for (y, row) in bytes.chunks_exact_mut(W * 4).enumerate() {
                for (x, t) in row.chunks_exact_mut(4).enumerate() {
                    let g = scene(x + PAN * n, y);
                    t.copy_from_slice(&[g, g, g, 255]);
                }
            }
            let back: ID3D12Resource = chain.GetBuffer(chain.GetCurrentBackBufferIndex()).expect("a buffer");
            self.card.list.ResourceBarrier(&[transition(&back, D3D12_RESOURCE_STATE_PRESENT, D3D12_RESOURCE_STATE_COPY_DEST)]);
            copy(&self.card.list, &self.upload.0, footprint(DXGI_FORMAT_R8G8B8A8_UNORM, W, H, W * 4), &back);
            self.card.list.ResourceBarrier(&[transition(&back, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_PRESENT)]);
        }
    }

    /// Frames 0..`count` given as the game gives them; each present's status.
    fn frames(&mut self, chain: &IDXGISwapChain3, count: usize) -> Vec<Status> {
        let order: Vec<u8> = (0..count).map(|n| if n == 0 { b'R' } else { b'N' }).collect();
        self.order(chain, &order)
    }

    /// Frames in this order: `N` on, `R` with a reset, `o` off with its
    /// number, `u` off without one, `r` as `R` but its number given before it is
    /// switched on; each present's status.
    fn order(&mut self, chain: &IDXGISwapChain3, order: &[u8]) -> Vec<Status> {
        let count = order.len();
        // Never a number again: XeLL's context lives as long as the process.
        static NUMBERS: AtomicU64 = AtomicU64::new(1);
        let first = NUMBERS.fetch_add(count as u64, Relaxed);
        let mut identity = [[0.0f32; 4]; 4];
        (0..4).for_each(|i| identity[i][i] = 1.0);
        (0..count)
            .map(|n| {
                let frame = first + n as u64;
                assert!(sleep(frame), "XeLL's sleep");
                assert!(marker(0, frame) && marker(1, frame) && marker(2, frame), "XeLL's markers");
                self.draw(chain, n);
                let on = matches!(order[n], b'N' | b'R' | b'r');
                if order[n] == b'r' {
                    present_id(frame).expect("a present id");
                }
                assert!(enable(on));
                let half = [W as u32 / 2, H as u32 / 2];
                if on {
                    tag(
                        frame,
                        &self.card.list,
                        Tag { texture: &self.depth, state: REST, size: half },
                        Tag { texture: &self.vectors, state: REST, size: half },
                        self.hudless.then_some(Tag { texture: &self.picture, state: REST, size: [W as u32, H as u32] }),
                    )
                    .expect("tagged");
                }
                self.card.run();
                let given = Constants {
                    view: identity,
                    projection: identity,
                    jitter: [0.0; 2],
                    vectors_scale: [1.0; 2],
                    reset: u32::from(order[n] != b'N'),
                    frame_ms: 16.0,
                };
                if on {
                    constants(frame, &given).expect("constants");
                }
                if !matches!(order[n], b'u' | b'r') {
                    present_id(frame).expect("a present id");
                }
                assert!(marker(3, frame) && marker(4, frame));
                // SAFETY: the proxy, whose buffer's list has run.
                unsafe { chain.Present(0, DXGI_PRESENT_ALLOW_TEARING) }.ok().expect("presented");
                assert!(marker(5, frame));
                pump();
                std::thread::sleep(self.pause);
                status().expect("a status")
            })
            .collect()
    }

    fn make(&self) -> (Chain, IDXGISwapChain3) {
        let flags = flags(true, false, false);
        let begun = std::time::Instant::now();
        while !warmed(&self.card.device, flags).expect("pipelines") {
            assert!(begun.elapsed() < Duration::from_secs(60), "the pipelines are not compiled");
            std::thread::sleep(Duration::from_millis(10));
        }
        println!("pipelines compiled in {:?}", begun.elapsed());
        let begun = std::time::Instant::now();
        let made = Chain::make(&self.card.device, &self.card.queue, &self.factory, self.window, &Rig::desc(), flags)
            .expect("XeSS-FG's swap chain");
        println!("swap chain made in {:?}", begun.elapsed());
        made
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        // SAFETY: our window, on its thread.
        let _ = unsafe { DestroyWindow(self.window) };
    }
}

fn copy(list: &ID3D12GraphicsCommandList, from: &ID3D12Resource, laid: D3D12_PLACED_SUBRESOURCE_FOOTPRINT, to: &ID3D12Resource) {
    let source = D3D12_TEXTURE_COPY_LOCATION {
        pResource: std::mem::ManuallyDrop::new(Some(from.clone())),
        Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: laid },
    };
    let target = D3D12_TEXTURE_COPY_LOCATION {
        pResource: std::mem::ManuallyDrop::new(Some(to.clone())),
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
    };
    // SAFETY: an open list and live resources; our references let go after.
    unsafe {
        list.CopyTextureRegion(&target, 0, 0, 0, &source, None);
        std::mem::ManuallyDrop::into_inner(source.pResource);
        std::mem::ManuallyDrop::into_inner(target.pResource);
    }
}

/// What the screen shows of the window, one byte a pixel (green).
fn on_screen() -> Vec<u8> {
    // SAFETY: a copy of the screen's part under our window into a bitmap of ours.
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, W as i32, H as i32);
        let before = SelectObject(memory, bitmap.into());
        BitBlt(memory, 0, 0, W as i32, H as i32, Some(screen), 40, 40, SRCCOPY).expect("the screen's picture");
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: W as i32,
                biHeight: -(H as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bytes = vec![0u8; W * H * 4];
        SelectObject(memory, before);
        GetDIBits(memory, bitmap, 0, H as u32, Some(bytes.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        bytes.chunks_exact(4).map(|t| t[1]).collect()
    }
}

/// How far `picture` has panned, in pixels, and its mean difference in levels
/// from the scene there; its middle, away from the edges the pan uncovers.
fn panned(picture: &[u8], most: usize) -> (usize, f64) {
    (0..=most)
        .map(|by| {
            let (mut sum, mut n) = (0u64, 0u64);
            for y in (100..H - 100).step_by(4) {
                for x in (200..W - 200).step_by(4) {
                    sum += u64::from(picture[y * W + x].abs_diff(scene(x + by, y)));
                    n += 1;
                }
            }
            (by, sum as f64 / n as f64)
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .expect("a place")
}

/// The card is offered one generated frame a frame by Intel's library.
#[test]
fn xess_is_offered_on_the_card() {
    let _one = held(&ONE);
    libraries();
    let card = Card::new();
    let (most, versions) = most(&card.device).expect("XeSS-FG on the card");
    println!("{versions}: at most {most} generated");
    assert!((1..=3).contains(&most));
}

/// Every steady frame shows two; the window goes from XeSS-FG's swap chain to
/// a plain one and back, as the generator is switched in the menu.
#[test]
fn xess_shows_two_frames_a_present_and_hands_the_window_back() {
    let _one = held(&ONE);
    libraries();
    let mut rig = Rig::new();
    for round in 0..2 {
        let (chain, proxy) = rig.make();
        assert!(live() && live_flags() == Some(chain.flags));
        count(1).expect("one generated");
        let shown = rig.frames(&proxy, 60);
        let two = shown[1..].iter().filter(|s| s.presented == 2 && s.result == 0 && s.enabled != 0).count();
        println!("round {round}: first {:?}; two frames shown at {two} of {}", &shown[..4], shown.len() - 1);
        assert_eq!(two, shown.len() - 1, "{shown:?}");
        rig.card.run();
        drop(proxy);
        drop(chain);
        assert!(!live());
        // SAFETY: a plain swap chain on the same window, presented and let go.
        unsafe {
            let plain: IDXGISwapChain3 = rig
                .factory
                .CreateSwapChainForHwnd(&rig.card.queue, rig.window, &Rig::desc(), None, None)
                .expect("the window is free again")
                .cast()
                .expect("a swap chain");
            for n in 0..5 {
                rig.draw(&plain, n);
                rig.card.run();
                plain.Present(0, DXGI_PRESENT_ALLOW_TEARING).ok().expect("presented");
            }
            rig.card.run();
        }
    }
    // SAFETY: a plain query.
    assert!(unsafe { rig.card.device.GetDeviceRemovedReason() }.is_ok(), "the device is removed");
}

/// Off and on again, with and without a number, and resets between: every
/// frame told on after one that was given its textures shows two.
#[test]
fn xess_generates_again_after_frames_without() {
    let _one = held(&ONE);
    libraries();
    let mut rig = Rig::new();
    // A new swap chain's first frames, as the game gives them.
    for (hudless, pause) in [(false, 12), (true, 12), (false, 0), (true, 0), (true, 50)] {
        (rig.hudless, rig.pause) = (hudless, Duration::from_millis(pause));
        let (chain, proxy) = rig.make();
        count(1).expect("one generated");
        let shown = rig.order(&proxy, b"uuuRNNNNNN");
        let said: Vec<_> = shown.iter().map(|s| (s.presented, s.result)).collect();
        println!("new swap chain, HUD-less {hudless}, {pause} ms: {said:?}");
        rig.card.run();
    }
    (rig.hudless, rig.pause) = (false, Duration::from_millis(12));
    let (chain, proxy) = rig.make();
    count(1).expect("one generated");
    // The number given while it is off is not taken: that frame's textures are
    // not found, and the frame after it has none before it.
    let early = rig.order(&proxy, b"oorNNN");
    println!("number before on: {:?}", early.iter().map(|s| (s.presented, s.result)).collect::<Vec<_>>());
    assert_eq!((early[2].result, early[3].presented, early[5].presented), (-14, 1, 2));
    let mut wrong = Vec::new();
    for order in ["uuuRNNN", "oooRNNN", "RNNNoRNNN", "RNNNuRNNN", "RNNNooooRNNN", "RNRNRRNNRRRNN"] {
        let shown = rig.order(&proxy, order.as_bytes());
        let said: Vec<_> = shown.iter().map(|s| (s.presented, s.result)).collect();
        println!("{order}: {said:?}");
        wrong.extend(order.bytes().zip(&shown).filter(|(k, s)| *k == b'N' && s.presented != 2).map(|(_, s)| (order, *s)));
    }
    rig.card.run();
    drop(proxy);
    drop(chain);
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// The generated frame lies half way between the two it is made of: with only
/// generated frames shown, the screen has the scene at n - 1/2 frames' pan
/// (the vectors' sense and scale, the depth's and the order are right).
#[test]
fn a_generated_frame_lies_half_way() {
    let _one = held(&ONE);
    libraries();
    let mut rig = Rig::new();
    let (chain, proxy) = rig.make();
    count(1).expect("one generated");
    debug(api().expect("the libraries"), held(&CONTEXT).as_ref().expect("a context"), 0);
    let frames = 40;
    let shown = rig.frames(&proxy, frames);
    std::thread::sleep(Duration::from_millis(200));
    pump();
    let (by, off) = panned(&on_screen(), PAN * (frames + 1));
    let half = PAN * (frames - 1) - PAN / 2;
    println!("last {:?}; the screen has the scene at {by} px (half way {half}), {off:.2} levels off", shown.last());
    rig.card.run();
    drop(proxy);
    drop(chain);
    assert!(by.abs_diff(half) <= 1, "at {by} px, half way is {half}");
    assert!(off < 6.0, "{off:.2} levels off");
}
