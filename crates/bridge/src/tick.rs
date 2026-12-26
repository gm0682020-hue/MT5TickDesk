//! Exact `60`-byte `MqlTick` wire format and `CRTB` binary batch framing.
//!
//! Verified against live MT5 build 6410:
//! - `0..8`: `time` (`i64` LE, seconds)
//! - `8..16`: `bid` (`f64` LE)
//! - `16..24`: `ask` (`f64` LE)
//! - `24..32`: `last` (`f64` LE)
//! - `32..40`: `volume` (`u64` LE)
//! - `40..48`: `time_msc` (`i64` LE, milliseconds)
//! - `48..52`: `flags` (`u32` LE)
//! - `52..60`: `volume_real` (`f64` LE)

use std::fmt;

use crate::{BridgeError, Result};

/// Exact byte size of MT5 `MqlTick` on the wire (`60` bytes, NOT `64`).
pub const TICK_WIRE_SIZE: usize = 60;

/// Magic bytes for CleanReplay Tick Batch (`CRTB`) files.
pub const CRTB_MAGIC: [u8; 4] = *b"CRTB";

/// Current `CRTB` binary envelope version.
pub const CRTB_VERSION: u32 = 1;

/// `CRTB` header size in bytes: `magic(4) + version(4) + count(4) + crc32(4)`.
pub const CRTB_HEADER_SIZE: usize = 16;

/// MQL5 `TICK_FLAG_BID`.
pub const TICK_FLAG_BID: u32 = 0x02;
/// MQL5 `TICK_FLAG_ASK`.
pub const TICK_FLAG_ASK: u32 = 0x04;
/// MQL5 `TICK_FLAG_LAST`.
pub const TICK_FLAG_LAST: u32 = 0x08;
/// MQL5 `TICK_FLAG_VOLUME`.
pub const TICK_FLAG_VOLUME: u32 = 0x10;
/// MQL5 `TICK_FLAG_BUY`.
pub const TICK_FLAG_BUY: u32 = 0x20;
/// MQL5 `TICK_FLAG_SELL`.
pub const TICK_FLAG_SELL: u32 = 0x40;

/// Exact 4-byte-packed `MqlTick` wire representation (`60` bytes).
///
/// Use [`RawMqlTickWire::write_le_bytes`] and [`RawMqlTickWire::read_le_bytes`] for all I/O
/// to avoid unaligned packed-field references.
#[repr(C, packed(4))]
#[derive(Clone, Copy)]
pub struct RawMqlTickWire {
    pub time: i64,
    pub bid: f64,
    pub ask: f64,
    pub last: f64,
    pub volume: u64,
    pub time_msc: i64,
    pub flags: u32,
    pub volume_real: f64,
}

const _: () = assert!(std::mem::size_of::<RawMqlTickWire>() == 60);
const _: () = assert!(std::mem::size_of::<RawMqlTickWire>() == TICK_WIRE_SIZE);

impl Default for RawMqlTickWire {
    fn default() -> Self {
        Self {
            time: 0,
            bid: 0.0,
            ask: 0.0,
            last: 0.0,
            volume: 0,
            time_msc: 0,
            flags: 0,
            volume_real: 0.0,
        }
    }
}

impl fmt::Debug for RawMqlTickWire {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let time = self.time;
        let bid = self.bid;
        let ask = self.ask;
        let last = self.last;
        let volume = self.volume;
        let time_msc = self.time_msc;
        let flags = self.flags;
        let volume_real = self.volume_real;
        f.debug_struct("RawMqlTickWire")
            .field("time", &time)
            .field("bid", &bid)
            .field("ask", &ask)
            .field("last", &last)
            .field("volume", &volume)
            .field("time_msc", &time_msc)
            .field("flags", &flags)
            .field("volume_real", &volume_real)
            .finish()
    }
}

impl PartialEq for RawMqlTickWire {
    fn eq(&self, other: &Self) -> bool {
        let (t1, b1, a1, l1, v1, m1, f1, vr1) = (
            self.time,
            self.bid,
            self.ask,
            self.last,
            self.volume,
            self.time_msc,
            self.flags,
            self.volume_real,
        );
        let (t2, b2, a2, l2, v2, m2, f2, vr2) = (
            other.time,
            other.bid,
            other.ask,
            other.last,
            other.volume,
            other.time_msc,
            other.flags,
            other.volume_real,
        );
        t1 == t2
            && b1.to_bits() == b2.to_bits()
            && a1.to_bits() == a2.to_bits()
            && l1.to_bits() == l2.to_bits()
            && v1 == v2
            && m1 == m2
            && f1 == f2
            && vr1.to_bits() == vr2.to_bits()
    }
}

