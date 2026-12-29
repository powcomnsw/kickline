//! USB DMX adapters. Two kinds: the ones with a processor inside (ENTTEC's DMX
//! USB Pro, and the many that speak its language), which are told the levels
//! and keep the cable fed by themselves; and plain USB-to-DMX cables (ENTTEC's
//! Open DMX and other FTDI ones), where every frame has to be timed from here.

use serialport::{ClearBuffer, ErrorKind, SerialPort, SerialPortType, UsbPortInfo};
use std::io;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// The channels of a universe: all that one adapter carries.
pub const SLOTS: usize = 512;
/// As fast as DMX goes with all 512 channels.
pub const FASTEST: u16 = 40;
/// How long 513 bytes are on their way down a DMX cable (11 bits each, 250,000 a second).
const ON_THE_WIRE: Duration = Duration::from_micros(513 * 44);
/// "How are you set up?" (Of all there is to ask a pro, the one that doesn't
/// make it stop sending.)
const ASK: [u8; 7] = [0x7E, 3, 2, 0, 0, 0, 0xE7];

/// What an adapter understands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Speaks {
    /// Ask it.
    #[default]
    Auto,
    /// ENTTEC's DMX USB Pro and everything that works like it.
    Pro,
    /// A plain cable: Open DMX, FTDI.
    Open,
}

/// One that is plugged in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Adapter {
    /// What a show remembers it by (`same`).
    pub id: String,
    /// "DMX USB PRO EN287341"
    pub name: String,
    /// Where it is now: "COM5", "/dev/cu.usbserial-EN287341".
    pub port: String,
}

fn adapter(port: &str, i: &UsbPortInfo) -> Adapter {
    let said = |s: &Option<String>| s.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let serial = said(&i.serial_number);
    let what = said(&i.product).or_else(|| said(&i.manufacturer)).unwrap_or_else(|| "USB adapter".into());
    Adapter {
        id: match &serial {
            Some(n) => format!("{:04x}:{:04x}:{n}", i.vid, i.pid),
            None => format!("{:04x}:{:04x}@{port}", i.vid, i.pid),
        },
        name: format!("{what} {}", serial.as_deref().unwrap_or(port)),
        port: port.into(),
    }
}

/// Every USB serial device that is plugged in, the ones that say DMX first.
pub fn adapters() -> Vec<Adapter> {
    let mut v: Vec<Adapter> = (serialport::available_ports().unwrap_or_default().into_iter())
        .filter(|p| !p.port_name.starts_with("/dev/tty.")) // (a Mac lists each one twice)
        .filter_map(|p| match p.port_type {
            SerialPortType::UsbPort(i) => Some(adapter(&p.port_name, &i)),
            _ => None,
        })
        .collect();
    v.sort_by_cached_key(|a| (!a.name.to_lowercase().contains("dmx"), a.name.clone()));
    v
}

/// Do these mean the same adapter? (Windows puts the letter of the channel
/// behind an FTDI serial number.)
pub fn same(a: &str, b: &str) -> bool {
    let but_a_letter = |long: &str, short: &str| !short.contains('@') && long.strip_prefix(short).is_some_and(|l| matches!(l, "A" | "B" | "C" | "D"));
    a == b || but_a_letter(a, b) || but_a_letter(b, a)
}

/// The adapters that are plugged in, looked for in the background and only
/// while someone wants to know: asking the computer can take a while. Cheap to clone.
#[derive(Clone, Default)]
pub struct Plugged(Arc<Mutex<Seen>>);

#[derive(Default)]
struct Seen {
    list: Option<Vec<Adapter>>,
    asked: Option<Instant>,
    looking: bool,
}

impl Plugged {
    /// None: it hasn't looked yet.
    pub fn list(&self) -> Option<Vec<Adapter>> {
        let mut s = hold(&self.0);
        s.asked = Some(Instant::now());
        if !s.looking {
            let seen = self.0.clone();
            s.looking = std::thread::Builder::new().name("usb-look".into()).spawn(move || loop {
                let list = adapters();
                let mut s = hold(&seen);
                s.list = Some(list);
                if s.asked.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
                    s.looking = false;
                    return;
                }
                drop(s);
                std::thread::sleep(Duration::from_millis(1500));
            }).is_ok();
        }
        s.list.clone()
    }
}

