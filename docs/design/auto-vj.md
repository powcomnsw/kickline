# Auto VJ: Kickline runs the whole set by itself

Status: **built and released, not yet proven on the rig** (27 December 2026,
v0.15.2). Phases 0 to 5 are in the app except where the table below says so. What is
marked "test build" here is in v0.15.2.

This is the working plan: where Auto stands, what's next, and the rules that
still hold. The first plan (27 November 2026), with its reasoning and the
approaches turned down, is in this file's git history. The plan for more effects is
done, through the effects library: [effects.md](effects.md).

## Intent

Kickline is one DJ's tool for his own LED rig. He wants to start rekordbox,
connect it, and have Kickline light the whole night the way a good VJ would,
without touching it:

- It hears the music correctly: tempo, the beat, the "1" of the bar, and which
  part of the song is playing.
- Each part of a song gets its own kind of effect, by rule. Chases belong to a
  build-up, flashes to a drop.
- It doesn't repeat itself. The second drop looks a little different from the
  first, and the same for every other part.
- It lights the stage as the shape it is. The stage changes from show to show.
- It never falls over mid-set.

His music is hard techno and hardstyle, 145 to 206 BPM.

## Where it stands

| Phase | State | Still open |
|---|---|---|
| **0. Evidence** | Done. Session and set recorders, replay tools, and tests that gate the Mac build | |
| **1. The clock** | Done, and gone further than planned: tracks are recognised by their sound | Tempo just after a mix (next step 2). The first plan's numbers (beat within 30 ms) were never measured as such |
| **2. The playbook** | Done. 53 looks, shuffled so none repeats back to back; stars, previews, Hold, Skip, Never use, and an order of your own for each part | |
| **3. Stage roles** | Done. Outline, Eyes, Path, Left, Right, Centre, Fill; path order; suggestions; face and dragon examples; rules for each group | |
| **4. Effects** | Done. 31 built-in effects, and 32 more in the effects library. Modifiers on top of any look, group or layer (0.15.2) | |
| **5. Solid** | Built. 20 minutes of music run in every Mac build, idle look, recovery from an engine error, Show mode, a ready-or-not check | One full set on the rig without touching the app |

### What the recordings say

The newest recordings are from the Windows PC, with no lights.

| | Measured |
|---|---|
| Time the lights followed the track itself | 97% (last set, build 175) |
| Next track found while the old one still plays | 4 of 6, about 6 to 8 s into the blend (build 172) |
| Look changes just before a part change | 18 in one set, then none after the fix |
| Agreement with the kick, parts from the music file | 91.2% (11 tracks) |
| Agreement with the kick, by ear | 87.0% (same tracks) |
| Time more than 2% off the tempo after a matched blend | 12 to 14 s, was 20 to 23 s (0.15.0) |
| Beats more than 40 ms off, four rekordbox sets replayed | 4% of the time (build 190) |
| Tempo more than 1% off just after a change of track, same sets | 10% of the time (build 190; 8% on 188) |
| Lights over to the next track, five Mixxx mixes | within 1 s (build 188) |
| Dark just before a drop, 18 minutes with Mixxx (build 217) | 16 of 17 drops; Auto was off for the other |
| Beats in the drops of known tracks with a kick heard, 21 sets | 58%. The beat stands in for the rest since 0.15.2 |

**Not measured yet:** any of the 0.15 work on the Mac or on real lights.

## What changed from the first plan

- **Link leads while it agrees with the music.** The plan said the audio always
  wins. In use, rekordbox's own beat was steadier than anything heard. Link is
  dropped after 4 seconds of disagreeing and taken back after 2 of agreeing.
- **Why Link misread the music:** rekordbox can have Link on with its decks off
  it. Link then holds an old tempo.
- **Tracks are recognised, not only listened to.** Kickline reads the rekordbox
  library, makes a sound print of each music file, works out the track's parts
  ahead of time, and finds the place in it by sound. Listening is the fallback.
- **Blends.** The track that's playing is taken out of the sound, and the next one
  is looked for in what is left. The lights go over to it when it has the bass. In the
  test builds its look and colours fade in over the mix.
- **Hard dance has rules of its own**, from the DJ's definitions: a groove is the
  kick running with no big bass or lead; melodic is where the kick stops.
- **Between tracks** the lights go to calm looks he can choose.
- **Windows** is supported. It was out of scope.

## Next

