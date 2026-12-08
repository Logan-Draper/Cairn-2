//! Menu, play and win flow, independent of the window system so it can be
//! driven by tests and by the screenshot tool.

use crate::board;
use crate::draw::*;
use crate::engine::Pos;
use crate::game::Game;
use crate::levels::LEVELS;
use crate::progress::Progress;
use crate::ui;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Menu,
    Play,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Input {
    Dir(Pos),
    Confirm,
    Back,
    Undo,
    Restart,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    None,
    Quit,
}

pub struct App {
    pub screen: Screen,
    pub game: Game,
    pub vis: board::Visuals,
    pub progress: Progress,
    pub menu_sel: usize,
    recorded: bool,
    improved: bool,
}

const MENU_COLS: usize = 5;

impl App {
    pub fn new(progress: Progress) -> App {
        let game = Game::new(0);
        let vis = board::Visuals::new(&game);
        App { screen: Screen::Menu, game, vis, progress, menu_sel: 0, recorded: false, improved: false }
    }

    pub fn start_level(&mut self, idx: usize) {
        self.game = Game::new(idx);
        self.vis.reset(&self.game);
        self.screen = Screen::Play;
        self.recorded = false;
        self.improved = false;
        self.menu_sel = self.game.idx;
    }

    fn record_win(&mut self) {
        if self.game.won() && !self.recorded {
            self.recorded = true;
            let ms = self.game.elapsed().as_millis() as u64;
            self.improved = self.progress.record(self.game.idx, self.game.moves(), ms);
        }
    }

    pub fn input(&mut self, input: Input) -> Action {
        match self.screen {
            Screen::Menu => match input {
                Input::Dir((dx, dy)) => {
                    let n = LEVELS.len();
                    let next = self.menu_sel as i32 + dx + dy * MENU_COLS as i32;
                    if (0..n as i32).contains(&next) {
                        self.menu_sel = next as usize;
                    }
                }
                Input::Confirm => self.start_level(self.menu_sel),
                Input::Back => return Action::Quit,
                _ => {}
            },
            Screen::Play => match input {
                Input::Dir(d) => {
                    if let Some(events) = self.game.try_move(d) {
                        self.vis.on_events(&self.game, &events);
                        self.record_win();
                    }
                }
                Input::Undo => {
                    if self.game.undo() {
                        self.vis.reset(&self.game);
                    }
                }
                Input::Restart => {
                    let idx = self.game.idx;
                    self.start_level(idx);
                }
                Input::Confirm => {
                    if self.game.won() {
                        if self.game.is_last_level() {
                            self.screen = Screen::Menu;
                        } else {
                            let next = self.game.idx + 1;
                            self.start_level(next);
                        }
                    }
                }
                Input::Back => {
                    self.menu_sel = self.game.idx;
                    self.screen = Screen::Menu;
                }
            },
        }
        Action::None
    }

    pub fn update(&mut self, dt: f32) {
        if self.screen == Screen::Play {
            self.vis.update(&self.game, dt);
        }
    }

    pub fn frame(&self, screen: [f32; 2], time: f32) -> Frame {
        let mut b = Batch::new();
        // A soft pool of light behind everything.
        b.lit = false;
        b.glow(screen[0] * 0.5, screen[1] * 0.46, screen[0].max(screen[1]) * 0.75, alpha(hex(0x22303f), 0.85));

        let mut light = [0.0; 4];
        match self.screen {
            Screen::Menu => ui::menu(&mut b, self.menu_sel, &self.progress, screen, time),
            Screen::Play => {
                let lay = board::layout(&self.game.level, screen);
                b.lit = true;
                board::draw(&mut b, &self.game, &self.vis, &lay, time);
                light = board::lamp(&self.vis, &lay);
                b.lit = false;
                ui::hud(&mut b, &self.game, screen);
                if self.game.won() {
                    ui::win_panel(&mut b, &self.game, &self.progress, self.improved, screen, time);
                }
            }
        }
        Frame { verts: b.verts, globals: Globals { screen, time, _pad: 0.0, light } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{solve, Level};

    fn app() -> App {
        App::new(Progress::empty(LEVELS.len()))
    }

    #[test]
    fn menu_selection_moves_within_the_grid_and_play_starts() {
        let mut a = app();
        a.input(Input::Dir((1, 0)));
        a.input(Input::Dir((0, 1)));
        assert_eq!(a.menu_sel, 6);
        a.input(Input::Dir((0, 1)));
        assert_eq!(a.menu_sel, 6, "no row below");
        a.input(Input::Confirm);
        assert_eq!((a.screen, a.game.idx), (Screen::Play, 6));
        assert_eq!(a.input(Input::Back), Action::None);
        assert_eq!(a.screen, Screen::Menu);
        assert_eq!(a.input(Input::Back), Action::Quit);
    }

    #[test]
    fn solving_every_level_through_the_app_records_progress_and_advances() {
        let mut a = app();
        a.input(Input::Confirm);
        for i in 0..LEVELS.len() {
            assert_eq!(a.game.idx, i);
            let level = Level::parse(&LEVELS[i]).unwrap();
            for d in solve(&level, 3_000_000).unwrap() {
                a.input(Input::Dir(d));
                a.update(0.016);
            }
            assert!(a.game.won(), "level {} not won", i + 1);
            assert!(a.progress.best[i].is_some());
            let f = a.frame([1000.0, 700.0], 1.0);
            assert!(!f.verts.is_empty());
            a.input(Input::Confirm);
        }
        assert_eq!(a.screen, Screen::Menu, "after the last level the game returns to the menu");
        assert!(a.progress.best.iter().all(|b| b.is_some()));
    }

    #[test]
    fn undo_and_restart_work_and_a_won_level_ignores_moves() {
        let mut a = app();
        a.input(Input::Confirm);
        a.input(Input::Dir((1, 0)));
        assert_eq!(a.game.moves(), 1);
        a.input(Input::Undo);
        assert_eq!(a.game.moves(), 0);
        a.input(Input::Dir((1, 0)));
        a.input(Input::Restart);
        assert_eq!(a.game.moves(), 0);
    }

    #[test]
    fn every_screen_builds_finite_geometry_inside_reasonable_bounds() {
        for size in [[1000.0, 700.0], [640.0, 480.0], [1920.0, 1080.0]] {
            let mut a = app();
            let f = a.frame(size, 0.5);
            check(&f, size);
            for i in 0..LEVELS.len() {
                a.start_level(i);
                let f = a.frame(size, 0.5);
                check(&f, size);
            }
        }
    }

    fn check(f: &Frame, size: [f32; 2]) {
        assert!(f.verts.len() % 6 == 0 && !f.verts.is_empty());
        for v in &f.verts {
            let all = v.pos.iter().chain(&v.local).chain(&v.color).chain(&v.half).chain(&v.prm);
            assert!(all.into_iter().all(|n| n.is_finite()));
            assert!(v.pos[0] > -size[0] && v.pos[0] < 2.0 * size[0] && v.pos[1] > -size[1] && v.pos[1] < 2.0 * size[1]);
        }
    }
}
