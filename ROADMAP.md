# Roadmap

Goal: match the parts of Resolume (Avenue/Arena) that matter for lighting, in the open.

## Architecture

```
 inputs                engine (lumen-core)              mapping              outputs
 ───────               ───────────────────              ───────              ───────
 UI / MIDI / OSC ──►  Composition                       Patch                Art-Net
 Audio / BPM    ──►    layers[] ─ clips[] ─ generator    fixtures[] ─ points  sACN
                       effects[] ─ blend ─ opacity       profile → channels   (later) DDP,
                       clock (beats) ─ master            canvas sample → DMX   serial DMX
                          │                                  ▲
                          └────────── Frame (RGBA f32) ──────┘
```

Key decisions:
- **Everything is beat-time.** Generators take `beat`, not seconds, so BPM sync is free.
- **CPU canvas first.** The canvas is small (pixel-mapping, not 4K video), so a CPU
  compositor is fast enough and trivially testable. A wgpu path is a later
  optimisation, only needed for video clips and heavy shaders.
- **Engine is headless.** `lumen-core` / `lumen-fixtures` / `lumen-output` never touch the GUI.
- **Project = JSON.** Serde on composition and patch.

## Milestones

### M1 — Usable for small shows
- [x] Clip editing in UI (right-click: source, parameters, rename) — drag to reorder still to do
- [x] Add / remove layers — reorder layers, add columns still to do
- [x] Advanced Output: lumiverses, fixtures placed by dragging/resizing/rotating, Fixture Editor, DMX Monitor
- [x] Tap tempo (beat-phase nudge, beat-quantised triggering still to do)
- [x] Per-clip speed multiplier and transport (loop / one-shot)
- [x] Blackout (per-layer solo still to do)
- [x] File dialogs, autosave, undo/redo

### M2 — Control surfaces
- [x] MIDI input with learn mode (faders, pads, column launch)
- [x] OSC in/out (TouchOSC, Lemur, Resolume-compatible address space where practical)
- [x] Crossfader / A-B decks
- [x] Clip and layer transition times (fade in/out)

### M3 — Real fixture support
- [x] Fixture library: 1,781 built-in QLC+ fixtures, `.qxf` import (covers Open Fixture Library and GDTF via OFL)
- [x] Multi-mode profiles, 16-bit fine channels, per-pixel heads, CMY/UV
- [ ] Drive pan/tilt, colour wheels, gobos and strobe from Lumen (currently held at safe values)
- [ ] Moving-head positioning from canvas (or XY pad layer)
- [ ] Gamma / white-point / per-fixture colour calibration
- [ ] Bilinear sampling and area-averaged sampling for fixtures that cover many pixels
- [x] Per-lumiverse protocol and target IP
- [x] Choose network interface per lumiverse, automatic reconnect
- [x] Array tool (rows/columns, zig-zag, universe per strip), RGBW white mode

### M4 — Media and audio
- [ ] Video / image / GIF clips (ffmpeg or GStreamer), loop and scrub
- [x] Audio input (incl. Windows loopback), 5 bands + level, kick/snare/hat detection, per-layer routing
- [x] Auto-BPM from the music (beat tracker; Link and typed BPM are helpers). Beat-quantised clip changes still to do
- [x] Ableton Link tempo/beat sync (rekordbox Performance mode); followed only while it agrees with the music
- [x] rekordbox direct capture on macOS 14.2+ (process tap)
- [ ] Pro DJ Link (CDJs / rekordbox Export mode)
- [x] Colour palettes with automatic changes and crossfade
- [ ] Cue list / scenes (palette + clips + master saved and recalled)
- [ ] Parameter modulation: LFOs, envelopes, audio and MIDI as sources
- [ ] Shader generators/effects (WGSL via wgpu) with hot reload
- [ ] NDI / Syphon / Spout input

### M5 — Performance and polish
- [ ] wgpu compositor for large canvases
- [x] Output thread decoupled from UI (fixed-rate DMX, instant send on hits)
- [x] Art-Net node discovery (ArtPoll): Find nodes with one-click setup, live node status per lumiverse
- [ ] sACN priority and merge, DDP, serial DMX / USB adapters
- [ ] Plugin API for generators and effects
- [x] Diagnostics probe, crash capture and exportable report
- [x] macOS .app/.dmg build script + CI workflow (needs first run on a real Mac)
- [ ] Developer ID signing + notarisation (needs an Apple Developer account)
- [ ] Windows / Linux installers

## Beginner batch (done)

- [x] Undo / redo, autosave, reopen last show, New / Open / Save as
- [x] First-run setup guide, Test this light, jargon hover help

## Lighting feel (done)

- [x] Kick detection rebuilt: level-independent, tuned on loud mastered tracks with rolling basslines; snare false hits fixed
- [x] Sensitivity per drum with a live meter
- [x] ArtSync and per-lumiverse refresh cap

## Strip effects (done)

- [x] Strip clips in the normal grid: meteor, fill, burst, segments, sparkle, meter, dashes, alternate
- [x] Reverse, mirror (from the middle), ripple across strips; palette colours; audio triggers
- [ ] Strip effects in Advanced Output's "Show pixel colours"

## Decluttered screens, groups and song sections (v0.11, done)

