# Effects library Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Kickline plays lighting effects from small files, which users get from an online library without updating the app.

**Architecture:** `lumen-core` gains an `fx` module: a formula compiler, the effect file format and a registry of loaded effects. A new `Generator::Library` variant plays them on the canvas and along strips. `lumen-app` loads the folder, downloads approved files and draws the library. A separate public repo holds the files and its list.

**Tech Stack:** Rust 2021, serde/serde_json, egui (eframe 0.37). New in `lumen-app` only: `ureq` (HTTPS) and `sha2`.

**Spec:** `docs/superpowers/specs/2026-12-23-effects-library-design.md` (project doc `claude/effects-library-design.md`)

**Mockups:** https://claude.ai/artifact/W7ZZcV668BFKDxHb1g2Lgz (screens 1, 2A, 2B, 3, 4, 5a, 5b, 5c). Layout for screen 2: **2A**, picked by Phil on 23 Dec 2026; ignore 2B. Where a mockup's words differ from this plan, the plan wins: the library says "Nothing is added until you press Get", because opening it does fetch the small previews.

**Base:** branch `effects-library`, from `main` at v0.14.0 (`fa9e8b5`). Task 6 (Auto) waits until the song-part work has been tried on Phil's rig, since both change `director.rs`; everything else goes ahead (Phil, 23 Dec). Commit both documents as the branch's first commit.

## Global Constraints

- `lumen-core` stays free of file, network and window code. It gets no new dependency.
- Vet `ureq` and `sha2` (supermatt:dependency-vetting) before adding them.
- One engine tick under 5 ms on the example stage, release build.
- `Generator` is saved by variant name: add variants, never rename or remove one. Existing shows must open unchanged.
- With no library effect ticked, Auto's choices are identical to before.
- Nothing is fetched while `director.show_mode` is on. An effect is added, changed or removed only on a button press.
- British spelling, plain words on screen.
- "Code but don't build": push the branch only. No merge, version bump or Mac build until Phil says so.

## Review Focus

- A file with a NaN, divide by zero or huge number in its formulas: those pixels are dark, neighbours unaffected (Task 1).
- The effect in use is updated, removed or replaced while playing: the lights carry on, no panic (Task 3).
- The connection drops halfway, or a venue's login page is returned instead of the list: "Can't reach the library", nothing on disk changes (Task 8).
- Two files with the same id (a dropped copy and a library one): the library one wins and the other is named in the message (Task 4).
- A flashing effect not marked as a strobe while flash-safe is on: the checker refuses it, and a dropped file is treated as a strobe whatever it says (Task 7).

## Files

| File | Job |
|---|---|
| `crates/lumen-core/src/fx/mod.rs` | exports |
| `crates/lumen-core/src/fx/formula.rs` | text formula → steps → numbers |
| `crates/lumen-core/src/fx/file.rs` | the `.kickfx` format, reading and checking it |
| `crates/lumen-core/src/fx/registry.rs` | loaded effects, and those switched off |
| `crates/lumen-core/src/fx/clip.rs` | `LibraryClip`: draws on canvas and strips |
| `crates/lumen-core/src/fx/check.rs` | decides whether an effect is good enough to list |
| `crates/lumen-app/src/bin/fxcheck.rs` | runs the checks on a folder, writes the library's list |
| `crates/lumen-app/src/fx_folder.rs` | loads and imports from `Documents/Kickline/Effects` |
| `crates/lumen-app/src/fx_library.rs` | the list, downloads, updates (no drawing) |
| `crates/lumen-app/src/fx_library_ui.rs` | the library screen |
| Modify | `generator.rs`, `composition.rs`, `scenes.rs`, `playbook.rs`, `director.rs` (core); `clips.rs`, `auto.rs`, `engine.rs`, `paths.rs`, `main.rs`, `fixture_editor.rs`'s drop handling, `diagnostics.rs` (app) |

## The effect file

`ripples.kickfx`, JSON, at most 64 KB:

