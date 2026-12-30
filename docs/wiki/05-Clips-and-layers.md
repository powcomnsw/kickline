[← Find your way around](04-Find-your-way-around.md) · **5. Clips, layers and effects** · [Next: Colours →](06-Colours.md)

# 5. Clips, layers and effects

Your clips are on the **Live** page when Auto is off, or when Auto is on and set to
**With my layers**. **Each row is a layer. Each box is a clip** (one effect). Layers mix on top of each other, like layers in a photo app:
a colour wash on the bottom layer, a chase on top of it, a white flash on the
kick on top of that.

![Layers and clips](images/clips.png)

## Play clips

| To… | Do this |
|---|---|
| Play a clip | **Click** it. The playing clip has a coloured outline |
| Play a whole column on every layer | Click **▶ 1**, **▶ 2**… above the column |
| Change a clip | **Right-click** it |
| Add a clip to an empty slot | Click **+** |
| Move a clip | **Drag** it to another slot, on any layer. One that is there changes places with it |
| Copy a clip | Hold **⌘** (Ctrl on Windows) and drag it to an empty slot |
| Choose which lights a layer plays on | Click the menu beside its name |
| Solo a layer (only it is seen, and Auto isn't) | Click **S** beside its slider. Hold **⌘** (Ctrl) to solo more than one |
| Mute a layer | Click **M** beside its slider |
| Fade a layer | Drag the slider under its name |
| Change a layer | Click its **name** |
| Add a layer | **+ Layer** above the grid |
| Move a layer up or down | Drag it by the six dots before its name, or by the name |
| Add a column | **+** after the last one, or right-click **▶ 1**, **▶ 2**… to add one beside it |
| Remove a column | Right-click its **▶** button. **⌘Z** brings it back |

### Start on the beat

Beside **+ Layer** you choose when a clip starts: **At once**, on the next
**beat**, or on the next **bar**. A clip that is waiting has a dashed edge and
fills up until it starts; what was playing plays on until then. Columns, scenes
and pads on your controller go by it too. Click just after the "1" and it still
counts for that bar. With no music playing, clips start at once.

### Move things about

A clip that is playing goes on playing when you drag it, and so does a layer.
(Dragged to a layer that is already playing something, it waits there to be clicked.)
**Esc** puts back what you are holding.

Launching clips during a set never fills up the undo list, so **⌘Z**
(Ctrl+Z on Windows) is always there for real mistakes.

## Play clips over Auto

Press **With my layers** at the top of Auto's column. Your clips play on top, and
Auto fills in underneath.

![Your layers on top of Auto](images/layers-on-top.png)

- **Steps back to** sets how bright Auto stays under a clip of yours. Where none
  of yours plays, Auto shows at full.
- The two boxes under the stage say what is on top and what is underneath.
- **Auto only** goes back: your layers pause, ready for next time.

## Add an effect

Click **+** in an empty slot. The effect browser opens on the right with live
previews, sorted by kind:

![The effect browser](images/effect-browser.png)

- **Movement** – shapes that travel across the lights (left / right, sweeps, radar)
- **On the beat** – flashes, bursts and pulses on the drums
- **Along strips** – effects that run along each LED strip on its own (meteor, fill, sparkle)
- **Washes** – colour that fills everything (palette wash, plasma, rainbow)

Pick a **Colour** at the top (a palette colour or a fixed one), click an effect
to try it, then **Use this effect**.

## Get more effects

New effects arrive in the **Effects library**, with no update to Kickline. Click
**Effects** in the top bar, or **Open** at the top of the effect browser.

![The Effects library](images/effects-library.png)

- **Get** adds an effect. It turns up in the effect browser, marked *Library*, and works offline from then on.
- Click a preview to see the effect up close: on a strip, on a panel and across the whole canvas, with its settings to try.
- **Update available** means there's a newer version. It changes how the effect looks in shows that use it, so it's your choice.
- **Remove** is on the effect's own page.

Effects are kept on your computer, not in a show, so **every show can use them**,
the ones you made before too. To try them on a copy of a show, click the show's
name and choose **Save as…**.

Kickline looks at the library's list when it opens (you can switch that off at
the bottom of the page). Nothing is added, changed or removed until you press a
button. In **Show mode** nothing is fetched or removed at all.

**Got an effect file from someone?** Drop the `.kickfx` file on the window. It
goes in `Documents/Kickline/Effects` and is marked *Yours*. If you already had
one of your own with the same id, that one is kept there too, ending in `.old`. An effect file can
only draw light: it can't read your files or use the internet. To write one, see
[Effect files](../effect-files.md).

> A show that uses a library effect can't be opened by Kickline 0.14.0 or older.

## Make your own effects

Click **+ Make your own** at the top of the effect browser or on the Effects
library page. Pick something to start from, then change it:

![The effect maker](images/effect-maker.png)

