//! Pure-Rust chart graphics helper using `png` (zero Chromium/Puppeteer bloat):
//! - Anti-aliased SDF rounded pill/badge ARGB sprite generator (`CRSP` v1 format for MT5 `CCanvas`)
//! - Blind-Mode top-left MT5 symbol/date/OHLC header spoiler masker
//! - Zero-bloat offline matrix / side-by-side contact-sheet PNG compiler

use std::io::Cursor;

pub const CRSP_MAGIC: &[u8; 4] = b"CRSP";

/// Parses `#RRGGBB` or `#AARRGGBB` into `(a, r, g, b)`.
pub fn parse_argb_hex(hex: &str) -> [u8; 4] {
    let s = hex.trim().trim_start_matches('#');
    if s.is_ascii() && s.len() == 6 {
        let r = u8::from_str_radix(&s[0..2], 16).unwrap_or(0x18);
        let g = u8::from_str_radix(&s[2..4], 16).unwrap_or(0x18);
        let b = u8::from_str_radix(&s[4..6], 16).unwrap_or(0x1B);
        [0xFF, r, g, b]
    } else if s.is_ascii() && s.len() == 8 {
        let a = u8::from_str_radix(&s[0..2], 16).unwrap_or(0xFF);
        let r = u8::from_str_radix(&s[2..4], 16).unwrap_or(0x18);
        let g = u8::from_str_radix(&s[4..6], 16).unwrap_or(0x18);
        let b = u8::from_str_radix(&s[6..8], 16).unwrap_or(0x1B);
        [a, r, g, b]
    } else {
        [0xFF, 0x18, 0x18, 0x1B]
    }
}

/// Rasterizes an anti-aliased rounded pill/rectangle sprite into `CRSP` v1 binary format
/// (`magic[4] + width_u32_le + height_u32_le + argb_u32_le[w*h]`).
pub fn rasterize_rounded_pill_crsp(
    width: u32,
    height: u32,
    radius: f32,
    fill_argb: [u8; 4],
    border_argb: [u8; 4],
    border_width: f32,
) -> Vec<u8> {
    let w = width.clamp(2, 1024);
    let h = height.clamp(2, 512);
    let r = radius.clamp(0.0, (w.min(h) as f32) * 0.5);
    let hw = (w as f32) * 0.5;
    let hh = (h as f32) * 0.5;
    let bx = (hw - r).max(0.0);
    let by = (hh - r).max(0.0);

    let mut out = Vec::with_capacity(12 + (w as usize) * (h as usize) * 4);
    out.extend_from_slice(CRSP_MAGIC);
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&h.to_le_bytes());

    for y in 0..h {
        let py = (y as f32 + 0.5 - hh).abs();
        for x in 0..w {
            let px = (x as f32 + 0.5 - hw).abs();
            let dx = (px - bx).max(0.0);
            let dy = (py - by).max(0.0);
            let dist = (dx * dx + dy * dy).sqrt() + (px - bx).max(py - by).min(0.0) - r;

            // Smooth 1px anti-aliased edge
            let outer_cov = (0.5 - dist).clamp(0.0, 1.0);
            let inner_cov = if border_width > 0.0 {
                (0.5 - (dist + border_width)).clamp(0.0, 1.0)
            } else {
                outer_cov
            };
            let border_cov = (outer_cov - inner_cov).max(0.0);

            let fa = (fill_argb[0] as f32) / 255.0 * inner_cov;
            let ba = (border_argb[0] as f32) / 255.0 * border_cov;
            let out_a = (fa + ba).clamp(0.0, 1.0);

            let (rr, gg, bb) = if out_a > 0.001 {
                let rr = ((fill_argb[1] as f32 * fa + border_argb[1] as f32 * ba) / out_a)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                let gg = ((fill_argb[2] as f32 * fa + border_argb[2] as f32 * ba) / out_a)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                let bb = ((fill_argb[3] as f32 * fa + border_argb[3] as f32 * ba) / out_a)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                (rr, gg, bb)
            } else {
                (0, 0, 0)
            };
            let aa = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
            let packed = ((aa as u32) << 24)
                | ((rr as u32) << 16)
                | ((gg as u32) << 8)
                | (bb as u32);
            out.extend_from_slice(&packed.to_le_bytes());
        }
    }
    out
}

