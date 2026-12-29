//! The colours and the measures every scene shares: a night over Leonida, violet ground, pink to orange light.

/// A colour, sRGB with straight alpha.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Color(pub [u8; 4]);

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
        Color([r, g, b, 255])
    }

    /// With this opacity, 0 to 1.
    pub const fn alpha(self, a: f32) -> Color {
        let [r, g, b, _] = self.0;
        Color([r, g, b, (a * 255.0 + 0.5) as u8])
    }

    /// Its opacity times `by`.
    pub fn times(self, by: f32) -> Color {
        let [r, g, b, a] = self.0;
        Color([r, g, b, (f32::from(a) * by + 0.5) as u8])
    }

    /// Between this and `to`.
    pub fn mix(self, to: Color, t: f32) -> Color {
        let t = t.clamp(0.0, 1.0);
        Color(std::array::from_fn(|i| (f32::from(self.0[i]) + (f32::from(to.0[i]) - f32::from(self.0[i])) * t + 0.5) as u8))
    }

    pub const fn bits(self) -> u32 {
        u32::from_le_bytes(self.0)
    }
}

pub const WHITE: Color = Color::rgb(255, 255, 255);
pub const CLEAR: Color = Color([0, 0, 0, 0]);

/// The ground of the menu, from its top left to its foot.
pub const NIGHT: Color = Color::rgb(18, 9, 34);
pub const DUSK: Color = Color::rgb(46, 16, 62);
/// A card on it, and one under the cursor.
pub const CARD: Color = Color::rgb(34, 22, 54);
pub const CARD_UP: Color = Color::rgb(58, 34, 84);
/// The stats' panel.
pub const PANEL: Color = Color::rgb(16, 14, 24);

pub const TEXT: Color = Color::rgb(246, 240, 252);
pub const SOFT: Color = Color::rgb(190, 178, 208);
pub const FAINT: Color = Color::rgb(134, 122, 156);

/// The sunset the picked things wear.
pub const PINK: Color = Color::rgb(255, 72, 152);
pub const CORAL: Color = Color::rgb(255, 112, 100);
pub const ORANGE: Color = Color::rgb(255, 168, 78);
pub const PURPLE: Color = Color::rgb(178, 108, 255);
pub const BLUE: Color = Color::rgb(84, 168, 255);
pub const TEAL: Color = Color::rgb(72, 220, 208);
pub const GREEN: Color = Color::rgb(108, 226, 146);
pub const YELLOW: Color = Color::rgb(255, 216, 92);
pub const RED: Color = Color::rgb(255, 88, 88);

/// The size of one unit of a scene laid out for a picture 1080 pixels high, in a picture of `size`: the height gives
/// it, except where the picture is narrower than 16:9 (then the width does), and it stays large enough to read.
pub fn unit(size: [u32; 2]) -> f32 {
    let (w, h) = (size[0] as f32, size[1] as f32);
    (h / 1080.0).min(w / 1920.0).max(0.62)
}

/// How far an animation has come: `from` towards `to` in a frame `dt` seconds long, `speed` a second.
pub fn ease(from: f32, to: f32, dt: f32, speed: f32) -> f32 {
    let t = 1.0 - (-speed * dt).exp();
    let next = from + (to - from) * t;
    if (next - to).abs() < 0.002 { to } else { next }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_unit_follows_the_picture() {
        assert_eq!(unit([1920, 1080]), 1.0);
        assert_eq!(unit([3840, 2160]), 2.0);
        assert_eq!(unit([3440, 1440]), 1440.0 / 1080.0);
        assert_eq!(unit([1280, 1024]), 1280.0 / 1920.0);
        assert_eq!(unit([640, 360]), 0.62);
    }

    #[test]
    fn colours_mix_and_fade() {
        assert_eq!(WHITE.alpha(0.5).0[3], 128);
        assert_eq!(WHITE.alpha(0.5).times(0.5).0[3], 64);
        assert_eq!(CLEAR.mix(WHITE, 1.0), WHITE);
        assert_eq!(Color::rgb(1, 2, 3).bits(), 0xFF03_0201);
    }
}
