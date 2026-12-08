//! On-screen text and panels: the in-game HUD, the level-clear card and the
//! level menu. Everything here is drawn unlit.

use std::f32::consts::FRAC_PI_4;

use crate::board::*;
use crate::draw::*;
use crate::engine::{Level, Tile};
use crate::font;
use crate::game::{fmt_secs, fmt_time, Game};
use crate::levels::LEVELS;
use crate::progress::Progress;

const TEXT: Color = hex(0xe8e6df);
const DIM: Color = hex(0x7f8a95);
const PANEL: Color = hex(0x1b2128);
const PANEL_EDGE: Color = hex(0x36404b);
const BLACK: Color = [0.0, 0.0, 0.0, 1.0];

fn cell(u: f32, size: f32) -> f32 {
    (u * size).round().max(1.0)
}

fn has_locks(level: &Level) -> bool {
    (0..level.height).any(|y| (0..level.width).any(|x| level.tile0((x, y)) == Tile::Lock))
}

/// A diamond. Filled when earned, outlined when not.
fn gem(b: &mut Batch, cx: f32, cy: f32, r: f32, earned: bool) {
    if earned {
        b.glow(cx, cy, r * 2.4, alpha(AMBER, 0.3));
        b.rot_rrect(cx, cy, r, r, r * 0.22, FRAC_PI_4, AMBER);
        b.rot_rrect(cx - r * 0.12, cy - r * 0.12, r * 0.45, r * 0.45, r * 0.1, FRAC_PI_4, alpha([1.0, 1.0, 1.0, 1.0], 0.4));
    } else {
        b.rot_stroke(cx, cy, r, r, r * 0.22, FRAC_PI_4, (r * 0.22).max(1.5), hex(0x4a5560));
    }
}

fn key_icon(b: &mut Batch, x: f32, y: f32, s: f32) {
    b.ring(x + s * 0.3, y + s * 0.5, s * 0.22, (s * 0.1).max(2.0), GOLD);
    let w = (s * 0.1).max(2.0);
    b.line(x + s * 0.52, y + s * 0.5, x + s * 0.95, y + s * 0.5, w, GOLD);
    b.line(x + s * 0.78, y + s * 0.5, x + s * 0.78, y + s * 0.74, w, GOLD);
    b.line(x + s * 0.95, y + s * 0.5, x + s * 0.95, y + s * 0.68, w, GOLD);
}

/// Level name, par stats, hint and key list while playing.
pub fn hud(b: &mut Batch, game: &Game, screen: [f32; 2]) {
    let u = ui_scale(screen);
    let (w, h) = (screen[0], screen[1]);
    let m = 28.0 * u;
    let (small, big) = (cell(u, 2.0), cell(u, 3.0));
    let lvl = &game.level;

    b.text(m, 18.0 * u, small, &format!("LEVEL {} OF {}", game.idx + 1, LEVELS.len()), DIM);
    b.text(m, 18.0 * u + 7.0 * small + 8.0 * u, big, lvl.name, TEXT);

    // Stats from the right edge: time, then moves, then keys.
    let mut right = w - m;
    let over_t = game.over_par_time();
    let time = fmt_time(game.elapsed());
    let par_t = format!(" / {}", fmt_secs(lvl.par_secs));
    for (label, value, par, bad) in [
        ("TIME", time, par_t, over_t),
        ("MOVES", game.moves().to_string(), format!(" / {}", lvl.par_moves), game.moves() > lvl.par_moves),
    ] {
        let vw = font::text_width(&value, big);
        let pw = font::text_width(&par, small);
        let colw = (vw + pw).max(font::text_width(label, small));
        let x = right - colw;
        b.text(x, 18.0 * u, small, label, DIM);
        b.text(x, 18.0 * u + 7.0 * small + 8.0 * u, big, &value, if bad { RED } else { TEXT });
        b.text(x + vw, 18.0 * u + 7.0 * small + 8.0 * u + 7.0 * big - 7.0 * small, small, &par, DIM);
        right = x - 36.0 * u;
    }
    if has_locks(lvl) || game.state.keys > 0 {
        let ks = 22.0 * u;
        let label_w = font::text_width("KEYS", small);
        let n = game.state.keys.max(1) as f32;
        let colw = label_w.max(n * ks);
        let x = right - colw;
        b.text(x, 18.0 * u, small, "KEYS", DIM);
        if game.state.keys == 0 {
            b.text(x, 18.0 * u + 7.0 * small + 8.0 * u, big, "0", DIM);
        }
        for k in 0..game.state.keys {
            key_icon(b, x + k as f32 * ks, 18.0 * u + 7.0 * small + 4.0 * u, ks);
        }
    }

    // Hint and controls along the bottom.
    let max_chars = (((w - 2.0 * m) / (font::ADVANCE * small)).floor() as usize).max(10);
    let lines = font::wrap(lvl.hint, max_chars);
    let line_h = 7.0 * small + 6.0 * u;
    let top = h - 30.0 * u - 16.0 * u - lines.len() as f32 * line_h;
    for (i, l) in lines.iter().enumerate() {
        b.text_centered(w / 2.0, top + i as f32 * line_h, small, l, TEXT);
    }
    b.text_centered(w / 2.0, h - 26.0 * u, small, "ARROWS OR WASD MOVE   Z UNDO   R RESTART   ESC MENU", DIM);
}

