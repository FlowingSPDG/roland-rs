//! Typed V-1-4K command builders and wire encoding.
//!
//! Every command is `CODE[:arg[,arg...]];` in ASCII. [`V14kCommand::encode_line`]
//! appends the `LF` the LAN transport expects; [`V14kCommand::write_body`]
//! writes the body without a trailing newline and allocates nothing, which is
//! useful when the caller owns the transport buffer.

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use crate::devices::v14k::address::TALLY_AUTO_SEND;
use crate::devices::v14k::types::{
    AudioBus, AudioBusAssign, AudioDelay, AudioInput, AudioLevel, AudioPort, Camera, CameraPreset,
    DskLevel, FocusDirection, InputAssign, InputChannel, InputScan, MemorySlot, OnOff,
    OutputAssign, OutputPort, Pan, PinpPosition, PtSpeed, Roi, RoiPosition, RoiZoom, Source,
    SplitPosition, StillDelete, StillSource, StillTarget, TestPattern, TestTone, Tilt,
    TransitionKind, TransitionTarget, TransitionTime, VideoFaderLevel, ZoomDirection,
};
use crate::{Address, RolandError};

/// A single command argument.
///
/// Tokens that embed an index (`INPUT3`, `ROI2`, `CAMERA1`, `MEMORY8`,
/// `PRESET12`) are kept as small integers so that encoding needs no allocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arg {
    /// Literal token.
    Str(&'static str),
    /// Decimal integer.
    Int(i32),
    /// Audio level in 0.1 dB; `-801` is encoded as `-INF`.
    Level(i16),
    /// `INPUT<n>`.
    Input(u8),
    /// `ROI<n>`.
    Roi(u8),
    /// `CAMERA<n>`.
    Camera(u8),
    /// `MEMORY<n>`.
    Memory(u8),
    /// `PRESET<n>`.
    Preset(u8),
}

impl Arg {
    /// Write the argument token.
    pub fn write<W: fmt::Write>(self, w: &mut W) -> fmt::Result {
        match self {
            Self::Str(token) => w.write_str(token),
            Self::Int(value) => write!(w, "{value}"),
            Self::Level(tenths) => {
                if tenths == AudioLevel::NEG_INF.as_i16() {
                    w.write_str("-INF")
                } else {
                    write!(w, "{tenths}")
                }
            }
            Self::Input(n) => write!(w, "INPUT{n}"),
            Self::Roi(n) => write!(w, "ROI{n}"),
            Self::Camera(n) => write!(w, "CAMERA{n}"),
            Self::Memory(n) => write!(w, "MEMORY{n}"),
            Self::Preset(n) => write!(w, "PRESET{n}"),
        }
    }
}

/// A V-1-4K control command.
///
/// Build commands through the helper functions in this module rather than
/// constructing variants directly; the helpers enforce the documented argument
/// ranges through their typed parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum V14kCommand {
    /// Command without arguments (`CUT;`, `TLY;`, `VER;`).
    Simple(&'static str),
    /// Command with up to four arguments (`SPT:SPLIT1,1,2,3;`).
    Args {
        /// Command code.
        code: &'static str,
        /// Arguments in wire order.
        args: [Arg; 4],
        /// Number of valid entries in `args`.
        len: u8,
    },
    /// SysEx text write (`DTH:aaaaaa,vv;`).
    Dth {
        /// 3-byte address.
        address: Address,
        /// Value byte.
        value: u8,
    },
    /// SysEx text read (`RQH:aaaaaa,ssssss;`).
    Rqh {
        /// 3-byte address.
        address: Address,
        /// Byte count.
        size: u32,
    },
    /// Line sent verbatim followed by `LF` only (the login password).
    Plain(String),
    /// Escape hatch for hardware probing: the code is sent with `;` + `LF`.
    Raw(&'static str),
}

impl V14kCommand {
    /// Command code as used for response matching (`RQH`, `QPGM`, `DTH`, …).
    pub fn code(&self) -> &'static str {
        match self {
            Self::Simple(code) | Self::Args { code, .. } | Self::Raw(code) => code,
            Self::Dth { .. } => "DTH",
            Self::Rqh { .. } => "RQH",
            // The password has no code; it is never matched against a reply.
            Self::Plain(_) => "",
        }
    }

    /// `true` when the command expects a value reply rather than `ACK;`.
    pub fn is_query(&self) -> bool {
        self.expected_prefix().is_some()
    }

    /// Response prefix this command expects, or `None` for a plain `ACK;`.
    ///
    /// `Q<CODE>` answers with `<CODE>`; `RQH` answers with `DTH`. `QHDCP`
    /// answers with `HCP`. Commands outside the table below fall back to `ACK`
    /// expectation, which only affects error attribution, never the parse.
    pub fn expected_prefix(&self) -> Option<&'static str> {
        let prefix = match self.code() {
            "RQH" => "DTH",
            "TLY" => "TLY",
            "VER" => "VER",
            "QPGM" => "PGM",
            "QPST" => "PST",
            "QVFL" => "VFL",
            "QATG" => "ATG",
            "QTRS" => "TRS",
            "QTIM" => "TIM",
            "QFTB" => "FTB",
            "QPPS" => "PPS",
            "QPPW" => "PPW",
            "QDSK" => "DSK",
            "QDVW" => "DVW",
            "QDSS" => "DSS",
            "QKYL" => "KYL",
            "QKYG" => "KYG",
            "QSPS" => "SPS",
            "QSPT" => "SPT",
            "QPIP" => "PIP",
            "QROISW" => "ROISW",
            "QROIZM" => "ROIZM",
            "QROIPT" => "ROIPT",
            "QVOS" => "VOS",
            "QVISC" | "QVISRC" => "VISRC",
            "QVIS" => "VIS",
            "QVIST" => "VIST",
            "QMEM" => "MEM",
            "QASW" => "ASW",
            "QATM" => "ATM",
            "QIAL" => "IAL",
            "QIAM" => "IAM",
            "QIAS" => "IAS",
            "QHPF" => "HPF",
            "QGATE" => "GATE",
            "QADT" => "ADT",
            "QOAL" => "OAL",
            "QOAM" => "OAM",
            "QAOS" => "AOS",
            "QHDCP" => "HCP",
            "QTPT" => "TPT",
            "QTTN" => "TTN",
            "QCAMPTS" => "CAMPTS",
            "QCAMAFC" => "CAMAFC",
            "QCAMAEP" => "CAMAEP",
            "QCAMPR" => "CAMPR",
            "QBSY" => "BSY",
            "MTRLV" => "MTRLV",
            "MTRCH" => "MTRCH",
            "GRLV" => "GRLV",
            "GRCH" => "GRCH",
            "AMLV" => "AMLV",
            "AMCH" => "AMCH",
            "SPLV" => "SPLV",
            "SPCH" => "SPCH",
            // These two answer with the `Q` still attached.
            "AUXLV" => "QAUXLV",
            "AUXCH" => "QAUXCH",
            _ => return None,
        };
        Some(prefix)
    }

    /// Write the command body without the trailing `LF`.
    pub fn write_body<W: fmt::Write>(&self, w: &mut W) -> fmt::Result {
        match self {
            Self::Simple(code) => {
                w.write_str(code)?;
                w.write_char(';')
            }
            Self::Args { code, args, len } => {
                w.write_str(code)?;
                w.write_char(':')?;
                for (index, arg) in args.iter().take(usize::from(*len)).enumerate() {
                    if index > 0 {
                        w.write_char(',')?;
                    }
                    arg.write(w)?;
                }
                w.write_char(';')
            }
            Self::Dth { address, value } => {
                w.write_str("DTH:")?;
                address.write_hex(w)?;
                w.write_char(',')?;
                write_hex_byte(w, *value)?;
                w.write_char(';')
            }
            Self::Rqh { address, size } => {
                w.write_str("RQH:")?;
                address.write_hex(w)?;
                w.write_char(',')?;
                write!(w, "{size:06X}")?;
                w.write_char(';')
            }
            Self::Plain(text) => w.write_str(text),
            Self::Raw(text) => w.write_str(text),
        }
    }

    /// Encode the body as a `String` (no trailing `LF`).
    pub fn encode_body(&self) -> String {
        let mut out = String::new();
        // Writing to a String cannot fail.
        let _ = self.write_body(&mut out);
        out
    }

    /// Encode the wire line: body plus the trailing `LF` used on LAN.
    pub fn encode_line(&self) -> String {
        let mut out = self.encode_body();
        out.push('\n');
        out
    }

    /// Encode the wire bytes (ASCII + `LF`).
    pub fn encode_bytes(&self) -> Vec<u8> {
        self.encode_line().into_bytes()
    }

    /// Encode the body into `buf`, returning the number of bytes written.
    ///
    /// Returns `Err(Error::QueueFull)`-style failures as `usize::MAX` sentinel?
    /// No — the caller supplies a buffer large enough for the largest command
    /// (48 bytes); this returns `None` when it does not fit.
    pub fn write_body_bytes(&self, buf: &mut [u8]) -> Option<usize> {
        struct BufSink<'a> {
            buf: &'a mut [u8],
            len: usize,
        }
        impl fmt::Write for BufSink<'_> {
            fn write_str(&mut self, s: &str) -> fmt::Result {
                let end = self.len.checked_add(s.len()).ok_or(fmt::Error)?;
                if end > self.buf.len() {
                    return Err(fmt::Error);
                }
                self.buf[self.len..end].copy_from_slice(s.as_bytes());
                self.len = end;
                Ok(())
            }
        }
        let mut sink = BufSink { buf, len: 0 };
        self.write_body(&mut sink).ok().map(|()| sink.len)
    }
}

