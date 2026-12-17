#![allow(dead_code)]

use egui::{
    epaint::PathShape, Color32, ColorImage, CornerRadius, Painter, Pos2, Rect, Shape, Stroke,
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
                let [cr, cg, cb, ca] = color.to_srgba_unmultiplied();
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

fn fill_subpaths_rgba(buf: &mut [u8], w: usize, h: usize, scale: f32, d: &str, color: Color32) {
    fill_subpaths_rgba_box(buf, w, h, 0.0, 0.0, scale, d, color);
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
    wordmark_dark: Option<TextureHandle>,
    wordmark_light: Option<TextureHandle>,
}

const MASCOT_LEGS_PATH: &str = "M10 47.0801V52.1754C10 52.3904 10.0324 52.6046 10.1106 52.8049C10.7219 54.3713 12.379 57 15 57H18.8151C20.7863 57 21.5686 54.4497 19.9366 53.3442L15 50M10 47.0801V42.1257C10 41.8195 10.0703 41.5174 10.2055 41.2426L11.2055 39.2106C12.1404 37.3108 15 37.9763 15 40.0937V50M10 47.0801L15 50M9 13.282V30.088C9 32.0924 11.6206 32.8507 12.691 31.156L14.691 27.9893C14.8929 27.6697 15 27.2993 15 26.9213V11.1153C15 9.29468 12.7653 8.42094 11.5304 9.75874L9.53039 11.9254C9.18937 12.2949 9 12.7792 9 13.282ZM27.8952 50H46.3321C47.5001 50 48.7173 50.9966 49.4776 51.8832C51.1857 53.8748 54.4185 56.2431 53.2484 56.9031C53.0961 56.9889 52.912 57.0001 52.7372 56.9996C49.8505 56.9919 37.6372 56.8758 30.814 56.8666C30.2903 56.8659 29.7905 56.6606 29.4166 56.2938L26.4947 53.4278C25.216 52.1736 26.104 50 27.8952 50Z";
const MASCOT_BODY_PATH: &str = "M19.5746 18.3051C15.4011 26.3915 9.46536 37.8805 6.63396 43.3232C5.92403 44.6879 6.94695 46.3846 8.48525 46.3846H54.9853C56.4163 46.3846 57.3843 44.9255 56.8279 43.6071L46.1378 18.2729C45.5317 16.8367 43.5883 16.6152 42.6746 17.8783L33.3505 30.7682C32.4938 31.9525 30.6974 31.8477 29.9842 30.5718L23.0965 18.2496C22.3185 16.8577 20.3059 16.8881 19.5746 18.3051Z";
const MASCOT_LEFT_EYE_OUTER: &str = "M19.4399 36.1315C19.8239 35.4605 20.7915 35.4605 21.1756 36.1315L25.6265 43.907C26.0082 44.5737 25.5268 45.4038 24.7587 45.4038H15.8568C15.0886 45.4038 14.6073 44.5737 14.9889 43.907L19.4399 36.1315Z";
const MASCOT_LEFT_EYE_INNER: &str = "M19.3515 40.9084C19.7223 40.18 20.763 40.18 21.1338 40.9084L22.9189 44.4147C23.2576 45.08 22.7743 45.8684 22.0277 45.8684H18.4576C17.711 45.8684 17.2277 45.08 17.5664 44.4147L19.3515 40.9084Z";
const MASCOT_RIGHT_EYE_OUTER: &str = "M42.8703 36.1315C43.2544 35.4605 44.222 35.4605 44.606 36.1315L49.057 43.907C49.4386 44.5737 48.9572 45.4038 48.1891 45.4038H39.2872C38.5191 45.4038 38.0377 44.5737 38.4194 43.907L42.8703 36.1315Z";
const MASCOT_RIGHT_EYE_INNER: &str = "M43.0202 40.9084C43.391 40.18 44.4317 40.18 44.8025 40.9084L46.5876 44.4147C46.9263 45.08 46.443 45.8684 45.6964 45.8684H42.1263C41.3797 45.8684 40.8964 45.08 41.2351 44.4147L43.0202 40.9084Z";

fn paint_mascot_foreground(buf: &mut [u8], sz: usize, accent: Color32) {
    let scale = sz as f32 / 64.0;
    let white_56 = Color32::from_rgba_unmultiplied(255, 255, 255, 143);
    stroke_polyline_rgba(buf, sz, sz, scale, MASCOT_LEGS_PATH, 2.0, white_56);
    fill_subpaths_rgba(buf, sz, sz, scale, MASCOT_BODY_PATH, Color32::WHITE);
    fill_subpaths_rgba(buf, sz, sz, scale, MASCOT_LEFT_EYE_OUTER, accent);
    fill_subpaths_rgba(buf, sz, sz, scale, MASCOT_LEFT_EYE_INNER, Color32::WHITE);
    fill_subpaths_rgba(buf, sz, sz, scale, MASCOT_RIGHT_EYE_OUTER, accent);
    fill_subpaths_rgba(buf, sz, sz, scale, MASCOT_RIGHT_EYE_INNER, Color32::WHITE);
}

/// Render complete `Frame 17.svg` app icon (`#FF2D55` rounded square + border + mascot) at `sz x sz` RGBA.
pub fn render_brand_icon_rgba(sz: usize) -> Vec<u8> {
    let accent = Color32::from_rgb(0xFF, 0x2D, 0x55);
    let mut buf = vec![0_u8; sz * sz * 4];
    let n = sz as f32;
    let half = n * 0.5;
    let radius = 15.0 * (n / 64.0);
    let stroke_w = (n / 64.0).max(1.0);
    let inner_b = half - radius;

    for py in 0..sz {
        for px in 0..sz {
            let x = (px as f32 + 0.5 - half).abs();
            let y = (py as f32 + 0.5 - half).abs();
            let qx = (x - inner_b).max(0.0);
            let qy = (y - inner_b).max(0.0);
            let dist =
                (qx * qx + qy * qy).sqrt() + (x - inner_b).max(y - inner_b).min(0.0) - radius;
            let cov = (0.65 - dist).clamp(0.0, 1.0);
            if cov > 0.0 {
                let idx = (py * sz + px) * 4;
                // Frame 17.svg subtle white stroke (48% alpha) near outer edge
                let border_alpha = if dist > -stroke_w && dist <= 0.5 {
                    0.48 * cov
                } else {
                    0.0
                };
                let r = (accent.r() as f32 * (1.0 - border_alpha) + 255.0 * border_alpha)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                let g = (accent.g() as f32 * (1.0 - border_alpha) + 255.0 * border_alpha)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                let b = (accent.b() as f32 * (1.0 - border_alpha) + 255.0 * border_alpha)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                buf[idx] = r;
                buf[idx + 1] = g;
                buf[idx + 2] = b;
                buf[idx + 3] = (cov * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    paint_mascot_foreground(&mut buf, sz, accent);
    buf
}

impl IconCache {
    pub fn mascot_texture(&mut self, ctx: &egui::Context, accent: Color32) -> &TextureHandle {
        let key = ((accent.r() as u32) << 16) | ((accent.g() as u32) << 8) | (accent.b() as u32);
        self.mascots.entry(key).or_insert_with(|| {
            const SZ: usize = 128;
            let mut buf = vec![0_u8; SZ * SZ * 4];
            paint_mascot_foreground(&mut buf, SZ, accent);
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

    /// Official `llama.cpp` wordmark from `DSH/assets/llama-cpp-logo/llama-cpp-lockup-dark.svg`
    /// (`x: 752..3596, y: 100..582`, rendered at `520 x 88` crisp 2x supersampled RGBA).
    pub fn wordmark_texture(&mut self, ctx: &egui::Context, dark: bool) -> &TextureHandle {
        let slot = if dark {
            &mut self.wordmark_dark
        } else {
            &mut self.wordmark_light
        };
        slot.get_or_insert_with(|| {
            const W: usize = 520;
            const H: usize = 88;
            const OX: f32 = 752.0;
            const OY: f32 = 100.0;
            const SCALE: f32 = 520.0 / (3596.0 - 752.0);
            let mut buf = vec![0_u8; W * H * 4];
            let ink = if dark {
                Color32::from_rgb(0xFA, 0xFA, 0xFA)
            } else {
                Color32::from_rgb(0x1C, 0x1C, 0x1E)
            };
            let orange = Color32::from_rgb(0xEE, 0x6C, 0x1E);

            // "llama" path from llama-cpp-lockup-dark.svg
            fill_subpaths_rgba_box(
                &mut buf, W, H, OX, OY, SCALE,
                "M762.986 488.753V437.178H870.92V196.851Q870.92 181.963 861.35 172.393Q851.779 162.822 836.892 162.822H773.62V111.247H846.462Q890.061 111.247 911.861 133.047Q934.192 155.91 934.192 198.978V437.178H1026.708V488.753ZM1082.004 488.753V437.178H1189.939V196.851Q1189.939 181.963 1180.368 172.393Q1170.798 162.822 1155.91 162.822H1092.638V111.247H1165.481Q1209.08 111.247 1230.879 133.047Q1253.211 155.91 1253.211 198.978V437.178H1345.726V488.753ZM1503.64 495.133Q1477.587 495.133 1455.787 485.562Q1434.519 475.992 1422.025 457.648Q1409.53 439.305 1409.53 415.91Q1409.53 379.755 1431.861 359.55Q1454.192 339.346 1497.26 330.838L1585.521 309.571Q1585.521 294.683 1582.331 284.581Q1579.141 274.479 1573.292 267.035Q1560 251.616 1534.479 251.616Q1510.02 251.616 1496.728 262.781Q1481.84 276.074 1478.119 298.937H1412.188Q1418.037 251.616 1453.129 223.436Q1484.499 198.446 1533.415 198.446Q1591.37 198.446 1620.082 229.284Q1649.325 260.123 1649.325 315.419V462.168Q1649.325 469.611 1651.718 475.46Q1654.11 481.309 1657.832 481.309V488.753H1589.243V446.748Q1587.648 449.407 1586.053 452.065Q1577.014 466.421 1563.722 475.992Q1550.429 485.562 1534.744 490.348Q1519.059 495.133 1503.64 495.133ZM1515.337 445.685Q1538.2 445.685 1553.62 437.71Q1570.634 429.202 1578.078 412.986Q1585.521 396.769 1585.521 378.16V356.36L1515.337 373.906Q1492.474 378.16 1483.436 387.198Q1474.928 396.237 1474.928 412.188Q1474.928 427.607 1485.562 436.646Q1496.196 445.685 1515.337 445.685ZM1709.407 488.753V204.826H1762.577L1764.172 253.211Q1764.703 251.084 1765.767 248.425Q1770.02 235.133 1776.933 223.701Q1783.845 212.27 1794.213 205.358Q1804.581 198.446 1818.937 198.446Q1844.99 198.446 1857.219 216.524Q1866.258 229.284 1871.043 251.616Q1876.892 230.348 1889.121 217.055Q1906.667 198.446 1932.188 198.446Q1964.622 198.446 1979.509 221.309Q1994.397 244.172 1994.397 294.151V488.753H1934.315V306.38Q1934.315 275.542 1928.466 263.845Q1922.618 252.679 1909.857 252.679Q1901.35 252.679 1894.438 257.996Q1888.057 263.845 1885.133 272.352Q1882.209 280.859 1881.411 289.898Q1880.613 298.937 1880.613 306.912V488.753H1823.19V306.38Q1823.19 276.605 1817.873 264.376Q1812.025 252.679 1798.732 252.679Q1790.225 252.679 1783.313 257.996Q1776.933 263.845 1774.008 272.352Q1771.084 280.859 1770.286 289.898Q1769.489 298.937 1769.489 306.912V488.753ZM2141.677 495.133Q2115.624 495.133 2093.824 485.562Q2072.556 475.992 2060.061 457.648Q2047.566 439.305 2047.566 415.91Q2047.566 379.755 2069.898 359.55Q2092.229 339.346 2135.297 330.838L2223.558 309.571Q2223.558 294.683 2220.368 284.581Q2217.178 274.479 2211.329 267.035Q2198.037 251.616 2172.515 251.616Q2148.057 251.616 2134.765 262.781Q2119.877 276.074 2116.155 298.937H2050.225Q2056.074 251.616 2091.166 223.436Q2122.536 198.446 2171.452 198.446Q2229.407 198.446 2258.119 229.284Q2287.362 260.123 2287.362 315.419V462.168Q2287.362 469.611 2289.755 475.46Q2292.147 481.309 2295.869 481.309V488.753H2227.28V446.748Q2225.685 449.407 2224.09 452.065Q2215.051 466.421 2201.759 475.992Q2188.466 485.562 2172.781 490.348Q2157.096 495.133 2141.677 495.133ZM2153.374 445.685Q2176.237 445.685 2191.656 437.71Q2208.671 429.202 2216.115 412.986Q2223.558 396.769 2223.558 378.16V356.36L2153.374 373.906Q2130.511 378.16 2121.472 387.198Q2112.965 396.237 2112.965 412.188Q2112.965 427.607 2123.599 436.646Q2134.233 445.685 2153.374 445.685Z",
                ink,
            );
            // ".cpp" path from llama-cpp-lockup-dark.svg
            fill_subpaths_rgba_box(
                &mut buf, W, H, OX, OY, SCALE,
                "M2450.593 488.753V413.252H2529.284V488.753ZM2814.806 495.133Q2774.397 495.133 2744.09 476.524Q2721.759 462.699 2707.403 441.963Q2693.047 421.227 2686.401 396.769Q2679.755 372.311 2679.755 346.789Q2679.755 302.127 2696.237 269.162Q2707.935 246.83 2726.278 230.879Q2744.622 214.928 2767.219 206.687Q2789.816 198.446 2814.806 198.446Q2847.771 198.446 2873.824 211.207Q2900.409 223.967 2916.892 247.096Q2933.374 270.225 2939.223 298.405L2876.483 307.975Q2871.166 285.112 2855.215 270.225Q2839.264 255.337 2815.337 255.337Q2782.372 255.337 2763.763 279.796Q2745.685 304.254 2745.685 346.789Q2745.685 389.325 2763.763 413.783Q2782.904 438.241 2815.337 438.241Q2838.732 438.241 2855.215 423.885Q2872.229 410.061 2877.546 381.881L2940.286 391.452Q2934.969 421.227 2919.018 443.558Q2900.409 469.08 2873.027 482.106Q2845.644 495.133 2814.806 495.133ZM3002.495 571.166V204.826H3063.108L3064.172 255.337Q3067.894 247.362 3072.147 239.918Q3080.654 225.031 3092.352 215.992Q3115.746 198.446 3149.775 198.446Q3189.121 198.446 3214.642 218.119Q3233.783 233.538 3244.949 254.806Q3256.115 276.074 3260.634 299.734Q3265.153 323.395 3265.153 346.789Q3265.153 387.73 3252.924 421.227Q3240.164 454.724 3214.642 474.928Q3189.121 495.133 3149.775 495.133Q3129.039 495.133 3110.695 486.892Q3092.352 478.65 3079.059 463.231Q3071.084 454.724 3065.767 444.09V571.166ZM3133.292 438.241Q3164.663 438.241 3182.209 415.378Q3199.223 391.984 3199.223 346.789Q3199.223 301.595 3182.209 278.2Q3164.663 255.337 3133.292 255.337Q3113.088 255.337 3098.2 265.44Q3084.908 273.947 3077.73 287.505Q3070.552 301.063 3068.16 316.748Q3065.767 332.434 3065.767 346.789Q3065.767 377.628 3073.742 397.832Q3081.718 416.973 3097.137 427.607Q3112.556 438.241 3133.292 438.241ZM3321.513 571.166V204.826H3382.127L3383.19 255.337Q3386.912 247.362 3391.166 239.918Q3399.673 225.031 3411.37 215.992Q3434.765 198.446 3468.793 198.446Q3508.139 198.446 3533.661 218.119Q3552.802 233.538 3563.967 254.806Q3575.133 276.074 3579.652 299.734Q3584.172 323.395 3584.172 346.789Q3584.172 387.73 3571.943 421.227Q3559.182 454.724 3533.661 474.928Q3508.139 495.133 3468.793 495.133Q3448.057 495.133 3429.714 486.892Q3411.37 478.65 3398.078 463.231Q3390.102 454.724 3384.785 444.09V571.166ZM3452.311 438.241Q3483.681 438.241 3501.227 415.378Q3518.241 391.984 3518.241 346.789Q3518.241 301.595 3501.227 278.2Q3483.681 255.337 3452.311 255.337Q3432.106 255.337 3417.219 265.44Q3403.926 273.947 3396.748 287.505Q3389.571 301.063 3387.178 316.748Q3384.785 332.434 3384.785 346.789Q3384.785 377.628 3392.761 397.832Q3400.736 416.973 3416.155 427.607Q3431.575 438.241 3452.311 438.241Z",
                orange,
            );
            let tex_key = if dark { "wordmark_llama_cpp_dark" } else { "wordmark_llama_cpp_light" };
            ctx.load_texture(tex_key, ColorImage::from_rgba_unmultiplied([W, H], &buf), TextureOptions::LINEAR)
        })
    }
}

/// Official `llama-icon-dark.svg` / `llama-icon-light.svg` (`600x600` viewBox) geometric `L` llama mark
pub fn paint_llama_logo(painter: &Painter, center: Pos2, size: f32, dark: bool) {
    let origin = center - Vec2::splat(size * 0.5);
    let s = size / 600.0;
    let fill = if dark {
        Color32::from_rgb(0xFA, 0xFA, 0xFA)
    } else {
        Color32::from_rgb(0x1C, 0x1C, 0x1E)
    };
    let tx = |pts: &[(f32, f32)]| -> Vec<Pos2> {
        pts.iter()
            .map(|&(x, y)| origin + Vec2::new(x * s, y * s))
            .collect()
    };

    let bottom = tx(&[
        (600.0, 392.0),
        (504.25, 558.0),
        (487.25, 584.07),
        (458.19, 600.0),
        (426.86, 600.0),
        (120.0, 600.0),
        (240.0, 392.0),
    ]);
    painter.add(Shape::convex_polygon(bottom, fill, Stroke::NONE));

    let top = tx(&[
        (240.0, 392.0),
        (0.0, 392.0),
        (199.60, 46.03),
        (216.03, 17.55),
        (246.41, 0.0),
        (279.29, 0.0),
        (466.15, 0.0),
    ]);
    painter.add(Shape::convex_polygon(top, fill, Stroke::NONE));
}

pub fn paint_official_wordmark(
    ctx: &egui::Context,
    cache: &mut IconCache,
    painter: &Painter,
    center: Pos2,
    width: f32,
    dark: bool,
) {
    let tex = cache.wordmark_texture(ctx, dark);
    let h = width * (88.0 / 520.0);
    let rect = Rect::from_center_size(center, Vec2::new(width, h));
    painter.image(
        tex.id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );
}

pub fn paint_mascot_badge(
    ctx: &egui::Context,
    cache: &mut IconCache,
    painter: &Painter,
    rect: Rect,
    accent: Color32,
) {
    let radius = (15.0 * (rect.width() / 64.0)).round() as u8;
    painter.rect_filled(rect, CornerRadius::same(radius), accent);
    painter.rect_stroke(
        rect.shrink(0.5),
        CornerRadius::same(radius.saturating_sub(1)),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 122)),
        egui::StrokeKind::Inside,
    );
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

/// Preset Card Copy icon (`[❏]` overlapping two rounded squares, matching Figma Image 1)
pub fn paint_copy_icon(painter: &Painter, rect: Rect, color: Color32) {
    let st = Stroke::new(1.2, color);
    let back = Rect::from_min_size(rect.min + Vec2::new(4.0, 1.5), Vec2::splat(9.0));
    painter.rect_stroke(back, CornerRadius::same(2), st, egui::StrokeKind::Inside);
    let front = Rect::from_min_size(rect.min + Vec2::new(1.5, 4.0), Vec2::splat(9.0));
    painter.rect_filled(
        front,
        CornerRadius::same(2),
        Color32::from_rgb(0x2C, 0x2C, 0x2E),
    );
    painter.rect_stroke(front, CornerRadius::same(2), st, egui::StrokeKind::Inside);
}

/// Preset Card Paste icon (`(⊕)` circle with centered plus, matching Figma Image 1)
pub fn paint_paste_icon(painter: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let r = (rect.width().min(rect.height()) * 0.43).max(4.5);
    let st = Stroke::new(1.2, color);
    painter.circle_stroke(c, r, st);
    let arm = r * 0.48;
    painter.line_segment([c - Vec2::new(arm, 0.0), c + Vec2::new(arm, 0.0)], st);
    painter.line_segment([c - Vec2::new(0.0, arm), c + Vec2::new(0.0, arm)], st);
}

/// Terminal prompt icon (`>_` in rounded box) for Build Logs (`Image 7`)
pub fn paint_terminal_icon(painter: &Painter, rect: Rect, color: Color32) {
    let r = rect.shrink(1.0);
    let st = Stroke::new(1.5, color);
    painter.rect_stroke(r, CornerRadius::same(3), st, egui::StrokeKind::Inside);
    let c = r.center();
    painter.add(PathShape::line(
        vec![
            c + Vec2::new(-4.5, -2.5),
            c + Vec2::new(-1.5, 0.0),
            c + Vec2::new(-4.5, 2.5),
        ],
        st,
    ));
    painter.line_segment([c + Vec2::new(0.5, 2.5), c + Vec2::new(4.2, 2.5)], st);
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

pub fn paint_pause_bars(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let bw = (size * 0.24).max(2.0);
    let gap = bw * 1.1;
    let hh = size * 0.45;
    painter.rect_filled(
        Rect::from_center_size(center - Vec2::new(gap, 0.0), Vec2::new(bw, hh * 2.0)),
        CornerRadius::same(1),
        color,
    );
    painter.rect_filled(
        Rect::from_center_size(center + Vec2::new(gap, 0.0), Vec2::new(bw, hh * 2.0)),
        CornerRadius::same(1),
        color,
    );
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

pub fn paint_warning_triangle(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let h = size * 0.48;
    let w = size * 0.54;
    painter.add(Shape::convex_polygon(
        vec![
            center + Vec2::new(0.0, -h),
            center + Vec2::new(w, h),
            center + Vec2::new(-w, h),
        ],
        color,
        Stroke::NONE,
    ));
    let bar = Color32::from_rgb(0x1C, 0x1C, 0x1E);
    painter.line_segment(
        [
            center + Vec2::new(0.0, -h * 0.25),
            center + Vec2::new(0.0, h * 0.35),
        ],
        Stroke::new((size * 0.11).max(1.8), bar),
    );
    painter.circle_filled(
        center + Vec2::new(0.0, h * 0.68),
        (size * 0.075).max(1.3),
        bar,
    );
}