impl RawMqlTickWire {
    /// Constructs a new `RawMqlTickWire`.
    #[allow(clippy::too_many_arguments)]
    pub const fn new(
        time: i64,
        bid: f64,
        ask: f64,
        last: f64,
        volume: u64,
        time_msc: i64,
        flags: u32,
        volume_real: f64,
    ) -> Self {
        Self {
            time,
            bid,
            ask,
            last,
            volume,
            time_msc,
            flags,
            volume_real,
        }
    }

    /// Convenience constructor for standard Forex/CFD Bid+Ask quote ticks.
    pub const fn quote(time_sec: i64, time_msc: i64, bid: f64, ask: f64) -> Self {
        Self::new(
            time_sec,
            bid,
            ask,
            0.0,
            0,
            time_msc,
            TICK_FLAG_BID | TICK_FLAG_ASK,
            0.0,
        )
    }

    /// Serializes this tick into an exact `60`-byte little-endian buffer without unaligned references.
    #[inline]
    pub fn write_le_bytes(&self, out: &mut [u8; TICK_WIRE_SIZE]) {
        let time = self.time;
        let bid = self.bid;
        let ask = self.ask;
        let last = self.last;
        let volume = self.volume;
        let time_msc = self.time_msc;
        let flags = self.flags;
        let volume_real = self.volume_real;

        out[0..8].copy_from_slice(&time.to_le_bytes());
        out[8..16].copy_from_slice(&bid.to_le_bytes());
        out[16..24].copy_from_slice(&ask.to_le_bytes());
        out[24..32].copy_from_slice(&last.to_le_bytes());
        out[32..40].copy_from_slice(&volume.to_le_bytes());
        out[40..48].copy_from_slice(&time_msc.to_le_bytes());
        out[48..52].copy_from_slice(&flags.to_le_bytes());
        out[52..60].copy_from_slice(&volume_real.to_le_bytes());
    }

    /// Returns this tick encoded as a `[u8; 60]` little-endian array.
    #[inline]
    pub fn to_le_bytes(&self) -> [u8; TICK_WIRE_SIZE] {
        let mut out = [0u8; TICK_WIRE_SIZE];
        self.write_le_bytes(&mut out);
        out
    }

    /// Deserializes a `[u8; 60]` little-endian buffer into `RawMqlTickWire`.
    #[inline]
    pub fn read_le_bytes(src: &[u8; TICK_WIRE_SIZE]) -> Self {
        Self {
            time: i64::from_le_bytes([
                src[0], src[1], src[2], src[3], src[4], src[5], src[6], src[7],
            ]),
            bid: f64::from_le_bytes([
                src[8], src[9], src[10], src[11], src[12], src[13], src[14], src[15],
            ]),
            ask: f64::from_le_bytes([
                src[16], src[17], src[18], src[19], src[20], src[21], src[22], src[23],
            ]),
            last: f64::from_le_bytes([
                src[24], src[25], src[26], src[27], src[28], src[29], src[30], src[31],
            ]),
            volume: u64::from_le_bytes([
                src[32], src[33], src[34], src[35], src[36], src[37], src[38], src[39],
            ]),
            time_msc: i64::from_le_bytes([
                src[40], src[41], src[42], src[43], src[44], src[45], src[46], src[47],
            ]),
            flags: u32::from_le_bytes([src[48], src[49], src[50], src[51]]),
            volume_real: f64::from_le_bytes([
                src[52], src[53], src[54], src[55], src[56], src[57], src[58], src[59],
            ]),
        }
    }
}

const fn generate_crc32_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0usize;
    while i < 256 {
        let mut crc = i as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = if (crc & 1) != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
            bit += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
}

static CRC32_TABLE: [u32; 256] = generate_crc32_table();

/// Computes standard IEEE 802.3 CRC-32 (`0xEDB88320`) over `data`.
#[inline]
pub fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        let idx = ((crc ^ (byte as u32)) & 0xFF) as usize;
        crc = (crc >> 8) ^ CRC32_TABLE[idx];
    }
    !crc
}

