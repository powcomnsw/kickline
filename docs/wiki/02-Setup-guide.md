[← Install](01-Install.md) · **2. The setup guide** · [Next: Connect your music →](03-Connect-music.md)

# 2. The setup guide

Four short steps: find your controller, tell Kickline what lights you have,
check each one, then play. About five minutes.

**Before you start:** plug your controller into the computer (an Ethernet port, a
USB Ethernet adapter, or a USB DMX adapter), switch it on, and connect your
lights to it.

> The guide opens by itself the first time. To open it again, click the **show
> name** in the top bar and choose **Setup guide…**.

---

## Step 1 – Find your controller

Kickline listens for controllers on the network. When yours shows up, click it,
then **Next**.

![Step 1: find your controller](images/guide-step1-controller.png)

**Not showing up?** After a few seconds Kickline shows **Not showing up?** with
this computer's network addresses. The computer and the controller must be on the same
network. Many controllers come set to an address starting `2.` or `192.168.`. On a Mac:

1. Open **System Settings › Network ›** your Ethernet adapter **› Details › TCP/IP**.
2. Set **Configure IPv4** to **Manually**.
3. For a controller at `2.0.0.10`, use IP address **`2.0.0.100`** and subnet mask **`255.0.0.0`**.
4. Also check **System Settings › Privacy & Security › Local Network** has Kickline switched on.

**On Windows:** Settings › Network & internet › Ethernet › IP assignment › **Edit**,
choose **Manual**, switch on IPv4 and use the same address and mask.

**Still not there, or something else?** Tick **My controller isn't listed, or it's a USB
adapter: set it up by hand**, and choose how it's reached:

| Choose | Then |
|---|---|
| **Art-Net** or **sACN (E1.31)** | Type its **IP address** (Art-Net only) and **First universe**: look on its label or in its manual |
| **DDP (WLED)** | Type its **IP address**: its web page shows it |
| **USB DMX adapter** | Choose the adapter |

Then click **Next**.

---

## Step 2 – What lights do you have?

Pick the kind of light, fill in the boxes, then click **Add**.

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

**Pars, bars, other lights**: opens the fixture library with 1,781 lights.
See [Setting up your lights](09-Setting-up-your-lights.md#the-fixture-library).

The green line shows what's in your show so far. Add more of another kind if
you need to, then click **Next: test them**.

---

## Step 3 – Check each light

Press **Test this light** next to each one and look at the real light.
Everything else goes dark while you test.

![Step 3: test each light](images/guide-step3-test.png)

The test runs **red, green, blue, white**, then a **dot running from the first
pixel**. Kickline tells you what you should see ("The light should be all BLUE").

| You see | Fix |
|---|---|
| The wrong colour | The colour order is wrong. Change it (for example RGB → GRB) in the fixture type |
| The dot runs the wrong way | Turn on **Reverse** for that fixture in Setup › Output |
| Nothing at all | Check the controller's IP and universe in Setup › Output, and Setup › Diagnostics for network problems |

Press **Stop test**, then **Next**.

---

## Step 4 – You're ready to play

![Step 4: ready](images/guide-step4-ready.png)

Your lights now show the same picture as the **Stage preview** on the Live page.
Things to try:

- **Click a clip** to launch it. Each row is a layer; layers mix on top of each other.
- **Click a palette** under the clips to recolour everything.
- **Press A** to let Auto run the lights.
- **Feed it music** so the lights react to the kick, snare and bass. Click
  **Connect music (rekordbox)** to go straight there.

Click **Finish**. Your show saves by itself, and **⌘Z** (Ctrl+Z on Windows) undoes anything.

> **Want to see a full show straight away?** click **Design**, scroll down on the
> right, and **Start a show from the example stage** opens a ready-made rig with groups and a look for every
> part of a song.

---
[← Install](01-Install.md) · [Next: Connect your music →](03-Connect-music.md)