impl fmt::Display for V14kCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write_body(f)
    }
}

fn write_hex_byte<W: fmt::Write>(w: &mut W, byte: u8) -> fmt::Result {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let high = HEX[usize::from(byte >> 4)];
    let low = HEX[usize::from(byte & 0x0F)];
    w.write_char(char::from(high))?;
    w.write_char(char::from(low))
}

fn simple(code: &'static str) -> V14kCommand {
    V14kCommand::Simple(code)
}

fn args1(code: &'static str, a: Arg) -> V14kCommand {
    V14kCommand::Args {
        code,
        args: [a, Arg::Int(0), Arg::Int(0), Arg::Int(0)],
        len: 1,
    }
}

fn args2(code: &'static str, a: Arg, b: Arg) -> V14kCommand {
    V14kCommand::Args {
        code,
        args: [a, b, Arg::Int(0), Arg::Int(0)],
        len: 2,
    }
}

fn args3(code: &'static str, a: Arg, b: Arg, c: Arg) -> V14kCommand {
    V14kCommand::Args {
        code,
        args: [a, b, c, Arg::Int(0)],
        len: 3,
    }
}

fn args4(code: &'static str, a: Arg, b: Arg, c: Arg, d: Arg) -> V14kCommand {
    V14kCommand::Args {
        code,
        args: [a, b, c, d],
        len: 4,
    }
}

fn str_arg(token: &'static str) -> Arg {
    Arg::Str(token)
}

// ---------------------------------------------------------------------------
// Video: cross-points and transitions
// ---------------------------------------------------------------------------

/// Select the PGM/A source (`PGM:<source>;`).
pub fn pgm(source: Source) -> V14kCommand {
    args1("PGM", str_arg(source.as_str()))
}

/// Select the PST/B source (`PST:<source>;`).
pub fn pst(source: Source) -> V14kCommand {
    args1("PST", str_arg(source.as_str()))
}

/// Query the PGM source (`QPGM;`).
pub fn qpgm() -> V14kCommand {
    simple("QPGM")
}

/// Query the PST source (`QPST;`).
pub fn qpst() -> V14kCommand {
    simple("QPST")
}

/// CUT transition (`CUT;`).
pub fn cut() -> V14kCommand {
    simple("CUT")
}

/// CUT to a specific source (`CUT:<source>;`).
pub fn cut_to(source: Source) -> V14kCommand {
    args1("CUT", str_arg(source.as_str()))
}

/// AUTO transition (`ATO;`).
pub fn auto() -> V14kCommand {
    simple("ATO")
}

/// AUTO transition to a specific source using the configured time
/// (`ATO:<source>;`).
pub fn auto_to(source: Source) -> V14kCommand {
    args1("ATO", str_arg(source.as_str()))
}

/// AUTO transition to a specific source with an explicit time
/// (`ATO:<source>,<tenths>;`).
pub fn auto_to_timed(source: Source, time: TransitionTime) -> V14kCommand {
    args2(
        "ATO",
        str_arg(source.as_str()),
        Arg::Int(i32::from(time.as_u8())),
    )
}

/// Set the video fader level (`VFL:<0-4095>;`).
pub fn video_fader(level: VideoFaderLevel) -> V14kCommand {
    args1("VFL", Arg::Int(i32::from(level.as_u16())))
}

/// Query the video fader level (`QVFL;`).
pub fn qvideo_fader() -> V14kCommand {
    simple("QVFL")
}

/// Select the transition effect (`TRS:MIX;` / `TRS:WIPE;`).
pub fn transition_kind(kind: TransitionKind) -> V14kCommand {
    args1("TRS", str_arg(kind.as_str()))
}

/// Query the transition effect (`QTRS;`).
pub fn qtransition_kind() -> V14kCommand {
    simple("QTRS")
}

/// Set a transition time (`TIM:<target>,<tenths>;`).
pub fn transition_time(target: TransitionTarget, time: TransitionTime) -> V14kCommand {
    args2(
        "TIM",
        str_arg(target.as_str()),
        Arg::Int(i32::from(time.as_u8())),
    )
}

/// Query a transition time (`QTIM:<target>;`).
pub fn qtransition_time(target: TransitionTarget) -> V14kCommand {
    args1("QTIM", str_arg(target.as_str()))
}

/// Toggle the output fade / FTB (`FTB;`).
pub fn output_fade_toggle() -> V14kCommand {
    simple("FTB")
}

/// Set the output fade / FTB state (`FTB:ON;` / `FTB:OFF;`).
pub fn output_fade(state: OnOff) -> V14kCommand {
    args1("FTB", str_arg(state.as_str()))
}