1. **Shape** – rings, stripes, flames… or, along each strip, comets, blocks and more. The sliders set how many and how thick.
2. **Movement** – which way it goes, and how fast against the beat.
3. **Reacts to** – the kick, snare, hi-hats, bass or the beat, and what that changes.
4. **Colour** – the clip's colour, the palette, a rainbow or fire.
5. **Add a second shape** – on top, or cutting holes in the first.

**Undo change** (⌘Z) takes back the last thing you did. Your lights don't change
unless you tick **Try it on my lights** (not in Show mode), and go back when you leave. An effect
you leave half done is waiting on the first page until you close Kickline.

Kickline checks it for **strobing** and for **how heavy it is** as you go.

**Save…** asks for a name, the parts of a song it suits, and which sliders you
want on the clip. **Let Auto use this** is ticked to begin with. If you started
from an empty clip slot, the effect goes in it.

Your effects are under **Yours** in the effect browser:

- **Edit** changes it in every show that uses it. Sliders you moved on a clip stay put.
- **Make a copy** starts a new one from it.
- **Share file** shows the file to send to a friend, who drops it on their Kickline (0.14.2 or newer).
- **Remove** takes it out of Kickline. The file is kept, ending in `.old`.

Effects from the library and ones written by hand can't be opened in the maker.

## Change a clip

**Right-click** a clip to open its settings:

![Clip settings](images/clip-settings.png)

- **Change…** – swap it for a different effect.
- **Colour** – a palette colour (it follows the palette when you change it) or a fixed colour that ignores the palette.
- **Settings** – depends on the effect: speed, tail length, bounce, **Reverse**, **From the middle**, a ripple across strips…
- **Playback** – **Speed** (¼× to 4×), **Loop** or **One-shot** (plays once, then goes dark until triggered again), **fade in** and **fade out** in beats.
- **Clear slot** – empties it.

### Let a setting move by itself

The small **wave** button at the right of a setting lets it move by itself,
between two values that you choose. It lights up while it does.

![The tail of a meteor, moved by a wave](images/moves-by-itself.png)

| | What moves it |
|---|---|
| **By hand** | Nothing: it stays where you set it |
| **Wave** | The beat: up and down in one of six shapes, from four times a beat to once every eight bars |
| **Hits** | Every kick, snare, hi-hat, beat or bar lifts it, and it falls back in the time you set |
| **Sound** | How loud the bass, the highs, another part of the sound or all of it is |
| **Knob** | A knob, a fader or a pad on your controller. Choose **Knob** and turn it: that is all it takes |

**Between … and …** are its two ends. Put the higher one first and it goes the
other way: a tail that gets shorter on every kick, say. The picture shows where
it has been, and the slider behind it moves along.

The clip's **speed** can move too, and so can a layer's **Opacity** and the main
number of each of its **Effects**. Until a knob has been turned once, the setting
stays where you set it by hand.

## Layer settings

Click the layer's **name**:

![Layer settings](images/layer-settings.png)

| Setting | What it does |
|---|---|
| **Opacity** | How strong the layer is. The wave button beside it [lets it move by itself](#let-a-setting-move-by-itself) |
| **Mix** | How it blends with the layers under it (Add, and others) |
| **Lights** | Which group it lights. *All fixtures*, or a group like "Centre matrix". Make groups on the **Design** page |
| **Deck** | **A**, **B** or **Both**: which side of the A / B crossfader it's on (under **Stage mix**) |
| **Reacts to** | Make the layer's opacity follow part of the music, for example the bass |
| **Next clip on** | Step to the next clip on every **Kick**, **Snare**, **Hi-hat**, **Beat** or **Bar** |
| **Modifiers** | Mirror, rotate, reverse, repeat, zoom, trails and chops, on top of whatever the layer plays ([what each does](07-Auto-mode.md#modifiers)) |
| **In each part of the song** | Which clip plays in Groove, Melodic, Build-up, Pause and Drop (used while **Your layers follow the song** is on) |
| **Effects** | **+ Add effect** to change the whole layer: brightness, hue shift, invert, pulse, or brightness/hue that moves with the music |
| **Stop layer / Remove layer** | Stop it, or delete it |

## Make layers react to the drums

This is where Kickline shines. Some ideas:

- **A white flash on every kick**: add an **Audio flash** clip on its own layer, set to the kick.
- **The next chase on every snare**: on a layer of chases, set **Next clip on → Snare**.
- **A layer that only shows when the hats are busy**: set **Reacts to** to the high mids.
- **Colour that breathes with the bass**: add the **Audio brightness** effect to a wash layer.
- **A meteor whose tail grows over four bars**: let **tail** move by itself, **Wave**, the rising shape, 16 beats.

The demo show has one of each to copy.

---
[← Find your way around](04-Find-your-way-around.md) · [Next: Colours →](06-Colours.md)
