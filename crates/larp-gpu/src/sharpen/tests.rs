//! C3FIDELITY: the sharpening on the card, recorded as [`record`] has it, on pictures whose answers are known: a road
//! with a line on it as they stand in DLSS's output at night and by day.

use super::*;
use crate::ported::testcard::Card;

const FORMAT: DXGI_FORMAT = DXGI_FORMAT_R32G32B32A32_FLOAT;
const ALPHA: f32 = 0.25;
/// No whole number of groups, either way.
const ODD: [u32; 2] = [70, 45];
/// The size of [`line`]'s picture.
const SIZE: [u32; 2] = [96, 48];
/// What the screen shows of a road and of the paint on it.
const ROAD: f32 = 0.047;
const PAINTS: [(&str, [f32; 3]); 2] = [("grey", [0.35; 3]), ("yellow", [0.35, 0.26, 0.06])];
/// The light in the title's picture for 1 on the screen, 2^-EV: at 22:00 (EV -0.5) and at 13:00 (EV -12.9), from our runs.
const HOURS: [(&str, f32); 2] = [("night", 1.414), ("day", 7643.0)];

type Picture = Vec<[f32; 3]>;

fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// A picture row by row, from what stands at (x, y).
fn picture([width, height]: [u32; 2], of: impl Fn(u32, u32) -> [f32; 3]) -> Picture {
    (0..width * height).map(|i| of(i % width, i / width)).collect()
}

/// A road with a line on it that is not quite level, 2.4 texels wide, so that its middle is paint all along (the line is
/// Fidelity-Hustler's test's).
fn line(paint: [f32; 3], light: f32) -> Picture {
    picture(SIZE, |x, y| {
        let (middle, y) = (20.0 + 0.1 * (x as f32 - 8.0), y as f32);
        let covered = ((y + 1.0).min(middle + 1.2) - y.max(middle - 1.2)).clamp(0.0, 1.0);
        paint.map(|p| light * (ROAD + (p - ROAD) * covered))
    })
}

/// Along [`line`], over `light`: the least and the most of the columns' brightest texels, and the darkest texel of all.
fn along(all: &[[f32; 3]], light: f32) -> [f32; 3] {
    let column = |x: u32| (4..SIZE[1] - 4).map(move |y| luma(all[(y * SIZE[0] + x) as usize]) / light);
    let top: Vec<f32> = (8..SIZE[0] - 8).map(|x| column(x).fold(0.0, f32::max)).collect();
    [
        top.iter().copied().fold(f32::MAX, f32::min),
        top.iter().copied().fold(0.0, f32::max),
        (8..SIZE[0] - 8).flat_map(column).fold(f32::MAX, f32::min),
    ]
}

/// Noise of three channels, each from `least` to `most` in even steps of its logarithm.
fn noise(size: [u32; 2], least: f32, most: f32) -> Picture {
    let state = std::cell::Cell::new(0x2545_f491_4f6c_dd1du64);
    let next = || {
        let mut s = state.get();
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        state.set(s);
        (s >> 40) as f32 / (1u32 << 24) as f32
    };
    picture(size, |_, _| std::array::from_fn(|_| least * (most / least).powf(next())))
}

/// The card, and the pass made on it.
struct Bench {
    card: Card,
    pass: Pass,
}

impl Bench {
    fn new() -> Bench {
        let card = Card::new();
        let pass = Pass::new(&card.device).expect("the pass's heap and root signature");
        Bench { card, pass }
    }