```json
{
  "format": 1,
  "id": "ripples",
  "version": 1,
  "name": "Ripples",
  "about": "Rings leave the middle on every beat",
  "made_by": "Kickline",
  "licence": "CC0-1.0",
  "kind": "canvas",
  "role": "motion",
  "energy": [0.4, 1.0],
  "suits": ["groove", "drop"],
  "shapes": ["panel", "loop"],
  "strobe": false,
  "settings": [{ "id": "rings", "name": "Rings", "min": 1, "max": 6, "default": 3 }],
  "let": [["d", "len(u - 0.5, v - 0.5)"]],
  "brightness": "smooth(0.6, 1, sin((d * rings - beat) * 2 * pi)) * (1 - d)",
  "colour": { "palette": "d" }
}
```

- `kind`: `canvas` or `strip`. `role`: `wash`, `motion`, `accent`. `suits`: `groove`, `melodic`, `build-up`, `pause`, `drop`. `shapes`: `panel`, `line`, `loop`, `spot`; mixed groups always accept.
- `colour`: left out = the clip's own colour; `{"palette": f}` = 0..1 across the four palette colours, wrapping; `{"hue": f}` = 0..1 round the rainbow.
- Inputs: `beat` (wrapped at 4096), `kick snare hats sub bass lowmid highmid high` (0..1), `kicks snares hatcount` (hits so far, wrapped at 4096), `pi`, each setting, each earlier `let`. Canvas adds `u v`. Strip adds `x y strip strips pixel pixels`.
- Functions: `sin cos abs floor fract sqrt exp min max clamp mix step smooth pow atan2 len mod rand noise if`; operators `+ - * / < > <= >=` and brackets. Comparisons give 1 or 0. `rand(a, b)` and `noise(x, y)` use the repeatable `hash` from `generator.rs`.
- Limits: 256 steps for canvas, 128 for strip (all formulas together), stack 16, 16 `let`s, 8 settings. `id` matches `[a-z0-9-]{1,40}`. A `format` above 1 is refused with "Needs a newer Kickline".

---

### Task 1: Formulas

**Files:** Create `fx/mod.rs`, `fx/formula.rs`; modify `lib.rs`. Tests inline, as in the rest of the crate.

**Interfaces — Produces:**
```rust
pub struct Program { /* steps, number of inputs */ }
pub const BLOCK: usize = 64;
/// `lets` in order, then `outputs`; `names` are the inputs, in slot order.
pub fn compile(names: &[&str], lets: &[(String, String)], outputs: &[&str]) -> Result<Program, String>;
impl Program {
    pub fn steps(&self) -> usize;
    /// One pixel. `inputs` in `names` order; writes one number per output.
    pub fn run(&self, inputs: &[f32], out: &mut [f32]);
    /// `BLOCK` pixels at once: the canvas path (about 2.5 times as fast).
    pub fn run_block(&self, inputs: &[[f32; BLOCK]], out: &mut [[f32; BLOCK]]);
}
```

- [ ] **Step 1: Write the failing tests**
```rust
#[test] fn sums_follow_the_usual_order() { assert_eq!(eval("1 + 2 * 3 - 4 / 2"), 5.0); assert_eq!(eval("-(1 + 2) * 2"), -6.0); }
#[test] fn if_and_comparisons() { assert_eq!(eval("if(2 > 1, 7, 9)"), 7.0); assert_eq!(eval("3 <= 2"), 0.0); }
#[test] fn impossible_sums_are_zero() { for f in ["1 / 0", "sqrt(0 - 1)", "exp(1000)", "0 / 0"] { assert_eq!(eval(f), 0.0, "{f}"); } }
#[test] fn mistakes_are_named() {
    assert!(err("sin(q)").contains("q"));        // unknown name
    assert!(err("sin(1, 2)").contains("sin"));   // wrong number of values
    assert!(err("1 +").contains("ends too soon"));
    assert!(err(&"(".repeat(5000)).len() > 0);   // no stack overflow
}
#[test] fn too_long_is_refused() { assert!(err(&vec!["1"; 200].join("+")).contains("too long")); }  // 399 steps
#[test] fn a_block_matches_one_at_a_time() { /* 64 inputs through a formula using every function: run == run_block, exactly */ }
```
- [ ] **Step 2:** `cargo test -p lumen-core fx::formula` → fails to compile.
- [ ] **Step 3: Implement.** Precedence-climbing parser emitting stack steps, bracket depth capped at 32. The 256 cap lives here; `file.rs` applies the 128 one. Every output that isn't finite becomes 0.
- [ ] **Step 4:** Same command → PASS.
- [ ] **Step 5:** Commit "Formulas for effect files".

