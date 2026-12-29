//! DDP (3waylabs' Distributed Display Protocol, UDP port 4048): the colours
//! of all the LEDs on a controller as one long run of bytes, with no
//! universes to fill and no gap at every 170th pixel. WLED, Falcon and FPP
//! speak it.

pub const DDP_PORT: u16 = 4048;

/// The colours that go in one packet: 480 RGB LEDs or 360 RGBW ones, and it
/// still fits in one Ethernet frame. (Never half a LED: WLED drops the rest of
/// a packet that ends inside one.)
pub const MOST: usize = 1440;

/// One packet. `offset`: which byte of the whole run its first one is;
/// `each`: how many a single LED takes (3 = RGB, 4 = RGBW); `last`: the
/// picture is complete, show it.
pub fn ddp_packet(offset: u32, sequence: u8, each: usize, last: bool, data: &[u8]) -> Vec<u8> {
    let data = &data[..data.len().min(u16::MAX as usize)];
    let mut p = Vec::with_capacity(10 + data.len());
    p.push(0x40 | last as u8); // version 1, and "push"
    p.push(sequence & 0x0f);
    p.push(match each {
        3 => 0x0B, // RGB, 8 bits a colour
        4 => 0x1B, // RGBW, 8 bits a colour
        _ => 0,    // not said
    });
    p.push(1); // the controller's usual output
    p.extend_from_slice(&offset.to_be_bytes());
    p.extend_from_slice(&(data.len() as u16).to_be_bytes());
    p.extend_from_slice(data);
    p
}

/// One picture for the whole controller, in as many packets as it takes.
pub fn packets(leds: &[u8], each: usize, sequence: &mut u8) -> Vec<Vec<u8>> {
    let piece = MOST - MOST % each.max(1);
    let count = leds.len().div_ceil(piece);
    (leds.chunks(piece).enumerate())
        .map(|(i, part)| {
            *sequence = *sequence % 15 + 1;
            ddp_packet((i * piece) as u32, *sequence, each, i + 1 == count, part)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Byte for byte what the protocol's page says: version 1, "show it now"
    /// on the last packet only, the data's kind, output 1, then where these
    /// bytes start and how many there are, biggest end first.
    #[test]
    fn a_ddp_packet_is_laid_out_the_way_the_controllers_read_it() {
        let p = ddp_packet(0x0001_02A0, 7, 3, true, &[9, 8, 7]);
        assert_eq!(&p[..10], &[0x41, 7, 0x0B, 1, 0x00, 0x01, 0x02, 0xA0, 0, 3]);
        assert_eq!(&p[10..], &[9, 8, 7]);
        let p = ddp_packet(0, 1, 4, false, &[0; 1440]);
        assert_eq!(&p[..10], &[0x40, 1, 0x1B, 1, 0, 0, 0, 0, 0x05, 0xA0], "RGBW, more to come");
    }

    /// 1,000 LEDs don't fit in one packet. The pieces must carry whole LEDs and
    /// follow on from each other, and only the last may say "show it".
    #[test]
    fn a_long_strip_goes_out_in_pieces_of_whole_leds() {
        let leds: Vec<u8> = (0..3000u32).map(|i| (i % 251) as u8).collect();
        let mut seq = 14;
        let sent = packets(&leds, 3, &mut seq);
        assert_eq!(sent.len(), 3);
        let mut back = Vec::new();
        for (i, p) in sent.iter().enumerate() {
            assert_eq!(p[0] & 1 == 1, i == 2, "only the last one shows the picture");
            assert_eq!(u32::from_be_bytes([p[4], p[5], p[6], p[7]]) as usize, back.len());
            let n = u16::from_be_bytes([p[8], p[9]]) as usize;
            assert_eq!((n, n % 3), (p.len() - 10, 0));
            back.extend_from_slice(&p[10..]);
        }
        assert_eq!(back, leds);
        assert_eq!(sent.iter().map(|p| p[1]).collect::<Vec<_>>(), [15, 1, 2], "it counts 1 to 15: 0 would mean \"not counting\"");
        assert!(packets(&[], 3, &mut seq).is_empty());
    }
}
