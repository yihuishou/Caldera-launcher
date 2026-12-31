use egui::{
    epaint::PathShape, Color32, ColorImage, Painter, Pos2, Rect, Shape, Stroke,
    TextureHandle, TextureOptions, Vec2,
};
use std::collections::HashMap;

#[derive(Clone, Copy)]
struct SubpathPt {
    x: f32,
    y: f32,
}

fn tokenize_svg_path(d: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let bytes = d.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let ch = bytes[i] as char;
        if ch.is_ascii_whitespace() || ch == ',' {
            i += 1;
            continue;
        }
        if ch.is_ascii_alphabetic() {
            tokens.push(ch.to_string());
            i += 1;
            continue;
        }
        let start = i;
        if ch == '-' || ch == '+' {
            i += 1;
        }
        let mut seen_dot = false;
        while i < bytes.len() {
            let c = bytes[i] as char;
            if c.is_ascii_digit() {
                i += 1;
            } else if c == '.' && !seen_dot {
                seen_dot = true;
                i += 1;
            } else if (c == 'e' || c == 'E') && i > start {
                i += 1;
                if i < bytes.len() && (bytes[i] as char == '-' || bytes[i] as char == '+') {
                    i += 1;
                }
            } else {
                break;
            }
        }
        if i > start {
            tokens.push(d[start..i].to_owned());
        } else {
            i += 1;
        }
    }
    tokens
}

fn flatten_cubic(
    p0: SubpathPt,
    p1: SubpathPt,
    p2: SubpathPt,
    p3: SubpathPt,
    out: &mut Vec<SubpathPt>,
) {
    const STEPS: usize = 12;
    for s in 1..=STEPS {
        let t = s as f32 / STEPS as f32;
        let u = 1.0 - t;
        let x =
            u * u * u * p0.x + 3.0 * u * u * t * p1.x + 3.0 * u * t * t * p2.x + t * t * t * p3.x;
        let y =
            u * u * u * p0.y + 3.0 * u * u * t * p1.y + 3.0 * u * t * t * p2.y + t * t * t * p3.y;
        out.push(SubpathPt { x, y });
    }
}

fn flatten_quad(p0: SubpathPt, p1: SubpathPt, p2: SubpathPt, out: &mut Vec<SubpathPt>) {
    const STEPS: usize = 10;
    for s in 1..=STEPS {
        let t = s as f32 / STEPS as f32;
        let u = 1.0 - t;
        let x = u * u * p0.x + 2.0 * u * t * p1.x + t * t * p2.x;
        let y = u * u * p0.y + 2.0 * u * t * p1.y + t * t * p2.y;
        out.push(SubpathPt { x, y });
    }
}

fn parse_svg_subpaths(d: &str) -> Vec<(Vec<SubpathPt>, bool)> {
    let tokens = tokenize_svg_path(d);
    let mut subpaths: Vec<(Vec<SubpathPt>, bool)> = Vec::new();
    let mut cur_poly: Vec<SubpathPt> = Vec::new();
    let mut cur = SubpathPt { x: 0.0, y: 0.0 };
    let mut start = cur;
    let mut cmd = ' ';
    let mut i = 0;

    let read_f = |toks: &[String], idx: &mut usize| -> f32 {
        let v = toks[*idx].parse::<f32>().unwrap_or(0.0);
        *idx += 1;
        v
    };

    while i < tokens.len() {
        let t = &tokens[i];
        if t.len() == 1 && t.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
            cmd = t.chars().next().unwrap();
            i += 1;
            if cmd == 'Z' || cmd == 'z' {
                if !cur_poly.is_empty() {
                    subpaths.push((std::mem::take(&mut cur_poly), true));
                }
                cur = start;
            }
            continue;
        }
        match cmd {
            'M' | 'm' => {
                if !cur_poly.is_empty() {
                    subpaths.push((std::mem::take(&mut cur_poly), false));
                }
                let x = read_f(&tokens, &mut i);
                let y = read_f(&tokens, &mut i);
                cur = if cmd == 'm' {
                    SubpathPt {
                        x: cur.x + x,
                        y: cur.y + y,
                    }
                } else {
                    SubpathPt { x, y }
                };
                start = cur;
                cur_poly.push(cur);
                cmd = if cmd == 'm' { 'l' } else { 'L' };
            }
            'L' | 'l' => {
                let x = read_f(&tokens, &mut i);
                let y = read_f(&tokens, &mut i);
                cur = if cmd == 'l' {
                    SubpathPt {
                        x: cur.x + x,
                        y: cur.y + y,
                    }
                } else {
                    SubpathPt { x, y }
                };
                cur_poly.push(cur);
            }
            'H' | 'h' => {
                let x = read_f(&tokens, &mut i);
                cur.x = if cmd == 'h' { cur.x + x } else { x };
                cur_poly.push(cur);
            }
            'V' | 'v' => {
                let y = read_f(&tokens, &mut i);
                cur.y = if cmd == 'v' { cur.y + y } else { y };
                cur_poly.push(cur);
            }
            'Q' | 'q' => {
                let x1 = read_f(&tokens, &mut i);
                let y1 = read_f(&tokens, &mut i);
                let x2 = read_f(&tokens, &mut i);
                let y2 = read_f(&tokens, &mut i);
                let (p1, p2) = if cmd == 'q' {
                    (
                        SubpathPt {
                            x: cur.x + x1,
                            y: cur.y + y1,
                        },
                        SubpathPt {
                            x: cur.x + x2,
                            y: cur.y + y2,
                        },
                    )
                } else {
                    (SubpathPt { x: x1, y: y1 }, SubpathPt { x: x2, y: y2 })
                };
                flatten_quad(cur, p1, p2, &mut cur_poly);
                cur = p2;
            }
            'C' | 'c' => {
                let x1 = read_f(&tokens, &mut i);
                let y1 = read_f(&tokens, &mut i);
                let x2 = read_f(&tokens, &mut i);
                let y2 = read_f(&tokens, &mut i);
                let x3 = read_f(&tokens, &mut i);
                let y3 = read_f(&tokens, &mut i);
                let (p1, p2, p3) = if cmd == 'c' {
                    (
                        SubpathPt {
                            x: cur.x + x1,
                            y: cur.y + y1,
                        },
                        SubpathPt {
                            x: cur.x + x2,
                            y: cur.y + y2,
                        },
                        SubpathPt {
                            x: cur.x + x3,
                            y: cur.y + y3,
                        },
                    )
                } else {
                    (
                        SubpathPt { x: x1, y: y1 },
                        SubpathPt { x: x2, y: y2 },
                        SubpathPt { x: x3, y: y3 },
                    )
                };
                flatten_cubic(cur, p1, p2, p3, &mut cur_poly);
                cur = p3;
            }
            _ => {
                i += 1;
            }
        }
    }
    if !cur_poly.is_empty() {
        subpaths.push((cur_poly, false));
    }
    subpaths
}