/// The card shown after clearing a level.
pub fn win_panel(b: &mut Batch, game: &Game, progress: &Progress, improved: bool, screen: [f32; 2], time: f32) {
    let u = ui_scale(screen);
    let (w, h) = (screen[0], screen[1]);
    let lvl = &game.level;
    b.rect(0.0, 0.0, w, h, alpha(BLACK, 0.6));

    let (pw, ph) = (470.0 * u, 360.0 * u);
    let (x, y) = ((w - pw) / 2.0, (h - ph) / 2.0);
    b.shadow(x, y + 10.0 * u, pw, ph, 18.0 * u, 24.0 * u, alpha(BLACK, 0.6));
    b.rrect(x, y, pw, ph, 18.0 * u, PANEL);
    b.stroke(x, y, pw, ph, 18.0 * u, (2.0 * u).max(1.0), PANEL_EDGE);

    let (small, mid, big) = (cell(u, 2.0), cell(u, 3.0), cell(u, 5.0));
    b.text_centered(w / 2.0, y + 26.0 * u, big, "LEVEL CLEAR", GREEN);
    b.text_centered(w / 2.0, y + 26.0 * u + 7.0 * big + 12.0 * u, small, lvl.name, DIM);

    let moves = game.moves();
    let secs = game.elapsed().as_secs_f32();
    let rows = [
        (true, "CLEARED".to_string(), String::new()),
        (moves <= lvl.par_moves, format!("MOVES {}", moves), format!("PAR {}", lvl.par_moves)),
        (secs <= lvl.par_secs, format!("TIME {}", fmt_time(game.elapsed())), format!("PAR {}", fmt_secs(lvl.par_secs))),
    ];
    let left = x + 44.0 * u;
    let mut ry = y + 140.0 * u;
    for (earned, main, par) in rows {
        gem(b, left, ry + 3.5 * mid, 11.0 * u, earned);
        b.text(left + 30.0 * u, ry, mid, &main, if earned { TEXT } else { DIM });
        if !par.is_empty() {
            b.text_right(x + pw - 44.0 * u, ry + 7.0 * mid - 7.0 * small, small, &par, DIM);
        }
        ry += 40.0 * u;
    }

    if let Some(best) = progress.best.get(game.idx).copied().flatten() {
        let label = if improved { "NEW BEST" } else { "BEST" };
        let line = format!("{label}  {} MOVES   {}", best.moves, fmt_time(std::time::Duration::from_millis(best.millis)));
        b.text_centered(w / 2.0, y + ph - 84.0 * u, small, &line, if improved { AMBER } else { DIM });
    }
    let pulse = 0.65 + 0.35 * (time * 3.0).sin();
    let next = if game.is_last_level() { "ENTER  BACK TO MENU" } else { "ENTER  NEXT LEVEL" };
    b.text_centered(w / 2.0, y + ph - 40.0 * u, small, next, alpha(TEXT, pulse));
}

fn mini_color(t: Tile) -> Color {
    match t {
        Tile::Wall => hex(0x0d1115),
        Tile::Floor | Tile::Filled | Tile::Lever => hex(0x3a4551),
        Tile::Plate(0) | Tile::Door(0) => TEAL,
        Tile::Plate(_) | Tile::Door(_) => PINK,
        Tile::Gate => IRON,
        Tile::Exit => GREEN,
        Tile::Portal(_) => VIOLET,
        Tile::Ice => ICE,
        Tile::Pit => hex(0x000000),
        Tile::Cracked => hex(0x2c343d),
        Tile::Belt(_) => hex(0x8696a8),
        Tile::Key => GOLD,
        Tile::Lock => hex(0xbb8c3d),
        Tile::Spike(_) => RED,
    }
}

