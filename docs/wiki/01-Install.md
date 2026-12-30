[← Guide home](README.md) · **1. Install** · [Next: The setup guide →](02-Setup-guide.md)

# 1. Install Kickline

Kickline runs on a **Mac** (macOS 11 or newer) and on **Windows** (64-bit). To
capture rekordbox directly on a Mac, with no extra software, you need
**macOS 14.2 or newer**.

- [On a Mac](#on-a-mac)
- [On Windows](#on-windows)
- [New versions](#new-versions)

## On a Mac

### Download and install

1. Go to the [latest release](https://github.com/powcomnsw/kickline/releases/latest).
2. Under **Assets**, click the file ending in **`.dmg`** to download it.
3. Open the downloaded `.dmg`.
4. Drag **Kickline** into the **Applications** folder.

### Open it the first time

Kickline isn't signed by Apple yet, so macOS stops it the first time.

1. Open **Applications**, **right-click** Kickline and choose **Open**.
2. If macOS still says it "can't be opened":
   1. Close the message.
   2. Open **System Settings › Privacy & Security**.
   3. Scroll down and click **Open Anyway** next to Kickline, then confirm.

You only do this once.

### Say Allow to the permission questions

Kickline asks for three things. Say **Allow** to each:

| Permission | Why Kickline needs it |
|---|---|
| **System Audio Recording** | To hear rekordbox directly |
| **Local Network** | To talk to your lighting controller, and to Ableton Link |
| **Microphone** | Only if you use an audio interface or BlackHole |

> **Clicked Don't Allow by mistake?** Open **System Settings › Privacy & Security**,
> turn Kickline on under *Screen & System Audio Recording*, *Microphone* and
> *Local Network*, then quit and reopen Kickline.

## On Windows

1. Go to the [latest release](https://github.com/powcomnsw/kickline/releases/latest).
2. Under **Assets**, click the file ending in **`-Setup.exe`** to download it.
3. Open it. Kickline isn't signed by Microsoft yet, so Windows may say
   **Windows protected your PC**: click **More info**, then **Run anyway**.
4. Follow the installer. Kickline is then in the Start menu.

If Windows Firewall asks, let Kickline use your network: that's how it reaches
your lights.

## New versions

Each time you open it, and every hour, Kickline looks whether there is a new version, while no music plays. If there is,
it says so on **Live**, beside the waveform, and puts a dot on **Setup**.

![Setup › Updates](images/updates.png)

Under **Setup › Updates** you see what the new version brings, and choose what happens:

| Choose | And then |
|---|---|
| **Notify** | It says so, and you press **Update now** when it suits you. This is how it starts |
| **Automatically** (Windows) | It's fetched in the background and goes in when you close Kickline. The next time you open it, it's the new one |
| **Manually** | Nothing, until you press **Look now** |

- **Never during a set.** Nothing is fetched while music plays, a set is being recorded or **Show mode**
  is on, and nothing goes in by itself within ten minutes of the last music.
- **Update now** closes Kickline, puts the new one in and opens it again. Your shows and settings stay.
  Start playing while it's still being fetched, and Kickline stays open: press it again when the set is over.
- **If Windows or a virus scanner won't have it**, Kickline stays open, says why, and nothing changes.
  Kickline isn't signed yet, so a scanner may take it for something it isn't.
- **On a Mac**, **Get it** fetches the new version and opens it. Close Kickline and drag the new one into
  **Applications**, as the first time. macOS then asks for its permissions once more.
- **What's new** opens once after an update. **Show me** takes you to the page it's on.

Each file is checked against the fingerprint GitHub has of it, and thrown away if it isn't the same.
You can also get a new version by hand, as above.

## What you'll see

The **setup guide** opens by itself the first time.

![The setup guide's first screen](images/guide-welcome.png)

- Have your controller plugged in and switched on? Click **Set up my lights** and
  carry on with [the setup guide](02-Setup-guide.md).
- Just want to look around first? Click **Just look around**. The demo show
  plays on screen, no lights needed. You can open the guide again any time from
  the show menu (click the show's name in the top bar).

> **Used Lumen before?** Kickline used to be called Lumen. It moves your old
> shows and settings across by itself.

---
[← Guide home](README.md) · [Next: The setup guide →](02-Setup-guide.md)