fn fill_subpaths_shaded_box<F>(
    buf: &mut [u8],
    w: usize,
    h: usize,
    ox: f32,
    oy: f32,
    scale: f32,
    d: &str,
    shade: F,
) where
    F: Fn(f32, f32) -> Color32,
{
    let subpaths = parse_svg_subpaths(d);
    let polys: Vec<Vec<SubpathPt>> = subpaths
        .into_iter()
        .filter(|(pts, _)| pts.len() >= 3)
        .map(|(pts, _)| {
            pts.into_iter()
                .map(|p| SubpathPt {
                    x: (p.x - ox) * scale,
                    y: (p.y - oy) * scale,
                })
                .collect()
        })
        .collect();
    if polys.is_empty() {
        return;
    }

    let mut min_y = f32::MAX;
    let mut max_y = f32::MIN;
    let mut min_x = f32::MAX;
    let mut max_x = f32::MIN;
    for poly in &polys {
        for p in poly {
            min_y = min_y.min(p.y);
            max_y = max_y.max(p.y);
            min_x = min_x.min(p.x);
            max_x = max_x.max(p.x);
        }
    }
    let y0 = (min_y.floor() as isize).max(0) as usize;
    let y1 = (max_y.ceil() as usize + 1).min(h);
    let x0 = (min_x.floor() as isize).max(0) as usize;
    let x1 = (max_x.ceil() as usize + 1).min(w);

    const SUB: usize = 4;
    let offsets = [0.125_f32, 0.375, 0.625, 0.875];
    for py in y0..y1 {
        for px in x0..x1 {
            let mut hits = 0_u32;
            for &oy_s in &offsets {
                let sy = py as f32 + oy_s;
                for &ox_s in &offsets {
                    let sx = px as f32 + ox_s;
                    let mut winding = 0_i32;
                    for poly in &polys {
                        let n = poly.len();
                        for idx in 0..n {
                            let a = poly[idx];
                            let b = poly[(idx + 1) % n];
                            if a.y <= sy {
                                if b.y > sy {
                                    let cross = (b.x - a.x) * (sy - a.y) - (sx - a.x) * (b.y - a.y);
                                    if cross > 0.0 {
                                        winding += 1;
                                    }
                                }
                            } else if b.y <= sy {
                                let cross = (b.x - a.x) * (sy - a.y) - (sx - a.x) * (b.y - a.y);
                                if cross < 0.0 {
                                    winding -= 1;
                                }
                            }
                        }
                    }
                    if winding != 0 {
                        hits += 1;
                    }
                }
            }
            if hits > 0 {
                let ux = (px as f32 + 0.5) / scale + ox;
                let uy = (py as f32 + 0.5) / scale + oy;
                let [cr, cg, cb, ca] = shade(ux, uy).to_srgba_unmultiplied();
                let cov = hits as f32 / (SUB * SUB) as f32;
                let sa = (ca as f32 / 255.0) * cov;
                let idx = (py * w + px) * 4;
                let da = buf[idx + 3] as f32 / 255.0;
                let out_a = sa + da * (1.0 - sa);
                if out_a > 0.0 {
                    let blend = |sc: u8, dc: u8| -> u8 {
                        (((sc as f32 * sa) + (dc as f32 * da * (1.0 - sa))) / out_a)
                            .round()
                            .clamp(0.0, 255.0) as u8
                    };
                    buf[idx] = blend(cr, buf[idx]);
                    buf[idx + 1] = blend(cg, buf[idx + 1]);
                    buf[idx + 2] = blend(cb, buf[idx + 2]);
                    buf[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

fn fill_subpaths_rgba_box(
    buf: &mut [u8],
    w: usize,
    h: usize,
    ox: f32,
    oy: f32,
    scale: f32,
    d: &str,
    color: Color32,
) {
    fill_subpaths_shaded_box(buf, w, h, ox, oy, scale, d, |_, _| color);
}

fn fill_subpaths_rgba(buf: &mut [u8], w: usize, h: usize, scale: f32, d: &str, color: Color32) {
    fill_subpaths_rgba_box(buf, w, h, 0.0, 0.0, scale, d, color);
}

fn fill_subpaths_shaded_rgba<F: Fn(f32, f32) -> Color32>(
    buf: &mut [u8],
    w: usize,
    h: usize,
    scale: f32,
    d: &str,
    shade: F,
) {
    fill_subpaths_shaded_box(buf, w, h, 0.0, 0.0, scale, d, shade);
}

fn stroke_polyline_rgba(
    buf: &mut [u8],
    w: usize,
    h: usize,
    scale: f32,
    d: &str,
    stroke_w: f32,
    color: Color32,
) {
    let subpaths = parse_svg_subpaths(d);
    let r = (stroke_w * scale) * 0.5;
    let mut cov_buf = vec![0.0_f32; w * h];
    for (pts, closed) in subpaths {
        if pts.len() < 2 {
            continue;
        }
        let seg_count = if closed { pts.len() } else { pts.len() - 1 };
        for s in 0..seg_count {
            let a = SubpathPt {
                x: pts[s].x * scale,
                y: pts[s].y * scale,
            };
            let b = SubpathPt {
                x: pts[(s + 1) % pts.len()].x * scale,
                y: pts[(s + 1) % pts.len()].y * scale,
            };
            let min_x = (a.x.min(b.x) - r - 1.5).floor().max(0.0) as usize;
            let max_x = ((a.x.max(b.x) + r + 2.0).ceil() as usize).min(w);
            let min_y = (a.y.min(b.y) - r - 1.5).floor().max(0.0) as usize;
            let max_y = ((a.y.max(b.y) + r + 2.0).ceil() as usize).min(h);
            let abx = b.x - a.x;
            let aby = b.y - a.y;
            let ab2 = abx * abx + aby * aby;
            for py in min_y..max_y {
                for px in min_x..max_x {
                    let fx = px as f32 + 0.5;
                    let fy = py as f32 + 0.5;
                    let t = if ab2 > 1e-6 {
                        (((fx - a.x) * abx + (fy - a.y) * aby) / ab2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let cx = a.x + abx * t;
                    let cy = a.y + aby * t;
                    let dist = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
                    let cov = (r + 0.65 - dist).clamp(0.0, 1.0);
                    if cov > cov_buf[py * w + px] {
                        cov_buf[py * w + px] = cov;
                    }
                }
            }
        }
    }

    let [cr, cg, cb, ca] = color.to_srgba_unmultiplied();
    for (pidx, &cov) in cov_buf.iter().enumerate() {
        if cov > 0.0 {
            let sa = (ca as f32 / 255.0) * cov;
            let idx = pidx * 4;
            let da = buf[idx + 3] as f32 / 255.0;
            let out_a = sa + da * (1.0 - sa);
            if out_a > 0.0 {
                let blend = |sc: u8, dc: u8| -> u8 {
                    (((sc as f32 * sa) + (dc as f32 * da * (1.0 - sa))) / out_a)
                        .round()
                        .clamp(0.0, 255.0) as u8
                };
                buf[idx] = blend(cr, buf[idx]);
                buf[idx + 1] = blend(cg, buf[idx + 1]);
                buf[idx + 2] = blend(cb, buf[idx + 2]);
                buf[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

#[derive(Default)]
pub struct IconCache {
    mascots: HashMap<u32, TextureHandle>,
    wrench: Option<TextureHandle>,
    gear: Option<TextureHandle>,
    cube: Option<TextureHandle>,
}

// Caldera 火山徽标（64x64 viewBox）——轮廓均由 caldera-launcher.png 逐层提取：
// 白色山体 → 5 块山坡灰切面 → 山口径向渐变 → 8 向岩浆光束 → 中心白菱形。
// 背景渐变、山口暗部由主题 accent 派生，换主题色时徽标同步变化。
const BADGE_MIN: f32 = 6.25; // 圆角方块在 64 单位坐标系中的范围
const BADGE_MAX: f32 = 57.75;
const BADGE_RADIUS: f32 = 12.75;
const VOLCANO_BODY_PATH: &str =
    "M28.03 21.69 L30.31 22.84 L33.56 22.84 L35.88 21.66 L40.25 23.28 L45.03 31.88 L47.91 33.50 L53.03 42.75 L10.94 42.78 L16.53 32.62 L19.16 31.44 L23.53 23.38 Z";
const VOLCANO_CRATER_PATH: &str =
    "M28.03 22.88 L30.06 23.91 L33.88 23.91 L35.88 22.84 L39.56 24.22 L40.53 25.94 L37.81 28.41 L34.25 29.47 L31.94 34.09 L29.62 29.41 L26.06 28.41 L23.41 25.94 L24.38 24.22 Z";
const VOLCANO_SPARK_PATH: &str =
    "M31.84 27.00 L34.03 27.88 L31.88 28.78 L29.97 27.88 Z";
const VOLCANO_RIDGE_PATHS: [&str; 5] = [
    // 右坡内切面
    "M36.97 29.75 L40.03 36.06 L42.41 37.94 L43.50 41.72 L37.75 41.72 L36.03 38.06 L36.66 36.44 L36.44 35.66 L35.59 38.06 L37.16 41.69 L35.41 41.56 L32.41 35.56 L34.91 30.44 Z",
    // 右坡外切面
    "M40.97 27.00 L44.28 32.75 L47.09 34.31 L51.12 41.72 L46.88 41.72 L43.72 37.25 L40.72 35.44 L38.59 29.38 L39.56 28.28 L42.41 33.75 L45.16 34.88 L42.66 33.31 L39.91 28.00 Z",
    // 左坡大切面
    "M25.34 29.31 L26.72 29.69 L26.41 30.50 L23.91 35.62 L21.41 37.38 L19.09 42.69 L16.06 42.72 L20.16 36.56 L23.34 34.81 Z",
    // 左坡内侧切面
    "M28.66 33.81 L28.34 38.12 L26.84 39.81 L26.34 42.62 L24.25 42.72 L25.84 38.94 L27.41 37.56 Z",
    // 左坡上方细切面
    "M23.84 27.81 L24.22 28.06 L21.78 32.62 L18.38 34.22 L16.75 36.66 L17.94 33.91 L21.41 32.31 Z",
];
// 山口内 8 向岩浆光束（折线）
const VOLCANO_RAY_PATHS: [&str; 8] = [
    "M31.95 27.85 L31.95 24.30",
    "M31.95 27.85 L31.95 33.85",
    "M31.95 27.85 L29.80 25.85 L28.70 25.85 L28.70 23.60",
    "M31.95 27.85 L34.10 25.85 L35.20 25.85 L35.20 23.60",
    "M31.95 27.85 L29.80 29.65 L29.80 31.10 L28.10 32.30",
    "M31.95 27.85 L34.10 29.65 L34.10 31.10 L35.80 32.30",
    "M31.95 27.85 L29.40 27.85 L28.00 26.80 L25.20 26.80",
    "M31.95 27.85 L34.50 27.85 L35.90 26.80 L38.70 26.80",
];

/// 圆角方块底：accent 对角渐变（左上亮 → 右下暗）。
fn paint_badge_background(buf: &mut [u8], sz: usize, accent: Color32) {
    let scale = sz as f32 / 64.0;
    let lo = BADGE_MIN * scale;
    let hi = BADGE_MAX * scale;
    let rad = BADGE_RADIUS * scale;
    let ar = accent.r() as f32;
    let ag = accent.g() as f32;
    let ab = accent.b() as f32;
    let bright = [
        (ar * 1.04).min(255.0),
        (ag * 1.06).min(255.0),
        (ab * 1.00).min(255.0),
    ];
    let dark = [ar * 0.70, ag * 0.74, ab * 0.72];
    let span = 2.0 * (BADGE_MAX - BADGE_MIN);
    for py in 0..sz {
        for px in 0..sz {
            let x = px as f32 + 0.5;
            let y = py as f32 + 0.5;
            let cx = x.clamp(lo + rad, hi - rad);
            let cy = y.clamp(lo + rad, hi - rad);
            let dist = ((x - cx) * (x - cx) + (y - cy) * (y - cy)).sqrt() - rad;
            let cov = (0.5 - dist).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let t = (((x + y) / scale - 2.0 * BADGE_MIN) / span).clamp(0.0, 1.0);
            let idx = (py * sz + px) * 4;
            buf[idx] = (bright[0] + (dark[0] - bright[0]) * t)
                .round()
                .clamp(0.0, 255.0) as u8;
            buf[idx + 1] = (bright[1] + (dark[1] - bright[1]) * t)
                .round()
                .clamp(0.0, 255.0) as u8;
            buf[idx + 2] = (bright[2] + (dark[2] - bright[2]) * t)
                .round()
                .clamp(0.0, 255.0) as u8;
            buf[idx + 3] = (cov * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// 山口径向渐变：中心白热核 → 橙黄 → 橙红 → accent 暗部，上沿两侧再叠加暗红阴影。
fn crater_gradient(x: f32, y: f32, rim: [f32; 3]) -> Color32 {
    let dx = x - 31.95;
    let dy = y - 27.30;
    let d = ((dx / 1.15) * (dx / 1.15) + (dy * 1.35) * (dy * 1.35)).sqrt();
    const STOPS: [(f32, [f32; 3]); 9] = [
        (0.00, [255.0, 255.0, 255.0]),
        (0.95, [255.0, 248.0, 225.0]),
        (1.45, [255.0, 212.0, 140.0]),
        (2.00, [254.0, 172.0, 100.0]),
        (2.60, [254.0, 140.0, 74.0]),
        (3.25, [253.0, 112.0, 58.0]),
        (4.00, [252.0, 80.0, 46.0]),
        (5.00, [250.0, 56.0, 42.0]),
        (6.70, [230.0, 40.0, 40.0]),
    ];
    let lerp = |a: [f32; 3], b: [f32; 3], t: f32| -> [f32; 3] {
        [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
        ]
    };
    let mut col = if d <= STOPS[0].0 {
        STOPS[0].1
    } else if d >= 8.20 {
        rim
    } else if d >= 6.70 {
        lerp(STOPS[STOPS.len() - 1].1, rim, (d - 6.70) / 1.50)
    } else {
        let mut out = STOPS[0].1;
        for seg in STOPS.windows(2) {
            if d >= seg[0].0 && d <= seg[1].0 {
                let t = (d - seg[0].0) / (seg[1].0 - seg[0].0);
                out = lerp(seg[0].1, seg[1].1, t);
                break;
            }
        }
        out
    };
    // 参考图山口上沿压暗：越靠上、越偏离中心线越接近 rim 色
    let top = ((26.0 - y) / 2.2).clamp(0.0, 1.0)
        * (0.45 + 0.40 * (dx.abs() / 5.0).clamp(0.0, 1.0));
    if top > 0.0 {
        col = lerp(col, rim, top);
    }
    Color32::from_rgb(
        col[0].round().clamp(0.0, 255.0) as u8,
        col[1].round().clamp(0.0, 255.0) as u8,
        col[2].round().clamp(0.0, 255.0) as u8,
    )
}

fn paint_volcano_foreground(buf: &mut [u8], sz: usize, accent: Color32) {
    let scale = sz as f32 / 64.0;
    let ridge = Color32::from_rgb(220, 222, 224);
    let rim = [
        accent.r() as f32 * 0.62,
        accent.g() as f32 * 0.20,
        accent.b() as f32 * 0.34,
    ];
    // 1) 白色山体轮廓
    fill_subpaths_rgba(buf, sz, sz, scale, VOLCANO_BODY_PATH, Color32::WHITE);
    // 2) 山坡灰切面
    for path in VOLCANO_RIDGE_PATHS {
        fill_subpaths_rgba(buf, sz, sz, scale, path, ridge);
    }
    // 3) 山口径向渐变
    fill_subpaths_shaded_rgba(buf, sz, sz, scale, VOLCANO_CRATER_PATH, |x, y| {
        crater_gradient(x, y, rim)
    });
    // 4) 岩浆光束
    let ray = Color32::from_rgba_unmultiplied(255, 205, 130, 215);
    for path in VOLCANO_RAY_PATHS {
        stroke_polyline_rgba(buf, sz, sz, scale, path, 0.55, ray);
    }
    // 5) 中心白菱形
    fill_subpaths_rgba(buf, sz, sz, scale, VOLCANO_SPARK_PATH, Color32::WHITE);
}

fn paint_badge(buf: &mut [u8], sz: usize, accent: Color32) {
    paint_badge_background(buf, sz, accent);
    paint_volcano_foreground(buf, sz, accent);
}

impl IconCache {
    pub fn mascot_texture(&mut self, ctx: &egui::Context, accent: Color32) -> &TextureHandle {
        let key = ((accent.r() as u32) << 16) | ((accent.g() as u32) << 8) | (accent.b() as u32);
        self.mascots.entry(key).or_insert_with(|| {
            const SZ: usize = 128;
            let mut buf = vec![0_u8; SZ * SZ * 4];
            paint_badge(&mut buf, SZ, accent);
            let image = ColorImage::from_rgba_unmultiplied([SZ, SZ], &buf);
            ctx.load_texture(format!("mascot_{key}"), image, TextureOptions::LINEAR)
        })
    }

    pub fn wrench_texture(&mut self, ctx: &egui::Context) -> &TextureHandle {
        self.wrench.get_or_insert_with(|| {
            const SZ: usize = 56;
            const SCALE: f32 = 2.0;
            let mut buf = vec![0_u8; SZ * SZ * 4];
            fill_subpaths_rgba(
                &mut buf, SZ, SZ, SCALE,
                "M16.0129 17.0425C17.6759 17.0425 19.0896 16.4646 20.2537 15.3087C21.4179 14.1529 22 12.7494 22 11.0981C22 10.7565 21.9743 10.4362 21.9229 10.1373C21.8715 9.83838 21.7773 9.52661 21.6403 9.20207C21.5889 9.0654 21.5123 8.96148 21.4105 8.89025C21.3088 8.81917 21.1969 8.76941 21.075 8.74087C20.9593 8.70669 20.8404 8.70746 20.7183 8.74318C20.5963 8.77889 20.484 8.84643 20.3812 8.94585L17.4776 11.8412L15.1136 9.63765L18.1457 6.61421C18.2454 6.51172 18.3131 6.39958 18.3489 6.27779C18.3847 6.15617 18.3855 6.03771 18.3512 5.92241C18.3226 5.80711 18.2727 5.70137 18.2014 5.6052C18.13 5.5092 18.0258 5.43558 17.8887 5.38434C17.5632 5.24768 17.2549 5.14947 16.9637 5.08968C16.6725 5.02989 16.3568 5 16.0168 5C14.317 5 12.8721 5.5929 11.6822 6.77871C10.4923 7.96436 9.89737 9.40413 9.89737 11.0981C9.89737 11.5081 9.94023 11.9095 10.0258 12.3024C10.1115 12.6953 10.2229 13.0881 10.3599 13.481L4.68117 19.1436C4.21865 19.5877 3.9917 20.13 4.00023 20.7706C4.00881 21.4111 4.25292 21.9535 4.73256 22.3976C5.17796 22.8076 5.70472 23.0083 6.31283 22.9997C6.921 22.9912 7.44776 22.7649 7.89311 22.3207L13.6232 16.5813C14.0172 16.718 14.4113 16.829 14.8052 16.9144C15.1992 16.9998 15.6018 17.0425 16.0129 17.0425ZM16.0129 15.5052C15.5847 15.5052 15.1307 15.4369 14.6511 15.3002C14.1714 15.1635 13.7517 14.9586 13.392 14.6853L6.7882 21.2702C6.65119 21.4069 6.47986 21.4752 6.27429 21.4752C6.06873 21.4752 5.89744 21.4069 5.76038 21.2702C5.62337 21.1336 5.55482 20.9628 5.55482 20.7578C5.55482 20.5528 5.62337 20.382 5.76038 20.2453L12.2614 13.7629C11.9873 13.4041 11.7817 12.9814 11.6447 12.4946C11.5077 12.0077 11.4391 11.5423 11.4391 11.0981C11.4391 9.81701 11.9145 8.73231 12.8652 7.84409C13.8159 6.95584 14.8995 6.50318 16.1157 6.4861L13.4948 9.15083C13.3406 9.30456 13.2678 9.48817 13.2763 9.70171C13.2849 9.91525 13.3663 10.0989 13.5204 10.2526L16.938 13.4554C17.0968 13.5921 17.2821 13.6604 17.494 13.6604C17.7057 13.6604 17.8802 13.5921 18.0172 13.4554L20.5354 10.97C20.484 12.2853 20.0157 13.37 19.1306 14.2241C18.2455 15.0782 17.2062 15.5052 16.0129 15.5052Z",
                Color32::WHITE,
            );
            ctx.load_texture("icon_wrench", ColorImage::from_rgba_unmultiplied([SZ, SZ], &buf), TextureOptions::LINEAR)
        })
    }

    /// Exact Figma `41:366` Settings rounded gear SVG (`19x19` viewBox rasterized at 2x)
    pub fn gear_texture(&mut self, ctx: &egui::Context) -> &TextureHandle {
        self.gear.get_or_insert_with(|| {
            const SZ: usize = 38;
            const SCALE: f32 = 2.0;
            let mut buf = vec![0_u8; SZ * SZ * 4];
            stroke_polyline_rgba(
                &mut buf, SZ, SZ, SCALE,
                "M8.42085 2.4032C8.55704 2.55439 8.72348 2.67526 8.90939 2.75801C9.09529 2.84075 9.2965 2.8835 9.49999 2.8835C9.70347 2.8835 9.90468 2.84075 10.0906 2.75801C10.2765 2.67526 10.4429 2.55439 10.5791 2.4032L11.2812 1.63281C11.4825 1.41011 11.7477 1.25514 12.0405 1.18918C12.3333 1.12321 12.6393 1.14948 12.9166 1.26438C13.1939 1.37927 13.4288 1.57717 13.5892 1.8309C13.7495 2.08463 13.8274 2.38177 13.8121 2.68152L13.7594 3.72059C13.7492 3.92328 13.7816 4.12587 13.8544 4.31529C13.9273 4.50471 14.039 4.67677 14.1824 4.82038C14.3259 4.964 14.4977 5.07598 14.6871 5.14912C14.8764 5.22226 15.0789 5.25493 15.2816 5.24504L16.3207 5.19234C16.6203 5.17757 16.9171 5.25581 17.1704 5.41633C17.4238 5.57684 17.6213 5.81179 17.7359 6.08895C17.8505 6.36612 17.8766 6.67195 17.8106 6.96452C17.7446 7.2571 17.5897 7.5221 17.3672 7.7232L16.5938 8.42086C16.4428 8.55725 16.3221 8.72379 16.2395 8.90974C16.1569 9.09569 16.1142 9.2969 16.1142 9.50037C16.1142 9.70384 16.1569 9.90505 16.2395 10.091C16.3221 10.2769 16.4428 10.4435 16.5938 10.5799L17.3672 11.2775C17.5899 11.4788 17.7448 11.744 17.8108 12.0368C17.8768 12.3296 17.8505 12.6356 17.7356 12.9129C17.6207 13.1902 17.4228 13.4251 17.1691 13.5855C16.9154 13.7458 16.6182 13.8237 16.3185 13.8084L15.2794 13.7557C15.0763 13.7453 14.8732 13.7776 14.6833 13.8506C14.4934 13.9235 14.321 14.0356 14.1772 14.1794C14.0333 14.3233 13.9213 14.4957 13.8483 14.6855C13.7753 14.8754 13.743 15.0785 13.7535 15.2816L13.8062 16.3207C13.8194 16.619 13.7406 16.9141 13.5803 17.1659C13.4201 17.4178 13.1861 17.6143 12.9103 17.7286C12.6345 17.8429 12.3302 17.8695 12.0388 17.8049C11.7473 17.7402 11.4828 17.5874 11.2812 17.3672L10.5828 16.5946C10.4465 16.4436 10.28 16.3229 10.0941 16.2403C9.90826 16.1577 9.70711 16.115 9.5037 16.115C9.30028 16.115 9.09913 16.1577 8.91325 16.2403C8.72736 16.3229 8.56088 16.4436 8.42456 16.5946L7.72319 17.3672C7.52192 17.5884 7.25731 17.7422 6.96545 17.8076C6.67359 17.8729 6.36867 17.8467 6.09226 17.7324C5.81586 17.6182 5.58142 17.4214 5.4209 17.1691C5.26038 16.9167 5.1816 16.621 5.1953 16.3222L5.24874 15.2831C5.25919 15.08 5.22687 14.8769 5.15388 14.687C5.08089 14.4972 4.96886 14.3247 4.82502 14.1809C4.68119 14.0371 4.50876 13.925 4.31889 13.852C4.12902 13.7791 3.92594 13.7467 3.7228 13.7572L2.68374 13.8099C2.3841 13.8255 2.08697 13.748 1.83314 13.588C1.57931 13.4281 1.38122 13.1934 1.26607 12.9164C1.15092 12.6393 1.12435 12.3334 1.19001 12.0406C1.25567 11.7479 1.41035 11.4826 1.6328 11.2812L2.40542 10.5836C2.55641 10.4472 2.67711 10.2807 2.75973 10.0947C2.84234 9.90876 2.88503 9.70755 2.88503 9.50408C2.88503 9.30061 2.84234 9.0994 2.75973 8.91345C2.67711 8.7275 2.55641 8.56096 2.40542 8.42457L1.6328 7.7232C1.41107 7.52207 1.25687 7.25737 1.19127 6.96528C1.12568 6.6732 1.15189 6.36798 1.26632 6.09135C1.38076 5.81472 1.57783 5.58019 1.83061 5.41981C2.08338 5.25942 2.37952 5.18102 2.67854 5.19531L3.7176 5.24801C3.92113 5.25871 4.12464 5.22648 4.3149 5.15341C4.50516 5.08034 4.67792 4.96806 4.82197 4.82388C4.96601 4.67969 5.07812 4.50682 5.15101 4.31649C5.22389 4.12616 5.25592 3.92262 5.24502 3.7191L5.1953 2.6793C5.18127 2.38039 5.25982 2.08444 5.42021 1.83182C5.58061 1.57921 5.81504 1.38223 6.09152 1.26778C6.368 1.15332 6.67306 1.12696 6.96507 1.19229C7.25709 1.25762 7.52184 1.41146 7.72319 1.63281L8.42085 2.4032Z",
                1.8, Color32::WHITE,
            );
            stroke_polyline_rgba(
                &mut buf, SZ, SZ, SCALE,
                "M6.16016 9.50073C6.16016 10.3865 6.51203 11.236 7.13837 11.8624C7.76472 12.4887 8.61422 12.8406 9.5 12.8406C10.3858 12.8406 11.2353 12.4887 11.8616 11.8624C12.488 11.236 12.8398 10.3865 12.8398 9.50073C12.8398 8.61495 12.488 7.76545 11.8616 7.13911C11.2353 6.51276 10.3858 6.16089 9.5 6.16089C8.61422 6.16089 7.76472 6.51276 7.13837 7.13911C6.51203 7.76545 6.16016 8.61495 6.16016 9.50073Z",
                1.8, Color32::WHITE,
            );
            ctx.load_texture("icon_gear_41_366", ColorImage::from_rgba_unmultiplied([SZ, SZ], &buf), TextureOptions::LINEAR)
        })
    }

    /// Exact Figma `41:363` Model isometric rounded cube SVG (`19x20` viewBox rasterized at 2x)
    pub fn cube_texture(&mut self, ctx: &egui::Context) -> &TextureHandle {
        self.cube.get_or_insert_with(|| {
            const W: usize = 38;
            const H: usize = 40;
            const SCALE: f32 = 2.0;
            let mut buf = vec![0_u8; W * H * 4];
            stroke_polyline_rgba(
                &mut buf, W, H, SCALE,
                "M10.3516 18.3641L16.8516 15.3053C17.5526 14.9754 18 14.2704 18 13.4956V6.03407C18 5.25935 17.5526 4.55431 16.8516 4.22443L10.4042 1.19036C9.83495 0.922483 9.17284 0.938064 8.61682 1.23242L2.06422 4.70145C1.4095 5.04807 1 5.7282 1 6.46902V13.4956C1 14.2704 1.44742 14.9754 2.14841 15.3053L8.64841 18.3641C9.18777 18.6179 9.81223 18.6179 10.3516 18.3641Z",
                1.9, Color32::WHITE,
            );
            stroke_polyline_rgba(
                &mut buf, W, H, SCALE,
                "M4 6.76486L9.73913 9.50399M9.73913 9.50399L15 6.76486M9.73913 9.50399V15.7649",
                1.8, Color32::WHITE,
            );
            ctx.load_texture("icon_cube_41_363", ColorImage::from_rgba_unmultiplied([W, H], &buf), TextureOptions::LINEAR)
        })
    }

}

pub fn paint_mascot_badge(
    ctx: &egui::Context,
    cache: &mut IconCache,
    painter: &Painter,
    rect: Rect,
    accent: Color32,
) {
    let tex = cache.mascot_texture(ctx, accent);
    painter.image(
        tex.id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );
}

/// Exact Figma `41:376` Wrench icon (`28x28` rasterized SVG)
pub fn paint_wrench_icon(
    ctx: &egui::Context,
    cache: &mut IconCache,
    painter: &Painter,
    rect: Rect,
    tint: Color32,
) {
    let tex = cache.wrench_texture(ctx);
    painter.image(
        tex.id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        tint,
    );
}

pub fn paint_model_icon_tex(
    ctx: &egui::Context,
    cache: &mut IconCache,
    painter: &Painter,
    rect: Rect,
    tint: Color32,
) {
    let tex = cache.cube_texture(ctx);
    painter.image(
        tex.id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        tint,
    );
}

pub fn paint_settings_icon_tex(
    ctx: &egui::Context,
    cache: &mut IconCache,
    painter: &Painter,
    rect: Rect,
    tint: Color32,
) {
    let tex = cache.gear_texture(ctx);
    painter.image(
        tex.id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        tint,
    );
}

/// Crisp magnifying glass icon with full diagonal handle (matches Figma header Search icon)
pub fn paint_search_icon(painter: &Painter, rect: Rect, color: Color32) {
    let s = rect.width().min(rect.height()) / 18.0;
    let c = rect.min + Vec2::new(7.4 * s, 7.4 * s);
    let r = 5.8 * s;
    painter.circle_stroke(c, r, Stroke::new(1.9 * s, color));
    let dir = Vec2::splat(std::f32::consts::FRAC_1_SQRT_2);
    painter.line_segment(
        [
            c + dir * (r + 0.3 * s),
            rect.min + Vec2::new(17.2 * s, 17.2 * s),
        ],
        Stroke::new(2.1 * s, color),
    );
}

/// Figma `41:357` Service routing icon (`25x16` space)
pub fn paint_service_icon(painter: &Painter, rect: Rect, color: Color32) {
    let sx = rect.width() / 25.0;
    let sy = rect.height() / 16.0;
    let p = |x: f32, y: f32| rect.min + Vec2::new(x * sx, y * sy);
    let st = Stroke::new(1.8 * sy.min(sx), color);
    painter.add(PathShape::line(
        vec![p(7.0, 6.0), p(7.0, 11.0), p(12.0, 11.0)],
        st,
    ));
    painter.add(PathShape::line(
        vec![p(1.0, 6.0), p(6.92, 6.0), p(6.92, 1.0), p(12.0, 1.0)],
        st,
    ));
    painter.add(PathShape::line(
        vec![p(18.0, 10.0), p(18.0, 5.0), p(13.0, 5.0)],
        st,
    ));
    painter.add(PathShape::line(
        vec![p(24.0, 10.0), p(18.08, 10.0), p(18.08, 15.0), p(13.0, 15.0)],
        st,
    ));
}

/// Figma `41:362` Logs triple bars (`17x16` space)
pub fn paint_logs_icon(painter: &Painter, rect: Rect, color: Color32) {
    let sx = rect.width() / 17.0;
    let sy = rect.height() / 16.0;
    let p = |x: f32, y: f32| rect.min + Vec2::new(x * sx, y * sy);
    let st = Stroke::new(2.0 * sx.min(sy), color);
    painter.line_segment([p(1.0, 1.5), p(12.5, 1.5)], st);
    painter.line_segment([p(1.0, 7.8), p(16.0, 7.8)], st);
    painter.line_segment([p(1.0, 14.2), p(12.5, 14.2)], st);
}

pub fn paint_play_triangle(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let hw = size * 0.42;
    let hh = size * 0.50;
    painter.add(Shape::convex_polygon(
        vec![
            center + Vec2::new(-hw * 0.75, -hh),
            center + Vec2::new(hw * 1.1, 0.0),
            center + Vec2::new(-hw * 0.75, hh),
        ],
        color,
        Stroke::NONE,
    ));
}

#[derive(Clone, Copy)]
pub enum ChevronDir {
    Up,
    Down,
    Left,
    Right,
}

pub fn paint_chevron(painter: &Painter, center: Pos2, size: f32, dir: ChevronDir, stroke: Stroke) {
    let h = size * 0.5;
    let d = size * 0.28;
    let pts = match dir {
        ChevronDir::Up => vec![
            center + Vec2::new(-h, d),
            center + Vec2::new(0.0, -d),
            center + Vec2::new(h, d),
        ],
        ChevronDir::Down => vec![
            center + Vec2::new(-h, -d),
            center + Vec2::new(0.0, d),
            center + Vec2::new(h, -d),
        ],
        ChevronDir::Left => vec![
            center + Vec2::new(d, -h),
            center + Vec2::new(-d, 0.0),
            center + Vec2::new(d, h),
        ],
        ChevronDir::Right => vec![
            center + Vec2::new(-d, -h),
            center + Vec2::new(d, 0.0),
            center + Vec2::new(-d, h),
        ],
    };
    painter.add(PathShape::line(pts, stroke));
}