fn mini_map(b: &mut Batch, level: &Level, x: f32, y: f32, w: f32, h: f32) {
    let c = (w / level.width as f32).min(h / level.height as f32).floor().max(2.0);
    let (ox, oy) = (x + (w - c * level.width as f32) / 2.0, y + (h - c * level.height as f32) / 2.0);
    for ty in 0..level.height {
        for tx in 0..level.width {
            let t = level.tile0((tx, ty));
            let col = if t == Tile::Lever { hex(0xd9a23a) } else { mini_color(t) };
            b.rrect(ox + tx as f32 * c, oy + ty as f32 * c, c - 0.5, c - 0.5, c * 0.2, col);
        }
    }
    for r in &level.rocks {
        b.rrect(ox + r.0 as f32 * c + c * 0.1, oy + r.1 as f32 * c + c * 0.1, c * 0.8, c * 0.8, c * 0.25, hex(0xc9c1ad));
    }
    b.disc(ox + (level.start.0 as f32 + 0.5) * c, oy + (level.start.1 as f32 + 0.5) * c, c * 0.42, AMBER);
}

pub fn menu(b: &mut Batch, sel: usize, progress: &Progress, screen: [f32; 2], time: f32) {
    let u = ui_scale(screen);
    let (w, h) = (screen[0], screen[1]);
    let (small, mid) = (cell(u, 2.0), cell(u, 3.0));
    let title = cell(u, 9.0);

    let ty = 56.0 * u;
    b.text_centered(w / 2.0 + title * 0.5, ty + title * 0.6, title, "CAIRN", alpha(BLACK, 0.45));
    b.text_centered(w / 2.0, ty, title, "CAIRN", AMBER);
    b.text_centered(w / 2.0, ty + 7.0 * title + 16.0 * u, small, "PUSH, SLIDE AND BRIDGE YOUR WAY OUT", DIM);

    let (cols, cw, chh, gap) = (5usize, 152.0 * u, 112.0 * u, 16.0 * u);
    let rows = LEVELS.len().div_ceil(cols);
    let gw = cols as f32 * cw + (cols - 1) as f32 * gap;
    let gx = (w - gw) / 2.0;
    let gy = ty + 7.0 * title + 16.0 * u + 7.0 * small + 38.0 * u;

    for (i, def) in LEVELS.iter().enumerate() {
        let (col, row) = (i % cols, i / cols);
        let (x, y) = (gx + col as f32 * (cw + gap), gy + row as f32 * (chh + gap));
        let selected = i == sel;
        if selected {
            b.glow(x + cw / 2.0, y + chh / 2.0, cw * 0.95, alpha(AMBER, 0.28));
        }
        b.shadow(x, y + 5.0 * u, cw, chh, 12.0 * u, 10.0 * u, alpha(BLACK, 0.45));
        b.rrect(x, y, cw, chh, 12.0 * u, PANEL);
        if selected {
            b.stroke(x, y, cw, chh, 12.0 * u, (3.0 * u).max(2.0), AMBER);
        } else {
            b.stroke(x, y, cw, chh, 12.0 * u, (2.0 * u).max(1.0), PANEL_EDGE);
        }
        if let Ok(level) = Level::parse(def) {
            mini_map(b, &level, x + 12.0 * u, y + 12.0 * u, cw - 24.0 * u, chh - 52.0 * u);
        }
        b.text(x + 14.0 * u, y + chh - 32.0 * u, mid, &(i + 1).to_string(), if selected { TEXT } else { DIM });
        let g = progress.gems(i, def);
        for (k, earned) in g.iter().enumerate() {
            gem(b, x + cw - 20.0 * u - (2 - k) as f32 * 24.0 * u, y + chh - 22.0 * u, 7.5 * u, *earned);
        }
    }

    // Selected level details under the grid.
    let def = &LEVELS[sel.min(LEVELS.len() - 1)];
    let iy = gy + rows as f32 * (chh + gap) + 10.0 * u;
    b.text_centered(w / 2.0, iy, mid, def.name, TEXT);
    let line = format!("PAR {} MOVES   {}", def.par_moves, fmt_secs(def.par_secs));
    b.text_centered(w / 2.0, iy + 7.0 * mid + 10.0 * u, small, &line, DIM);
    let max_chars = (((w - 120.0 * u) / (font::ADVANCE * small)).floor() as usize).max(10);
    for (i, l) in font::wrap(def.hint, max_chars).iter().enumerate() {
        b.text_centered(w / 2.0, iy + 7.0 * mid + 10.0 * u + 7.0 * small + 14.0 * u + i as f32 * (7.0 * small + 6.0 * u), small, l, TEXT);
    }

    let pulse = 0.6 + 0.4 * (time * 3.0).sin();
    b.text_centered(w / 2.0, h - 28.0 * u, small, "ARROWS SELECT   ENTER PLAY   ESC QUIT", alpha(DIM, 0.6 + 0.4 * pulse));
}