/// Encodes `ticks` into a `CRTB` v1 binary batch (`16B` header + `count * 60B` payload).
pub fn encode_batch(ticks: &[RawMqlTickWire]) -> Result<Vec<u8>> {
    let count = u32::try_from(ticks.len()).map_err(|_| BridgeError::BatchTooLarge(ticks.len()))?;
    let payload_len = ticks
        .len()
        .checked_mul(TICK_WIRE_SIZE)
        .ok_or(BridgeError::BatchTooLarge(ticks.len()))?;
    let total_len = CRTB_HEADER_SIZE
        .checked_add(payload_len)
        .ok_or(BridgeError::BatchTooLarge(ticks.len()))?;

    let mut out = vec![0u8; total_len];
    out[0..4].copy_from_slice(&CRTB_MAGIC);
    out[4..8].copy_from_slice(&CRTB_VERSION.to_le_bytes());
    out[8..12].copy_from_slice(&count.to_le_bytes());

    for (i, tick) in ticks.iter().enumerate() {
        let start = CRTB_HEADER_SIZE + i * TICK_WIRE_SIZE;
        let slot: &mut [u8; TICK_WIRE_SIZE] = (&mut out[start..start + TICK_WIRE_SIZE])
            .try_into()
            .expect("slice length is exactly TICK_WIRE_SIZE");
        tick.write_le_bytes(slot);
    }

    let crc = crc32_ieee(&out[CRTB_HEADER_SIZE..]);
    out[12..16].copy_from_slice(&crc.to_le_bytes());
    Ok(out)
}

