// Tells Kickline what each deck of Mixxx plays, over a (virtual) MIDI port.
//
// It only reads: there is no setValue in here, so nothing in Mixxx can change.
//
// Each message is a system exclusive one: F0 7D 4B 4C 01 <kind> ... F7
// (7D: for anyone's own use; 4B 4C: "KL"; 01: the version of all this).
// Numbers are sent seven bits a byte, the biggest first.
//
//   kind 1, a deck moves (some 15 times a second while it plays):
//     deck (1) flags (1: playing) position (5: of 2^32) beat (2: of 2^14)
//     speed (3: x 2^18) clock (4: ms)
//   kind 2, a deck's track (when it changes, and every 2 s):
//     deck (1) samples (6) rate (3: Hz) bpm (3: x 100)
//   kind 3, the mixer (when it changes, and every 2 s):
//     crossfader (2: 0..2^14-1, left to right) curve (1) then for each deck:
//     side (1: 0 left, 1 middle, 2 right) volume (2: x 2^13) gain (2: x 2^11)

// eslint-disable-next-line no-var
var Kickline = {};

Kickline.DECKS = 4;

// For the trial: also writes what it sends, and how long a message takes to
// come round again, to Mixxx's own log. It stops by itself after this long.
Kickline.TRIAL_MINUTES = 20;

Kickline.number = function(value, bytes) {
    const top = Math.pow(2, 7 * bytes) - 1;
    let left = Math.min(top, Math.max(0, Math.round(value)));
    const out = [];
    for (let i = 0; i < bytes; i++) {
        out.unshift(left % 128);
        left = Math.floor(left / 128);
    }
    return out;
};

Kickline.read = function(bytes, from, many) {
    let value = 0;
    for (let i = from; i < from + many; i++) {
        value = value * 128 + bytes[i];
    }
    return value;
};

Kickline.send = function(kind, body) {
    const message = [0xF0, 0x7D, 0x4B, 0x4C, 0x01, kind].concat(body, [0xF7]);
    midi.sendSysexMsg(message, message.length);
    Kickline.sent += 1;
};

Kickline.clock = function() {
    return Date.now() % 268435456;
};

Kickline.deck = function(d) {
    const g = `[Channel${d}]`;
    const at = engine.getValue(g, "playposition");
    const beat = engine.getValue(g, "beat_distance");
    const speed = engine.getValue(g, "rate_ratio");
    const playing = engine.getValue(g, "play") > 0 ? 1 : 0;
    const now = Date.now();
    Kickline.send(1, [d, playing].concat(
        Kickline.number(at * 4294967296, 5),
        Kickline.number(beat * 16383, 2),
        Kickline.number(speed * 262144, 3),
        Kickline.number(now % 268435456, 4)));
    Kickline.note([d, playing, now, at.toFixed(7), beat.toFixed(4), speed.toFixed(5)]);
};

Kickline.track = function(d) {
    const g = `[Channel${d}]`;
    const loaded = engine.getValue(g, "track_loaded") > 0;
    const samples = loaded ? engine.getValue(g, "track_samples") : 0;
    const rate = loaded ? engine.getValue(g, "track_samplerate") : 0;
    const bpm = loaded ? engine.getValue(g, "file_bpm") : 0;
    Kickline.send(2, [d].concat(Kickline.number(samples, 6), Kickline.number(rate, 3), Kickline.number(bpm * 100, 3)));
    return `T${d},${samples},${rate},${bpm.toFixed(3)}`;
};

Kickline.mixer = function() {
    const fader = engine.getValue("[Master]", "crossfader");
    const curve = engine.getValue("[Mixer Profile]", "xFaderMode") > 0 ? 1 : 0;
    let body = Kickline.number((fader + 1) / 2 * 16383, 2).concat([curve]);
    let said = `M${fader.toFixed(3)},${curve}`;
    for (let d = 1; d <= Kickline.DECKS; d++) {
        const g = `[Channel${d}]`;
        const side = engine.getValue(g, "orientation");
        const volume = engine.getValue(g, "volume");
        const gain = engine.getValue(g, "pregain");
        body = body.concat([Math.max(0, Math.min(2, side))], Kickline.number(volume * 8192, 2), Kickline.number(gain * 2048, 2));
        said += `,${side}/${volume.toFixed(3)}/${gain.toFixed(3)}`;
    }
    Kickline.send(3, body);
    return said;
};

