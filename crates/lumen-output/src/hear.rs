//! Hearing another desk: the sACN it sends on the universes we send too, so
//! that its levels can be merged into ours.

use crate::net::{self, NetIface};
use socket2::{Domain, Protocol as SockProto, Socket, Type};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

/// The channels of a universe.
pub const SLOTS: usize = 512;
/// A source that has said nothing for this long has gone (the standard's own
/// figure: a desk with nothing new still speaks about once a second).
const GONE_AFTER: Duration = Duration::from_millis(2500);
/// The network ports are looked at again this often: cables come and go.
const LOOK_AGAIN: Duration = Duration::from_secs(3);
/// More sources than this on one universe is not a rig, it is a fault.
const MOST_SOURCES: usize = 16;

/// One sACN packet with levels in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Packet<'a> {
    /// Who sent it, whatever it is called.
    pub cid: [u8; 16],
    pub name: String,
    pub priority: u8,
    pub sequence: u8,
    /// It has stopped sending this universe: its levels no longer count.
    pub bye: bool,
    /// As sACN counts them, from 1.
    pub universe: u16,
    pub levels: &'a [u8],
}

/// Read a packet; none when it has no levels meant for the lights.
pub fn read(p: &[u8]) -> Option<Packet<'_>> {
    let word = |at: usize| u16::from_be_bytes([p[at], p[at + 1]]);
    if p.len() < 126 || &p[4..16] != b"ASC-E1.17\0\0\0" || p[18..22] != [0, 0, 0, 4] || p[40..44] != [0, 0, 0, 2] || p[117] != 2 {
        return None;
    }
    let (priority, options, start_code) = (p[108], p[112], p[125]);
    let slots = (word(123) as usize).checked_sub(1)?;
    if options & 0x80 != 0 || start_code != 0 || priority > 200 || slots > SLOTS || p.len() < 126 + slots {
        return None;
    }
    let name = p[44..108].split(|&b| b == 0).next().unwrap_or_default();
    Some(Packet {
        cid: p[22..38].try_into().ok()?,
        name: String::from_utf8_lossy(name).trim().to_string(),
        priority,
        sequence: p[111],
        bye: options & 0x40 != 0,
        universe: word(113),
        levels: &p[126..126 + slots],
    })
}

struct Source {
    cid: [u8; 16],
    name: String,
    priority: u8,
    sequence: u8,
    levels: [u8; SLOTS],
    seen: Instant,
}

impl Source {
    fn here(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.seen) < GONE_AFTER
    }

    fn is_kickline(&self) -> bool {
        self.name.starts_with("Kickline")
    }
}

/// What the other desks say on one universe, taken together.
#[derive(Clone, Debug, PartialEq)]
pub struct Desk {
    pub name: String,
    pub priority: u8,
    pub levels: [u8; SLOTS],
}

/// Everyone who is heard, by universe.
#[derive(Default)]
pub struct Desks {
    on: BTreeMap<u16, Vec<Source>>,
}

impl Desks {
    pub fn take(&mut self, p: &Packet<'_>, now: Instant) {
        let on = self.on.entry(p.universe).or_default();
        on.retain(|s| s.here(now) && !(p.bye && s.cid == p.cid));
        if p.bye {
            return;
        }
        let i = match on.iter().position(|s| s.cid == p.cid) {
            Some(i) => {
                // Up to 20 behind is one that comes late, not one that starts again.
                let ahead = p.sequence.wrapping_sub(on[i].sequence) as i8;
                if (-19..=0).contains(&ahead) {
                    return;
                }
                i
            }
            None if on.len() >= MOST_SOURCES => return,
            None => {
                on.push(Source { cid: p.cid, name: String::new(), priority: 0, sequence: 0, levels: [0; SLOTS], seen: now });
                on.len() - 1
            }
        };
        let s = &mut on[i];
        (s.priority, s.sequence, s.seen) = (p.priority, p.sequence, now);
        if s.name != p.name {
            s.name.clone_from(&p.name);
        }
        s.levels.fill(0);
        s.levels[..p.levels.len()].copy_from_slice(p.levels);
    }

