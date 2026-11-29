//! Response parsing for the V-1-4K LAN protocol.
//!
//! A reply is one `LF`-terminated line that may contain several `;`-separated
//! segments, optionally prefixed with `STX` (`0x02`). Each segment is either
//! `ACK`, `ERR:<n>` or `PREFIX[:<p1>,<p2>,…]`.
//!
//! ```
//! use roland_core::devices::v14k::parse::{parse_line, Segment};
//!
//! let segments = parse_line("\x02ACK;PGM:HDMI1,INPUT2;\n");
//! assert!(matches!(segments[0], Segment::Ack));
//! match segments[1] {
//!     Segment::Data(data) => {
//!         assert_eq!(data.prefix(), "PGM");
//!         assert_eq!(data.param(0), Some("HDMI1"));
//!         assert_eq!(data.param(1), Some("INPUT2"));
//!     }
//!     _ => unreachable!(),
//! }
//! ```

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use crate::devices::v14k::types::{
    InputChannel, MemorySlot, OnOff, OutputAssign, OutputPort, Source, TallyState, TransitionTarget,
};
use crate::devices::v14k::TALLY_COUNT;
use crate::Address;

/// Device error code from an `ERR:<n>;` reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceError {
    /// `ERR:0` — syntax error.
    Syntax,
    /// `ERR:4` — invalid; controlled by another setting.
    Invalid,
    /// `ERR:5` — argument out of range.
    OutOfRange,
    /// Any other code reported by the device.
    Unknown(u8),
}

impl DeviceError {
    /// Map an `ERR` code to a typed error.
    pub const fn from_code(code: u8) -> Self {
        match code {
            0 => Self::Syntax,
            4 => Self::Invalid,
            5 => Self::OutOfRange,
            other => Self::Unknown(other),
        }
    }

    /// Numeric code.
    pub const fn code(self) -> u8 {
        match self {
            Self::Syntax => 0,
            Self::Invalid => 4,
            Self::OutOfRange => 5,
            Self::Unknown(code) => code,
        }
    }

    /// Human readable explanation (matches the official error table).
    pub const fn label(self) -> &'static str {
        match self {
            Self::Syntax => "syntax error",
            Self::Invalid => "invalid, controlled by another setting",
            Self::OutOfRange => "argument out of range",
            Self::Unknown(_) => "unknown error",
        }
    }
}

impl fmt::Display for DeviceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ERR:{} ({})", self.code(), self.label())
    }
}

/// One `PREFIX[:params]` response segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Data<'a> {
    raw: &'a str,
}

impl<'a> Data<'a> {
    /// Wrap a raw segment (without the trailing `;`).
    pub const fn new(raw: &'a str) -> Self {
        Self { raw }
    }

    /// Segment text without parameters.
    pub fn prefix(&self) -> &'a str {
        match self.raw.split_once(':') {
            Some((prefix, _)) => prefix,
            None => self.raw,
        }
    }

    /// Raw segment text.
    pub const fn raw(&self) -> &'a str {
        self.raw
    }

    /// `true` when the segment carries a `:` even with no parameters.
    pub fn has_params(&self) -> bool {
        self.raw.contains(':')
    }

    /// Parameter by 0-based index.
    pub fn param(&self, index: usize) -> Option<&'a str> {
        let (_, params) = self.raw.split_once(':')?;
        if params.is_empty() {
            return None;
        }
        params.split(',').nth(index)
    }

    /// Number of parameters.
    pub fn param_count(&self) -> usize {
        match self.raw.split_once(':') {
            Some((_, params)) if !params.is_empty() => params.split(',').count(),
            _ => 0,
        }
    }

    /// Parameter as `u8`.
    pub fn param_u8(&self, index: usize) -> Option<u8> {
        self.param(index)?.parse().ok()
    }

    /// Parameter as `u16`.
    pub fn param_u16(&self, index: usize) -> Option<u16> {
        self.param(index)?.parse().ok()
    }

    /// Parameter as `i16`.
    pub fn param_i16(&self, index: usize) -> Option<i16> {
        self.param(index)?.parse().ok()
    }

    /// Parameter as `i32`.
    pub fn param_i32(&self, index: usize) -> Option<i32> {
        self.param(index)?.parse().ok()
    }

    /// Parameter as an `ON` / `OFF` flag.
    pub fn param_on_off(&self, index: usize) -> Option<OnOff> {
        let token = self.param(index)?;
        OnOff::parse(token).ok().or(match token {
            // Some replies use 1/0 instead of ON/OFF.
            "1" => Some(OnOff::On),
            "0" => Some(OnOff::Off),
            _ => None,
        })
    }

    /// Parameter as `0..=3` tally state.
    pub fn param_tally(&self, index: usize) -> Option<TallyState> {
        self.param(index)?
            .parse::<u8>()
            .ok()
            .map(TallyState::from_bits)
    }
}

