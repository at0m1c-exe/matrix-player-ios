//! 3D-обложка (пластина или символы) и распад на осколки.

pub const COVER: usize = 480;
/// Сколько осколков по стороне обложки.
pub const GRID: usize = 32;
/// Пиксель с этим значением прозрачен: сквозь него виден фон.
pub const CLEAR: u32 = 0x0100_0000;

/// Половина толщины пластины при ширине 2.
const THICK: f32 = 0.035;
const DIST: f32 = 5.0;
const HALF: f32 = 1.44;
const PITCH: f32 = -0.22;

pub fn hash(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e3779b97f4a7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}

pub fn unit(x: u64) -> f32 {
    (hash(x) % 10_000) as f32 / 10_000.0
}

pub fn glyph(x: u64) -> char {
    const EXTRA: &[u8] = b"0123456789+-*=<>:|";
    let h = hash(x) % (56 + EXTRA.len() as u64);
    if h < 56 {
        char::from_u32(0xff66 + h as u32).unwrap_or('0')
    } else {
        EXTRA[(h - 56) as usize] as char
    }
}

pub fn luma(p: u32) -> u8 {
    (((p >> 16 & 255) * 30 + (p >> 8 & 255) * 59 + (p & 255) * 11) / 100) as u8
}

#[derive(Clone, Copy)]
struct Rot { s: f32, c: f32, ps: f32, pc: f32 }

impl Rot {
    fn new(yaw: f32) -> Self {
        let (s, c) = yaw.sin_cos();
        let (ps, pc) = PITCH.sin_cos();
        Rot { s, c, ps, pc }
    }
    /// Из координат модели в мировые.
    fn apply(&self, [x, y, z]: [f32; 3]) -> [f32; 3] {
        let (x, z) = (x * self.c + z * self.s, -x * self.s + z * self.c);
        [x, y * self.pc - z * self.ps, y * self.ps + z * self.pc]
    }
    fn invert(&self, [x, y, z]: [f32; 3]) -> [f32; 3] {
        let (y, z) = (y * self.pc + z * self.ps, -y * self.ps + z * self.pc);
        [x * self.c - z * self.s, y, x * self.s + z * self.c]
    }
}

