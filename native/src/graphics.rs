use slint::{Color, Image, Rgba8Pixel, SharedPixelBuffer};

pub fn rgb(h: f32, s: f32, v: f32) -> [u8; 3] {
    [5., 3., 1.].map(|n| {
        let k = (n + h / 60.).rem_euclid(6.);
        (255. * v * (1. - s * k.min(4. - k).clamp(0., 1.))).round() as u8
    })
}

pub fn hsv(code: &str) -> Option<[f32; 3]> {
    let text = code.trim().trim_start_matches('#');
    if text.len() != 6 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(text, 16).ok()?.to_be_bytes();
    let [r, g, b] = [r, g, b].map(|x| x as f32 / 255.);
    let v = r.max(g).max(b);
    let d = v - r.min(g).min(b);
    let h = if d == 0. {
        0.
    } else if v == r {
        (g - b) / d
    } else if v == g {
        (b - r) / d + 2.
    } else {
        (r - g) / d + 4.
    };
    Some([
        (h * 60.).rem_euclid(360.),
        if v == 0. { 0. } else { d / v },
        v,
    ])
}

// Sample the two curved edges in device pixels. Keeping the hue out of this
// function lets Slint reuse the image through every drag and animation frame.
fn coverage(x: f32, y: f32, inner: f32, outer: f32) -> u8 {
    let distance = x.hypot(y);
    let edge = (outer - distance).min(distance - inner);
    if edge > 0.71 {
        return 255;
    }
    if edge < -0.71 {
        return 0;
    }
    let mut hits = 0;
    for row in 0..8 {
        for col in 0..8 {
            let dx = x + (col as f32 - 3.5) / 8.;
            let dy = y + (row as f32 - 3.5) / 8.;
            let r2 = dx * dx + dy * dy;
            hits += i32::from(r2 >= inner * inner && r2 <= outer * outer);
        }
    }
    ((hits * 255 + 32) / 64) as u8
}
pub fn wheel(size: i32) -> Image {
    let width = size.clamp(1, 2048) as usize;
    let outer = width as f32 / 2.;
    let center = outer - 0.5;
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(width as u32, width as u32);
    for (i, p) in buffer.make_mut_slice().iter_mut().enumerate() {
        let x = (i % width) as f32 - center;
        let y = center - (i / width) as f32;
        let alpha = coverage(x, y, outer * 0.848, outer);
        if alpha > 0 {
            let [r, g, b] = rgb(x.atan2(y).to_degrees(), 1., 1.);
            *p = Rgba8Pixel::new(r, g, b, alpha);
        }
    }
    Image::from_rgba8(buffer)
}

pub fn color_square(hue: f32, size: i32, corner: f32) -> Image {
    let width = size.clamp(1, 2048) as usize;
    let [r, g, b] = rgb(hue, 1., 1.).map(f32::from);
    let radius = corner.clamp(0., width as f32 / 2.);
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(width as u32, width as u32);
    let span = (width as f32 - 1.).max(1.);
    for (y, row) in buffer.make_mut_slice().chunks_mut(width).enumerate() {
        let value = 1. - y as f32 / span;
        let dy = (radius - (y.min(width - 1 - y) as f32 + 0.5)).max(0.);
        for (x, pixel) in row.iter_mut().enumerate() {
            let sat = x as f32 / span;
            let dx = (radius - (x.min(width - 1 - x) as f32 + 0.5)).max(0.);
            let alpha = if dx > 0. && dy > 0. {
                (radius + 0.5 - dx.hypot(dy)).clamp(0., 1.)
            } else {
                1.
            };
            let [r, g, b] =
                [r, g, b].map(|channel| ((255. + (channel - 255.) * sat) * value).round() as u8);
            *pixel = Rgba8Pixel::new(r, g, b, (alpha * 255.).round() as u8);
        }
    }
    Image::from_rgba8(buffer)
}

