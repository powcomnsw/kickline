[← Colours](06-Colours.md) · **7. Auto mode** · [Next: Performing live →](08-Performing-live.md)

# 7. Auto mode

Auto mode is a lighting director that runs the show for you. It plays a colour
wash, motion on each group and accents on the drums, and follows the song:
**calm in a breakdown, rising through a build-up, everything on the drop.** It
changes on the bar and crossfades, so it never looks jumpy.

Great for long sets, or when you want to focus on the mixing.

## Switch it on

Press **A**, or click **Auto off** on the Live page. It turns yellow and says **Auto on**.

![Auto's column on the Live page, numbered](images/tour-auto.png)

| # | Control | What it does |
|:-:|---|---|
| 1 | **Auto on / off** | Switch Auto on or off (**A**) |
| 1 | **The style** (House, Techno…) | The style of music. **Auto-detect** works it out for each track; pick one yourself if it guesses wrong |
| 1 | **Looks ›** | [Choose what Auto may play](#choose-what-auto-plays) |
| 2 | **Auto only** | Your own layers go quiet while Auto is on, and come back when you switch it off |
| 2 | **With my layers** | Your clips play on top and Auto fills in underneath. See [Play clips over Auto](05-Clips-and-layers.md#play-clips-over-auto) |
| 3 | **Live now** | The part of the song, the look, and how many bars until the next one |
| 4 | **Hold** | Keep this look until you press it again (**H**), or the music stops |
| 4 | **Skip** | Move on to another look for this part now |
| 4 | **Never use** | Switch this look off for good. Auto moves on at once, and **Undo** appears under the buttons |
| 5 | **Energy** | How energetic Auto is overall |
| 5 | **Change about every** | How many bars a look stays in a long part |
| 6 | **Set history ›** | A timeline of what Auto has played, with the drops marked |
| 7 | **What each part of the rig is doing** | The wash, the accent, each group's motion and the palette |
| 8 | **Flash-safe** | Never pick strobing effects, and in a build-up nothing pulses over all the lights more than once a beat |
| 8 | **Lock colours** | Keep the palette you picked instead of letting Auto change it |
| 9 | **Hold to build** | Hold it for a build-up of your own, let go for the drop |

### When looks change

A new part of the song brings a new look at once. In a long part, looks change on
eight-bar lines. When Kickline knows the track and sees a new part coming within
four bars, it waits for it, so you don't get two changes in a row.

## Between tracks

When the music has been silent for 12 seconds, the lights go to a calm look
until it is back. Choose which under **Looks › Between tracks**: Slow breathe is on
to begin with, and with several on they take turns. At least one stays on.

![The Between tracks looks](images/looks-between.png)

## How Auto knows the part of the song

Mostly by listening: the kick, the bass and the highs say whether it's a
breakdown, a build-up or a drop.

With rekordbox running, Kickline does better for **hard dance** (hardstyle,
hard techno). It reads the music file of each track rekordbox plays and works
out the track's parts ahead of time, bar by bar. Where the bass and the level
are both full is a drop. The eight bars leading into a drop are its build-up, or up
to sixteen where the music plainly climbs. The rest is groove or breakdown. Once Kickline has found your place in the
track, and what it hears is as full as the track is at that place, the lights
follow those parts: the build-up starts on its bar and the drop lands on its bar.

Kickline finds your place **by the track's sound**. From each music file it
makes a sound print, and it compares what it heard last with the prints.

- **Tracks in your rekordbox or Mixxx library** are read once, in the background (a
  second or two a track; **Music ›** on the Live page shows how far it has
  got). A track is then recognised about 7 seconds after you start it, from
  wherever in it you start, before rekordbox has logged it. Now and then it
  takes up to a quarter of a minute: two tracks with the same kick can't be
  told apart until something else plays. Read the
  library before your set: the first time takes ten minutes or so for a few
  hundred tracks. Switch it off under **Setup › Music › Recognise tracks from
  my rekordbox and Mixxx libraries** if you'd rather.
- **With the switch off**, or for a track not read yet, Kickline recognises a
  track once rekordbox has logged it, about half a minute in.

### Put a track's parts right

Some songs are hard to call: a drop that goes on for a minute, say, where only its
second half is the drop to you. Kickline keeps what you say.

![Correcting a track's parts](images/track-parts.png)

1. While it plays, **right-click the waveform** at the top of Live and choose
   **Correct this track's parts…** For any other track: **Setup › Music › Correct a track's parts…**
2. **Drag across the music** to mark a stretch. It goes by whole bars. Take hold of an
   end to move it, or use **‹ ›** for a bar at a time. A click marks the whole part.
3. Say what it is: **Groove**, **Melodic**, **Build-up** or **Drop**.

**Listen while you do it.** The row under the music plays the track: **▶** or the space bar.
A click on the music goes there. **Loop this stretch** plays round and round from a bar
before the stretch you marked to a bar after it. The stage shows what the lights do at
that moment, so change a part and hear and see it again. Your real lights only join in
with **Real lights follow it too** ticked.

While Mixxx or rekordbox plays, the speakers belong to your set: under **Plays in**, pick
your headphones. The real lights stay with the set.

**What the lights do** says what will happen there, and **Show it on the lights** plays
one of that part's looks. The lights carry on meanwhile, so it can be done during a set.

A part you changed has a pencil on it. **Back to Drop** (or whatever it was) takes one
back, **Back to how Kickline had it** all of them. It counts for the track whether you
play it from rekordbox or Mixxx, and wherever the file is. Another recording or edit is told
apart by its sound, even when its file has the same name. It's all kept in
`Documents/Kickline/Track parts.json`: copy that file to take it to another computer.

### Mixing from one track to the next

While one track plays, Kickline takes it out of what it hears and looks for the
next one in what is left. In a blend it can know the new track before you've
finished bringing it in, and the lights go over to it **when it takes the bass**.
If it hasn't made the new one out by then, it recognises it as it would after a cut.

If you bring a track in matched to the last one's speed, the lights can be a few
percent off its tempo for some seconds while the deck slides back to its own.

Until a track is known, listening decides. A track whose music file couldn't be
read is found by its beat alone, which is slower and less sure. A different version
of a song (another edit or master) is not the same recording and isn't recognised.

### Through a track

Three things tie a track's looks together. Each has its own setting under
**Setup › Auto mode › Through a track**.

![Setup › Auto mode › Through a track](images/through-a-track.png)

- **Just before a drop** the lights go, so the drop has something to jump from. Pick
  **Only the eyes** (white; a stage without a group in the role Eyes goes dark), **Go
  dark** or **Play on**, and whether it's for the last beat, two beats or bar. It needs a track
  Kickline knows: by ear there is no telling when the drop comes. Your own layers
  aren't touched, and neither is a look you hold.
- **A long drop keeps its look.** When the look's bars are up it goes on the other way
  round, then in other colours, and only then does another take its place. Auto's column says which
  is next, for example **The other way round in 4 bars**. A look you made yourself turns
  round but keeps its colours. An effect with no way round, like a flash, goes straight to other colours.
  With your drops in [an order of your own](#in-an-order-of-your-own) the next one comes instead.
- **Each track has a theme:** runners, sweeps, rings or blocks. Each part opens with a look
  that moves that way, where one is on and suits it, and never the same look twice running. The
  colours a part had come back when the part does. The next track gets another theme.

### Your bass knob

Turn the bass down on your mixer and the lights go low with it. Slam it back in
and they hit, as on a drop. While it's out, Auto's column says **Bass out: a hit
when it comes back**.

- **With the Mixxx add-on**, Kickline reads the knob itself.
- **With rekordbox, or Mixxx without the add-on**, it goes by the sound: the track should
  have bass here and none is heard. It takes about half a second to be sure, and
  works once the track is recognised. A small turn is not enough: most of the bass has to go.
- Swapping the bass from one track to the other in a mix doesn't count, and
  neither does the end of a track, where the mix takes the bass out anyway.
- Out for a minute, the lights take it as how you want the track to sound and carry on as normal.

Don't want it? Untick **The lights follow your bass knob** under **Setup › Auto mode › Through a track**.

### On every kick

Some lights move on the kick, such as the eyes in the face's looks. In a loud drop
the bass hides many kicks. When Kickline knows the track, the beat stands in for the
ones it can't hear, as long as the bass is full. Elsewhere, and by ear, only the
kicks it hears count.

### What the badge says

The badge beside the track's name, at the top of the Live page:

| Badge | Meaning |
|---|---|
| **Following the track** | The lights are following the track's own parts |
| **Checking the track…** | Kickline has a place in the track and is making sure of it. Listening decides meanwhile |
| **By ear** | Listening decides |
| **Between tracks** | The music has stopped |

**Music ›** has the details on its **rekordbox** line:

| It says | Meaning |
|---|---|
| **parts from the track: Build-up** | The part the track's own file gives here |
| **checking the place against the sound** | Not sure of the place yet |
| **place confirmed** | Sure of the place, but this style's parts come from listening |
| **measuring the music file** | The track has just loaded. This takes a few seconds |
| **music file not read** | The file couldn't be opened (it has moved, or macOS wasn't allowed). Hover over the line to see why |
| **no parts found in the music file** | The file is too short or silent |

### By ear (hard dance)

Until a track is followed, Kickline goes by how much kick and bass it hears,
against the fullest your music has been over the last two minutes:

| It hears | It shows |
|---|---|
| The kick and bass full | **Drop** |
| The kick and bass back after a break | **Drop**, within the beat, with a hit |
| The kick running, short of full | **Groove** |
| No kick | **Melodic** (the breakdown) |
| Silence | **Pause** |

A bar without the kick inside a drop is still the drop, and the kick coming
back gets a hit. A drop ends a bar and a half after the kick and bass go.

By ear a build-up is hard to tell from a breakdown, so about two in three show as
Melodic or Groove until the track is followed. A track much quieter than the one before
can read as a groove until its first drop after a break.

Kickline also needs to know how loud your music is when it's full. It learns that from the first drop it
hears and keeps it for next time, so only the very first track after
installing (or after a big change in level) is judged by ear until its drop.

macOS may ask once whether Kickline may read files in the folder your music
is in. Nothing is copied, and nothing leaves your Mac.

## Choose what Auto plays

Click **Looks** in the top bar, or **Looks ›** in Auto's column. Everything Auto may
play is here, each with a moving picture.

![The Looks page, numbered](images/tour-auto-looks.png)

1. Choose a **part of the song**: Groove, Melodic, Build-up, Pause or Drop. The number is how many looks are switched on.
2. Use the **switch** on a card to turn a look on or off.
3. **How often** (click a card first): **Less** plays a look half as often as the others, **More** twice as often. The three bars on its card show it, and a click on them changes it.
4. **In which drops** (drop looks): any drop, not the biggest one of a track, or only the biggest. Kickline keeps the strongest looks for the biggest drop until you say otherwise. It can't tell which drop is the biggest in a track it doesn't know: there, any may play.
5. **Modifiers** (beside On or Off): put something on top of a look, and see it at once in the picture. See [Modifiers](#modifiers).
6. **Click a card** to see it close up on your own lights. **Try it on the lights now** plays it for real.
7. **Turn shown on** and **Turn shown off** switch everything in view at once. Use them with the filters and the search box.

**Library and home-made effects** are on the same page: choose **Library and yours**
beside **Show**. Switched-on ones take turns with the looks in the parts of a song
they suit. The switches belong to the show, so set them once in each show. One that
strobes waits until Flash-safe is off.

If nothing is on for a part, the lights idle there, and the page warns you.

### In an order of your own

Auto deals the looks of a part like cards: each has its turn, in another order each
time. If you'd rather say which comes when:

1. Choose a **part of the song**, and press **In my order** beside **Order**.
2. **Drag the cards.** The numbers say what plays first, second and so on.

![Drops in an order of your own](images/looks-in-my-order.png)

- After the last one it starts again. **Skip** goes to the next, and so does a long part when a look's bars are up.
- That goes for a long drop too: it goes on to the next one, without turning the look round or changing
  its colours first. It only does that when there is no other look to go on to.
- A **–** in place of a number: it won't play, because it's off or because it strobes and Flash-safe is on. It keeps its place.
- A look you start yourself, from Scenes or **Try it on the lights now**, is where Auto goes on from.
- Looks of your stage and library effects have a place in it like the others.
- **How often** and the track's theme have no say in it, and of **In which drops** only what you picked yourself counts.
- Each part has its own order. **Mixed up** goes back, and keeps your order for another time.

## Moves for moving heads

With moving heads on the stage, the **Looks** page has a second half: **Moves for heads**.

![Moves for heads](images/heads-moves.png)

Each move is for a part of the song: **Fan out**, **Cross over** and **Snap** for a drop,
**Gather** and **Rise** for a build-up, **Wave**, **Circle** and **Left and right** for a
groove, **Slow sweep** and **Hold still** for melodic parts. Click one to change its parts,
**speed**, **size** and **how often** it plays. Its switch turns it on or off. The colours come
from the look that's playing.

- **Beam**: **Open**, or **Gobos** for another gobo each time the move comes on.
- **Strobe**: **One bar** is the first bar of the move, or the last before the drop for one that
  builds up. **All of it** is as long as the move plays. With **Flash-safe** on nothing strobes.

On **Live**, **Heads** in Auto's column says which move is on. Pick another there: it stays
until the next look, then Auto chooses again.

Aiming and limits are in [Moving heads](09-Setting-up-your-lights.md#moving-heads).

## More Auto settings

**Setup › Auto mode** has the rest:

![Setup › Auto mode](images/setup-auto.png)

- **Style of music**, with what each one means.
- **Mood and pace** – energy, how often looks change, what happens while your own layers play, Flash-safe, and whether Auto may change the palette.
- **Through a track** – what happens just before a drop, how a long drop develops, a theme for each track, and your bass knob.
- **Show mode** – keeps output and Auto on all night, and keeps looking for the music.
- **Groups** – untick a group to keep Auto's motion off it. **Rules** on the Design page say more: [what Auto may do on a group](10-Groups-and-sections.md#rules).
- **Palettes Auto may use**.

> **Auto knows your rig's shapes.** It reads the shape each group makes (a line,
> a loop like a triangle, a panel, a small spot) and gives it effects that show
> up well on that shape. Give your groups **roles** to help it more: see
> [Groups and song sections](10-Groups-and-sections.md).

## Modifiers

Each one changes how an effect is drawn, so every look can have several faces. Use
as many together as you like. Auto never adds any by itself.

![The modifiers of a look](images/modifiers.png)

| Modifier | What it does |
|---|---|
| **Mirror** | The left and right of the stage are each other's picture; or the top and bottom; or both |
| **Rotate** | Turns the effect: a chase to the right goes down (90°) or up (270°). A single strip has only one direction, so there it does nothing |
| **Reverse** | What went to the right goes to the left, along strips too. For one that moves up and down, use Rotate at 180° |
| **Repeat** | The effect 2, 3 or 4 times over, in each group |
| **Zoom** | The effect larger, about its middle. Good for shapes that fill the group; something small that travels is out of sight near its ends |
| **Pump on kick** | Larger still on each kick |
| **Trails** | What moves leaves light behind it that fades |
| **Chops a beat** | On and off 1, 2 or 4 times a beat. With Flash-safe on, never more than three flashes a second, also while two tracks are mixed |

They can go on:

- **a whole look**: Looks, click its card, the button beside On or Off
- **one group in a look of your stage**: the last column under Edit. A group's own go before the look's
- **one of your own layers**: click its name, then **Modifiers**

**Reset** takes them all off.

## Looks for your own stage

Under **Looks › This stage** are looks that belong to one stage. Each says what
every group does: fire in the head, wings throbbing with the bass, eyes flashing
on the kick. The dragon and face examples come with five each.

1. Open **Looks** and press **This stage**.
2. Press **+ New look for this stage**, name it and pick the part of the song.
3. Give each group an effect, one of the palette's four colours, a brightness and, if you like, [modifiers](#modifiers) of its own.
4. Press **Save**.

Auto plays one about every third look in its part. They are saved in the stage
profile: load another stage and they go with the old one.

---
[← Colours](06-Colours.md) · [Next: Performing live →](08-Performing-live.md)
