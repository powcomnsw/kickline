//! A finished frame on its way out: to each output by its own protocol, with
//! another desk merged in where that is asked for.

use super::*;
use lumen_fixtures::{Lumiverse, Protocol, Speaks};
use lumen_output::{hear, usb, RouteState};
use std::collections::{BTreeSet, HashSet};

/// "DMX USB PRO EN287341", and whether it is there: for the graphs and the alerts.
pub(super) fn adapter_now(l: &Lumiverse, now: Option<&RouteState>) -> String {
    let name = l.adapter.as_ref().map_or("none chosen", |a| a.name.as_str());
    let there = !matches!(now, Some(RouteState::Usb(usb::State::NotThere | usb::State::Refused(_))));
    format!("USB adapter {name}{}", if there { "" } else { " not connected" })
}

/// "Art-Net U0–3 (net 0 sub 0) + sACN U12 · 5 universes": the latest frame, for the DMX button.
pub fn what_is_sent(sent: &[(Protocol, u16)]) -> String {
    let of = |p: Protocol| sent.iter().filter(|s| s.0 == p).map(|s| s.1).collect::<Vec<u16>>();
    let (art, sacn, ddp, usb) = (of(Protocol::ArtNet), of(Protocol::Sacn), of(Protocol::Ddp).len(), of(Protocol::Usb).len());
    let many = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    let mut parts = Vec::new();
    if let Some(first) = art.iter().min() {
        parts.push(format!("Art-Net U{} (net {} sub {})", universe_ranges(art.clone()), first >> 8, (first >> 4) & 15));
    }
    if !sacn.is_empty() {
        parts.push(format!("sACN U{}", universe_ranges(sacn.iter().map(|u| u + 1).collect())));
    }
    if ddp > 0 {
        parts.push(format!("DDP to {}", many(ddp, "controller")));
    }
    if usb > 0 {
        parts.push(many(usb, "USB adapter"));
    }
    let n = art.len() + sacn.len();
    let count = if n == 0 { String::new() } else { format!(" · {}", many(n, "universe")) };
    parts.join(" + ") + &count
}

/// What is heard of other desks on an output's universes.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct OtherDesks {
    /// Their names and priorities, the highest first.
    pub desks: Vec<(String, u8)>,
    /// Another Kickline sends them too: that one isn't merged in.
    pub kickline: bool,
    /// Why nothing can be heard.
    pub trouble: Option<String>,
}

pub fn heard_on(ears: &hear::Ears, o: &AdvancedOutput, lv: usize) -> OtherDesks {
    let mut h = OtherDesks { trouble: ears.trouble(), ..Default::default() };
    for u in o.universes_used(lv).into_iter().map(|u| u.wrapping_add(1)) {
        h.kickline |= ears.kickline_on(u);
        if let Some(d) = ears.on(u).map(|d| (d.name, d.priority)).filter(|d| !h.desks.contains(d)) {
            h.desks.push(d);
        }
    }
    h.desks.sort_by_key(|d| std::cmp::Reverse(d.1));
    h
}

