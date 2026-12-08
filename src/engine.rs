//! Pure game rules: no windowing, no GPU. Everything here is deterministic
//! and unit-tested, so new levels and new tile types never touch rendering.
//!
//! The world is a grid. The live tiles live in `State` (not in `Level`), so a
//! tile can change during play: keys are picked up, locks open, pits fill and
//! cracked floor falls away. `Level` only holds what never changes.

use std::collections::HashSet;
use std::fmt;

pub type Pos = (i32, i32);

/// Where a stone goes when it falls into a pit.
pub const GONE: Pos = (-1000, -1000);
/// Up, right, down, left. Belt tiles store an index into this table.
pub const DIRS: [Pos; 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

pub fn add(a: Pos, b: Pos) -> Pos {
    (a.0 + b.0, a.1 + b.1)
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Tile {
    Floor,
    Wall,
    /// Pressure plate on a channel (0 or 1). Only stones hold it down.
    Plate(u8),
    /// Open while every plate of its channel is held down.
    Door(u8),
    /// Open while the lever is pulled.
    Gate,
    Lever,
    Exit,
    /// Portals link two tiles that share the same digit.
    Portal(u8),
    /// Everything on it keeps sliding in the direction it entered.
    Ice,
    /// A hole. A stone pushed in fills it. The player cannot enter.
    Pit,
    /// A pit that has been filled. Walks like floor.
    Filled,
    /// Floor that falls away once the player steps off it.
    Cracked,
    /// Conveyor. Index into `DIRS`. Carries one tile at the end of every move.
    Belt(u8),
    Key,
    /// Opens (and uses up one key) when the player walks into it.
    Lock,
    /// Raised when `State::phase` equals the number, lowered otherwise.
    /// The phase flips after every move.
    Spike(u8),
}

/// A level as authored: a name, par values and rows of characters.
///
/// ```text
/// #  wall           .  floor          @  player start
/// R  stone          E  exit
/// B  plate (ch 0)   D  door (ch 0)    b  plate (ch 1)   d  door (ch 1)
/// L  lever (in a wall)                G  gate
/// 1-9 portal (each digit appears exactly twice)
/// ~  ice            O  pit            c  cracked floor
/// ^ > v <  conveyor belt              K  key            X  lock
/// S  spikes, up on even moves         s  spikes, up on odd moves
/// ```
pub struct LevelDef {
    pub name: &'static str,
    pub par_secs: f32,
    /// Fewest moves possible. A test checks this against the solver.
    pub par_moves: u32,
    pub hint: &'static str,
    pub map: &'static [&'static str],
}

pub struct Level {
    pub name: &'static str,
    pub par_secs: f32,
    pub par_moves: u32,
    pub hint: &'static str,
    pub width: i32,
    pub height: i32,
    tiles: Vec<Tile>,
    pub start: Pos,
    pub rocks: Vec<Pos>,
    plates: Vec<(Pos, u8)>,
    portals: Vec<(u8, Pos)>,
}

#[derive(Clone, Debug)]
pub struct State {
    pub player: Pos,
    /// A stone that fell into a pit stays in the list at `GONE`.
    pub rocks: Vec<Pos>,
    pub tiles: Vec<Tile>,
    pub lever: bool,
    pub keys: u8,
    /// 0 or 1, flips after every move. Drives the spikes.
    pub phase: u8,
    /// Last direction moved, used only to draw which way the player faces.
    pub face: Pos,
}

pub type Key = (Pos, Vec<Pos>, Vec<Tile>, bool, u8, u8);

impl State {
    pub fn rock_at(&self, p: Pos) -> Option<usize> {
        self.rocks.iter().position(|&r| r == p)
    }

    /// Identity of a state for solvers. Ignores facing, and ignores which
    /// stone is which, since stones are interchangeable.
    pub fn key(&self) -> Key {
        let mut rocks = self.rocks.clone();
        rocks.sort_unstable();
        (self.player, rocks, self.tiles.clone(), self.lever, self.keys, self.phase)
    }
}

/// Things that happened during a move, for effects. Rules never read these.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event {
    Pushed { rock: usize, dir: Pos },
    Portal { from: Pos, to: Pos },
    Lever { on: bool },
    KeyTaken(Pos),
    LockOpened(Pos),
    RockFell { rock: usize, at: Pos },
    Crumbled(Pos),
}