/// Query the output fade state (`QFTB;`).
pub fn qoutput_fade() -> V14kCommand {
    simple("QFTB")
}

/// Query whether an AUTO transition is running (`QATG;`).
pub fn qauto_transition() -> V14kCommand {
    simple("QATG")
}

/// Assign a source to a cross-point channel (`VIS:<input>,<source>;`).
pub fn input_assign(channel: InputChannel, assign: InputAssign) -> V14kCommand {
    args2(
        "VIS",
        Arg::Input(channel.number()),
        str_arg(assign.as_str()),
    )
}

/// Query the source assigned to a cross-point channel (`QVIS:<input>;`).
pub fn qinput_assign(channel: InputChannel) -> V14kCommand {
    args1("QVIS", Arg::Input(channel.number()))
}

/// Query the source of a cross-point index 0–15 (`QVISRC:<0-15>;`).
///
/// Index mapping is the same as the `VISRC` reply: 0–4 = HDMI1–5,
/// 5–6 = STILL1–2, 7–14 = INPUT1–8, 15 = BLACK.
pub fn qvisrc(index: u8) -> Result<V14kCommand, RolandError> {
    if index > 15 {
        return Err(RolandError::OutOfRange);
    }
    Ok(args1("QVISRC", Arg::Int(i32::from(index))))
}

/// Query the signal status of an HDMI input (`QVIST:<source>;`, extended).
pub fn qinput_signal(source: Source) -> V14kCommand {
    args1("QVIST", str_arg(source.as_str()))
}

/// Assign a bus to a video output (`VOS:<port>,<assign>;`).
pub fn output_assign(port: OutputPort, assign: OutputAssign) -> V14kCommand {
    let assign = match assign {
        OutputAssign::Pgm => str_arg("PGM"),
        OutputAssign::Pvw => str_arg("PVW"),
        OutputAssign::Input(channel) => Arg::Input(channel.number()),
    };
    args2("VOS", str_arg(port.as_str()), assign)
}

/// Query a video output assignment (`QVOS:<port>;`).
pub fn qoutput_assign(port: OutputPort) -> V14kCommand {
    args1("QVOS", str_arg(port.as_str()))
}

// ---------------------------------------------------------------------------
// PinP / DSK / SPLIT / ROI
// ---------------------------------------------------------------------------

/// Toggle PinP on the PGM bus (`PPS:PinP1;`).
pub fn pinp_pgm_toggle() -> V14kCommand {
    args1("PPS", str_arg("PinP1"))
}

/// Set PinP on the PGM bus (`PPS:PinP1,ON;`).
pub fn pinp_pgm(state: OnOff) -> V14kCommand {
    args2("PPS", str_arg("PinP1"), str_arg(state.as_str()))
}

/// Query PinP on the PGM bus (`QPPS:PinP1;`, answer uses `params[1]`).
pub fn qpinp_pgm() -> V14kCommand {
    args1("QPPS", str_arg("PinP1"))
}

/// Toggle PinP on the PVW bus (`PPW:PinP1;`).
pub fn pinp_pvw_toggle() -> V14kCommand {
    args1("PPW", str_arg("PinP1"))
}

/// Set PinP on the PVW bus (`PPW:PinP1,ON;`).
pub fn pinp_pvw(state: OnOff) -> V14kCommand {
    args2("PPW", str_arg("PinP1"), str_arg(state.as_str()))
}

/// Query PinP on the PVW bus (`QPPW:PinP1;`).
pub fn qpinp_pvw() -> V14kCommand {
    args1("QPPW", str_arg("PinP1"))
}

/// Set the PinP inset position (`PIP:PinP1,<h>,<v>;`).
pub fn pinp_position(position: PinpPosition) -> V14kCommand {
    args3(
        "PIP",
        str_arg("PinP1"),
        Arg::Int(i32::from(position.h)),
        Arg::Int(i32::from(position.v)),
    )
}

/// Query the PinP inset position (`QPIP:PinP1;`, extended).
pub fn qpinp_position() -> V14kCommand {
    args1("QPIP", str_arg("PinP1"))
}

/// Toggle DSK on the PGM bus (`DSK:DSK1;`).
pub fn dsk_pgm_toggle() -> V14kCommand {
    args1("DSK", str_arg("DSK1"))
}

/// Set DSK on the PGM bus (`DSK:DSK1,ON;`).
pub fn dsk_pgm(state: OnOff) -> V14kCommand {
    args2("DSK", str_arg("DSK1"), str_arg(state.as_str()))
}

/// Query DSK on the PGM bus (`QDSK:DSK1;`, answer uses `params[1]`).
pub fn qdsk_pgm() -> V14kCommand {
    args1("QDSK", str_arg("DSK1"))
}

/// Toggle DSK preview (`DVW:DSK1;`).
pub fn dsk_pvw_toggle() -> V14kCommand {
    args1("DVW", str_arg("DSK1"))
}

/// Set DSK preview (`DVW:DSK1,ON;`).
pub fn dsk_pvw(state: OnOff) -> V14kCommand {
    args2("DVW", str_arg("DSK1"), str_arg(state.as_str()))
}

/// Query DSK preview (`QDVW:DSK1;`).
pub fn qdsk_pvw() -> V14kCommand {
    args1("QDVW", str_arg("DSK1"))
}

/// Set the DSK fill source (`DSS:DSK1,<source>;`).
pub fn dsk_source(source: Source) -> V14kCommand {
    args2("DSS", str_arg("DSK1"), str_arg(source.as_str()))
}

/// Query the DSK fill source (`QDSS:DSK1;`).
pub fn qdsk_source() -> V14kCommand {
    args1("QDSS", str_arg("DSK1"))
}

/// Set the DSK key level (`KYL:DSK1,<0-255>;`).
pub fn dsk_level(level: DskLevel) -> V14kCommand {
    args2("KYL", str_arg("DSK1"), Arg::Int(i32::from(level.as_u8())))
}

/// Query the DSK key level (`QKYL:DSK1;`, extended).
pub fn qdsk_level() -> V14kCommand {
    args1("QKYL", str_arg("DSK1"))
}

/// Set the DSK key gain (`KYG:DSK1,<0-255>;`).
pub fn dsk_gain(gain: DskLevel) -> V14kCommand {
    args2("KYG", str_arg("DSK1"), Arg::Int(i32::from(gain.as_u8())))
}

/// Query the DSK key gain (`QKYG:DSK1;`, extended).
pub fn qdsk_gain() -> V14kCommand {
    args1("QKYG", str_arg("DSK1"))
}

/// Toggle SPLIT (`SPS:SPLIT1;`).
pub fn split_toggle() -> V14kCommand {
    args1("SPS", str_arg("SPLIT1"))
}

/// Set SPLIT (`SPS:SPLIT1,ON;`).
pub fn split(state: OnOff) -> V14kCommand {
    args2("SPS", str_arg("SPLIT1"), str_arg(state.as_str()))
}

/// Query SPLIT (`QSPS:SPLIT1;`).
pub fn qsplit() -> V14kCommand {
    args1("QSPS", str_arg("SPLIT1"))
}