impl Engine {
    /// Send the frame that has just been made (`dmx`) to every output.
    pub(super) fn send_out(&mut self) {
        self.listen_for_desks();
        if !self.hand.sending() {
            if self.sender.take().is_some() {
                log::info("dmx", "output off");
            }
            self.sender_stats = None;
            self.routes.clear();
            self.status = "DMX output off".into();
            return;
        }
        let sender = match &mut self.sender {
            Some(s) => s,
            none => match Sender::new() {
                Ok(s) => {
                    log::info("dmx", "output on");
                    none.insert(s)
                }
                Err(e) => {
                    self.status = format!("Socket error: {e}");
                    log::error("dmx", format!("couldn't open UDP socket: {e}"));
                    self.hand.send(false);
                    return;
                }
            },
        };
        let now = Instant::now();
        let outputs = &self.output.lumiverses;
        // Lumiverses with a refresh cap skip frames until their time comes.
        // (A USB adapter has a pace of its own, and is given every frame.)
        let due: Vec<bool> = (outputs.iter().enumerate())
            .map(|(i, l)| match l.max_hz.filter(|&hz| hz > 0 && l.protocol != Protocol::Usb) {
                Some(hz) => self.last_sent.get(&i).is_none_or(|t| now.duration_since(*t).as_secs_f32() >= 1.0 / hz as f32 - 0.002),
                None => true,
            })
            .collect();
        let mut sent = Vec::new();
        let mut errors = Vec::new();
        let mut done = |lv: usize, number: u16, l: &Lumiverse, res: std::io::Result<()>| match res {
            Ok(()) => sent.push((lv, l.protocol, number)),
            Err(e) => errors.push(format!("{}: {e}", l.name)),
        };
        // What goes universe by universe.
        for ((lv, uni), data) in &mut self.dmx {
            let Some(l) = outputs.get(*lv).filter(|l| l.enabled && l.protocol.has_universes()) else { continue };
            let via = l.interface.as_deref();
            let mut priority = l.priority;
            if l.merge && l.protocol == Protocol::Sacn {
                priority = hear::merge(data, l.priority, self.ears.on(uni.wrapping_add(1)).as_ref());
            }
            if !due[*lv] {
                continue;
            }
            let res = match l.protocol {
                Protocol::Sacn => sender.send_sacn(*uni, priority, data, via),
                _ => address(l).and_then(|ip| sender.send_artnet(ip, *uni, data, via)),
            };
            done(*lv, *uni, l, res);
        }
        // And what goes as one: all the LEDs of a controller, or the one
        // universe of an adapter.
        for (lv, l) in outputs.iter().enumerate().filter(|(i, l)| l.enabled && due[*i] && !l.protocol.has_universes()) {
            if l.protocol == Protocol::Usb {
                let Some(data) = self.dmx.get(&(lv, l.first())) else { continue };
                let speaks = match l.speaks {
                    Speaks::Auto => usb::Speaks::Auto,
                    Speaks::Pro => usb::Speaks::Pro,
                    Speaks::Open => usb::Speaks::Open,
                };
                let res = match &l.adapter {
                    Some(a) => sender.send_usb(&a.id, &a.name, speaks, l.max_hz, data),
                    None => Err(std::io::Error::other("no USB adapter chosen")),
                };
                done(lv, 0, l, res);
            } else {
                let sweeping = self.hand.sweep().is_some_and(|s| s.lumiverse == lv);
                let (each, leds) = self.output.ddp_leds(lv, &self.dmx, sweeping);
                if !leds.is_empty() {
                    done(lv, 0, l, address(l).and_then(|ip| sender.send_ddp(ip, each, &leds, l.interface.as_deref())));
                }
            }
        }
        // One ArtSync per network port after the whole frame, so every node
        // switches to the new frame at once. Not used with broadcast ArtDmx.
        let mut synced: HashSet<(Option<String>, [u8; 3])> = HashSet::new();
        for lv in sent.iter().map(|s| s.0).collect::<BTreeSet<_>>() {
            self.last_sent.insert(lv, now);
            let l = &outputs[lv];
            if l.protocol != Protocol::ArtNet || !l.sync {
                continue;
            }
            let Ok(ip) = address(l) else { continue };
            let [a, b, c, d] = ip.octets();
            if d == 255 || !synced.insert((l.interface.clone(), [a, b, c])) {
                continue;
            }
            if let Err(e) = sender.send_artsync(ip, l.interface.as_deref()) {
                errors.push(format!("{} (ArtSync): {e}", l.name));
            }
        }
        sender.tidy(now);
        self.sender_stats = Some(sender.stats.clone());
        let h = &mut self.health;
        if !sent.is_empty() {
            h.last_ok = Some(now);
        }
        h.failing = errors.len();
        if let Some(e) = errors.first() {
            h.last_error = Some((now, e.clone()));
        }
        h.universes = sent.iter().map(|(_, protocol, number)| (*protocol, *number)).collect();
        self.routes = (outputs.iter())
            .map(|l| match (&l.adapter, l.protocol) {
                (Some(a), Protocol::Usb) => sender.usb_state(&a.id).map_or(RouteState::Auto, RouteState::Usb),
                (None, Protocol::Usb) => RouteState::Auto,
                _ => sender.route_state(l.interface.as_deref()),
            })
            .collect();
        for e in &errors {
            log::error("dmx", e.clone());
        }
        self.status = format!("Sending {} universe(s)", sent.len());
        self.status += &if errors.is_empty() { format!(" at {:.0} Hz", self.metrics.output_hz()) } else { format!(" — {}", errors.join("; ")) };
    }

    /// Hear the other desks on the universes of the outputs that merge them in.
    /// Also while our own output is off: that is when it is set up.
    fn listen_for_desks(&self) {
        let merges = |lv: usize| self.output.lumiverses.get(lv).filter(|l| l.enabled && l.merge && l.protocol == Protocol::Sacn);
        let want: Vec<hear::Want> = self.dmx.keys().filter_map(|(lv, u)| merges(*lv).map(|l| (u.wrapping_add(1), l.interface.clone()))).collect();
        self.ears.listen(&want);
    }
}

