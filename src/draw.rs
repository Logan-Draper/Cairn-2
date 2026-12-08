//! Shape batching. Everything on screen is a quad, and the fragment shader
//! turns each quad into a rounded box, outline, soft shadow, triangle or glow
//! using signed distance fields. That keeps one pipeline, one vertex buffer
//! and crisp edges at any window size.

use bytemuck::{Pod, Zeroable};

use crate::font;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 2],
    /// Pixel offset from the shape's centre.
    pub local: [f32; 2],
    pub color: [f32; 4],
    /// Half size of the shape in pixels.
    pub half: [f32; 2],
    /// x = kind (+10 for unlit), y = corner radius, z = extra, w = angle.
    pub prm: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Globals {
    pub screen: [f32; 2],
    pub time: f32,
    pub _pad: f32,
    /// xy = lamp position in pixels, z = lamp radius in pixels.
    pub light: [f32; 4],
}

pub struct Frame {
    pub verts: Vec<Vertex>,
    pub globals: Globals,
}

pub type Color = [f32; 4];

pub const fn hex(c: u32) -> Color {
    [((c >> 16) & 255) as f32 / 255.0, ((c >> 8) & 255) as f32 / 255.0, (c & 255) as f32 / 255.0, 1.0]
}

pub const fn alpha(c: Color, a: f32) -> Color {
    [c[0], c[1], c[2], c[3] * a]
}

pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let l = |x: f32, y: f32| x + (y - x) * t;
    [l(a[0], b[0]), l(a[1], b[1]), l(a[2], b[2]), l(a[3], b[3])]
}

const FILL: f32 = 0.0;
const STROKE: f32 = 1.0;
const SOFT: f32 = 2.0;
const TRI: f32 = 3.0;
const GLOW: f32 = 4.0;

pub struct Batch {
    pub verts: Vec<Vertex>,
    /// Lit shapes pick up the lamp around the player. Interface shapes are unlit.
    pub lit: bool,
}

impl Batch {
    pub fn new() -> Batch {
        Batch { verts: Vec::with_capacity(8192), lit: true }
    }

    #[allow(clippy::too_many_arguments)]
    fn shape(&mut self, cx: f32, cy: f32, hx: f32, hy: f32, r: f32, angle: f32, pad: f32, color: Color, kind: f32, param: f32) {
        let kind = if self.lit { kind } else { kind + 10.0 };
        let (ex, ey) = if angle == 0.0 {
            (hx + pad, hy + pad)
        } else {
            let m = hx.hypot(hy) + pad;
            (m, m)
        };
        let v = |dx: f32, dy: f32| Vertex {
            pos: [cx + dx, cy + dy],
            local: [dx, dy],
            color,
            half: [hx, hy],
            prm: [kind, r, param, angle],
        };
        let (a, b, c, d) = (v(-ex, -ey), v(ex, -ey), v(ex, ey), v(-ex, ey));
        self.verts.extend_from_slice(&[a, b, c, a, c, d]);
    }

