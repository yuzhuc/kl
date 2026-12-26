//! Fixed studio lighting adapted to the active KL terminal theme.

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Lighting {
    background: [f64; 3],
    key: [f64; 3],
    shadow: [f64; 3],
    fill: [f64; 3],
    rim: [f64; 3],
    highlight: [f64; 3],
}

impl Lighting {
    pub(super) fn terminal(fg: (u8, u8, u8), bg: (u8, u8, u8)) -> Self {
        let background = [f64::from(bg.0), f64::from(bg.1), f64::from(bg.2)];
        if is_light(bg) {
            let key = [f64::from(fg.0), f64::from(fg.1), f64::from(fg.2)];
            Self {
                background,
                key,
                shadow: std::array::from_fn(|i| background[i] * 0.65 + key[i] * 0.35),
                fill: key,
                rim: key,
                highlight: key,
            }
        } else {
            Self {
                background,
                key: [210.0, 221.0, 235.0],
                shadow: [52.0, 71.0, 105.0],
                fill: [76.0, 118.0, 159.0],
                rim: [91.0, 196.0, 216.0],
                highlight: [255.0, 244.0, 218.0],
            }
        }
    }

    pub(super) fn shade(&self, [nx, ny, nz]: [f64; 3], depth: f64, grain: f64) -> u32 {
        let diffuse = (nx * -0.410 + ny * -0.564 + nz * 0.718 + grain).clamp(0.0, 1.0);
        let bounce = (nx * 0.55 + ny * 0.2 - nz * 0.35).clamp(0.0, 1.0) * (1.0 - diffuse) * 0.38;
        let edge = (1.0 - nz.clamp(-1.0, 1.0).abs()).powf(2.4)
            * (nx * 0.85 - ny * 0.38).clamp(0.0, 1.0)
            * 0.82;
        let gloss = (nx * -0.220 + ny * -0.302 + nz * 0.928)
            .clamp(0.0, 1.0)
            .powi(18)
            * 0.96;
        let base = (1.0 - bounce) * (1.0 - edge) * (1.0 - gloss);
        let gain = (0.90 + depth * 0.18).clamp(0.68, 1.0);
        let rgb: [u8; 3] = std::array::from_fn(|i| {
            let value = self.shadow[i] * (1.0 - diffuse) * base
                + self.key[i] * diffuse * base
                + self.fill[i] * bounce * (1.0 - edge) * (1.0 - gloss)
                + self.rim[i] * edge * (1.0 - gloss)
                + self.highlight[i] * gloss;
            (self.background[i] + (value - self.background[i]) * gain).round() as u8
        });
        u32::from_be_bytes([0, rgb[0], rgb[1], rgb[2]])
    }
}

fn is_light((red, green, blue): (u8, u8, u8)) -> bool {
    0.299 * f32::from(red) + 0.587 * f32::from(green) + 0.114 * f32::from(blue) > 128.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_and_light_themes_keep_the_mark_visible() {
        let dark = Lighting::terminal((230, 237, 243), (13, 17, 23));
        let light = Lighting::terminal((31, 35, 40), (255, 255, 255));
        for lighting in [dark, light] {
            let color = lighting.shade([0.0, 0.0, 1.0], 0.0, 0.0).to_be_bytes();
            let distance = color[1..]
                .iter()
                .zip(lighting.background.iter())
                .map(|(channel, background)| i32::from(*channel) - *background as i32)
                .map(i32::abs)
                .sum::<i32>();
            assert!(distance > 20, "shaded cell must contrast with background");
        }
    }
}