/// Set the SPLIT composition positions (`SPT:SPLIT1,<pgm>,<pst>,<center>;`).
pub fn split_position(position: SplitPosition) -> V14kCommand {
    args4(
        "SPT",
        str_arg("SPLIT1"),
        Arg::Int(i32::from(position.pgm)),
        Arg::Int(i32::from(position.pst)),
        Arg::Int(i32::from(position.center)),
    )
}

/// Query the SPLIT composition positions (`QSPT:SPLIT1;`, extended).
pub fn qsplit_position() -> V14kCommand {
    args1("QSPT", str_arg("SPLIT1"))
}

/// Set ROI mode (`ROISW:ON;`). The device acknowledges but does not report the
/// new state, so callers should apply it optimistically.
pub fn roi_mode(state: OnOff) -> V14kCommand {
    args1("ROISW", str_arg(state.as_str()))
}

/// Query ROI mode (`QROISW;`).
pub fn qroi_mode() -> V14kCommand {
    simple("QROISW")
}

/// Set an ROI zoom (`ROIZM:<roi>,<1000-4000>;`).
pub fn roi_zoom(roi: Roi, zoom: RoiZoom) -> V14kCommand {
    args2(
        "ROIZM",
        Arg::Roi(roi.number()),
        Arg::Int(i32::from(zoom.as_u16())),
    )
}

/// Query an ROI zoom (`QROIZM:<roi>;`, extended).
pub fn qroi_zoom(roi: Roi) -> V14kCommand {
    args1("QROIZM", Arg::Roi(roi.number()))
}

/// Set an ROI position (`ROIPT:<roi>,<h>,<v>;`).
pub fn roi_position(roi: Roi, position: RoiPosition) -> V14kCommand {
    args3(
        "ROIPT",
        Arg::Roi(roi.number()),
        Arg::Int(i32::from(position.h)),
        Arg::Int(i32::from(position.v)),
    )
}

/// Query an ROI position (`QROIPT:<roi>;`, extended).
pub fn qroi_position(roi: Roi) -> V14kCommand {
    args1("QROIPT", Arg::Roi(roi.number()))
}

// ---------------------------------------------------------------------------
// Audio
// ---------------------------------------------------------------------------

/// Set an input audio level (`IAL:<input>,<level>;`).
pub fn audio_input_level(input: AudioInput, level: AudioLevel) -> V14kCommand {
    args2("IAL", str_arg(input.as_str()), Arg::Level(level.as_i16()))
}

/// Query an input audio level (`QIAL:<input>;`, extended).
pub fn qaudio_input_level(input: AudioInput) -> V14kCommand {
    args1("QIAL", str_arg(input.as_str()))
}

/// Set input mute (`IAM:<input>,<state>;`).
pub fn audio_input_mute(input: AudioInput, state: OnOff) -> V14kCommand {
    args2("IAM", str_arg(input.as_str()), str_arg(state.as_str()))
}

/// Toggle input mute (`IAM:<input>;`).
pub fn audio_input_mute_toggle(input: AudioInput) -> V14kCommand {
    args1("IAM", str_arg(input.as_str()))
}

/// Query input mute (`QIAM:<input>;`, extended).
pub fn qaudio_input_mute(input: AudioInput) -> V14kCommand {
    args1("QIAM", str_arg(input.as_str()))
}

/// Set input solo (`IAS:<input>,<state>;`).
pub fn audio_input_solo(input: AudioInput, state: OnOff) -> V14kCommand {
    args2("IAS", str_arg(input.as_str()), str_arg(state.as_str()))
}

/// Toggle input solo (`IAS:<input>;`).
pub fn audio_input_solo_toggle(input: AudioInput) -> V14kCommand {
    args1("IAS", str_arg(input.as_str()))
}

/// Query input solo (`QIAS:<input>;`, extended).
pub fn qaudio_input_solo(input: AudioInput) -> V14kCommand {
    args1("QIAS", str_arg(input.as_str()))
}

/// Set the input high-pass filter (`HPF:<input>,<state>;`).
pub fn audio_input_hpf(input: AudioInput, state: OnOff) -> V14kCommand {
    args2("HPF", str_arg(input.as_str()), str_arg(state.as_str()))
}

/// Query the input high-pass filter (`QHPF:<input>;`, extended).
pub fn qaudio_input_hpf(input: AudioInput) -> V14kCommand {
    args1("QHPF", str_arg(input.as_str()))
}

/// Set the input gate (`GATE:<input>,<state>;`).
pub fn audio_input_gate(input: AudioInput, state: OnOff) -> V14kCommand {
    args2("GATE", str_arg(input.as_str()), str_arg(state.as_str()))
}

/// Query the input gate (`QGATE:<input>;`, extended).
pub fn qaudio_input_gate(input: AudioInput) -> V14kCommand {
    args1("QGATE", str_arg(input.as_str()))
}

/// Set the input audio delay (`ADT:<input>,<0-5000>;`).
pub fn audio_input_delay(input: AudioInput, delay: AudioDelay) -> V14kCommand {
    args2(
        "ADT",
        str_arg(input.as_str()),
        Arg::Int(i32::from(delay.as_u16())),
    )
}

/// Query the input audio delay (`QADT:<input>;`, extended).
pub fn qaudio_input_delay(input: AudioInput) -> V14kCommand {
    args1("QADT", str_arg(input.as_str()))
}

/// Set an output audio level (`OAL:<bus>,<level>;`).
pub fn audio_output_level(bus: AudioBus, level: AudioLevel) -> V14kCommand {
    args2("OAL", str_arg(bus.as_str()), Arg::Level(level.as_i16()))
}

/// Query an output audio level (`QOAL:<bus>;`, extended).
pub fn qaudio_output_level(bus: AudioBus) -> V14kCommand {
    args1("QOAL", str_arg(bus.as_str()))
}

/// Set output mute (`OAM:<bus>,<state>;`).
pub fn audio_output_mute(bus: AudioBus, state: OnOff) -> V14kCommand {
    args2("OAM", str_arg(bus.as_str()), str_arg(state.as_str()))
}

/// Query output mute (`QOAM:<bus>;`, extended).
pub fn qaudio_output_mute(bus: AudioBus) -> V14kCommand {
    args1("QOAM", str_arg(bus.as_str()))
}

/// Assign a bus to an audio output connector (`AOS:<port>,<assign>;`).
pub fn audio_output_assign(port: AudioPort, assign: AudioBusAssign) -> V14kCommand {
    args2("AOS", str_arg(port.as_str()), str_arg(assign.as_str()))
}

/// Query an audio output assignment (`QAOS:<port>;`, extended).
pub fn qaudio_output_assign(port: AudioPort) -> V14kCommand {
    args1("QAOS", str_arg(port.as_str()))
}

/// Toggle auto mixing (`ATM;`).
pub fn auto_mixing_toggle() -> V14kCommand {
    simple("ATM")
}

/// Set auto mixing (`ATM:ON;`).
pub fn auto_mixing(state: OnOff) -> V14kCommand {
    args1("ATM", str_arg(state.as_str()))
}

