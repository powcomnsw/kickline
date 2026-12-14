[← Performing live](08-Performing-live.md) · **9. Setting up your lights** · [Next: Groups and song sections →](10-Groups-and-sections.md)

# 9. Setting up your lights

The setup guide covers most rigs. Come here to add more lights, move them
around, or fix the details. Everything is in **Set up › Output**.

![Set up › Output with numbered parts](images/setup-output-annotated.png)

| # | Part | |
|---|---|---|
| 1 | **Page list** | Every Set up page |
| 2 | **Lumiverses and fixtures** | Your controllers, and every light in the show |
| 3 | **Canvas** | Where each light sits. The picture is mapped onto it |
| 4 | **Settings** | For whatever you've selected |

## Add a pixel controller (H807SA and others)

The quickest way to set up a pixel controller with several outputs.

1. Click **+ Controller…**.
2. Pick your **Controller** model and give it a **Name**.
3. Choose **RGB** or **RGBW** LEDs.
4. Under **LEDs on each output**, type how many LEDs are plugged into each output (0 for unused).
5. Check the list underneath: it shows which universes each output gets, the way the controller counts them.
6. Click **Add strips**.

![Adding a controller](images/controller.png)

Each output becomes one strip in a group named after the controller. Move and
shape them on the canvas afterwards.

## Add a controller by hand

1. Click **Find nodes**. Every Art-Net controller that answers is listed; click one to set it up in one go.
2. Not listed? Click **+ Lumiverse** and fill in:

| Setting | What to put |
|---|---|
| **Protocol** | **Art-Net** or **sACN** |
| **Universe** | The first universe the controller listens on |
| **Target IP** | The controller's IP address |
| **Network port** | The Mac's adapter it's plugged into (recommended for live shows) |
| **Refresh** | Leave on *As fast as Kickline runs*, or slow it if your pixel controller glitches |

The dot next to each lumiverse turns red if its controller stops answering.

## Check your wiring with a universe sweep

Before adding lights, select a lumiverse and click **Sweep universes**. Kickline
lights every channel of one universe at a time (1.5 s each, or step with ◀ ▶) and
shows which universe is on. Whatever lights up is listening to that universe.

> If it lights **one step late**, your controller counts universes from 1.
> Moving heads and strobes will move or flash during the sweep.

## Place and arrange lights

On the canvas:

| To… | Do this |
|---|---|
| Move a light | Drag it |
| Resize | Drag the corner handle |
| Rotate | Drag the round handle |
| Zoom in | Pinch, or **⌘-scroll** |
| Move around when zoomed | Scroll, or hold **Space** and drag |

**Add array…** lays out several zig-zag strips at once, each on its own universe,
and skips universes another controller already uses.

## Settings for one light

Click a light on the canvas or in the list:

![A selected fixture](images/output-selected.png)

- **Test this light** – red, green, blue, white, then a dot from the first pixel. Checks colour order and wiring.
- **Edit type** – open its fixture type to change the colour order or channels.
- **Live channels** – the values being sent to it right now.
- **Address** – which lumiverse, universe and start address it uses.
- **Position & size**, **Wiring & colour** (snake, reverse, RGBW white mode).
- **Groups** – which groups it belongs to. See [Groups](10-Groups-and-sections.md).

**Duplicate** and **Delete** sit under the fixture list.

## The fixture library

**Set up › Fixture library** has **1,781 lights** built in (from QLC+), with every
channel explained.

![Searching the fixture library](images/library-search.png)

1. Click **Library**.
2. Search by brand, model, type or channel count: *"par 7ch"*, *"16 channel moving head"*, *"pixel bar"*, *"chauvet slimpar"*.
3. Click a result. Each shows its type, channel count and a coloured pinout of its channels.
4. Pick the **mode** your light is set to (check the light's own menu).
5. Click **Add and place in Advanced Output**.

Tick **Only lights Kickline can drive** to hide ones it can't use yet.

**Not in the list?** Download it from [open-fixture-library.org](https://open-fixture-library.org)
as a **QLC+ fixture** (`.qxf`) and drag the file onto the Kickline window.

**Making your own** pixel panel or strip: **+ New**, then set the pixels across
and down, colour order and channels per pixel.

---
[← Performing live](08-Performing-live.md) · [Next: Groups and song sections →](10-Groups-and-sections.md)
