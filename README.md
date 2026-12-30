<p align="center">
  <img src="docs/brand/banner.png" alt="Kickline: sound-reactive DJ lighting and pixel-mapping software" width="100%">
</p>

<p align="center">
  <a href="https://github.com/powcomnsw/kickline/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/powcomnsw/kickline?style=flat-square&color=ff8a1f&label=download"></a>
  <a href="https://github.com/powcomnsw/kickline/actions/workflows/macos.yml"><img alt="Mac build" src="https://img.shields.io/github/actions/workflow/status/powcomnsw/kickline/macos.yml?style=flat-square&label=mac%20build"></a>
  <img alt="macOS 11+" src="https://img.shields.io/badge/macOS-11%2B-2a2018?style=flat-square">
  <img alt="Licence" src="https://img.shields.io/badge/licence-MIT%20%2F%20Apache--2.0-2a2018?style=flat-square">
  <img alt="Written in Rust" src="https://img.shields.io/badge/rust-egui%20%2B%20wgpu-2a2018?style=flat-square">
</p>

<p align="center">
  <b><a href="https://github.com/powcomnsw/kickline/releases/latest">Download for Mac or Windows</a></b>
  &nbsp;·&nbsp; <a href="docs/wiki/README.md">User guide</a>
  &nbsp;·&nbsp; <a href="#quick-start">Quick start</a>
  &nbsp;·&nbsp; <a href="#a-look-around">A look around</a>
  &nbsp;·&nbsp; <a href="#features">Features</a>
  &nbsp;·&nbsp; <a href="#reporting-problems">Report a problem</a>
</p>

---

**Kickline is sound-reactive DJ lighting and pixel-mapping software.** It's free,
open source, and made for DJs who run their own LEDs, on Mac and Windows.

It listens to your set, works out where the drop is, and runs your strips, panels
and lights in time with it over Art-Net, sACN, DDP or a USB DMX adapter. Let **Auto**
drive the whole night, play the clips yourself, or do both at once.

> **New name.** Kickline used to be called Lumen. From 0.7.0 the app carries the new
> name and icon, and moves your Lumen projects and settings across by itself. macOS
> asks for its permissions (microphone, Local Network, audio recording) once more.

<p align="center">
  <img src="docs/wiki/images/play.png" alt="Kickline's Live page during a drop: two LED panels, a matrix, a triangle and a square lit up, with Auto beside them" width="100%">
</p>

## Quick start

