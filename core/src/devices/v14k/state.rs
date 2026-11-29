//! Cached device state maintained from poll replies and tally pushes.

use alloc::string::String;
use alloc::vec::Vec;

use crate::devices::v14k::address::LAST_MEMORY;
use crate::devices::v14k::parse::{
    parse_cross_point, parse_dth, parse_memory, parse_memory_name, parse_tally_push, parse_tim,
    parse_tly, parse_ver, parse_vos, Data,
};
use crate::devices::v14k::types::{
    AudioBus, AudioBusAssign, AudioInput, AudioLevel, InputAssign, InputChannel, InputScan,
    InputSignal, MemorySlot, OnOff, OutputAssign, OutputFadeState, PinpPosition, Roi, RoiPosition,
    RoiZoom, Source, SplitPosition, TallyState, TestPattern, TestTone, TransitionKind,
};
use crate::devices::v14k::{MEMORY_COUNT, MEMORY_NAME_LEN, TALLY_COUNT};

/// Store an `ON`/`OFF` reply from `params[index]` into `$field`.
macro_rules! store_on_off {
    ($state:ident, $field:ident, $index:expr, $name:literal, $data:ident) => {
        match $data.param_on_off($index) {
            Some(value) => {
                $state.$field = Some(value);
                StateUpdate::Field($name)
            }
            None => StateUpdate::Ignored,
        }
    };
}

/// Scene-memory names, assembled one character at a time from
/// `DTH:60MMCC,<hex>;` replies.
#[derive(Debug, Clone)]
pub struct MemoryNames {
    names: [[u8; MEMORY_NAME_LEN]; MEMORY_COUNT as usize],
}

impl Default for MemoryNames {
    fn default() -> Self {
        Self {
            names: [[0u8; MEMORY_NAME_LEN]; MEMORY_COUNT as usize],
        }
    }
}

impl MemoryNames {
    /// Slot name with trailing spaces removed (`0` bytes count as spaces).
    pub fn get(&self, slot: MemorySlot) -> String {
        let raw = &self.names[usize::from(slot.index())];
        let text: String = raw
            .iter()
            .map(|&byte| if byte == 0 { ' ' } else { char::from(byte) })
            .collect();
        String::from(text.trim_end())
    }

    /// Store one character. `slot` and `ch` are 0-based; out-of-range values
    /// are ignored.
    pub fn set_char(&mut self, slot: u8, ch: u8, byte: u8) {
        if let Some(name) = self.names.get_mut(usize::from(slot)) {
            if let Some(slot) = name.get_mut(usize::from(ch)) {
                *slot = if byte == 0 { b' ' } else { byte };
            }
        }
    }

    /// Forget all names (used when reconnecting).
    pub fn clear(&mut self) {
        self.names = [[0u8; MEMORY_NAME_LEN]; MEMORY_COUNT as usize];
    }

    /// Raw name bytes.
    pub const fn raw(&self) -> &[[u8; MEMORY_NAME_LEN]; MEMORY_COUNT as usize] {
        &self.names
    }
}

/// What changed after applying a reply segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateUpdate {
    /// A scalar field changed; the name identifies it (`"pgm"`, `"dsk_pgm"`, …).
    Field(&'static str),
    /// The full tally list was replaced.
    Tally,
    /// One scene-memory name character changed.
    MemoryName {
        /// 0-based memory slot.
        slot: u8,
        /// 0-based character index.
        ch: u8,
        /// Stored byte.
        byte: u8,
    },
    /// Product / firmware version was reported.
    Version,
    /// The last-loaded scene memory changed.
    LastMemory,
    /// Unrecognised or ignored reply.
    Ignored,
}