### Task 2: Effect files and the registry

**Files:** Create `fx/file.rs`, `fx/registry.rs`.

**Interfaces — Consumes:** `compile`, `Program`. **Produces:**
```rust
pub enum Kind { Canvas, Strip }
pub enum Colour { Clip, Palette, Hue }
pub struct Setting { pub id: String, pub name: String, pub min: f32, pub max: f32, pub default: f32 }
pub struct EffectFile { pub id: String, pub version: u32, pub name: String, pub about: String, pub made_by: String,
    pub licence: String, pub kind: Kind, pub tags: scenes::Tags, pub shapes: Vec<String>,
    pub settings: Vec<Setting>, pub colour: Colour, pub program: Program } // outputs: brightness[, colour]
impl EffectFile { pub fn read(text: &str) -> Result<EffectFile, String>; pub fn fits(&self, s: shape::Shape) -> bool; }

pub enum State { Ready(Arc<EffectFile>), Off { effect: Arc<EffectFile>, why: String }, Missing }
pub fn get(id: &str) -> State;
pub fn all() -> Vec<Arc<EffectFile>>;               // by name
pub fn replace_all(list: Vec<EffectFile>);          // clears "off"
pub fn note_time(id: &str, ms: f32);                // switches off when too slow
pub fn switch_off(id: &str, why: &str);
pub fn try_again(id: &str);                         // the "Try again" button: Ready, timing starts afresh
```
Global registry behind an `RwLock`, like `scenes::bank()`. Tests use their own ids and a shared test lock.

- [ ] **Step 1: Write the failing tests**
```rust
#[test] fn the_example_reads() { let e = EffectFile::read(RIPPLES).unwrap(); assert_eq!((e.name.as_str(), e.settings[0].default), ("Ripples", 3.0)); assert!(e.tags.suits(Section::Drop) && !e.tags.suits(Section::Melodic)); }
#[test] fn bad_files_say_why() { /* format 2 → "Needs a newer Kickline"; id "../x" → "id"; min > max → the setting's name; energy [1,0]; a strip using u; over 64 KB; 129-step strip */ }
#[test] fn a_slow_effect_is_switched_off() { /* 43 × note_time(id, 3.0) → Ready; the 44th → Off */ }
#[test] fn one_slow_moment_is_forgiven() { /* 43 slow, one at 0.5, 43 slow → Ready */ }
```
- [ ] **Step 2:** `cargo test -p lumen-core fx::` → FAIL.
- [ ] **Step 3: Implement.** Slow = over 2.0 ms, 44 renders in a row. `why`: "Too slow for this Mac".
- [ ] **Step 4:** PASS. **Step 5:** Commit "Effect files and the registry of loaded effects".

### Task 3: Playing them

**Files:** Create `fx/clip.rs`; modify `generator.rs`, `composition.rs`, `scenes.rs` (`name`), `playbook.rs` (`scale_speed`), every `match` on `Generator` the compiler names.

**Interfaces — Produces:**
```rust
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LibraryClip {
    pub id: String,
    /// Kept so a missing effect can still be named.
    pub name: String,
    pub strip: bool,
    pub color: Paint,
    #[serde(default)] pub settings: BTreeMap<String, f32>,
    #[serde(default = "one")] pub rate: f32,   // multiplies the beat; scale_speed changes this
}
impl LibraryClip {
    pub fn new(e: &EffectFile) -> Self;
    pub fn render(&self, frame: &mut Frame, beat: f64, audio: &AudioBands, palette: &[Rgb; 4]);
}
Generator::Library(LibraryClip)      // is_strip() returns .strip
pub enum StripSource { Built(StripClip), Library { effect: Arc<EffectFile>, clip: LibraryClip } } // StripPass.clip becomes .source
```