1. **Install.** Download the `.dmg` from [Releases](https://github.com/powcomnsw/kickline/releases/latest),
   drag the app into Applications, then right-click it and choose **Open** the first time
   (it isn't signed by Apple yet; see [first launch](packaging/macos/INSTALL.txt)).
   On Windows, download `Kickline-<version>-Setup.exe` and run it. It isn't signed
   either, so Windows shows "Windows protected your PC": choose **More info**, then
   **Run anyway**. The Windows build hasn't been tried with real lights yet.
2. **Setup guide.** It opens the first time: it finds your controller, asks what
   lights you have (strips, panels or anything from the library), then lets you
   **test each light** for colour order and wiring direction. About five minutes.
3. **Sound.** Go to **Setup › Music**. On a Mac, click **Use rekordbox (direct)**. On Windows,
   pick the device rekordbox plays through, marked **(loopback)**. No music handy? **Demo beat**
   plays a little track with a build-up and a drop.
4. **Play.** Go to **Live** and press **A**: Auto runs the lights. Turn on **DMX** in the top bar
   when you want the real lights to follow. Your show **saves by itself**, and **⌘Z**
   (Ctrl+Z on Windows) undoes anything.

Want to see a full rig first? Click **Design**, scroll down on the right and click **Start a show from the example stage**.
The **[user guide](docs/wiki/README.md)** walks through everything step by step.

## A look around

The blue numbers on each picture match the table under it.

**Play the show:** [Live page](#1-the-live-page) · [Auto](#2-auto) · [Scenes](#3-scenes) · [Clips over Auto](#4-your-own-clips-over-auto) · [Auto off](#5-auto-off) · [Performance mode](#6-performance-mode) · [Watch](#7-watch)<br>
**Effects:** [Add one](#8-add-an-effect) · [Library](#9-effects-library) · [Make your own](#10-make-your-own-effect)<br>
**Set up:** [Looks](#11-looks) · [Lights](#12-your-lights) · [Groups](#13-groups-and-song-parts) · [Music](#14-music)

### 1. The Live page

**This is where you spend the show.** The lights get the most room, and Auto sits beside them.

![The Live page with numbered parts](docs/wiki/images/tour-play.png)

| # | Part | What it's for |
|:-:|---|---|
| 1 | **Pages** | **Live** to play. **Design** for groups and the stage, **Looks** for what Auto may play, **Effects** for new effects, **Setup** for lights and music |
| 2 | **Show and Master** | The show's name (a tick means saved; click it for New, Open and Undo). **Master** dims everything |
| 3 | **DMX, Record, Blackout** | **DMX** must be on before real lights change, and says whether they're being reached. The **red dot** records the set: what Kickline heard and did. The **crossed-out bulb** is Blackout: every light off |
| 4 | **The track** | The track Kickline recognises, how far in it is, and how sure it is: **By ear**, **Checking the track…** or **Following the track** |
| 5 | **Tempo and menus** | **Link** locks to rekordbox, **Tap** sets the tempo by hand, the dots count the beat. **Ready** says what's still missing. Then **Music**, **Lights**, **Watch** and **Perform** |
| 6 | **The music** | The last bars, what comes next once the track is known, the BPM, and the part of the song: **DROP** here |
| 7 | **Stage preview** | Your rig, showing what the lights are doing. **Preview only** means DMX is off |
| 8 | **Colours** | Click a palette and the whole show recolours |
| 9 | **Stage mix and Scenes** | Faders for left, centre, right and A / B, and every ready-made look |
| 10 | **Auto** | What Kickline is playing, and how it should behave |
| 11 | **Hold to build** | Hold it and the lights build. Let go and the drop lands |

→ [Find your way around](docs/wiki/04-Find-your-way-around.md) · [Performing live](docs/wiki/08-Performing-live.md)

<br>

### 2. Auto

**Press A and Kickline runs the lights itself,** staying calm in a breakdown and
going full power on the drop.

![The Live page with Auto's column numbered](docs/wiki/images/tour-auto.png)

| # | Part | What it's for |
|:-:|---|---|
| 1 | **Auto on, style, Looks** | Switch Auto on or off, pick the style of music (or leave it on Auto-detect), and choose which looks it may play |
| 2 | **Auto only / With my layers** | Auto by itself, or underneath clips you play yourself |
| 3 | **Live now** | The part of the song, the look that's on, and when the next one comes |
| 4 | **Hold, Skip, Never use** | Keep this look, move on now, or switch it off for good |
| 5 | **How it behaves** | **Energy**, and how often looks change |
| 6 | **Set history** | A coloured timeline of what Auto has played |
| 7 | **What each part of the rig is doing** | Opens a list of the effect on every group |
| 8 | **Flash-safe, Lock colours** | No strobes from Auto, and no colours but the ones you picked. Always in sight, in a small window too |
| 9 | **Hold to build** | Your own build and drop, whenever you want one |

→ [Auto mode](docs/wiki/07-Auto-mode.md)

<br>

### 3. Scenes

**Every look, ready to click.** Press **Scenes ›** under the stage.

![Scenes open under the stage](docs/wiki/images/tour-scenes.png)

| # | Part | What it's for |
|:-:|---|---|
| 1 | **Part of the song** | Which looks to show. **Cues**, beside Scenes, has what you've saved |
| 2 | **The looks** | Each one moves on a small picture of your own lights. Click it to play it now; Auto carries on by itself after a few bars |
| 3 | **My layers** | Get a column of your own clips ready |
| 4 | **Close scenes** | Give the stage its room back |

→ [Performing live](docs/wiki/08-Performing-live.md#scenes)

<br>

### 4. Your own clips over Auto

**Play clips yourself while Auto fills in underneath.** Press **With my layers**.

![Your layers on top of Auto](docs/wiki/images/tour-layers.png)

| # | Part | What it's for |
|:-:|---|---|
| 1 | **With my layers** | **Auto only** beside it takes you back. **Steps back to** sets how bright Auto stays while a clip of yours plays |
| 2 | **Your layers** | Each row is a layer, each box a clip. Click to play, right-click to change, **+** to add |
| 3 | **Columns** | Play a whole column. **At once**, at the left, can be the next beat or bar instead |
| 4 | **One layer** | Click its name for settings. Beside it: which lights it plays on, its level, **S** to solo and **M** to mute. Drag it by the dots to move it |
| 5 | **Stage mix** | Left, centre, right and A / B faders |
| 6 | **What's on top of what** | Your clips, and what Auto is playing under them |
| 7 | **Scenes** | Pick what plays underneath |

→ [Clips and layers](docs/wiki/05-Clips-and-layers.md)

<br>

### 5. Auto off

**Everything by hand.** Press **A** again and your layers and the scenes have the page.

![The Live page with Auto off](docs/wiki/images/tour-off.png)

| # | Part | What it's for |
|:-:|---|---|
| 1 | **Auto off** | Press it (or **A**) to turn Auto on. The badge on the right is the part of the song Kickline hears |
| 2 | **Your layers** | Click a clip to play it, drag it to move it, right-click to change it |
| 3 | **+ Layer**, and when clips start | Add an empty layer. The menu beside it starts clips at once, or on the next beat or bar |
| 4 | **Columns** | Play a column on every layer. **+** adds one |
| 5 | **Scenes** and **Cues** | With Auto off, a scene fills your layers with its clips, and you can change them from there. **Cues** keeps what you had on, to come back to with one click |
| 6 | **Colours** | Palettes |
| 7 | **Hold to build** | Hold, then let go for the drop |

→ [Clips and layers](docs/wiki/05-Clips-and-layers.md)

<br>

### 6. Performance mode

**The show, readable from across the booth.** Press **P**: the part of the song,
the look, your lights, the colours, Blackout and three big buttons. **P** or **Esc** goes back.

![Performance mode in a drop](docs/wiki/images/perform.png)

→ [Performing live](docs/wiki/08-Performing-live.md#performance-mode)

<br>

### 7. Watch

**Your rig and nothing else.** Press **W**. Handy on a second monitor, or for
trying a show with no lights plugged in. **W** or **Esc** goes back.

![The Watch page showing panels, a matrix, a triangle and a square](docs/wiki/images/watch.png)

<br>

### 8. Add an effect

**Click + in an empty slot** and this panel opens on the right.

![The effect browser](docs/wiki/images/tour-browser.png)

| # | Part | What it's for |
|:-:|---|---|
| 1 | **Effects library** | Opens the page of new effects you can get. The badge counts the ones you haven't seen |
| 2 | **+ Make your own** | Opens the effect maker |
| 3 | **Colour** | Follow a palette colour, or use a fixed one |
| 4 | **Kinds** | **Movement**, **On the beat**, **Along strips** and **Washes**. The tiles move, so you can see each one |

→ [Clips, layers and effects](docs/wiki/05-Clips-and-layers.md#add-an-effect)

<br>

### 9. Effects library

**New effects without updating the app.** Nothing is added until you press **Get**.

![The effects library with effect cards](docs/wiki/images/tour-library.png)

| # | Part | What it's for |
|:-:|---|---|
| 1 | **Search and filters** | Find by name, by what you already have, or by the part of the song it suits. **No strobing effects** hides the flashy ones |
| 2 | **Effect cards** | A moving preview, what it does, and the song parts it suits |
| 3 | **Get** | Adds the effect to your effect browser |
| 4 | **+ Make your own** | Jump to the effect maker |

→ [Get more effects](docs/wiki/05-Clips-and-layers.md#get-more-effects)

<br>

### 10. Make your own effect

**Pick a shape, how it moves and its colours.** No code. It plays to your music
while you build it.

![The effect maker building a spiral](docs/wiki/images/tour-maker.png)

| # | Part | What it's for |
|:-:|---|---|
| 1 | **Preview** | The effect, playing to your music. Your rig is drawn underneath |
| 2 | **Shape** | Rings, stripes, columns, flames, sparkles, spiral, frames or wash, with sliders to tune it |
| 3 | **Movement** | Which way it goes and how fast, in beats |
| 4 | **Reacts to** | Kick, snare, hi-hats, bass, the beat, or nothing |
| 5 | **Colour** | The clip's colour, your palette, rainbow or fire |
| 6 | **Checks** | **Try it on my lights**, a strobing check, and how heavy it is to run |

You don't start from a blank page. Pick the closest starting point, then change anything.

![Starting points for a new effect: shapes across your lights and along each strip](docs/wiki/images/effect-maker-start.png)

→ [Make your own effects](docs/wiki/05-Clips-and-layers.md#make-your-own-effects)

<br>

### 11. Looks

**Choose what Auto may play.** Every look, every effect you've added, and what
plays between tracks, all on one page.

![The Looks page](docs/wiki/images/tour-auto-looks.png)

| # | Part | What it's for |
|:-:|---|---|
| 1 | **Live now** | What's on, with **Hold**, **Skip** and **Never use** |
| 2 | **Part of the song** | Show the looks for one part. The number is how many are switched on. **Between tracks** is what plays when the music has stopped |
| 3 | **Show** | Only the ones that are on, played more, or from the library and made by you. **Turn shown on / off** switches everything in view. **Search** (Ctrl+F) finds looks by name, effect or part |
| 4 | **The looks** | The switch says whether Auto may play it. The bars say how often it plays: less, normal or more |
| 5 | **Close up** | The one you clicked, on your own lights. **Modifiers** (beside On or Off) put something on top: mirror, trails and more. **Try it on the lights now** plays it for real |

→ [Choose what Auto plays](docs/wiki/07-Auto-mode.md#choose-what-auto-plays)

<br>

### 12. Your lights

**Tell Kickline where your lights are.** Click **Setup**; the list on the left
reaches every page.

![Setup, Output page](docs/wiki/images/tour-output.png)

| # | Part | What it's for |
|:-:|---|---|
| 1 | **Setup pages** | Your lights (output, fixture library, moving heads, DMX values), the music, Auto, controllers, diagnostics and updates. **Theme** is at the bottom |
| 2 | **Controllers and fixtures** | **Find controllers** searches the network. Below it, every light and the universes it uses |
| 3 | **The stage** | Where each light sits. Drag to move, corner to resize, round handle to turn |
| 4 | **Settings** | For the light or controller you've picked: Art-Net, sACN, DDP or a USB adapter, universe, IP address |

→ [Setting up your lights](docs/wiki/09-Setting-up-your-lights.md)

<br>

### 13. Groups and song parts

**Split your rig into groups,** so a sweep can run across just the triangle while
a wash fills the panels. Click **Design**.

![The Design page](docs/wiki/images/tour-stage.png)

| # | Part | What it's for |
|:-:|---|---|
| 1 | **Groups and roles** | Name a group and give it a role (Fill, Left, Centre, Outline…) so Auto and the faders know what it is. **Rules** say what Auto may play on it |
| 2 | **Stage picture** | Click lights to add them to the chosen group |
| 3 | **Song sections** | Click one to try its look on the lights |
| 4 | **Looks** | The colours and brightness for each part of a song |
| 5 | **Layers in each section** | Which clip each layer plays when the song changes |

→ [Groups and song sections](docs/wiki/10-Groups-and-sections.md)

<br>

### 14. Music

**Check Kickline can hear you.** If the bars move, you're connected. It's under
**Setup › Music**.

![Setup, Music page](docs/wiki/images/tour-music.png)

| # | Part | What it's for |
|:-:|---|---|
| 1 | **Where the music comes from** | Pick the source. **Demo beat** works with no music |
| 2 | **What Kickline hears** | A bar for each part of the sound, and a count of the drum hits |
| 3 | **Your tracks** | Recognises tracks from your rekordbox and Mixxx libraries by their sound. **Correct a track's parts** puts a drop or a build-up where you hear it, and plays the track while you do |
| 4 | **Beat and timing** | Where the beat comes from, and how early the lights are sent |

→ [Connect your music](docs/wiki/03-Connect-music.md)

## Features

<table>
<tr>
<td width="50%" valign="top">
<h3>Hears the music the way you do</h3>
<p>Not an FFT spectrum. A filter bank splits the sound into five bands and picks out <b>kick, snare and hi-hat</b> as separate triggers, about 13 ms after they happen. Route any of them to any layer: opacity follows the bass, the next clip fires on every snare, a white flash on each kick.</p>
</td>
<td width="50%" valign="top">
<h3>Built for rekordbox</h3>
<p>On macOS 14.2+ Kickline captures rekordbox's output <b>directly</b>, so no BlackHole and no extra delay. <b>Ableton Link</b> keeps it locked to rekordbox's tempo and beat, with Beat and Bar triggers fired slightly early to cancel out the network's delay.</p>
</td>
</tr>
<tr>
<td valign="top">
<h3>Pixel mapping that doesn't fight you</h3>
<p>Drag, resize and rotate fixtures straight on the stage. <b>Add array</b> lays out eight zig-zag strips, each on its own universe, in one go, and skips universes another node already uses. Snake wiring, reverse, RGBW white modes and automatic universe spill are all built in.</p>
</td>
<td valign="top">
<h3>Colour palettes</h3>
<p>Four colours that clips follow instead of fixed colours. Pick a new palette and the whole show recolours with a crossfade, or let it change every few bars, on the kick or on the snare. Eight palettes to start from, all editable.</p>
</td>
</tr>
<tr>
<td valign="top">
<h3>Knows where you are in the track</h3>
<p>Kickline reads your rekordbox library, recognises a track <b>by its sound</b> about 7 seconds in, and picks up the next one while the old one is still playing. For hard dance the lights then follow the track's own <b>groove, breakdown, build-up and drop</b>, bar by bar, and you can put any of them right. A track it doesn't know is followed by ear.</p>
</td>
<td valign="top">
<h3>Groups and your controller</h3>
<p>Put fixtures in <b>groups</b> (left panel, centre matrix, triangle…) and aim any layer at one: a sweep runs across just that group. Tell it your <b>controller</b> (H807SA and others) and how many LEDs are on each output, and it sets the universes up the way the controller counts.</p>
</td>
</tr>
<tr>
<td valign="top">
<h3>Auto mode: a lighting director</h3>
<p>Press <b>A</b> and Kickline runs a wash, motion for each group and accents on the drums by itself: calm in a breakdown, rising through a build-up, everything on the drop. It works out the style of music, <b>Hold</b> (<b>H</b>) keeps a look you like, <b>Skip</b> moves on, and <b>Never use</b> switches one off for good. On a track it knows the lights go just before the drop, and each track has a theme that comes back. Turn the bass down on your mixer and the lights go low with it, then hit when you slam it back in.</p>
</td>
<td valign="top">
<h3>See the music</h3>
<p>A waveform across the top of the Live page shows what has just played (bass in blue, mids in orange, highs in white) with the part of the song underneath, and what comes next once the track is known. <b>Performance mode</b> (<b>P</b>) shows the part, the look, your lights, the colours and Blackout big enough to use from across the booth.</p>
</td>
</tr>
<tr>
<td valign="top">
<h3>Modifiers on top of any look</h3>
<p><b>Mirror</b> the stage, <b>rotate</b> or <b>reverse</b> an effect, <b>repeat</b> it, <b>zoom</b> with a pump on the kick, leave <b>trails</b>, or chop it on the beat. Put them on a whole look, one group in it or a layer of your own, as many together as you like.</p>
</td>
<td valign="top">
<h3>Knows what Mixxx is playing</h3>
<p>Play from Mixxx and its <a href="docs/wiki/03-Connect-music.md#the-add-on-for-mixxx">add-on</a> tells Kickline what is on each deck and where: the next track is named before the mix, both tracks' looks blend with your crossfader, and your bass knob dims the lights.</p>
</td>
</tr>
<tr>
<td valign="top">
<h3>Moving heads <sub>(not tried on a real light yet)</sub></h3>
<p>Aim them by dragging, as mirrored pairs, and keep the beams out of people's eyes. Auto picks from <b>ten moves</b> on the beat to suit the part of the song, and the stage preview shows the beams. Colour wheels, gobos and strobe come from the fixture library. Try it with example heads. <a href="docs/wiki/09-Setting-up-your-lights.md#moving-heads">More</a></p>
</td>
<td valign="top">
<h3>Listen while you put a track right</h3>
<p>Play a track in Kickline, loop the stretch you mean, say it's a groove and not a drop, and see on the stage what the lights do there. During a set it plays in your headphones only. <a href="docs/wiki/07-Auto-mode.md#put-a-tracks-parts-right">More</a></p>
</td>
</tr>
<tr>
<td valign="top">
<h3>1,781 fixtures built in</h3>
<p>The full QLC+ fixture library, searchable, with every channel explained. Missing one? Drop a <code>.qxf</code> from the Open Fixture Library onto the window.</p>
</td>
<td valign="top">
<h3>Safe for live shows</h3>
<p>DMX runs on its own high-priority thread at a fixed rate, even when the window is hidden. <b>Find controllers</b> lists every Art-Net controller and sets one up in a click, and its dot turns red if it stops answering mid-set. Pin each controller to a network port: pull the adapter out, plug it back in, and output <b>resumes by itself</b>. The same goes for a USB DMX adapter. <b>Ready</b> on the Live page says what's still missing before doors, and nothing that takes the lights down happens in a set without a yes.</p>
</td>
</tr>
</table>

## Saving your show

**It saves by itself**, keeps the last 10 versions as backups, and reopens your last show next time.

<details>
<summary><b>How saving, backups and undo work</b></summary>

Everything is one **show file**: the clips on every layer, palettes, your
controllers (IP, universe, network port), every fixture and where it sits on the
stage, fixture types, and the audio routing.

- **It saves by itself**, two seconds after any change and again when you quit.
  The show name in the top bar has a tick when everything is saved and a dot
  while saving. If saving fails it says **not saved** in red (click it to see why).
- **Next week, just open Kickline.** It reopens the show you had open last, and
  shows your **recent shows** for a few seconds so you can switch with one click.
  They're also under **Open recent** in the show menu.
- **Backups:** every few minutes Kickline keeps a copy of the previous version,
  the last 10 per show, in `~/Documents/Kickline/Backups`. **Show backups** in the
  show menu opens the folder. A show that can't be read is never overwritten: it's
  renamed "… (couldn't open).json" and kept.
- **The show menu** (click the show name in the top bar):
  - **New show**: a fresh show with the demo clips and an empty patch, then the setup guide. While music plays it asks first.
  - **Open…**: pick another show file.
  - **Save as…**: save a copy under a new name (e.g. one per venue) and keep working in the copy.
  - **Save now** (⌘S, or Ctrl+S).
- **Undo / redo:** ⌘Z and ⌘⇧Z (Ctrl on Windows), or the buttons at the top of the show menu. Moving a fixture or deleting
  a clip can be undone; launching clips during a set never fills the undo list.

Shows live in `~/Documents/Kickline` as `.json` files, so they're easy to back
up, copy to another Mac, or send with a problem report. A show saved by an older
version opens in a newer one.

</details>

## More detail

<details>
<summary><b>Other ways to get rekordbox audio in</b></summary>

- **macOS 14.2+:** Setup › Music › **Use rekordbox (direct)**. No BlackHole needed.
- **Older macOS:** set rekordbox's master output to [BlackHole](https://existential.audio/blackhole/) (free) or Loopback and pick it as the input.
- **Windows:** pick the device rekordbox plays through, listed as "(loopback)".
- **Any computer:** cable the controller's booth or master out into an audio interface.

</details>

<details>
<summary><b>Checking your hardware first</b></summary>

Before adding fixtures, select a controller under Setup › Output and click
**Test the wiring**. Kickline lights every channel of one universe at a time
(a short chase across each universe, 1.5 s each, or step with ◀ ▶) and shows which universe is on,
with its Art-Net Net:Sub-Net:Universe. Whatever lights up is listening to that
universe. If it lights one step late, your controller counts from 1. Moving heads
and strobes will move or flash during the sweep.

**Find controllers** lists every Art-Net controller that answers, and with DMX on the top bar
shows **DMX sending** / **DMX dead** (hover for the universes going out), so a dropped
cable shows up straight away, not mid-set.

</details>

<details>
<summary><b>Adding your fixtures</b></summary>

Setup › **Fixture library**: search by brand, model, type or channel count:
"16 channel moving head", "par 7ch", "pixel bar", "chauvet slimpar". Each result
shows its type, the channel count of every mode and a coloured pinout (dimmer,
RGB, pan/tilt, gobo, strobe…); hover it for the breakdown. Pick the mode your
fixture is set to, then **Add and place in Output**.

Select a fixture under Setup › Output to see its **live channel values** as they're
sent, and **Test this light** to check colour order and wiring.

Not in the list? Download it from [open-fixture-library.org](https://open-fixture-library.org)
as a **QLC+ fixture** (`.qxf`) and drag the file onto the window. It's copied to
`~/Documents/Kickline/Fixtures`. Fixtures from an installed QLC+ are picked up too.

To change a fixture type later, select a fixture and click **Edit type**.

</details>

<details>
<summary><b>Splitting the music across effects</b></summary>

Click a layer's name for its settings. Each layer can react to a different part of the track:
- **Opacity follows** a band (e.g. a layer only shows when the high mids are busy).
- **Next clip on** Kick, Snare or Hi-hat steps through the layer's clips on each hit.
- **Audio flash** clips flash a colour on a band (white on kick, blue on hats).
- **Audio brightness / Audio hue** effects change any clip with the music.

The demo project shows one of each. Setup › Music lists the current routing.

</details>

<details>
<summary><b>Colour palettes</b></summary>

A palette is four colours. Right-click a clip and pick a palette swatch instead of
a fixed colour, and it follows the palette. Click another palette on the **Colours**
row of the Live page to recolour the whole show, or change **Only when I pick** to
Bar, Beat or a drum for automatic changes. **Edit** has **Every** (how many) and
**Fade** (the crossfade, in beats).

</details>

<details>
<summary><b>Networking for live shows</b></summary>

Set each controller's **Network port** to the adapter your node is on (e.g. a USB
Ethernet adapter). Kickline sends only through that port, and if it disappears it
keeps trying and resumes by itself when it's back. Diagnostics shows the
state of each port and how many times output recovered.

</details>

<details>
<summary><b>Performing: faders, drops, scenes and controllers</b></summary>

**Hold to build**: hold it (or Space) and the lights build; let go and the drop
lands. **Stage mix** has Left, Centre and Right faders (they dim the lights whose
group has that role on the Design page) and an **A / B** crossfader (give each
layer a Deck in its settings). **Scenes** are the looks Auto knows, each on a
picture of your own lights; click one to play it. **Set history** is a coloured
timeline of what Auto played, with drops marked; hover for the look and colours.
**Performance mode** (P) shows the part, the look and three big buttons.

Right-click a clip for **speed** (¼× to 4×), **loop or one-shot** and fade in
and out. The Design page can show a **photo of your rig** behind the fixtures
(and straighten it by its four corners) to place things against the real thing.

**Setup › Controllers** takes a MIDI controller (pick it, press Learn next to
a control, move a knob or hit a pad) and OSC (listen on a port; the addresses
`/kickline/master`, `/left`, `/centre`, `/right`, `/crossfade`, `/blackout`,
`/drop`, `/tap`, `/auto` and `/column/1…` work with no setup, and Kickline can
send its fader positions back to a TouchOSC-style app). Bindings are saved with
the show.

</details>

## Reporting problems

Open **Setup › Diagnostics**. It checks everything Kickline depends on and explains each
problem in plain language (e.g. *"Host unreachable: allow Kickline under Local
Network"*). Type what went wrong, click **Save a report**, and send the
`.json` file it saves to your Desktop. It holds the checks, the event log, any
crash reports and (if you choose) your project. Nothing is uploaded.

## What's done

<details>
<summary><b>The full list</b></summary>

| Area | |
|---|---|
| Getting started | Setup guide (controller → lights → test → play), "Test this light" for colour order and wiring, plain-language hover help for every lighting term |
| Saving | Autosave, reopens your last show, recent shows, rolling backups, New / Open / Save as, undo and redo (⌘Z / ⌘⇧Z) that never stops what's playing |
| Look | Three dark themes (Tungsten, Gel, Stage) for dark venues, Atkinson Hyperlegible font, live clip thumbnails, a colour per layer |
| Live page | The stage first, Auto in one column, scenes drawn on your own lights, your layers on top of Auto or alone, Performance mode, a Watch page |
| Auto | A lighting director that follows the song, 53 built-in looks to choose from by sight, how often each plays and in which drops, in an order of your own if you like, rules for each group of lights, modifiers on top of any look (mirror, rotate, reverse, repeat, zoom, trails, chops), Hold / Skip / Never use, style auto-detect, calm looks between tracks, dark just before a drop, long drops that develop, a theme for each track, and the lights follow your bass knob |
| Composition | Layers × clip grid, clips and layers dragged into place, clips that start at once, on the beat or on the bar, columns, cues, opacity / blend / solo / mute / effects / modifiers per layer, settings that move by themselves (with the beat, the drums, the sound or a knob), master, BPM clock |
| Generators | Solid, Rainbow, Strobe, Chase, Plasma, Audio flash, Bands, Palette wash |
| Strip effects | Run along every strip on its own, at any angle: Meteor (and bounce), Fill, Kick burst, Segments, Sparkle, Meter, Dashes, Alternate. Reverse, from-the-middle and a ripple across strips. Shown live in the preview |
| Effects library | New effects without an app update, an effect maker with no code, and effect files to share |
| Layer effects | Brightness, Hue shift, Invert, Pulse, Audio brightness, Audio hue |
| Colour palettes | Clips use palette colour 1–4 or a fixed colour; 8 palettes to start, editable; change on Bar / Beat / Kick / Snare / Hi-hat every N, with a crossfade |
| Output health | The DMX button on the top bar: live / failing / dead (red, and blinks), with the universes going out, Art-Net net/sub-net and rate on hover. Universe sweep with no fixtures needed. Live channel values for the selected fixture |
| Smooth output | ArtSync so every universe changes on the same frame, per-controller refresh cap for pixel controllers that glitch when fed too fast |
| Art-Net nodes | Find controllers (ArtPoll) with one-click setup; live status per controller, wrong-universe warnings, alert when a node drops out |
| Output | Art-Net, sACN, DDP (WLED, Falcon) and USB DMX adapters, each controller with its own; sACN priority, and another desk merged in; drag / resize / rotate fixtures; snake and reverse wiring; universe spill; overlap warnings; array tool; RGBW white modes |
| Fixtures | 1,781 built-in (QLC+), search by type and channel count, pinout preview per mode, "Kickline can drive" filter, `.qxf` import, pixel-grid editor, colour order presets |
| Audio | Live input or loopback, 5 bands + level, kick / snare / hi-hat detection that works at any volume and through loud, sidechained masters, sensitivity per drum with a live meter, per-layer routing |
| rekordbox | Direct capture on macOS 14.2+, loopback on Windows, Ableton Link tempo and beat sync, tracks recognised by their sound (the next one during a blend too), parts read from the music file |
| Mixxx | An add-on that says what each deck plays, tracks recognised from its library and history, looks that blend with the crossfader |
| Timing | Engine on its own thread at a fixed DMX rate (44 Hz default); hits sent about 1 ms after detection |
| Recording a set | What Kickline heard and did, never the music itself, for tuning the lights afterwards |
| Updates | Says when there is a new version, never during a set; on Windows it can put it in by itself when you close Kickline. What's new, once after each update |
| Diagnostics | System, audio, network, Art-Net node discovery, project and performance checks; crash capture; exportable report |

</details>

Coming next: a full set proven on the rig, then moving heads on a real light. See the [roadmap](ROADMAP.md).

## For developers

```sh
cargo run --release -p lumen-app
cargo test --workspace
```

Linux needs ALSA headers and OpenSSL's (`sudo apt install libasound2-dev libssl-dev`).

**Mac app:** on a Mac with Xcode Command Line Tools and Rust:

```sh
./scripts/build-macos.sh          # universal app + dist/<name>-<version>.dmg
./scripts/build-macos.sh --native # this Mac's architecture only, faster
```

Every push to `main` that changes code builds the `.dmg` and the Windows installer
(`packaging/windows/kickline.iss`, Inno Setup) on GitHub and publishes them as a
release named after the version in `Cargo.toml`.

```
crates/lumen-core      frames, generators, effects, palettes, composition (no I/O)
crates/lumen-fixtures  Output model: lumiverses, fixture types, arrays, canvas → DMX
crates/lumen-output    Art-Net, sACN, DDP and USB DMX out, sACN in, network ports, node discovery
crates/lumen-audio     filter bank, band levels, kick/snare/hat detection, audio input
crates/lumen-app       the app (egui + wgpu)
```

The engine crates don't depend on the GUI, so a headless runner, a web UI or a
plugin host could reuse them.

## Licence

Kickline's own code is MIT OR Apache-2.0. Builds with Ableton Link (the default
`link` feature) include Ableton's GPL-2.0-or-later Link library, so those
binaries are distributed under the GPL. Build with `--no-default-features`
for a Link-free MIT/Apache build.

Fonts: Atkinson Hyperlegible and IBM Plex Mono, SIL Open Font License 1.1
(`crates/lumen-app/assets/fonts`). Built-in fixture definitions come from the
[QLC+](https://github.com/mcallegari/qlcplus) project (Apache-2.0); see
`crates/lumen-fixtures/assets/QLCPLUS-LICENSE.txt`.