/// Cached V-1-4K state.
///
/// Fields are `Option`s because the device only reports what has been queried
/// (and, for tally, pushed) so far. Use [`Self::apply`] to fold a reply into the
/// cache.
#[derive(Debug, Clone, Default)]
pub struct V14kState {
    /// Product name from `VER`.
    pub model: Option<String>,
    /// Firmware version from `VER`.
    pub version: Option<String>,
    /// PGM/A source.
    pub pgm: Option<Source>,
    /// Cross-point channel currently assigned to PGM, if reported.
    pub pgm_input: Option<InputChannel>,
    /// PST/B source.
    pub pst: Option<Source>,
    /// Cross-point channel currently assigned to PST, if reported.
    pub pst_input: Option<InputChannel>,
    /// Tally list (`TLY` or `DTH:0C01xx` pushes), index 0 = HDMI1 … 14 = INPUT8.
    pub tally: [TallyState; TALLY_COUNT],
    /// Video fader level 0–4095.
    pub video_fader: Option<u16>,
    /// AUTO transition running (`ATG`).
    pub auto_transition: Option<OnOff>,
    /// Transition effect (`TRS`).
    pub transition_kind: Option<TransitionKind>,
    /// Transition times indexed by [`crate::devices::v14k::types::TransitionTarget::index`].
    pub transition_time: [Option<u8>; 4],
    /// Output fade / FTB state (`FTB`).
    pub output_fade: Option<OutputFadeState>,
    /// PinP on PGM.
    pub pinp_pgm: Option<OnOff>,
    /// PinP on PVW.
    pub pinp_pvw: Option<OnOff>,
    /// DSK on PGM.
    pub dsk_pgm: Option<OnOff>,
    /// DSK on PVW.
    pub dsk_pvw: Option<OnOff>,
    /// DSK fill source.
    pub dsk_source: Option<Source>,
    /// DSK key level 0–255.
    pub dsk_level: Option<u8>,
    /// DSK key gain 0–255.
    pub dsk_gain: Option<u8>,
    /// SPLIT on/off.
    pub split: Option<OnOff>,
    /// PinP position.
    pub pinp_position: Option<PinpPosition>,
    /// SPLIT positions.
    pub split_position: Option<SplitPosition>,
    /// ROI mode.
    pub roi_mode: Option<OnOff>,
    /// ROI zoom per ROI index.
    pub roi_zoom: [Option<RoiZoom>; 4],
    /// ROI position per ROI index.
    pub roi_position: [Option<RoiPosition>; 4],
    /// Video output assignment, index 0 = HDMI OUT 3, 1 = HDMI OUT 4.
    pub output_assign: [Option<OutputAssign>; 2],
    /// Cross-point source assignment, index 0 = INPUT1.
    pub input_assign: [Option<InputAssign>; 8],
    /// Cross-point source by `VISRC` index 0–15.
    pub cross_point: [Option<Source>; 16],
    /// Input signal status for HDMI1–5 (extended query).
    pub input_signal: [Option<InputSignal>; 5],
    /// Current scene memory.
    pub memory: Option<MemorySlot>,
    /// Last loaded scene memory (`DTH:0A0003`).
    pub last_memory: Option<MemorySlot>,
    /// Scene-memory names.
    pub names: MemoryNames,
    /// Auto switching.
    pub auto_switching: Option<OnOff>,
    /// Auto-switching input scan order.
    pub input_scan: Option<InputScan>,
    /// Auto mixing.
    pub auto_mixing: Option<OnOff>,
    /// Input audio level per [`AudioInput::index`].
    pub audio_input_level: [Option<AudioLevel>; 7],
    /// Input mute per [`AudioInput::index`].
    pub audio_input_mute: [Option<OnOff>; 7],
    /// Input solo per [`AudioInput::index`].
    pub audio_input_solo: [Option<OnOff>; 7],
    /// Output audio level per [`AudioBus::index`].
    pub audio_output_level: [Option<AudioLevel>; 4],
    /// Output mute per [`AudioBus::index`].
    pub audio_output_mute: [Option<OnOff>; 4],
    /// Audio output assignment as `(port token, bus)` pairs.
    pub audio_output_assign: Vec<(&'static str, AudioBusAssign)>,
    /// HDCP.
    pub hdcp: Option<OnOff>,
    /// Test pattern.
    pub test_pattern: Option<TestPattern>,
    /// Test tone.
    pub test_tone: Option<TestTone>,
    /// Busy state from `QBSY` (extended).
    pub busy: Option<bool>,
}

impl V14kState {
    /// Reset every field (used on reconnect).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Apply ROI mode locally because `ROISW` is acknowledged but never echoed.
    pub fn set_roi_mode_optimistic(&mut self, state: OnOff) {
        self.roi_mode = Some(state);
    }

