//! Работа с файлами-картинками без браузера: ресайз, кроп, сетка, дифф.
use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};
use anyhow::{bail, Context, Result};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType as PngFilter, PngEncoder};
use image::imageops::{self, FilterType};
use image::{ExtendedColorType, ImageEncoder, Rgba, RgbaImage};
use std::path::Path;
use std::sync::OnceLock;

const BG: Rgba<u8> = Rgba([36, 38, 43, 255]);
const LABEL_BG: Rgba<u8> = Rgba([20, 22, 26, 255]);
const LABEL_FG: Rgba<u8> = Rgba([245, 245, 245, 255]);
const LABEL_DIM: Rgba<u8> = Rgba([150, 158, 170, 255]);
/// Размер подписи, px, и высота плашки.
const LABEL_PX: f32 = 15.0;
const LABEL_H: u32 = 26;

/// Предел, после которого модель всё равно уменьшает картинку (длинная сторона / площадь).
pub const MODEL_MAX_EDGE: u32 = 1568;
const MODEL_MAX_PIXELS: f64 = 1_150_000.0;

static FONT_BYTES: &[u8] = include_bytes!("../assets/font.ttf");

fn font() -> &'static FontRef<'static> {
    static F: OnceLock<FontRef<'static>> = OnceLock::new();
    F.get_or_init(|| FontRef::try_from_slice(FONT_BYTES).expect("встроенный шрифт"))
}

pub fn load(p: &str) -> Result<RgbaImage> {
    Ok(image::open(p).with_context(|| format!("не могу открыть картинку {p}"))?.to_rgba8())
}

/// Сохраняет по расширению: .png (RGB, максимальное сжатие) или .jpg/.jpeg (качество 1..100).
pub fn save(img: &RgbaImage, p: &str, quality: u8) -> Result<()> {
    if let Some(d) = Path::new(p).parent() {
        std::fs::create_dir_all(d)?;
    }
    let ext = Path::new(p).extension().and_then(|e| e.to_str()).unwrap_or("png").to_lowercase();
    let rgb = image::DynamicImage::ImageRgba8(img.clone()).to_rgb8(); // альфа не нужна — минус 25% размера
    let mut f = std::io::BufWriter::new(std::fs::File::create(p)?);
    match ext.as_str() {
        "jpg" | "jpeg" => {
            JpegEncoder::new_with_quality(&mut f, quality.clamp(1, 100))
                .encode(rgb.as_raw(), rgb.width(), rgb.height(), ExtendedColorType::Rgb8)?;
        }
        "png" => {
            PngEncoder::new_with_quality(&mut f, CompressionType::Best, PngFilter::Adaptive)
                .write_image(rgb.as_raw(), rgb.width(), rgb.height(), ExtendedColorType::Rgb8)?;
        }
        other => bail!("формат .{other} не поддерживается (png, jpg)"),
    }
    Ok(())
}

/// Проверяем весь пакет до первой записи. Готовые файлы и исходники не заменяем.
pub fn batch(file: &str) -> Result<Vec<serde_json::Value>> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Crop { file: String, out: String, x: u32, y: u32, w: u32, h: u32 }
    #[derive(serde::Deserialize)]
    struct Plan { crops: Vec<Crop> }
    let plan: Plan = serde_yaml::from_str(&std::fs::read_to_string(file)?)?;
    if plan.crops.is_empty() { bail!("crops: нужен список областей"); }
    let mut outputs = std::collections::HashSet::new();
    let mut sources = std::collections::HashMap::new();
    for (i, c) in plan.crops.iter().enumerate() {
        let n = i + 1;
        let p = Path::new(&c.out);
        if p.try_exists()? || p.is_symlink() || !outputs.insert(crate::util::abs(&c.out)) {
            bail!("crops #{n}: путь уже занят: {}", c.out);
        }
        if !matches!(p.extension().and_then(|e| e.to_str()), Some("png" | "jpg" | "jpeg")) {
            bail!("crops #{n}: нужен формат png, jpg или jpeg");
        }
        if !sources.contains_key(&c.file) {
            sources.insert(&c.file, image::image_dimensions(&c.file).with_context(|| format!("crops #{n}: {}", c.file))?);
        }
        let (w,h) = sources[&c.file];
        if c.w == 0 || c.h == 0 || c.x.checked_add(c.w).is_none_or(|x| x > w) || c.y.checked_add(c.h).is_none_or(|y| y > h) {
            bail!("crops #{n}: область ({},{}) {}x{} вне {} ({w}x{h})", c.x, c.y, c.w, c.h, c.file);
        }
    }
    let mut results = Vec::new();
    let mut last = None;
    for c in &plan.crops {
        if last.as_ref().is_none_or(|(file, _)| file != &c.file) { last = Some((c.file.clone(), load(&c.file)?)); }
        let image = crop_safe(&last.as_ref().unwrap().1, c.x, c.y, c.w, c.h);
        if let Some(parent) = Path::new(&c.out).parent() { std::fs::create_dir_all(parent)?; }
        std::fs::File::create_new(&c.out).with_context(|| format!("нельзя создать {}", c.out))?;
        save(&image, &c.out, 85)?;
        results.push(serde_json::json!({"file":crate::util::abs(&c.out),"w":c.w,"h":c.h}));
    }
    Ok(results)
}

