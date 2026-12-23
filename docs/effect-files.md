# Effect files

A `.kickfx` file is one lighting effect. Kickline loads it without being
updated. The file is plain JSON: a name, what the effect is good for, its
sliders, and **formulas** that work out how bright each light is.

A formula can only do sums. It can't open files, use the internet, or run for ever.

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
  "suits": ["groove", "melodic"],
  "shapes": ["panel", "loop"],
  "strobe": false,
  "settings": [{ "id": "rings", "name": "Rings", "min": 1, "max": 6, "default": 3 }],
  "let": [["d", "len(u - 0.5, v - 0.5)"]],
  "brightness": "smooth(0.2, 1, sin((d * rings - beat) * 2 * pi)) * (1 - d)",
  "colour": { "palette": "d" }
}
```

| Line | What it means |
|---|---|
| `id` | Small letters, digits and dashes. Shows remember the effect by it, so never change it |
| `version` | Goes up by one with every change |
| `kind` | `canvas`: a picture across the lights. `strip`: runs along each strip |
| `role` | `wash` (fills everything), `motion` (travels) or `accent` (hits) |
| `energy` | From calm (0) to full power (1) |
| `suits` | `groove`, `melodic`, `build-up`, `pause`, `drop` |
| `shapes` | What it reads on: `panel`, `line`, `loop`, `spot` |
| `strobe` | `true` if it flashes more than 3 times a second at 180 BPM |
| `settings` | Up to 8 sliders. Each one's `id` is a name for the formulas |
| `let` | Up to 16 in-between results, in order, each usable in the lines after it |
| `brightness` | 0 is dark, 1 is full |
| `maker` | Only in effects made in Kickline's effect maker: the choices, so it can be edited there. Leave it out |
| `colour` | Leave it out to use the clip's colour. `palette`: 0 to 1 across the four palette colours. `hue`: 0 to 1 round the rainbow |

## Names a formula can use

- **Time:** `beat`, counting up. `fract(beat)` is how far through the beat it is.
- **Drums, 1 on the hit and fading:** `kick`, `snare`, `hats`. **How many so far:** `kicks`, `snares`, `hatcount`.
- **Sound, 0 to 1:** `sub`, `bass`, `lowmid`, `highmid`, `high`.
- **Where the light is, on a canvas:** `u` from left (0) to right (1), `v` from top (0) to bottom (1).
- **Where the light is, on a strip:** `x` along it (0 to 1), `y` down it (always 0 unless it has rows), `strip` and `strips` (which one, of how many), `pixel` and `pixels`.
- `pi`

## What it can do

- `+ - * /`, brackets, and `< > <= >=` (1 if so, 0 if not)
- `sin cos abs floor fract sqrt exp min max pow atan2`
- `clamp(a, low, high)`, `mix(a, b, how far)`, `if(test, yes, no)`
- `step(edge, a)`: 0 below the edge, 1 from it on. `smooth(from, to, a)`: the same, eased
- `mod(a, b)`: what's left after dividing. `len(a, b)`: distance
- `rand(a, b)`: a random number from 0 to 1, the same every time for the same whole numbers. `noise(a, b)`: smooth random hills

At most 256 steps altogether for a canvas effect and 192 for a strip one. Each
name, number, sign and function is a step. A sum that can't be done (dividing by
zero) counts as 0.

An effect only knows the beat and the sound right now. It can't remember the
last picture.

## Try it

Drop the file on Kickline's window, or save it in `Documents/Kickline/Effects`:
Kickline notices each time you save. If something is wrong, **Set up › Effects
library** says what, at the bottom.

## Put it in the library

The library is the [`effects`](../effects) folder of this repo. **Whatever is
merged to `main` there reaches every user**, with no new version of Kickline.
Check the files and rewrite the list with:

```sh
cargo run --release -p lumen-app --bin fxcheck -- effects --write-list
```

Make a video of every new one, so it can be seen moving before it's published:

```sh
cargo run --release -p lumen-core --example effect_preview -- preview.mp4 effects/ripples.kickfx effects/ripples.kickfx:rings=6
```

The checker refuses an effect that shows nothing, never changes, flashes without saying
so, takes too long to draw, or was changed without the next `version`. It also
stops if an effect has gone missing, unless you add `--removing <id>`. To see the library in Kickline before
it's published, start Kickline with `KICKLINE_LIBRARY=<folder>`.
