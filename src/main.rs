#![allow(clippy::too_many_arguments, clippy::needless_range_loop)]

mod app;
mod board;
mod draw;
mod engine;
mod font;
mod game;
mod gpu;
mod levels;
mod progress;
mod ui;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

use app::{Action, App, Input};
use engine::{path_string, solve, Level};
use levels::LEVELS;
use progress::Progress;

fn map_key(key: &Key) -> Option<Input> {
    match key {
        Key::Named(NamedKey::ArrowUp) => Some(Input::Dir((0, -1))),
        Key::Named(NamedKey::ArrowDown) => Some(Input::Dir((0, 1))),
        Key::Named(NamedKey::ArrowLeft) => Some(Input::Dir((-1, 0))),
        Key::Named(NamedKey::ArrowRight) => Some(Input::Dir((1, 0))),
        Key::Named(NamedKey::Enter) | Key::Named(NamedKey::Space) => Some(Input::Confirm),
        Key::Named(NamedKey::Escape) => Some(Input::Back),
        Key::Character(c) => match c.to_lowercase().as_str() {
            "w" => Some(Input::Dir((0, -1))),
            "s" => Some(Input::Dir((0, 1))),
            "a" => Some(Input::Dir((-1, 0))),
            "d" => Some(Input::Dir((1, 0))),
            "z" | "u" => Some(Input::Undo),
            "r" => Some(Input::Restart),
            _ => None,
        },
        _ => None,
    }
}

struct Runner {
    app: App,
    window: Option<Arc<Window>>,
    gpu: Option<gpu::Gpu>,
    t_start: Instant,
    t_last: Instant,
}

impl ApplicationHandler for Runner {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes().with_title("Cairn").with_inner_size(LogicalSize::new(1000.0, 700.0));
        let window = Arc::new(el.create_window(attrs).expect("create window"));
        self.gpu = Some(pollster::block_on(gpu::Gpu::new(window.clone())));
        self.window = Some(window);
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(size) => {
                if let Some(gpu) = &mut self.gpu {
                    gpu.resize(size.width, size.height);
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                if let Some(input) = map_key(&event.logical_key) {
                    // Holding a key repeats movement and undo, but not one-shot actions.
                    let repeatable = matches!(input, Input::Dir(_) | Input::Undo);
                    if (!event.repeat || repeatable) && self.app.input(input) == Action::Quit {
                        el.exit();
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let dt = (now - self.t_last).as_secs_f32().min(0.05);
                self.t_last = now;
                self.app.update(dt);
                if let Some(gpu) = &mut self.gpu {
                    let frame = self.app.frame(gpu.size(), (now - self.t_start).as_secs_f32());
                    gpu.render(&frame);
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _el: &ActiveEventLoop) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }
}

/// `cairn --check`: solve every level and print the best move count and a solution.
fn check_levels() -> i32 {
    let mut bad = 0;
    for (i, def) in LEVELS.iter().enumerate() {
        let level = match Level::parse(def) {
            Ok(l) => l,
            Err(e) => {
                println!("{:>2}. {:<16} INVALID: {e}", i + 1, def.name);
                bad += 1;
                continue;
            }
        };
        match solve(&level, 3_000_000) {
            Ok(p) => {
                let note = if p.len() as u32 == def.par_moves { "ok".to_string() } else { bad += 1; format!("par_moves says {}", def.par_moves) };
                println!("{:>2}. {:<16} best {:>3} moves ({note})  {}", i + 1, def.name, p.len(), path_string(&p));
            }
            Err(e) => {
                println!("{:>2}. {:<16} {e}", i + 1, def.name);
                bad += 1;
            }
        }
    }
    bad
}

/// `cairn --shot SCREEN OUT.png [--moves UDLR] [--solve] [--size WxH] [--demo-progress]`
/// SCREEN is `menu` or a 1-based level number. Renders offscreen, no window needed.
fn shot(args: &[String]) -> Result<(), String> {
    let screen_arg = args.first().ok_or("usage: --shot SCREEN OUT.png [--moves UDLR] [--solve] [--size WxH] [--demo-progress] [--sel N]")?;
    let out = PathBuf::from(args.get(1).ok_or("missing output path")?);
    let (mut moves, mut solve_it, mut size, mut demo, mut sel) = (String::new(), false, (1000u32, 700u32), false, None::<usize>);
    let mut it = args[2..].iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--moves" => moves = it.next().cloned().unwrap_or_default(),
            "--solve" => solve_it = true,
            "--demo-progress" => demo = true,
            "--sel" => sel = it.next().and_then(|s| s.parse::<usize>().ok()),
            "--size" => {
                let s = it.next().ok_or("--size needs WxH")?;
                let (w, h) = s.split_once('x').ok_or("--size needs WxH")?;
                size = (w.parse().map_err(|_| "bad width")?, h.parse().map_err(|_| "bad height")?);
            }
            other => return Err(format!("unknown option {other}")),
        }
    }

    let mut progress = Progress::empty(LEVELS.len());
    if demo {
        for (i, moves, ms) in [(0, 11, 20_000), (1, 16, 30_000), (2, 25, 95_000), (3, 11, 31_000)] {
            progress.record(i, moves, ms);
        }
    }
    let mut app = App::new(progress);
    if let Some(s) = sel {
        app.menu_sel = s.min(LEVELS.len() - 1);
    }
    if screen_arg != "menu" {
        let n: usize = screen_arg.parse().map_err(|_| "SCREEN must be 'menu' or a level number")?;
        if n == 0 || n > LEVELS.len() {
            return Err(format!("level must be 1..={}", LEVELS.len()));
        }
        app.start_level(n - 1);
        let mut dirs: Vec<(i32, i32)> = moves
            .chars()
            .filter_map(|c| match c.to_ascii_uppercase() {
                'U' => Some((0, -1)),
                'D' => Some((0, 1)),
                'L' => Some((-1, 0)),
                'R' => Some((1, 0)),
                _ => None,
            })
            .collect();
        if solve_it {
            let level = Level::parse(&LEVELS[n - 1])?;
            dirs = solve(&level, 3_000_000).map_err(|e| e.to_string())?;
        }
        for d in dirs {
            app.input(Input::Dir(d));
        }
        app.vis.reset(&app.game);
    }
    let frame = app.frame([size.0 as f32, size.1 as f32], 1.3);
    gpu::render_png(&frame, size.0, size.1, &out)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--check") => std::process::exit(check_levels()),
        Some("--shot") => {
            if let Err(e) = shot(&args[1..]) {
                eprintln!("shot failed: {e}");
                std::process::exit(1);
            }
            return;
        }
        Some("--help") | Some("-h") => {
            println!("cairn              play\ncairn --check      solve every level and print best moves\ncairn --shot menu|N out.png [--moves UDLR] [--solve] [--size WxH]\n                   render a screenshot offscreen");
            return;
        }
        _ => {}
    }

    // Fail early with a readable message if any level is malformed.
    for def in LEVELS {
        if let Err(e) = Level::parse(def) {
            eprintln!("invalid level data: {e}");
            std::process::exit(1);
        }
    }
    let event_loop = EventLoop::new().expect("create event loop");
    event_loop.set_control_flow(ControlFlow::Poll);
    let now = Instant::now();
    let mut runner = Runner { app: App::new(Progress::load(LEVELS.len())), window: None, gpu: None, t_start: now, t_last: now };
    event_loop.run_app(&mut runner).expect("run app");
}