fn resize_to(img: &RgbaImage, w: u32, h: u32) -> RgbaImage {
    imageops::resize(img, w.max(1), h.max(1), FilterType::Lanczos3)
}

pub fn resize_width(img: &RgbaImage, max_w: u32) -> RgbaImage {
    if max_w == 0 || img.width() <= max_w {
        return img.clone();
    }
    let h = ((img.height() as f64) * (max_w as f64) / (img.width() as f64)).round();
    resize_to(img, max_w, h as u32)
}

/// Подгоняет под разрешение, которое модель всё равно увидит (≤1568 по длинной стороне и ≤~1.15 Мп):
/// так картинка не тратит лишнее место, а токены не меняются.
pub fn fit_for_model(img: &RgbaImage) -> RgbaImage {
    let (w, h) = (img.width() as f64, img.height() as f64);
    let mut s = 1.0_f64;
    let long = w.max(h);
    if long > MODEL_MAX_EDGE as f64 {
        s = s.min(MODEL_MAX_EDGE as f64 / long);
    }
    if w * h * s * s > MODEL_MAX_PIXELS {
        s = s.min((MODEL_MAX_PIXELS / (w * h)).sqrt());
    }
    if s >= 1.0 {
        return img.clone();
    }
    resize_to(img, (w * s).round() as u32, (h * s).round() as u32)
}

/// Кроп с заливкой белым за границами (безопасно для любых координат).
/// Пустой кадр: почти все пиксели (сетка 64×64) одного цвета — белый экран, недорисованная страница.
pub fn is_blank(img: &RgbaImage) -> bool {
    let (w, h) = img.dimensions();
    if w < 8 || h < 8 { return false; }
    // фон — цвет угла; пустой кадр — отличается меньше 0.01 % пикселей (шаг 2 px). Одиночный заголовок — уже не пусто.
    let first = *img.get_pixel(1, 1);
    let (mut diff, mut n) = (0u64, 0u64);
    for y in (0..h).step_by(2) { for x in (0..w).step_by(2) {
        let p = img.get_pixel(x, y);
        n += 1;
        if (0..3).any(|c| (p[c] as i32 - first[c] as i32).abs() > 12) { diff += 1; }
    } }
    (diff as f64) < (n as f64) * 0.0001
}

pub fn crop_safe(img: &RgbaImage, x: u32, y: u32, w: u32, h: u32) -> RgbaImage {
    let mut out = RgbaImage::from_pixel(w.max(1), h.max(1), Rgba([255, 255, 255, 255]));
    for oy in 0..h {
        for ox in 0..w {
            if x + ox < img.width() && y + oy < img.height() {
                out.put_pixel(ox, oy, *img.get_pixel(x + ox, y + oy));
            }
        }
    }
    out
}

/// Ширина строки в пикселях при размере `px`.
pub fn text_width(text: &str, px: f32) -> f32 {
    let sf = font().as_scaled(PxScale::from(px));
    text.chars().map(|c| sf.h_advance(sf.glyph_id(c))).sum()
}

/// Обрезает строку с «…», чтобы влезла в `max_w` px.
pub fn fit_text(text: &str, px: f32, max_w: f32) -> String {
    if text_width(text, px) <= max_w {
        return text.to_string();
    }
    let mut s: String = text.to_string();
    while !s.is_empty() && text_width(&format!("{s}…"), px) > max_w {
        s.pop();
    }
    format!("{s}…")
}