impl fmt::Display for Data<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.raw)
    }
}

/// A parsed segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Segment<'a> {
    /// `ACK`
    Ack,
    /// `ERR:<n>`
    Err(DeviceError),
    /// `PREFIX[:params]`
    Data(Data<'a>),
}

/// Parse one line into segments.
///
/// `STX` bytes, `CR`, `LF`, `XON` and `XOFF` are ignored. Segments without a
/// colon are reported as [`Segment::Data`] so unknown replies can be logged by
/// their prefix; a bare `ACK` / `ERR:<n>` is typed.
pub fn parse_line(line: &str) -> Vec<Segment<'_>> {
    let mut out = Vec::new();
    for raw in line.split(';') {
        let raw = raw
            .trim_matches(|c: char| {
                c == '\x02' || c == '\x03' || c == '\x11' || c == '\x13' || c == '\r' || c == '\n'
            })
            .trim();
        if raw.is_empty() {
            continue;
        }
        if raw == "ACK" || raw == "ack" {
            out.push(Segment::Ack);
            continue;
        }
        if let Some(code) = raw.strip_prefix("ERR:").or_else(|| raw.strip_prefix("ERR")) {
            let code = code.trim_start_matches(':').trim();
            if let Ok(code) = code.parse::<u8>() {
                out.push(Segment::Err(DeviceError::from_code(code)));
                continue;
            }
        }
        out.push(Segment::Data(Data::new(raw)));
    }
    out
}

/// `DTH:` reply with a decoded address and value bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DthResponse {
    /// Reply address.
    pub address: Address,
    /// Decoded value bytes (usually one).
    pub values: Vec<u8>,
}

/// Decode a `DTH:<address>,<hex>;` segment.
pub fn parse_dth(data: &Data<'_>) -> Option<DthResponse> {
    if data.prefix() != "DTH" {
        return None;
    }
    let address = parse_address(data.param(0)?)?;
    let values = parse_hex_bytes(data.param(1)?)?;
    Some(DthResponse { address, values })
}

/// Decode a 6-digit hex address.
pub fn parse_address(hex: &str) -> Option<Address> {
    Address::from_hex(hex).ok()
}

/// Decode an even-length hex byte string.
pub fn parse_hex_bytes(hex: &str) -> Option<Vec<u8>> {
    let hex = hex.trim();
    if hex.is_empty() || !hex.len().is_multiple_of(2) {
        return None;
    }
    let bytes = hex.as_bytes();
    let mut out = Vec::with_capacity(hex.len() / 2);
    for pair in bytes.chunks(2) {
        let text = core::str::from_utf8(pair).ok()?;
        out.push(u8::from_str_radix(text, 16).ok()?);
    }
    Some(out)
}

/// Decode a `TLY:a0,…,a14;` segment.
///
/// Fewer than [`TALLY_COUNT`] parameters are rejected: the device always
/// reports the full cross-point list.
pub fn parse_tly(data: &Data<'_>) -> Option<[TallyState; TALLY_COUNT]> {
    if data.prefix() != "TLY" || data.param_count() < TALLY_COUNT {
        return None;
    }
    let mut tally = [TallyState::Off; TALLY_COUNT];
    for (index, slot) in tally.iter_mut().enumerate() {
        *slot = data.param_tally(index)?;
    }
    Some(tally)
}