// The faders move many times a second: once every 50 ms is plenty.
Kickline.mixerMoved = function() {
    Kickline.moved = true;
};

Kickline.often = function() {
    if (Kickline.moved) {
        Kickline.moved = false;
        Kickline.note([Kickline.mixer()]);
    }
};

Kickline.everything = function() {
    for (let d = 1; d <= Kickline.DECKS; d++) {
        const said = Kickline.track(d);
        if (said !== Kickline.said[d]) {
            Kickline.said[d] = said;
            Kickline.note([said]);
        }
        // (A deck that stands still says so now and then.)
        if (engine.getValue(`[Channel${d}]`, "play") <= 0) {
            Kickline.deck(d);
        }
    }
    Kickline.mixer();
};

// ---- the trial

Kickline.note = function(what) {
    if (Kickline.trial) {
        Kickline.notes.push(what.join(","));
    }
};

Kickline.write = function() {
    if (!Kickline.trial) {
        return;
    }
    const r = Kickline.round;
    const mean = r.n ? (r.sum / r.n).toFixed(1) : "-";
    console.warn(`KICKLINE ${Date.now()} sent ${Kickline.sent} back ${Kickline.back} round ${mean}/${r.most} ms | ${Kickline.notes.join(" ")}`);
    Kickline.notes = [];
    Kickline.round = {n: 0, sum: 0, most: 0};
    if (Date.now() - Kickline.began > Kickline.TRIAL_MINUTES * 60000) {
        console.warn("KICKLINE trial over: still sending, no longer writing it down");
        Kickline.trial = false;
    }
};

// A virtual port gives back what is sent into it.
Kickline.incomingData = function(data) {
    if (!Kickline.trial || data[0] !== 0xF0 || data[1] !== 0x7D || data[2] !== 0x4B || data[3] !== 0x4C) {
        return;
    }
    Kickline.back += 1;
    if (data[5] === 1) {
        const took = Kickline.clock() - Kickline.read(data, 18, 4);
        const r = Kickline.round;
        r.n += 1;
        r.sum += took;
        r.most = Math.max(r.most, took);
    }
};

// ----

Kickline.init = function() {
    Kickline.sent = 0;
    Kickline.back = 0;
    Kickline.moved = true;
    Kickline.said = [];
    Kickline.notes = [];
    Kickline.round = {n: 0, sum: 0, most: 0};
    Kickline.began = Date.now();
    Kickline.trial = Kickline.TRIAL_MINUTES > 0;
    const listen = function(group, key, then) {
        engine.makeConnection(group, key, then);
    };
    for (let d = 1; d <= Kickline.DECKS; d++) {
        const g = `[Channel${d}]`;
        const moves = function() {
            Kickline.deck(d);
        };
        listen(g, "playposition", moves);
        listen(g, "play", moves);
        listen(g, "track_loaded", Kickline.everything);
        listen(g, "file_bpm", Kickline.everything);
        ["volume", "pregain", "orientation"].forEach(function(key) {
            listen(g, key, Kickline.mixerMoved);
        });
    }
    listen("[Master]", "crossfader", Kickline.mixerMoved);
    engine.beginTimer(50, Kickline.often);
    engine.beginTimer(2000, Kickline.everything);
    if (Kickline.trial) {
        engine.beginTimer(1000, Kickline.write);
        console.warn(`KICKLINE trial 1 begins, output delay ${engine.getValue("[Master]", "latency")} ms, ${engine.getValue("[Master]", "samplerate")} Hz`);
    }
    Kickline.everything();
};

// Every deck stopped: Kickline goes back to listening at once.
Kickline.shutdown = function() {
    for (let d = 1; d <= Kickline.DECKS; d++) {
        Kickline.send(2, [d].concat(Kickline.number(0, 12)));
    }
    Kickline.write();
};