fn sample(tex: &[u32], u: f32, v: f32) -> [f32; 3] {
    let max = (COVER - 1) as f32;
    let (x, y) = ((u * max).clamp(0.0, max), (v * max).clamp(0.0, max));
    let (x0, y0) = (x as usize, y as usize);
    let (x1, y1) = ((x0 + 1).min(COVER - 1), (y0 + 1).min(COVER - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let p = [tex[y0 * COVER + x0], tex[y0 * COVER + x1], tex[y1 * COVER + x0], tex[y1 * COVER + x1]];
    let mix = |s: u32| {
        let c = |i: usize| (p[i] >> s & 255) as f32;
        (c(0) * (1.0 - fx) + c(1) * fx) * (1.0 - fy) + (c(2) * (1.0 - fx) + c(3) * fx) * fy
    };
    [mix(16), mix(8), mix(0)]
}

fn flat(g: f32) -> [f32; 3] {
    [g; 3]
}

/// Узор вместо отсутствующей обложки, свой для каждого трека.
pub fn procedural(seed: u64) -> Vec<u32> {
    let f1 = 3.0 + unit(seed) * 9.0;
    let f2 = 2.0 + (hash(seed ^ 7) % 7) as f32;
    (0..COVER * COVER)
        .map(|i| {
            let dx = (i % COVER) as f32 / COVER as f32 - 0.5;
            let dy = (i / COVER) as f32 / COVER as f32 - 0.5;
            let s = ((dx * dx + dy * dy).sqrt() * f1 * 6.283 + (dy.atan2(dx) * f2).sin() * 2.0).sin();
            (128.0 + s * 110.0) as u32 * 0x010101
        })
        .collect()
}

fn pack(c: [f32; 3], light: f32, color: bool) -> u32 {
    let [r, g, b] = c.map(|v| (v * light).clamp(0.0, 255.0) as u32);
    let p = r << 16 | g << 8 | b;
    if color { p } else { luma(p) as u32 * 0x010101 }
}

/// Когда (0..1) отрывается осколок с этим номером.
pub fn threshold(cell: usize) -> f32 {
    unit(cell as u64 + 77) * 0.55
}

pub struct Look {
    pub yaw: f32,
    pub broken: f32,
    pub dim: f32,
    pub color: bool,
}

impl Look {
    /// Половины ширины, высоты и толщины.
    fn ext(&self) -> [f32; 3] {
        [1.0, 1.0, THICK]
    }
}

/// Рисует модель в квадрат size x size.
pub fn model(tex: &[u32], size: usize, l: &Look) -> Vec<u32> {
    let mut out = vec![CLEAR; size * size];
    let rot = Rot::new(l.yaw);
    let origin = rot.invert([0.0, 0.0, -DIST]);
    let ext = l.ext();
    let half = size as f32 / 2.0;
    for py in 0..size {
        let ny = (py as f32 + 0.5 - half) / half * HALF;
        for px in 0..size {
            let nx = (px as f32 + 0.5 - half) / half * HALF;
            let dir = rot.invert([nx, ny, DIST]);
            // пересечение луча с параллелепипедом
            let (mut near, mut far, mut axis) = (f32::MIN, f32::MAX, 0);
            for i in 0..3 {
                let inv = 1.0 / dir[i];
                let (a, b) = ((-ext[i] - origin[i]) * inv, (ext[i] - origin[i]) * inv);
                if a.min(b) > near {
                    near = a.min(b);
                    axis = i;
                }
                far = far.min(a.max(b));
            }
            if near > far {
                continue;
            }
            let p = [origin[0] + dir[0] * near, origin[1] + dir[1] * near, origin[2] + dir[2] * near];
            let mut n = [0.0; 3];
            n[axis] = -dir[axis].signum();
            let wn = rot.apply(n);
            let light = (0.42 - wn[2] * 0.58 - wn[1] * 0.12 - wn[0] * 0.08).clamp(0.25, 1.08);
            let back = axis == 2 && p[2] > 0.0;
            // на обратной стороне x зеркалится, чтобы картинка читалась правильно
            let x = if back { -p[0] } else { p[0] } / ext[0];
            let y = p[1] / ext[1];
            let (u, v) = ((x + 1.0) / 2.0, (y + 1.0) / 2.0);
            if l.broken > 0.0 {
                let cell = |t: f32| ((t * GRID as f32) as usize).min(GRID - 1);
                let (cu, cv) = if axis == 0 { (cell((p[2] / THICK + 1.0) / 2.0), cell(v)) } else { (cell(u), cell(v)) };
                if l.broken > threshold(cv * GRID + cu) {
                    continue;
                }
            }
            let rim = (0..3).filter(|&i| i != axis).any(|i| ext[i] - p[i].abs() < 0.008);
            let (surface, shine) = if rim {
                (flat(225.0), light)
            } else if axis == 2 {
                (sample(tex, u, v), light)
            } else {
                // торец: растянутый край картинки
                let t = if axis == 0 { sample(tex, if p[0] > 0.0 { 0.99 } else { 0.01 }, v) } else { sample(tex, (p[0] + 1.0) / 2.0, if p[1] > 0.0 { 0.99 } else { 0.01 }) };
                (t.map(|c| c * 0.5 + 40.0), light + 0.25)
            };
            out[py * size + px] = pack(surface, shine * l.dim, l.color);
        }
    }
    out
}

fn screen(w: [f32; 3], half: f32) -> (i32, i32) {
    let f = DIST / (DIST + w[2]).max(1.5);
    ((half + w[0] * f / HALF * half) as i32, (half + w[1] * f / HALF * half) as i32)
}

/// Точка (x, y в -1..1) на той стороне, что смотрит на зрителя.
pub fn face_point(l: &Look, size: usize, x: f32, y: f32) -> (i32, i32) {
    let rot = Rot::new(l.yaw);
    let back = rot.apply([0.0, 0.0, -1.0])[2] > 0.0;
    let e = l.ext();
    let p = [if back { -x } else { x } * e[0], y * e[1], if back { e[2] } else { -e[2] }];
    screen(rot.apply(p), size as f32 / 2.0)
}

/// Символы на поверхности: (x, y в квадрате, цвет, номер).
/// `all` — вся модель из символов (обе стороны и торцы); иначе только оторвавшиеся осколки.
/// Номер закреплён за местом на модели, поэтому при вращении ничего не перескакивает.
pub fn points(tex: &[u32], size: usize, grid: usize, l: &Look, all: bool) -> Vec<(i32, i32, u32, usize)> {
    let rot = Rot::new(l.yaw);
    let half = size as f32 / 2.0;
    let e = l.ext();
    // оси и знак нормали: перед, зад, лево, право, верх, низ
    const FACES: [(usize, f32); 6] = [(2, -1.0), (2, 1.0), (0, -1.0), (0, 1.0), (1, -1.0), (1, 1.0)];
    let mut out = Vec::new();
    for (face, (axis, sign)) in FACES.into_iter().enumerate() {
        let mut normal = [0.0; 3];
        normal[axis] = sign;
        let wn = rot.apply(normal);
        let center = rot.apply([normal[0] * e[0], normal[1] * e[1], normal[2] * e[2]]);
        // сторона видна, только если повёрнута к камере
        if wn[0] * center[0] + wn[1] * center[1] + wn[2] * (center[2] + DIST) >= 0.0 {
            continue;
        }
        let across = if axis == 2 { grid } else { 2 };
        for cell in 0..grid * across {
            let start = threshold(cell % (grid * grid));
            if !all && l.broken <= start {
                continue;
            }
            let fly = ((l.broken - start) / (1.0 - start)).clamp(0.0, 1.0);
            let a = ((cell % grid) as f32 + 0.5) / grid as f32;
            let b = ((cell / grid) as f32 + 0.5) / across as f32;
            let (p, u, v) = match axis {
                2 => {
                    let x = a * 2.0 - 1.0;
                    ([if sign > 0.0 { -x } else { x } * e[0], (b * 2.0 - 1.0) * e[1], sign * e[2]], a, b)
                }
                0 => ([sign * e[0], (a * 2.0 - 1.0) * e[1], (b - 0.5) * 2.0 * e[2]], if sign > 0.0 { 0.99 } else { 0.01 }, a),
                _ => ([(a * 2.0 - 1.0) * e[0], sign * e[1], (b - 0.5) * 2.0 * e[2]], a, if sign > 0.0 { 0.99 } else { 0.01 }),
            };
            let k = fly * fly;
            let id = face * grid * grid + cell;
            let r = |s: u64| unit(id as u64 * 3 + s) - 0.5;
            let w = rot.apply(p);
            let w = [w[0] * (1.0 + k * 0.9) + r(1) * k * 1.4, w[1] * (1.0 + k * 0.6) + r(2) * k * 1.4 + k * 0.5, w[2] + r(3) * k * 3.0];
            let (sx, sy) = screen(w, half);
            // задняя сторона темнее, торцы ещё темнее: так читается направление вращения
            let side = if face == 0 { 1.0 } else if face == 1 { 0.62 } else { 0.5 };
            // тёмные цвета осветляются, иначе символы пропадают на чёрном
            let lifted = sample(tex, u, v).map(|c| c * 0.82 + 46.0);
            out.push((sx, sy, pack(lifted, side * l.dim * (1.0 - fly * 0.4), l.color), id));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(yaw: f32, broken: f32) -> Look {
        Look { yaw, broken, dim: 1.0, color: true }
    }

    #[test]
    fn model_is_never_clipped() {
        let tex = vec![0x00C8_C8C8; COVER * COVER];
        for i in 0..64 {
            let m = model(&tex, 101, &look(i as f32 * 0.1, 0.0));
            assert!((0..101).all(|k| [k, 100 * 101 + k, k * 101, k * 101 + 100].iter().all(|&i| m[i] == CLEAR)), "обрезано на шаге {i}");
        }
        assert!(model(&tex, 101, &look(0.3, 1.0)).iter().all(|&p| p == CLEAR));
        assert!(model(&tex, 0, &look(0.0, 0.5)).is_empty());
    }

    #[test]
    fn symbol_cover_turns_without_jumps() {
        let tex = vec![0x00FF_0000; COVER * COVER];
        let mut last: Option<Vec<(i32, i32, u32, usize)>> = None;
        for step in 0..=700 {
            let p = points(&tex, 400, 10, &look(step as f32 * 0.01, 0.0), true);
            assert!(!p.is_empty());
            if let Some(old) = &last {
                for n in &p {
                    if let Some(o) = old.iter().find(|o| o.3 == n.3) {
                        assert!((n.0 - o.0).abs() <= 4 && (n.1 - o.1).abs() <= 4, "прыжок на шаге {step}");
                    }
                }
            }
            last = Some(p);
        }
    }

    #[test]
    fn color_can_be_switched_off() {
        let tex = vec![0x00FF_0000; COVER * COVER];
        let mut l = look(0.0, 0.0);
        let colored = model(&tex, 101, &l)[50 * 101 + 50];
        assert!(colored >> 16 > 200 && colored & 0xFFFF == 0);
        l.color = false;
        let gray = model(&tex, 101, &l)[50 * 101 + 50];
        assert_eq!(gray, (gray & 255) * 0x010101);
    }
}
