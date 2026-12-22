use resvg::{tiny_skia, usvg};
use slint::{Color, Image, Rgba8Pixel, SharedPixelBuffer};
use std::fmt::Write;

thread_local! {
    // Use the same bundled typeface as the Slint controls, without loading system fonts.
    static SVG_OPTIONS: usvg::Options<'static> = {
        let mut options = usvg::Options::default();
        options.fontdb_mut().load_font_data(include_bytes!("../fonts/SemiBold.ttf").to_vec());
        options
    };
}

fn rgb_hex(color: Color) -> String {
    format!(
        "#{:02x}{:02x}{:02x}",
        color.red(),
        color.green(),
        color.blue()
    )
}

// Render the existing ABNT2 crop at the actual display resolution. The fade
// scales premultiplied color and alpha together, so it reveals the backdrop.
pub fn render(
    width: i32,
    height: i32,
    scale: f32,
    tint: Color,
    intensity: f32,
    panel: Color,
    line: Color,
) -> Image {
    let w = width.clamp(1, 2048) as u32;
    let h = height.clamp(1, 512) as u32;
    let scale = scale.max(0.1);
    let width = w as f32 / scale;
    let height = h as f32 / scale;
    let step = width / 15.;
    let key_height = height / 2.65;
    let middle = (height - key_height) / 2.;
    let tint_hex = rgb_hex(tint);
    let panel_hex = rgb_hex(panel);
    let panel_alpha = panel.alpha() as f32 / 255.;
    let (border, border_alpha, text) = if intensity > 0. {
        (tint_hex.clone(), 0.25 + 0.65 * intensity, "#f7f8fc")
    } else {
        (rgb_hex(line), line.alpha() as f32 / 255., "#b7bac7")
    };
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {width} {height}">
        <defs><linearGradient id="light" x1="0" y1="0" x2="0" y2="1">
        <stop stop-color="{tint_hex}" stop-opacity="{}"/>
        <stop offset="1" stop-color="{tint_hex}" stop-opacity="{}"/>
        </linearGradient></defs><g font-family="Plus Jakarta Sans" font-weight="600" text-anchor="middle" dominant-baseline="central">"##,
        intensity * 0.30,
        intensity * 0.07
    );
    let mut key = |caption: &str, x: f32, y: f32, width: f32, height: f32| {
        let width = (width - 4.).max(1.);
        let font = (width * 0.44).min(11.);
        let _ = write!(
            svg,
            r##"<rect x="{x}" y="{y}" width="{width}" height="{height}" rx="5" fill="{panel_hex}" fill-opacity="{panel_alpha}"/>
            <rect x="{}" y="{}" width="{}" height="{}" rx="4.5" fill="url(#light)" stroke="{border}" stroke-opacity="{border_alpha}" stroke-width="1"/>
            <text x="{}" y="{}" font-size="{font}" fill="{text}">{caption}</text>"##,
            x + 0.5,
            y + 0.5,
            (width - 1.).max(0.),
            (height - 1.).max(0.),
            x + width / 2.,
            y + height / 2.
        );
    };
    for (row, captions) in [
        "Tab Q W E R T Y U I O P ´ [",
        "Caps A S D F G H J K L Ç ~ ]",
        "Shift \\ Z X C V B N M , . ; / Shift",
    ]
    .into_iter()
    .enumerate()
    {
        let y = middle + (row as f32 - 1.) * (key_height + 4.);
        let first = if row == 2 { 1.25 } else { 1.5 };
        let mut x = 0.;
        for (i, caption) in captions.split_whitespace().enumerate() {
            let units = if i == 0 {
                first
            } else if row == 2 && i == 13 {
                1.75
            } else {
                1.
            };
            key(caption, x * step, y, units * step, key_height);
            x += units;
        }
    }
    key(
        "Enter",
        13.5 * step,
        middle - key_height - 4.,
        1.5 * step,
        key_height * 2. + 4.,
    );
    svg.push_str("</g></svg>");

    let tree = SVG_OPTIONS.with(|options| usvg::Tree::from_str(&svg, options));
    let (Ok(tree), Some(mut pixmap)) = (tree, tiny_skia::Pixmap::new(w, h)) else {
        return Image::default();
    };
    resvg::render(
        &tree,
        tiny_skia::Transform::identity(),
        &mut pixmap.as_mut(),
    );
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(w, h);
    let fade_height = ((middle - 4.) * scale).max(1.);
    for (y, (src, dst)) in pixmap
        .pixels()
        .chunks(w as usize)
        .zip(buffer.make_mut_slice().chunks_mut(w as usize))
        .enumerate()
    {
        let distance = y.min(h as usize - 1 - y) as f32;
        let t = (distance / fade_height).clamp(0., 1.);
        let opacity = t * t * (3. - 2. * t);
        let fade = |v: u8| (v as f32 * opacity).round() as u8;
        for (pixel, out) in src.iter().zip(dst) {
            *out = Rgba8Pixel::new(
                fade(pixel.red()),
                fade(pixel.green()),
                fade(pixel.blue()),
                fade(pixel.alpha()),
            );
        }
    }
    Image::from_rgba8_premultiplied(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_fades_to_transparent_at_both_edges() {
        let image = render(
            765,
            166,
            1.75,
            Color::from_rgb_u8(0, 228, 237),
            1.,
            Color::from_argb_u8(68, 74, 77, 91),
            Color::from_argb_u8(69, 120, 129, 154),
        );
        let buffer = image.to_rgba8().unwrap();
        assert_eq!((buffer.width(), buffer.height()), (765, 166));
        let pixels = buffer.as_slice();
        assert!(pixels[..765].iter().all(|pixel| pixel.a == 0));
        assert!(
            pixels[pixels.len() - 765..]
                .iter()
                .all(|pixel| pixel.a == 0)
        );
        // The center still contains opaque, antialiased Plus Jakarta Sans legends.
        assert!(
            pixels[65 * 765..100 * 765]
                .iter()
                .any(|pixel| { pixel.a > 240 && pixel.r > 235 && pixel.g > 235 && pixel.b > 235 })
        );
    }
}