The order across the whole app is in [the roadmap](../../ROADMAP.md#next). These are
the steps of this plan; the "done when" lines are proposals. Both others that were proposed there,
the biggest drop getting the biggest look and looks that blend with the crossfader,
are in since 0.15.1.

**1. Prove it on the rig.** A recorded set on the Mac with rekordbox and the
lights. Everything after this is guesswork without it.
*Done when:* a set of an hour or more runs without touching the app, with no
freeze and no lost output, and he says what looked wrong and when.
*Needs the DJ.*

**2. The right tempo through a matched blend.** rekordbox brings a track in at the
old track's speed, then the deck slides back to its own over about 10 seconds.
0.15.0 follows about 1% per 2 seconds, so it trails behind.
*In test build 190:* the speed is read from where the whole sound was found over the
last few seconds. One pitched track wobbles a fifth as much as before; another still
wobbles in its first half minute.
*Already tried:* letting the finder jump to whichever speed fits best. It was worse.
*Done when:* on the recorded blends, the tempo is more than 2% out for under 5
seconds.

**3. Build-ups that peak on the drop.** Built, in the test builds since 182. For a
track it knows, the ramp reaches its top on the last beat before the drop, whatever
the length. By ear it still takes 8 bars.
*Left to do:* the DJ sees it on the lights and agrees.

**4. Signature looks.** Built, in the test builds since 196. A few looks that belong to one stage, saved in its stage
profile and added to a part's list only on that stage.
*Done when:* loading the dragon brings its own looks, and loading another stage
takes them away again.

**5. By ear, for tracks it doesn't know.** Two known weak spots: most
build-ups read as a breakdown, and a groove with a heavy kick can read as a drop.
(Both better in test build 194.)
*Done when:* agreed with the DJ after step 1. If nearly every track is recognised
on the rig too, this may not be worth doing.

**6. Only what the crowd hears.** Check whether the headphone cue gets into the
sound captured from rekordbox. If it does, capture only the main outputs.
*Needs the DJ:* a minute of recording with a track cued in the headphones.

## How it works

### Hearing the music

- **One place decides the clock** (`lumen-core/src/clock.rs`): Link while it agrees
  with the music, then the recognised track's own beat grid, then the beat tracker,
  then the last tempo. With nothing to go on, Auto keeps to looks that need no beat.
- **Two beats.** The *analysis* beat is lined up with the sound as it arrives, for
  hearing the parts. The *render* beat is moved earlier so the lights land on the
  sound.
- **Parts** come from the track when its place is known (`trackparts.rs`), and by
  ear when it isn't (`sections.rs`). What the DJ has put right goes over them
  (`my_parts.rs`, kept by the music file's name and length).
- **Set memory** (`set.rs`): bars in the phrase, drops so far, a new track.

### The playbook

- A **move** is one effect, its colour slot, level and ramp. A **look** is up to
  three moves: a wash, motion and an accent (`playbook.rs`).
- Each part has a list, used as a shuffled bag: every look plays once before any
  repeats, starred ones twice. The same seed and music give the same show.
- A drop lands with an impact that eases off. In a long part, looks change on
  phrase lines, and never within four bars of a part change it can see coming.
- Effect files switched on for Auto take turns with the looks.

| Part | Family | Looks |
|---|---|:-:|
| Groove | steady motion on the beat: sweeps, meteors, dashes, alternates | 13 |
| Melodic | slow and soft: breathing, slow washes, twinkle | 10 |
| Build-up | chases and fills that speed up and tighten | 10 |
| Pause | dark, one small element at most | 10 |
| Drop | strobes, flashes and bursts on the kick, and effects driven by the bass | 10 (2 strobe) |

### Over a whole track

`choreography.rs`, asked for on 27 December. All on by default, each with a switch.

- **Before a drop:** dark, or only the eyes, from one, two or four beats ahead until it lands. Over
  his 20 newest recordings (7 hours): 325 of 343 drops of known tracks, and once with no drop after it.
- **A long drop develops:** turned round, then in the next colours, then another look.
- **A theme:** the first look of a part is of the track's kind of movement; the rest of
  the shuffle is as before. Two drops in a row still never look the same.

### Stage roles

- One role per group, saved with the show and the stage profile. An effect goes to
  the role it was written for, and falls back until something lights
  (`roles.rs`). Kickline suggests roles; the user accepts them.
- **What moves with a stage profile:** the rig, groups, roles, palettes and the
  colours and brightness for each part. **What stays with the show:** which looks
  are on, stars, and Auto's settings.

## Rules that still hold

- Auto must never look random, and two drops in a row must never look the same.
- Nothing strobes with flash-safe on: 3 flashes a second at most. At least six drop
  looks must work with it on.
- He never has to touch the app mid-set to keep it looking right.
- Link is never required, and a bad Link session can't wreck the beat.
- Every look lights something on every stage, with roles or without.
- Old shows and stage profiles open. Every new saved field has a default, and a
  test loads an old show.
- `lumen-core` stays free of files, network and windows.
- One engine tick stays under 5 ms on the example stage in a release build.
- No fix by guessing: reproduce it from a recording first.
- British spelling and plain words on screen.
- No machine learning and no heavy new dependencies.
- Kickline doesn't guess a theme from the music. The theme is the stage's shape, and
  the user tags it.

## What the DJ has said

- LINK is on for every deck he plays (27 Nov).
- Real strobes are wanted in drops, together with effects that work with the bass
  (27 Nov).
- There is no fixed rig. The stage changes, and changing it must be easy (27 Nov).
- Better on its own, with no helper program for rekordbox (24 Dec).
- Every new effect gets a preview video before it's published (24 Dec).
