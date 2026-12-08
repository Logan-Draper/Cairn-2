//! Draws the puzzle board and animates it. All geometry is computed from the
//! game state each frame; `Visuals` only holds smoothed positions and effects.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use crate::draw::*;
use crate::engine::*;
use crate::game::Game;

pub const AMBER: Color = hex(0xf5b94a);
pub const AMBER_LO: Color = hex(0xa8741f);
pub const TEAL: Color = hex(0x4cc3d9);
pub const PINK: Color = hex(0xe0709e);
pub const GREEN: Color = hex(0x7fd48b);
pub const GOLD: Color = hex(0xf2c744);
pub const RED: Color = hex(0xef6a55);
pub const IRON: Color = hex(0x8c98a7);
pub const ICE: Color = hex(0x5b8fa8);
pub const VIOLET: Color = hex(0xa98bff);
const SLAB: Color = hex(0x151b22);
const FLOOR_A: Color = hex(0x313a44);
const FLOOR_B: Color = hex(0x2d3640);
const WALL_SIDE: Color = hex(0x0e1217);
const WALL_TOP: Color = hex(0x46535f);
const STONE_LO: Color = hex(0x7d7666);
const STONE: Color = hex(0xa59d89);
const STONE_HI: Color = hex(0xd3cbb7);
const ICE_HI: Color = hex(0xcdeefa);
const PIT: Color = hex(0x06080b);
const PIT_EDGE: Color = hex(0x1c232b);
const BELT: Color = hex(0x1d232a);
const BELT_MARK: Color = hex(0x8696a8);
const LOCK_SIDE: Color = hex(0x634718);
const LOCK_TOP: Color = hex(0xbb8c3d);
const BLACK: Color = [0.0, 0.0, 0.0, 1.0];
const WHITE: Color = [1.0, 1.0, 1.0, 1.0];

pub struct Layout {
    pub s: f32,
    pub ox: f32,
    pub oy: f32,
}

impl Layout {
    pub fn at(&self, x: f32, y: f32) -> (f32, f32) {
        (self.ox + x * self.s, self.oy + y * self.s)
    }
}

/// Interface scale: 1.0 at a 1000x700 window.
pub fn ui_scale(screen: [f32; 2]) -> f32 {
    (screen[0] / 1000.0).min(screen[1] / 700.0).clamp(0.5, 3.0)
}

pub fn layout(level: &Level, screen: [f32; 2]) -> Layout {
    let u = ui_scale(screen);
    let (top, bot, side) = (84.0 * u, 114.0 * u, 28.0 * u);
    let fit = ((screen[0] - 2.0 * side) / level.width as f32).min((screen[1] - top - bot) / level.height as f32);
    let s = fit.floor().clamp(8.0, 120.0 * u.max(1.0));
    let ox = ((screen[0] - s * level.width as f32) / 2.0).floor();
    let oy = (top + (screen[1] - top - bot - s * level.height as f32) / 2.0).floor();
    Layout { s, ox, oy }
}

fn hsl(h: f32, s: f32, l: f32) -> Color {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    [r + m, g + m, b + m, 1.0]
}

fn channel_color(ch: u8) -> Color {
    if ch == 0 { TEAL } else { PINK }
}

// ---------------------------------------------------------------- effects

struct Particle {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    life: f32,
    max: f32,
    size: f32,
    color: Color,
    ring: bool,
}

/// Smoothed positions and short-lived effects. Rules never read from here.
pub struct Visuals {
    pub player: [f32; 2],
    pub rocks: Vec<[f32; 2]>,
    fall: Vec<Option<(f32, [f32; 2])>>,
    spike: f32,
    lever: f32,
    door: [f32; 2],
    flash: f32,
    particles: Vec<Particle>,
    seed: u32,
}

fn glide(v: &mut [f32; 2], t: [f32; 2], dt: f32) {
    let (dx, dy) = (t[0] - v[0], t[1] - v[1]);
    let d = dx.hypot(dy);
    if d < 1e-4 {
        *v = t;
        return;
    }
    // Fast enough that a long slide across ice does not drag.
    let step = (d * (1.0 - (-dt * 20.0).exp())).max(dt * 16.0).min(d);
    v[0] += dx / d * step;
    v[1] += dy / d * step;
}

fn ease(cur: &mut f32, target: f32, dt: f32) {
    *cur += (target - *cur) * (1.0 - (-dt * 16.0).exp());
}

