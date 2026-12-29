//! Getting the DMX out: Art-Net 4 (ArtDmx), sACN (E1.31) and DDP over the
//! network, and USB DMX adapters. And hearing another desk's sACN, to merge it in.

pub mod ddp;
pub mod discovery;
pub mod hear;
pub mod net;
pub mod usb;
pub use discovery::{discover, explain_send_error, ArtNode, NodeWatcher, SeenNode};
pub use net::{interfaces, NetIface};

use std::collections::HashMap;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

pub const ARTNET_PORT: u16 = 6454;
pub const SACN_PORT: u16 = 5568;

/// ArtSync: tells every node to show the frame it has just received, all at
/// the same moment, so universes don't tear against each other.
pub fn artsync_packet() -> Vec<u8> {
    let mut p = Vec::with_capacity(14);
    p.extend_from_slice(b"Art-Net\0");
    p.extend_from_slice(&[0x00, 0x52]); // OpSync, little-endian
    p.extend_from_slice(&[0, 14]); // protocol version 14
    p.extend_from_slice(&[0, 0]); // Aux1, Aux2
    p
}

/// Build an ArtDmx packet. `universe` is the 15-bit port-address (0-based).
/// `data` is padded to an even length (min 2) as the spec requires.
pub fn artnet_packet(universe: u16, sequence: u8, data: &[u8]) -> Vec<u8> {
    let mut len = data.len().min(512);
    if len % 2 == 1 {
        len += 1;
    }
    let len = len.max(2);
    let mut p = Vec::with_capacity(18 + len);
    p.extend_from_slice(b"Art-Net\0");
    p.extend_from_slice(&0x5000u16.to_le_bytes()); // OpDmx
    p.extend_from_slice(&14u16.to_be_bytes()); // protocol version
    p.push(sequence); // 0 disables sequencing; callers use 1..=255
    p.push(0); // physical
    p.extend_from_slice(&(universe & 0x7fff).to_le_bytes()); // SubUni, Net
    p.extend_from_slice(&(len as u16).to_be_bytes());
    p.extend_from_slice(&data[..data.len().min(512)]);
    p.resize(18 + len, 0);
    p
}

/// Who we are to sACN: one name for as long as Kickline runs, however often
/// its output is switched off and on.
pub fn cid() -> [u8; 16] {
    static CID: std::sync::OnceLock<[u8; 16]> = std::sync::OnceLock::new();
    *CID.get_or_init(|| {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        (std::process::id() as u128 ^ now).to_le_bytes()
    })
}

/// Where the lights listen for an sACN universe (counted from 1).
pub fn sacn_group(universe: u16) -> Ipv4Addr {
    Ipv4Addr::new(239, 255, (universe >> 8) as u8, (universe & 0xff) as u8)
}

/// Build an sACN (ANSI E1.31) data packet for a 512-slot universe.
/// `universe` is the 1-based sACN universe number.
pub fn sacn_packet(cid: &[u8; 16], source_name: &str, universe: u16, priority: u8, sequence: u8, data: &[u8]) -> Vec<u8> {
    const SLOTS: usize = 512;
    let mut p = vec![0u8; 126 + SLOTS];
    // Root layer
    p[0..2].copy_from_slice(&0x0010u16.to_be_bytes());
    p[4..16].copy_from_slice(b"ASC-E1.17\0\0\0");
    let total = p.len();
    p[16..18].copy_from_slice(&(0x7000u16 | (total - 16) as u16).to_be_bytes());
    p[18..22].copy_from_slice(&4u32.to_be_bytes()); // VECTOR_ROOT_E131_DATA
    p[22..38].copy_from_slice(cid);
    // Framing layer
    p[38..40].copy_from_slice(&(0x7000u16 | (total - 38) as u16).to_be_bytes());
    p[40..44].copy_from_slice(&2u32.to_be_bytes()); // VECTOR_E131_DATA_PACKET
    let name = source_name.as_bytes();
    let n = name.len().min(63); // keep NUL terminator
    p[44..44 + n].copy_from_slice(&name[..n]);
    p[108] = priority;
    p[111] = sequence;
    p[113..115].copy_from_slice(&universe.to_be_bytes());
    // DMP layer
    p[115..117].copy_from_slice(&(0x7000u16 | (total - 115) as u16).to_be_bytes());
    p[117] = 0x02; // VECTOR_DMP_SET_PROPERTY
    p[118] = 0xa1;
    p[119..121].copy_from_slice(&0u16.to_be_bytes());
    p[121..123].copy_from_slice(&1u16.to_be_bytes());
    p[123..125].copy_from_slice(&((SLOTS + 1) as u16).to_be_bytes());
    p[125] = 0; // DMX start code
    let n = data.len().min(SLOTS);
    p[126..126 + n].copy_from_slice(&data[..n]);
    p
}