fn hold<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// Found, and being opened or asked what it is.
    Opening,
    /// Not plugged in: looked for until it is.
    NotThere,
    /// Plugged in, but it can't be used now (why). Tried again and again.
    Refused(String),
    Sending(Speaks),
}

struct Told {
    levels: [u8; SLOTS],
    /// Not sent yet.
    fresh: bool,
    hz: u16,
    state: State,
    stop: bool,
}

/// One adapter in use, on a thread of its own: opened, fed, and looked for
/// again when it is pulled out. Dropping it lets go of the adapter.
pub struct Out {
    told: Arc<(Mutex<Told>, Condvar)>,
}

impl Out {
    /// `find`: the port it is on now, if it is plugged in.
    pub fn start(find: impl Fn() -> Option<String> + Send + 'static, speaks: Speaks) -> Self {
        let told = Told { levels: [0; SLOTS], fresh: true, hz: FASTEST, state: State::Opening, stop: false };
        let told = Arc::new((Mutex::new(told), Condvar::new()));
        let shared = told.clone();
        if let Err(e) = std::thread::Builder::new().name("usb-dmx".into()).spawn(move || run(&shared, &find, speaks)) {
            hold(&told.0).state = State::Refused(e.to_string());
        }
        Out { told }
    }

    /// The levels from now on, sent at most `hz` times a second.
    pub fn show(&self, levels: &[u8], hz: u16) {
        let mut t = hold(&self.told.0);
        t.hz = hz.clamp(1, FASTEST);
        let n = levels.len().min(SLOTS);
        if t.levels[..n] != levels[..n] || t.levels[n..].iter().any(|&v| v != 0) {
            t.levels[..n].copy_from_slice(&levels[..n]);
            t.levels[n..].fill(0);
            t.fresh = true;
            self.told.1.notify_all();
        }
    }

    pub fn state(&self) -> State {
        hold(&self.told.0).state.clone()
    }
}

impl Drop for Out {
    fn drop(&mut self) {
        hold(&self.told.0).stop = true;
        self.told.1.notify_all();
    }
}