/// Query auto mixing (`QATM;`).
pub fn qauto_mixing() -> V14kCommand {
    simple("QATM")
}

// ---------------------------------------------------------------------------
// Scene memory and auto switching
// ---------------------------------------------------------------------------

/// Recall a scene memory (`MEM:<memory>;`).
pub fn load_memory(slot: MemorySlot) -> V14kCommand {
    args1("MEM", Arg::Memory(slot.number()))
}

/// Query the current scene memory (`QMEM;`).
pub fn qmemory() -> V14kCommand {
    simple("QMEM")
}

/// Toggle auto switching (`ASW;`).
pub fn auto_switching_toggle() -> V14kCommand {
    simple("ASW")
}

/// Set auto switching (`ASW:ON;`).
pub fn auto_switching(state: OnOff) -> V14kCommand {
    args1("ASW", str_arg(state.as_str()))
}

/// Query auto switching (`QASW;`).
pub fn qauto_switching() -> V14kCommand {
    simple("QASW")
}

/// Set the auto-switching input scan order (`INSC:<order>;`).
pub fn input_scan(order: InputScan) -> V14kCommand {
    args1("INSC", str_arg(order.as_str()))
}

// ---------------------------------------------------------------------------
// PTZ cameras
// ---------------------------------------------------------------------------

/// Drive pan/tilt (`CAMPT:<camera>,<pan>,<tilt>;`).
pub fn camera_pan_tilt(camera: Camera, pan: Pan, tilt: Tilt) -> V14kCommand {
    args3(
        "CAMPT",
        Arg::Camera(camera.number()),
        str_arg(pan.as_str()),
        str_arg(tilt.as_str()),
    )
}

/// Set pan/tilt speed (`CAMPTS:<camera>,<1-24>;`).
pub fn camera_pt_speed(camera: Camera, speed: PtSpeed) -> V14kCommand {
    args2(
        "CAMPTS",
        Arg::Camera(camera.number()),
        Arg::Int(i32::from(speed.as_u8())),
    )
}

/// Query pan/tilt speed (`QCAMPTS:<camera>;`, extended).
pub fn qcamera_pt_speed(camera: Camera) -> V14kCommand {
    args1("QCAMPTS", Arg::Camera(camera.number()))
}

/// Drive zoom (`CAMZM:<camera>,<zoom>;`).
pub fn camera_zoom(camera: Camera, direction: ZoomDirection) -> V14kCommand {
    args2(
        "CAMZM",
        Arg::Camera(camera.number()),
        str_arg(direction.as_str()),
    )
}

/// Reset zoom (`CAMZMR:<camera>;`).
pub fn camera_zoom_reset(camera: Camera) -> V14kCommand {
    args1("CAMZMR", Arg::Camera(camera.number()))
}

/// Drive focus (`CAMFC:<camera>,<focus>;`).
pub fn camera_focus(camera: Camera, direction: FocusDirection) -> V14kCommand {
    args2(
        "CAMFC",
        Arg::Camera(camera.number()),
        str_arg(direction.as_str()),
    )
}

/// Set auto focus (`CAMAFC:<camera>,<state>;`).
pub fn camera_auto_focus(camera: Camera, state: OnOff) -> V14kCommand {
    args2(
        "CAMAFC",
        Arg::Camera(camera.number()),
        str_arg(state.as_str()),
    )
}

/// Query auto focus (`QCAMAFC:<camera>;`, extended).
pub fn qcamera_auto_focus(camera: Camera) -> V14kCommand {
    args1("QCAMAFC", Arg::Camera(camera.number()))
}

/// Set auto exposure (`CAMAEP:<camera>,<state>;`).
pub fn camera_auto_exposure(camera: Camera, state: OnOff) -> V14kCommand {
    args2(
        "CAMAEP",
        Arg::Camera(camera.number()),
        str_arg(state.as_str()),
    )
}

/// Query auto exposure (`QCAMAEP:<camera>;`, extended).
pub fn qcamera_auto_exposure(camera: Camera) -> V14kCommand {
    args1("QCAMAEP", Arg::Camera(camera.number()))
}

/// Recall a camera preset (`CAMPR:<camera>,PRESET<n>;`).
pub fn camera_preset(camera: Camera, preset: CameraPreset) -> V14kCommand {
    args2(
        "CAMPR",
        Arg::Camera(camera.number()),
        Arg::Preset(preset.number()),
    )
}

/// Query a camera preset (`QCAMPR:<camera>;`, extended).
pub fn qcamera_preset(camera: Camera) -> V14kCommand {
    args1("QCAMPR", Arg::Camera(camera.number()))
}

// ---------------------------------------------------------------------------
// System
// ---------------------------------------------------------------------------

/// Set HDCP (`HDCP:ON;`).
pub fn hdcp(state: OnOff) -> V14kCommand {
    args1("HDCP", str_arg(state.as_str()))
}

/// Query HDCP (`QHDCP;`, extended; answer prefix is `HCP`).
pub fn qhdcp() -> V14kCommand {
    simple("QHDCP")
}

/// Set the test pattern (`TPT:COLORBAR;`).
pub fn test_pattern(pattern: TestPattern) -> V14kCommand {
    args1("TPT", str_arg(pattern.as_str()))
}

/// Query the test pattern (`QTPT;`, extended).
pub fn qtest_pattern() -> V14kCommand {
    simple("QTPT")
}

/// Set the test tone (`TTN:0dB;`).
pub fn test_tone(tone: TestTone) -> V14kCommand {
    args1("TTN", str_arg(tone.as_str()))
}

/// Query the test tone (`QTTN;`, extended).
pub fn qtest_tone() -> V14kCommand {
    simple("QTTN")
}

/// Query the tally / cross-point lamp states (`TLY;`).
pub fn tally() -> V14kCommand {
    simple("TLY")
}

/// Query product and firmware version (`VER;`).
pub fn ver() -> V14kCommand {
    simple("VER")
}

/// Query the busy state (`QBSY;`, extended).
pub fn qbusy() -> V14kCommand {
    simple("QBSY")
}

/// Query the device status (`ACS;`). Not supported on every firmware; do not
/// block a command queue on it.
pub fn acs() -> V14kCommand {
    simple("ACS")
}

/// SysEx text write (`DTH:<address>,<value>;`).
pub fn dth(address: Address, value: u8) -> V14kCommand {
    V14kCommand::Dth { address, value }
}

/// SysEx text read (`RQH:<address>,<size>;`).
pub fn rqh(address: Address, size: u32) -> V14kCommand {
    V14kCommand::Rqh { address, size }
}

/// Enable unsolicited tally pushes (`DTH:0C0100,01;`).
pub fn tally_auto_send_on() -> V14kCommand {
    dth(TALLY_AUTO_SEND, 1)
}

/// The 64 `RQH` requests that read every scene-memory name character.
///
/// The device answers with `DTH:60MMCC,<hex>;` one character at a time.
pub fn memory_name_requests() -> Vec<V14kCommand> {
    let mut out = Vec::with_capacity(64);
    for slot in 0..8u8 {
        for ch in 0..8u8 {
            out.push(rqh(
                crate::devices::v14k::address::memory_name_address(slot, ch),
                1,
            ));
        }
    }
    out
}