#[derive(Clone, Debug, Default)]
pub struct SendStats {
    pub packets: u64,
    pub errors: u64,
    pub last_error: Option<String>,
    pub last_error_hint: Option<&'static str>,
    /// Times a socket was rebuilt after the network changed.
    pub reconnects: u64,
    /// ArtSync packets sent.
    pub syncs: u64,
}

/// State of the network port a lumiverse sends through.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RouteState {
    /// Let the computer choose.
    Auto,
    /// Sending through this port.
    Up(net::NetIface),
    /// The named port isn't connected right now; retrying.
    Waiting(String),
    /// A USB adapter, and how it is going with it.
    Usb(usb::State),
}

struct Route {
    socket: UdpSocket,
    iface: Option<net::NetIface>,
}

/// An sACN universe that is being sent, so that we can say goodbye when it stops.
struct Stream {
    priority: u8,
    levels: Vec<u8>,
    last: Instant,
}

/// Sends the frames: Art-Net, sACN and DDP, and to USB adapters. Keeps one
/// socket per network port and rebuilds it when the port disappears, comes back
/// or changes address.
pub struct Sender {
    pub stats: SendStats,
    /// Where Art-Net and DDP go (6454 and 4048; tests change them).
    pub artnet_port: u16,
    ddp_port: u16,
    /// Where sACN goes instead of to everyone who listens (tests).
    sacn_to: Option<SocketAddr>,
    routes: HashMap<Option<String>, Route>,
    ifaces: Vec<net::NetIface>,
    last_scan: Instant,
    artnet_seq: HashMap<(Ipv4Addr, u16), u8>,
    sacn_seq: HashMap<u16, u8>,
    ddp_seq: HashMap<Ipv4Addr, u8>,
    streams: HashMap<(u16, Option<String>), Stream>,
    usb: HashMap<String, Usb>,
}

/// A USB adapter in use.
struct Usb {
    out: usb::Out,
    speaks: usb::Speaks,
    last: Instant,
}

const RESCAN: Duration = Duration::from_secs(2);
/// What hasn't been sent for this long is no longer being sent. (Longer than
/// the slowest output leaves between two frames.)
const STOPPED: Duration = Duration::from_secs(1);

impl Sender {
    pub fn new() -> io::Result<Self> {
        let mut s = Sender {
            stats: SendStats::default(),
            artnet_port: ARTNET_PORT,
            ddp_port: ddp::DDP_PORT,
            sacn_to: None,
            routes: Default::default(),
            ifaces: net::interfaces_with(true),
            last_scan: Instant::now(),
            artnet_seq: Default::default(),
            sacn_seq: Default::default(),
            ddp_seq: Default::default(),
            streams: Default::default(),
            usb: Default::default(),
        };
        // Fail early if we can't even open a socket.
        s.route(None)?;
        Ok(s)
    }

    /// Re-read the network ports; drop sockets whose port vanished or changed address.
    pub fn rescan(&mut self) {
        self.ifaces = net::interfaces_with(true);
        let ifaces = &self.ifaces;
        let before = self.routes.len();
        self.routes.retain(|name, r| match (name, &r.iface) {
            (Some(n), Some(old)) => ifaces.iter().any(|i| &i.name == n && i.ip == old.ip && i.netmask == old.netmask),
            _ => true,
        });
        self.stats.reconnects += (before - self.routes.len()) as u64;
        self.last_scan = Instant::now();
    }