/// Decode a `VER:<product>,<version>;` segment.
pub fn parse_ver<'a>(data: &Data<'a>) -> Option<(&'a str, &'a str)> {
    if data.prefix() != "VER" {
        return None;
    }
    Some((data.param(0)?, data.param(1)?))
}

/// Decode a `PGM:<source>[,<input>];` or `PST:` segment into source and the
/// cross-point channel it is assigned to, if reported.
pub fn parse_cross_point(data: &Data<'_>) -> Option<(Source, Option<InputChannel>)> {
    if data.prefix() != "PGM" && data.prefix() != "PST" {
        return None;
    }
    let source = Source::parse(data.param(0)?).ok()?;
    let input = data
        .param(1)
        .and_then(|token| token.strip_prefix("INPUT"))
        .and_then(|n| n.parse::<u8>().ok())
        .and_then(|n| InputChannel::new(n).ok());
    Some((source, input))
}

/// Decode a `VOS:<port>,<assign>;` segment.
pub fn parse_vos(data: &Data<'_>) -> Option<(OutputPort, OutputAssign)> {
    if data.prefix() != "VOS" {
        return None;
    }
    Some((
        OutputPort::parse(data.param(0)?).ok()?,
        OutputAssign::parse(data.param(1)?).ok()?,
    ))
}

/// Decode a `TIM:<target>,<tenths>;` segment.
pub fn parse_tim(data: &Data<'_>) -> Option<(TransitionTarget, u8)> {
    if data.prefix() != "TIM" {
        return None;
    }
    Some((
        TransitionTarget::parse(data.param(0)?).ok()?,
        data.param_u8(1)?,
    ))
}

/// Decode a `MEM:<memory>;` segment.
pub fn parse_memory(data: &Data<'_>) -> Option<MemorySlot> {
    if data.prefix() != "MEM" {
        return None;
    }
    MemorySlot::parse(data.param(0)?).ok()
}

/// Decode a `DTH:60MMCC,<hex ascii>;` scene-memory name character.
///
/// Returns `(slot index 0–7, character index 0–7, byte)`. A byte of `0` means
/// "space".
pub fn parse_memory_name(data: &Data<'_>) -> Option<(u8, u8, u8)> {
    let reply = parse_dth(data)?;
    let address = reply.address;
    if address.high != 0x60 || address.mid > 7 || address.low > 7 {
        return None;
    }
    let value = *reply.values.first()?;
    Some((address.mid, address.low, value))
}

/// Decode a `DTH:0C01xx,<hex>;` tally push.
pub fn parse_tally_push(data: &Data<'_>) -> Option<(u8, TallyState)> {
    let reply = parse_dth(data)?;
    let address = reply.address;
    if address.high != 0x0C || address.mid != 0x01 || address.low >= TALLY_COUNT as u8 {
        return None;
    }
    let bits = *reply.values.first()?;
    Some((address.low, TallyState::from_bits(bits)))
}

/// Decode a state reply whose value is `params[1]` (`PPS:PinP1,ON;`,
/// `DSK:DSK1,OFF;`, `SPS:SPLIT1,ON;`, `DVW:DSK1,ON;`).
pub fn parse_id_state(data: &Data<'_>) -> Option<OnOff> {
    data.param_on_off(1)
}

/// Decode a state reply whose value is `params[0]` (`ATG:ON;`, `FTB:OFF;`,
/// `ROISW:ON;`, `TRS:MIX;`, `ASW:ON;`, `ATM:ON;`).
pub fn parse_value_state(data: &Data<'_>) -> Option<OnOff> {
    data.param_on_off(0)
}

/// Convert a raw `V14kCommand`-style password into its wire bytes (`LF` only,
/// no semicolon). Kept here so callers do not hand-roll the login frame.
pub fn encode_password(password: &str) -> Vec<u8> {
    let mut out = String::with_capacity(password.len() + 1);
    out.push_str(password);
    out.push('\n');
    out.into_bytes()
}