    /// `picture` as the output, sharpened by way of the pass's copy, and read back.
    fn sharpened(&mut self, hdr: bool, strength: f32, size: [u32; 2], picture: &[[f32; 3]]) -> Picture {
        let [width, height] = size;
        assert_eq!(picture.len(), (width * height) as usize);
        let row = (width as usize * 16).next_multiple_of(256);
        let at = |i: usize| i / width as usize * row + i % width as usize * 16;
        let bytes = (row * height as usize) as u64;
        let (up, to, _) = self.card.shared(bytes);
        let (down, from, _) = self.card.shared(bytes);
        for (i, c) in picture.iter().enumerate() {
            // SAFETY: a mapped buffer that holds the picture's rows.
            unsafe { to.add(at(i)).cast::<[f32; 4]>().write_unaligned([c[0], c[1], c[2], ALPHA]) };
        }
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: width.into(),
            Height: height,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: FORMAT,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..Default::default()
        };
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let device = self.card.device.clone();
        let mut output: Option<ID3D12Resource> = None;
        // SAFETY: plain creation; the common state is the common layout.
        unsafe {
            device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut output)
        }
        .expect("a texture on the card");
        let output = output.expect("a texture");
        let copy = self.pass.copy(&device, &desc, hdr).expect("the pass's copy");
        let pipeline = self.pass.pipeline(&device, hdr).expect("the pipeline");
        let whole = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: a borrowed pointer the location never releases.
            pResource: unsafe { std::mem::transmute_copy(&output) },
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
        };
        let rows = |buffer: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: as above.
            pResource: unsafe { std::mem::transmute_copy(buffer) },
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: 0,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: FORMAT, Width: width, Height: height, Depth: 1, RowPitch: row as u32 },
                },
            },
        };
        let barrier = |layout, access| crate::barriers::around(&output, FIRST, layout, access);
        let l = self.card.list.clone();
        // SAFETY: the card's open list; objects of the test's own, alive until it has run.
        unsafe {
            crate::barriers::record_textures(&l, &barrier(LAYOUT_COMMON, ACCESS_COPY_DEST)[..1]);
            l.CopyTextureRegion(&whole, 0, 0, 0, &rows(&up), None);
            crate::barriers::record_textures(&l, &barrier(LAYOUT_UNORDERED_ACCESS, ACCESS_COPY_DEST)[1..]);
            self.pass.write(&device, &l, &Work { output: &output, copy: &copy, pipeline, strength });
            crate::barriers::record_textures(&l, &barrier(LAYOUT_UNORDERED_ACCESS, ACCESS_COPY_SOURCE)[..1]);
            l.CopyTextureRegion(&rows(&down), 0, 0, 0, &whole, None);
        }
        self.card.run();
        let texel = |i: usize| {
            // SAFETY: as above; the card is through with it.
            let [red, green, blue, alpha] = unsafe { from.add(at(i)).cast::<[f32; 4]>().read_unaligned() };
            assert_eq!(alpha, ALPHA, "alpha stays: texel {i}");
            [red, green, blue]
        };
        (0..picture.len()).map(texel).collect()
    }
}

/// What a texel is more than its four neighbours grows by three times the strength (AMD's strongest: 3).
#[test]
fn the_scale_is_even() {
    for s in [0.0f32, 0.1, 0.3, 0.5, 0.9, 1.0] {
        let [width, height, share, past] = words(s, 3440, 1440);
        assert_eq!((width, height, f32::from_bits(past)), (3440, 1440, 0.25 * s));
        let taken = 0.75 * f32::from_bits(share);
        assert!((taken / (1.0 - taken) - 3.0 * s).abs() < 1e-5, "{s}");
    }
    assert_eq!(words(7.0, 1, 1), words(1.0, 1, 1));
}

/// A thin line that is not quite level, white and yellow, at the light of a night and of a day, stays whole and is brighter
/// than it was, with no rim beyond the hold. (NVIDIA Image Scaling, the filter before, broke the same line at night: its
/// brightest columns were 1.93 to 2.47 times its darkest. docs/topics/fidelity-ports.md "Sharpening".)
#[test]
fn a_thin_line_stays_whole() {
    let mut bench = Bench::new();
    for (hour, light) in HOURS {
        for (colour, paint) in PAINTS {
            let before = line(paint, light);
            let [least, most, _] = along(&before, light);
            assert!(most < 1.0001 * least, "the line is whole before: {least} to {most}");
            for (strength, whole) in [(0.3, 1.03), (0.5, 1.03), (1.0, 1.04)] {
                let after @ [least, most, darkest] = along(&bench.sharpened(true, strength, SIZE, &before), light);
                assert!(most / least < whole, "{hour} {colour} {strength}: beads, {after:?}");
                assert!(least > (1.0 + 0.2 * strength) * luma(paint), "{hour} {colour} {strength}: it does nothing, {after:?}");
                let past = 1.001 * (1.0 + 0.25 * strength);
                assert!(most < past * luma(paint) && darkest > ROAD / past, "{hour} {colour} {strength}: rims, {after:?}");
            }
        }
    }
}

/// Nothing comes out beyond the darkest and the brightest of the five texels by more than its share, whatever the picture.
#[test]
fn what_comes_out_is_held() {
    let mut bench = Bench::new();
    let [width, height] = ODD;
    for (hdr, least, most) in [(true, 1e-3, 1e3), (false, 0.01, 1.0)] {
        let before = noise(ODD, least, most);
        for strength in [0.3f32, 1.0] {
            let after = bench.sharpened(hdr, strength, ODD, &before);
            let mut beyond = 0;
            for (i, c) in after.iter().enumerate() {
                let (x, y) = (i as u32 % width, i as u32 / width);
                let five = [(x, y), (x.saturating_sub(1), y), ((x + 1).min(width - 1), y), (x, y.saturating_sub(1)), (x, (y + 1).min(height - 1))]
                    .map(|(x, y)| luma(before[(y * width + x) as usize]));
                let (dark, bright) = five.iter().fold((f32::MAX, 0.0f32), |(a, b), &v| (a.min(v), b.max(v)));
                let (now, past) = (luma(*c), 1.0 + 0.25 * strength);
                assert!(now < 1.0001 * bright * past && now > dark / past / 1.0001, "{hdr} {strength} {x} {y}: {now} of {five:?}");
                assert!(hdr || c.iter().all(|v| (0.0..=1.0).contains(v)), "{strength} {x} {y}: {c:?}");
                beyond += u32::from(now > 1.001 * bright || now < dark / 1.001);
            }
            assert!(beyond > width * height / 10, "{hdr} {strength}: only {beyond} texels need the hold: the test sees nothing");
        }
    }
}

