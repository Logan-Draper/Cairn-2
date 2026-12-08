//! One level being played: undo history, timer, win detection.

use std::time::{Duration, Instant};

use crate::engine::{Event, Level, Pos, State};
use crate::levels::LEVELS;

pub struct Game {
    pub idx: usize,
    pub level: Level,
    pub state: State,
    history: Vec<State>,
    started: Option<Instant>,
    finished: Option<Duration>,
}

impl Game {
    pub fn new(idx: usize) -> Self {
        let idx = idx.min(LEVELS.len() - 1);
        let level = Level::parse(&LEVELS[idx]).expect("invalid level data");
        let state = level.initial_state();
        Game { idx, level, state, history: Vec::new(), started: None, finished: None }
    }

    pub fn is_last_level(&self) -> bool {
        self.idx + 1 == LEVELS.len()
    }

    pub fn try_move(&mut self, d: Pos) -> Option<Vec<Event>> {
        if self.won() {
            return None;
        }
        let (next, events) = self.level.step(&self.state, d)?;
        let now = Instant::now();
        let started = *self.started.get_or_insert(now);
        self.history.push(std::mem::replace(&mut self.state, next));
        if self.level.is_won(&self.state) {
            self.finished = Some(now - started);
        }
        Some(events)
    }

    pub fn undo(&mut self) -> bool {
        if self.won() {
            return false;
        }
        match self.history.pop() {
            Some(prev) => {
                self.state = prev;
                true
            }
            None => false,
        }
    }

    pub fn won(&self) -> bool {
        self.finished.is_some()
    }

    pub fn moves(&self) -> u32 {
        self.history.len() as u32
    }

    pub fn elapsed(&self) -> Duration {
        match (self.finished, self.started) {
            (Some(t), _) => t,
            (None, Some(s)) => s.elapsed(),
            _ => Duration::ZERO,
        }
    }

    pub fn over_par_time(&self) -> bool {
        self.elapsed().as_secs_f32() > self.level.par_secs
    }
}

pub fn fmt_time(d: Duration) -> String {
    let s = d.as_secs_f32();
    format!("{}:{:04.1}", (s / 60.0) as u32, s % 60.0)
}

pub fn fmt_secs(secs: f32) -> String {
    fmt_time(Duration::from_secs_f32(secs))
}
