# More effects

Status: **partly built** (25 December 2026, v0.15.0). First written on 27 November
2026 beside [auto-vj.md](auto-vj.md); the original never reached `main`, so this is
that plan brought up to date.

## Intent

There weren't enough effects: 26, each one written by hand in code. The DJ wants
far more to choose from, for himself and for Auto, without every new look being a
piece of code and an app update.

## Where it stands

| Step | State |
|---|---|
| **E1. Named presets, browser search and filters** | **Partly.** The effect browser has kinds (Movement, On the beat, Along strips, Washes). The library page has search and filters. The browser still shows one tile per effect, with no search |
| **E2. Modifiers** | **Not started.** Still the first six, and they only change colour and brightness: brightness, hue shift, invert, pulse, audio brightness, audio hue |
| **E3. New effects** | **Mostly, by another road.** New effects are small files (`.kickfx`) that arrive with no app update: 25 so far, on top of 31 built in. The effect maker lets anyone make one |
| **E4. Images and GIFs** | **Not started** |
| **E5. Shaders** | **Not started.** Less pressing now that effect files exist |

56 effects today: 31 built in and 25 in the library. The first target was 150 named
effects, mostly presets. That target is worth dropping: a few that look different on
the rig beat many that don't (a proposal, not yet agreed).

**In the library:** Aurora, Confetti, Curtain, DNA helix, Fire, Fire along strips,
Fireworks, Juggle, Kaleidoscope, Lava lamp, Lightning, Pinwheel, Popcorn, Rain,
Ripples, Riser bars, Searchlights, Shockwave, Spiral, Split flash, Starfield, Strip
bounce, Strip VU, Theatre chase, Tunnel.

## Next

**1. Modifiers (E2).** The best value: each one multiplies everything already there,
and gives Auto a cheap way to make drop 2 differ from drop 1. Start with the few that
matter most, then judge on the rig before doing more.

| First | What it does |
|---|---|
| Mirror | left/right, top/bottom, or both |
| Tile | repeats the picture in a grid |
| Trails | each frame fades into the next |
| Strobe gate | chops the layer on and off on the beat |
| Zoom | a fixed size, or pumping with the bass |

Later: kaleidoscope, rotate, scroll, pixelate, posterise, colourise, mask, slice
shuffle, wave.

- Each has one main amount, and that amount can follow the kick or the bass.
- Trails needs memory. Keep it beside the layer and out of the saved show.
- Order matters, so the list must be reorderable.
- Strip effects are worked out per pixel, not drawn on the canvas. Give them only the
  ones that make sense along a strip (strobe gate, trails) and hide the rest.
- Each says which parts of a song it suits and how fast it flashes, so Auto and
  Flash-safe can use it.

**2. Search in the effect browser.** Your own and library effects push it past what
fits on a screen. Search by name, and a filter for what an effect reacts to.

**3. More effect files.** From the first list, still missing: scan lines, rotating
gradient, shape outlines, diagonal stripes, heartbeat, orbiting comet, a train of
meteors, pixels stacking up from one end, two dots that collide. Each one gets a
preview video, and the DJ's yes, before it's published.

**4. Images and GIFs (E4).** Drop a picture on the window and it plays as a clip, for
a logo or a moving pattern. Kept in `Documents/Kickline/Media`; the show stores the
name. A missing file plays nothing and says so. Decoded off the engine thread. A GIF's
loop can lock to the beat.

**5. Shaders (E5).** A test before any promise: can one run hidden, inside 5 ms, no
more than one tick late, and carry on without a graphics card? Then decide.

## What effect files can't do

They have no memory of the last picture, so long trails, Game of Life, scrolling
spectrograms and real particles aren't possible. Modifiers with memory (trails) cover
some of that.

## Rules

- Every named effect must look different from its neighbours on a real rig, and read
  well on a single strip, a tall panel and the whole canvas.
- It has Auto's tags: role, energy, parts, and whether it strobes.
- It passes the checker: draws something, moves, is fast enough, and is honest about
  flashing ([how to write one](../effect-files.md)).
- `Generator` and `Effect` are saved by name: add, never rename or remove.
- A show always opens, even with an effect or a picture missing.
- Colours come from the palette unless the colour is the point.
- Nothing is bundled whose licence isn't clear.

**Not planned:** video files, NDI / Syphon / Spout, FFGL plugins, a node editor.

## Open question for the DJ

What do people say is missing? "It all looks the same after an hour" points at
modifiers. "There's nothing for my logo" points at pictures. The answer decides
whether 1 or 4 goes first.
