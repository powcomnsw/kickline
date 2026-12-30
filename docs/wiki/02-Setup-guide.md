[← Install](01-Install.md) · **2. The setup guide** · [Next: Connect your music →](03-Connect-music.md)

# 2. The setup guide

Four short steps: find your controller, tell Kickline what lights you have,
check each one, then play. About five minutes.

**Before you start:** plug your controller into the computer (an Ethernet port, a
USB Ethernet adapter, or a USB DMX adapter), switch it on, and connect your
lights to it.

**Nothing in your show changes until you click "Add these and test them".** Until then you
can go back or close the guide at any time, and everything is as it was.

> The guide opens by itself the first time. To open it again, click the **show
> name** in the top bar and choose **Setup guide…**.

**With a show open** the first page gives you two ways:

| Choose | What it does |
|---|---|
| **Start a new show** | Your lights go in a show of their own. The one that is open stays as it is |
| **Add lights to this show** | The guide first asks which of the show's controllers they are on, or whether it's another one |

---

## Step 1 – Find your controller

Kickline listens for controllers on the network. When yours shows up, click it,
then **Next**.

![Step 1: find your controller](images/guide-step1-controller.png)

**Adding lights to a show?** Its own controllers are at the top, each with its address and how
many lights it has. The settings of the one you pick stay as they are. For one that isn't there yet,
choose **Another controller**.

**Not showing up?** Click **Not showing up?** for this computer's network addresses. The
computer and the controller must be on the same network. Many controllers come set to an
address starting `2.` or `192.168.`. On a Mac:

1. Open **System Settings › Network ›** your Ethernet adapter **› Details › TCP/IP**.
2. Set **Configure IPv4** to **Manually**.
3. For a controller at `2.0.0.10`, use IP address **`2.0.0.100`** and subnet mask **`255.0.0.0`**.
4. Also check **System Settings › Privacy & Security › Local Network** has Kickline switched on.

**On Windows:** Settings › Network & internet › Ethernet › IP assignment › **Edit**,
choose **Manual**, switch on IPv4 and use the same address and mask.

**Still not there, or something else?** Choose **My controller isn't listed, or it's a USB
adapter: set it up by hand**, and how it's reached:

| Choose | Then |
|---|---|
| **Art-Net** or **sACN (E1.31)** | Type its **IP address** (Art-Net only) and **First universe**: look on its label or in its manual |
| **DDP (WLED)** | Type its **IP address**: its web page shows it |
| **USB DMX adapter** | Choose the adapter |

Then click **Next**.

---

## Step 2 – What lights do you have?

Pick the kind of light, fill in the boxes, then click **Add**. The new lights are listed
underneath, with the universes they'll use. **×** takes one off the list again.

![Step 2: add your lights](images/guide-step2-lights.png)

**LED strips / pixel tape**

| Box | What to put |
|---|---|
| How many strips | How many strips are plugged into the controller |
| LEDs per strip | Count the pixels on one strip. 5 m of 30/m tape is **150** |
| Colour order | Usually **GRB** for WS2812-type tape. Not sure? Leave it; step 3 tells you |
| Laid out | **Side by side, across** or **Standing up** |
| Wiring | Tick **Zig-zag** if each strip runs back the other way |
| Universes | Tick **Each strip starts on its own universe** if your controller works that way (most pixel controllers do). Not there with DDP and USB, which have none |

**Pixel panel / matrix**: enter the pixels across and down, the colour order,
and tick **Snake** if the rows go back and forth.

**Pars, bars, other lights**: search the fixture library (1,781 lights) right there, pick
yours, choose the mode it's set to, and say how many. The list then says which **address** to
set each of them to. More on [the fixture library](09-Setting-up-your-lights.md#the-fixture-library).

![Pars from the library, with the address each has to be set to](images/guide-step2-pars.png)

Add more of another kind if you need to, then click **Add these and test them**. Now they
are in your show: the first time they take the place of the demo's lights.

---

## Step 3 – Check each light

Press **Start the test** and look at the real light. Everything else goes dark while you test.
If **DMX** is off, this switches it on.

![Step 3: test each light](images/guide-step3-test.png)

The test runs **red, green, blue, white**, then a **dot running from the first
pixel**. Kickline tells you what you should see ("It should be all BLUE"). Is it right? Press
**It's right**, and it goes on to the next light.

| You see | Fix |
|---|---|
| The wrong colour | The colour order is wrong. Click **Back**, take the lights off the list with **×**, and add them with another order (for example RGB instead of GRB) |
| The dot runs the wrong way | Turn on **Reverse** for that light in Setup › Output |
| Nothing at all | Click **Back** and look at the controller's address and universe. Setup › Diagnostics looks for network problems |
| Something else, on a par or bar | See that the light is set to the address shown, and to the mode you picked |

**Back** takes the new lights out of your show again, and switches DMX off if the test had
switched it on. No lights here right now? **Skip the test**: every light has the same test in
**Setup › Output**, any time.

---

## Step 4 – You're ready to play

The last page says how many of your lights you've checked, with the way back to the test for
the others. Kickline can't see your lights; only you can.

![Step 4: ready](images/guide-step4-ready.png)

Once DMX is on, your lights show the same picture as the **Stage preview** on the Live page.
Things to try:

- **Click a clip** to launch it. Each row is a layer; layers mix on top of each other.
- **Click a palette** under the clips to recolour everything.
- **Press A** to let Auto run the lights.
- **Feed it music** so the lights react to the kick, snare and bass. **Connect music** goes
  straight there.
- **Arrange lights on the canvas** opens Setup › Output, to put each light where it is on
  your stage.

Click **Finish**. Your show saves by itself, and **⌘Z** (Ctrl+Z on Windows) undoes anything.

> **Want to see a full show straight away?** click **Design**, scroll down on the
> right, and **Start a show from the example stage** opens a ready-made rig with groups and a look for every
> part of a song.

---
[← Install](01-Install.md) · [Next: Connect your music →](03-Connect-music.md)