/// Decodes and validates a `CRTB` v1 binary batch, rejecting truncated, oversized, or corrupted data.
pub fn decode_batch(data: &[u8]) -> Result<Vec<RawMqlTickWire>> {
    if data.len() < CRTB_HEADER_SIZE {
        return Err(BridgeError::InvalidBatchHeader(
            "buffer shorter than 16-byte CRTB header",
        ));
    }
    if data[0..4] != CRTB_MAGIC {
        return Err(BridgeError::InvalidBatchHeader("missing CRTB magic"));
    }

    let version = u32::from_le_bytes([data[4], data[5], data[6], data[7]]);
    if version != CRTB_VERSION {
        return Err(BridgeError::BatchVersionMismatch {
            expected: CRTB_VERSION,
            actual: version,
        });
    }

    let count = u32::from_le_bytes([data[8], data[9], data[10], data[11]]) as usize;
    let expected_crc = u32::from_le_bytes([data[12], data[13], data[14], data[15]]);

    let expected_payload_len = count
        .checked_mul(TICK_WIRE_SIZE)
        .ok_or(BridgeError::BatchTooLarge(count))?;
    let expected_total_len = CRTB_HEADER_SIZE
        .checked_add(expected_payload_len)
        .ok_or(BridgeError::BatchTooLarge(count))?;
    if data.len() != expected_total_len {
        return Err(BridgeError::BatchSizeMismatch {
            expected: expected_total_len,
            actual: data.len(),
        });
    }

    let payload = &data[CRTB_HEADER_SIZE..];
    let actual_crc = crc32_ieee(payload);
    if actual_crc != expected_crc {
        return Err(BridgeError::BatchCrcMismatch {
            expected: expected_crc,
            actual: actual_crc,
        });
    }

    let mut ticks = Vec::with_capacity(count);
    for chunk in payload.chunks_exact(TICK_WIRE_SIZE) {
        let arr: &[u8; TICK_WIRE_SIZE] = chunk
            .try_into()
            .expect("chunk length is exactly TICK_WIRE_SIZE");
        ticks.push(RawMqlTickWire::read_le_bytes(arr));
    }
    Ok(ticks)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PHASE0_KNOWN_TICK_HEX: &str =
        "60 4C AF 67 00 00 00 00 00 00 00 00 04 C7 E5 40 00 00 00 00 2C C7 E5 40 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 FA 57 C2 04 95 01 00 00 06 00 00 00 00 00 00 00 00 00 00 00";

    fn parse_hex_60(hex: &str) -> [u8; 60] {
        let bytes: Vec<u8> = hex
            .split_whitespace()
            .map(|part| u8::from_str_radix(part, 16).expect("valid hex byte"))
            .collect();
        bytes.try_into().expect("exactly 60 bytes")
    }

    #[test]
    fn exact_phase0_known_tick_hex_match() {
        let tick = RawMqlTickWire::new(
            1_739_541_600,
            44_600.125,
            44_601.375,
            0.0,
            0,
            1_739_541_600_250,
            TICK_FLAG_BID | TICK_FLAG_ASK,
            0.0,
        );

        let wire = tick.to_le_bytes();
        let expected = parse_hex_60(PHASE0_KNOWN_TICK_HEX);
        assert_eq!(wire, expected);

        let decoded = RawMqlTickWire::read_le_bytes(&wire);
        assert_eq!(decoded, tick);
    }

    #[test]
    fn volume_real_42_5_places_bytes_in_57_through_59() {
        let tick = RawMqlTickWire {
            volume_real: 42.5,
            ..Default::default()
        };
        let wire = tick.to_le_bytes();

        for (idx, &b) in wire.iter().enumerate() {
            if (57..=59).contains(&idx) {
                assert_ne!(b, 0, "expected non-zero volume_real byte at offset {idx}");
            } else {
                assert_eq!(b, 0, "expected zero byte at offset {idx}");
            }
        }
        assert_eq!(&wire[57..=59], &[0x40, 0x45, 0x40]);
        assert_eq!(RawMqlTickWire::read_le_bytes(&wire), tick);
    }

    #[test]
    fn crc32_ieee_matches_standard_vector() {
        assert_eq!(crc32_ieee(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32_ieee(b""), 0x0000_0000);
    }

    #[test]
    fn crtb_batch_roundtrip_and_corruption_rejection() {
        let ticks = vec![
            RawMqlTickWire::quote(1_739_541_600, 1_739_541_600_000, 1.08500, 1.08512),
            RawMqlTickWire::new(
                1_739_541_600,
                1.08500,
                1.08512,
                1.08505,
                15,
                1_739_541_600_000, // duplicate time_msc preserved
                TICK_FLAG_BID | TICK_FLAG_ASK | TICK_FLAG_LAST | TICK_FLAG_VOLUME,
                42.5,
            ),
        ];

        let encoded = encode_batch(&ticks).expect("encode batch");
        assert_eq!(encoded.len(), CRTB_HEADER_SIZE + 2 * TICK_WIRE_SIZE);
        assert_eq!(&encoded[0..4], b"CRTB");

        let decoded = decode_batch(&encoded).expect("decode batch");
        assert_eq!(decoded, ticks);

        // Empty batch round-trip
        let empty = encode_batch(&[]).expect("encode empty batch");
        assert_eq!(empty.len(), CRTB_HEADER_SIZE);
        assert_eq!(decode_batch(&empty).expect("decode empty"), vec![]);

        // Reject bad magic
        let mut bad_magic = encoded.clone();
        bad_magic[0] = b'X';
        assert!(matches!(
            decode_batch(&bad_magic),
            Err(BridgeError::InvalidBatchHeader(_))
        ));

        // Reject bad version
        let mut bad_ver = encoded.clone();
        bad_ver[4..8].copy_from_slice(&2u32.to_le_bytes());
        assert!(matches!(
            decode_batch(&bad_ver),
            Err(BridgeError::BatchVersionMismatch {
                expected: 1,
                actual: 2
            })
        ));

        // Reject truncated buffer
        assert!(matches!(
            decode_batch(&encoded[..encoded.len() - 1]),
            Err(BridgeError::BatchSizeMismatch { .. })
        ));

        // Reject short header
        assert!(matches!(
            decode_batch(&encoded[..8]),
            Err(BridgeError::InvalidBatchHeader(_))
        ));

        // Reject 1-bit payload corruption via CRC-32
        let mut corrupt_payload = encoded.clone();
        corrupt_payload[CRTB_HEADER_SIZE + 12] ^= 0x01;
        assert!(matches!(
            decode_batch(&corrupt_payload),
            Err(BridgeError::BatchCrcMismatch { .. })
        ));

        // Reject 1-bit CRC header corruption
        let mut corrupt_crc = encoded;
        corrupt_crc[12] ^= 0x80;
        assert!(matches!(
            decode_batch(&corrupt_crc),
            Err(BridgeError::BatchCrcMismatch { .. })
        ));
    }
}