- [ ] **Step 1: Write the failing tests**
  - `a_library_effect_draws_and_moves`: Ripples at beats 0.0 and 0.5 are both lit and differ.
  - `it_stays_inside_its_group`: with `frame.area` the left half, the right half is transparent.
  - `a_missing_effect_is_dark`: unknown id renders all transparent, on canvas and strip.
  - `a_show_keeps_a_missing_effect`: serialise → read → equal, settings included.
  - `settings_outside_the_range_are_held`: 99 for `rings` renders the same as 6.
  - `swapped_or_removed_while_playing`: one thread renders 2,000 times while another calls `replace_all` with and without the effect; no panic.
  - `strip_effects_run_along_each_strip`: a strip file with `brightness: "x"` gives 0 at one end, 1 at the other.
  - `old_shows_still_open`: a v0.14.0 show saved as a test file reads and renders as before.
- [ ] **Step 2:** `cargo test -p lumen-core` → new tests FAIL.
- [ ] **Step 3: Implement.** Canvas in blocks of `BLOCK`, brightness as alpha (clamped 0..1). Look the effect up once per render, not per pixel. `render_with` times each library layer and calls `note_time`; previews don't.
- [ ] **Step 4:** `cargo test --workspace` → PASS. **Step 5:** Commit "Library effects play on the canvas and along strips".

### Task 4: The Effects folder

**Files:** Create `lumen-app/src/fx_folder.rs`; modify `paths.rs`, `main.rs`, the window's drop handling, `engine.rs`, `diagnostics.rs`.

**Interfaces — Produces:**
```rust
pub fn effects_dir() -> PathBuf;                       // paths.rs: ~/Documents/Kickline/Effects
pub struct Loaded { pub count: usize, pub errors: Vec<(String, String)> }  // (file, why)
pub fn load(dir: &Path) -> Loaded;                     // reads *.kickfx, fills the registry
pub fn import(dir: &Path, file: &Path) -> Result<String, String>;          // copies in, reloads, returns the name
pub fn from_library(dir: &Path, id: &str) -> bool;     // listed in dir/library.json
```

- [ ] **Step 1: Write the failing tests** (temporary folders)
  - `good_files_load_and_bad_ones_are_named`: two good, one broken → count 2, one error naming the file.
  - `a_bad_import_changes_nothing`: importing a broken file returns why; the folder is unchanged.
  - `the_library_copy_wins`: same id in `ripples.kickfx` (listed in `library.json`) and `copy.kickfx` → the first loads, the error names the second.
  - `a_slow_strip_effect_is_switched_off` (engine): mapping over 3 ms for 44 ticks with a library strip effect playing → that effect is off, built-in strip clips play on.
- [ ] **Step 2:** `cargo test -p lumen-app fx_folder` → FAIL.
- [ ] **Step 3: Implement.** Load at launch before the show opens. `.kickfx` drops go to `import`, other drops as now. Broken and switched-off effects go in the log and the diagnostics report.
- [ ] **Step 4:** PASS. **Step 5:** Commit "Effects load from the Effects folder".

### Task 5: Effect browser and clips

**Files:** Modify `clips.rs`, `scenes.rs`.

**Interfaces — Consumes:** `fx::registry::all`, `LibraryClip::new`. **Produces:** `scenes::catalog_with_library() -> Vec<(&'static str, &'static str, Vec<Generator>)>`: `catalog()` with library effects added to the four existing categories (strip effects to "Along strips", then wash to "Washes", motion to "Movement", accent to "On the beat"), each tile marked "Library" or "Yours". `catalog()` and `bank()` stay as they are.