impl Level {
    pub fn parse(def: &LevelDef) -> Result<Level, String> {
        let name = def.name;
        let height = def.map.len() as i32;
        let width = def.map.iter().map(|r| r.chars().count()).max().unwrap_or(0) as i32;
        if width == 0 || height == 0 {
            return Err(format!("level '{name}' is empty"));
        }
        let mut tiles = Vec::with_capacity((width * height) as usize);
        let mut start = None;
        let mut rocks = Vec::new();
        let mut plates = Vec::new();
        let mut portals: Vec<(u8, Pos)> = Vec::new();
        let mut exits = 0;
        let mut doors = [0usize; 2];

        for (y, row) in def.map.iter().enumerate() {
            let chars: Vec<char> = row.chars().collect();
            for x in 0..width as usize {
                // Short rows are padded with wall.
                let c = chars.get(x).copied().unwrap_or('#');
                let pos = (x as i32, y as i32);
                let tile = match c {
                    '#' => Tile::Wall,
                    '.' | ' ' => Tile::Floor,
                    '@' => {
                        if start.replace(pos).is_some() {
                            return Err(format!("level '{name}' has more than one '@' start"));
                        }
                        Tile::Floor
                    }
                    'R' => {
                        rocks.push(pos);
                        Tile::Floor
                    }
                    'B' | 'b' => {
                        let ch = (c == 'b') as u8;
                        plates.push((pos, ch));
                        Tile::Plate(ch)
                    }
                    'D' | 'd' => {
                        let ch = (c == 'd') as u8;
                        doors[ch as usize] += 1;
                        Tile::Door(ch)
                    }
                    'G' => Tile::Gate,
                    'L' => Tile::Lever,
                    'E' => {
                        exits += 1;
                        Tile::Exit
                    }
                    '~' => Tile::Ice,
                    'O' => Tile::Pit,
                    'c' => Tile::Cracked,
                    '^' => Tile::Belt(0),
                    '>' => Tile::Belt(1),
                    'v' => Tile::Belt(2),
                    '<' => Tile::Belt(3),
                    'K' => Tile::Key,
                    'X' => Tile::Lock,
                    'S' => Tile::Spike(0),
                    's' => Tile::Spike(1),
                    '1'..='9' => {
                        let id = c as u8 - b'0';
                        portals.push((id, pos));
                        Tile::Portal(id)
                    }
                    other => {
                        return Err(format!(
                            "level '{name}': unknown character {other:?} at column {x}, row {y}"
                        ))
                    }
                };
                tiles.push(tile);
            }
        }

        let start = start.ok_or_else(|| format!("level '{name}' has no '@' start"))?;
        if exits == 0 {
            return Err(format!("level '{name}' has no 'E' exit"));
        }
        for id in 1..=9u8 {
            let n = portals.iter().filter(|(pid, _)| *pid == id).count();
            if n != 0 && n != 2 {
                return Err(format!("level '{name}': portal {id} appears {n} time(s), expected exactly 2"));
            }
        }
        for ch in 0..2u8 {
            if doors[ch as usize] > 0 && !plates.iter().any(|&(_, c)| c == ch) {
                let (door, plate) = if ch == 0 { ('D', 'B') } else { ('d', 'b') };
                return Err(format!("level '{name}': door '{door}' has no plate '{plate}'"));
            }
        }

        Ok(Level {
            name: def.name,
            par_secs: def.par_secs,
            par_moves: def.par_moves,
            hint: def.hint,
            width,
            height,
            tiles,
            start,
            rocks,
            plates,
            portals,
        })
    }

    pub fn initial_state(&self) -> State {
        State {
            player: self.start,
            rocks: self.rocks.clone(),
            tiles: self.tiles.clone(),
            lever: false,
            keys: 0,
            phase: 0,
            face: (0, 1),
        }
    }

    fn idx(&self, p: Pos) -> Option<usize> {
        if p.0 < 0 || p.1 < 0 || p.0 >= self.width || p.1 >= self.height {
            None
        } else {
            Some((p.1 * self.width + p.0) as usize)
        }
    }

    /// The tile as authored, before any play. Out of bounds counts as wall.
    pub fn tile0(&self, p: Pos) -> Tile {
        self.idx(p).map_or(Tile::Wall, |i| self.tiles[i])
    }

    /// The live tile. Out of bounds counts as wall.
    pub fn tile(&self, s: &State, p: Pos) -> Tile {
        self.idx(p).map_or(Tile::Wall, |i| s.tiles[i])
    }

