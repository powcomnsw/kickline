[← Saving](11-Saving.md) · **12. Troubleshooting** · [Keyboard shortcuts →](Keyboard-shortcuts.md)

# 12. Troubleshooting

**First, look at the Live page.** The **DMX** button says whether the lights are
being reached, and with Auto on, a line at the top of its column says in plain words
what's wrong. **Music ›** lists any alerts. Then open **Setup › Diagnostics**: it checks
everything Kickline depends on and explains each problem.

![Setup › Diagnostics](images/setup-diagnostics.png)

---

## The lights don't come on

Work down this list:

1. **Is DMX on?** The button in the top bar should be green and say **DMX sending**. Click **DMX off** to switch it on.
2. **Is Master up and Blackout off?** Slide **Master** right. If **Blackout** is lit, press **B**.
3. **Can the computer see the controller?** Go to **Setup › Output** and click **Find controllers**. If nothing appears, see *"My controller isn't found"* below.
4. **Is the address right?** Select the controller and check **Target IP** and **Universe** match the controller (for USB, the **Adapter**).
5. **Is the wiring right?** Click **Test the wiring** and watch which lights come on. See [universe sweep](09-Setting-up-your-lights.md#check-your-wiring-with-a-universe-sweep).
6. **Is anything being sent?** **Setup › DMX values** shows every channel going out, live.

![Setup › DMX values](images/setup-dmx.png)

## My controller isn't found

- The computer and controller must be on the **same network**. Many controllers use
  addresses starting `2.`: set your Mac's Ethernet to **Manually**, IP
  **`2.0.0.100`**, subnet mask **`255.0.0.0`** (System Settings › Network ›
  your adapter › Details › TCP/IP).
- On a Mac, check **System Settings › Privacy & Security › Local Network** has Kickline switched on.
- On Windows, let Kickline through **Windows Firewall**.
- Some controllers don't answer the search, but still work. Enter the IP by hand.
- The search is for Art-Net. sACN, DDP and USB adapters are [set up by hand](09-Setting-up-your-lights.md#add-a-controller-by-hand).

## My USB adapter isn't in the list, or the lights stay dark

- Not in the list? The computer may need the adapter's driver. Most have an FTDI chip inside: the driver is on [ftdichip.com](https://ftdichip.com/drivers/vcp-drivers/), and the adapter's maker links to the right one.
- *"Another program is using it"*? Close the other lighting program. Kickline carries on by itself.
- In use, but the lights stay dark? Set **Speaks** to **DMX USB Pro** or **Open DMX** yourself, and check the lights are addressed between 1 and 512.

## The colours are wrong

Red shows as green (or similar)? The **colour order** is wrong. Select the light
in Setup › Output, click **Test this light**, and change the colour order (RGB,
GRB…) with **Edit type** until the test colours match.

## Effects run the wrong way along a strip

Turn on **Reverse** for that fixture (Setup › Output › select it › *Wiring &
colour*). For panels wired back and forth, tick **Snake**.

## The lights light up one universe late

Your controller counts universes from 1. Set the controller's **Universe** one lower.

## No music / the lights don't react

1. Go to **Setup › Music**. Is a **Source** picked? With rekordbox on macOS 14.2+, click **Use rekordbox (direct)**. On Windows, pick the device rekordbox or Mixxx plays through, marked **(loopback)**.
2. Do the bars under **What Kickline hears** move? If not, check a track is playing, then click **Refresh**.
3. Bars too small? Raise **Input gain** under **Advanced**.
4. Drums missed? Move that drum's **sensitivity** slider right, also under **Advanced**.
5. On a Mac, check **System Settings › Privacy & Security › Screen & System Audio Recording** has Kickline switched on.

**"No music: … isn't connected"** on Live: the sound card or device Kickline listens to isn't there.
Plug it in again and Kickline carries on with it by itself, in another USB socket too. Or press
**Choose another**.

## The flashes land late

Open **Setup › Music** and raise **Fire early** under **Beat and timing** (start around
20 ms). Using Ableton Link helps a lot: see [Connect your music](03-Connect-music.md#lock-to-rekordboxs-beat-ableton-link).

## Pixel strips flicker or glitch

Some pixel controllers glitch when fed too fast. Select the controller in
Setup › Output and set **Refresh** to a cap. 30 Hz is a safe start.

## Link says "waiting for rekordbox"

rekordbox must be in **Performance** mode with **LINK** on in the global section
and on the decks, on the same Wi-Fi or network as Kickline.

## A clip says "File missing"

The show uses an effect from the Effects library that isn't on this computer.
Right-click the clip and press **Get**. The clip's settings are kept. With no
internet, copy the `.kickfx` file into `Documents/Kickline/Effects`.

## A clip says "Too slow: off"

The effect took too long to draw, so Kickline switched it off to keep the rest
of the show on time. Right-click the clip and press **Try again**, or pick
another effect.

## "Can't reach the library"

Everything you've got still works. Check the internet connection (a venue's
Wi-Fi often wants you to log in first), then press **Try again**.

## "Kickline can't save its settings"

The theme, the music source, the panels' widths and the like couldn't be written to disk, with
the reason under it: usually the disk is full, or the folder is locked. Everything works as it
is, but next time those settings are back to what they were. **Setup › Diagnostics** names the
file, under **Saving**. (A show that can't be saved says so in the top bar, beside its name.)

## My show won't open

Kickline never overwrites a show it can't read. It renames it *"… (couldn't
open).json"* and keeps it. Open a backup instead: show menu › **Show backups**.
See [Saving](11-Saving.md#backups).

"It was saved by a newer Kickline" means just that: the show is fine, and opens once this
Kickline is updated. See [A show from a newer Kickline](11-Saving.md#a-show-from-a-newer-kickline).

---

## "That page hit an error, so it was closed"

Something went wrong on the page you had open. Kickline went back to Live, and your
lights never stopped. If Live can't be shown either, you get a plain page with
**Try again now** and **Blackout**; the lights carry on behind it. Either way
Kickline has kept a report of what happened: please send it, as below.

## Send a problem report

1. Open **Setup › Diagnostics**.
2. Under **Something went wrong?**, type what happened.
3. Leave **Include my show** ticked if you're happy to share your show (it contains IP addresses and device names).
4. Click **Save a report**.
5. A file called `kickline-report-….json` appears on your **Desktop**. Attach it to a
   [new issue on GitHub](https://github.com/powcomnsw/kickline/issues/new).

Nothing is uploaded by Kickline itself.

**Did it happen last night?** Kickline keeps a log of the last ten times it ran: each look and
why it came, what you pressed, the tracks, and every warning, all with the time. The report has
this time and the one before in it. To read them yourself: **Setup › Diagnostics**, open
**Event log** at the bottom, and click **Show the files**.

**Lights doing the wrong thing at the wrong time?** Record the set and send that too:
see [Recording a set](13-Watching-a-set.md#recording-a-set). The report and the
recording both say which version and build you have.

---
[← Saving](11-Saving.md) · [Keyboard shortcuts →](Keyboard-shortcuts.md)
