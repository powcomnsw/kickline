# More effects

Status: **done, through the effects library** (the DJ, 25 December 2026). New effects
arrive as small files, with no app update. What the first plan (27 November 2026) had
beyond that is kept below as ideas; none of it is scheduled.

## Intent

There weren't enough effects: 26, each one written by hand in code. The DJ wants
far more to choose from, for himself and for Auto, without every new look being a
piece of code and an app update.

## Where it stands

| Step | State |
|---|---|
| **E1. Named presets, browser search and filters** | **Partly, and closed.** The effect browser has kinds (Movement, On the beat, Along strips, Washes). The library page has search and filters. The browser still shows one tile per effect, with no search |
| **E2. Modifiers** | **Not built; an idea for later.** There are six, which only change colour and brightness: brightness, hue shift, invert, pulse, audio brightness, audio hue |
| **E3. New effects** | **Done, by the library.** New effects are small files (`.kickfx`) that arrive with no app update: 32 so far, on top of 31 built in. The effect maker lets anyone make one |
| **E4. Images and GIFs** | **Not built; an idea for later** |
| **E5. Shaders** | **Not built; an idea for later.** Less pressing now that effect files exist |

63 effects today: 31 built in and 32 in the library, up from 26. The first plan's
target of 150 named effects, mostly presets, is dropped.

**In the library:** Aurora, Collide, Confetti, Curtain, Diagonal stripes, DNA helix,
Fire, Fire along strips, Fireworks, Heartbeat, Juggle, Kaleidoscope, Lava lamp,
Lightning, Orbit, Outlines, Pinwheel, Popcorn, Rain, Ripples, Riser bars,
Searchlights, Shockwave, Spiral, Split flash, Stack up, Starfield, Strip bounce,
Strip VU, Theatre chase, Tunnel, Turning colours.

## Adding more effects

Put the `.kickfx` file in `effects/` on `main` and every user gets it, with no build
([how to write one](../effect-files.md)). Each one gets a preview video, and the DJ's
yes, before it's published. From the first list, two were left out:
scan lines (Riser bars covers it) and a train of meteors (close to Meteor and Theatre
chase).

## Ideas for later

**Modifiers (E2).** Each one multiplies everything already there, and gives Auto a
cheap way to make drop 2 differ from drop 1. Start with the few that matter most, then
judge on the rig before doing more.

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

**Search in the effect browser.** Your own and library effects push it past what
fits on a screen. Search by name, and a filter for what an effect reacts to.

**Images and GIFs (E4).** Drop a picture on the window and it plays as a clip, for
a logo or a moving pattern. Kept in `Documents/Kickline/Media`; the show stores the
name. A missing file plays nothing and says so. Decoded off the engine thread. A GIF's
loop can lock to the beat.

**Shaders (E5).** A test before any promise: can one run hidden, inside 5 ms, no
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