/// Decodes a PNG into tightly packed RGBA8 pixels `(width, height, rgba)`.
pub fn decode_png_rgba(png_bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let mut decoder = png::Decoder::new(Cursor::new(png_bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("PNG decode header failed: {e}"))?;
    let hdr = reader.info();
    if hdr.width == 0 || hdr.height == 0 || hdr.width > 8192 || hdr.height > 8192 {
        return Err(format!("PNG dimensions out of safe bounds: {}x{}", hdr.width, hdr.height));
    }
    let out_sz = reader.output_buffer_size().unwrap_or(0);
    if out_sz == 0 || out_sz > 64 * 1024 * 1024 {
        return Err("PNG decoded buffer exceeds 64 MiB safety limit".into());
    }
    let mut buf = vec![0u8; out_sz];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| format!("PNG decode frame failed: {e}"))?;
    let raw = &buf[..info.buffer_size()];
    let pixel_count = (info.width as usize) * (info.height as usize);
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity(pixel_count * 4);
            for c in raw.chunks_exact(3) {
                out.extend_from_slice(&[c[0], c[1], c[2], 0xFF]);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity(pixel_count * 4);
            for &g in raw {
                out.extend_from_slice(&[g, g, g, 0xFF]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity(pixel_count * 4);
            for c in raw.chunks_exact(2) {
                out.extend_from_slice(&[c[0], c[0], c[0], c[1]]);
            }
            out
        }
        other => return Err(format!("unsupported PNG color type: {other:?}")),
    };
    Ok((info.width, info.height, rgba))
}

/// Encodes RGBA8 pixels as a lossless PNG.
pub fn encode_png_rgba(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|e| format!("PNG encode header failed: {e}"))?;
        writer
            .write_image_data(rgba)
            .map_err(|e| format!("PNG encode data failed: {e}"))?;
    }
    Ok(out)
}

/// Masks MT5's built-in top-left chart header (symbol name, timeframe, OHLC, real date)
/// so Blind Mode snapshots cannot leak the real ticker or date.
pub fn mask_png_top_left_header(
    png_bytes: &[u8],
    mask_w: u32,
    mask_h: u32,
    fill_rgb: [u8; 3],
) -> Result<Vec<u8>, String> {
    mask_png_blind_regions(png_bytes, mask_w, mask_h, 0, 0, fill_rgb)
}

/// Masks MT5's Blind Mode spoiler regions: top-left symbol/date header, bottom time axis,
/// and right price axis (pass `0` for any region disabled by options).
pub fn mask_png_blind_regions(
    png_bytes: &[u8],
    top_left_w: u32,
    top_left_h: u32,
    bottom_axis_h: u32,
    right_axis_w: u32,
    fill_rgb: [u8; 3],
) -> Result<Vec<u8>, String> {
    let (w, h, mut rgba) = decode_png_rgba(png_bytes)?;
    let fill_rect = |rgba: &mut [u8], x0: u32, y0: u32, x1: u32, y1: u32| {
        let sx = x0.min(w);
        let sy = y0.min(h);
        let ex = x1.min(w);
        let ey = y1.min(h);
        for y in sy..ey {
            let row = (y as usize) * (w as usize) * 4;
            for x in sx..ex {
                let idx = row + (x as usize) * 4;
                rgba[idx] = fill_rgb[0];
                rgba[idx + 1] = fill_rgb[1];
                rgba[idx + 2] = fill_rgb[2];
                rgba[idx + 3] = 0xFF;
            }
        }
    };
    if top_left_w > 0 && top_left_h > 0 {
        fill_rect(&mut rgba, 0, 0, top_left_w, top_left_h);
    }
    if bottom_axis_h > 0 {
        let bh = bottom_axis_h.min(h);
        fill_rect(&mut rgba, 0, h.saturating_sub(bh), w, h);
    }
    if right_axis_w > 0 {
        let rw = right_axis_w.min(w);
        fill_rect(&mut rgba, w.saturating_sub(rw), 0, w, h);
    }
    encode_png_rgba(w, h, &rgba)
}