fn address(l: &Lumiverse) -> std::io::Result<Ipv4Addr> {
    l.target.trim().parse().map_err(|_| std::io::Error::other(format!("bad IP \"{}\"", l.target)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::UdpSocket;

    /// Two strips of 60 LEDs, the first of them all red (a light test).
    fn first_strip_red(protocol: Protocol) -> Engine {
        let mut o = AdvancedOutput::demo();
        o.fixtures.truncate(2);
        (o.lumiverses[0].protocol, o.lumiverses[0].target) = (protocol, "127.0.0.1".into());
        let mut e = Engine::new(Composition::new(64, 36, 1), o);
        e.hand.put_test(Some(FixtureTest::new(0)));
        e
    }

    fn frame(e: &mut Engine) {
        e.hand.put_test(Some(FixtureTest::new(0)));
        e.step(1.0 / 44.0, false, Instant::now());
    }

    #[test]
    fn the_dmx_button_says_what_goes_out() {
        use Protocol::*;
        assert_eq!(what_is_sent(&[(ArtNet, 1), (ArtNet, 0), (Sacn, 4)]), "Art-Net U0–1 (net 0 sub 0) + sACN U5 · 3 universes");
        assert_eq!(what_is_sent(&[(Ddp, 0), (Ddp, 0), (Usb, 0)]), "DDP to 2 controllers + 1 USB adapter");
        assert_eq!(what_is_sent(&[(ArtNet, 300)]), "Art-Net U300 (net 1 sub 2) · 1 universe");
    }

    /// Blackout with a light being tested, or a sweep running: both were laid
    /// over it, and lights stayed on. It ends them, whichever came first, and
    /// they don't come back with the lights.
    #[test]
    fn blackout_ends_a_light_test_and_a_sweep() {
        type Start = fn(&mut Engine);
        let test: Start = |e| e.hand.put_test(Some(FixtureTest::new(0)));
        let sweep: Start = |e| e.hand.put_sweep(Some(Sweep::new(0, 2)));
        let all: Start = |e| e.hand.put_sweep(Some(Sweep { all: true, ..Sweep::new(0, 2) }));
        let step = |e: &mut Engine| e.step(1.0 / 44.0, false, Instant::now());
        let lit = |e: &Engine| e.dmx.values().flatten().any(|v| *v > 0) || e.lights.iter().flatten().flatten().any(|v| *v > 0);
        for start in [test, sweep, all] {
            let mut e = first_strip_red(Protocol::ArtNet);
            e.hand.stop_test();
            // (Nothing plays: any light there is comes from the test.)
            step(&mut e);
            assert!(!lit(&e));
            start(&mut e);
            step(&mut e);
            assert!(lit(&e));
            e.hand.set_blackout(true);
            step(&mut e);
            assert!(!lit(&e), "blacked out while it ran");
            start(&mut e);
            step(&mut e);
            assert!(!lit(&e), "started in the blackout");
            e.hand.set_blackout(false);
            step(&mut e);
            assert!(!lit(&e) && e.hand.test().is_none() && e.hand.sweep().is_none(), "it doesn't come back with the lights");
        }
    }

    /// WLED and other pixel controllers: every LED in one run, on the port they
    /// listen to, and none of the universes that Art-Net needs.
    #[test]
    fn a_ddp_controller_gets_every_led() {
        let wled = UdpSocket::bind("127.0.0.1:4048").unwrap();
        wled.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut e = first_strip_red(Protocol::Ddp);
        e.output.lumiverses[0].universe = 7;
        frame(&mut e);
        assert_eq!(e.health.universes, [], "not while it is off");
        e.hand.send(true);
        frame(&mut e);
        let mut buf = [0u8; 2000];
        let (n, _) = wled.recv_from(&mut buf).unwrap();
        assert_eq!(&buf[..10], &[0x41, 1, 0x0B, 1, 0, 0, 0, 0, 0x01, 0x68], "120 LEDs of 3 bytes, shown at once");
        assert_eq!(n, 10 + 360);
        assert!(buf[10..190].chunks(3).all(|led| led == [255, 0, 0]) && buf[190..370].iter().all(|&v| v == 0));
        assert_eq!((e.health.universes.as_slice(), e.health.failing), (&[(Protocol::Ddp, 0)][..], 0));
    }

    /// An adapter that isn't plugged in, or none chosen yet: the top bar and the
    /// alerts have to say what is wrong, by its name.
    #[test]
    fn a_missing_usb_adapter_is_said_by_name() {
        let mut e = first_strip_red(Protocol::Usb);
        e.hand.send(true);
        frame(&mut e);
        assert_eq!(e.health.last_error.as_ref().map(|x| x.1.as_str()), Some("Strips: no USB adapter chosen"));
        e.output.lumiverses[0].adapter = Some(lumen_fixtures::UsbAdapter { id: "0403:6001:NOPE".into(), name: "DMX USB PRO NOPE".into() });
        let start = Instant::now();
        while e.routes.first() != Some(&RouteState::Usb(usb::State::NotThere)) {
            assert!(start.elapsed() < Duration::from_secs(10), "{:?}", e.routes);
            std::thread::sleep(Duration::from_millis(5));
            frame(&mut e);
        }
        frame(&mut e);
        assert_eq!(e.health.last_error.as_ref().map(|x| x.1.as_str()), Some("Strips: DMX USB PRO NOPE isn't plugged in"));
        assert_eq!(adapter_now(&e.output.lumiverses[0], e.routes.first()), "USB adapter DMX USB PRO NOPE not connected");
    }

    /// Listening takes a network port and, on Windows, a question from the
    /// firewall: not before it is asked for. But then at once, also with the
    /// output still off: that is when it is set up.
    #[test]
    fn other_desks_are_listened_for_only_when_that_is_ticked() {
        let mut e = first_strip_red(Protocol::ArtNet);
        frame(&mut e);
        assert!(!e.ears.listening());
        e.output.lumiverses[0].merge = true;
        frame(&mut e);
        assert!(!e.ears.listening(), "it is sACN's own");
        e.output.lumiverses[0].protocol = Protocol::Sacn;
        frame(&mut e);
        assert!(e.ears.listening() && !e.hand.sending());
        e.output.lumiverses[0].enabled = false;
        frame(&mut e);
        let start = Instant::now();
        while e.ears.listening() {
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// The whole way round, over this computer's own network: a desk sends the
    /// universe our strips are on, and what goes out to the lights has both in
    /// it, a step above the desk so that they listen to us.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_desk_and_kickline_reach_the_lights_as_one() {
        let lights = std::net::UdpSocket::from({
            let s = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::DGRAM, None).unwrap();
            s.set_reuse_address(true).unwrap();
            s.bind(&std::net::SocketAddrV4::new(lumen_output::sacn_group(41), lumen_output::SACN_PORT).into()).unwrap();
            s.join_multicast_v4(&lumen_output::sacn_group(41), &Ipv4Addr::LOCALHOST).unwrap();
            s.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
            s
        });
        let lo = lumen_output::net::interfaces_with(true).into_iter().find(|i| i.ip.is_loopback()).unwrap().name;
        let desk = lumen_output::net::open_socket(lumen_output::net::interfaces_with(true).iter().find(|i| i.name == lo)).unwrap();
        let mut e = first_strip_red(Protocol::Sacn);
        let l = &mut e.output.lumiverses[0];
        (l.universe, l.interface, l.merge, l.priority) = (40, Some(lo), true, 110);
        e.hand.send(true);
        let mut levels = [0u8; 512];
        (levels[1], levels[400]) = (90, 200);
        let from_us = |e: &mut Engine, priority: u8, n: u8| {
            let p = lumen_output::sacn_packet(&[5; 16], "grandMA3", 41, priority, n, &levels);
            desk.send_to(&p, (lumen_output::sacn_group(41), lumen_output::SACN_PORT)).unwrap();
            std::thread::sleep(Duration::from_millis(5));
            frame(e);
            let mut buf = [0u8; 1500];
            loop {
                let (n, _) = lights.recv_from(&mut buf).unwrap();
                let p = hear::read(&buf[..n]).unwrap();
                if p.name == "Kickline" {
                    return (p.priority, [p.levels[0], p.levels[1], p.levels[400]]);
                }
            }
        };
        let start = Instant::now();
        let mut n = 0;
        while from_us(&mut e, 110, n) != (111, [255, 90, 200]) {
            assert!(start.elapsed() < Duration::from_secs(5), "never merged: {:?}, {:?}", e.ears.on(41).map(|d| d.name), e.ears.trouble());
            n = n.wrapping_add(1);
        }
        assert_eq!(e.dmx[&(0, 40)][400], 200, "the DMX values page shows what is sent");
        assert_eq!(heard_on(&e.ears, &e.output, 0), OtherDesks { desks: vec![("grandMA3".into(), 110)], ..Default::default() });
        assert_eq!(from_us(&mut e, 90, n.wrapping_add(1)), (110, [255, 90, 200]), "lower than ours: still in it");
        assert_eq!(from_us(&mut e, 90, n.wrapping_add(2)), (110, [255, 90, 200]));
        e.hand.set_blackout(true);
        assert_eq!(from_us(&mut e, 90, n.wrapping_add(3)), (110, [0, 90, 200]), "Blackout is for Kickline's own light, a test's too");
        e.hand.set_blackout(false);
        assert_eq!(from_us(&mut e, 150, n.wrapping_add(4)), (110, [0, 90, 200]), "higher: it has taken over");
    }
}