/// An edge over two texels is harder, by the same at any hour, and what is even on both sides stays as it is.
#[test]
fn an_edge_is_harder_by_the_same_at_any_hour() {
    let mut bench = Bench::new();
    let step = |x: u32| [0.2f32, 0.3, 0.5, 0.6][(x.clamp(33, 36) - 33) as usize];
    let lights = [(true, HOURS[0].1), (true, HOURS[1].1), (false, 1.0)];
    for (strength, least, most) in [(0.3, 1.1, 1.3), (1.0, 1.4, 1.6)] {
        let steeper = lights.map(|(hdr, light)| {
            let before = picture(ODD, |x, _| [light * step(x); 3]);
            let after = bench.sharpened(hdr, strength, ODD, &before);
            for (i, (a, b)) in after.iter().zip(&before).enumerate() {
                assert!((32..=37).contains(&(i as u32 % ODD[0])) || a == b, "{strength} {light}: texel {i}, {b:?} to {a:?}");
            }
            let middle = |x: u32| after[(20 * ODD[0] + x) as usize][0] / light;
            (middle(35) - middle(34)) / 0.2
        });
        println!("strength {strength}: an edge is {steeper:?} times as steep (night, day, 0 to 1)");
        assert!(steeper[..2].iter().all(|s| (least..most).contains(s)) && steeper[2] > 1.05, "{strength}: {steeper:?}");
        assert!((steeper[0] - steeper[1]).abs() < 1e-3, "{strength}: {steeper:?}");
    }
}

/// An even colour stays to the bit; beside a yellow line grey stays grey.
#[test]
fn a_colour_stays_what_it_is() {
    let mut bench = Bench::new();
    for colour in [[0.9f32, 0.3, 0.0], [0.002, 0.0, 0.001], [40.0, 900.0, 3000.0], [0.0; 3]] {
        let before = picture(ODD, |_, _| colour);
        assert!(bench.sharpened(true, 1.0, ODD, &before) == before, "{colour:?}");
    }
    for (hour, light) in HOURS {
        let before = line(PAINTS[1].1, light);
        let after = bench.sharpened(true, 1.0, SIZE, &before);
        let mut changed = 0;
        for (i, (a, b)) in after.iter().zip(&before).enumerate() {
            let by: [f32; 3] = std::array::from_fn(|c| a[c] / b[c]);
            assert!(by.iter().all(|v| (v / by[0] - 1.0).abs() < 1e-4), "{hour}, texel {i}: {b:?} to {a:?}");
            changed += u32::from((by[0] - 1.0).abs() > 0.05);
        }
        assert!(changed > SIZE[0] * 2, "{hour}: only {changed} texels changed");
    }
}

/// Black, less than nothing, no number and no end come out as numbers a half float holds, and spoil nothing round them.
#[test]
fn no_picture_makes_what_is_no_number() {
    let mut bench = Bench::new();
    for bad in [0.0f32, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        // One texel of nothing else, and one of a single channel.
        let before = picture(ODD, |x, y| match (x, y) {
            (12, 8) => [bad; 3],
            (40, 30) => [0.5, bad, 0.5],
            _ => [0.5; 3],
        });
        for strength in [0.3, 1.0] {
            let after = bench.sharpened(true, strength, ODD, &before);
            assert!(after.iter().flatten().all(|v| (0.0..=65504.0).contains(v)), "{bad} {strength}");
            let mut far = after.iter().enumerate().filter(|(i, _)| {
                let (x, y) = (*i as i32 % ODD[0] as i32, *i as i32 / ODD[0] as i32);
                (x - 12).abs() + (y - 8).abs() > 1 && (x - 40).abs() + (y - 30).abs() > 1
            });
            assert!(far.all(|(_, c)| *c == [0.5; 3]), "{bad} {strength}");
        }
    }
}

/// At strength 0 the program gives back every texel to the bit ([`record`] does not run it at all there).
#[test]
fn strength_0_changes_nothing() {
    let mut bench = Bench::new();
    let before = noise(ODD, 1e-3, 1e3);
    assert!(bench.sharpened(true, 0.0, ODD, &before) == before);
    for (_, light) in HOURS {
        let before = line(PAINTS[1].1, light);
        assert!(bench.sharpened(true, 0.0, SIZE, &before) == before);
    }
}