    /// Apply one reply segment to the cache.
    pub fn apply(&mut self, data: &Data<'_>) -> StateUpdate {
        match data.prefix() {
            "VER" => match parse_ver(data) {
                Some((product, version)) => {
                    self.model = Some(String::from(product));
                    self.version = Some(String::from(version));
                    StateUpdate::Version
                }
                None => StateUpdate::Ignored,
            },
            "PGM" => match parse_cross_point(data) {
                Some((source, input)) => {
                    self.pgm = Some(source);
                    if input.is_some() {
                        self.pgm_input = input;
                    }
                    StateUpdate::Field("pgm")
                }
                None => StateUpdate::Ignored,
            },
            "PST" => match parse_cross_point(data) {
                Some((source, input)) => {
                    self.pst = Some(source);
                    if input.is_some() {
                        self.pst_input = input;
                    }
                    StateUpdate::Field("pst")
                }
                None => StateUpdate::Ignored,
            },
            "TLY" => match parse_tly(data) {
                Some(tally) => {
                    self.tally = tally;
                    StateUpdate::Tally
                }
                None => StateUpdate::Ignored,
            },
            "VFL" => match data.param_u16(0) {
                Some(level) if level <= 4095 => {
                    self.video_fader = Some(level);
                    StateUpdate::Field("video_fader")
                }
                _ => StateUpdate::Ignored,
            },
            "ATG" => store_on_off!(self, auto_transition, 0, "auto_transition", data),
            "FTB" => match data.param(0).and_then(|t| OutputFadeState::parse(t).ok()) {
                Some(state) => {
                    self.output_fade = Some(state);
                    StateUpdate::Field("output_fade")
                }
                None => StateUpdate::Ignored,
            },
            "TRS" => match data.param(0).and_then(|t| TransitionKind::parse(t).ok()) {
                Some(kind) => {
                    self.transition_kind = Some(kind);
                    StateUpdate::Field("transition_kind")
                }
                None => StateUpdate::Ignored,
            },
            "TIM" => match parse_tim(data) {
                Some((target, tenths)) => {
                    self.transition_time[usize::from(target.index())] = Some(tenths);
                    StateUpdate::Field("transition_time")
                }
                None => StateUpdate::Ignored,
            },
            "PPS" => store_on_off!(self, pinp_pgm, 1, "pinp_pgm", data),
            "PPW" => store_on_off!(self, pinp_pvw, 1, "pinp_pvw", data),
            "DSK" => store_on_off!(self, dsk_pgm, 1, "dsk_pgm", data),
            "DVW" => store_on_off!(self, dsk_pvw, 1, "dsk_pvw", data),
            "SPS" => store_on_off!(self, split, 1, "split", data),
            "ROISW" => store_on_off!(self, roi_mode, 0, "roi_mode", data),
            "ASW" => store_on_off!(self, auto_switching, 0, "auto_switching", data),
            "ATM" => store_on_off!(self, auto_mixing, 0, "auto_mixing", data),
            "DSS" => match data.param(1).and_then(|t| Source::parse(t).ok()) {
                Some(source) => {
                    self.dsk_source = Some(source);
                    StateUpdate::Field("dsk_source")
                }
                None => StateUpdate::Ignored,
            },
            "KYL" => match data.param_u8(1) {
                Some(level) => {
                    self.dsk_level = Some(level);
                    StateUpdate::Field("dsk_level")
                }
                None => StateUpdate::Ignored,
            },
            "KYG" => match data.param_u8(1) {
                Some(gain) => {
                    self.dsk_gain = Some(gain);
                    StateUpdate::Field("dsk_gain")
                }
                None => StateUpdate::Ignored,
            },
            "PIP" => match (data.param_i16(1), data.param_i16(2)) {
                (Some(h), Some(v)) => match PinpPosition::new(h, v) {
                    Ok(position) => {
                        self.pinp_position = Some(position);
                        StateUpdate::Field("pinp_position")
                    }
                    Err(_) => StateUpdate::Ignored,
                },
                _ => StateUpdate::Ignored,
            },
            "SPT" => match (data.param_i16(1), data.param_i16(2), data.param_i16(3)) {
                (Some(pgm), Some(pst), Some(center)) => {
                    match SplitPosition::new(pgm, pst, center) {
                        Ok(position) => {
                            self.split_position = Some(position);
                            StateUpdate::Field("split_position")
                        }
                        Err(_) => StateUpdate::Ignored,
                    }
                }
                _ => StateUpdate::Ignored,
            },
            "ROIZM" => {
                let Some(index) = roi_index(data.param(0)) else {
                    return StateUpdate::Ignored;
                };
                match data.param_u16(1).and_then(|zoom| RoiZoom::new(zoom).ok()) {
                    Some(zoom) => {
                        self.roi_zoom[usize::from(index)] = Some(zoom);
                        StateUpdate::Field("roi_zoom")
                    }
                    None => StateUpdate::Ignored,
                }
            }
            "ROIPT" => {
                let Some(index) = roi_index(data.param(0)) else {
                    return StateUpdate::Ignored;
                };
                match (data.param_i16(1), data.param_i16(2)) {
                    (Some(h), Some(v)) => match RoiPosition::new(h, v) {
                        Ok(position) => {
                            self.roi_position[usize::from(index)] = Some(position);
                            StateUpdate::Field("roi_position")
                        }
                        Err(_) => StateUpdate::Ignored,
                    },
                    _ => StateUpdate::Ignored,
                }
            }
            "VOS" => match parse_vos(data) {
                Some((port, assign)) => {
                    self.output_assign[usize::from(port.index())] = Some(assign);
                    StateUpdate::Field("output_assign")
                }
                None => StateUpdate::Ignored,
            },
            "VIS" => {
                let Some(channel) = data
                    .param(0)
                    .and_then(|token| token.strip_prefix("INPUT"))
                    .and_then(|n| n.parse::<u8>().ok())
                    .and_then(|n| InputChannel::new(n).ok())
                else {
                    return StateUpdate::Ignored;
                };
                match data
                    .param(1)
                    .and_then(|token| InputAssign::parse(token).ok())
                {
                    Some(assign) => {
                        self.input_assign[usize::from(channel.index())] = Some(assign);
                        StateUpdate::Field("input_assign")
                    }
                    None => StateUpdate::Ignored,
                }
            }
            "VISRC" => {
                let Some(index) = data.param_u8(0) else {
                    return StateUpdate::Ignored;
                };
                match data.param(1).and_then(|token| Source::parse(token).ok()) {
                    Some(source) if usize::from(index) < self.cross_point.len() => {
                        self.cross_point[usize::from(index)] = Some(source);
                        StateUpdate::Field("cross_point")
                    }
                    _ => StateUpdate::Ignored,
                }
            }
            "VIST" => {
                let Some(index) = data
                    .param(0)
                    .and_then(|token| token.strip_prefix("HDMI"))
                    .and_then(|n| n.parse::<u8>().ok())
                    .filter(|n| (1..=5).contains(n))
                else {
                    return StateUpdate::Ignored;
                };
                match data
                    .param(1)
                    .and_then(|token| InputSignal::parse(token).ok())
                {
                    Some(signal) => {
                        self.input_signal[usize::from(index - 1)] = Some(signal);
                        StateUpdate::Field("input_signal")
                    }
                    None => StateUpdate::Ignored,
                }
            }
            "MEM" => match parse_memory(data) {
                Some(slot) => {
                    self.memory = Some(slot);
                    StateUpdate::Field("memory")
                }
                None => StateUpdate::Ignored,
            },
            "INSC" => match data.param(0).and_then(|token| InputScan::parse(token).ok()) {
                Some(order) => {
                    self.input_scan = Some(order);
                    StateUpdate::Field("input_scan")
                }
                None => StateUpdate::Ignored,
            },
            "IAL" => {
                let Some(index) = audio_input_index(data.param(0)) else {
                    return StateUpdate::Ignored;
                };
                match data
                    .param(1)
                    .and_then(|token| AudioLevel::parse(token).ok())
                {
                    Some(level) => {
                        self.audio_input_level[index] = Some(level);
                        StateUpdate::Field("audio_input_level")
                    }
                    None => StateUpdate::Ignored,
                }
            }
            "OAL" => {
                let Some(index) = audio_bus_index(data.param(0)) else {
                    return StateUpdate::Ignored;
                };
                match data
                    .param(1)
                    .and_then(|token| AudioLevel::parse(token).ok())
                {
                    Some(level) => {
                        self.audio_output_level[usize::from(index)] = Some(level);
                        StateUpdate::Field("audio_output_level")
                    }
                    None => StateUpdate::Ignored,
                }
            }
            "IAM" => {
                let Some(index) = audio_input_index(data.param(0)) else {
                    return StateUpdate::Ignored;
                };
                match data.param_on_off(1) {
                    Some(value) => {
                        self.audio_input_mute[index] = Some(value);
                        StateUpdate::Field("audio_input_mute")
                    }
                    None => StateUpdate::Ignored,
                }
            }
            "OAM" => {
                let Some(index) = audio_bus_index(data.param(0)) else {
                    return StateUpdate::Ignored;
                };
                match data.param_on_off(1) {
                    Some(value) => {
                        self.audio_output_mute[usize::from(index)] = Some(value);
                        StateUpdate::Field("audio_output_mute")
                    }
                    None => StateUpdate::Ignored,
                }
            }
            "IAS" => {
                let Some(index) = audio_input_index(data.param(0)) else {
                    return StateUpdate::Ignored;
                };
                match data.param_on_off(1) {
                    Some(value) => {
                        self.audio_input_solo[index] = Some(value);
                        StateUpdate::Field("audio_input_solo")
                    }
                    None => StateUpdate::Ignored,
                }
            }
            "AOS" => {
                let Some(port) = data.param(0) else {
                    return StateUpdate::Ignored;
                };
                match data
                    .param(1)
                    .and_then(|token| AudioBusAssign::parse(token).ok())
                {
                    Some(assign) => {
                        record_audio_assign(&mut self.audio_output_assign, port, assign);
                        StateUpdate::Field("audio_output_assign")
                    }
                    None => StateUpdate::Ignored,
                }
            }
            "HCP" => store_on_off!(self, hdcp, 0, "hdcp", data),
            "TPT" => match data
                .param(0)
                .and_then(|token| TestPattern::parse(token).ok())
            {
                Some(pattern) => {
                    self.test_pattern = Some(pattern);
                    StateUpdate::Field("test_pattern")
                }
                None => StateUpdate::Ignored,
            },
            "TTN" => match data.param(0).and_then(|token| TestTone::parse(token).ok()) {
                Some(tone) => {
                    self.test_tone = Some(tone);
                    StateUpdate::Field("test_tone")
                }
                None => StateUpdate::Ignored,
            },
            "BSY" => {
                let busy = data.param(0).map(|token| token == "1" || token == "ON");
                match busy {
                    Some(busy) => {
                        self.busy = Some(busy);
                        StateUpdate::Field("busy")
                    }
                    None => StateUpdate::Ignored,
                }
            }
            "DTH" => self.apply_dth(data),
            _ => StateUpdate::Ignored,
        }
    }

