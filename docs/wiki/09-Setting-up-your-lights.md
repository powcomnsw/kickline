[← Performing live](08-Performing-live.md) · **9. Setting up your lights** · [Next: Groups and song sections →](10-Groups-and-sections.md)

# 9. Setting up your lights

The setup guide covers most rigs. Come here to add more lights, move them
around, or fix the details. Everything is in **Setup › Output**.

![Setup › Output with numbered parts](images/tour-output.png)

| # | Part | |
|---|---|---|
| 1 | **Page list** | Every Setup page |
| 2 | **Light controllers and fixtures** | Your controllers, and every light in the show |
| 3 | **The stage** | Where each light sits. The picture is mapped onto it |
| 4 | **Settings** | For the light or controller you've picked. Drag the top edge for more room |

## Add a pixel controller (H807SA and others)

The quickest way to set up a pixel controller with several outputs.

1. Click **+ Pixel…**.
2. Pick your **Controller** model and give it a **Name**.
3. Choose **RGB** or **RGBW** LEDs.
4. Under **LEDs on each output**, type how many LEDs are plugged into each output (0 for unused).
5. Check the list underneath: it shows which universes each output gets, the way the controller counts them.
6. Click **Add strips**.

![Adding a controller](images/controller.png)

Each output becomes one strip in a group named after the controller. Move and
shape them on the stage afterwards.

## Add a controller by hand

1. Click **Find controllers**. Every Art-Net controller that answers is listed; click one to set it up in one go.
2. Not listed? Click **+ Controller** and choose its **Protocol**:

| Protocol | For | Then set |
|---|---|---|
| **Art-Net** | Most pixel controllers and DMX nodes | **Universe**, the first one it listens on, and **Target IP**, its address |
| **sACN** | Lighting desks, and some controllers | **Universe**. With another desk on the same lights, see [below](#another-desk-on-the-same-lights) |
| **DDP** | WLED, Falcon and other pixel controllers | **Target IP**. There are no universes: each light has a **First LED**, counted from 1 |
| **USB DMX adapter** | DMX without a network | **Adapter**. See [below](#a-usb-dmx-adapter) |

Then, for all but USB, **Network port** is the network adapter it's plugged into (recommended
for live shows). Leave **Refresh** on *As fast as Kickline runs*, or slow it if your pixel
controller glitches.

The dot next to each Art-Net controller turns red if its controller stops answering.

### A USB DMX adapter

![Setup › Output with a USB DMX adapter](images/output-usb.png)

> **Not tried with a real adapter yet.** This was made and checked with a pretend one.

1. Plug the adapter in and choose it beside **Adapter**. It's remembered by its number, so it can go in any USB socket.
2. Leave **Speaks** on **Automatic**: Kickline asks the adapter what it is. If the lights stay dark, choose for it: **DMX USB Pro** for adapters with a processor inside (ENTTEC, DMXking and others), **Open DMX** for plain USB-to-DMX cables.

- An adapter carries **one universe, 512 channels**. Lights addressed past that get nothing, and turn orange in the list.
- Pulled out during a set, the **DMX** button turns red and says so. Put it back, and the lights carry on.
- Only one program can use an adapter at a time. Close other lighting programs.
- With DMX switched off, an adapter with a processor inside holds the last look. Black out first if you want the lights dark.

### Another desk on the same lights

When a lighting desk sends the same **sACN** universes as Kickline, the lights listen to the one
with the higher **Priority**: 0 to 200, and desks usually send at 100.

| You want | Do this |
|---|---|
| Kickline to come first | Set its priority above the desk's |
| Kickline as the spare, for when the desk stops | Set it below |
| Both at once | Tick **Merge it in** |

With **Merge it in**, Kickline listens to the desk and sends the two as one: the brighter of the
two on each channel. A desk with a higher priority than Kickline's takes over until it stops or
goes back down. Under the settings you see which desk is heard, and at what priority.
(Next to a desk with the same priority, Kickline sends one step above it, so that the lights
take the picture with both in it.)

- **Blackout** only darkens Kickline's own part: what the desk sends stays on.
- It's made for brightness and colour. Leave the pan and tilt of a moving head to one of the two.
- When you switch DMX off, Kickline says so to the lights: the desk has them at once.

## Check your wiring with a universe sweep

Before adding lights, select a controller and click **Test the wiring**. Kickline
lights every channel of one universe at a time (1.5 s each, or step with ◀ ▶) and
shows which universe is on. Whatever lights up is listening to that universe.
(On DDP it goes 170 LEDs at a time, and on a USB adapter all 512 channels light up.)

> If it lights **one step late**, your controller counts universes from 1.
> Moving heads and strobes will move or flash during the sweep.

The other outputs go on with the show meanwhile. A sweep and **Test this light** don't run
together: the one you start last ends the other. **Blackout** ends them both.

## Place and arrange lights

On the stage:

| To… | Do this |
|---|---|
| Move a light | Drag it |
| Resize | Drag the corner handle |
| Rotate | Drag the round handle |
| Zoom | **−** and **+**, pinch, or **⌘-scroll**. Below 100 % there is room around the stage, so you can reach the round handle of a light at its edge |
| Move around when zoomed | Scroll, or hold **Space** and drag |

**Show pixel colours**, above the stage, shows what each light gets right now: strip
effects, layers aimed at a group, the light test and blackout too.

**Add array…** lays out several zig-zag strips at once, each on its own universe,
and skips universes another controller already uses. On DDP and USB they follow on from each
other.

## Settings for one light

Click a light on the stage or in the list (one you click on the stage comes into sight in the list). Its settings are under the stage:

![A selected fixture](images/output-selected.png)

- **Test this light** – red, green, blue, white, then a dot from the first pixel. Checks colour order and wiring.
- **Edit type** – open its fixture type to change the colour order or channels.
- **Live channels** – the values being sent to it right now.
- **Address** – which controller, universe and start address it uses (on DDP, its first LED).
- **Position & size**, **Wiring & colour** (snake, reverse, RGBW white mode).
- **Groups** – which groups it belongs to. See [Groups](10-Groups-and-sections.md).

**Duplicate** and **Delete** sit under the list of lights.

## The fixture library

**Setup › Fixture library** has **1,781 lights** built in (from QLC+), with every
channel explained.

![Searching the fixture library](images/library-search.png)

1. Click **Library**.
2. Search by brand, model, type or channel count: *"par 7ch"*, *"16 channel moving head"*, *"pixel bar"*, *"chauvet slimpar"*.
3. Click a result. Each shows its type, channel count and a coloured pinout of its channels.
4. Pick the **mode** your light is set to (check the light's own menu).
5. Click **Add and place in Output**.

Tick **Only lights Kickline can drive** to hide ones it can't use yet.

**Not in the list?** Download it from [open-fixture-library.org](https://open-fixture-library.org)
as a **QLC+ fixture** (`.qxf`) and drag the file onto the Kickline window.

**Making your own** pixel panel or strip: **+ New**, then set the pixels across
and down, colour order and channels per pixel.

## Moving heads

> **Not tried on a real light yet.** Kickline's moving heads were made and checked without
> one. For your first, stand where the beam can't reach you, and use **Slow test**.

Add them from the fixture library like any other light, then open **Setup › Moving heads**.
None yet? **Put four example heads on the stage** shows how it works. They send nothing.

![Aiming moving heads](images/heads-aim.png)

1. Pick a head. With **Mirrored pairs** ticked, the one opposite moves the other way.
2. Say whether it is **hung** or **on the floor**.
3. **Drag the dot**: left and right is pan, up and down is tilt. The real heads follow in white while DMX is on, until you leave the page.
4. Turns the wrong way? **Flip pan** or **Flip tilt**, for that head only.
5. Aim them all, then press **Set** beside a **position**. The moves Hold still, Gather and Snap use them.

**Limits:** the stripes are where a beam would meet people's eyes. You can't aim there, and a
move that crosses them goes dark until it's past. **Change the area** to fit your room, and
check it with your own eyes: Kickline can't see where people stand. **Fastest** is how fast
the motors may turn.

**What it can do** shows the colours on a head's wheel, its gobos and its strobe, as the
fixture library has them.

- A head that can't mix colours shows the one on its **wheel** that is nearest to the look's.
- Click a **gobo's** number to leave it out. It goes for every head of that kind.
- Which moves use gobos or strobe is set [with the moves](07-Auto-mode.md#moves-for-moving-heads).
- Nothing here for your head? Its fixture file doesn't say what its wheels hold. They stay open then.

A few heads can't be made dark over DMX at all. Those take no part in the moves and stay at
the first position. The page says so when you pick one.

What they do to the music is in [Moves for moving heads](07-Auto-mode.md#moves-for-moving-heads).

---
[← Performing live](08-Performing-live.md) · [Next: Groups and song sections →](10-Groups-and-sections.md)