fn targets(game: &Game) -> (f32, f32, [f32; 2]) {
    let s = &game.state;
    let open = |ch| game.level.door_open(s, ch) as u8 as f32;
    ((s.phase == 0) as u8 as f32, s.lever as u8 as f32, [open(0), open(1)])
}

impl Visuals {
    pub fn new(game: &Game) -> Visuals {
        let mut v = Visuals {
            player: [0.0; 2],
            rocks: Vec::new(),
            fall: Vec::new(),
            spike: 1.0,
            lever: 0.0,
            door: [0.0; 2],
            flash: 0.0,
            particles: Vec::new(),
            seed: 0x9e37_79b9,
        };
        v.reset(game);
        v
    }

    /// Snap to the game state with no animation (new level, restart, undo).
    pub fn reset(&mut self, game: &Game) {
        let s = &game.state;
        self.player = [s.player.0 as f32, s.player.1 as f32];
        self.rocks = s.rocks.iter().map(|r| [r.0 as f32, r.1 as f32]).collect();
        self.fall = vec![None; s.rocks.len()];
        let (sp, lv, dr) = targets(game);
        self.spike = sp;
        self.lever = lv;
        self.door = dr;
        self.flash = 0.0;
        self.particles.clear();
    }

    fn rnd(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.seed >> 8) as f32 / (1u32 << 24) as f32
    }

    #[allow(clippy::too_many_arguments)]
    fn burst(&mut self, x: f32, y: f32, n: usize, speed: f32, size: f32, life: f32, color: Color) {
        for _ in 0..n {
            let a = self.rnd() * TAU;
            let sp = speed * (0.4 + 0.6 * self.rnd());
            let sz = size * (0.6 + 0.8 * self.rnd());
            self.particles.push(Particle { x, y, vx: a.cos() * sp, vy: a.sin() * sp, life, max: life, size: sz, color, ring: false });
        }
    }

    fn ring(&mut self, x: f32, y: f32, size: f32, color: Color) {
        self.particles.push(Particle { x, y, vx: 0.0, vy: 0.0, life: 0.45, max: 0.45, size, color, ring: true });
    }

    /// React to what just happened in the rules.
    pub fn on_events(&mut self, game: &Game, events: &[Event]) {
        if self.rocks.len() != game.state.rocks.len() {
            self.reset(game);
        }
        for ev in events {
            match *ev {
                Event::Pushed { rock, dir } => {
                    let [x, y] = self.rocks[rock];
                    for _ in 0..4 {
                        let (jx, jy) = (self.rnd() - 0.5, self.rnd() - 0.5);
                        self.particles.push(Particle {
                            x: x + 0.5 - dir.0 as f32 * 0.3 + jx * 0.3,
                            y: y + 0.5 - dir.1 as f32 * 0.3 + jy * 0.3,
                            vx: -dir.0 as f32 * 0.8 + jx,
                            vy: -dir.1 as f32 * 0.8 + jy,
                            life: 0.35,
                            max: 0.35,
                            size: 0.07,
                            color: hex(0xb7b09f),
                            ring: false,
                        });
                    }
                }
                Event::Portal { from, to } => {
                    self.player = [to.0 as f32, to.1 as f32];
                    self.flash = 1.0;
                    self.ring(from.0 as f32 + 0.5, from.1 as f32 + 0.5, 0.5, VIOLET);
                    self.ring(to.0 as f32 + 0.5, to.1 as f32 + 0.5, 0.5, VIOLET);
                }
                Event::Lever { .. } => {
                    let f = game.state.face;
                    let (x, y) = (game.state.player.0 as f32 + 0.5 + f.0 as f32 * 0.6, game.state.player.1 as f32 + 0.5 + f.1 as f32 * 0.6);
                    self.burst(x, y, 6, 1.2, 0.05, 0.4, AMBER);
                }
                Event::KeyTaken(p) => self.burst(p.0 as f32 + 0.5, p.1 as f32 + 0.5, 10, 1.6, 0.06, 0.5, GOLD),
                Event::LockOpened(p) => {
                    self.burst(p.0 as f32 + 0.5, p.1 as f32 + 0.5, 12, 1.8, 0.07, 0.55, LOCK_TOP);
                    self.ring(p.0 as f32 + 0.5, p.1 as f32 + 0.5, 0.4, GOLD);
                }
                Event::RockFell { rock, at } => {
                    self.fall[rock] = Some((0.0, [at.0 as f32, at.1 as f32]));
                    self.ring(at.0 as f32 + 0.5, at.1 as f32 + 0.5, 0.45, hex(0xb7b09f));
                }
                Event::Crumbled(p) => self.burst(p.0 as f32 + 0.5, p.1 as f32 + 0.5, 7, 1.0, 0.07, 0.6, hex(0x56606b)),
            }
        }
    }

    pub fn update(&mut self, game: &Game, dt: f32) {
        if self.rocks.len() != game.state.rocks.len() {
            self.reset(game);
        }
        let s = &game.state;
        glide(&mut self.player, [s.player.0 as f32, s.player.1 as f32], dt);
        for i in 0..self.rocks.len() {
            if s.rocks[i] == GONE {
                if let Some((t, pos)) = self.fall[i] {
                    glide(&mut self.rocks[i], pos, dt);
                    let near = (self.rocks[i][0] - pos[0]).hypot(self.rocks[i][1] - pos[1]) < 0.05;
                    self.fall[i] = Some((if near { (t + dt * 3.5).min(1.0) } else { t }, pos));
                }
            } else {
                self.fall[i] = None;
                glide(&mut self.rocks[i], [s.rocks[i].0 as f32, s.rocks[i].1 as f32], dt);
            }
        }
        let (sp, lv, dr) = targets(game);
        ease(&mut self.spike, sp, dt);
        ease(&mut self.lever, lv, dt);
        ease(&mut self.door[0], dr[0], dt);
        ease(&mut self.door[1], dr[1], dt);
        self.flash = (self.flash - dt * 2.5).max(0.0);
        for p in &mut self.particles {
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            p.vx *= 1.0 - (dt * 4.0).min(1.0);
            p.vy *= 1.0 - (dt * 4.0).min(1.0);
            p.life -= dt;
        }
        self.particles.retain(|p| p.life > 0.0);
    }
}