    fn apply_dth(&mut self, data: &Data<'_>) -> StateUpdate {
        if let Some((index, state)) = parse_tally_push(data) {
            self.tally[usize::from(index)] = state;
            return StateUpdate::Tally;
        }
        if let Some((slot, ch, byte)) = parse_memory_name(data) {
            self.names.set_char(slot, ch, byte);
            return StateUpdate::MemoryName { slot, ch, byte };
        }
        if let Some(reply) = parse_dth(data) {
            if reply.address == LAST_MEMORY {
                if let Some(value) = reply.values.first() {
                    // The device reports 0-based slots; `0xFF` and 9+ mean none.
                    if let Ok(slot) = MemorySlot::new(value.wrapping_add(1)) {
                        self.last_memory = Some(slot);
                        return StateUpdate::LastMemory;
                    }
                }
            }
        }
        StateUpdate::Ignored
    }
}

fn roi_index(token: Option<&str>) -> Option<u8> {
    let roi = Roi::parse(token?).ok()?;
    Some(roi.index())
}

fn audio_input_index(token: Option<&str>) -> Option<usize> {
    let input = AudioInput::parse(token?).ok()?;
    Some(usize::from(input.index()))
}

fn audio_bus_index(token: Option<&str>) -> Option<u8> {
    AudioBus::parse(token?).ok().map(AudioBus::index)
}

fn record_audio_assign(
    slots: &mut Vec<(&'static str, AudioBusAssign)>,
    port: &str,
    assign: AudioBusAssign,
) {
    let token = match port {
        "HDMI1" => "HDMI1",
        "HDMI2" => "HDMI2",
        "HDMI3" => "HDMI3",
        "HDMI4" => "HDMI4",
        "HDMI5" => "HDMI5",
        "XLR1" => "XLR1",
        "USB" => "USB",
        "PHONES" => "PHONES",
        _ => return,
    };
    if let Some(entry) = slots.iter_mut().find(|(name, _)| *name == token) {
        entry.1 = assign;
    } else {
        slots.push((token, assign));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::v14k::parse::{parse_line, Segment};

    fn apply(state: &mut V14kState, line: &str) -> StateUpdate {
        let segments = parse_line(line);
        match segments[0] {
            Segment::Data(data) => state.apply(&data),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn applies_cross_point_and_version() {
        let mut state = V14kState::default();
        assert_eq!(apply(&mut state, "VER:V-1-4K,1.04;"), StateUpdate::Version);
        assert_eq!(state.model.as_deref(), Some("V-1-4K"));
        assert_eq!(state.version.as_deref(), Some("1.04"));

        assert_eq!(
            apply(&mut state, "PGM:HDMI1,INPUT2;"),
            StateUpdate::Field("pgm")
        );
        assert_eq!(state.pgm, Some(Source::Hdmi1));
        assert_eq!(state.pgm_input, Some(InputChannel::new(2).unwrap()));
    }

    #[test]
    fn applies_tally_and_push() {
        let mut state = V14kState::default();
        assert_eq!(
            apply(&mut state, "TLY:1,0,2,3,0,0,0,0,0,0,0,0,0,0,0;"),
            StateUpdate::Tally
        );
        assert_eq!(state.tally[0], TallyState::Program);
        assert_eq!(state.tally[1], TallyState::Off);
        assert_eq!(state.tally[2], TallyState::Preview);

        assert_eq!(apply(&mut state, "DTH:0C0103,03;"), StateUpdate::Tally);
        assert_eq!(state.tally[3], TallyState::Both);
    }

    #[test]
    fn applies_indexed_and_param_one_fields() {
        let mut state = V14kState::default();
        assert_eq!(
            apply(&mut state, "PPS:PinP1,ON;"),
            StateUpdate::Field("pinp_pgm")
        );
        assert_eq!(state.pinp_pgm, Some(OnOff::On));
        assert_eq!(
            apply(&mut state, "ROISW:OFF;"),
            StateUpdate::Field("roi_mode")
        );
        assert_eq!(state.roi_mode, Some(OnOff::Off));
        assert_eq!(
            apply(&mut state, "TIM:OUTPUTFADE,10;"),
            StateUpdate::Field("transition_time")
        );
        assert_eq!(state.transition_time[3], Some(10));
        assert_eq!(
            apply(&mut state, "KYL:DSK1,200;"),
            StateUpdate::Field("dsk_level")
        );
        assert_eq!(state.dsk_level, Some(200));
    }

    #[test]
    fn applies_positions() {
        let mut state = V14kState::default();
        assert_eq!(
            apply(&mut state, "PIP:PinP1,-100,250;"),
            StateUpdate::Field("pinp_position")
        );
        assert_eq!(
            state.pinp_position,
            Some(PinpPosition::new(-100, 250).unwrap())
        );
        assert_eq!(
            apply(&mut state, "SPT:SPLIT1,-10,20,30;"),
            StateUpdate::Field("split_position")
        );
        assert_eq!(
            state.split_position,
            Some(SplitPosition::new(-10, 20, 30).unwrap())
        );
        assert_eq!(
            apply(&mut state, "ROIPT:ROI4,-1920,1080;"),
            StateUpdate::Field("roi_position")
        );
        assert_eq!(
            state.roi_position[3],
            Some(RoiPosition::new(-1920, 1080).unwrap())
        );
        assert_eq!(
            apply(&mut state, "ROIZM:ROI1,1500;"),
            StateUpdate::Field("roi_zoom")
        );
        assert_eq!(state.roi_zoom[0], Some(RoiZoom::new(1500).unwrap()));
    }

    #[test]
    fn applies_output_assignment() {
        let mut state = V14kState::default();
        assert_eq!(
            apply(&mut state, "VOS:HDMI4,INPUT7;"),
            StateUpdate::Field("output_assign")
        );
        assert_eq!(
            state.output_assign[1],
            Some(OutputAssign::Input(InputChannel::new(7).unwrap()))
        );
    }

    #[test]
    fn applies_memory_names() {
        let mut state = V14kState::default();
        assert_eq!(
            apply(&mut state, "DTH:600000,43;"),
            StateUpdate::MemoryName {
                slot: 0,
                ch: 0,
                byte: b'C'
            }
        );
        apply(&mut state, "DTH:600001,41;");
        apply(&mut state, "DTH:600002,4D;");
        assert_eq!(state.names.get(MemorySlot::new(1).unwrap()), "CAM");
    }

    #[test]
    fn applies_last_memory() {
        let mut state = V14kState::default();
        assert_eq!(apply(&mut state, "DTH:0A0003,02;"), StateUpdate::LastMemory);
        assert_eq!(state.last_memory.unwrap().number(), 3);
    }

    #[test]
    fn ignores_unknown_and_malformed() {
        let mut state = V14kState::default();
        assert_eq!(apply(&mut state, "ZZZ:1;"), StateUpdate::Ignored);
        assert_eq!(apply(&mut state, "TLY:1,2;"), StateUpdate::Ignored);
        assert_eq!(apply(&mut state, "PIP:PinP1,999,0;"), StateUpdate::Ignored);
        assert_eq!(apply(&mut state, "VFL:5000;"), StateUpdate::Ignored);
    }

    #[test]
    fn audio_levels_and_mutes() {
        let mut state = V14kState::default();
        assert_eq!(
            apply(&mut state, "IAL:XLR1,-50;"),
            StateUpdate::Field("audio_input_level")
        );
        assert_eq!(
            state.audio_input_level[0],
            Some(AudioLevel::from_tenths(-50).unwrap())
        );
        assert_eq!(
            apply(&mut state, "OAL:MAIN,-INF;"),
            StateUpdate::Field("audio_output_level")
        );
        assert_eq!(state.audio_output_level[0], Some(AudioLevel::NEG_INF));
        assert_eq!(
            apply(&mut state, "IAM:USB,ON;"),
            StateUpdate::Field("audio_input_mute")
        );
        assert_eq!(state.audio_input_mute[1], Some(OnOff::On));
    }

    #[test]
    fn optimistic_roi_mode() {
        let mut state = V14kState::default();
        state.set_roi_mode_optimistic(OnOff::On);
        assert_eq!(state.roi_mode, Some(OnOff::On));
    }
}