/// Parse one meter value to tenths of a dB (`-INF` → `-801`).
///
/// The manuals show integer dB (`-20`, `0`, `10`) or `-INF`; some firmware
/// revisions report one decimal (`-12.5`), which is accepted as well.
pub fn parse_meter_level(token: &str) -> Option<i16> {
    if token.eq_ignore_ascii_case("-INF") {
        return Some(-801);
    }
    if let Ok(whole) = token.parse::<i32>() {
        // The manuals show whole dB (-80..10); firmware that reports tenths of
        // a dB uses values outside that window.
        if (-80..=10).contains(&whole) {
            return Some((whole * 10) as i16);
        }
        if (-801..=100).contains(&whole) {
            return Some(whole as i16);
        }
        return None;
    }
    token.parse::<f32>().ok().map(|value| {
        // `f32::round` is std-only; round half away from zero by hand.
        let scaled = value * 10.0;
        let rounded = if scaled >= 0.0 {
            scaled + 0.5
        } else {
            scaled - 0.5
        };
        rounded as i16
    })
}

/// Decode a meter reply (`MTRLV:…`, `GRLV:…`, `SPLV:…`, `AUXLV:…`) into
/// tenths-of-a-dB values.
pub fn parse_meter_levels(data: &Data<'_>) -> alloc::vec::Vec<i16> {
    (0..data.param_count())
        .filter_map(|index| data.param(index).and_then(parse_meter_level))
        .collect()
}