/// Still-capture sequence: source, destination, trigger.
///
/// The device needs [`CAPTURE_SETTLE_MS`](super::CAPTURE_SETTLE_MS) after the
/// trigger before the next command is accepted.
pub fn capture_still(source: StillSource, target: StillTarget) -> [V14kCommand; 3] {
    [
        dth(
            crate::devices::v14k::address::STILL_CAPTURE_SOURCE,
            source.code(),
        ),
        dth(
            crate::devices::v14k::address::STILL_CAPTURE_TARGET,
            target.code(),
        ),
        dth(crate::devices::v14k::address::STILL_CAPTURE_TRIGGER, 1),
    ]
}

/// Still-delete sequence: target selector, trigger.
pub fn delete_still(target: StillDelete) -> [V14kCommand; 2] {
    [
        dth(
            crate::devices::v14k::address::STILL_DELETE_TARGET,
            target.code(),
        ),
        dth(crate::devices::v14k::address::STILL_DELETE_TRIGGER, 1),
    ]
}

// ---------------------------------------------------------------------------
// Meters, Graphics Presenter, panel emulation and SysEx-only settings.
//
// These are documented in the official manuals but are not used by the
// Companion module. See `docs/v14k-hidden-features.md`.
// ---------------------------------------------------------------------------

use crate::devices::v14k::address;
use crate::devices::v14k::types::{
    FaderBase, MeterSource, PanelOperation, WipeDirection, WipeType,
};

/// Panel button indices for `panel_button_press` / `panel_button_release`.
pub mod panel_button {
    /// PGM/A cross-point 1–8.
    pub const PGM_A_1: u8 = 0x00;
    pub const PGM_A_8: u8 = 0x07;
    /// PST/B cross-point 1–8.
    pub const PST_B_1: u8 = 0x08;
    pub const PST_B_8: u8 = 0x0F;
    /// Assignable pad bank select.
    pub const PAD_SELECT: u8 = 0x10;
    /// Assignable pad 1–8.
    pub const PAD_1: u8 = 0x11;
    pub const PAD_8: u8 = 0x18;
    pub const TRANSITION: u8 = 0x19;
    pub const CUT: u8 = 0x1A;
    pub const AUTO: u8 = 0x1B;
    pub const PINP_KEY: u8 = 0x1C;
    pub const SPLIT: u8 = 0x1D;
    /// CONTROL 1 knob press.
    pub const CONTROL_1: u8 = 0x1E;
    /// CONTROL 2 knob press.
    pub const CONTROL_2: u8 = 0x1F;
    pub const CAPTURE_IMAGE: u8 = 0x20;
    pub const DSK_PVW: u8 = 0x21;
    pub const DSK_PGM: u8 = 0x22;
    pub const MENU: u8 = 0x23;
    pub const ENTER: u8 = 0x24;
    pub const OUTPUT_FADE: u8 = 0x25;
    pub const MAX: u8 = 0x25;
}

/// Internal switch indices for `internal_switch` (`0B 04 xx`).
pub mod internal_switch {
    /// PGM/A 1–8.
    pub const PGM_A_1: u8 = 0x00;
    /// PST/B 1–8.
    pub const PST_B_1: u8 = 0x08;
    /// Panel pads 1–8.
    pub const PAD_1: u8 = 0x18;
    /// Pad bank A-1 through D-8 (32 pads).
    pub const PAD_A_1: u8 = 0x20;
    pub const PAD_D_8: u8 = 0x3F;
}

/// Query a meter bus (`MTRLV:PFL;`). Answers with 22 dB values.
pub fn meter_levels(source: MeterSource) -> V14kCommand {
    args1("MTRLV", str_arg(source.as_str()))
}

/// Query a meter channel name (`MTRCH:0..=21;`).
pub fn meter_channel(index: u8) -> Result<V14kCommand, RolandError> {
    if index > 21 {
        return Err(RolandError::OutOfRange);
    }
    Ok(args1("MTRCH", Arg::Int(i32::from(index))))
}

/// Query compressor gain-reduction levels (`GRLV;`, 10 channels).
pub fn compressor_gain_levels() -> V14kCommand {
    simple("GRLV")
}

/// Query a compressor gain-reduction channel name (`GRCH:0..=9;`).
///
/// The device documents no `ACK;` for this reply.
pub fn compressor_gain_channel(index: u8) -> Result<V14kCommand, RolandError> {
    if index > 9 {
        return Err(RolandError::OutOfRange);
    }
    Ok(args1("GRCH", Arg::Int(i32::from(index))))
}

/// Query auto-mixing levels (`AMLV;`, 7 channels).
pub fn automix_levels() -> V14kCommand {
    simple("AMLV")
}

/// Query an auto-mixing channel name (`AMCH:0..=6;`).
pub fn automix_channel(index: u8) -> Result<V14kCommand, RolandError> {
    if index > 6 {
        return Err(RolandError::OutOfRange);
    }
    Ok(args1("AMCH", Arg::Int(i32::from(index))))
}

/// Query signal/peak levels (`SPLV;`, 11 channels).
pub fn signal_peak_levels() -> V14kCommand {
    simple("SPLV")
}

/// Query a signal/peak channel name (`SPCH:0..=10;`).
pub fn signal_peak_channel(index: u8) -> Result<V14kCommand, RolandError> {
    if index > 10 {
        return Err(RolandError::OutOfRange);
    }
    Ok(args1("SPCH", Arg::Int(i32::from(index))))
}

/// Query AUX send levels (`AUXLV:AUX1;` / `AUXLV:AUX2;`, 14 channels).
///
/// The reply prefix keeps the `Q` (`QAUXLV:`); [`V14kCommand::expected_prefix`]
/// accounts for that.
pub fn aux_levels(bus: AudioBus) -> Result<V14kCommand, RolandError> {
    let token = match bus {
        AudioBus::Aux1 => "AUX1",
        AudioBus::Aux2 => "AUX2",
        _ => return Err(RolandError::OutOfRange),
    };
    Ok(args1("AUXLV", str_arg(token)))
}

/// Query an AUX send channel name (`AUXCH:0..=13;`).
pub fn aux_channel(index: u8) -> Result<V14kCommand, RolandError> {
    if index > 13 {
        return Err(RolandError::OutOfRange);
    }
    Ok(args1("AUXCH", Arg::Int(i32::from(index))))
}

/// Advance the Graphics Presenter content (`GPNC;`). Write only.
pub fn graphics_next_content() -> V14kCommand {
    simple("GPNC")
}

/// Select a Graphics Presenter content (`GPSC:CONTENT1..124;`). Write only.
pub fn graphics_select_content(content: u16) -> Result<V14kCommand, RolandError> {
    if !(1..=124).contains(&content) {
        return Err(RolandError::OutOfRange);
    }
    Ok(args1("GPSC", Arg::Int(i32::from(content))))
}

/// Hide the Graphics Presenter foreground (`GPHF;`). Write only.
pub fn graphics_hide_front() -> V14kCommand {
    simple("GPHF")
}