    fn find_iface(&self, name: &str) -> Option<net::NetIface> {
        self.ifaces.iter().find(|i| i.name == name).cloned()
    }

    fn route(&mut self, via: Option<&str>) -> io::Result<&mut Route> {
        if self.last_scan.elapsed() > RESCAN {
            self.rescan();
        }
        let key = via.map(str::to_string);
        if !self.routes.contains_key(&key) {
            let iface = match via {
                Some(n) => Some(self.find_iface(n).ok_or_else(|| {
                    io::Error::new(io::ErrorKind::NotConnected, format!("network port {n} isn't connected"))
                })?),
                None => None,
            };
            let socket = net::open_socket(iface.as_ref())?;
            self.routes.insert(key.clone(), Route { socket, iface });
        }
        Ok(self.routes.get_mut(&key).unwrap())
    }

    /// What's happening on a lumiverse's port.
    pub fn route_state(&self, via: Option<&str>) -> RouteState {
        match via {
            None => RouteState::Auto,
            Some(n) => match self.routes.get(&Some(n.to_string())).and_then(|r| r.iface.clone()) {
                Some(i) => RouteState::Up(i),
                None => match self.find_iface(n) {
                    Some(i) => RouteState::Up(i),
                    None => RouteState::Waiting(n.to_string()),
                },
            },
        }
    }