    fn set_tile(&self, s: &mut State, p: Pos, t: Tile) {
        if let Some(i) = self.idx(p) {
            s.tiles[i] = t;
        }
    }

    pub fn door_open(&self, s: &State, ch: u8) -> bool {
        let mut any = false;
        for &(p, c) in &self.plates {
            if c == ch {
                any = true;
                if s.rock_at(p).is_none() {
                    return false;
                }
            }
        }
        any
    }

    pub fn is_won(&self, s: &State) -> bool {
        self.tile(s, s.player) == Tile::Exit
    }

    fn player_can_enter(&self, s: &State, p: Pos) -> bool {
        match self.tile(s, p) {
            Tile::Wall | Tile::Lever | Tile::Lock | Tile::Pit => false,
            Tile::Door(ch) => self.door_open(s, ch),
            Tile::Gate => s.lever,
            Tile::Spike(k) => s.phase != k,
            _ => true,
        }
    }

    fn rock_can_enter(&self, s: &State, p: Pos) -> bool {
        match self.tile(s, p) {
            Tile::Floor | Tile::Filled | Tile::Plate(_) | Tile::Ice | Tile::Pit | Tile::Belt(_) | Tile::Cracked => true,
            Tile::Spike(k) => s.phase != k,
            _ => false,
        }
    }

    /// A stone has just arrived on `to`. Pits swallow it, ice keeps it going.
    fn settle_rock(&self, n: &mut State, i: usize, mut to: Pos, d: Pos, ev: &mut Vec<Event>) {
        n.rocks[i] = to;
        loop {
            match self.tile(n, to) {
                Tile::Pit => {
                    n.rocks[i] = GONE;
                    self.set_tile(n, to, Tile::Filled);
                    ev.push(Event::RockFell { rock: i, at: to });
                    return;
                }
                Tile::Ice => {
                    let nx = add(to, d);
                    if self.rock_can_enter(n, nx) && n.rock_at(nx).is_none() && nx != n.player {
                        to = nx;
                        n.rocks[i] = to;
                    } else {
                        return;
                    }
                }
                _ => return,
            }
        }
    }

    fn push_rock(&self, n: &mut State, i: usize, d: Pos, ev: &mut Vec<Event>) -> bool {
        let to = add(n.rocks[i], d);
        if !self.rock_can_enter(n, to) || n.rock_at(to).is_some() {
            return false;
        }
        ev.push(Event::Pushed { rock: i, dir: d });
        self.settle_rock(n, i, to, d, ev);
        true
    }

    /// Effects of standing on the tile the player just reached.
    /// Returns true if the player was teleported.
    fn touch(&self, n: &mut State, ev: &mut Vec<Event>) -> bool {
        let p = n.player;
        match self.tile(n, p) {
            Tile::Key => {
                n.keys += 1;
                self.set_tile(n, p, Tile::Floor);
                ev.push(Event::KeyTaken(p));
                false
            }
            Tile::Portal(id) => {
                if let Some(&(_, to)) = self.portals.iter().find(|&&(i, q)| i == id && q != p) {
                    ev.push(Event::Portal { from: p, to });
                    n.player = to;
                    true
                } else {
                    false
                }
            }
            _ => false,
        }
    }

    /// The player has just moved onto a new tile heading `d`.
    fn arrive(&self, n: &mut State, d: Pos, ev: &mut Vec<Event>) {
        if self.touch(n, ev) {
            return;
        }
        // Ice carries the player on until something stops them. Sliding never
        // pushes a stone and never works a lever or a lock.
        while self.tile(n, n.player) == Tile::Ice {
            let nx = add(n.player, d);
            if !self.player_can_enter(n, nx) || n.rock_at(nx).is_some() {
                break;
            }
            n.player = nx;
            if self.touch(n, ev) {
                break;
            }
        }
    }

    /// Runs after every successful move: spikes flip, belts carry.
    fn end_turn(&self, n: &mut State, ev: &mut Vec<Event>) {
        n.phase ^= 1;

        let mut moved = vec![false; n.rocks.len()];
        let mut player_moved = false;
        // Several passes, so a stone leaving a tile lets the one behind it follow.
        loop {
            let mut progress = false;
            for i in 0..n.rocks.len() {
                if moved[i] || n.rocks[i] == GONE {
                    continue;
                }
                if let Tile::Belt(k) = self.tile(n, n.rocks[i]) {
                    let d = DIRS[k as usize];
                    let to = add(n.rocks[i], d);
                    if self.rock_can_enter(n, to) && n.rock_at(to).is_none() && to != n.player {
                        self.settle_rock(n, i, to, d, ev);
                        moved[i] = true;
                        progress = true;
                    }
                }
            }
            if !player_moved {
                if let Tile::Belt(k) = self.tile(n, n.player) {
                    let d = DIRS[k as usize];
                    let to = add(n.player, d);
                    if self.player_can_enter(n, to) && n.rock_at(to).is_none() {
                        n.player = to;
                        self.arrive(n, d, ev);
                        player_moved = true;
                        progress = true;
                    }
                }
            }
            if !progress {
                break;
            }
        }
    }

