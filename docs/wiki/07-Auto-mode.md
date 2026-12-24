[← Colours](06-Colours.md) · **7. Auto mode** · [Next: Performing live →](08-Performing-live.md)

# 7. Auto mode

Auto mode is a lighting director that runs the show for you. It plays a colour
wash, motion on each group and accents on the drums, and follows the song:
**calm in a breakdown, rising through a build-up, everything on the drop.** It
changes on the bar and crossfades, so it never looks jumpy.

Great for long sets, or when you want to focus on the mixing.

## Switch it on

Press **AUTO** on the Play screen, or press **A** on the keyboard.

![Auto running on the Play screen](images/auto-play.png)

The Auto card then shows what it's doing: the **part of the song** (Groove,
Build-up, Drop…), how sure it is, the **Look** it chose, and the wash, accent
and motion it's running on each group.

## The Auto card

| Control | What it does |
|---|---|
| **AUTO ON / OFF** | Switch Auto on or off (**A**) |
| **HOLD** | Freeze the look Auto is showing now (**H**). Press again to let it move on |
| **Pick looks…** | Choose which looks Auto may play, by sight |
| **Style** (House, Techno…) | Tell it the style of music: house, techno, EDM, trance, drum & bass or hip-hop |
| **Flash-safe** | Never pick strobing effects |
| **Calm ↔ Wild** | How energetic Auto is overall |
| **Auto only** | Your own layers go quiet while Auto is on, and come back when you switch it off |
| **With my layers** | Auto steps back while you play your own clips |
| **Looks change about every** | How many bars a look stays in a long part. Looks change on eight-bar lines, so it goes in eights; a new part of the song brings a new look at once |
| **Lock colours** | Keep the palette you picked instead of letting Auto change it |

## Between tracks

When the music has been silent for 12 seconds, the lights go to a calm look
until it is back. Choose which under **Set up › Looks › Between tracks**: Slow
breathe is on to begin with, and with several on they take turns, about every
32 bars at the last tempo. At least one stays on.

## How Auto knows the part of the song

Mostly by listening: the kick, the bass and the highs say whether it's a
breakdown, a build-up or a drop.

With rekordbox running, Kickline does better for **hard dance** (hardstyle,
hard techno). It reads the music file of each track rekordbox plays and works
out the track's parts ahead of time, bar by bar. Where the bass and the level
are both full is a drop. The eight bars leading into a drop are its build-up.
The rest is groove or breakdown. Once Kickline has found your place in the
track, and what it hears is as full as the track is at that place, the lights
follow those parts: the build-up starts on its bar and the drop lands on its bar.

Kickline finds your place **by the track's sound**. From each music file it
makes a sound print, and it compares what it heard last with the prints.

- **Tracks in your rekordbox library** are read once, in the background (a
  second or two a track; the Play screen's Music card shows how far it has
  got). A track is then recognised about 7 seconds after you start it, from
  wherever in it you start, before rekordbox has logged it. Now and then it
  takes up to a quarter of a minute: two tracks with the same kick can't be
  told apart until something else plays. The **rekordbox** line says **locked to** the track's name,
  **which rekordbox hasn't logged yet (place, by its sound)**. Read the
  library before your set: the first time takes ten minutes or so for a few
  hundred tracks. Switch it off under **Set up › Music › Recognise tracks from
  my rekordbox library** if you'd rather.
- **With the switch off**, or for a track not read yet, Kickline recognises a
  track once rekordbox has logged it, about half a minute in.

For the first seconds of a track listening decides. In a blend the lights
stay with the old track until the new one takes over; Kickline listens for the
new one under it, and if it has made it out by then the lights go straight
over, else the new one is recognised as after a cut. While neither can be made
out, listening decides. A track whose music file couldn't be read is found by its
beat alone, which is slower and less sure. A different version of a song
(another edit or master) is not the same recording and isn't recognised.

The Auto card says which is deciding, under the part of the song (the
**rekordbox** line in the Music card says it too):

| It says | Meaning |
|---|---|
| **parts from the track: Build-up** | The lights are following the track's own parts |
| **checking the place against the sound** | Kickline has a place in the track but isn't sure of it yet. Listening decides meanwhile |
| **place confirmed** | Sure of the place, but this style's parts come from listening |
| **measuring the music file** | The track has just loaded. This takes a few seconds |
| **music file not read** | The file couldn't be opened (it has moved, or macOS wasn't allowed). Hover over the line to see why |
| **no parts found in the music file** | The file is too short or silent |
| **by ear: place in the track not found yet** | Listening decides |

### By ear (hard dance)

Until a track is followed, Kickline goes by how much kick and bass it hears,
against the fullest your music has been over the last two minutes:

| It hears | It shows |
|---|---|
| The kick and bass full | **Drop** |
| The kick and bass back after a break | **Drop**, within the beat, with a hit |
| The kick running short of full, or bright highs | **Groove** |
| Neither | **Melodic** (the breakdown) |
| Silence | **Pause** |

A bar without the kick inside a drop is still the drop, and the kick coming
back gets a hit. A drop ends a bar and a half after the kick and bass go.

By ear a build-up sounds like a breakdown, so builds show as Melodic or
Groove until the track is followed. A track much quieter than the one before
can read as a groove until its first drop after a break.

Kickline can only follow a track once rekordbox has logged it and the place
in it is found, usually well under a minute in. It also needs to know how
loud your music is when it's full. It learns that from the first drop it
hears and keeps it for next time, so only the very first track after
installing (or after a big change in level) is judged by ear until its drop.

macOS may ask once whether Kickline may read files in the folder your music
is in. Nothing is copied, and nothing leaves your Mac.

## Pick Auto's looks

Click **Pick looks…** (or go to **Set up › Auto mode**). Every look plays live
in its own card.

![Choosing Auto's looks](images/setup-auto.png)

1. Choose a part of the song along the top: **Groove**, **Melodic**, **Build-up**, **Pause**, **Drop**. The numbers show how many looks are switched on.
2. **Click** a look to switch it on or off.
3. **Right-click** a look to see it on your lights straight away.
4. Shortcuts: **All on**, **All off**, **Calm only** (gentle looks, no strobes), **No strobes**.

**Library and home-made effects:** tick **Let Auto use this** on the effect's
page, or tick it in **Effects Auto may use** further down (**Tick all** does the
lot). Ticked ones take turns, about one change in three, in the parts of a song
they suit. The ticks belong to the show, so tick them once in each show. One
that strobes waits until Flash-safe is off.

## More Auto settings

Scroll down on **Set up › Auto mode** for:

- **Style of music** and **Mood and pace** (energy, how often it changes).
- **While Auto is on** – what happens when you play a layer yourself, Flash-safe, and whether Auto may change the colour palette.
- **Groups** – untick a group to keep Auto's motion off it.
- **Effects Auto may use** and **Palettes Auto may use**.

> **Auto knows your rig's shapes.** It reads the shape each group makes (a line,
> a loop like a triangle, a panel, a small spot) and gives it effects that show
> up well on that shape. Give your groups **roles** to help it more: see
> [Groups and song sections](10-Groups-and-sections.md).

---
[← Colours](06-Colours.md) · [Next: Performing live →](08-Performing-live.md)