- [x] Play / Set up modes with an inspector panel ([design](docs/design/ui-redesign.md)); no floating windows
- [x] Blackout button (and the B key); preview shows exactly what each pixel is sent
- [x] Effect browser with live tiles, colour picked separately; new effects: radar, left↔right, up↕down, sweep in/out, wipe, beat pulse, twinkle
- [x] Groups ("slices"): aim any layer at a group; effects spread across the group's area, strip effects ripple across its fixtures
- [x] Controller-aware addressing: pick H807SA / H802RA / H803SA / generic, enter LEDs per output, Kickline addresses it the way the controller counts
- [x] Song sections from the music (groove, melodic, build-up, pause, drop) with per-section looks switched on the beat
- [x] Stage profiles: rig + groups + colours + looks in one file; an example DJ stage (2 panels, matrix, triangle, square)
- [x] Sections from rekordbox's own phrase analysis, read from its library (v0.13.5) — phrases not yet seen on a real library; the report says why

## Auto mode (v0.12, done)

- [x] Auto mode: Kickline picks effects, colours and changes by itself from the song section and energy; crossfades on the bar; your own layers always sit on top (Auto steps back while one plays); Hold freezes the look; keys A and H
- [x] Style of music: house, techno, EDM, trance, drum & bass, hip-hop (drum & bass and hip-hop count two kicks a bar as a groove), with pace and energy to match
- [x] Choose what Auto may use: effects (each tagged with its role, energy and song parts), palettes, groups; flash-safe by default
- [x] Per-group motion: each group gets its own effect
- [x] Section confidence ("sure 80%") next to the section name
- [x] Tap tempo (shift-tap on the 1 starts the bar); Link is on by default and the clock runs on the BPM when nobody is in the session
- [x] Waveform strip on Play (bass, mids, highs, beat and bar lines, song sections) with big BPM and section readouts
- [x] Tempo and downbeat estimated from the audio (for sets without Link), guided by the track's BPM from rekordbox
- [ ] Per-effect weights and per-group rules in Auto
- [x] Style detected per track from rekordbox's genre tag, else tempo and kick pattern (v0.13.8)
- [x] MIDI input with learn mode, so a pad can hold, release or switch Auto

## Following rekordbox (v0.13, done)

- [x] Auto only / With my layers: run Auto alone, or with your own layers on top (v0.13.2)
- [x] Watch page (just the lights), resizable panels, zoom on the stage and output (v0.13.4)
- [x] Visual look picker; shape-aware Auto picks motion that suits lines, loops, panels and spots (v0.13.4)
- [x] Reads the playing track from rekordbox's library: title, BPM, genre, beat grid, phrases, waveform (v0.13.5)
- [x] Link leads only while it agrees with the music; a song part holds 8 bars before changing (v0.13.6, v0.13.8)
- [x] Track lock: matches what it hears to rekordbox's waveform to find the beat, bar and place in the track (v0.13.7)
- [x] Hard dance style (hardstyle, hard techno, rave) and style auto-detect (v0.13.8)
- [x] Diagnostics report with a per-second sync trace, settings, set log and rekordbox analysis files
- [x] Steadier following on fast hard techno: the beat holds the music's tempo when unsure, no look flicker, track lock searches the speed, style from titles and kick placement, drops don't flip to breakdowns while the bass pounds (v0.13.9)
- [x] Track lock compares the bass with rekordbox's 3-band low band; the report records each comparison (v0.13.10)
- [x] Kickline watches itself: alerts with saved evidence, a live status file, OSC for Link, hold and style (v0.13.10)
- [x] Only good matches start or keep a track lock; rekordbox and controllers followed with Kickline in the background (v0.13.11)
- [x] Set recorder, song parts worked out from each track's music file and followed bar by bar, a new by-ear rule for hard dance, looks that don't flicker (v0.14.0)
- [x] Tracks recognised by their sound, from the whole rekordbox library, before rekordbox logs them (v0.14.0)
- [x] Effects library: new effects arrive as small files, with no app update; ten to begin with (v0.14.1)
- [x] Auto uses the library effects you tick
- [x] Effect maker: make your own effects by picking a shape, movement and colours
- [ ] Track lock: find the place by bar-by-bar energy along the beat grid (kicks alone give the beat, not the place)
- [ ] Capture only rekordbox's main outputs, not the headphone cue (check whether the cue leaks in first)
- [ ] Kick detection on loud 170+ BPM tracks (about half the kicks missed; needs a recording to tune)
- [ ] Confirm phrases are read on a real library (re-analyse tracks if the report says none)
- [ ] Two decks playing at once (Kickline follows the last track loaded)
- [ ] Effects plan E1–E5

## Known limitations
- Imported moving heads light up but don't move yet: pan/tilt are held centred.
- Style auto-detect is tuned on the demo track; check it on real sets.
- Loopback capture is built in on Windows; on macOS, rekordbox is captured directly (14.2+), other apps need BlackHole/Loopback.
- Resolume's FFGL/ISF plugins, video codecs (DXV) and NDI are out of scope.

## Auto VJ

The plan for running a whole set by itself is in
[docs/design/auto-vj.md](docs/design/auto-vj.md). Built: session recorder and
replay tests (Phase 0); beat tracker, two clocks, phrase and set memory
(1); a playbook of ten-plus looks per section (2, 4); stage roles, path
order, layout suggestions, the role editor and the face and dragon examples
(3); soak test, fail-soft idle look, engine panic recovery, Show mode and a
before-the-show check (5). Still to do: signature looks per stage, and
validating tempo and section accuracy on the user's own recordings.
