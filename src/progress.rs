//! Best results per level, kept in a small text file next to where the game
//! is run (or at `$CAIRN_SAVE`). Failing to read or write it is never fatal.

use std::path::PathBuf;

use crate::engine::LevelDef;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Best {
    pub moves: u32,
    pub millis: u64,
}

pub struct Progress {
    pub best: Vec<Option<Best>>,
    path: Option<PathBuf>,
}

impl Progress {
    /// Nothing recorded and nothing saved. For tests and screenshots.
    pub fn empty(levels: usize) -> Progress {
        Progress { best: vec![None; levels], path: None }
    }

    pub fn load(levels: usize) -> Progress {
        let path = std::env::var_os("CAIRN_SAVE").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("cairn_save.txt"));
        let mut p = Progress::empty(levels);
        if let Ok(text) = std::fs::read_to_string(&path) {
            p.best = Self::parse(&text, levels);
        }
        p.path = Some(path);
        p
    }

    /// One line per cleared level: `index moves millis`. Bad lines are skipped.
    pub fn parse(text: &str, levels: usize) -> Vec<Option<Best>> {
        let mut best = vec![None; levels];
        for line in text.lines() {
            let mut it = line.split_whitespace();
            let (Some(i), Some(m), Some(t)) = (it.next(), it.next(), it.next()) else { continue };
            let (Ok(i), Ok(moves), Ok(millis)) = (i.parse::<usize>(), m.parse::<u32>(), t.parse::<u64>()) else { continue };
            if i < levels {
                best[i] = Some(Best { moves, millis });
            }
        }
        best
    }

    pub fn to_text(&self) -> String {
        let mut s = String::new();
        for (i, b) in self.best.iter().enumerate() {
            if let Some(b) = b {
                s.push_str(&format!("{} {} {}\n", i, b.moves, b.millis));
            }
        }
        s
    }

    /// Record a clear. Fewest moves and fastest time are kept separately.
    /// Returns true if anything improved (including a first clear).
    pub fn record(&mut self, idx: usize, moves: u32, millis: u64) -> bool {
        let Some(slot) = self.best.get_mut(idx) else { return false };
        let improved = match slot {
            None => true,
            Some(b) => moves < b.moves || millis < b.millis,
        };
        if improved {
            *slot = Some(match *slot {
                None => Best { moves, millis },
                Some(b) => Best { moves: b.moves.min(moves), millis: b.millis.min(millis) },
            });
            self.save();
        }
        improved
    }

    fn save(&self) {
        if let Some(path) = &self.path {
            let _ = std::fs::write(path, self.to_text());
        }
    }

    /// Cleared, efficient (moves at par), fast (time under par).
    pub fn gems(&self, idx: usize, def: &LevelDef) -> [bool; 3] {
        match self.best.get(idx).copied().flatten() {
            None => [false; 3],
            Some(b) => [true, b.moves <= def.par_moves, (b.millis as f32) <= def.par_secs * 1000.0],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_ignores_junk() {
        let mut p = Progress::empty(3);
        assert!(p.record(1, 20, 5000));
        let text = p.to_text();
        assert_eq!(Progress::parse(&text, 3), p.best);
        let parsed = Progress::parse("garbage\n9 1 1\n0 4 100\n2 x 3\n", 3);
        assert_eq!(parsed, vec![Some(Best { moves: 4, millis: 100 }), None, None]);
    }

    #[test]
    fn keeps_the_best_of_each_and_reports_improvement() {
        let mut p = Progress::empty(1);
        assert!(p.record(0, 20, 9000));
        assert!(!p.record(0, 25, 9500), "worse on both");
        assert!(p.record(0, 18, 12000), "better moves");
        assert_eq!(p.best[0], Some(Best { moves: 18, millis: 9000 }));
    }

    #[test]
    fn gems_follow_par() {
        let def = &crate::levels::LEVELS[0];
        let mut p = Progress::empty(1);
        assert_eq!(p.gems(0, def), [false; 3]);
        p.record(0, def.par_moves + 3, (def.par_secs * 1000.0) as u64 - 1);
        assert_eq!(p.gems(0, def), [true, false, true]);
    }
}