/// Compiles multiple snapshot PNGs into a clean offline matrix / side-by-side contact-sheet PNG.
pub fn compile_matrix_png(
    images: &[Vec<u8>],
    cols: usize,
    gap: u32,
    bg_rgb: [u8; 3],
) -> Result<Vec<u8>, String> {
    if images.is_empty() {
        return Err("cannot compile empty snapshot matrix".into());
    }
    let decoded: Vec<(u32, u32, Vec<u8>)> = images
        .iter()
        .map(|b| decode_png_rgba(b))
        .collect::<Result<Vec<_>, _>>()?;

    let gap = gap.min(128);
    let cols = cols.max(1).min(decoded.len());
    let rows = (decoded.len() + cols - 1) / cols;
    let cell_w = decoded.iter().map(|(w, _, _)| *w).max().unwrap_or(1).min(2048);
    let cell_h = decoded.iter().map(|(_, h, _)| *h).max().unwrap_or(1).min(1536);

    let out_w_u64 = (cols as u64)
        .checked_mul(cell_w as u64)
        .and_then(|v| v.checked_add(((cols as u64) + 1).saturating_mul(gap as u64)))
        .ok_or_else(|| "matrix width overflow".to_string())?;
    let out_h_u64 = (rows as u64)
        .checked_mul(cell_h as u64)
        .and_then(|v| v.checked_add(((rows as u64) + 1).saturating_mul(gap as u64)))
        .ok_or_else(|| "matrix height overflow".to_string())?;
    if out_w_u64.checked_mul(out_h_u64).map_or(true, |px| px > 32_000_000) {
        return Err("matrix canvas exceeds 32M pixel safety limit".into());
    }
    let out_w = out_w_u64 as u32;
    let out_h = out_h_u64 as u32;

    let mut canvas = vec![0u8; (out_w as usize) * (out_h as usize) * 4];
    for p in canvas.chunks_exact_mut(4) {
        p[0] = bg_rgb[0];
        p[1] = bg_rgb[1];
        p[2] = bg_rgb[2];
        p[3] = 0xFF;
    }

    for (i, (iw, ih, irgba)) in decoded.iter().enumerate() {
        let r = i / cols;
        let c = i % cols;
        let ox = gap + (c as u32) * (cell_w + gap);
        let oy = gap + (r as u32) * (cell_h + gap);
        let copy_w = (*iw).min(cell_w);
        let copy_h = (*ih).min(cell_h);
        for y in 0..copy_h {
            let src_row = (y as usize) * (*iw as usize) * 4;
            let dst_row = ((oy + y) as usize) * (out_w as usize) * 4 + (ox as usize) * 4;
            let span = (copy_w as usize) * 4;
            canvas[dst_row..dst_row + span].copy_from_slice(&irgba[src_row..src_row + span]);
        }
    }

    encode_png_rgba(out_w, out_h, &canvas)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pill_sprite_blind_mask_and_matrix_png_work_offline() {
        let crsp = rasterize_rounded_pill_crsp(48, 20, 8.0, [0xFF, 0x16, 0xA3, 0x4A], [0xFF, 0xFF, 0xFF, 0xFF], 1.0);
        assert_eq!(&crsp[0..4], CRSP_MAGIC);
        assert_eq!(crsp.len(), 12 + 48 * 20 * 4);

        let mut img_a = vec![0xEEu8; 40 * 30 * 4];
        for p in img_a.chunks_exact_mut(4) {
            p[3] = 0xFF;
        }
        let png_a = encode_png_rgba(40, 30, &img_a).unwrap();
        let masked = mask_png_top_left_header(&png_a, 16, 8, [0x11, 0x18, 0x27]).unwrap();
        let (mw, mh, mrgba) = decode_png_rgba(&masked).unwrap();
        assert_eq!((mw, mh), (40, 30));
        assert_eq!(&mrgba[0..3], &[0x11, 0x18, 0x27]);

        let masked_all = mask_png_blind_regions(&png_a, 16, 8, 6, 10, [0x11, 0x18, 0x27]).unwrap();
        let (bw, bh, brgba) = decode_png_rgba(&masked_all).unwrap();
        assert_eq!((bw, bh), (40, 30));
        // Top-left header masked
        assert_eq!(&brgba[0..3], &[0x11, 0x18, 0x27]);
        // Bottom time axis masked
        let bottom_idx = (29 * 40 + 20) * 4;
        assert_eq!(&brgba[bottom_idx..bottom_idx + 3], &[0x11, 0x18, 0x27]);
        // Right price axis masked
        let right_idx = (15 * 40 + 39) * 4;
        assert_eq!(&brgba[right_idx..right_idx + 3], &[0x11, 0x18, 0x27]);
        // Center untouched
        let center_idx = (15 * 40 + 15) * 4;
        assert_eq!(&brgba[center_idx..center_idx + 3], &[0xEE, 0xEE, 0xEE]);

        let matrix = compile_matrix_png(&[png_a, masked], 2, 4, [0x09, 0x09, 0x0B]).unwrap();
        let (cw, ch, _) = decode_png_rgba(&matrix).unwrap();
        assert_eq!(cw, 2 * 40 + 3 * 4);
        assert_eq!(ch, 30 + 2 * 4);
    }
}
