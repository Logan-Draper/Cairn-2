# Cairn

A small top-down grid puzzle engine in Rust, drawn with wgpu. Ten levels
introduce one mechanic at a time and then combine them. Levels are plain
text, so adding one means adding one entry to `src/levels.rs`.

## Run

```
cargo run --release
```

Needs a GPU with Vulkan, Metal or DX12 (wgpu picks the backend). Results are
saved to `cairn_save.txt` in the folder you run from, or to `$CAIRN_SAVE`.

## Controls

| Key | Action |
| --- | --- |
| Arrow keys / WASD | Move. Walk into a stone to push it, into a lever to pull it, into a lock to open it |
| Z or U | Undo (hold to keep undoing) |
| R | Restart level |
| Enter / Space | Play the selected level, or continue after a level clear |
| Esc | Back to the menu, then quit |

The menu shows each level with a map preview and three gems: cleared, moves at
par, time under par. Every level is unlocked from the start.

## The mechanics

| Tile | Behaviour |
| --- | --- |
| Stone | Pushed one tile at a time. Never pushed into a wall, another stone or the player |
| Plate and door | A door opens while every plate of its colour has a stone on it. Two colours exist |
| Lever and gate | Walking into the lever toggles every gate. This costs a move |
| Portal | Linked by matching digits |
| Ice | Anything that enters keeps sliding the same way until it is blocked. Stones slide too. A sliding player never pushes a stone |
| Pit | A stone pushed in fills it for good. The player cannot cross an open pit |
| Conveyor | At the end of every move it carries each stone and the player one tile |
| Key and lock | A key is picked up by walking over it. A lock uses up one key |
| Spikes | Raised on even or odd moves. You cannot step onto raised spikes. Walking keeps you in step, so a lever pull or a slide across ice is how you change step |
| Cracked floor | Falls into a pit after you step off it |

## Tools

```
cairn --check                     solve every level, print the fewest moves and one solution
cairn --shot menu out.png         render a screenshot offscreen (no window needed)
cairn --shot 7 out.png --moves RRDD --size 1280x800
cairn --shot 4 out.png --solve    show the level-clear card
```

`--check` and `cargo test` run a breadth-first solver over every level. A level
that cannot be finished, or whose `par_moves` is not the true minimum, fails the
build and the message prints the real number.

## Layout

| File | Job |
| --- | --- |
| `src/engine.rs` | Rules, parsing, solver. No graphics. Live tiles belong to `State`, so tiles can change during play |
| `src/levels.rs` | The levels. The only file a level designer edits |
| `src/game.rs` | One level being played: undo history and timer |
| `src/progress.rs` | Best results and gems, saved to a text file |
| `src/app.rs` | Menu, play and level-clear flow. No window code, so tests drive it directly |
| `src/board.rs` | Draws the board and animates it: smoothing, particles, tile art |
| `src/ui.rs` | HUD, level-clear card and menu |
| `src/font.rs` | 5x7 pixel font drawn from quads |
| `src/draw.rs` | Shape batching. One quad per shape |
| `src/shader.wgsl` | Signed-distance shapes (rounded boxes, outlines, soft shadows, triangles, glow) and the lamp light |
| `src/gpu.rs` | wgpu setup, window presentation, offscreen PNG rendering |
| `src/main.rs` | winit window, input mapping, command line |

## Adding a level

```rust
LevelDef {
    name: "My Level",
    par_secs: 60.0,
    par_moves: 0,            // run cargo test, it prints the true number
    hint: "Shown at the bottom of the screen.",
    map: &[
        "#######",
        "#@.R.B#",
        "#####D#",
        "#####E#",
        "#######",
    ],
},
```

| Char | Meaning | Char | Meaning |
| --- | --- | --- | --- |
| `#` | wall | `~` | ice |
| `.` | floor | `O` | pit |
| `@` | player start | `c` | cracked floor |
| `R` | stone | `^ > v <` | conveyor belt |
| `E` | exit | `K` | key |
| `B` `D` | plate and door, teal | `X` | lock |
| `b` `d` | plate and door, pink | `S` | spikes, up on even moves |
| `L` | lever (put it in a wall) | `s` | spikes, up on odd moves |
| `G` | gate | `1`-`9` | portal, each digit exactly twice |

Bad maps (unknown character, no start, no exit, a portal with one end, a door
with no plate) are rejected at startup with the level name and position.

## Adding a new tile type

1. Add a variant to `Tile` and a character in `Level::parse` (`engine.rs`).
2. Give it a rule in `player_can_enter`, `rock_can_enter` or `end_turn`.
3. Draw it in `tile()` in `board.rs`, and give it a colour in `mini_color()` in `ui.rs`.

The shader, renderer and menu need no changes.

## Notes

- Built against wgpu 30 and winit 0.30.
- Colours are written as ordinary sRGB values. The vertex shader converts them
  to linear for the sRGB surface.
- No sound yet. It would need an audio crate, which brings system libraries
  with it, so it was left out.
