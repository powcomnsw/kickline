# Roadmap

Sound-reactive DJ lighting and pixel-mapping software, in the open.

**Now:** v0.15.6, for Mac and Windows (30 December 2026).
**Plans:** [Auto VJ](docs/design/auto-vj.md) · [More effects](docs/design/effects.md) (done, through the effects library)

- [Next](#next)
- [Later](#later)
- [Not planned](#not-planned)
- [Known limitations](#known-limitations)
- [Done](#done)
- [Architecture](#architecture)

## Next

Biggest benefit first. The ones marked *proposed* wait for the DJ's yes.

**1. Prove it on the rig**
- [ ] v0.15.6 on the Mac, with rekordbox and the lights
- [x] The first update from inside Kickline: from a test build to v0.15.6 on Windows
- [ ] A real MIDI controller: what a pad or knob does reaches the lights another way since v0.15.6
- [ ] The moment before the drop, drops that develop, track themes and modifiers, on the lights
- [ ] The bass knob in a real set: a few cuts with rekordbox, to see how quickly it's noticed
- [ ] A recorded set of an hour or more on the Mac with the lights, without touching the app

**2. Only what the crowd hears**
- [ ] Check whether the headphone cue leaks into the sound captured from rekordbox; if so, capture only the main outputs

**After that**
- [ ] The tempo in the first half minute after a mix: steadier since v0.15.1, but it still wobbles on some tracks

## Later

**Auto**
- [ ] By ear: more of the parts right (63% of the time now)
- [ ] Kicks heard in loud tracks Kickline doesn't know (in the drops of tracks it knows, the beat stands in for them)

**Effects** (new ones keep arriving through the [effects library](docs/design/effects.md))
- [ ] Search in the effect browser
- [ ] Images and GIFs as clips
- [ ] Shader effects: a test first, then a decision

**Lights**
- [ ] Moving heads on a real light: which way they turn, whether the motors keep up, how the moves look
- [ ] Gamma, white point and colour calibration for each fixture
- [ ] Smoother sampling for lights that cover many canvas pixels
- [ ] A real USB adapter, a WLED or Falcon on DDP and a real desk to merge with: tried with pretend ones only

**Music**
- [ ] Pro DJ Link (CDJs, rekordbox Export mode)

**The app**
- [ ] Signing and notarising for Mac (needs an Apple Developer account), and signing for Windows. New versions can go in by themselves on the Mac from then on
- [ ] Linux installer
- [ ] Graphics-card compositor for large canvases
- [ ] Plugins for effects

## Not planned

Video files and codecs, video plugins (FFGL/ISF), and NDI / Syphon / Spout. Kickline
is for lights, not video screens.

## Known limitations

- Moving heads have not been tried on a real light. For about one in eight of those with a colour wheel the fixture file doesn't say its colours: they stay white.
- A track is recognised only if it's the same recording as in your rekordbox or Mixxx library, whichever program plays it. Another edit or master is followed by ear.
- By ear, about one build-up in three is told from a breakdown.
- On macOS, rekordbox and Mixxx are captured directly from 14.2. On an older Mac they need BlackHole or Loopback. On Windows, loopback is built in.
- The Windows build has had less use than the Mac one, and we haven't tested it on real lights yet.

## Done

### On the way: v0.15.7

- [x] A show says which Kickline saved it. One from a newer Kickline with settings this one doesn't know opens as a copy, and its own file stays as it is
- [x] Real shows saved by seven versions, from v0.9.0 to v0.15.6, open in the tests with everything that is in them
- [x] The tests run on Linux, Windows and the Mac with every push, without an installer; each test has a folder of its own for settings
- [x] Looks for a new version each time it is opened, and every hour
- [x] Hold keeps the look when the beat is unsure, ends when the music stops, and is only there with Auto on
- [x] Tips for the system Kickline runs on, where Diagnostics named the Mac's settings on Windows; a device with nothing playing isn't a fault

### v0.15.6: easier through a set, and steadier underneath

Not played with yet on the Mac, nor tried on real lights.

**The setup guide, and every page as a newcomer sees it**
- [x] The setup guide works on a plan: nothing in the show changes before "Add these and test them", and Back or closing leaves everything as it was. Before, it wrote over the first controller, and backing out at the first launch left the demo without lights
- [x] It asks which of the show's controllers the new lights are on, or whether it's another one
- [x] DMX goes on with the first light test, not before; the last page says how many lights were tested, with the way back to the test
- [x] Pars and bars are picked from the library in the guide itself, with the address to set each to
- [x] What leads from the guide to another page closes it, and its buttons stay where they are
- [x] Flash-safe and Lock colours always in sight, in the smallest window too
- [x] "Marked Build-up" for a moment when a key marks a part of a recording
- [x] The list of lights in Setup › Output is as high as the page allows, and shows the one picked on the stage

**Steadier underneath**
- [x] A test that mixes features at random, set as the app comes: Blackout is dark, nothing strobes with Flash-safe on, your own order is kept and the lights come back, whatever else is on
- [x] One place that decides what wins on the lights: Blackout, a light test, a sweep, the player, the show
- [x] The log kept after Kickline is closed, with the reason for every change of look; the set history says it too
- [x] It says so when a setting can't be saved, and what was there stays
- [x] Auto and the engine taken apart into small pieces with named steps: the energy, the landing of a drop, picking looks, the music style, the followed track, the change of tracks. The lights do just what they did: 233 minutes of recorded sets and 3,000 random mixes give the same, value for value
- [x] The part that drives the lights no longer depends on the pages, and a test fails when a new link the wrong way appears: 29 of the app's modules lean on each other now, 52 before

**Through a DJ's eyes** (a review of ease of use and looks)
- [x] It asks before New show, Open and DMX off while music plays
- [x] Keys for Skip, next colours, Flash-safe and Tap; pads for the colours, Energy and Flash-safe; the list under Setup › Controllers
- [x] Always opens on Live, and plainer words under Setup › Output
- [x] Pars and bars drawn at their real size
- [x] Performance mode with the look's name large, colours and Blackout
- [x] A larger stage beside your layers, less amber on Live, DMX off that can't be missed
- [x] A ready check on Live
- [x] The Setup pages in the same cards as Music and Auto mode, with a larger stage under Output
- [x] The form for a pixel controller fits under the stage, with its buttons in sight

**Put right along the way** (the first test found most of them)
- [x] Hold to build out of a pause: the drop came at a tenth of its brightness in shows with a brightness for each part (the example stages have that)
- [x] Flash-safe holds at the end of a build-up: all the lights pulsed up to 2.4 times a beat, six times a second at 150 BPM. Once a beat now, measured on the lights of the example stages
- [x] Flash-safe stops a strobe at once, also one that was fading out or being tried
- [x] The calm look between tracks could hardly be seen on the example stages
- [x] A look of the stage's own that loses its groups makes room: the stage stayed dark
- [x] Moving heads don't flash when a light test ends
- [x] A sweep and a light test ran over each other: the one started last goes on

### v0.15.5: cues, clips on the beat, and USB DMX

Every automatic test passed on Windows and the Mac. Not played with yet, nor tried on real lights.

**Playing by hand**
- [x] Drag a clip to another slot, or a copy of it; drag a layer up or down; add and remove columns. What plays goes on playing
- [x] Clips that start on the next beat or bar: clicked ones, columns, scenes and pads on a controller
- [x] Solo a layer: only that one is seen, Auto included
- [x] Cues: the clips with their levels, the colours, the master and Auto, saved under a name, gone back to with a click or in order with G or a pad
- [x] Settings that move by themselves: with the beat, the drums, the sound or a knob, for every number of an effect, a clip's speed, a layer's level and its effects
- [x] Skip and Never use on a pad

**Auto**
- [x] Looks in an order of your own, part by part: drag the cards on the Looks page
- [x] Rules for each group: what Auto may play on it, in which parts of a song, in which colours and how bright
- [x] The lights stay on when a group is added or taken away while Auto plays: they went dark until the next look

**Lights**
- [x] Moving heads: colour wheels (the colour nearest to the look's), gobos and strobe, move by move. Not tried on a real light yet
- [x] "Show pixel colours" on the Output page shows what each light really gets: strip effects, groups, the light test and blackout too
- [x] USB DMX adapters: ENTTEC's DMX USB Pro and those like it, and plain USB-to-DMX cables. Pulled out and put back, the lights carry on by themselves
- [x] DDP, for WLED, Falcon and other pixel controllers: all the LEDs in one go, with no universes to set
- [x] sACN: a priority for each output, another desk on the same lights merged in, and the lights handed over at once when Kickline stops

**The app**
- [x] A sound card that is missing or pulled out is found again by itself, and Live says which one it is
- [x] Kickline says when there is a new version, on Live while no music plays. On Windows it can put it in by itself when you close it
- [x] What's new, once after an update, with a way to each thing
- [x] What you put right in a track's parts belongs to that recording, not to every file of its name
- [x] Blackout ends a light test and a sweep too: they stayed on
- [x] Flash-safe holds while two tracks are mixed: their looks could flash up to twice as often together
- [x] In an order of your own, a long drop goes to the next look: it turned and recoloured each one first
- [x] A cue says "Last" when a mute or a solo hides it
- [x] Diagnostics: long lines stay in their own column

### v0.15.4: moving heads, and a player for a track's parts

Played on Windows with Mixxx. Not played with on the Mac or on real lights yet.

- [x] Moving heads: aim them, positions, limits (kept out of people's eyes), ten moves on the beat that Auto picks by the part of the song, and their beams on the stage preview. **Not tried on a real light yet**
- [x] Lights with only a shutter to dim them with go dark when they should (86 kinds of moving head stayed lit)
- [x] Listen to a track while you put its parts right, round and round if you like, with the lights it gets beside it; in the headphones during a set

### v0.15.3: put a track's parts right, and steadier lights

Played on Windows with Mixxx for 47 minutes, 15 tracks. Not played with on the Mac or on real lights yet.

- [x] Put a track's parts right: mark a stretch of its waveform and say it's a groove, melodic, a build-up or a drop. Kept for the track, whichever program plays it
- [x] An error on one of the pages no longer stops the lights: the window goes back to Live and says so. If Live itself is what fails, a plain page with Blackout takes its place until it works again
- [x] Lights sent at the full 44 frames a second (it came out as 41 to 43)
- [x] The next track from rekordbox, or Mixxx without the add-on, measured on 101 recorded mixes: known 7.5 seconds in as a rule with rekordbox, and up to half a minute in long Mixxx fades, where it is too faint to tell for sure any sooner. It is listened for every second now; any quicker and wrong names came up
- [x] Crash reports say the build, the page that was open and the line of code (checked on a Windows machine; no real crash seen yet)

### v0.15.2: modifiers, and a track lit as one piece

Played on Windows with Mixxx. Not played with on the Mac or on real lights yet.

**Looks**
- [x] Modifiers on top of any look, one group in a look, or a layer: mirror, rotate, reverse, repeat, zoom, pump on the kick, trails, chops on the beat
- [x] How often each look plays (less, normal, more), and which drops a drop look is for (any, not the biggest, only the biggest)
- [x] A bigger search on Looks and Effects (Ctrl+F). On Looks it also finds the effects in a look, and the parts of a song

**Through a track**
- [x] Just before a drop the lights go, or only the eyes stay, on tracks Kickline knows: 16 of 17 drops in the last recorded set, and Auto was off for the other
- [x] A long drop keeps its look: the other way round, then in other colours, before another takes over
- [x] A theme for each track: one kind of movement and its colours come back in every part
- [x] The lights follow the bass knob: low while the bass is out, a hit when it slams back in. With the Mixxx add-on by the knob itself, otherwise by the sound of a recognised track

**On the beat**
- [x] Every kick in the drops of a known track: 58% of the beats had one before, over 21 recorded sets
- [x] A long drop turns after 16 bars. It was often 15: a drop that landed a moment before the bar line counted from the bar just ending
- [x] Colours change with the look on the eight-bar line, not a bar after it
- [x] A beat grid that rekordbox lost in the middle of a track goes straight on with the music (Fight For Something: 112 instead of 150 BPM through a whole drop). Real changes of tempo stay
- [x] With the Mixxx add-on, the lights go calm a second after Mixxx stops, not twelve
- [x] Flash-safe limits chops on your own layers too

**The app**
- [x] More room: Design, Looks and Effects have the whole window, and Setup's list fits without scrolling
- [x] One DMX button that says whether the lights are being reached, with Record and Blackout as icons beside it
- [x] Output and Design show the whole rig, whatever the window's size
- [x] Kickline opens once: opening it again brings the open one to the front
- [x] Performance mode in a small window: the words and buttons no longer run into each other on a stage with looks of its own
- [x] The guide's pictures and words brought up to date

### v0.15.1: Mixxx, better mixes, a softer look

Not played with on the Mac or on real lights yet.

**Mixes**
- [x] The next track named after about 3 seconds of sound, and its own look and colours faded in over the mix
- [x] Both tracks followed until the mix is over; a finished track let go of within a second in the Mixxx mixes recorded so far
- [x] A track playing alone isn't taken for a mix
- [x] The same bars coming round again in a track don't move the lights to the wrong place
- [x] The tempo of a pitched deck read from the whole sound, not only the kicks
- [x] The lights keep the part they were in for up to 7 seconds between two tracks
- [x] The lights go over once the old track starts to fade, up to 8 seconds sooner in recorded Mixxx mixes
- [x] A track lost in a mix is followed until the next one has a name
- [x] The next track named under an intro that repeats itself, and after a track that was faded in slowly (4 of 14 mixes showed none; 2 of those 4 do now)
- [x] rekordbox's own samples are never taken for a track

**By ear** (tracks Kickline doesn't know, measured on 34 of the DJ's own)
- [x] The tempo from the whole sound, not only the kicks: right 94% of the time, was 72%
- [x] The beat where it belongs 85% of the time, was 53%
- [x] Tempos up to 206 BPM; nothing over 180 could be heard before
- [x] The last track rekordbox logged no longer limits the tempo of another one
- [x] A groove is shown as a drop less often: 35% of the time, was 58%
- [x] Build-ups are shown: about a third of them, none were

**Auto**
- [x] Looks for one stage, each saying what every group does, saved in the stage profile; Auto plays one about every third look (Looks › This stage)
- [x] A button for each of them in Performance mode, and they come first among the scenes
- [x] A slower track (132 to 144 BPM) between hard dance tracks no longer turns the style to Trance
- [x] Build-ups of a known track peak on the drop, whatever their length
- [x] "Drop in 4 bars" in Auto's column
- [x] The biggest drop gets the biggest look: the strongest looks and the whole rig are kept for it, and the drops before it hold back
- [x] With the Mixxx add-on, the two tracks' looks blend with the crossfader, each on its own beat and in its own colours

**On the beat**
- [x] Tracks that change speed: the stretches at another tempo get their own beats (RAGE 29% to 86% right, Teddy Specter's L'amour Toujours 11% to 82%)
- [x] A beat grid that wanders in a track's intro follows the rest of the track (Mozart sped up to 155 BPM for 8 seconds)
- [x] On Windows the lights go before other programs, so a busy computer no longer holds them up

**Installing**
- [x] The Windows installer closes Kickline if it's open, and the show is saved first
- [x] The Music page tidied: source, what is heard, your tracks, beat and timing, and the rest under Advanced. Everything on it is kept for next time
- [x] Kickline opens again after being closed while minimised (it stopped at every start)

**When the music stops**
- [x] On Windows the lights go calm about 15 seconds later. They held on to the last sound: a drop went on for 16 minutes with nothing playing

**On screen**
- [x] The next part of the track shown ahead on the waveform, and the next track's waveform under the one playing
- [x] A waveform strip in Performance mode
- [x] On Windows, the window's buttons are in Kickline's own top bar; the bar in Windows' colours is gone
- [x] New effects are a dot beside Effects, not a badge
- [x] The beat stops showing when the music does
- [x] A softer look: blue-black instead of black, amber instead of yellow, rounder corners, a thin line round every card and button. The old colours are there as **High contrast**
- [x] The show's name no longer covers the **Setup** button with DMX on

**Mixxx**
- [x] Sets played from Mixxx are followed by their sound, for tracks that are also in the rekordbox library
- [x] Mixxx's own library: its tracks are recognised and followed without being in rekordbox. The "1" of the bars, the waveform and the song parts are worked out from the music file, and a grid half a beat out is put right (98% the same parts as from rekordbox, over 14 tracks)
- [x] Mixxx's history: what it plays shows within seconds
- [x] An add-on for Mixxx, put in its folder with a button on the Music page. Mixxx then says itself which track each deck plays, where it is in it and where the faders are: the next track is named as soon as it is loaded, and the lights go over with the faders. Kickline listens when it isn't there, when it stops, and when another track is heard. (Windows needs loopMIDI. Played live for 33 minutes on the Windows PC: 9 of 9 mixes right, the next track's name up at least 1 min 44 s before each mix that could be timed. Not tried on the Mac)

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
- [x] Effects library: new effects with no app update; 32 so far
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
 Audio / BPM    ──►    layers[] ─ clips[] ─ generator    fixtures[] ─ points  sACN, DDP
                       effects[] ─ blend ─ opacity       profile → channels   USB DMX
                       clock (beats) ─ master            canvas sample → DMX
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
