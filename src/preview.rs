use crate::{config::*, motion::*, renderer::Gpu};
use std::{fs::File, path::Path};
pub const SHAPES: [Shape; 11] = [
    Shape::Arrow,
    Shape::Hand,
    Shape::IBeam,
    Shape::ResizeH,
    Shape::ResizeV,
    Shape::ResizeNwse,
    Shape::ResizeNesw,
    Shape::Cross,
    Shape::MoveAll,
    Shape::AppStarting,
    Shape::Wait,
];
const COLORS: [[u8; 3]; 5] = [
    [17, 18, 21],
    [16, 20, 28],
    [18, 15, 26],
    [246, 248, 251],
    [14, 15, 24],
];
pub fn sample(cfg: &Config, head: Point, bounds: Bounds, dpi: f32, col: usize) -> Frame {
    let m = [0.0, 0.35, 0.72, 1.0][col];
    let t = ((m - 0.14f32) / 0.42).clamp(0.0, 1.0);
    let mut f = Frame {
        dpi,
        time: 1.85,
        speed: m * (2.0 * cfg.motion.morph_full_speed - cfg.motion.morph_start_speed),
        head,
        morph: m,
        scale: 1.0,
        opacity: 1.0,
        blend: 1.0,
        angle: REST + (-0.35 - REST) * (t * t * (3.0 - 2.0 * t)),
        slash: [0.0, 0.0, 0.42, 1.0][col],
        bounds,
        trail_bounds: bounds,
        corners: bounds.corners(),
        ..Frame::default()
    };
    if col > 0 {
        let len = [0.0, 75.0, 150.0, 210.0][col] * (dpi / 1.5);
        let n = 64;
        for i in 0..n {
            let frac = i as f32 / (n - 1) as f32;
            let u = 1.0 - frac;
            let d = frac * len;
            let angle = -0.35 + std::f32::consts::PI - frac * 0.42;
            f.trail.push(Node {
                p: head
                    + Point(
                        angle.cos() * d,
                        angle.sin() * d * 0.92 + frac * frac * 22.0 * (dpi / 1.5),
                    ),
                radius: cfg.trail.width * 0.5 * dpi * u.powf(1.18),
                alpha: (m * 1.4).min(1.0) * u.powf(1.25),
            });
        }
        if col == 3 && cfg.effects.spark_particles {
            let mut motion = Motion::new(f.trail[n - 1].p, 0.0, Shape::Arrow);
            let mut t = 0.0;
            for node in f.trail.iter().rev().skip(1) {
                t += 0.090 / (n - 1) as f64;
                motion.sample(node.p, t);
                f.sparks = motion.step(t, dpi, cfg, true, Shape::Arrow).sparks;
            }
        }
    }
    f
}
pub fn render(
    gpu: &Gpu,
    cfg: &Config,
    shapes: bool,
    path: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let (cw, cols, rows) = if shapes { (240, 6, 4) } else { (320, 4, 5) };
    let (w, h) = (cw * cols, 220 * rows);
    let mut cells = Vec::new();
    for r in 0..rows {
        for col in 0..cols {
            let x = (col * cw) as f32;
            let y = (r * 220) as f32;
            let bounds = Bounds(x + 4.0, y + 4.0, x + cw as f32 - 4.0, y + 216.0);
            let mut c = cfg.clone();
            let f = if shapes {
                c.cursor.size = 26.0;
                let i = r * 6 + col;
                let (from, shape, blend, morph) = match i {
                    0..=10 => (SHAPES[i], SHAPES[i], 1.0, 0.0),
                    11 => (Shape::Arrow, Shape::Hand, 0.5, 0.0),
                    12 => (Shape::Grab, Shape::Grab, 1.0, 0.0),
                    13 => (Shape::Grabbing, Shape::Grabbing, 1.0, 0.0),
                    14 => (Shape::Grab, Shape::Grabbing, 0.5, 0.0),
                    15..=17 => (Shape::IBeam, Shape::IBeam, 1.0, (col - 2) as f32 / 4.0),
                    _ => (Shape::Wait, Shape::Wait, 1.0, 0.0),
                };
                Frame {
                    dpi: 2.6,
                    time: if r == 3 { col as f32 * 0.24 } else { 0.62 },
                    head: Point(x + 120.0, y + 110.0),
                    angle: REST,
                    scale: 1.0,
                    opacity: 1.0,
                    from,
                    shape,
                    blend,
                    morph,
                    bounds,
                    corners: bounds.corners(),
                    ..Frame::default()
                }
            } else {
                let mut f = sample(&c, Point(x + 215.0, y + 88.0), bounds, 1.5, col);
                if col == 1 {
                    f.spin = [0.85, -0.85, 0.0, 0.0, 0.0][r];
                }
                f
            };
            cells.push((f, c));
        }
    }
    let mut bytes = gpu.offscreen(w as _, h as _, &cells)?;
    for (i, px) in bytes.chunks_exact_mut(4).enumerate() {
        let y = i / w;
        let border = (i % w) % cw == 0 || y % 220 == 0;
        let bg = match (shapes, border) {
            (true, true) => [40, 45, 55],
            (true, false) => [14, 18, 22],
            (false, true) => [90, 80, 75],
            _ => COLORS[y / 220],
        };
        px.swap(0, 2);
        for k in 0..3 {
            px[k] = (px[k] as f32 + bg[k] as f32 * (1.0 - px[3] as f32 / 255.0)) as u8;
        }
        px[3] = 255;
    }
    let mut encoder = png::Encoder::new(File::create(path)?, w as _, h as _);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&bytes)?;
    writer.finish()?;
    Ok(())
}