    /// Try to move one cell in direction `d`. Returns the new state, or
    /// `None` if the move is blocked. Walking into a lever pulls it and
    /// walking into a lock with a key opens it. Both use up a move.
    pub fn step(&self, s: &State, d: Pos) -> Option<(State, Vec<Event>)> {
        let next = add(s.player, d);
        let mut n = s.clone();
        let mut ev = Vec::new();
        n.face = d;

        match self.tile(s, next) {
            Tile::Lever => {
                n.lever = !n.lever;
                ev.push(Event::Lever { on: n.lever });
                self.end_turn(&mut n, &mut ev);
                return Some((n, ev));
            }
            Tile::Lock => {
                if s.keys == 0 {
                    return None;
                }
                n.keys -= 1;
                self.set_tile(&mut n, next, Tile::Floor);
                ev.push(Event::LockOpened(next));
                self.end_turn(&mut n, &mut ev);
                return Some((n, ev));
            }
            _ => {}
        }

        if !self.player_can_enter(s, next) {
            return None;
        }
        if let Some(i) = s.rock_at(next) {
            if !self.push_rock(&mut n, i, d, &mut ev) {
                return None;
            }
        }

        let from = s.player;
        n.player = next;
        if self.tile(s, from) == Tile::Cracked {
            self.set_tile(&mut n, from, Tile::Pit);
            ev.push(Event::Crumbled(from));
        }
        self.arrive(&mut n, d, &mut ev);
        self.end_turn(&mut n, &mut ev);
        Some((n, ev))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum SolveError {
    Unsolvable,
    TooLarge,
}

impl fmt::Display for SolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SolveError::Unsolvable => write!(f, "no way to reach the exit"),
            SolveError::TooLarge => write!(f, "search gave up (too many states)"),
        }
    }
}

/// Breadth-first search for the shortest list of moves that reaches the exit.
pub fn solve(level: &Level, max_states: usize) -> Result<Vec<Pos>, SolveError> {
    let s0 = level.initial_state();
    let mut seen: HashSet<Key> = HashSet::new();
    seen.insert(s0.key());
    let mut states = vec![s0];
    let mut parents: Vec<(u32, u8)> = vec![(u32::MAX, 0)];
    let mut head = 0;
    while head < states.len() {
        for (di, &d) in DIRS.iter().enumerate() {
            let Some((n, _)) = level.step(&states[head], d) else { continue };
            if !seen.insert(n.key()) {
                continue;
            }
            let won = level.is_won(&n);
            states.push(n);
            parents.push((head as u32, di as u8));
            if won {
                let mut path = Vec::new();
                let mut i = states.len() - 1;
                while parents[i].0 != u32::MAX {
                    path.push(DIRS[parents[i].1 as usize]);
                    i = parents[i].0 as usize;
                }
                path.reverse();
                return Ok(path);
            }
            if states.len() > max_states {
                return Err(SolveError::TooLarge);
            }
        }
        head += 1;
    }
    Err(SolveError::Unsolvable)
}