/// Wait until `ready`, at most until `until`. None: it is to stop.
fn wait(told: &(Mutex<Told>, Condvar), until: Instant, ready: impl Fn(&Told) -> bool) -> Option<()> {
    let mut t = hold(&told.0);
    loop {
        if t.stop {
            return None;
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() || ready(&t) {
            return Some(());
        }
        t = told.1.wait_timeout(t, left).unwrap_or_else(|e| e.into_inner()).0;
    }
}

fn run(told: &(Mutex<Told>, Condvar), find: &dyn Fn() -> Option<String>, speaks: Speaks) {
    let mut tries = 0u32;
    loop {
        let (state, gone) = match find() {
            None => (State::NotThere, false),
            Some(port) => {
                {
                    let mut t = hold(&told.0);
                    if !matches!(t.state, State::Refused(_)) {
                        t.state = State::Opening;
                    }
                }
                match open(&port) {
                    Err(e) => (State::Refused(why(&e)), false),
                    Ok(mut p) => {
                        tries = 0;
                        if feed(told, &mut *p, speaks).is_none() {
                            return;
                        }
                        (State::NotThere, true)
                    }
                }
            }
        };
        hold(&told.0).state = state;
        // (The first few soon after each other: switched off and on again, it
        // can take a moment before the last one has let go of it.)
        tries += 1;
        let pause = Duration::from_millis(if gone || tries < 5 { 150 } else { 1000 });
        if wait(told, Instant::now() + pause, |_| false).is_none() {
            return;
        }
    }
}

fn open(port: &str) -> serialport::Result<Box<dyn SerialPort>> {
    // DMX's own speed. (To a pro it makes no difference: there is no cable in between.)
    serialport::new(port, 250_000).stop_bits(serialport::StopBits::Two).timeout(Duration::from_millis(500)).open()
}

fn why(e: &serialport::Error) -> String {
    match e.kind {
        // It was there a moment ago, so this is what is left.
        ErrorKind::NoDevice => "another program is using it".into(),
        ErrorKind::Io(io::ErrorKind::PermissionDenied) => "this computer doesn't let Kickline use it".into(),
        _ => e.description.clone(),
    }
}

/// Keep it fed until it fails (Some) or is no longer wanted (None).
fn feed(told: &(Mutex<Told>, Condvar), p: &mut dyn SerialPort, speaks: Speaks) -> Option<()> {
    let speaks = match speaks {
        Speaks::Auto if is_a_pro(p) => Speaks::Pro,
        Speaks::Auto => Speaks::Open,
        s => s,
    };
    if speaks == Speaks::Open {
        // On these the line that asks to send holds the output shut.
        let _ = p.write_request_to_send(false);
    }
    {
        let mut t = hold(&told.0);
        (t.state, t.fresh) = (State::Sending(speaks), true);
    }
    let mut next = Instant::now();
    loop {
        wait(told, next, |_| false)?;
        if speaks == Speaks::Pro {
            // It goes on sending what it has. (Told again once a second, in case it lost it.)
            wait(told, Instant::now() + Duration::from_secs(1), |t| t.fresh)?;
        }
        let (levels, hz) = {
            let mut t = hold(&told.0);
            t.fresh = false;
            (t.levels, t.hz)
        };
        next = Instant::now() + Duration::from_secs_f64(1.0 / hz as f64);
        let sent = match speaks {
            Speaks::Open => open_frame(&mut Cable(p), &levels),
            _ => p.write_all(&pro_message(&levels)),
        };
        if sent.is_err() {
            return Some(());
        }
    }
}

/// "Send this": 512 levels behind the start code that says they are levels.
fn pro_message(levels: &[u8; SLOTS]) -> Vec<u8> {
    let n = (SLOTS + 1) as u16;
    let mut m = Vec::with_capacity(SLOTS + 6);
    m.extend_from_slice(&[0x7E, 6, n as u8, (n >> 8) as u8, 0]);
    m.extend_from_slice(levels);
    m.push(0xE7);
    m
}

fn is_a_pro(p: &mut dyn SerialPort) -> bool {
    let _ = p.clear(ClearBuffer::Input);
    let _ = p.set_timeout(Duration::from_millis(50));
    let (mut said, mut buf) = (Vec::new(), [0u8; 256]);
    let answers = (0..2).any(|_| {
        let asked = Instant::now();
        p.write_all(&ASK).is_ok()
            && loop {
                if let Ok(n) = p.read(&mut buf) {
                    said.extend_from_slice(&buf[..n]);
                }
                if is_answer(&said) {
                    break true;
                }
                if asked.elapsed() > Duration::from_millis(300) {
                    break false;
                }
            }
    });
    let _ = p.set_timeout(Duration::from_millis(500));
    answers
}

/// Is there a whole "this is how I am set up" in what it said?
fn is_answer(said: &[u8]) -> bool {
    (0..said.len()).any(|i| {
        let m = &said[i..];
        m.len() > 5 && m[..2] == [0x7E, 3] && {
            let n = u16::from_le_bytes([m[2], m[3]]) as usize;
            n >= 5 && m.get(4 + n) == Some(&0xE7)
        }
    })
}

/// A DMX cable, as far as a frame needs it.
trait Line {
    /// Hold the line low (the pause that starts a frame), or let it go.
    fn low(&mut self, on: bool) -> io::Result<()>;
    fn put(&mut self, bytes: &[u8]) -> io::Result<()>;
}

struct Cable<'a>(&'a mut dyn SerialPort);

impl Line for Cable<'_> {
    fn low(&mut self, on: bool) -> io::Result<()> {
        Ok(if on { self.0.set_break() } else { self.0.clear_break() }?)
    }

    fn put(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.0.write_all(bytes)?;
        self.0.flush()
    }
}

