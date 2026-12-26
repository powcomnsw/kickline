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
//   kind 4, how far up each deck's bass is (with kind 3):
//     bass (2: x 2^12; 0 when it is switched off)

// eslint-disable-next-line no-var
var Kickline = {};

Kickline.DECKS = 4;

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

Kickline.send = function(kind, body) {
    const message = [0xF0, 0x7D, 0x4B, 0x4C, 0x01, kind].concat(body, [0xF7]);
    midi.sendSysexMsg(message, message.length);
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
};

Kickline.track = function(d) {
    const g = `[Channel${d}]`;
    const loaded = engine.getValue(g, "track_loaded") > 0;
    const samples = loaded ? engine.getValue(g, "track_samples") : 0;
    const rate = loaded ? engine.getValue(g, "track_samplerate") : 0;
    const bpm = loaded ? engine.getValue(g, "file_bpm") : 0;
    Kickline.send(2, [d].concat(Kickline.number(samples, 6), Kickline.number(rate, 3), Kickline.number(bpm * 100, 3)));
};

// A deck's equaliser: its first knob is the bass.
Kickline.eq = function(d) {
    return `[EqualizerRack1_[Channel${d}]_Effect1]`;
};

Kickline.mixer = function() {
    const fader = engine.getValue("[Master]", "crossfader");
    const curve = engine.getValue("[Mixer Profile]", "xFaderMode") > 0 ? 1 : 0;
    let low = [];
    let body = Kickline.number((fader + 1) / 2 * 16383, 2).concat([curve]);
    for (let d = 1; d <= Kickline.DECKS; d++) {
        const g = `[Channel${d}]`;
        const side = engine.getValue(g, "orientation");
        const volume = engine.getValue(g, "volume");
        const gain = engine.getValue(g, "pregain");
        const bass = Kickline.eq(d);
        low = low.concat(Kickline.number((engine.getValue(bass, "button_parameter1") > 0 ? 0 : engine.getValue(bass, "parameter1")) * 4096, 2));
        body = body.concat([Math.max(0, Math.min(2, side))], Kickline.number(volume * 8192, 2), Kickline.number(gain * 2048, 2));
    }
    Kickline.send(3, body);
    Kickline.send(4, low);
};

// The faders move many times a second: once every 50 ms is plenty.
Kickline.mixerMoved = function() {
    Kickline.moved = true;
};

Kickline.often = function() {
    if (Kickline.moved) {
        Kickline.moved = false;
        Kickline.mixer();
    }
};

Kickline.everything = function() {
    for (let d = 1; d <= Kickline.DECKS; d++) {
        Kickline.track(d);
        // (A deck that stands still says so now and then.)
        if (engine.getValue(`[Channel${d}]`, "play") <= 0) {
            Kickline.deck(d);
        }
    }
    Kickline.mixer();
};

Kickline.init = function() {
    Kickline.moved = true;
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
        ["parameter1", "button_parameter1"].forEach(function(key) {
            listen(Kickline.eq(d), key, Kickline.mixerMoved);
        });
    }
    listen("[Master]", "crossfader", Kickline.mixerMoved);
    engine.beginTimer(50, Kickline.often);
    engine.beginTimer(2000, Kickline.everything);
    Kickline.everything();
};

// Every deck stopped: Kickline goes back to listening at once.
Kickline.shutdown = function() {
    for (let d = 1; d <= Kickline.DECKS; d++) {
        Kickline.send(2, [d].concat(Kickline.number(0, 12)));
    }
};