/// Рисует строку с антиалиасингом. `y` — верх строки.
pub fn draw_text(img: &mut RgbaImage, x: f32, y: f32, text: &str, px: f32, color: Rgba<u8>) {
    let scale = PxScale::from(px);
    let sf = font().as_scaled(scale);
    let mut caret = x;
    for c in text.chars() {
        let id = sf.glyph_id(c);
        let glyph = id.with_scale_and_position(scale, point(caret, y + sf.ascent()));
        caret += sf.h_advance(id);
        if let Some(og) = font().outline_glyph(glyph) {
            let b = og.px_bounds();
            og.draw(|gx, gy, cov| {
                let (px_, py_) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                if px_ < 0 || py_ < 0 || px_ as u32 >= img.width() || py_ as u32 >= img.height() {
                    return;
                }
                let dst = img.get_pixel_mut(px_ as u32, py_ as u32);
                for i in 0..3 {
                    dst[i] = (color[i] as f32 * cov + dst[i] as f32 * (1.0 - cov)).round() as u8;
                }
            });
        }
    }
}

fn fill(img: &mut RgbaImage, x: u32, y: u32, w: u32, h: u32, c: Rgba<u8>) {
    for yy in y..(y + h).min(img.height()) {
        for xx in x..(x + w).min(img.width()) {
            img.put_pixel(xx, yy, c);
        }
    }
}

pub const GRID_PAD: u32 = 8;

/// Ширина ячейки, при которой сетка из `cols` колонок помещается в разрешение модели без даунскейла.
pub fn auto_cell_width(cols: usize) -> u32 {
    let cols = cols.max(1) as u32;
    ((MODEL_MAX_EDGE - GRID_PAD * (cols + 1)) / cols).min(640)
}

/// Ширины колонок пропорционально ширине вьюпортов: сетка влезает в разрешение модели,
/// а каждый вьюпорт масштабируется одинаково (десктоп получает больше пикселей, мобильный — меньше).
pub fn proportional_widths(viewport_w: &[u32]) -> Vec<u32> {
    let cols = viewport_w.len().max(1) as u32;
    let sum: u32 = viewport_w.iter().sum::<u32>().max(1);
    let k = ((MODEL_MAX_EDGE - GRID_PAD * (cols + 1)) as f64 / sum as f64).min(1.0);
    viewport_w.iter().map(|w| ((*w as f64 * k).round() as u32).max(120)).collect()
}

/// Подпись ячейки: основной текст + приглушённое уточнение (например, вьюпорт) справа.
pub struct Label {
    pub main: String,
    pub dim: String,
}