    /// Rounded rectangle from its top-left corner.
    pub fn rrect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Color) {
        self.shape(x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0, r, 0.0, 1.5, c, FILL, 0.0);
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Color) {
        self.rrect(x, y, w, h, 0.0, c);
    }

    /// Outline drawn inside the rectangle's edge, `t` pixels thick.
    pub fn stroke(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, t: f32, c: Color) {
        self.shape(x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0, r, 0.0, 1.5, c, STROKE, t);
    }

    /// A soft shadow or glow shaped like a rounded rectangle. `soft` is the blur in pixels.
    pub fn shadow(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, soft: f32, c: Color) {
        self.shape(x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0, r, 0.0, soft + 2.0, c, SOFT, soft);
    }

    pub fn disc(&mut self, cx: f32, cy: f32, rad: f32, c: Color) {
        self.shape(cx, cy, rad, rad, rad, 0.0, 1.5, c, FILL, 0.0);
    }

    pub fn ring(&mut self, cx: f32, cy: f32, rad: f32, t: f32, c: Color) {
        self.shape(cx, cy, rad, rad, rad, 0.0, 1.5, c, STROKE, t);
    }

    /// A rounded line segment `w` pixels wide.
    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, c: Color) {
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len = dx.hypot(dy);
        self.shape((x0 + x1) / 2.0, (y0 + y1) / 2.0, len / 2.0 + w / 2.0, w / 2.0, w / 2.0, dy.atan2(dx), 1.5, c, FILL, 0.0);
    }

    /// Rotated rounded rectangle centred on a point.
    pub fn rot_rrect(&mut self, cx: f32, cy: f32, hx: f32, hy: f32, r: f32, angle: f32, c: Color) {
        // A tiny angle keeps the quad large enough for the rotated shape.
        self.shape(cx, cy, hx, hy, r, if angle == 0.0 { 1e-4 } else { angle }, 1.5, c, FILL, 0.0);
    }

    pub fn rot_stroke(&mut self, cx: f32, cy: f32, hx: f32, hy: f32, r: f32, angle: f32, t: f32, c: Color) {
        self.shape(cx, cy, hx, hy, r, if angle == 0.0 { 1e-4 } else { angle }, 1.5, c, STROKE, t);
    }

    /// Equilateral triangle with half-side `r`, apex up before rotation.
    pub fn tri(&mut self, cx: f32, cy: f32, r: f32, angle: f32, c: Color) {
        let h = r * 1.3;
        self.shape(cx, cy, h, h, 0.0, if angle == 0.0 { 1e-4 } else { angle }, 1.5, c, TRI, r);
    }

    /// Radial falloff from the colour at the centre to nothing at `rad`.
    pub fn glow(&mut self, cx: f32, cy: f32, rad: f32, c: Color) {
        self.shape(cx, cy, rad, rad, 0.0, 0.0, 0.0, c, GLOW, 0.0);
    }

    /// Pixel-font text. The cell size is rounded so edges stay crisp.
    pub fn text(&mut self, x: f32, y: f32, cell: f32, s: &str, c: Color) {
        let cell = cell.round().max(1.0);
        let mut cx = x.round();
        let y = y.round();
        for ch in s.chars() {
            if let Some(rows) = font::glyph(ch) {
                for (ry, row) in rows.iter().enumerate() {
                    let bytes = row.as_bytes();
                    let mut i = 0;
                    while i < font::COLS {
                        if bytes[i] == b'1' {
                            let start = i;
                            while i < font::COLS && bytes[i] == b'1' {
                                i += 1;
                            }
                            self.rect(cx + start as f32 * cell, y + ry as f32 * cell, (i - start) as f32 * cell, cell, c);
                        } else {
                            i += 1;
                        }
                    }
                }
            }
            cx += font::ADVANCE * cell;
        }
    }

    pub fn text_centered(&mut self, cx: f32, y: f32, cell: f32, s: &str, c: Color) {
        let cell = cell.round().max(1.0);
        self.text(cx - font::text_width(s, cell) / 2.0, y, cell, s, c);
    }

    pub fn text_right(&mut self, right: f32, y: f32, cell: f32, s: &str, c: Color) {
        let cell = cell.round().max(1.0);
        self.text(right - font::text_width(s, cell), y, cell, s, c);
    }
}

impl Default for Batch {
    fn default() -> Self {
        Batch::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shader_is_valid_wgsl() {
        let src = include_str!("shader.wgsl");
        let module = naga::front::wgsl::parse_str(src).expect("WGSL parses");
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&module)
            .expect("WGSL validates");
    }

    #[test]
    fn every_shape_is_two_triangles() {
        let mut b = Batch::new();
        b.rrect(0.0, 0.0, 10.0, 10.0, 2.0, hex(0xffffff));
        b.line(0.0, 0.0, 5.0, 5.0, 2.0, hex(0xffffff));
        b.tri(5.0, 5.0, 3.0, 0.0, hex(0xffffff));
        b.glow(5.0, 5.0, 3.0, hex(0xffffff));
        b.text(0.0, 0.0, 2.0, "A1", hex(0xffffff));
        assert_eq!(b.verts.len() % 6, 0);
        assert_eq!(std::mem::size_of::<Vertex>(), 56);
    }

    #[test]
    fn unlit_batches_tag_their_vertices() {
        let mut b = Batch::new();
        b.rect(0.0, 0.0, 1.0, 1.0, hex(0));
        b.lit = false;
        b.rect(0.0, 0.0, 1.0, 1.0, hex(0));
        assert!(b.verts[0].prm[0] < 9.5 && b.verts[6].prm[0] >= 9.5);
    }
}