#[cfg(test)]
mod meter_tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn parses_integer_and_neg_inf_meter_values() {
        let segments = parse_line("MTRLV:-INF,-20,0,10;");
        let Segment::Data(data) = segments[0] else {
            panic!("expected data");
        };
        assert_eq!(parse_meter_levels(&data), vec![-801, -200, 0, 100]);
    }

    #[test]
    fn parses_decimal_meter_values() {
        assert_eq!(parse_meter_level("-12.5"), Some(-125));
        assert_eq!(parse_meter_level("10.1"), Some(101));
        assert_eq!(parse_meter_level("junk"), None);
    }

    #[test]
    fn aux_meter_prefix_is_q_inflected_but_parsing_is_shared() {
        let segments = parse_line("QAUXLV:-INF,-10;");
        let Segment::Data(data) = segments[0] else {
            panic!("expected data");
        };
        assert_eq!(parse_meter_levels(&data), vec![-801, -100]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn parses_stx_ack_and_data() {
        let segments = parse_line("\x02ACK;PGM:HDMI1,INPUT2;\n");
        assert_eq!(segments.len(), 2);
        assert_eq!(segments[0], Segment::Ack);
        match segments[1] {
            Segment::Data(data) => {
                assert_eq!(data.prefix(), "PGM");
                assert_eq!(data.param(0), Some("HDMI1"));
                assert_eq!(data.param(1), Some("INPUT2"));
                assert_eq!(data.param(2), None);
                assert_eq!(data.param_count(), 2);
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn parses_errors() {
        assert_eq!(
            parse_line("ERR:0;"),
            vec![Segment::Err(DeviceError::Syntax)]
        );
        assert_eq!(
            parse_line("\x02ERR:4;\n"),
            vec![Segment::Err(DeviceError::Invalid)]
        );
        assert_eq!(
            parse_line("ERR:5;ACK;"),
            vec![Segment::Err(DeviceError::OutOfRange), Segment::Ack]
        );
        assert_eq!(
            parse_line("ERR:9;"),
            vec![Segment::Err(DeviceError::Unknown(9))]
        );
    }

    #[test]
    fn parses_crlf_and_xon_xoff() {
        let segments = parse_line("\x11TLY:0,1,2;\r\n");
        assert_eq!(segments.len(), 1);
        match segments[0] {
            Segment::Data(data) => assert_eq!(data.prefix(), "TLY"),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn parses_tly_with_fifteen_fields() {
        let line = "TLY:0,1,2,3,0,0,0,3,0,0,0,0,0,0,2;";
        let segments = parse_line(line);
        let Segment::Data(data) = segments[0] else {
            panic!("expected data");
        };
        let tally = parse_tly(&data).unwrap();
        assert_eq!(tally[0], TallyState::Off);
        assert_eq!(tally[1], TallyState::Program);
        assert_eq!(tally[2], TallyState::Preview);
        assert_eq!(tally[3], TallyState::Both);
        assert_eq!(tally[7], TallyState::Both);
        assert_eq!(tally[14], TallyState::Preview);
    }

    #[test]
    fn rejects_short_tly_payloads() {
        let segments = parse_line("TLY:0,1,2;");
        let Segment::Data(data) = segments[0] else {
            panic!("expected data");
        };
        assert!(parse_tly(&data).is_none());
    }

    #[test]
    fn parses_dth_and_tally_push() {
        let segments = parse_line("DTH:0C0103,02;");
        let Segment::Data(data) = segments[0] else {
            panic!("expected data");
        };
        let reply = parse_dth(&data).unwrap();
        assert_eq!(reply.address, Address::new(0x0C, 0x01, 0x03));
        assert_eq!(reply.values, vec![0x02]);
        assert_eq!(parse_tally_push(&data), Some((3, TallyState::Preview)));
    }

    #[test]
    fn parses_memory_name() {
        let segments = parse_line("DTH:600302,41;");
        let Segment::Data(data) = segments[0] else {
            panic!("expected data");
        };
        assert_eq!(parse_memory_name(&data), Some((3, 2, 0x41)));
    }

    #[test]
    fn parses_ver_vos_tim() {
        let segments = parse_line("VER:V-1-4K,1.04;VOS:HDMI3,INPUT2;TIM:DSK,10;");
        let Segment::Data(ver) = segments[0] else {
            panic!("expected data");
        };
        assert_eq!(parse_ver(&ver), Some(("V-1-4K", "1.04")));

        let Segment::Data(vos) = segments[1] else {
            panic!("expected data");
        };
        assert_eq!(
            parse_vos(&vos),
            Some((
                OutputPort::HDMI3,
                OutputAssign::Input(InputChannel::new(2).unwrap())
            ))
        );

        let Segment::Data(tim) = segments[2] else {
            panic!("expected data");
        };
        assert_eq!(
            parse_tim(&tim),
            Some((TransitionTarget::Dsk1, 10)),
            "QTIM answers DSK while TIM takes DSK1"
        );
    }

    #[test]
    fn parses_memory_slot() {
        let segments = parse_line("MEM:MEMORY7;");
        let Segment::Data(data) = segments[0] else {
            panic!("expected data");
        };
        assert_eq!(parse_memory(&data).unwrap().number(), 7);
    }

    #[test]
    fn id_state_uses_param_one_and_value_state_uses_param_zero() {
        let segments = parse_line("PPS:PinP1,ON;");
        let Segment::Data(pps) = segments[0] else {
            panic!("expected data");
        };
        assert_eq!(parse_id_state(&pps), Some(OnOff::On));

        let segments = parse_line("ROISW:OFF;");
        let Segment::Data(roisw) = segments[0] else {
            panic!("expected data");
        };
        assert_eq!(parse_value_state(&roisw), Some(OnOff::Off));
    }

    #[test]
    fn password_frame_has_lf_but_no_semicolon() {
        assert_eq!(encode_password("12345678"), b"12345678\n".to_vec());
        assert_eq!(encode_password(""), b"\n".to_vec());
    }

    #[test]
    fn unknown_segments_are_preserved() {
        let segments = parse_line("Welcome to V-1-4K.");
        assert_eq!(segments.len(), 1);
        match segments[0] {
            Segment::Data(data) => assert_eq!(data.prefix(), "Welcome to V-1-4K."),
            other => panic!("unexpected {other:?}"),
        }
    }
}
