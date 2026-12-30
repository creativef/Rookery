//! A whole page drawn off screen, at any length: for "Save as picture" and
//! "Save as PDF". The page is laid out by egui exactly as on screen (charts,
//! pictures and all), then its triangles are painted onto a picture here,
//! in the Day palette, with no window and no new package.

use egui::{Color32, ColorImage, Pos2, Rect, TextureId, Vec2};
use std::collections::HashMap;

use crate::model::App;

/// The page's width on paper, in points; drawn at twice that for sharpness.
pub const WIDTH: f32 = 860.0;
pub const SCALE: f32 = 2.0;
/// Even a very long page stops here (about 30 screens).
const MAX_HEIGHT: f32 = 30_000.0;

/// Draw the page and return its picture, or None when it's gone.
pub fn render(app: &mut App, page: u64) -> Option<ColorImage> {
    app.page_index(page)?;
    crate::theme::in_day(|| render_day(app, page))
}

fn render_day(app: &mut App, page: u64) -> Option<ColorImage> {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    crate::theme::allow_relayout(&ctx);
    crate::theme::apply(&ctx);
    ctx.set_pixels_per_point(SCALE);
    let run = |app: &mut App, h: f32| {
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH, h)));
        input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(SCALE);
        let mut used = 0.0;
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::none().fill(crate::theme::BG_PANEL()).inner_margin(egui::Margin::same(40.0))).show(ctx, |ui| {
                crate::pages_ui::print_body(ui, app, page);
                used = ui.min_rect().bottom() + 40.0;
            });
        });
        (out, used)
    };
    // lay out once to learn the height, then draw at exactly that height
    let mut textures: HashMap<TextureId, ColorImage> = HashMap::new();
    let (first, used) = run(app, MAX_HEIGHT);
    take_textures(&mut textures, &first.textures_delta);
    let h = used.clamp(200.0, MAX_HEIGHT).ceil();
    let (_, _) = run(app, h);
    let (out, _) = run(app, h);
    take_textures(&mut textures, &out.textures_delta);
    let prims = ctx.tessellate(out.shapes, SCALE);
    let size = [(WIDTH * SCALE) as usize, (h * SCALE) as usize];
    let mut img = paint(size, Color32::WHITE, &prims, &textures);
    // trim the blank paper below the last line, keeping a margin
    let w = img.size[0];
    let last = (0..img.size[1]).rev().find(|y| img.pixels[y * w..(y + 1) * w].iter().any(|p| *p != Color32::WHITE)).unwrap_or(0);
    let keep = (last + (40.0 * SCALE) as usize).min(img.size[1]);
    img.pixels.truncate(keep * w);
    img.size[1] = keep;
    Some(img)
}