    fn here(&self, universe: u16, now: Instant) -> impl Iterator<Item = &Source> {
        self.on.get(&universe).into_iter().flatten().filter(move |s| s.here(now))
    }

    /// The desks that count on a universe: those with the highest priority,
    /// the brighter of them on each channel.
    pub fn on(&self, universe: u16, now: Instant) -> Option<Desk> {
        // (Two Kicklines that merged each other in would hold every flash on for good.)
        let desks = || self.here(universe, now).filter(|s| !s.is_kickline());
        let priority = desks().map(|s| s.priority).max()?;
        let mut out = Desk { name: String::new(), priority, levels: [0; SLOTS] };
        let mut names: Vec<&str> = Vec::new();
        for s in desks().filter(|s| s.priority == priority) {
            let name = if s.name.is_empty() { "a desk with no name" } else { s.name.as_str() };
            if !names.contains(&name) {
                names.push(name);
            }
            brighter(&mut out.levels, &s.levels);
        }
        out.name = match names.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
            _ => names.concat(),
        };
        Some(out)
    }

    /// Another Kickline sends this universe too.
    pub fn kickline_on(&self, universe: u16, now: Instant) -> bool {
        self.here(universe, now).any(Source::is_kickline)
    }
}

fn brighter(a: &mut [u8; SLOTS], b: &[u8; SLOTS]) {
    a.iter_mut().zip(b).for_each(|(a, b)| *a = (*a).max(*b));
}

/// Merge what a desk says into what we send: the brighter of the two on each
/// channel, or the desk alone when its priority is higher than ours. Returns
/// the priority to send at. Next to a desk with the same priority that is one
/// above it, so that the lights take ours, which has both in it. (Many a pixel
/// controller can't merge two: it would show now one, now the other.)
pub fn merge(levels: &mut [u8; SLOTS], ours: u8, desk: Option<&Desk>) -> u8 {
    let Some(d) = desk else { return ours };
    if d.priority > ours {
        *levels = d.levels;
        return ours;
    }
    brighter(levels, &d.levels);
    if d.priority == ours { (ours + 1).min(200) } else { ours }
}

/// A universe to listen on (as sACN counts them, from 1), and the network port
/// to do it on (none: all of them).
pub type Want = (u16, Option<String>);

#[derive(Default)]
struct Inner {
    want: Vec<Want>,
    desks: Desks,
    trouble: Option<String>,
    listening: bool,
}

/// Listens for other desks, on a thread of its own and only while someone
/// asks. Cheap to clone.
#[derive(Clone)]
pub struct Ears {
    inner: Arc<Mutex<Inner>>,
    port: u16,
}

impl Default for Ears {
    fn default() -> Self {
        Self::on_port(crate::SACN_PORT)
    }
}

fn hold(m: &Mutex<Inner>) -> MutexGuard<'_, Inner> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Ears {
    fn on_port(port: u16) -> Self {
        Ears { inner: Arc::default(), port }
    }

    /// The universes to listen on from now; none: stop listening.
    pub fn listen(&self, want: &[Want]) {
        let mut i = hold(&self.inner);
        if i.want != want {
            i.want = want.to_vec();
            i.desks.on.retain(|u, _| want.iter().any(|(w, _)| w == u));
        }
        if want.is_empty() {
            i.trouble = None;
        } else if !i.listening {
            i.listening = true;
            let (inner, port) = (Arc::downgrade(&self.inner), self.port);
            if let Err(e) = std::thread::Builder::new().name("sacn-in".into()).spawn(move || listen(inner, port)) {
                i.listening = false;
                i.trouble = Some(e.to_string());
            }
        }
    }

    /// What the other desks say on a universe.
    pub fn on(&self, universe: u16) -> Option<Desk> {
        hold(&self.inner).desks.on(universe, Instant::now())
    }

    pub fn kickline_on(&self, universe: u16) -> bool {
        hold(&self.inner).desks.kickline_on(universe, Instant::now())
    }

    /// Why nothing can be heard, if something is wrong here.
    pub fn trouble(&self) -> Option<String> {
        hold(&self.inner).trouble.clone()
    }

    pub fn listening(&self) -> bool {
        hold(&self.inner).listening
    }
}