/// Hide the Graphics Presenter background (`GPHB;`). Write only.
pub fn graphics_hide_back() -> V14kCommand {
    simple("GPHB")
}

/// Toggle Graphics Presenter on air (`GPOA;`). Write only; the state cannot be
/// read back.
pub fn graphics_on_air_toggle() -> V14kCommand {
    simple("GPOA")
}

/// Press a panel button (`DTH:0B00xx,01;`).
///
/// The value stays set until [`panel_button_release`] is sent. Use the indices
/// in [`panel_button`].
pub fn panel_button_press(button: u8) -> Result<V14kCommand, RolandError> {
    if button > panel_button::MAX {
        return Err(RolandError::OutOfRange);
    }
    Ok(dth(address::panel_button_address(button), 1))
}

/// Release a panel button (`DTH:0B00xx,00;`).
pub fn panel_button_release(button: u8) -> Result<V14kCommand, RolandError> {
    if button > panel_button::MAX {
        return Err(RolandError::OutOfRange);
    }
    Ok(dth(address::panel_button_address(button), 0))
}

/// Set an internal switch (`DTH:0B04xx,<0|1>;`).
///
/// This reaches the 32 pads of banks A–D without changing the panel page.
pub fn internal_switch(index: u8, on: bool) -> Result<V14kCommand, RolandError> {
    if index > internal_switch::PAD_D_8 {
        return Err(RolandError::OutOfRange);
    }
    Ok(dth(address::internal_switch_address(index), u8::from(on)))
}

/// Set the video fader base position (`00 12 04`).
pub fn fader_base(base: FaderBase) -> V14kCommand {
    dth(address::FADER_BASE, base.as_u8())
}

/// Set the panel cross-point layout (`02 01 05`).
pub fn panel_operation(operation: PanelOperation) -> V14kCommand {
    dth(address::PANEL_OPERATION, operation.as_u8())
}

/// Set the wipe pattern (`00 0B 02`).
pub fn wipe_type(kind: WipeType) -> V14kCommand {
    dth(address::WIPE_TYPE, kind.as_u8())
}

/// Set the wipe direction (`00 0B 04`).
pub fn wipe_direction(direction: WipeDirection) -> V14kCommand {
    dth(address::WIPE_DIRECTION, direction.as_u8())
}

/// Lock or unlock one panel control (`02 02 xx`), index `0`–`0x25`.
pub fn panel_lock(index: u8, on: bool) -> Result<V14kCommand, RolandError> {
    if index > panel_button::MAX {
        return Err(RolandError::OutOfRange);
    }
    Ok(dth(address::panel_lock_address(index), u8::from(on)))
}

/// Save the current state into a scene memory (`0A 00 01`). Destructive.
pub fn memory_save(slot: MemorySlot) -> V14kCommand {
    dth(address::MEMORY_SAVE_TRIGGER, slot.number())
}

/// Initialize a scene memory (`0A 00 02`). Destructive.
pub fn memory_initialize(slot: MemorySlot) -> V14kCommand {
    dth(address::MEMORY_INIT_TRIGGER, slot.number())
}

/// Set the memory fade time (`02 03 03`, 0.0–0.5 s).
pub fn memory_fade_time(tenths: u8) -> Result<V14kCommand, RolandError> {
    if tenths > 5 {
        return Err(RolandError::OutOfRange);
    }
    Ok(dth(address::MEMORY_FADE_TIME, tenths))
}

/// Enable or disable memory protect (`02 03 02`).
pub fn memory_protect(on: bool) -> V14kCommand {
    dth(address::MEMORY_PROTECT, u8::from(on))
}

#[cfg(test)]
mod hidden_tests {
    use super::*;
    use crate::devices::v14k::types::{AudioBus, FaderBase, MemorySlot, MeterSource};

    #[test]
    fn meter_commands_and_prefixes() {
        assert_eq!(meter_levels(MeterSource::Pfl).encode_line(), "MTRLV:PFL;\n");
        assert_eq!(meter_channel(21).unwrap().encode_line(), "MTRCH:21;\n");
        assert!(meter_channel(22).is_err());
        assert_eq!(compressor_gain_levels().encode_line(), "GRLV;\n");
        assert_eq!(signal_peak_channel(10).unwrap().encode_line(), "SPCH:10;\n");
        assert_eq!(
            aux_levels(AudioBus::Aux2).unwrap().encode_line(),
            "AUXLV:AUX2;\n"
        );
        assert!(aux_levels(AudioBus::Main).is_err());
    }

    #[test]
    fn aux_queries_expect_the_q_prefixed_reply() {
        assert_eq!(
            aux_levels(AudioBus::Aux1).unwrap().expected_prefix(),
            Some("QAUXLV")
        );
        assert_eq!(aux_channel(0).unwrap().expected_prefix(), Some("QAUXCH"));
        assert_eq!(
            meter_levels(MeterSource::Afl).expected_prefix(),
            Some("MTRLV")
        );
        assert_eq!(
            compressor_gain_channel(0).unwrap().expected_prefix(),
            Some("GRCH")
        );
        assert!(meter_levels(MeterSource::Pfl).is_query());
    }

    #[test]
    fn graphics_presenter_commands() {
        assert_eq!(graphics_next_content().encode_line(), "GPNC;\n");
        assert_eq!(
            graphics_select_content(124).unwrap().encode_line(),
            "GPSC:124;\n"
        );
        assert!(graphics_select_content(125).is_err());
        assert!(graphics_select_content(0).is_err());
        assert_eq!(graphics_on_air_toggle().encode_line(), "GPOA;\n");
    }

    #[test]
    fn panel_and_internal_switch_addresses() {
        assert_eq!(
            panel_button_press(panel_button::PGM_A_1)
                .unwrap()
                .encode_line(),
            "DTH:0B0000,01;\n"
        );
        assert_eq!(
            panel_button_release(panel_button::CONTROL_1)
                .unwrap()
                .encode_line(),
            "DTH:0B001E,00;\n"
        );
        assert!(panel_button_press(0x26).is_err());
        assert_eq!(
            internal_switch(internal_switch::PAD_D_8, true)
                .unwrap()
                .encode_line(),
            "DTH:0B043F,01;\n"
        );
    }