// ---------------------------------------------------------------- drawing

/// Where the lamp sits (pixels) and how far it reaches, for the shader.
pub fn lamp(vis: &Visuals, lay: &Layout) -> [f32; 4] {
    let (px, py) = lay.at(vis.player[0] + 0.5, vis.player[1] + 0.5);
    [px, py, lay.s * 7.5, 0.0]
}

fn floor_tile(b: &mut Batch, px: f32, py: f32, s: f32, x: i32, y: i32) {
    let g = (s * 0.03).max(1.0);
    b.rrect(px + g, py + g, s - 2.0 * g, s - 2.0 * g, s * 0.12, if (x + y) % 2 == 0 { FLOOR_A } else { FLOOR_B });
}

fn wall_tile(b: &mut Batch, px: f32, py: f32, s: f32) {
    let g = (s * 0.03).max(1.0);
    b.rrect(px, py, s, s, s * 0.14, WALL_SIDE);
    b.rrect(px + g, py + g, s - 2.0 * g, s * 0.88 - g, s * 0.14, WALL_TOP);
    b.rrect(px + s * 0.14, py + g * 2.0, s * 0.72, (s * 0.03).max(1.0), 1.0, alpha(WHITE, 0.10));
}

pub fn draw(b: &mut Batch, game: &Game, vis: &Visuals, lay: &Layout, time: f32) {
    let lvl = &game.level;
    let st = &game.state;
    let s = lay.s;
    let (bw, bh) = (s * lvl.width as f32, s * lvl.height as f32);
    let pad = s * 0.25;

    // Board slab with a soft shadow under it.
    b.shadow(lay.ox - pad, lay.oy - pad + s * 0.18, bw + 2.0 * pad, bh + 2.0 * pad, s * 0.4, s * 0.3, alpha(BLACK, 0.55));
    b.rrect(lay.ox - pad, lay.oy - pad, bw + 2.0 * pad, bh + 2.0 * pad, s * 0.4, SLAB);

    for y in 0..lvl.height {
        for x in 0..lvl.width {
            let (px, py) = lay.at(x as f32, y as f32);
            tile(b, game, vis, px, py, s, x, y, time);
        }
    }

    // Stones
    for (i, r) in vis.rocks.iter().enumerate() {
        let scale = match vis.fall[i] {
            Some((t, _)) => 1.0 - t * t,
            None if st.rocks[i] == GONE => 0.0,
            None => 1.0,
        };
        if scale <= 0.01 {
            continue;
        }
        let (px, py) = lay.at(r[0], r[1]);
        let (cx, cy) = (px + s / 2.0, py + s / 2.0);
        let h = s * 0.38 * scale;
        let rad = s * 0.15 * scale;
        b.shadow(cx - h, cy - h + s * 0.07, 2.0 * h, 2.0 * h, rad, s * 0.07, alpha(BLACK, 0.5));
        b.rrect(cx - h, cy - h, 2.0 * h, 2.0 * h, rad, STONE_LO);
        b.rrect(cx - h, cy - h, 2.0 * h, 2.0 * h - s * 0.06 * scale, rad, STONE);
        b.rrect(cx - h * 0.72, cy - h * 0.8, h * 0.95, h * 0.3, s * 0.05 * scale, alpha(STONE_HI, 0.5));
        let (tx, ty) = ((r[0] + 0.5).floor() as i32, (r[1] + 0.5).floor() as i32);
        if let Tile::Plate(ch) = lvl.tile(st, (tx, ty)) {
            b.stroke(cx - h, cy - h, 2.0 * h, 2.0 * h - s * 0.06 * scale, rad, (s * 0.035).max(1.5), alpha(channel_color(ch), 0.95));
        }
    }

    // Player
    let (px, py) = lay.at(vis.player[0], vis.player[1]);
    let (cx, cy) = (px + s / 2.0, py + s / 2.0);
    let r = s * 0.3 * (1.0 + 0.025 * (time * 3.2).sin());
    b.glow(cx, cy, s * 1.6, alpha(AMBER, 0.22));
    b.shadow(cx - r, cy - r + s * 0.07, 2.0 * r, 2.0 * r, r, s * 0.06, alpha(BLACK, 0.5));
    b.disc(cx, cy, r, AMBER_LO);
    b.disc(cx, cy - s * 0.02, r * 0.93, AMBER);
    b.disc(cx - r * 0.32, cy - r * 0.5, r * 0.26, alpha(WHITE, 0.35));
    let f = st.face;
    b.disc(cx + f.0 as f32 * r * 0.45, cy + f.1 as f32 * r * 0.45 - s * 0.02, r * 0.2, hex(0x2a1d08));
    if vis.flash > 0.0 {
        b.ring(cx, cy, s * (0.4 + (1.0 - vis.flash) * 1.1), (s * 0.05).max(2.0), alpha(VIOLET, vis.flash));
    }

    // Particles
    for p in &vis.particles {
        let t = (p.life / p.max).clamp(0.0, 1.0);
        let (px, py) = lay.at(p.x, p.y);
        if p.ring {
            b.ring(px, py, p.size * s * (2.2 - 1.2 * t), (s * 0.04).max(1.5), alpha(p.color, t));
        } else {
            b.disc(px, py, (p.size * s * (0.4 + 0.6 * t)).max(1.0), alpha(p.color, t));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn tile(b: &mut Batch, game: &Game, vis: &Visuals, px: f32, py: f32, s: f32, x: i32, y: i32, time: f32) {
    let st = &game.state;
    let t = game.level.tile(st, (x, y));
    let (cx, cy) = (px + s / 2.0, py + s / 2.0);
    let g = (s * 0.03).max(1.0);

    match t {
        Tile::Wall => wall_tile(b, px, py, s),
        Tile::Lever => {
            wall_tile(b, px, py, s);
            let (pvx, pvy) = (cx, py + s * 0.6);
            b.disc(pvx, pvy, s * 0.17, hex(0x0a0d11));
            let a = -FRAC_PI_2 + (vis.lever * 2.0 - 1.0) * 0.75;
            let col = mix(hex(0x7d8996), AMBER, vis.lever);
            let (tx, ty) = (pvx + a.cos() * s * 0.31, pvy + a.sin() * s * 0.31);
            b.line(pvx, pvy, tx, ty, s * 0.08, col);
            b.disc(tx, ty, s * 0.075, col);
        }
        Tile::Lock => {
            b.rrect(px + g, py + g, s - 2.0 * g, s - 2.0 * g, s * 0.14, LOCK_SIDE);
            b.rrect(px + g, py + g, s - 2.0 * g, s * 0.86 - g, s * 0.14, LOCK_TOP);
            b.disc(cx, cy - s * 0.05, s * 0.09, hex(0x2a1d08));
            b.line(cx, cy - s * 0.02, cx, cy + s * 0.16, s * 0.07, hex(0x2a1d08));
        }
        _ => {
            floor_tile(b, px, py, s, x, y);
            match t {
                Tile::Plate(ch) => {
                    let c = channel_color(ch);
                    let pressed = st.rock_at((x, y)).is_some();
                    let m = s * 0.2;
                    b.rrect(px + m, py + m, s - 2.0 * m, s - 2.0 * m, s * 0.1, alpha(c, if pressed { 0.55 } else { 0.12 }));
                    b.stroke(px + m, py + m, s - 2.0 * m, s - 2.0 * m, s * 0.1, (s * 0.04).max(1.5), alpha(c, 0.85));
                    if pressed {
                        b.glow(cx, cy, s * 0.95, alpha(c, 0.35));
                    }
                }
                Tile::Door(ch) => {
                    let c = channel_color(ch);
                    let open = vis.door[ch as usize];
                    let pw = (s - 2.0 * g) * 0.5 * (1.0 - open);
                    let dark = mix(c, BLACK, 0.6);
                    if pw > 0.5 {
                        b.rrect(px + g, py + g, pw, s - 2.0 * g, s * 0.08, dark);
                        b.rrect(px + s - g - pw, py + g, pw, s - 2.0 * g, s * 0.08, dark);
                        b.stroke(px + g, py + g, pw, s - 2.0 * g, s * 0.08, (s * 0.035).max(1.5), alpha(c, 0.9));
                        b.stroke(px + s - g - pw, py + g, pw, s - 2.0 * g, s * 0.08, (s * 0.035).max(1.5), alpha(c, 0.9));
                    }
                    let post = s * 0.1;
                    b.rrect(px + g, py + g, post, s - 2.0 * g, s * 0.05, alpha(c, 0.85));
                    b.rrect(px + s - g - post, py + g, post, s - 2.0 * g, s * 0.05, alpha(c, 0.85));
                }
                Tile::Gate => {
                    let open = 1.0 - (1.0 - vis.lever).clamp(0.0, 1.0);
                    let post = s * 0.1;
                    b.rrect(px + g, py + g, post, s - 2.0 * g, s * 0.05, hex(0x586270));
                    b.rrect(px + s - g - post, py + g, post, s - 2.0 * g, s * 0.05, hex(0x586270));
                    let h = s * (0.12 + 0.76 * (1.0 - open));
                    let w = (s * 0.07).max(2.0);
                    for k in 1..5 {
                        let bx = px + s * k as f32 / 5.0 - w / 2.0;
                        b.rrect(bx, py + g, w, h, w / 2.0, IRON);
                    }
                    if open < 0.99 {
                        b.rrect(px + s * 0.14, py + s * 0.4, s * 0.72, w, w / 2.0, alpha(IRON, 1.0 - open));
                    }
                }
                Tile::Exit => {
                    let pulse = 0.18 + 0.1 * (time * 2.4).sin();
                    b.glow(cx, cy, s * 1.1, alpha(GREEN, 0.3 + pulse));
                    let m = s * 0.14;
                    b.rrect(px + m, py + m, s - 2.0 * m, s - 2.0 * m, s * 0.12, alpha(GREEN, pulse));
                    for k in 0..3 {
                        let m = s * (0.14 + k as f32 * 0.13);
                        b.stroke(px + m, py + m, s - 2.0 * m, s - 2.0 * m, s * 0.1, (s * 0.03).max(1.5), alpha(GREEN, 0.9 - k as f32 * 0.25));
                    }
                }
                Tile::Portal(id) => {
                    let c = hsl(id as f32 * 70.0 + 260.0, 0.6, 0.68);
                    b.disc(cx, cy, s * 0.34, alpha(mix(c, BLACK, 0.7), 0.95));
                    b.glow(cx, cy, s * 0.9, alpha(c, 0.35));
                    b.ring(cx, cy, s * 0.34, (s * 0.05).max(2.0), c);
                    for k in 0..3 {
                        let a = time * 2.2 + k as f32 * TAU / 3.0;
                        b.disc(cx + a.cos() * s * 0.22, cy + a.sin() * s * 0.22, s * 0.045, alpha(c, 0.95));
                    }
                }
                Tile::Ice => {
                    let m = g;
                    b.rrect(px + m, py + m, s - 2.0 * m, s - 2.0 * m, s * 0.12, ICE);
                    b.stroke(px + m, py + m, s - 2.0 * m, s - 2.0 * m, s * 0.12, (s * 0.03).max(1.5), alpha(ICE_HI, 0.4));
                    b.line(px + s * 0.24, py + s * 0.52, px + s * 0.52, py + s * 0.24, s * 0.05, alpha(ICE_HI, 0.6));
                    b.line(px + s * 0.5, py + s * 0.78, px + s * 0.78, py + s * 0.5, s * 0.05, alpha(ICE_HI, 0.35));
                }
                Tile::Pit => {
                    b.rrect(px + g, py + g, s - 2.0 * g, s - 2.0 * g, s * 0.12, PIT_EDGE);
                    b.rrect(px + s * 0.07, py + s * 0.07, s * 0.86, s * 0.86, s * 0.1, PIT);
                    b.stroke(px + s * 0.07, py + s * 0.07, s * 0.86, s * 0.86, s * 0.1, (s * 0.05).max(2.0), alpha(BLACK, 0.7));
                }
                Tile::Filled => {
                    b.rrect(px + s * 0.08, py + s * 0.08, s * 0.84, s * 0.84, s * 0.1, STONE_LO);
                    b.rrect(px + s * 0.08, py + s * 0.08, s * 0.84, s * 0.78, s * 0.1, hex(0x948c79));
                    b.line(px + s * 0.3, py + s * 0.5, px + s * 0.7, py + s * 0.5, (s * 0.03).max(1.0), alpha(BLACK, 0.2));
                }
                Tile::Cracked => {
                    b.rrect(px + g, py + g, s - 2.0 * g, s - 2.0 * g, s * 0.12, alpha(BLACK, 0.18));
                    let w = (s * 0.04).max(1.5);
                    let c = hex(0x0d1115);
                    let pts = [(0.52, 0.1), (0.42, 0.36), (0.6, 0.52), (0.46, 0.9)];
                    for k in 0..3 {
                        b.line(px + s * pts[k].0, py + s * pts[k].1, px + s * pts[k + 1].0, py + s * pts[k + 1].1, w, c);
                    }
                    b.line(px + s * 0.42, py + s * 0.36, px + s * 0.2, py + s * 0.42, w, c);
                }
                Tile::Belt(k) => {
                    b.rrect(px + g, py + g, s - 2.0 * g, s - 2.0 * g, s * 0.12, BELT);
                    let d = DIRS[k as usize];
                    let (dx, dy) = (d.0 as f32, d.1 as f32);
                    let (qx, qy) = (-dy, dx);
                    for j in 0..3 {
                        let u = (time * 0.9 + j as f32 / 3.0).fract();
                        let fade = (u * PI).sin();
                        let (mx, my) = (cx + dx * (u - 0.5) * s * 0.9, cy + dy * (u - 0.5) * s * 0.9);
                        let (tx, ty) = (mx + dx * s * 0.1, my + dy * s * 0.1);
                        let (bx, by) = (mx - dx * s * 0.08, my - dy * s * 0.08);
                        let col = alpha(BELT_MARK, fade);
                        let w = (s * 0.06).max(1.5);
                        b.line(tx, ty, bx + qx * s * 0.18, by + qy * s * 0.18, w, col);
                        b.line(tx, ty, bx - qx * s * 0.18, by - qy * s * 0.18, w, col);
                    }
                }
                Tile::Key => {
                    let bob = (time * 3.0).sin() * s * 0.03;
                    let (kx, ky) = (cx - s * 0.1, cy + bob);
                    b.glow(cx, cy, s * 0.8, alpha(GOLD, 0.25));
                    b.ring(kx, ky, s * 0.13, (s * 0.055).max(2.0), GOLD);
                    let w = (s * 0.06).max(2.0);
                    b.line(kx + s * 0.13, ky, cx + s * 0.26, ky, w, GOLD);
                    b.line(cx + s * 0.18, ky, cx + s * 0.18, ky + s * 0.11, w, GOLD);
                    b.line(cx + s * 0.26, ky, cx + s * 0.26, ky + s * 0.08, w, GOLD);
                }
                Tile::Spike(k) => {
                    let h = if k == 0 { vis.spike } else { 1.0 - vis.spike };
                    for (ox, oy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                        let (sx, sy) = (cx + ox * s * 0.23, cy + oy * s * 0.23);
                        b.disc(sx, sy, s * 0.045, alpha(RED, 0.45));
                        if h > 0.04 {
                            b.tri(sx, sy + s * 0.01, s * 0.14 * (0.3 + 0.7 * h), 0.0, alpha(mix(hex(0x8a3a2e), RED, h), 0.4 + 0.6 * h));
                        }
                    }
                }
                _ => {}
            }
        }
    }
}