    /// Send ArtSync once through a port, as a directed broadcast: to the
    /// subnet of that port, or of whichever port reaches `towards`.
    pub fn send_artsync(&mut self, towards: Ipv4Addr, via: Option<&str>) -> io::Result<()> {
        let port = self.artnet_port;
        let ifaces = self.ifaces.clone();
        let pkt = artsync_packet();
        let res = self.route(via).and_then(|r| {
            let dest = match &r.iface {
                Some(i) => i.broadcast,
                None => ifaces.iter().find(|i| i.contains(towards)).map(|i| i.broadcast).unwrap_or(Ipv4Addr::BROADCAST),
            };
            r.socket.send_to(&pkt, SocketAddr::from((dest, port)))
        });
        match res {
            Ok(_) => {
                self.stats.syncs += 1;
                Ok(())
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// What became of a send: counted, and the port's socket built again when
    /// the network changed under it.
    fn after(&mut self, via: Option<&str>, res: io::Result<u64>) -> io::Result<()> {
        match res {
            Ok(packets) => {
                self.stats.packets += packets;
                Ok(())
            }
            // Dropping a frame is better than stalling the show.
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => Ok(()),
            Err(e) => {
                if net::is_network_change(&e) {
                    // Rebuild this port's socket on the next send, and re-read ports soon.
                    if self.routes.remove(&via.map(str::to_string)).is_some() {
                        self.stats.reconnects += 1;
                    }
                    self.last_scan = Instant::now() - RESCAN;
                }
                self.stats.errors += 1;
                self.stats.last_error = Some(e.to_string());
                self.stats.last_error_hint = Some(explain_send_error(&e));
                Err(e)
            }
        }
    }

    /// One Art-Net universe (counted from 0), through a network port by name
    /// (`None`: whichever the computer picks).
    pub fn send_artnet(&mut self, target: Ipv4Addr, universe: u16, data: &[u8], via: Option<&str>) -> io::Result<()> {
        let seq = self.artnet_seq.entry((target, universe)).or_insert(0);
        *seq = if *seq == 255 { 1 } else { *seq + 1 }; // 0 means "off", so skip it
        let pkt = artnet_packet(universe, *seq, data);
        let port = self.artnet_port;
        let res = self.route(via).and_then(|r| r.socket.send_to(&pkt, SocketAddr::from((net::resolve_target(target, r.iface.as_ref()), port))));
        self.after(via, res.map(|_| 1))
    }

    fn sacn(&mut self, universe: u16, priority: u8, data: &[u8], via: Option<&str>, bye: bool) -> io::Result<u64> {
        let number = universe.wrapping_add(1);
        let seq = self.sacn_seq.entry(universe).or_insert(0);
        *seq = seq.wrapping_add(1);
        let mut pkt = sacn_packet(&cid(), "Kickline", number, priority, *seq, data);
        if bye {
            pkt[112] = 0x40;
        }
        let to = self.sacn_to.unwrap_or_else(|| SocketAddr::from((sacn_group(number), SACN_PORT)));
        self.route(via).and_then(|r| r.socket.send_to(&pkt, to)).map(|_| 1)
    }

    /// One sACN universe, to everyone who listens for it. (Counted from 0 like
    /// Art-Net's: sACN itself calls it one more.) `priority`: 0 to 200, 100 is
    /// what desks usually send at; the lights take the highest.
    pub fn send_sacn(&mut self, universe: u16, priority: u8, data: &[u8], via: Option<&str>) -> io::Result<()> {
        let priority = priority.min(200);
        let s = self.streams.entry((universe, via.map(str::to_string))).or_insert_with(|| Stream { priority, levels: Vec::new(), last: Instant::now() });
        (s.priority, s.last) = (priority, Instant::now());
        s.levels.clear();
        s.levels.extend_from_slice(data);
        let res = self.sacn(universe, priority, data, via, false);
        self.after(via, res)
    }

    /// We have stopped sending this universe: its lights needn't wait for us
    /// before they listen to another desk. Three times, since a packet can get
    /// lost, and with the last levels: lights that don't know what this means
    /// go on showing them.
    fn goodbye(&mut self, universe: u16, via: Option<&str>, s: &Stream) {
        for _ in 0..3 {
            let _ = self.sacn(universe, s.priority, &s.levels, via, true);
        }
    }

    /// All the LEDs of a DDP controller at once. `each`: how many bytes one
    /// LED takes (3 = RGB, 4 = RGBW).
    pub fn send_ddp(&mut self, target: Ipv4Addr, each: usize, leds: &[u8], via: Option<&str>) -> io::Result<()> {
        let parts = ddp::packets(leds, each, self.ddp_seq.entry(target).or_insert(0));
        let port = self.ddp_port;
        let res = self.route(via).and_then(|r| {
            let to = SocketAddr::from((net::resolve_target(target, r.iface.as_ref()), port));
            parts.iter().try_fold(0, |n, p| r.socket.send_to(p, to).map(|_| n + 1))
        });
        self.after(via, res)
    }

    /// The 512 channels of a USB adapter (`id` and `name` as in
    /// `usb::Adapter`), at most `hz` times a second.
    pub fn send_usb(&mut self, id: &str, name: &str, speaks: usb::Speaks, hz: Option<u16>, levels: &[u8]) -> io::Result<()> {
        let now = Instant::now();
        if self.usb.get(id).is_none_or(|u| u.speaks != speaks) {
            let wanted = id.to_string();
            let find = move || usb::adapters().into_iter().find(|a| usb::same(&a.id, &wanted)).map(|a| a.port);
            self.usb.insert(id.into(), Usb { out: usb::Out::start(find, speaks), speaks, last: now });
        }
        let Some(u) = self.usb.get_mut(id) else { return Ok(()) };
        u.last = now;
        u.out.show(levels, hz.unwrap_or(usb::FASTEST));
        let (e, hint) = match u.out.state() {
            usb::State::Opening => return Ok(()),
            usb::State::Sending(_) => {
                self.stats.packets += 1;
                return Ok(());
            }
            usb::State::NotThere => (io::Error::new(io::ErrorKind::NotConnected, format!("{name} isn't plugged in")), "Plug the USB adapter back in: Kickline carries on by itself."),
            usb::State::Refused(why) => (io::Error::other(format!("{name}: {why}")), "Close the other lighting program: an adapter can only be used by one at a time."),
        };
        self.stats.errors += 1;
        self.stats.last_error = Some(e.to_string());
        self.stats.last_error_hint = Some(hint);
        Err(e)
    }

    /// How it is going with a USB adapter; none: it isn't being sent to.
    pub fn usb_state(&self, id: &str) -> Option<usb::State> {
        self.usb.get(id).map(|u| u.out.state())
    }

    /// Once a frame: let go of what is no longer sent.
    pub fn tidy(&mut self, now: Instant) {
        self.usb.retain(|_, u| now.saturating_duration_since(u.last) <= STOPPED);
        let stopped = |s: &Stream| now.saturating_duration_since(s.last) > STOPPED;
        if !self.streams.values().any(stopped) {
            return;
        }
        let (gone, still): (HashMap<_, _>, HashMap<_, _>) = std::mem::take(&mut self.streams).into_iter().partition(|(_, s)| stopped(s));
        self.streams = still;
        for ((universe, via), s) in gone {
            // One that only moved to another network port has not stopped.
            if !self.streams.keys().any(|(u, _)| *u == universe) {
                self.goodbye(universe, via.as_deref(), &s);
            }
        }
    }
}

impl Drop for Sender {
    fn drop(&mut self) {
        for ((universe, via), s) in std::mem::take(&mut self.streams) {
            self.goodbye(universe, via.as_deref(), &s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artnet_header_layout() {
        let data = [1u8, 2, 3];
        let p = artnet_packet(0x0102, 7, &data);
        assert_eq!(&p[0..8], b"Art-Net\0");
        assert_eq!(&p[8..10], &[0x00, 0x50]); // OpDmx little-endian
        assert_eq!(&p[10..12], &[0, 14]);
        assert_eq!(p[12], 7);
        assert_eq!(&p[14..16], &[0x02, 0x01]); // SubUni then Net
        assert_eq!(&p[16..18], &[0, 4]); // odd length padded to 4
        assert_eq!(&p[18..], &[1, 2, 3, 0]);
    }

    #[test]
    fn artsync_layout() {
        let p = artsync_packet();
        assert_eq!(p.len(), 14);
        assert_eq!(&p[0..8], b"Art-Net\0");
        assert_eq!(&p[8..10], &[0x00, 0x52]);
        assert_eq!(&p[10..14], &[0, 14, 0, 0]);
    }

    #[test]
    fn artnet_full_universe() {
        let p = artnet_packet(0, 1, &[9u8; 512]);
        assert_eq!(p.len(), 18 + 512);
        assert_eq!(&p[16..18], &[2, 0]);
    }

    #[test]
    fn sacn_lengths_and_fields() {
        let cid = [0xAB; 16];
        let p = sacn_packet(&cid, "Kickline", 258, 100, 9, &[5u8; 512]);
        assert_eq!(p.len(), 638);
        assert_eq!(&p[16..18], &[0x72, 0x6e]);
        assert_eq!(&p[38..40], &[0x72, 0x58]);
        assert_eq!(&p[115..117], &[0x72, 0x0b]);
        assert_eq!(&p[4..16], b"ASC-E1.17\0\0\0");
        assert_eq!(&p[44..52], b"Kickline");
        assert_eq!(p[108], 100);
        assert_eq!(p[111], 9);
        assert_eq!(&p[113..115], &[1, 2]);
        assert_eq!(&p[123..125], &[0x02, 0x01]);
        assert_eq!(p[125], 0);
        assert_eq!(p[126], 5);
        assert_eq!(p[637], 5);
    }

    /// Through a named port (loopback here): packets arrive, a missing port waits, and comes back.
    #[test]
    fn sender_routes_and_recovers() {
        let rx = UdpSocket::bind("127.0.0.1:0").unwrap();
        rx.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
        let mut s = Sender::new().unwrap();
        s.artnet_port = rx.local_addr().unwrap().port();
        let lo = net::interfaces_with(true).into_iter().find(|i| i.ip.is_loopback()).unwrap();
        s.send_artnet(Ipv4Addr::LOCALHOST, 3, &[7, 8, 9], Some(&lo.name)).unwrap();
        let mut buf = [0u8; 600];
        let (n, _) = rx.recv_from(&mut buf).unwrap();
        assert_eq!(&buf[18..21], &[7, 8, 9]);
        assert_eq!(n, 18 + 4);
        assert!(matches!(s.route_state(Some(&lo.name)), RouteState::Up(_)));
        // A port that isn't there: error, counted, and reported as waiting.
        let e = s.send_artnet(Ipv4Addr::LOCALHOST, 3, &[1], Some("nope0")).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::NotConnected);
        assert_eq!(s.route_state(Some("nope0")), RouteState::Waiting("nope0".into()));
        assert_eq!(s.stats.errors, 1);
        // Automatic still works.
        s.send_artnet(Ipv4Addr::LOCALHOST, 0, &[1, 2], None).unwrap();
        rx.recv_from(&mut buf).unwrap();
        assert_eq!(s.route_state(None), RouteState::Auto);
    }

    /// If a port's address changes (new DHCP lease), the old socket is dropped and rebuilt.
    #[test]
    fn rescan_drops_stale_socket() {
        let mut s = Sender::new().unwrap();
        let lo = net::interfaces_with(true).into_iter().find(|i| i.ip.is_loopback()).unwrap();
        let mut stale = lo.clone();
        stale.ip = Ipv4Addr::new(127, 9, 9, 9);
        let socket = net::open_socket(None).unwrap();
        s.routes.insert(Some(lo.name.clone()), Route { socket, iface: Some(stale) });
        s.rescan();
        assert!(!s.routes.contains_key(&Some(lo.name.clone())));
        assert_eq!(s.stats.reconnects, 1);
        // next send rebuilds it on the real address
        s.artnet_port = 9; // discard
        s.send_artnet(Ipv4Addr::LOCALHOST, 0, &[1], Some(&lo.name)).unwrap();
        assert_eq!(s.route_state(Some(&lo.name)), RouteState::Up(lo));
    }

    /// A sender whose sACN and DDP come to us instead of going to the lights.
    fn to_us() -> (Sender, UdpSocket) {
        let rx = UdpSocket::bind("127.0.0.1:0").unwrap();
        rx.set_read_timeout(Some(std::time::Duration::from_millis(500))).unwrap();
        let mut s = Sender::new().unwrap();
        (s.sacn_to, s.ddp_port) = (Some(rx.local_addr().unwrap()), rx.local_addr().unwrap().port());
        (s, rx)
    }

    fn next(rx: &UdpSocket) -> Option<Vec<u8>> {
        let mut buf = [0u8; 2000];
        rx.recv_from(&mut buf).ok().map(|(n, _)| buf[..n].to_vec())
    }

    /// The priority decides which desk the lights listen to, and it can be
    /// changed in the middle of a show: the lights must not take that for a
    /// new source, or for packets that come late.
    #[test]
    fn sacn_goes_out_at_its_priority() {
        let (mut s, rx) = to_us();
        s.send_sacn(0, 120, &[1, 2], None).unwrap();
        s.send_sacn(0, 90, &[3], None).unwrap();
        let (a, b) = (next(&rx).unwrap(), next(&rx).unwrap());
        let (a, b) = (hear::read(&a).unwrap(), hear::read(&b).unwrap());
        assert_eq!((a.name.as_str(), a.universe, a.priority, &a.levels[..3], a.bye), ("Kickline", 1, 120, &[1, 2, 0][..], false));
        assert_eq!((b.priority, b.sequence, b.cid), (90, a.sequence + 1, a.cid));
    }

    /// The lights hold the last look for two and a half seconds after a source
    /// falls silent, and another desk has to wait for that. One that says
    /// goodbye hands over at once. (Three times: a packet can get lost.)
    #[test]
    fn switching_off_says_goodbye_on_every_universe() {
        let (mut s, rx) = to_us();
        for u in [0, 1] {
            s.send_sacn(u, 100, &[9], None).unwrap();
            next(&rx).unwrap();
        }
        drop(s);
        let byes: Vec<Vec<u8>> = std::iter::from_fn(|| next(&rx)).collect();
        for u in [1, 2] {
            let mine: Vec<_> = byes.iter().filter_map(|p| hear::read(p)).filter(|p| p.universe == u).map(|p| (p.bye, p.sequence)).collect();
            assert_eq!(mine, [(true, 2), (true, 3), (true, 4)], "universe {u}");
        }
        assert_eq!(byes.len(), 6);
    }

    /// The same when only one of them stops: its output was switched off, or
    /// its last light taken away. But not when a universe only moved to another
    /// network port: its lights would go dark for a moment.
    #[test]
    fn a_universe_that_is_no_longer_sent_says_goodbye() {
        let (mut s, rx) = to_us();
        let start = std::time::Instant::now();
        let lo = net::interfaces_with(true).into_iter().find(|i| i.ip.is_loopback()).unwrap().name;
        s.send_sacn(0, 100, &[9], None).unwrap();
        s.send_sacn(1, 100, &[9], None).unwrap();
        s.send_sacn(1, 100, &[9], Some(&lo)).unwrap();
        s.streams.values_mut().for_each(|x| x.last = start);
        s.streams.get_mut(&(1, Some(lo))).unwrap().last = start + std::time::Duration::from_millis(900);
        for _ in 0..3 {
            next(&rx).unwrap();
        }
        s.tidy(start + std::time::Duration::from_millis(900));
        assert!(next(&rx).is_none(), "one frame left out (a slower output) is not the end");
        s.tidy(start + std::time::Duration::from_millis(1100));
        let byes: Vec<Vec<u8>> = std::iter::from_fn(|| next(&rx)).collect();
        assert_eq!(byes.iter().filter_map(|p| hear::read(p)).map(|p| (p.universe, p.bye)).collect::<Vec<_>>(), [(1, true); 3]);
        assert_eq!(s.streams.len(), 1);
    }

    /// An adapter that isn't there is an error like any other, with its name in
    /// it. (It is looked for on a thread of its own: the show doesn't wait.)
    /// And one that is no longer sent to is let go of.
    #[test]
    fn a_missing_adapter_is_named() {
        let mut s = Sender::new().unwrap();
        let start = std::time::Instant::now();
        let e = loop {
            let t = std::time::Instant::now();
            match s.send_usb("0403:6001:NOPE", "DMX USB PRO NOPE", usb::Speaks::Auto, None, &[1; 512]) {
                Ok(()) => assert!(start.elapsed() < std::time::Duration::from_secs(10)),
                Err(e) => break e,
            }
            assert!(t.elapsed() < std::time::Duration::from_millis(50), "the show waited for it");
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        assert_eq!((e.kind(), e.to_string()), (io::ErrorKind::NotConnected, "DMX USB PRO NOPE isn't plugged in".into()));
        assert_eq!((s.usb_state("0403:6001:NOPE"), s.usb_state("other")), (Some(usb::State::NotThere), None));
        assert_eq!((s.stats.errors, s.stats.packets), (1, 0));
        s.tidy(std::time::Instant::now());
        assert!(s.usb_state("0403:6001:NOPE").is_some());
        s.tidy(std::time::Instant::now() + std::time::Duration::from_millis(1100));
        assert_eq!(s.usb_state("0403:6001:NOPE"), None);
    }

    #[test]
    fn ddp_reaches_the_controller_whole() {
        let (mut s, rx) = to_us();
        let leds: Vec<u8> = (0..2000u32 * 3).map(|i| (i % 253) as u8).collect();
        s.send_ddp(Ipv4Addr::LOCALHOST, 3, &leds, None).unwrap();
        let mut back = vec![0u8; leds.len()];
        let mut count = 0;
        while let Some(p) = next(&rx) {
            let at = u32::from_be_bytes(p[4..8].try_into().unwrap()) as usize;
            back[at..at + p.len() - 10].copy_from_slice(&p[10..]);
            count += 1;
            if p[0] & 1 == 1 {
                break;
            }
        }
        assert_eq!((back == leds, count, s.stats.packets), (true, 5, 5));
    }

    #[test]
    fn udp_loopback_artnet() {
        let rx = UdpSocket::bind("127.0.0.1:0").unwrap();
        rx.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
        // Send via raw socket to the receiver's ephemeral port, exercising the same packet builder.
        let tx = UdpSocket::bind("127.0.0.1:0").unwrap();
        let pkt = artnet_packet(2, 1, &[255, 0, 128]);
        tx.send_to(&pkt, rx.local_addr().unwrap()).unwrap();
        let mut buf = [0u8; 600];
        let (n, _) = rx.recv_from(&mut buf).unwrap();
        assert_eq!(&buf[..n], &pkt[..]);
    }
}