/// Сетка: картинки приводятся к ширине `cell_w`, подписываются, раскладываются по `cols` колонок.
/// `max_cell_h` обрезает слишком высокие ячейки (полностраничные скриншоты).
pub fn grid(cells: &[(RgbaImage, Label)], cols: usize, col_w: &[u32], max_cell_h: u32) -> RgbaImage {
    let cols = cols.clamp(1, cells.len().max(1));
    let rows = cells.len().div_ceil(cols);
    let cw = |i: usize| -> u32 { col_w[(i % cols).min(col_w.len() - 1)] };
    let scaled: Vec<RgbaImage> = cells.iter().enumerate().map(|(i, (im, _))| {
        let cell_w = cw(i);
        let aspect = im.height() as f64 / im.width() as f64;
        let s = resize_to(im, cell_w, (cell_w as f64 * aspect).round() as u32);
        if s.height() > max_cell_h { crop_safe(&s, 0, 0, s.width(), max_cell_h) } else { s }
    }).collect();
    let row_h: Vec<u32> = (0..rows).map(|r| scaled[r * cols..((r + 1) * cols).min(scaled.len())].iter().map(|i| i.height()).max().unwrap_or(0)).collect();
    let total_w = GRID_PAD + (0..cols).map(|c| cw(c) + GRID_PAD).sum::<u32>();
    let total_h = GRID_PAD + row_h.iter().map(|h| h + LABEL_H + GRID_PAD).sum::<u32>();
    let mut out = RgbaImage::from_pixel(total_w, total_h, BG);
    let mut y = GRID_PAD;
    for r in 0..rows {
        for c in 0..cols {
            let i = r * cols + c;
            if i >= scaled.len() { break; }
            let cell_w = cw(c);
            let x = GRID_PAD + (0..c).map(|k| cw(k) + GRID_PAD).sum::<u32>();
            fill(&mut out, x, y, cell_w, LABEL_H, LABEL_BG);
            let label = &cells[i].1;
            let avail = cell_w as f32 - 16.0;
            let dim_w = if label.dim.is_empty() { 0.0 } else { text_width(&label.dim, LABEL_PX) + 10.0 };
            let main = fit_text(&label.main, LABEL_PX, (avail - dim_w).max(40.0));
            let ty = y as f32 + (LABEL_H as f32 - LABEL_PX) / 2.0 - 1.0;
            draw_text(&mut out, x as f32 + 8.0, ty, &main, LABEL_PX, LABEL_FG);
            if !label.dim.is_empty() {
                let dx = x as f32 + cell_w as f32 - 8.0 - text_width(&label.dim, LABEL_PX);
                draw_text(&mut out, dx, ty, &label.dim, LABEL_PX, LABEL_DIM);
            }
            imageops::overlay(&mut out, &scaled[i], x as i64, (y + LABEL_H) as i64);
        }
        y += row_h[r] + LABEL_H + GRID_PAD;
    }
    out
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Region { pub x: u32, pub y: u32, pub w: u32, pub h: u32, pub px: u32 }

pub struct Diff {
    pub w: u32,
    pub h: u32,
    #[allow(dead_code)]
    pub changed: u64,
    pub ratio: f64,
    pub size_mismatch: bool,
    pub regions: Vec<Region>,
    pub mask: Vec<bool>,
}

fn delta(a: &Rgba<u8>, b: &Rgba<u8>) -> u8 {
    (0..4).map(|i| a[i].abs_diff(b[i])).max().unwrap_or(0)
}

/// Попиксельный дифф с допуском `tol` (макс. разница по каналу) + кластеризация изменений в регионы.
pub fn diff(a: &RgbaImage, b: &RgbaImage, tol: u8) -> Diff {
    const B: u32 = 16; // размер блока
    const R: i64 = 2; // радиус слияния блоков (≈32px)
    let (w, h) = (a.width().max(b.width()), a.height().max(b.height()));
    let mut mask = vec![false; (w * h) as usize];
    let (bw, bh) = (w.div_ceil(B), h.div_ceil(B));
    // на блок: (minx, miny, maxx, maxy, count)
    let mut blocks: Vec<Option<(u32, u32, u32, u32, u32)>> = vec![None; (bw * bh) as usize];
    let mut changed = 0u64;
    for y in 0..h {
        for x in 0..w {
            let ch = match (a.get_pixel_checked(x, y), b.get_pixel_checked(x, y)) {
                (Some(p), Some(q)) => delta(p, q) > tol,
                _ => true,
            };
            if ch {
                changed += 1;
                mask[(y * w + x) as usize] = true;
                let bi = ((y / B) * bw + x / B) as usize;
                blocks[bi] = Some(match blocks[bi] {
                    None => (x, y, x, y, 1),
                    Some((x0, y0, x1, y1, n)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y), n + 1),
                });
            }
        }
    }
    let mut seen = vec![false; blocks.len()];
    let mut regions = Vec::new();
    for start in 0..blocks.len() {
        if blocks[start].is_none() || seen[start] { continue; }
        let (mut x0, mut y0, mut x1, mut y1, mut n) = (u32::MAX, u32::MAX, 0, 0, 0u32);
        let mut stack = vec![start];
        seen[start] = true;
        while let Some(i) = stack.pop() {
            let (a0, b0, a1, b1, c) = blocks[i].unwrap();
            x0 = x0.min(a0); y0 = y0.min(b0); x1 = x1.max(a1); y1 = y1.max(b1); n += c;
            let (cx, cy) = ((i as u32 % bw) as i64, (i as u32 / bw) as i64);
            for dy in -R..=R {
                for dx in -R..=R {
                    let (nx, ny) = (cx + dx, cy + dy);
                    if nx < 0 || ny < 0 || nx >= bw as i64 || ny >= bh as i64 { continue; }
                    let ni = (ny as u32 * bw + nx as u32) as usize;
                    if blocks[ni].is_some() && !seen[ni] {
                        seen[ni] = true;
                        stack.push(ni);
                    }
                }
            }
        }
        regions.push(Region { x: x0, y: y0, w: x1 - x0 + 1, h: y1 - y0 + 1, px: n });
    }
    regions.sort_by(|p, q| q.px.cmp(&p.px));
    Diff {
        w, h, changed,
        ratio: changed as f64 / (w as f64 * h as f64).max(1.0),
        size_mismatch: a.dimensions() != b.dimensions(),
        regions, mask,
    }
}

