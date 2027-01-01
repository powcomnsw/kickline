[← Auto mode](07-Auto-mode.md) · **8. Performing live** · [Next: Setting up your lights →](09-Setting-up-your-lights.md)

# 8. Performing live

Everything you need during a set is on the **Live** page.

## Before the doors open

1. Click **DMX off** in the top bar. It should turn green and say **DMX sending**.
2. Play a track and watch the waveform and the **Stage preview** move.
3. Press **A** if you want Kickline to drive.
4. Click **Record** (the red dot) if you'd like to tune the lights afterwards.

> **DMX sending / failing / dead** – if a cable gets pulled or a
> controller stops answering, this turns red and blinks straight away, so you
> find out before the crowd does. Plug it back in and output **resumes by itself**.

## Hold to build

Hold the big yellow button, or hold **Space**: the lights build up. Let go: the
drop lands. It works in every mode, whatever Auto is doing.

## Cut the bass

With Auto on, turn the bass down on your mixer and the lights go low. Slam it back in
and they hit. More in [Auto mode](07-Auto-mode.md#your-bass-knob).

## Scenes

Scenes are the ready-made looks Auto uses, grouped by part of the song (Groove,
Melodic, Build-up, Pause, Drop). Each one moves on a small picture of your own
lights. With Auto on, open them with **Scenes ›**. Looks you made for this stage come first.

![Scenes open under the stage](images/scenes.png)

| Auto is… | Clicking a scene |
|---|---|
| **On** | Plays it now. Auto goes back to choosing after a few bars, or with the next part of the song |
| **Off** | Puts it into your own layers, where you can change it. Nothing of yours is written over |

## Cues

A cue is what plays now, saved to come back to with one press: your clips with
their levels and mutes, the colours, the master, and whether Auto was on. Click
**Cues** beside **Scenes**.

![Three cues under your layers](images/cues.png)

| To… | Do this |
|---|---|
| Save what plays now | **+ Save this as a cue**, then type its name |
| Go to a cue | Click it |
| Go to the next one | **Go**, or press **G**, or a pad on your controller |
| Change the order | Drag it to another place |
| Rename it, set it to what plays now, or delete it | Right-click it |

Cues go by the same **At once / On beat / On bar** as your clips
([where to set it](05-Clips-and-layers.md#start-on-the-beat)), and the whole cue goes over
together. A clip that plays already plays on. You can move clips and layers about
afterwards: a cue still finds them. The stage mix isn't part of a cue.

**Now** marks the cue that plays. Start another clip, mute or solo a layer, or pick other
colours, and it says **Last** instead: that is where **Go** counts from. Moving a fader doesn't
change it, nor does muting a layer that shows nothing.

## Stage mix

![The Stage mix faders](images/stage-mix.png)

| Fader | What it does |
|---|---|
| **Left / Centre / Right** | Dim the lights whose group has that role (set on the **Design** page) |
| **A / B** | Crossfade between layers on Deck A and Deck B (set each layer's Deck in its settings) |

The button says **changed** when any of them isn't at its usual place.

## Performance mode

Press **P** for a page you can read from two metres away.

![Performance mode](images/perform.png)

It shows the part of the song, the look, when the next one comes, the tempo and your
lights, with the colours, **Blackout**, **Hold**, **Skip** and **Hold to build** as big buttons. **P** or **Esc**
takes you back.

The looks made for this stage (**Looks › This stage**) have a button each, up to six:
one press plays that look now, in any part of the song. Auto goes on after a few bars; with Auto off it stays.
With more than six, set the ones you want here to **More** on the Looks page.

## Set history

**Set history ›** in Auto's column is a coloured timeline of what Auto has played
this set, with the drops marked. Hover over it to see each look, its colours, and why it
came: the part changed, its bars were up, you pressed Skip.

## Before doors: Ready

**Ready** on the Live page (or **Not ready**, in orange) opens five lines: your lights, their
addresses, DMX, the music source, and Auto. What needs you says so. No music yet is fine.

While music plays, **DMX off** is red, and switching DMX off, **New show** and **Open** ask first.

## Quick controls

| | |
|---|---|
| **Blackout** | **B**, or the Blackout button. Press again to bring the lights back. It ends a light test and a sweep too |
| **Master** | The Master slider in the top bar dims everything |
| **Hold the look** | **H** keeps Auto on what it's showing, until you press it again or the music stops |
| **Next look** | **S**, **Skip** in Auto's column, or a pad |
| **Never this look again** | **Never use** in Auto's column, or a pad. **Undo** beside it brings the look back |
| **Next colours** | **C**, or a pad. Each palette can have a pad of its own |
| **Flash-safe** | **F**, or a pad |
| **Tap tempo** | **T**, or **Tap** on the Live page, on the beat, while nothing else sets the tempo |
| **Performance mode** | **P** |
| **Just the lights** | **W** for Watch |

All shortcuts are on the [Keyboard shortcuts](Keyboard-shortcuts.md) page.

## MIDI and OSC controllers

Go to **Setup › Controllers**.

![Setup › Controllers](images/setup-controllers.png)

**MIDI controller** (pads, knobs and faders):

1. Plug your controller in and pick it from the **MIDI** list.
2. Next to a control (Master, Left fader, Blackout, Hold to drop, Play column 1…), click **Learn**.
3. Move the knob or hit the pad you want to use. Done.

Good ones for pads: **Hold Auto's look**, **Skip to another look**, **Colours 1** to **8** and **Never use
this look**. **Energy** goes well on a knob. (A pad that is hit twice in a row by accident counts once for *Never use*.)

**OSC** (TouchOSC and similar apps on a phone or tablet):

1. Tick **Listen on port** and set the port your app sends to.
2. These addresses work with no setup: `/kickline/master`, `/left`, `/centre`,
   `/right`, `/crossfade`, `/blackout`, `/drop`, `/tap`, `/auto`, `/hold`, `/skip`,
   `/never`, `/energy`, `/flash-safe`, `/colours/next`, `/colours/1`…, `/column/1`…, `/cue/next`, `/cue/1`…
3. Tick **Send fader positions to** and enter your tablet's address so its
   faders move when Kickline's do.

A knob can also move **one setting of an effect**, a clip's speed or a layer's
opacity: click the wave button beside the setting and choose **Knob**
([how](05-Clips-and-layers.md#let-a-setting-move-by-itself)).

Your controller settings are saved with the show.

## For safe live shows

- Set each controller's **Network port** to the adapter it's plugged into (in
  Setup › Output). Kickline then only sends there, and if the adapter is pulled
  out it keeps trying and **resumes by itself** when it's back.
- Kickline sends to the lights on its own high-priority thread, even when the
  window is hidden.
- Turn on **Flash-safe** in Auto if strobing is a problem at your venue. It keeps strobes out and
  holds back what pulses over all the lights. It's a help, not a guarantee: something that runs
  along the lights can still pass one more than three times a second.

---
[← Auto mode](07-Auto-mode.md) · [Next: Setting up your lights →](09-Setting-up-your-lights.md)