- [ ] **Step 1: Write the failing tests:** `library_effects_join_the_right_category`; `built_in_effects_are_unchanged` (`bank().len()` is still 31); `a_missing_clip_says_so` (the clip's note is "Missing effect: Fire. Get it from the library.").
- [ ] **Step 2:** Run → FAIL.
- [ ] **Step 3: Implement** to mockup screens 1 and 5: tiles in the browser, a slider per setting in the clip's panel, colour hidden when the file sets its own, and the missing / switched-off note on the clip.
- [ ] **Step 4:** PASS, then `scripts/screenshot-linux.sh` and compare with the mockups. **Step 5:** Commit "Library effects in the effect browser".

### Task 6: Auto

**Not built yet:** waits for the song-part work to be tried on Phil's rig. Also add the "Let Auto use this" tick to the effect's page (mockup screen 3), and keep Auto's build-up ramp (up to 2.4 times as fast) from pushing a library effect past 3 flashes a second while Flash-safe is on. Then update the note in `docs/wiki/07-Auto-mode.md`.

**Files:** Modify `director.rs`, `auto.rs`.

**Interfaces — Produces:** `DirectorSettings.library_effects: Vec<String>` (ticked ids, empty by default), and
```rust
/// The ticked library effect standing in for this slot's move, if it's a turn for one.
fn stand_in(&mut self, s: &DirectorSettings, slot: usize, look: &'static Look, section: Section, shape: Option<Shape>, going_back: bool) -> Option<LibraryClip>
```

- [ ] **Step 1: Write the failing tests**
  - `nothing_ticked_changes_nothing`: the same 10-minute simulated set gives the same looks, effects and beats with and without library effects installed.
  - `ticked_effects_take_every_third_turn`: over 30 motion changes with two ticked, 10 are library ones, 5 each.
  - `only_where_it_suits`: never in another role, part or shape; never a strobe with flash-safe on; never one switched off or missing.
  - `going_back_brings_the_same_one`: returning to a part inside `BACK_BEATS` plays the same library effect.
- [ ] **Step 2:** `cargo test -p lumen-core director` → FAIL.
- [ ] **Step 3: Implement.** Called in `apply_look` after `fit_shape`. A counter per role, using no random numbers, so today's sequences don't move. Paint with the move's palette slot. The slot name is the effect's name, so the set recorder logs it. `auto.rs` lists library effects among the built-in ones, marked "Library" and unticked (mockup screen 4).
- [ ] **Step 4:** PASS. **Step 5:** Commit "Auto uses the library effects you tick".

### Task 7: The checker and the first ten effects

**Files:** Create `lumen-core/src/fx/check.rs`, `lumen-app/src/bin/fxcheck.rs` and `effects/*.kickfx` (moved to the library repo in Task 10); modify `lumen-app/Cargo.toml` (`sha2`; set `default-run` to the app), `fx_folder.rs`.

**Interfaces — Produces:**
```rust
pub fn problems(text: &str) -> Vec<String>;   // empty = good
pub fn flashes(e: &EffectFile) -> bool;       // over 3 times a second at 180 BPM
```
`fxcheck <folder> [--write-list <out.json>]`: prints problems per file, exit code 1 if any. The list:
```json
{ "format": 1, "effects": [{ "id": "ripples", "version": 1, "file": "ripples.kickfx", "sha256": "…", "bytes": 734, "added": "2026-12-23", "format": 1 }] }
```

- [ ] **Step 1: Write the failing tests:** `a_blank_effect_is_refused`; `a_frozen_effect_is_refused` (nothing changes over 16 beats of simulated kicks); `an_unmarked_strobe_is_refused` (average brightness swings by more than 0.2 up and down over 3 times a second at 180 BPM); `the_first_pack_passes` (every file in `effects/`, ten of them, on a 144-pixel strip, a 16 × 32 panel and the 64 × 36 canvas); `a_dropped_file_that_flashes_counts_as_a_strobe` (in `fx_folder.rs`: marked `strobe: false`, it loads with `tags.strobe` true).
- [ ] **Step 2:** Run → FAIL.
- [ ] **Step 3: Implement**, and write Fire, Ripples, Tunnel, Lightning, Starfield, Rain, Spiral, Aurora (canvas), Theatre chase, Strip fire (strip). Lightning is marked as a strobe. All CC0-1.0, original.
- [ ] **Step 4:** PASS. Render a contact sheet of all ten at four beats and send it to Phil. **Step 5:** Commit "A checker for effect files, and the first ten".

### Task 8: Downloads

**Files:** Create `lumen-app/src/fx_library.rs`; modify `Cargo.toml` (`ureq`).

**Interfaces — Consumes:** `fx_folder::load`, `EffectFile::read`. **Produces:**
```rust
pub const BASE: &str = "https://raw.githubusercontent.com/powcomnsw/kickline-effects/main/";
pub trait Fetch: Send + Sync { fn get(&self, url: &str, max_bytes: usize) -> Result<Vec<u8>, String>; }
pub enum Status { New, Got, Update, NeedsNewerKickline }
pub struct Item { pub entry: Entry, pub effect: Option<Arc<EffectFile>>, pub status: Status, pub unseen: bool }
impl Library {
    pub fn check(&mut self);            // the list, then the preview copies; background thread
    pub fn get(&mut self, id: &str);    // also Update
    pub fn remove(&mut self, id: &str);
    pub fn items(&self) -> &[Item];
    pub fn message(&self) -> Option<&str>;
}
```
Previews need the effect files, so opening the library fetches them (under 1 KB or so each) into the app's cache folder. **Get** moves one into Effects and records it in `library.json`.

- [ ] **Step 1: Write the failing tests** (a pretend `Fetch`)
  - `get_puts_the_file_in_place`; `a_changed_file_is_refused` (wrong sha256 → folder unchanged).
  - `offline_keeps_what_you_have`; `a_login_page_is_not_a_list` (HTML → "Can't reach the library", last good list still shown).
  - `a_half_finished_download_leaves_nothing` (written to a temporary name, then renamed).
  - `the_list_cannot_name_other_places`: a `file` that isn't `<id>.kickfx` is ignored.
  - `show_mode_fetches_nothing`; `removing_keeps_shows_working` (the clip goes to missing, no panic).
- [ ] **Step 2:** Run → FAIL.
- [ ] **Step 3: Implement.** HTTPS only, 5 s timeout, list at most 256 KB, file at most 64 KB, all off the engine and window threads. At launch only the list is fetched, unless "Check for new effects when Kickline opens" is off.
- [ ] **Step 4:** PASS. **Step 5:** Commit "Get, update and remove library effects".

### Task 9: The library screen

**Files:** Create `lumen-app/src/fx_library_ui.rs`; modify `clips.rs`, `main.rs`.

- [ ] **Step 1: Write the failing test:** `filters_and_search`: `visible(items, "fire", Filter { part: Some(Section::Drop), no_strobe: true, .. })` returns only matching items, newest first.
- [ ] **Step 2:** Run → FAIL.
- [ ] **Step 3: Implement** mockup screens 2, 3 and 5, as layout 2A: a page under Set up, opened from there or from the effect browser's button. Previews move only while on screen.
- [ ] **Step 4:** PASS, plus screenshots of every state (new, got, update, offline, needs newer) sent to Phil before any Mac build. **Step 5:** Commit "The effects library screen".

### Task 10: Publish and prove it

**Files:** Modify `docs/wiki/05-Clips-and-layers.md`, `07-Auto-mode.md`, `12-Troubleshooting.md`; create `docs/effect-files.md`. New repo `powcomnsw/kickline-effects`.

- [ ] **Step 1:** Phil creates the empty public repo `kickline-effects` and gives Claude access.
- [ ] **Step 2:** Put in the ten files, `list.json`, a README, the licence, and a GitHub check that runs `fxcheck` from Kickline on every change and fails if `list.json` is out of date.
- [ ] **Step 3:** `cargo test --workspace --locked`, then `SOAK_MINUTES=20 cargo test --release -p lumen-app --locked soak_long -- --ignored --nocapture` with three library effects playing. Expected: no panic, 99% of ticks under 5 ms.
- [ ] **Step 4:** Write the user pages and `docs/effect-files.md` (how to write one). Commit and push the branch.
- [ ] **Step 5:** When Phil says so: a test build. He gets an effect, plays it, ticks it for Auto, turns Wi-Fi off and plays it again.
- [ ] **Step 6: The real proof.** With that test build still installed, add an eleventh effect to `kickline-effects`. It must appear in the library and play with no new build.