/// Бледная копия картинки с красным на изменившихся пикселях.
pub fn overlay(base: &RgbaImage, d: &Diff) -> RgbaImage {
    let mut out = RgbaImage::new(d.w, d.h);
    for y in 0..d.h {
        for x in 0..d.w {
            let px = if d.mask[(y * d.w + x) as usize] {
                Rgba([230, 30, 30, 255])
            } else if let Some(p) = base.get_pixel_checked(x, y) {
                let g = (p[0] as u32 * 30 + p[1] as u32 * 59 + p[2] as u32 * 11) / 100;
                let v = (g * 35 / 100 + 255 * 65 / 100) as u8;
                Rgba([v, v, v, 255])
            } else {
                Rgba([255, 255, 255, 255])
            };
            out.put_pixel(x, y, px);
        }
    }
    out
}

/// «Было | Стало» для одного региона с небольшим контекстом вокруг и координатами в подписи.
pub fn region_pair(a: &RgbaImage, b: &RgbaImage, r: &Region, margin: u32) -> RgbaImage {
    let (x, y) = (r.x.saturating_sub(margin), r.y.saturating_sub(margin));
    let (w, h) = (r.w + (r.x - x) + margin, r.h + (r.y - y) + margin);
    let (ca, cb) = (crop_safe(a, x, y, w, h), crop_safe(b, x, y, w, h));
    let gap = GRID_PAD;
    let width = (w * 2 + gap * 3).max(260); // минимум, чтобы поместились подписи
    let mut out = RgbaImage::from_pixel(width, h + LABEL_H + gap * 2, BG);
    fill(&mut out, 0, 0, width, LABEL_H, LABEL_BG);
    draw_text(&mut out, 8.0, 5.0, "before", LABEL_PX, LABEL_FG);
    let ax = (w + gap * 2) as f32 + 8.0;
    draw_text(&mut out, ax, 5.0, "after", LABEL_PX, LABEL_FG);
    let coords = format!("{}x{} @ {},{}", r.w, r.h, r.x, r.y);
    let cw = text_width(&coords, LABEL_PX);
    if ax + text_width("after", LABEL_PX) + 16.0 + cw < width as f32 {
        draw_text(&mut out, width as f32 - 8.0 - cw, 5.0, &coords, LABEL_PX, LABEL_DIM);
    }
    imageops::overlay(&mut out, &ca, gap as i64, (LABEL_H + gap) as i64);
    imageops::overlay(&mut out, &cb, (w + gap * 2) as i64, (LABEL_H + gap) as i64);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: u32, h: u32, c: [u8; 4]) -> RgbaImage { RgbaImage::from_pixel(w, h, Rgba(c)) }
    fn lab(s: &str) -> Label { Label { main: s.into(), dim: String::new() } }

    #[test]
    fn identical_has_no_diff() {
        let a = solid(100, 80, [10, 20, 30, 255]);
        let d = diff(&a, &a.clone(), 0);
        assert_eq!(d.changed, 0);
        assert!(d.regions.is_empty() && !d.size_mismatch);
    }

    #[test]
    fn tolerance_ignores_small_noise() {
        let a = solid(50, 50, [100, 100, 100, 255]);
        let b = solid(50, 50, [104, 100, 100, 255]);
        assert_eq!(diff(&a, &b, 8).changed, 0);
        assert_eq!(diff(&a, &b, 2).changed, 2500);
    }

    #[test]
    fn one_square_is_one_region() {
        let a = solid(200, 200, [255, 255, 255, 255]);
        let mut b = a.clone();
        for y in 40..60 { for x in 100..130 { b.put_pixel(x, y, Rgba([0, 0, 0, 255])); } }
        let d = diff(&a, &b, 0);
        assert_eq!(d.changed, 600);
        assert_eq!(d.regions.len(), 1);
        let r = &d.regions[0];
        assert_eq!((r.x, r.y, r.w, r.h), (100, 40, 30, 20));
    }

    #[test]
    fn far_apart_changes_are_two_regions() {
        let a = solid(300, 300, [255, 255, 255, 255]);
        let mut b = a.clone();
        b.put_pixel(5, 5, Rgba([0, 0, 0, 255]));
        b.put_pixel(290, 290, Rgba([0, 0, 0, 255]));
        assert_eq!(diff(&a, &b, 0).regions.len(), 2);
    }

    #[test]
    fn size_mismatch_flagged() {
        let d = diff(&solid(10, 10, [0, 0, 0, 255]), &solid(10, 20, [0, 0, 0, 255]), 0);
        assert!(d.size_mismatch);
        assert_eq!(d.changed, 100);
    }

    #[test]
    fn grid_dimensions() {
        let cells = vec![(solid(800, 600, [200, 0, 0, 255]), lab("a")), (solid(400, 300, [0, 200, 0, 255]), lab("b"))];
        let g = grid(&cells, 2, &[200, 200], 1000);
        assert_eq!(g.width(), 8 + 2 * (200 + 8));
        assert_eq!(g.height(), 8 + (150 + LABEL_H + 8));
    }

    #[test]
    fn auto_cell_width_fits_model_edge() {
        for cols in 1..=4 {
            let w = auto_cell_width(cols);
            assert!(GRID_PAD + cols as u32 * (w + GRID_PAD) <= MODEL_MAX_EDGE, "cols={cols}");
        }
        assert_eq!(auto_cell_width(1), 640);
    }

    #[test]
    fn proportional_widths_keep_ratio_and_fit() {
        let w = proportional_widths(&[375, 768, 1280]);
        assert!(w[0] < w[1] && w[1] < w[2]);
        assert!(GRID_PAD + w.iter().map(|x| x + GRID_PAD).sum::<u32>() <= MODEL_MAX_EDGE);
        assert_eq!(proportional_widths(&[300, 400]), vec![300, 400]); // маленькие не увеличиваются
    }

    #[test]
    fn grid_with_unequal_columns() {
        let cells = vec![(solid(100, 100, [9; 4]), lab("a")), (solid(300, 100, [9; 4]), lab("b"))];
        let g = grid(&cells, 2, &[100, 300], 1000);
        assert_eq!(g.width(), 8 + (100 + 8) + (300 + 8));
    }

    #[test]
    fn resize_keeps_aspect() {
        let r = resize_width(&solid(1000, 500, [0, 0, 0, 255]), 250);
        assert_eq!(r.dimensions(), (250, 125));
        assert_eq!(resize_width(&solid(100, 50, [0, 0, 0, 255]), 250).dimensions(), (100, 50));
    }

    #[test]
    fn fit_for_model_limits() {
        assert_eq!(fit_for_model(&solid(800, 600, [0; 4])).dimensions(), (800, 600)); // уже влезает
        let big = fit_for_model(&solid(2560, 1600, [0; 4]));
        assert!(big.width().max(big.height()) <= MODEL_MAX_EDGE);
        assert!((big.width() as f64 * big.height() as f64) <= MODEL_MAX_PIXELS + 2000.0);
        let tall = fit_for_model(&solid(1280, 6000, [0; 4]));
        assert!(tall.height() <= MODEL_MAX_EDGE);
    }

    #[test]
    fn text_fits_or_ellipsizes() {
        let w = text_width("hello", 15.0);
        assert!(w > 20.0);
        assert_eq!(fit_text("hello", 15.0, w + 1.0), "hello");
        let cut = fit_text("a-very-long-label-for-a-narrow-cell", 15.0, 60.0);
        assert!(cut.ends_with('…') && text_width(&cut, 15.0) <= 60.0);
        assert!(text_width("Привет", 15.0) > 0.0); // кириллица в шрифте
    }

    #[test]
    fn text_actually_draws_pixels() {
        let mut im = solid(120, 30, [0, 0, 0, 255]);
        draw_text(&mut im, 4.0, 4.0, "Aa1", 15.0, Rgba([255, 255, 255, 255]));
        assert!(im.pixels().any(|p| p[0] > 200), "нет белых пикселей текста");
        assert!(im.pixels().any(|p| p[0] > 20 && p[0] < 235), "нет антиалиасинга");
    }

    #[test]
    fn png_is_rgb_and_compact() {
        let im = solid(400, 300, [250, 250, 250, 255]);
        let p = std::env::temp_dir().join(format!("vt-test-{}.png", std::process::id()));
        save(&im, p.to_str().unwrap(), 80).unwrap();
        let size = std::fs::metadata(&p).unwrap().len();
        assert!(size < 2000, "плоская картинка должна быть крошечной, а не {size} байт");
        assert_eq!(image::open(&p).unwrap().color(), image::ColorType::Rgb8);
        let _ = std::fs::remove_file(p);
    }
}

#[cfg(test)]
mod blank_tests {
    use super::*;
    #[test]
    fn blank_detect() {
        let white = RgbaImage::from_pixel(200, 100, Rgba([255, 255, 255, 255]));
        assert!(is_blank(&white));
        let mut page = white.clone();
        for x in 20..180 { for y in 10..40 { page.put_pixel(x, y, Rgba([0, 0, 0, 255])); } }
        assert!(!is_blank(&page));
    }
}
