# Roadmap

Sound-reactive DJ lighting and pixel-mapping software, in the open.

**Now:** v0.15.0, for Mac and Windows (25 December 2026).
**Plans:** [Auto VJ](docs/design/auto-vj.md) · [More effects](docs/design/effects.md)

- [Next](#next)
- [Later](#later)
- [Not planned](#not-planned)
- [Known limitations](#known-limitations)
- [Done](#done)
- [Architecture](#architecture)

## Next

In this order, unless a night on the rig says otherwise.

**Fixes**
- [ ] With DMX on in a small window, the show's name covers the **Setup** button
- [ ] The tempo after a matched blend: still 12 to 14 seconds more than 2% out while the deck slides back to its own speed

**Prove it**
- [ ] A recorded set of an hour or more on the Mac with rekordbox and the rig, without touching the app

**Auto VJ** ([plan](docs/design/auto-vj.md#next))
- [ ] Build-ups that peak on the drop, whatever their length (today they always ramp over 8 bars)
- [ ] A second drop that builds on the first, with modifiers on top of a look
- [ ] Signature looks for a stage, saved in its profile
- [ ] Check whether the headphone cue leaks into the sound captured from rekordbox; if so, capture only the main outputs

**On screen**
- [ ] The next part of the track shown ahead on the waveform
- [ ] A waveform strip in Performance mode

**Effects** ([plan](docs/design/effects.md#next))
- [ ] Modifiers that work on any effect: mirror, tile, trails, strobe gate, zoom
- [ ] Search in the effect browser
- [ ] Images and GIFs as clips

## Later

**Playing by hand**
- [ ] Drag clips to reorder them; reorder layers; add columns
- [ ] Clip changes that wait for the beat or the bar
- [ ] Solo a layer
- [ ] Cue list: palette, clips and master saved and recalled
- [ ] Parameters driven by LFOs, envelopes, audio and MIDI
- [ ] Skip and Never use from a MIDI pad

**Auto**
- [ ] Looks in an order of your own, and rules for each group
- [ ] By ear: tell a build-up from a breakdown, and a heavy groove from a drop
- [ ] Kick detection on loud tracks over 170 BPM (hard dance now goes by how full the low end is, so this matters less)

**Lights**
- [ ] Moving heads: pan and tilt, colour wheels, gobos and strobe (held at safe values today), and aiming them from the canvas
- [ ] Gamma, white point and colour calibration for each fixture
- [ ] Smoother sampling for lights that cover many canvas pixels
- [ ] Strip effects in Output's "Show pixel colours"
- [ ] sACN priority and merge, DDP, serial DMX and USB adapters

**Music**
- [ ] Pro DJ Link (CDJs, rekordbox Export mode)

**The app**
- [ ] Signing and notarising for Mac (needs an Apple Developer account), and signing for Windows
- [ ] Linux installer
- [ ] Graphics-card compositor for large canvases
- [ ] Shader effects: a test first, then a decision
- [ ] Plugins for effects

## Not planned

Video files and codecs, video plugins (FFGL/ISF), and NDI / Syphon / Spout. Kickline
is for lights, not video screens.

## Known limitations

- Imported moving heads light up but don't move: pan and tilt are held centred.
- A track is recognised only if it's the same recording as in your rekordbox library. Another edit or master is followed by ear.
- By ear, a build-up can't be told from a breakdown.
- On macOS, rekordbox is captured directly from 14.2. Other apps need BlackHole or Loopback. On Windows, loopback is built in.
- The Windows build has had less use than the Mac one, and we haven't tested it on real lights yet.

## Done

### v0.15.0: the new Live page, and blends
- [x] The stage first, Auto in one column, scenes drawn on your own lights, Performance mode
- [x] The next track found under the one playing; the lights go over with the bass
- [x] A track recognised about 7 seconds in, was 14
- [x] Looks and colours wait for a part change they can see coming
- [x] Looks page: everything Auto may play, with stars, a close-up and Try it on the lights; calm looks between tracks
- [x] Style goes by the track that's heard
- [x] After a freeze the lights are back in time at once, and the recording says what held it up
- [x] Build numbers in the title, the log and every recording
- [x] Windows: resizing and dragging the window

### v0.14: tracks and effects
- [x] Set recorder, and song parts worked out from each track's music file and followed bar by bar
- [x] Tracks recognised by their sound, from the whole rekordbox library
- [x] A new by-ear rule for hard dance, and looks that don't flicker
- [x] Effects library: new effects with no app update; 25 so far
- [x] Effect maker, and effect files Auto may play
- [x] Windows installer

### v0.13: following rekordbox
- [x] Auto only / With my layers; a Watch page; resizable panels
- [x] Playbook of looks for each part, stage roles, layout suggestions, the face and dragon examples
- [x] Show mode, a ready-or-not check, a 20-minute run in every Mac build, recovery from an engine error
- [x] Beat, bar and tempo from the audio; Link leads only while it agrees with the music
- [x] The playing track read from rekordbox: title, BPM, genre, beat grid, phrases, waveform (phrases seen on 150 of 155 track loads in recorded sets)
- [x] Hard dance style and style auto-detect
- [x] MIDI with learn mode, and OSC in and out
- [x] Kickline watches itself: alerts with saved evidence, and a live status file

### v0.12: Auto mode
- [x] Auto picks effects, colours and changes from the part of the song and its energy; Hold freezes the look
- [x] Styles of music, flash-safe, a motion effect for each group
- [x] Waveform strip with BPM and part

### v0.11 and before
- [x] Clips, layers, blend modes, transitions, A / B crossfader, blackout, tap tempo
- [x] Undo and redo, autosave, setup guide, Test this light
- [x] Output: fixtures dragged, resized and rotated; array tool; per-controller protocol, address and network port; automatic reconnect
- [x] Art-Net node discovery, ArtSync, refresh caps, DMX values, diagnostics report
- [x] 1,781 built-in fixtures, `.qxf` import, 16-bit channels, per-pixel heads, RGBW
- [x] Addressing for H807SA, H802RA and H803SA
- [x] Audio input, drum detection tuned on loud mastered tracks, Ableton Link, rekordbox captured directly on macOS 14.2+
- [x] Groups, song sections with a look each, stage profiles
- [x] Strip effects, palettes with crossfade, effect browser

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