    #[test]
    fn sys_ex_only_settings() {
        assert_eq!(
            fader_base(FaderBase::Lower).encode_line(),
            "DTH:001204,01;\n"
        );
        assert_eq!(wipe_type(WipeType::Box).encode_line(), "DTH:000B02,08;\n");
        assert_eq!(
            wipe_direction(WipeDirection::RoundTrip).encode_line(),
            "DTH:000B04,02;\n"
        );
        assert_eq!(
            panel_lock(panel_button::MENU, true).unwrap().encode_line(),
            "DTH:020223,01;\n"
        );
        assert_eq!(
            memory_save(MemorySlot::new(3).unwrap()).encode_line(),
            "DTH:0A0001,03;\n"
        );
        assert_eq!(
            memory_fade_time(5).unwrap().encode_line(),
            "DTH:020303,05;\n"
        );
        assert!(memory_fade_time(6).is_err());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::v14k::types::*;

    #[test]
    fn simple_commands_encode_with_lf() {
        assert_eq!(cut().encode_line(), "CUT;\n");
        assert_eq!(cut().encode_body(), "CUT;");
        assert_eq!(auto().encode_line(), "ATO;\n");
        assert_eq!(tally().encode_line(), "TLY;\n");
        assert_eq!(ver().encode_line(), "VER;\n");
    }

    #[test]
    fn source_selection_encodes_tokens() {
        assert_eq!(pgm(Source::Hdmi1).encode_line(), "PGM:HDMI1;\n");
        assert_eq!(pst(Source::Still2).encode_line(), "PST:STILL2;\n");
        assert_eq!(pgm(Source::Input8).encode_line(), "PGM:INPUT8;\n");
        assert_eq!(cut_to(Source::Hdmi4).encode_line(), "CUT:HDMI4;\n");
    }

    #[test]
    fn auto_with_time_uses_tenths() {
        assert_eq!(auto_to(Source::Hdmi2).encode_line(), "ATO:HDMI2;\n");
        assert_eq!(
            auto_to_timed(Source::Hdmi2, TransitionTime::new(15).unwrap()).encode_line(),
            "ATO:HDMI2,15;\n"
        );
    }

    #[test]
    fn fader_and_transition_times() {
        assert_eq!(
            video_fader(VideoFaderLevel::new(0).unwrap()).encode_line(),
            "VFL:0;\n"
        );
        assert_eq!(
            video_fader(VideoFaderLevel::new(4095).unwrap()).encode_line(),
            "VFL:4095;\n"
        );
        assert_eq!(
            transition_time(
                TransitionTarget::OutputFade,
                TransitionTime::new(10).unwrap()
            )
            .encode_line(),
            "TIM:OUTPUTFADE,10;\n"
        );
        assert_eq!(
            qtransition_time(TransitionTarget::Dsk1).encode_line(),
            "QTIM:DSK1;\n"
        );
    }

    #[test]
    fn pinp_dsk_split_positions() {
        assert_eq!(pinp_pgm_toggle().encode_line(), "PPS:PinP1;\n");
        assert_eq!(pinp_pgm(OnOff::On).encode_line(), "PPS:PinP1,ON;\n");
        assert_eq!(
            pinp_position(PinpPosition::new(-100, 250).unwrap()).encode_line(),
            "PIP:PinP1,-100,250;\n"
        );
        assert_eq!(
            dsk_level(DskLevel::new(128)).encode_line(),
            "KYL:DSK1,128;\n"
        );
        assert_eq!(
            split_position(SplitPosition::new(-10, 20, 30).unwrap()).encode_line(),
            "SPT:SPLIT1,-10,20,30;\n"
        );
    }

    #[test]
    fn roi_commands() {
        assert_eq!(roi_mode(OnOff::On).encode_line(), "ROISW:ON;\n");
        assert_eq!(
            roi_zoom(Roi::ROI2, RoiZoom::new(1500).unwrap()).encode_line(),
            "ROIZM:ROI2,1500;\n"
        );
        assert_eq!(
            roi_position(Roi::ROI4, RoiPosition::new(-1920, 1080).unwrap()).encode_line(),
            "ROIPT:ROI4,-1920,1080;\n"
        );
    }

    #[test]
    fn audio_levels_use_neg_inf_literal() {
        assert_eq!(
            audio_input_level(AudioInput::Xlr1, AudioLevel::neg_inf()).encode_line(),
            "IAL:XLR1,-INF;\n"
        );
        assert_eq!(
            audio_output_level(AudioBus::Main, AudioLevel::from_tenths(-50).unwrap()).encode_line(),
            "OAL:MAIN,-50;\n"
        );
        assert_eq!(
            audio_input_delay(AudioInput::Usb, AudioDelay::new(5000).unwrap()).encode_line(),
            "ADT:USB,5000;\n"
        );
        assert_eq!(
            audio_output_assign(AudioPort::Phones, AudioBusAssign::Monitor).encode_line(),
            "AOS:PHONES,MONITOR;\n"
        );
    }

    #[test]
    fn camera_commands() {
        assert_eq!(
            camera_pan_tilt(Camera::new(1).unwrap(), Pan::Left, Tilt::Up).encode_line(),
            "CAMPT:CAMERA1,LEFT,UP;\n"
        );
        assert_eq!(
            camera_preset(Camera::new(3).unwrap(), CameraPreset::new(100).unwrap()).encode_line(),
            "CAMPR:CAMERA3,PRESET100;\n"
        );
        assert_eq!(
            camera_pt_speed(Camera::new(2).unwrap(), PtSpeed::new(24).unwrap()).encode_line(),
            "CAMPTS:CAMERA2,24;\n"
        );
    }

    #[test]
    fn dth_and_rqh_use_hex() {
        assert_eq!(tally_auto_send_on().encode_line(), "DTH:0C0100,01;\n");
        assert_eq!(
            dth(Address::new(0x0A, 0x05, 0x02), 1).encode_line(),
            "DTH:0A0502,01;\n"
        );
        assert_eq!(
            rqh(Address::new(0x60, 0x00, 0x00), 1).encode_line(),
            "RQH:600000,000001;\n"
        );
    }

    #[test]
    fn memory_names_cover_64_requests() {
        let requests = memory_name_requests();
        assert_eq!(requests.len(), 64);
        assert_eq!(requests[0].encode_line(), "RQH:600000,000001;\n");
        assert_eq!(requests[63].encode_line(), "RQH:600707,000001;\n");
    }

    #[test]
    fn still_capture_sequence() {
        let sequence = capture_still(StillSource::Hdmi3, StillTarget::Still2);
        assert_eq!(sequence[0].encode_line(), "DTH:0A0500,02;\n");
        assert_eq!(sequence[1].encode_line(), "DTH:0A0501,01;\n");
        assert_eq!(sequence[2].encode_line(), "DTH:0A0502,01;\n");
        let delete = delete_still(StillDelete::All);
        assert_eq!(delete[0].encode_line(), "DTH:0A0505,7F;\n");
        assert_eq!(delete[1].encode_line(), "DTH:0A0503,01;\n");
    }

    #[test]
    fn query_expectations() {
        assert_eq!(qpgm().expected_prefix(), Some("PGM"));
        assert_eq!(qhdcp().expected_prefix(), Some("HCP"));
        assert_eq!(
            rqh(Address::new(0x60, 0, 0), 1).expected_prefix(),
            Some("DTH")
        );
        assert_eq!(cut().expected_prefix(), None);
        assert!(qpgm().is_query());
        assert!(!cut().is_query());
    }

    #[test]
    fn body_can_be_written_without_allocation() {
        let mut buf = [0u8; 32];
        let len = split_position(SplitPosition::new(1, 2, 3).unwrap())
            .write_body_bytes(&mut buf)
            .unwrap();
        assert_eq!(&buf[..len], b"SPT:SPLIT1,1,2,3;");
        let mut tiny = [0u8; 3];
        assert_eq!(cut().write_body_bytes(&mut tiny), None);
    }
}