// Only the narrow strips need new pixels during effect previews.
fn beam_alpha(distance: f32, radius: f32, end: f32) -> f32 {
    let core = (radius + 0.5 - distance).clamp(0., 1.);
    let glow =
        0.42 * ((4. - distance / radius) / 3.).clamp(0., 1.).powi(3) * (1. - end / radius).max(0.);
    core + (1. - core) * glow
}

pub fn beam(
    mode: i32,
    phase: f32,
    solid: Color,
    width: i32,
    height: i32,
    preset: i32,
    scale: f32,
) -> Image {
    let colors = crate::bar::colors(preset as u8);
    let w = width.clamp(1, 2048) as u32;
    let h = height.clamp(1, 160) as u32;
    let radius = h as f32 / 8.;
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(w, h);
    let pixels = buffer.make_mut_slice();
    let pulse = 0.575 + 0.425 * (phase * std::f32::consts::TAU).cos();
    // Every straight section shares the same antialiased cross-section.
    let straight: Vec<_> = (0..h)
        .map(|y| {
            let dy = (y as f32 + 0.5 - h as f32 / 2.).abs();
            beam_alpha(dy, radius, 0.)
        })
        .collect();
    for x in 0..w {
        let t = x as f32 / w as f32;
        let mut intensity = 1.;
        let base = match mode {
            0 => colors[(t * 7.) as usize],
            1 => [solid.red(), solid.green(), solid.blue()],
            2 => {
                intensity = pulse;
                rgb(340. + t * 180., 0.9, 1.)
            }
            3 => rgb(340. + t * 180. - phase * 360., 0.9, 1.),
            4 => {
                let position =
                    ((x as f32 + 0.5) / scale - phase * 56. - 4. + 7.).rem_euclid(14.) - 7.;
                intensity = ((4. - position.abs()) * scale + 0.5).clamp(0., 1.);
                [215, 143, 255]
            }
            5 => rgb(340. + t * 180. + phase * 360., 0.9, 1.),
            _ => {
                let d = (t + phase * 2. - 1.).rem_euclid(2.);
                intensity = (1. - d * 1.8).max(0.).max(((d - 1.94) * 16.).clamp(0., 1.));
                rgb(180. + d * 160., 1., 1.)
            }
        };
        let [r, g, b] = if mode == 0 || (preset != 0 && matches!(mode, 2 | 4..=6)) {
            let pos = if mode == 0 {
                t
            } else {
                1. - ((t + phase).fract() * 2. - 1.).abs()
            } * 6.;
            let i = (pos as usize).min(5);
            std::array::from_fn(|c| {
                (colors[i][c] as f32
                    + (colors[i + 1][c] as f32 - colors[i][c] as f32) * (pos - i as f32))
                    as u8
            })
        } else {
            base
        };
        let end = (radius + 0.5 - x.min(w - 1 - x) as f32).max(0.);
        for y in 0..h {
            let dy = (y as f32 + 0.5 - h as f32 / 2.).abs();
            let alpha = if end > 0. {
                beam_alpha(dy.hypot(end), radius, end)
            } else {
                straight[y as usize]
            };
            pixels[(y * w + x) as usize] =
                Rgba8Pixel::new(r, g, b, (255. * alpha * intensity) as u8);
        }
    }
    Image::from_rgba8(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn smooth_edges() {
        for size in [244., 305., 366., 488.] {
            let r = size / 2.;
            let inner = r * 0.848;
            assert_eq!(coverage(0., 0., inner, r), 0);
            assert_eq!(coverage(r * 0.92, 0., inner, r), 255);
            for edge in [inner, r] {
                assert!((110..=145).contains(&coverage(edge, 0., inner, r)));
            }
        }
    }
    #[test]
    fn roundtrip() {
        for hex in [
            "#00FFFF", "000000", "ffffff", "ee2512", "848484", "0000ff", "18ee39",
        ] {
            let [h, s, v] = hsv(hex).unwrap();
            let [r, g, b] = rgb(h, s, v);
            assert_eq!(
                format!("{r:02x}{g:02x}{b:02x}"),
                hex.trim_start_matches('#').to_lowercase()
            );
        }
        assert!(hsv("gg0022").is_none());
    }
}