/// Moves as letters, for logs and the level checker.
pub fn path_string(path: &[Pos]) -> String {
    path.iter()
        .map(|&d| match d {
            (0, -1) => 'U',
            (1, 0) => 'R',
            (0, 1) => 'D',
            _ => 'L',
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::levels::LEVELS;

    const UP: Pos = (0, -1);
    const LEFT: Pos = (-1, 0);
    const RIGHT: Pos = (1, 0);

    fn lvl(map: &'static [&'static str]) -> Level {
        // Test maps need a start and an exit only when parsed; add them if missing.
        Level::parse(&LevelDef { name: "t", par_secs: 1.0, par_moves: 0, hint: "", map }).unwrap()
    }

    fn walk(l: &Level, mut s: State, dirs: &[Pos]) -> State {
        for &d in dirs {
            s = l.step(&s, d).unwrap_or_else(|| panic!("move {d:?} was blocked")).0;
        }
        s
    }

    #[test]
    fn every_shipped_level_is_solvable_and_par_is_exact() {
        let mut problems = Vec::new();
        for def in LEVELS {
            let l = Level::parse(def).unwrap_or_else(|e| panic!("{e}"));
            match solve(&l, 3_000_000) {
                Ok(path) => {
                    println!("{:<18} par_moves: {:<3} {}", def.name, path.len(), path_string(&path));
                    if path.len() as u32 != def.par_moves {
                        problems.push(format!("{}: par_moves is {} but the best is {}", def.name, def.par_moves, path.len()));
                    }
                }
                Err(e) => problems.push(format!("{}: {e}", def.name)),
            }
        }
        assert!(problems.is_empty(), "\n{}", problems.join("\n"));
    }

    #[test]
    fn walls_block_and_stones_push() {
        let l = lvl(&["#####", "#@R.#", "#####E"]);
        let s = l.initial_state();
        assert!(l.step(&s, UP).is_none());
        let (s2, ev) = l.step(&s, RIGHT).unwrap();
        assert_eq!(s2.rocks, vec![(3, 1)]);
        assert!(matches!(ev[0], Event::Pushed { rock: 0, dir: RIGHT }));
        assert!(l.step(&s2, RIGHT).is_none(), "stone is against the wall");
    }

    #[test]
    fn stones_cannot_stack() {
        let l = lvl(&["######", "#@RR.#", "######E"]);
        assert!(l.step(&l.initial_state(), RIGHT).is_none());
    }

    #[test]
    fn plates_and_channels_are_independent() {
        let l = lvl(&["#", "#@R.B.bDd#E"]);
        let s = walk(&l, l.initial_state(), &[RIGHT, RIGHT]);
        assert!(l.door_open(&s, 0));
        assert!(!l.door_open(&s, 1));
        let s = walk(&l, s, &[RIGHT]);
        assert!(!l.door_open(&s, 0), "pushing the stone off closes the door");
        // Walking over a plate does not hold it down.
        let l2 = lvl(&["#", "#@B.D#E"]);
        let s2 = walk(&l2, l2.initial_state(), &[RIGHT]);
        assert!(!l2.door_open(&s2, 0));
    }

    #[test]
    fn lever_toggles_gate() {
        let l = lvl(&["#L###", "#@G.#", "#####E"]);
        let s = l.initial_state();
        assert!(l.step(&s, RIGHT).is_none(), "gate starts closed");
        let (s, ev) = l.step(&s, UP).unwrap();
        assert_eq!(ev, vec![Event::Lever { on: true }]);
        assert_eq!(s.player, (1, 1), "pulling a lever does not move the player");
        assert!(l.step(&s, RIGHT).is_some(), "gate opens");
        let (s, _) = l.step(&s, UP).unwrap();
        assert!(l.step(&s, RIGHT).is_none(), "pulling again closes it");
    }

    #[test]
    fn portals_link_matching_digits() {
        let l = lvl(&["#######", "#@1#.1#E"]);
        let (s, ev) = l.step(&l.initial_state(), RIGHT).unwrap();
        assert_eq!(s.player, (5, 1));
        assert!(matches!(ev.last(), Some(Event::Portal { to: (5, 1), .. })));
    }

    #[test]
    fn ice_slides_the_player_until_something_stops_them() {
        let l = lvl(&["#######", "#@.~~.#", "#######E"]);
        let s = walk(&l, l.initial_state(), &[RIGHT]);
        assert_eq!(s.player, (2, 1));
        let s = walk(&l, s, &[RIGHT]);
        assert_eq!(s.player, (5, 1), "slides across both ice tiles and stops on floor");

        let l = lvl(&["#####", "#@~~#", "#####E"]);
        let s = walk(&l, l.initial_state(), &[RIGHT]);
        assert_eq!(s.player, (3, 1), "stops at the wall");

        let l = lvl(&["######", "#@~~R#", "######E"]);
        let s = walk(&l, l.initial_state(), &[RIGHT]);
        assert_eq!(s.player, (3, 1), "sliding does not push a stone");
    }

    #[test]
    fn ice_slides_stones() {
        let l = lvl(&["#######", "#@R~~.#", "#######E"]);
        let s = walk(&l, l.initial_state(), &[RIGHT]);
        assert_eq!(s.rocks, vec![(5, 1)]);
        assert_eq!(s.player, (2, 1));
    }

    #[test]
    fn stones_fill_pits_and_the_player_cannot_cross_open_ones() {
        let l = lvl(&["#####", "#@O.#", "#####E"]);
        assert!(l.step(&l.initial_state(), RIGHT).is_none());

        let l = lvl(&["#######", "#@R.O.#", "#######E"]);
        let s = walk(&l, l.initial_state(), &[RIGHT, RIGHT]);
        assert_eq!(s.rocks, vec![GONE]);
        assert_eq!(l.tile(&s, (4, 1)), Tile::Filled);
        let s = walk(&l, s, &[RIGHT, RIGHT]);
        assert_eq!(s.player, (5, 1));
    }

    #[test]
    fn belts_carry_stones_and_the_player_one_tile_per_move() {
        let l = lvl(&["#######", "#@R>>.#", "#######E"]);
        let s = walk(&l, l.initial_state(), &[RIGHT]);
        assert_eq!(s.rocks, vec![(4, 1)], "pushed onto the belt, then carried");
        let s = walk(&l, s, &[RIGHT]);
        assert_eq!(s.rocks, vec![(5, 1)]);
        assert_eq!(s.player, (4, 1), "player stepped on the belt and was carried too");

        let l = lvl(&["######", "#@>>.#", "######E"]);
        let s = walk(&l, l.initial_state(), &[RIGHT]);
        assert_eq!(s.player, (3, 1));
    }

    #[test]
    fn keys_open_locks_one_for_one() {
        let l = lvl(&["#######", "#@K.X.#", "#######E"]);
        let s = walk(&l, l.initial_state(), &[RIGHT]);
        assert_eq!(s.keys, 1);
        assert_eq!(l.tile(&s, (2, 1)), Tile::Floor);
        let s = walk(&l, s, &[RIGHT]);
        let (s, ev) = l.step(&s, RIGHT).unwrap();
        assert_eq!(ev, vec![Event::LockOpened((4, 1))]);
        assert_eq!((s.keys, s.player), (0, (3, 1)), "opening does not move the player");
        assert!(l.step(&s, RIGHT).is_some());

        let l = lvl(&["#####", "#@.X#", "#####E"]);
        let s = walk(&l, l.initial_state(), &[RIGHT]);
        assert!(l.step(&s, RIGHT).is_none(), "no key, no entry");
    }

    #[test]
    fn spikes_follow_the_phase_and_a_lever_pull_shifts_it() {
        let l = lvl(&["#####", "#@sS.#", "#####E"]);
        let s = walk(&l, l.initial_state(), &[RIGHT, RIGHT, RIGHT]);
        assert_eq!(s.player, (4, 1), "alternating spikes can be walked in step");

        let l = lvl(&["#####", "#@S.#", "#####E"]);
        assert!(l.step(&l.initial_state(), RIGHT).is_none(), "raised at phase 0");

        let l = lvl(&["#L###", "#@S.#", "#####E"]);
        let s = walk(&l, l.initial_state(), &[UP]);
        assert_eq!(s.phase, 1);
        assert!(l.step(&s, RIGHT).is_some(), "the lever pull cost a move, so they are down");
    }

    #[test]
    fn cracked_floor_falls_after_you_leave() {
        let l = lvl(&["#####", "#@c.#", "#####E"]);
        let s = walk(&l, l.initial_state(), &[RIGHT, RIGHT]);
        assert_eq!(l.tile(&s, (2, 1)), Tile::Pit);
        assert!(l.step(&s, LEFT).is_none());
    }

    #[test]
    fn bad_levels_report_clear_errors() {
        let bad = |map: &'static [&'static str]| {
            Level::parse(&LevelDef { name: "bad", par_secs: 1.0, par_moves: 0, hint: "", map }).err().unwrap()
        };
        assert!(bad(&["###", "#.#E"]).contains("no '@'"));
        assert!(bad(&["####", "#@x#E"]).contains("unknown character"));
        assert!(bad(&["#####", "#@1.#E"]).contains("portal 1"));
        assert!(bad(&["####", "#@.#"]).contains("no 'E'"));
        assert!(bad(&["#####", "#@D.E"]).contains("no plate"));
        assert!(bad(&["#####", "#@@.E"]).contains("more than one"));
    }

    #[test]
    fn solver_rejects_impossible_levels() {
        let l = lvl(&["#####", "#@#.E", "#####"]);
        assert_eq!(solve(&l, 1000), Err(SolveError::Unsolvable));
    }
}
