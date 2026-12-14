[← Auto mode](07-Auto-mode.md) · **8. Performing live** · [Next: Setting up your lights →](09-Setting-up-your-lights.md)

# 8. Performing live

Everything you need during a set is on the **Play** screen.

## Before the doors open

1. Click **DMX ON** in the top bar. The status next to it should say **OUTPUT LIVE** in green.
2. Check the **state line** at the top right says the show is running. If it says something is wrong, it says what in plain words.
3. Play a track and watch the waveform and **What the lights get** move.
4. Switch **Auto** on (**A**) if you want Kickline to drive.

> **OUTPUT LIVE / PARTLY FAILING / DEAD** – if a cable gets pulled or a
> controller stops answering, this turns red and blinks straight away, so you
> find out before the crowd does. Plug it back in and output **resumes by itself**.

## The Mix card

![The Mix card and drop button](images/play.png)

| Control | What it does |
|---|---|
| **Left / Centre / Right** | Dim the lights whose group has that role (set in Set up › Stage) |
| **A ↔ B** | Crossfade between layers on Deck A and Deck B (set each layer's Deck in its settings) |
| **HOLD TO BUILD, RELEASE TO DROP** | Hold it (or hold **Space**): the lights build up. Let go: the drop lands |

## Scenes

**Scenes**, under the clip grid, are the looks Auto knows, grouped by part of the
song (Groove, Melodic, Build-up, Pause, Drop). Click one to play it now. The
colour bar on each comes from the look.

## Set so far

A coloured timeline of what Auto has played this set, with the drops marked.
Hover over it to see each look and its colours.

## Quick controls

| | |
|---|---|
| **Blackout** | **B**, or the Blackout button. Press again to bring the lights back |
| **Master** | The Master slider in the top bar dims everything |
| **Hold the look** | **H** freezes Auto on what it's showing |
| **Tap tempo** | **TAP** in the top bar, on the beat |
| **Full-screen lights** | **W** for Watch |

All shortcuts are on the [Keyboard shortcuts](Keyboard-shortcuts.md) page.

## MIDI and OSC controllers

Go to **Set up › Controllers**.

![Set up › Controllers](images/setup-controllers.png)

**MIDI controller** (pads, knobs and faders):

1. Plug your controller in and pick it from the **MIDI** list.
2. Next to a control (Master, Left fader, Blackout, Hold to drop, Play column 1…), click **Learn**.
3. Move the knob or hit the pad you want to use. Done.

**OSC** (TouchOSC and similar apps on a phone or tablet):

1. Tick **Listen on port** and set the port your app sends to.
2. These addresses work with no setup: `/kickline/master`, `/left`, `/centre`,
   `/right`, `/crossfade`, `/blackout`, `/drop`, `/tap`, `/auto`, `/column/1`…
3. Tick **Send fader positions to** and enter your tablet's address so its
   faders move when Kickline's do.

Your controller settings are saved with the show.

## For safe live shows

- Set each controller's **Network port** to the adapter it's plugged into (in
  Set up › Output). Kickline then only sends there, and if the adapter is pulled
  out it keeps trying and **resumes by itself** when it's back.
- Kickline sends to the lights on its own high-priority thread, even when the
  window is hidden.
- Turn on **Flash-safe** in Auto if strobing is a problem at your venue.

---
[← Auto mode](07-Auto-mode.md) · [Next: Setting up your lights →](09-Setting-up-your-lights.md)