fn open(port: u16) -> io::Result<UdpSocket> {
    let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(SockProto::UDP))?;
    // Next to other sACN software on this computer.
    s.set_reuse_address(true)?;
    #[cfg(all(unix, not(any(target_os = "solaris", target_os = "illumos"))))]
    s.set_reuse_port(true)?;
    s.bind(&SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port).into())?;
    s.set_read_timeout(Some(Duration::from_millis(100)))?;
    Ok(s.into())
}

/// The groups to be in: each universe's, on each network port it may come in by.
fn groups(want: &[Want], ports: &[NetIface]) -> BTreeSet<(Ipv4Addr, Ipv4Addr)> {
    (want.iter())
        .flat_map(|(u, via)| ports.iter().filter(move |p| via.as_ref().is_none_or(|v| *v == p.name)).map(move |p| (crate::sacn_group(*u), p.ip)))
        .collect()
}

fn listen(inner: Weak<Mutex<Inner>>, port: u16) {
    let own = crate::cid();
    let mut sock: Option<UdpSocket> = None;
    let mut joined: BTreeSet<(Ipv4Addr, Ipv4Addr)> = BTreeSet::new();
    let mut had: Vec<Want> = Vec::new();
    let mut looked: Option<Instant> = None;
    let mut buf = [0u8; 1500];
    loop {
        let Some(shared) = inner.upgrade() else { return };
        let want = {
            let mut i = hold(&shared);
            if i.want.is_empty() {
                i.listening = false;
                return;
            }
            if i.want == had { None } else { Some(i.want.clone()) }
        };
        if want.is_some() || looked.is_none_or(|t| t.elapsed() > LOOK_AGAIN) {
            had = want.unwrap_or(had);
            looked = Some(Instant::now());
            let mut trouble = None;
            if sock.is_none() {
                joined.clear();
                sock = open(port).map_err(|e| trouble = Some(e.to_string())).ok();
            }
            if let Some(s) = &sock {
                let now = groups(&had, &net::interfaces_with(true));
                for (group, ip) in joined.difference(&now) {
                    let _ = s.leave_multicast_v4(group, ip);
                }
                // (A port that can't be joined, a tunnel say, is no trouble while others can.)
                let mut refused = None;
                let fresh: BTreeSet<_> = (now.iter().copied())
                    .filter(|g| joined.contains(g) || s.join_multicast_v4(&g.0, &g.1).map_err(|e| refused = Some(e.to_string())).is_ok())
                    .collect();
                if fresh.is_empty() {
                    trouble = refused;
                }
                joined = fresh;
            }
            hold(&shared).trouble = trouble;
        }
        let Some(s) = &sock else {
            drop(shared);
            std::thread::sleep(Duration::from_millis(200));
            continue;
        };
        match s.recv_from(&mut buf) {
            Ok((n, _)) => {
                // (Our own come back too: other programs on this computer may want them.)
                if let Some(p) = read(&buf[..n]).filter(|p| p.cid != own) {
                    let mut i = hold(&shared);
                    if i.want.iter().any(|(u, _)| *u == p.universe) {
                        i.desks.take(&p, Instant::now());
                    }
                }
            }
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted) => {}
            Err(_) => {
                // The network changed under it. (Windows also says so when a
                // packet was too long for us: that one is lost, no more.)
                sock = None;
                looked = None;
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sacn_packet;
    use std::net::UdpSocket;

    fn from(cid: u8, name: &str, universe: u16, priority: u8, sequence: u8, levels: &[u8]) -> Vec<u8> {
        sacn_packet(&[cid; 16], name, universe, priority, sequence, levels)
    }

    fn take(d: &mut Desks, p: &[u8], now: Instant) {
        d.take(&read(p).expect("a good packet"), now);
    }

    #[test]
    fn a_desks_packet_is_read_the_way_it_was_written() {
        let raw = from(7, "grandMA3", 12, 90, 33, &[1, 2, 3]);
        let p = read(&raw).unwrap();
        assert_eq!((p.cid, p.name.as_str(), p.universe, p.priority, p.sequence, p.bye), ([7; 16], "grandMA3", 12, 90, 33, false));
        assert_eq!((p.levels.len(), &p.levels[..4]), (512, &[1, 2, 3, 0][..]));
    }

    /// Whatever else turns up on that port must not end up in the lights: a
    /// desk's "blind" preview, its per-channel priorities (they come as levels
    /// with another start code), its lists of universes, or half a packet.
    #[test]
    fn what_is_not_a_level_for_the_lights_is_left_alone() {
        let good = from(7, "Eos", 1, 100, 1, &[255; 512]);
        let but = |at: usize, v: u8| {
            let mut p = good.clone();
            p[at] = v;
            p
        };
        assert!(read(&good).is_some());
        assert!(read(&but(112, 0x80)).is_none(), "preview");
        assert!(read(&but(125, 0xDD)).is_none(), "priorities for each channel");
        assert!(read(&but(21, 8)).is_none(), "a list of universes");
        assert!(read(&but(43, 1)).is_none(), "a sync packet");
        assert!(read(&but(4, b'X')).is_none(), "not sACN");
        assert!(read(&but(108, 201)).is_none(), "a priority that doesn't exist");
        for n in [0, 20, 125, 126, 300] {
            assert!(read(&good[..n]).is_none(), "cut off at {n}");
        }
        assert!(read(&but(112, 0x40)).unwrap().bye, "its last one still counts: it says so");
    }

    /// Two desks: the one with the higher priority is the one that counts, and
    /// two with the same are taken together, the brighter of the two on each
    /// channel. That is the rule every sACN light goes by.
    #[test]
    fn of_two_desks_the_higher_priority_counts() {
        let t = Instant::now();
        let mut d = Desks::default();
        assert_eq!(d.on(1, t), None);
        take(&mut d, &from(1, "grandMA3", 1, 100, 1, &[10, 200]), t);
        take(&mut d, &from(2, "Eos", 1, 100, 1, &[90, 20]), t);
        take(&mut d, &from(3, "Backup", 1, 50, 1, &[255, 255]), t);
        take(&mut d, &from(2, "Eos", 2, 100, 1, &[1, 1]), t);
        let both = d.on(1, t).unwrap();
        assert_eq!((both.name.as_str(), both.priority, &both.levels[..3]), ("grandMA3 and Eos", 100, &[90, 200, 0][..]));
        take(&mut d, &from(2, "Eos", 1, 120, 2, &[90, 20]), t);
        let one = d.on(1, t).unwrap();
        assert_eq!((one.name.as_str(), one.priority, &one.levels[..2]), ("Eos", 120, &[90, 20][..]));
    }

    /// A desk that is switched off says goodbye, or just falls silent: after
    /// two and a half seconds it no longer holds its lights on.
    #[test]
    fn a_desk_that_stops_lets_go() {
        let t = Instant::now();
        let mut d = Desks::default();
        take(&mut d, &from(1, "grandMA3", 1, 100, 1, &[10]), t);
        take(&mut d, &from(2, "Eos", 1, 100, 1, &[90]), t);
        let mut bye = from(2, "Eos", 1, 100, 2, &[90]);
        bye[112] = 0x40;
        take(&mut d, &bye, t);
        assert_eq!(d.on(1, t).unwrap().levels[0], 10, "one said goodbye");
        let later = t + Duration::from_millis(2400);
        assert!(d.on(1, later).is_some(), "a desk with nothing new says so only once a second");
        assert_eq!(d.on(1, t + Duration::from_millis(2600)), None);
    }

    /// The network can hand packets over in the wrong order: an older one must
    /// not put the lights back. (A desk that was started again counts from 1.)
    #[test]
    fn a_packet_that_comes_late_is_not_shown() {
        let t = Instant::now();
        let mut d = Desks::default();
        take(&mut d, &from(1, "Eos", 1, 100, 200, &[10]), t);
        take(&mut d, &from(1, "Eos", 1, 100, 199, &[99]), t);
        assert_eq!(d.on(1, t).unwrap().levels[0], 10);
        take(&mut d, &from(1, "Eos", 1, 100, 3, &[50]), t);
        assert_eq!(d.on(1, t).unwrap().levels[0], 50, "started again");
        take(&mut d, &from(1, "Eos", 1, 100, 2, &[60]), t + Duration::from_secs(3));
        assert_eq!(d.on(1, t + Duration::from_secs(3)).unwrap().levels[0], 60, "or after a silence");
    }

    /// Two Kicklines that each merged the other in would hand every flash back
    /// and forth and hold it on for good.
    #[test]
    fn another_kickline_is_never_merged_in() {
        let t = Instant::now();
        let mut d = Desks::default();
        take(&mut d, &from(9, "Kickline", 1, 150, 1, &[255]), t);
        assert_eq!(d.on(1, t), None);
        assert!(d.kickline_on(1, t) && !d.kickline_on(2, t));
    }

    /// The brighter of the two wins, light by light; a desk with a higher
    /// priority takes over. And what is sent must be what the lights listen to:
    /// with the desk's own packets on the same universe, at the same priority,
    /// a simple controller shows now one, now the other.
    #[test]
    fn a_desk_is_merged_in_and_a_higher_one_takes_over() {
        let desk = |priority| {
            let mut levels = [0; SLOTS];
            levels[..3].copy_from_slice(&[0, 80, 255]);
            Desk { name: "grandMA3".into(), priority, levels }
        };
        let ours = || {
            let mut l = [0; SLOTS];
            l[..3].copy_from_slice(&[40, 90, 10]);
            l
        };
        let mut l = ours();
        assert_eq!((merge(&mut l, 100, None), l), (100, ours()), "nobody there");
        assert_eq!((merge(&mut l, 100, Some(&desk(90))), &l[..3]), (100, &[40, 90, 255][..]));
        l = ours();
        assert_eq!((merge(&mut l, 100, Some(&desk(100))), &l[..3]), (101, &[40, 90, 255][..]), "one above it");
        l = ours();
        assert_eq!((merge(&mut l, 200, Some(&desk(200))), &l[..3]), (200, &[40, 90, 255][..]), "there is nothing above 200");
        l = ours();
        assert_eq!((merge(&mut l, 100, Some(&desk(101))), &l[..3]), (100, &[0, 80, 255][..]), "it takes over");
    }

    /// The real thing, over the network of this computer: only what was asked
    /// for is heard, our own packets are not, and it stops when nobody listens.
    #[test]
    fn a_desk_is_heard_on_the_network() {
        let port = UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let ears = Ears::on_port(port);
        assert!(!ears.listening());
        ears.listen(&[(5, None)]);
        let tx = UdpSocket::bind("127.0.0.1:0").unwrap();
        let until = |what: &str, ok: &dyn Fn() -> bool| {
            let start = Instant::now();
            let mut n = 0u8;
            while !ok() {
                assert!(start.elapsed() < Duration::from_secs(5), "{what}: {:?}", ears.trouble());
                n = n.wrapping_add(1);
                for p in [from(3, "Eos", 5, 90, n, &[n, 77]), from(3, "Eos", 6, 90, n, &[1]), sacn_packet(&crate::cid(), "Kickline", 5, 90, n, &[255; 512])] {
                    let _ = tx.send_to(&p, ("127.0.0.1", port));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        until("never heard", &|| ears.on(5).is_some());
        let d = ears.on(5).unwrap();
        assert_eq!((d.name.as_str(), d.priority, d.levels[1], d.levels[2]), ("Eos", 90, 77, 0));
        assert_eq!(ears.on(6), None, "nobody asked for that one");
        assert!(!ears.kickline_on(5), "that was us");
        ears.listen(&[]);
        assert_eq!(ears.on(5), None);
        until("still listening", &|| !ears.listening());
    }
}