/// One frame down a plain cable: low, high, the start code and 512 levels. It
/// comes back when they are out: the computer has long handed them over by
/// then, so that is timed, with a little to spare for what the adapter keeps.
fn open_frame(line: &mut dyn Line, levels: &[u8; SLOTS]) -> io::Result<()> {
    let mut bytes = [0u8; SLOTS + 1];
    bytes[1..].copy_from_slice(levels);
    line.low(true)?;
    std::thread::sleep(Duration::from_micros(120));
    line.low(false)?;
    std::thread::sleep(Duration::from_micros(20));
    let start = Instant::now();
    line.put(&bytes)?;
    std::thread::sleep((ON_THE_WIRE + Duration::from_micros(2500)).saturating_sub(start.elapsed()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pro_is_told_the_whole_universe() {
        let mut levels = [0u8; SLOTS];
        (levels[0], levels[511]) = (7, 9);
        let m = pro_message(&levels);
        assert_eq!(m.len(), 5 + 512 + 1);
        assert_eq!(&m[..6], &[0x7E, 6, 0x01, 0x02, 0, 7], "send DMX, 513 bytes, start code 0, channel 1");
        assert_eq!(&m[516..], &[9, 0xE7]);
    }

    /// Only a whole answer counts: not the echo of our own question that a
    /// plain cable can hand back, nor DMX that happens to look a bit like it.
    #[test]
    fn only_a_pro_answers_the_question() {
        let answer = [0x7E, 3, 5, 0, 0x2C, 1, 9, 1, 40, 0xE7];
        assert!(is_answer(&answer));
        assert!(is_answer(&[&[0, 0xE7, 0x7E, 5, 1, 0][..], &answer].concat()), "after the end of something else");
        assert!(!is_answer(&ASK), "an echo");
        assert!(!is_answer(&answer[..9]), "not all of it yet");
        assert!(!is_answer(&[0x7E, 3, 0xFF, 0xFF, 1, 2, 3, 4, 5, 6]));
        assert!(!is_answer(&[]));
    }

    /// What the cable did, and when.
    #[derive(Default)]
    struct Noted(Vec<(&'static str, usize, Instant)>);

    impl Line for Noted {
        fn low(&mut self, on: bool) -> io::Result<()> {
            self.0.push((if on { "low" } else { "high" }, 0, Instant::now()));
            Ok(())
        }
        fn put(&mut self, bytes: &[u8]) -> io::Result<()> {
            self.0.push(("bytes", bytes.len(), Instant::now()));
            Ok(())
        }
    }

    /// Through a plain cable the lights tell where a frame starts by a pause in
    /// which the line is held low, at least 92 millionths of a second, and then
    /// 12 high. And 513 bytes take 22.6 ms to get out: a next pause that came
    /// sooner would cut them short.
    #[test]
    fn a_plain_cable_gets_its_frames_with_the_pauses_the_lights_need() {
        let mut line = Noted::default();
        for _ in 0..3 {
            open_frame(&mut line, &[1u8; SLOTS]).unwrap();
        }
        let did: Vec<_> = line.0.iter().map(|(what, n, _)| (*what, *n)).collect();
        assert_eq!(did, [("low", 0), ("high", 0), ("bytes", 513)].repeat(3));
        let at = |i: usize| line.0[i].2;
        for f in [0, 3, 6] {
            assert!(at(f + 1) - at(f) >= Duration::from_micros(92));
            assert!(at(f + 2) - at(f + 1) >= Duration::from_micros(12));
        }
        for f in [2, 5] {
            assert!(at(f + 1) - at(f) >= Duration::from_micros(22_572), "{:?}", at(f + 1) - at(f));
        }
    }

    /// The same adapter in another USB socket is the same adapter. (Windows
    /// writes the letter of its first channel behind an FTDI serial number:
    /// a show that goes from the PC to the Mac still finds it.) One without a
    /// number can only be told by where it is.
    #[test]
    fn an_adapter_is_known_by_its_number_not_its_socket() {
        let info = |serial: Option<&str>| serialport::UsbPortInfo { vid: 0x0403, pid: 0x6001, serial_number: serial.map(str::to_string), manufacturer: Some("ENTTEC".into()), product: Some("DMX USB PRO".into()) };
        let mac = adapter("/dev/cu.usbserial-EN287341", &info(Some("EN287341")));
        let pc = adapter("COM5", &info(Some("EN287341A")));
        assert_eq!((mac.name.as_str(), mac.port.as_str()), ("DMX USB PRO EN287341", "/dev/cu.usbserial-EN287341"));
        assert!(same(&mac.id, &pc.id) && same(&pc.id, &mac.id) && same(&pc.id, &pc.id));
        assert!(!same(&mac.id, &adapter("COM5", &info(Some("EN287342"))).id));
        assert!(!same(&mac.id, &adapter("COM5", &info(Some("EN28734"))).id), "a letter, not a digit");
        let (a, b) = (adapter("COM5", &info(None)), adapter("COM6", &info(None)));
        assert!(!same(&a.id, &b.id) && same(&a.id, &adapter("COM5", &info(Some(""))).id));
    }

    #[test]
    fn looking_for_adapters_never_fails() {
        let seen = Plugged::default();
        let start = Instant::now();
        while seen.list().is_none() {
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// A pretend cable: what is written to it here comes out there.
    #[cfg(target_os = "linux")]
    mod on_a_pretend_cable {
        use super::*;
        use serialport::{SerialPort, TTYPort};
        use std::io::{Read, Write};
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

        fn cable() -> (TTYPort, String) {
            let (far, near) = TTYPort::pair().unwrap();
            let name = near.name().unwrap();
            std::mem::forget(near); // (so that it stays there while nothing has it open)
            (far, name)
        }

        fn read_for(far: &mut TTYPort, time: Duration) -> Vec<u8> {
            let (start, mut got, mut buf) = (Instant::now(), Vec::new(), [0u8; 4096]);
            far.set_timeout(Duration::from_millis(10)).unwrap();
            while start.elapsed() < time {
                if let Ok(n) = far.read(&mut buf) {
                    got.extend_from_slice(&buf[..n]);
                }
            }
            got
        }

        /// Frames at 40 a second in this time (a busy computer takes longer than
        /// it was asked to), with the one before it and the one after.
        fn most_in(time: Duration) -> usize {
            (time.as_secs_f32() * 40.0) as usize + 2
        }

        fn wait_for(what: &str, ok: impl Fn() -> bool) {
            let start = Instant::now();
            while !ok() {
                assert!(start.elapsed() < Duration::from_secs(5), "{what}");
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        /// A pro is told what is new, no faster than DMX goes, and nothing over
        /// and over while the picture stands still: it keeps the lights fed itself.
        #[test]
        fn a_pro_hears_what_is_new() {
            let (mut far, port) = cable();
            let out = Out::start(move || Some(port.clone()), Speaks::Pro);
            out.show(&[5; SLOTS], 40);
            wait_for("open", || out.state() == State::Sending(Speaks::Pro));
            assert_eq!(read_for(&mut far, Duration::from_millis(300)), pro_message(&[5; SLOTS]));
            let start = Instant::now();
            for i in 0..100u8 {
                out.show(&[i; SLOTS], 40);
                std::thread::sleep(Duration::from_millis(5));
            }
            let most = most_in(start.elapsed());
            let got = read_for(&mut far, Duration::from_millis(200));
            assert_eq!(got.len() % 518, 0);
            let frames = got.len() / 518;
            assert!((12..=most).contains(&frames), "{frames} of the 100 that were made, and {most} at most");
            assert_eq!(&got[got.len() - 518..], pro_message(&[99; SLOTS]), "and the last one always gets there");
        }

        /// A plain cable has nothing inside: when we stop, the lights go out. So
        /// the last frame goes out again and again, also when nothing new comes.
        #[test]
        fn a_plain_cable_is_kept_fed() {
            let (mut far, port) = cable();
            let out = Out::start(move || Some(port.clone()), Speaks::Open);
            out.show(&[5; SLOTS], 40);
            wait_for("open", || out.state() == State::Sending(Speaks::Open));
            let start = Instant::now();
            let got = read_for(&mut far, Duration::from_millis(500));
            let (frames, most) = (got.len() / 513, most_in(start.elapsed()));
            assert!((8..=most).contains(&frames), "{frames} in half a second, and {most} at most");
            assert!(got.chunks_exact(513).all(|f| f[0] == 0 && f[1..].iter().all(|&v| v == 5)));
        }

        /// Nobody should have to know what is inside their adapter: it is asked.
        #[test]
        fn what_it_speaks_is_found_out() {
            for pro in [true, false] {
                let (mut far, port) = cable();
                let out = Out::start(move || Some(port.clone()), Speaks::Auto);
                out.show(&[5; SLOTS], 40);
                let mut got = Vec::new();
                let start = Instant::now();
                while out.state() == State::Opening {
                    assert!(start.elapsed() < Duration::from_secs(5));
                    got.extend(read_for(&mut far, Duration::from_millis(20)));
                    if pro && got.ends_with(&ASK) {
                        far.write_all(&[0x7E, 3, 5, 0, 0x2C, 1, 9, 1, 40, 0xE7]).unwrap();
                    }
                }
                assert!(got.starts_with(&ASK));
                assert_eq!(out.state(), State::Sending(if pro { Speaks::Pro } else { Speaks::Open }));
            }
        }

        /// A cable that is kicked out in the middle of a set: it is looked for
        /// until it is back, and then the lights carry on where the show is.
        #[test]
        fn it_carries_on_when_the_adapter_is_back() {
            let (first, second) = (cable(), cable());
            let (there, opened) = (std::sync::Arc::new(AtomicBool::new(false)), std::sync::Arc::new(AtomicUsize::new(0)));
            let (mut a, mut b) = (first.0, second.0);
            let ports = [first.1, second.1];
            let (t, o) = (there.clone(), opened.clone());
            let out = Out::start(move || t.load(Ordering::Relaxed).then(|| ports[o.load(Ordering::Relaxed).min(1)].clone()), Speaks::Pro);
            out.show(&[1; SLOTS], 40);
            wait_for("looking", || out.state() == State::NotThere);
            there.store(true, Ordering::Relaxed);
            wait_for("plugged in", || out.state() == State::Sending(Speaks::Pro));
            assert!(read_for(&mut a, Duration::from_millis(100)).ends_with(&pro_message(&[1; SLOTS])));
            there.store(false, Ordering::Relaxed);
            opened.store(1, Ordering::Relaxed);
            drop(a);
            wait_for("pulled out", || {
                out.show(&[2; SLOTS], 40);
                out.state() == State::NotThere
            });
            out.show(&[3; SLOTS], 40);
            there.store(true, Ordering::Relaxed);
            wait_for("back", || out.state() == State::Sending(Speaks::Pro));
            assert!(read_for(&mut b, Duration::from_millis(100)).ends_with(&pro_message(&[3; SLOTS])));
        }

        /// Another lighting program has it open: say so, and carry on by itself
        /// once that is closed.
        #[test]
        fn an_adapter_someone_else_has_open_is_said_so() {
            let (mut far, port) = cable();
            let other = serialport::new(&port, 250_000).open_native().unwrap();
            let p = port.clone();
            let out = Out::start(move || Some(p.clone()), Speaks::Pro);
            out.show(&[1; SLOTS], 40);
            wait_for("refused", || matches!(out.state(), State::Refused(_)));
            assert_eq!(out.state(), State::Refused("another program is using it".into()));
            drop(other);
            wait_for("free", || out.state() == State::Sending(Speaks::Pro));
            assert_eq!(read_for(&mut far, Duration::from_millis(100)), pro_message(&[1; SLOTS]));
        }

        /// Off, or another adapter chosen: this one is let go of at once, for
        /// whoever wants it next.
        #[test]
        fn it_is_let_go_when_it_is_no_longer_used() {
            let (_far, port) = cable();
            let p = port.clone();
            let out = Out::start(move || Some(p.clone()), Speaks::Open);
            wait_for("open", || out.state() == State::Sending(Speaks::Open));
            drop(out);
            wait_for("free again", || serialport::new(&port, 250_000).open_native().is_ok());
        }
    }
}