fn take_textures(store: &mut HashMap<TextureId, ColorImage>, delta: &egui::TexturesDelta) {
    for (id, d) in &delta.set {
        let img = match &d.image {
            egui::ImageData::Color(c) => (**c).clone(),
            egui::ImageData::Font(f) => ColorImage { size: f.size, pixels: f.srgba_pixels(None).collect() },
        };
        match d.pos {
            None => {
                store.insert(*id, img);
            }
            Some([x, y]) => {
                if let Some(base) = store.get_mut(id) {
                    for row in 0..img.size[1] {
                        for col in 0..img.size[0] {
                            if y + row < base.size[1] && x + col < base.size[0] {
                                base.pixels[(y + row) * base.size[0] + x + col] = img.pixels[row * img.size[0] + col];
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Paint egui's triangles: premultiplied colour times the texture, blended
/// over what's there, inside each clip rectangle.
pub fn paint(size: [usize; 2], bg: Color32, prims: &[egui::ClippedPrimitive], textures: &HashMap<TextureId, ColorImage>) -> ColorImage {
    let (w, h) = (size[0], size[1]);
    let mut px = vec![[bg.r() as f32, bg.g() as f32, bg.b() as f32]; w * h];
    for p in prims {
        let egui::epaint::Primitive::Mesh(mesh) = &p.primitive else { continue };
        let clip = Rect::from_min_max(p.clip_rect.min * SCALE, p.clip_rect.max * SCALE).intersect(Rect::from_min_size(Pos2::ZERO, Vec2::new(w as f32, h as f32)));
        if clip.width() <= 0.0 || clip.height() <= 0.0 {
            continue;
        }
        let tex = textures.get(&mesh.texture_id);
        for tri in mesh.indices.chunks_exact(3) {
            let v = [&mesh.vertices[tri[0] as usize], &mesh.vertices[tri[1] as usize], &mesh.vertices[tri[2] as usize]];
            let pt = |k: usize| Pos2::new(v[k].pos.x * SCALE, v[k].pos.y * SCALE);
            let (a, b, c) = (pt(0), pt(1), pt(2));
            let area = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
            if area.abs() < 1e-6 {
                continue;
            }
            let x0 = a.x.min(b.x).min(c.x).max(clip.min.x).floor() as i64;
            let x1 = a.x.max(b.x).max(c.x).min(clip.max.x).ceil() as i64;
            let y0 = a.y.min(b.y).min(c.y).max(clip.min.y).floor() as i64;
            let y1 = a.y.max(b.y).max(c.y).min(clip.max.y).ceil() as i64;
            for y in y0.max(0)..y1.min(h as i64) {
                for x in x0.max(0)..x1.min(w as i64) {
                    let q = Pos2::new(x as f32 + 0.5, y as f32 + 0.5);
                    let w0 = ((b.x - q.x) * (c.y - q.y) - (b.y - q.y) * (c.x - q.x)) / area;
                    let w1 = ((c.x - q.x) * (a.y - q.y) - (c.y - q.y) * (a.x - q.x)) / area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                        continue;
                    }
                    let mut col = [0.0f32; 4];
                    for (k, wk) in [w0, w1, w2].into_iter().enumerate() {
                        let cc = v[k].color;
                        col[0] += cc.r() as f32 * wk;
                        col[1] += cc.g() as f32 * wk;
                        col[2] += cc.b() as f32 * wk;
                        col[3] += cc.a() as f32 * wk;
                    }
                    if let Some(t) = tex {
                        let u = v[0].uv.x * w0 + v[1].uv.x * w1 + v[2].uv.x * w2;
                        let vv = v[0].uv.y * w0 + v[1].uv.y * w1 + v[2].uv.y * w2;
                        let tx = ((u * t.size[0] as f32) as usize).min(t.size[0].saturating_sub(1));
                        let ty = ((vv * t.size[1] as f32) as usize).min(t.size[1].saturating_sub(1));
                        let s = t.pixels[ty * t.size[0] + tx];
                        col[0] *= s.r() as f32 / 255.0;
                        col[1] *= s.g() as f32 / 255.0;
                        col[2] *= s.b() as f32 / 255.0;
                        col[3] *= s.a() as f32 / 255.0;
                    }
                    let keep = 1.0 - col[3] / 255.0;
                    let d = &mut px[y as usize * w + x as usize];
                    d[0] = col[0] + d[0] * keep;
                    d[1] = col[1] + d[1] * keep;
                    d[2] = col[2] + d[2] * keep;
                }
            }
        }
    }
    ColorImage { size, pixels: px.into_iter().map(|p| Color32::from_rgb(p[0].clamp(0.0, 255.0) as u8, p[1].clamp(0.0, 255.0) as u8, p[2].clamp(0.0, 255.0) as u8)).collect() }
}

// ------------------------------------------------------------------ PDF

/// The picture as a PDF: A4 pages, the page cut between lines (on a row of
/// plain background) so no text is sliced, each part a compressed image.
pub fn pdf(title: &str, img: &ColorImage, bg: Color32) -> Vec<u8> {
    let (pw, ph, margin) = (595.0_f32, 842.0_f32, 36.0_f32);
    let scale = (pw - margin * 2.0) / img.size[0] as f32;
    let slice = ((ph - margin * 2.0) / scale) as usize;
    let mut cuts = vec![0usize];
    while img.size[1] - cuts.last().unwrap() > slice {
        let start = *cuts.last().unwrap();
        let target = start + slice;
        // look upward for a row of plain background
        let plain_row = |y: usize| img.pixels[y * img.size[0]..(y + 1) * img.size[0]].iter().all(|p| p.r().abs_diff(bg.r()) < 4 && p.g().abs_diff(bg.g()) < 4 && p.b().abs_diff(bg.b()) < 4);
        let cut = (target.saturating_sub(slice / 4)..=target).rev().find(|y| plain_row(*y)).unwrap_or(target);
        cuts.push(cut);
    }
    cuts.push(img.size[1]);
    let mut objs: Vec<Vec<u8>> = Vec::new();
    // 1 catalog, 2 pages, then per page: page, content, image
    let n = cuts.len() - 1;
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 3 + i * 3)).collect();
    objs.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    objs.push(format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")).into_bytes());
    for i in 0..n {
        let (y0, y1) = (cuts[i], cuts[i + 1]);
        let (iw, ih) = (img.size[0], y1 - y0);
        let idat = png_idat(img, y0, y1);
        let (dw, dh) = (iw as f32 * scale, ih as f32 * scale);
        let content = format!("q {dw:.2} 0 0 {dh:.2} {margin:.2} {:.2} cm /Im0 Do Q\n", ph - margin - dh);
        let page = 3 + i * 3;
        objs.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {pw} {ph}] /Resources << /XObject << /Im0 {} 0 R >> >> /Contents {} 0 R >>", page + 2, page + 1).into_bytes());
        let mut c = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
        c.extend_from_slice(content.as_bytes());
        c.extend_from_slice(b"\nendstream");
        objs.push(c);
        let mut im = format!(
            "<< /Type /XObject /Subtype /Image /Width {iw} /Height {ih} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /DecodeParms << /Predictor 15 /Colors 3 /BitsPerComponent 8 /Columns {iw} >> /Length {} >>\nstream\n",
            idat.len()
        )
        .into_bytes();
        im.extend_from_slice(&idat);
        im.extend_from_slice(b"\nendstream");
        objs.push(im);
    }
    let mut out = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = Vec::new();
    for (k, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", k + 1).as_bytes());
        out.extend_from_slice(o);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    let title: String = title.chars().filter(|c| c.is_alphanumeric() || *c == ' ').collect();
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R /Info << /Title ({title}) /Producer (Rookery) >> >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
    out
}

/// Rows y0..y1 as PNG, and its compressed data: PDF reads PNG's own
/// compression directly, so no other compressor is needed.
fn png_idat(img: &ColorImage, y0: usize, y1: usize) -> Vec<u8> {
    let w = img.size[0];
    let mut rgb = Vec::with_capacity(w * (y1 - y0) * 3);
    for p in &img.pixels[y0 * w..y1 * w] {
        rgb.extend_from_slice(&[p.r(), p.g(), p.b()]);
    }
    let mut png = Vec::new();
    {
        use image::ImageEncoder;
        let enc = image::codecs::png::PngEncoder::new_with_quality(&mut png, image::codecs::png::CompressionType::Best, image::codecs::png::FilterType::Adaptive);
        enc.write_image(&rgb, w as u32, (y1 - y0) as u32, image::ExtendedColorType::Rgb8).expect("a picture in memory");
    }
    let mut idat = Vec::new();
    let mut i = 8;
    while i + 8 <= png.len() {
        let len = u32::from_be_bytes([png[i], png[i + 1], png[i + 2], png[i + 3]]) as usize;
        if &png[i + 4..i + 8] == b"IDAT" {
            idat.extend_from_slice(&png[i + 8..i + 8 + len]);
        }
        i += 12 + len;
    }
    idat
}

/// Save the page into Downloads, as a picture or a PDF.
pub fn save(app: &mut App, page: u64, as_pdf: bool) -> String {
    let Some(title) = app.pages.iter().find(|p| p.id == page).map(|p| p.title.clone()) else { return "That page was deleted.".into() };
    let Some(img) = render(app, page) else { return "That page was deleted.".into() };
    let path = match crate::pages::downloads(&title) {
        Ok(p) => p.with_extension(if as_pdf { "pdf" } else { "png" }),
        Err(e) => return e,
    };
    let r = if as_pdf { std::fs::write(&path, pdf(&title, &img, Color32::WHITE)).map_err(|e| e.to_string()) } else { crate::save_png(&img, &path) };
    match r {
        Ok(()) => format!("The whole page is in Downloads as a {}", if as_pdf { "PDF" } else { "picture" }),
        Err(e) => format!("Couldn't save it: {e}"),
    }
}
