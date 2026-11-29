//! Value types for V-1-4K LAN control.
//!
//! The V-1-4K simple control protocol mostly uses string tokens (`HDMI1`,
//! `INPUT3`, `MIX`, `OUTPUTFADE`, …) instead of the numeric parameters used by
//! the V-60HD / V-160HD maps, so the types here carry their wire token.
//!
//! Ranges follow the official *LAN/RS-232 Basic Control Commands* (eng02)
//! "V-1-4K" column and were cross-checked against the
//! [Companion module](https://github.com/bitfocus/companion-module-roland-roland-v1-4k)
//! (MIT).

use alloc::string::String;
use core::fmt;

use crate::RolandError;

/// Declare a token enum with `as_str` / `parse` / `ALL`.
macro_rules! token_enum {
    ($(#[$meta:meta])* $vis:vis enum $name:ident { $($(#[$vmeta:meta])* $variant:ident => $token:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        $vis enum $name {
            $($(#[$vmeta])* $variant),+
        }

        impl $name {
            /// Wire token.
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $token),+
                }
            }

            /// Parse a wire token (case-sensitive; the device uses upper case).
            pub fn parse(token: &str) -> Result<Self, RolandError> {
                match token {
                    $($token => Ok(Self::$variant),)+
                    _ => Err(RolandError::InvalidValue),
                }
            }

            /// Every variant, in wire order.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
        }
    };
}

/// Video source / cross-point token (`HDMI1`–`HDMI5`, `STILL1`–`STILL2`,
/// `INPUT1`–`INPUT8`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    Hdmi1,
    Hdmi2,
    Hdmi3,
    Hdmi4,
    Hdmi5,
    Still1,
    Still2,
    Input1,
    Input2,
    Input3,
    Input4,
    Input5,
    Input6,
    Input7,
    Input8,
    /// Only valid for [`InputAssign`]; never a `PGM`/`PST` cross-point.
    Black,
}

impl Source {
    /// Wire token.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hdmi1 => "HDMI1",
            Self::Hdmi2 => "HDMI2",
            Self::Hdmi3 => "HDMI3",
            Self::Hdmi4 => "HDMI4",
            Self::Hdmi5 => "HDMI5",
            Self::Still1 => "STILL1",
            Self::Still2 => "STILL2",
            Self::Input1 => "INPUT1",
            Self::Input2 => "INPUT2",
            Self::Input3 => "INPUT3",
            Self::Input4 => "INPUT4",
            Self::Input5 => "INPUT5",
            Self::Input6 => "INPUT6",
            Self::Input7 => "INPUT7",
            Self::Input8 => "INPUT8",
            Self::Black => "BLACK",
        }
    }

    /// Parse a wire token (`BLACK` is accepted so `QVIS` replies round-trip).
    pub fn parse(token: &str) -> Result<Self, RolandError> {
        // The device occasionally reports the connector group without a
        // number (`HDMI`); treat it as HDMI IN 1 for round-tripping.
        let token = if token == "HDMI" { "HDMI1" } else { token };
        match token {
            "HDMI1" => Ok(Self::Hdmi1),
            "HDMI2" => Ok(Self::Hdmi2),
            "HDMI3" => Ok(Self::Hdmi3),
            "HDMI4" => Ok(Self::Hdmi4),
            "HDMI5" => Ok(Self::Hdmi5),
            "STILL1" => Ok(Self::Still1),
            "STILL2" => Ok(Self::Still2),
            "INPUT1" => Ok(Self::Input1),
            "INPUT2" => Ok(Self::Input2),
            "INPUT3" => Ok(Self::Input3),
            "INPUT4" => Ok(Self::Input4),
            "INPUT5" => Ok(Self::Input5),
            "INPUT6" => Ok(Self::Input6),
            "INPUT7" => Ok(Self::Input7),
            "INPUT8" => Ok(Self::Input8),
            "BLACK" => Ok(Self::Black),
            _ => Err(RolandError::InvalidValue),
        }
    }

    /// Physical inputs in cross-point order: HDMI1–5, STILL1–2, INPUT1–8.
    pub const ALL: &'static [Self] = &[
        Self::Hdmi1,
        Self::Hdmi2,
        Self::Hdmi3,
        Self::Hdmi4,
        Self::Hdmi5,
        Self::Still1,
        Self::Still2,
        Self::Input1,
        Self::Input2,
        Self::Input3,
        Self::Input4,
        Self::Input5,
        Self::Input6,
        Self::Input7,
        Self::Input8,
    ];

    /// Tally / `TLY` index 0–14 (`HDMI1`=0 … `INPUT8`=14).
    pub const fn tally_index(self) -> Option<u8> {
        match self {
            Self::Hdmi1 => Some(0),
            Self::Hdmi2 => Some(1),
            Self::Hdmi3 => Some(2),
            Self::Hdmi4 => Some(3),
            Self::Hdmi5 => Some(4),
            Self::Still1 => Some(5),
            Self::Still2 => Some(6),
            Self::Input1 => Some(7),
            Self::Input2 => Some(8),
            Self::Input3 => Some(9),
            Self::Input4 => Some(10),
            Self::Input5 => Some(11),
            Self::Input6 => Some(12),
            Self::Input7 => Some(13),
            Self::Input8 => Some(14),
            Self::Black => None,
        }
    }

    /// Inverse of [`Self::tally_index`].
    pub const fn from_tally_index(index: u8) -> Option<Self> {
        match index {
            0 => Some(Self::Hdmi1),
            1 => Some(Self::Hdmi2),
            2 => Some(Self::Hdmi3),
            3 => Some(Self::Hdmi4),
            4 => Some(Self::Hdmi5),
            5 => Some(Self::Still1),
            6 => Some(Self::Still2),
            7 => Some(Self::Input1),
            8 => Some(Self::Input2),
            9 => Some(Self::Input3),
            10 => Some(Self::Input4),
            11 => Some(Self::Input5),
            12 => Some(Self::Input6),
            13 => Some(Self::Input7),
            14 => Some(Self::Input8),
            _ => None,
        }
    }

    /// `INPUT1`–`INPUT8` as an index 0–7.
    pub const fn as_input_index(self) -> Option<u8> {
        match self {
            Self::Input1 => Some(0),
            Self::Input2 => Some(1),
            Self::Input3 => Some(2),
            Self::Input4 => Some(3),
            Self::Input5 => Some(4),
            Self::Input6 => Some(5),
            Self::Input7 => Some(6),
            Self::Input8 => Some(7),
            _ => None,
        }
    }
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Cross-point channel `INPUT1`–`INPUT8` (input assignment targets).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct InputChannel(u8);

impl InputChannel {
    /// `n` is 1-based (`1` = `INPUT1`).
    pub fn new(n: u8) -> Result<Self, RolandError> {
        if (1..=8).contains(&n) {
            Ok(Self(n))
        } else {
            Err(RolandError::OutOfRange)
        }
    }

    /// 1-based number.
    pub const fn number(self) -> u8 {
        self.0
    }

    /// Wire token (`INPUT1` … `INPUT8`).
    pub fn token(self) -> String {
        alloc::format!("INPUT{}", self.0)
    }

    /// Index 0–7.
    pub const fn index(self) -> u8 {
        self.0 - 1
    }

    pub const ALL: [Self; 8] = [
        Self(1),
        Self(2),
        Self(3),
        Self(4),
        Self(5),
        Self(6),
        Self(7),
        Self(8),
    ];
}

impl fmt::Display for InputChannel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "INPUT{}", self.0)
    }
}

/// Output connector for `VOS` / `QVOS`.
///
/// The V-1-4K only exposes video output assignment for HDMI OUT 3 and 4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OutputPort(u8);

impl OutputPort {
    /// HDMI OUT 3.
    pub const HDMI3: Self = Self(3);
    /// HDMI OUT 4.
    pub const HDMI4: Self = Self(4);

    /// `n` must be 3 or 4.
    pub fn new(n: u8) -> Result<Self, RolandError> {
        match n {
            3 => Ok(Self::HDMI3),
            4 => Ok(Self::HDMI4),
            _ => Err(RolandError::OutOfRange),
        }
    }

    /// Wire token (`HDMI3` / `HDMI4`).
    pub const fn as_str(self) -> &'static str {
        match self.0 {
            3 => "HDMI3",
            _ => "HDMI4",
        }
    }

    pub fn parse(token: &str) -> Result<Self, RolandError> {
        match token {
            "HDMI3" => Ok(Self::HDMI3),
            "HDMI4" => Ok(Self::HDMI4),
            _ => Err(RolandError::InvalidValue),
        }
    }

    /// Index 0–1.
    pub const fn index(self) -> u8 {
        self.0 - 3
    }

    pub const ALL: [Self; 2] = [Self::HDMI3, Self::HDMI4];
}

impl fmt::Display for OutputPort {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Video output assignment (`VOS:<port>,<assign>;`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OutputAssign {
    Pgm,
    Pvw,
    Input(InputChannel),
}

impl OutputAssign {
    pub fn parse(token: &str) -> Result<Self, RolandError> {
        match token {
            "PGM" => Ok(Self::Pgm),
            "PVW" => Ok(Self::Pvw),
            other => {
                let n = other
                    .strip_prefix("INPUT")
                    .and_then(|n| n.parse::<u8>().ok())
                    .ok_or(RolandError::InvalidValue)?;
                Ok(Self::Input(InputChannel::new(n)?))
            }
        }
    }

    /// Wire token.
    pub fn token(self) -> String {
        match self {
            Self::Pgm => String::from("PGM"),
            Self::Pvw => String::from("PVW"),
            Self::Input(ch) => ch.token(),
        }
    }
}

impl fmt::Display for OutputAssign {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.token())
    }
}

/// Input assignment source (`VIS:<input>,<source>;`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InputAssign {
    /// `HDMI` connector group (HDMI IN 1–5).
    Hdmi,
    Still1,
    Still2,
    Black,
    /// `N/A` — the input is unassigned.
    NotAvailable,
}

impl InputAssign {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hdmi => "HDMI",
            Self::Still1 => "STILL1",
            Self::Still2 => "STILL2",
            Self::Black => "BLACK",
            Self::NotAvailable => "N/A",
        }
    }

    pub fn parse(token: &str) -> Result<Self, RolandError> {
        // Accept both the documented group token (`HDMI`) and a numbered
        // connector (`HDMI3`) that some firmware revisions report.
        if token == "HDMI" || (token.len() == 5 && token.starts_with("HDMI")) {
            return Ok(Self::Hdmi);
        }
        match token {
            "STILL1" => Ok(Self::Still1),
            "STILL2" => Ok(Self::Still2),
            "BLACK" => Ok(Self::Black),
            "N/A" => Ok(Self::NotAvailable),
            _ => Err(RolandError::InvalidValue),
        }
    }

    pub const ALL: &'static [Self] = &[
        Self::Hdmi,
        Self::Still1,
        Self::Still2,
        Self::Black,
        Self::NotAvailable,
    ];
}

impl fmt::Display for InputAssign {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

token_enum! {
    /// On/off parameter (`ON` / `OFF`).
    pub enum OnOff {
        On => "ON",
        Off => "OFF",
    }
}

impl OnOff {
    pub const fn from_bool(on: bool) -> Self {
        if on {
            Self::On
        } else {
            Self::Off
        }
    }

    pub const fn as_bool(self) -> bool {
        matches!(self, Self::On)
    }
}

token_enum! {
    /// Transition effect (`TRS`).
    pub enum TransitionKind {
        Mix => "MIX",
        Wipe => "WIPE",
    }
}

/// Transition-time target (`TIM`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TransitionTarget {
    Mix,
    Wipe,
    /// DSK transition. `TIM` takes `DSK1`; `QTIM` answers with `DSK`.
    Dsk1,
    OutputFade,
}

impl TransitionTarget {
    /// Wire token used for `TIM`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mix => "MIX",
            Self::Wipe => "WIPE",
            Self::Dsk1 => "DSK1",
            Self::OutputFade => "OUTPUTFADE",
        }
    }

    /// Parse a token, accepting the `QTIM` spelling (`DSK`).
    pub fn parse(token: &str) -> Result<Self, RolandError> {
        match token {
            "MIX" => Ok(Self::Mix),
            "WIPE" => Ok(Self::Wipe),
            "DSK1" | "DSK" => Ok(Self::Dsk1),
            "OUTPUTFADE" => Ok(Self::OutputFade),
            _ => Err(RolandError::InvalidValue),
        }
    }

    /// Index 0–3 used by [`V14kState::transition_time`](crate::devices::v14k::state::V14kState).
    pub const fn index(self) -> u8 {
        match self {
            Self::Mix => 0,
            Self::Wipe => 1,
            Self::Dsk1 => 2,
            Self::OutputFade => 3,
        }
    }

    pub const ALL: [Self; 4] = [Self::Mix, Self::Wipe, Self::Dsk1, Self::OutputFade];
}

/// Video transition time in 0.1 s units (`TIM`, 0.0–4.0 s).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TransitionTime(u8);

impl TransitionTime {
    pub const MIN: u8 = 0;
    pub const MAX: u8 = 40;

    /// `tenths` is 0–40.
    pub fn new(tenths: u8) -> Result<Self, RolandError> {
        if tenths <= Self::MAX {
            Ok(Self(tenths))
        } else {
            Err(RolandError::OutOfRange)
        }
    }

    pub const fn as_u8(self) -> u8 {
        self.0
    }

    /// Seconds as `f32` (convenience for UIs).
    pub fn as_seconds(self) -> f32 {
        f32::from(self.0) / 10.0
    }
}

/// Video fader level (`VFL`, 0–4095).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VideoFaderLevel(u16);

impl VideoFaderLevel {
    pub const MIN: u16 = 0;
    pub const MAX: u16 = 4095;

    pub fn new(level: u16) -> Result<Self, RolandError> {
        if level <= Self::MAX {
            Ok(Self(level))
        } else {
            Err(RolandError::OutOfRange)
        }
    }

    pub const fn as_u16(self) -> u16 {
        self.0
    }
}

/// DSK key level / gain (`KYL` / `KYG`, 0–255).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DskLevel(u8);

impl DskLevel {
    pub fn new(level: u8) -> Self {
        Self(level)
    }

    pub const fn as_u8(self) -> u8 {
        self.0
    }
}

/// PinP inset position (`PIP`, −500…500 = −50.0 %…50.0 %).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PinpPosition {
    pub h: i16,
    pub v: i16,
}

impl PinpPosition {
    pub fn new(h: i16, v: i16) -> Result<Self, RolandError> {
        if (-500..=500).contains(&h) && (-500..=500).contains(&v) {
            Ok(Self { h, v })
        } else {
            Err(RolandError::OutOfRange)
        }
    }
}

/// SPLIT composition positions (`SPT`, each −500…500).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SplitPosition {
    pub pgm: i16,
    pub pst: i16,
    pub center: i16,
}

impl SplitPosition {
    pub fn new(pgm: i16, pst: i16, center: i16) -> Result<Self, RolandError> {
        let ok = |v: i16| (-500..=500).contains(&v);
        if ok(pgm) && ok(pst) && ok(center) {
            Ok(Self { pgm, pst, center })
        } else {
            Err(RolandError::OutOfRange)
        }
    }
}

/// ROI index (`ROI1`–`ROI4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Roi(u8);

impl Roi {
    pub const ROI1: Self = Self(1);
    pub const ROI2: Self = Self(2);
    pub const ROI3: Self = Self(3);
    pub const ROI4: Self = Self(4);

    pub fn new(n: u8) -> Result<Self, RolandError> {
        if (1..=4).contains(&n) {
            Ok(Self(n))
        } else {
            Err(RolandError::OutOfRange)
        }
    }

    /// Wire token (`ROI1` … `ROI4`).
    pub fn token(self) -> String {
        alloc::format!("ROI{}", self.0)
    }

    /// 1-based ROI number.
    pub const fn number(self) -> u8 {
        self.0
    }

    pub fn parse(token: &str) -> Result<Self, RolandError> {
        let n = token
            .strip_prefix("ROI")
            .and_then(|n| n.parse::<u8>().ok())
            .ok_or(RolandError::InvalidValue)?;
        Self::new(n)
    }

    pub const fn index(self) -> u8 {
        self.0 - 1
    }

    pub const ALL: [Self; 4] = [Self::ROI1, Self::ROI2, Self::ROI3, Self::ROI4];
}

impl fmt::Display for Roi {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ROI{}", self.0)
    }
}

/// ROI zoom (`ROIZM`, 1000–4000 = 100.0 %–400.0 %).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RoiZoom(u16);

impl RoiZoom {
    pub const MIN: u16 = 1000;
    pub const MAX: u16 = 4000;

    pub fn new(zoom: u16) -> Result<Self, RolandError> {
        if (Self::MIN..=Self::MAX).contains(&zoom) {
            Ok(Self(zoom))
        } else {
            Err(RolandError::OutOfRange)
        }
    }

    pub const fn as_u16(self) -> u16 {
        self.0
    }
}

/// ROI position (`ROIPT`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RoiPosition {
    /// −1920…1920.
    pub h: i16,
    /// −1080…1080.
    pub v: i16,
}

impl RoiPosition {
    pub fn new(h: i16, v: i16) -> Result<Self, RolandError> {
        if (-1920..=1920).contains(&h) && (-1080..=1080).contains(&v) {
            Ok(Self { h, v })
        } else {
            Err(RolandError::OutOfRange)
        }
    }
}

/// PTZ camera index (`CAMERA1`–`CAMERA5`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Camera(u8);

impl Camera {
    pub fn new(n: u8) -> Result<Self, RolandError> {
        if (1..=5).contains(&n) {
            Ok(Self(n))
        } else {
            Err(RolandError::OutOfRange)
        }
    }

    /// Wire token (`CAMERA1` … `CAMERA5`).
    pub fn token(self) -> String {
        alloc::format!("CAMERA{}", self.0)
    }

    pub fn parse(token: &str) -> Result<Self, RolandError> {
        let n = token
            .strip_prefix("CAMERA")
            .and_then(|n| n.parse::<u8>().ok())
            .ok_or(RolandError::InvalidValue)?;
        Self::new(n)
    }

    pub const fn number(self) -> u8 {
        self.0
    }

    pub const ALL: [Self; 5] = [Self(1), Self(2), Self(3), Self(4), Self(5)];
}

impl fmt::Display for Camera {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CAMERA{}", self.0)
    }
}

token_enum! {
    /// Pan direction (`CAMPT`).
    pub enum Pan {
        Left => "LEFT",
        Stop => "STOP",
        Right => "RIGHT",
    }
}

token_enum! {
    /// Tilt direction (`CAMPT`).
    pub enum Tilt {
        Down => "DOWN",
        Stop => "STOP",
        Up => "UP",
    }
}

token_enum! {
    /// Zoom direction (`CAMZM`).
    pub enum ZoomDirection {
        WideFast => "WIDE_FAST",
        WideSlow => "WIDE_SLOW",
        Stop => "STOP",
        TeleSlow => "TELE_SLOW",
        TeleFast => "TELE_FAST",
    }
}

token_enum! {
    /// Focus direction (`CAMFC`).
    pub enum FocusDirection {
        Near => "NEAR",
        Stop => "STOP",
        Far => "FAR",
    }
}

/// Pan/tilt speed (`CAMPTS`, 1–24).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PtSpeed(u8);

impl PtSpeed {
    pub const MIN: u8 = 1;
    pub const MAX: u8 = 24;
    pub const DEFAULT: u8 = 12;

    pub fn new(speed: u8) -> Result<Self, RolandError> {
        if (Self::MIN..=Self::MAX).contains(&speed) {
            Ok(Self(speed))
        } else {
            Err(RolandError::OutOfRange)
        }
    }

    pub const fn as_u8(self) -> u8 {
        self.0
    }
}

/// Camera preset (1–100). The wire token is `PRESET<n>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CameraPreset(u8);

impl CameraPreset {
    pub fn new(preset: u8) -> Result<Self, RolandError> {
        if (1..=100).contains(&preset) {
            Ok(Self(preset))
        } else {
            Err(RolandError::OutOfRange)
        }
    }

    pub const fn number(self) -> u8 {
        self.0
    }

    /// Wire token (`PRESET1` … `PRESET100`).
    pub fn token(self) -> String {
        alloc::format!("PRESET{}", self.0)
    }

    pub fn parse(token: &str) -> Result<Self, RolandError> {
        let n = token
            .strip_prefix("PRESET")
            .and_then(|n| n.parse::<u8>().ok())
            .ok_or(RolandError::InvalidValue)?;
        Self::new(n)
    }
}

impl fmt::Display for CameraPreset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PRESET{}", self.0)
    }
}

/// Scene memory 1–8 (`MEM:<memory>;` wire token `MEMORY1`–`MEMORY8`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MemorySlot(u8);

impl MemorySlot {
    pub fn new(slot: u8) -> Result<Self, RolandError> {
        if (1..=8).contains(&slot) {
            Ok(Self(slot))
        } else {
            Err(RolandError::OutOfRange)
        }
    }

    /// 1-based slot number.
    pub const fn number(self) -> u8 {
        self.0
    }

    /// 0-based index used by memory-name addresses (`60MMCC`).
    pub const fn index(self) -> u8 {
        self.0 - 1
    }

    pub fn token(self) -> String {
        alloc::format!("MEMORY{}", self.0)
    }

    pub fn parse(token: &str) -> Result<Self, RolandError> {
        let n = token
            .strip_prefix("MEMORY")
            .and_then(|n| n.parse::<u8>().ok())
            .ok_or(RolandError::InvalidValue)?;
        Self::new(n)
    }

    pub const ALL: [Self; 8] = [
        Self(1),
        Self(2),
        Self(3),
        Self(4),
        Self(5),
        Self(6),
        Self(7),
        Self(8),
    ];
}

impl fmt::Display for MemorySlot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "MEMORY{}", self.0)
    }
}

token_enum! {
    /// Auto switching input scan order (`INSC`).
    pub enum InputScan {
        Normal => "NORMAL",
        Reverse => "REVERSE",
        Random => "RANDOM",
    }
}

token_enum! {
    /// Audio input (`IAL`, `IAM`, `IAS`, `HPF`, `GATE`, `ADT`, `QIAL`, …).
    pub enum AudioInput {
        Xlr1 => "XLR1",
        Usb => "USB",
        Hdmi1 => "HDMI1",
        Hdmi2 => "HDMI2",
        Hdmi3 => "HDMI3",
        Hdmi4 => "HDMI4",
        Hdmi5 => "HDMI5",
    }
}

impl AudioInput {
    /// Index 0–6 for [`V14kState`](crate::devices::v14k::state::V14kState) audio arrays.
    pub const fn index(self) -> u8 {
        match self {
            Self::Xlr1 => 0,
            Self::Usb => 1,
            Self::Hdmi1 => 2,
            Self::Hdmi2 => 3,
            Self::Hdmi3 => 4,
            Self::Hdmi4 => 5,
            Self::Hdmi5 => 6,
        }
    }

    pub const fn from_index(index: u8) -> Option<Self> {
        match index {
            0 => Some(Self::Xlr1),
            1 => Some(Self::Usb),
            2 => Some(Self::Hdmi1),
            3 => Some(Self::Hdmi2),
            4 => Some(Self::Hdmi3),
            5 => Some(Self::Hdmi4),
            6 => Some(Self::Hdmi5),
            _ => None,
        }
    }
}

token_enum! {
    /// Audio output bus (`OAL`, `OAM`).
    pub enum AudioBus {
        Main => "MAIN",
        Aux1 => "AUX1",
        Aux2 => "AUX2",
        Usb => "USB",
    }
}

impl AudioBus {
    /// Index 0–3 for state arrays.
    pub const fn index(self) -> u8 {
        match self {
            Self::Main => 0,
            Self::Aux1 => 1,
            Self::Aux2 => 2,
            Self::Usb => 3,
        }
    }

    pub const fn from_index(index: u8) -> Option<Self> {
        match index {
            0 => Some(Self::Main),
            1 => Some(Self::Aux1),
            2 => Some(Self::Aux2),
            3 => Some(Self::Usb),
            _ => None,
        }
    }
}

token_enum! {
    /// Audio output connector (`AOS` / `QAOS`).
    pub enum AudioPort {
        Hdmi1 => "HDMI1",
        Hdmi2 => "HDMI2",
        Hdmi3 => "HDMI3",
        Hdmi4 => "HDMI4",
        Hdmi5 => "HDMI5",
        Xlr1 => "XLR1",
        Usb => "USB",
        Phones => "PHONES",
    }
}

token_enum! {
    /// Bus assigned to an audio output (`AOS`).
    pub enum AudioBusAssign {
        Main => "MAIN",
        Aux1 => "AUX1",
        Aux2 => "AUX2",
        Monitor => "MONITOR",
    }
}

/// Audio level in 0.1 dB steps (`-801` = `-INF`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AudioLevel(i16);

impl AudioLevel {
    /// `-INF` (-801 tenths of a dB).
    pub const NEG_INF: Self = Self(-801);
    pub const MIN_TENTHS: i16 = -800;
    pub const MAX_TENTHS: i16 = 100;

    pub const fn neg_inf() -> Self {
        Self::NEG_INF
    }

    /// Level in tenths of a dB, or `-801` for `-INF`.
    pub fn from_tenths(tenths: i16) -> Result<Self, RolandError> {
        if tenths == Self::NEG_INF.0 || (Self::MIN_TENTHS..=Self::MAX_TENTHS).contains(&tenths) {
            Ok(Self(tenths))
        } else {
            Err(RolandError::OutOfRange)
        }
    }

    pub const fn as_i16(self) -> i16 {
        self.0
    }

    /// `true` when the level is `-INF`.
    pub const fn is_neg_inf(self) -> bool {
        self.0 == Self::NEG_INF.0
    }

    /// Wire token (`-INF` or the decimal tenths value).
    pub fn token(self) -> String {
        if self.is_neg_inf() {
            String::from("-INF")
        } else {
            alloc::format!("{}", self.0)
        }
    }

    pub fn parse(token: &str) -> Result<Self, RolandError> {
        if token == "-INF" {
            return Ok(Self::NEG_INF);
        }
        let tenths = token
            .parse::<i16>()
            .map_err(|_| RolandError::InvalidValue)?;
        Self::from_tenths(tenths)
    }
}

impl fmt::Display for AudioLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_neg_inf() {
            f.write_str("-INF")
        } else {
            write!(f, "{}", self.0)
        }
    }
}

/// Input audio delay (`ADT`, 0–5000 = 0.0–500.0 ms).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AudioDelay(u16);

impl AudioDelay {
    pub const MIN: u16 = 0;
    pub const MAX: u16 = 5000;

    pub fn new(tenths: u16) -> Result<Self, RolandError> {
        if tenths <= Self::MAX {
            Ok(Self(tenths))
        } else {
            Err(RolandError::OutOfRange)
        }
    }

    pub const fn as_u16(self) -> u16 {
        self.0
    }
}

token_enum! {
    /// Test pattern (`TPT`).
    pub enum TestPattern {
        Off => "OFF",
        ColorBar => "COLORBAR",
    }
}

token_enum! {
    /// Test tone (`TTN`). `0 dB` is the only token with a unit.
    pub enum TestTone {
        Off => "OFF",
        Minus20 => "-20",
        Minus10 => "-10",
        ZeroDb => "0dB",
    }
}

/// Still-capture source (`DTH:0A0500,<code>;`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StillSource {
    Hdmi1,
    Hdmi2,
    Hdmi3,
    Hdmi4,
    Hdmi5,
}

impl StillSource {
    /// Address value written to `0A0500`.
    pub const fn code(self) -> u8 {
        match self {
            Self::Hdmi1 => 0x00,
            Self::Hdmi2 => 0x01,
            Self::Hdmi3 => 0x02,
            Self::Hdmi4 => 0x03,
            Self::Hdmi5 => 0x04,
        }
    }

    pub const ALL: [Self; 5] = [
        Self::Hdmi1,
        Self::Hdmi2,
        Self::Hdmi3,
        Self::Hdmi4,
        Self::Hdmi5,
    ];
}

/// Still-capture destination (`DTH:0A0501,<code>;`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StillTarget {
    Still1,
    Still2,
}

impl StillTarget {
    pub const fn code(self) -> u8 {
        match self {
            Self::Still1 => 0x00,
            Self::Still2 => 0x01,
        }
    }

    pub const ALL: [Self; 2] = [Self::Still1, Self::Still2];
}

/// Still delete target (`DTH:0A0505,<code>;`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StillDelete {
    All,
    Still1,
    Still2,
}

impl StillDelete {
    pub const fn code(self) -> u8 {
        match self {
            Self::All => 0x7F,
            Self::Still1 => 0x00,
            Self::Still2 => 0x01,
        }
    }

    pub const ALL: [Self; 3] = [Self::All, Self::Still1, Self::Still2];
}

/// Tally / cross-point lamp state from `TLY` or `DTH:0C01xx` (bit field:
/// 1 = PGM, 2 = PST).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum TallyState {
    #[default]
    Off = 0,
    Program = 1,
    Preview = 2,
    Both = 3,
}

impl TallyState {
    /// Decode a raw 0–3 value (other values are reported as [`Self::Off`]).
    pub const fn from_bits(bits: u8) -> Self {
        match bits & 0x03 {
            1 => Self::Program,
            2 => Self::Preview,
            3 => Self::Both,
            _ => Self::Off,
        }
    }

    pub const fn bits(self) -> u8 {
        self as u8
    }

    pub const fn is_program(self) -> bool {
        matches!(self, Self::Program | Self::Both)
    }

    pub const fn is_preview(self) -> bool {
        matches!(self, Self::Preview | Self::Both)
    }

    /// Display label (`OFF` / `PGM` / `PST` / `PGM+PST`).
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "OFF",
            Self::Program => "PGM",
            Self::Preview => "PST",
            Self::Both => "PGM+PST",
        }
    }
}

impl fmt::Display for TallyState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Output-fade state (`FTB`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OutputFadeState {
    Off,
    On,
    /// Fading in (reported while the transition runs).
    FadeIn,
    /// Fading out (reported while the transition runs).
    FadeOut,
}

impl OutputFadeState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "OFF",
            Self::On => "ON",
            Self::FadeIn => "FADEIN",
            Self::FadeOut => "FADEOUT",
        }
    }

    pub fn parse(token: &str) -> Result<Self, RolandError> {
        match token {
            "OFF" => Ok(Self::Off),
            "ON" => Ok(Self::On),
            "FADEIN" => Ok(Self::FadeIn),
            "FADEOUT" => Ok(Self::FadeOut),
            _ => Err(RolandError::InvalidValue),
        }
    }

    /// `true` when the output is fully faded or fading.
    pub const fn is_active(self) -> bool {
        !matches!(self, Self::Off)
    }

    /// `true` only when the fade has completed.
    pub const fn is_on(self) -> bool {
        matches!(self, Self::On)
    }
}

/// Input signal status from `VIST` (extended query).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InputSignal {
    NoSignal,
    Detected,
    Unsupported,
}

impl InputSignal {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NoSignal => "NOSIGNAL",
            Self::Detected => "DETECTED",
            Self::Unsupported => "UNSUPPORTED",
        }
    }

    pub fn parse(token: &str) -> Result<Self, RolandError> {
        match token {
            "NOSIGNAL" => Ok(Self::NoSignal),
            "DETECTED" => Ok(Self::Detected),
            "UNSUPPORTED" => Ok(Self::Unsupported),
            _ => Err(RolandError::InvalidValue),
        }
    }
}

token_enum! {
    /// Meter bus selection for `MTRLV` (PFL/AFL listening point).
    pub enum MeterSource {
        Pfl => "PFL",
        Afl => "AFL",
    }
}

/// Video fader base position (`00 12 04`). *SysEx only.*
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum FaderBase {
    /// The fader is at the upper end for PGM.
    Upper = 0,
    /// The fader is at the lower end for PGM.
    Lower = 1,
}

impl FaderBase {
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    pub fn from_u8(value: u8) -> Result<Self, RolandError> {
        match value {
            0 => Ok(Self::Upper),
            1 => Ok(Self::Lower),
            _ => Err(RolandError::OutOfRange),
        }
    }
}

/// Panel cross-point layout (`02 01 05`). *SysEx only.*
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum PanelOperation {
    /// A/B bus labels.
    Ab = 0,
    /// PGM/PST bus labels.
    PgmPst = 1,
}

impl PanelOperation {
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    pub fn from_u8(value: u8) -> Result<Self, RolandError> {
        match value {
            0 => Ok(Self::Ab),
            1 => Ok(Self::PgmPst),
            _ => Err(RolandError::OutOfRange),
        }
    }
}

/// Wipe pattern (`00 0B 02`). *SysEx only.*
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum WipeType {
    Horizontal = 0,
    Vertical = 1,
    UpperLeft = 2,
    UpperRight = 3,
    LowerLeft = 4,
    LowerRight = 5,
    HCenter = 6,
    VCenter = 7,
    Box = 8,
}

impl WipeType {
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    pub fn from_u8(value: u8) -> Result<Self, RolandError> {
        match value {
            0 => Ok(Self::Horizontal),
            1 => Ok(Self::Vertical),
            2 => Ok(Self::UpperLeft),
            3 => Ok(Self::UpperRight),
            4 => Ok(Self::LowerLeft),
            5 => Ok(Self::LowerRight),
            6 => Ok(Self::HCenter),
            7 => Ok(Self::VCenter),
            8 => Ok(Self::Box),
            _ => Err(RolandError::OutOfRange),
        }
    }

    pub const ALL: [Self; 9] = [
        Self::Horizontal,
        Self::Vertical,
        Self::UpperLeft,
        Self::UpperRight,
        Self::LowerLeft,
        Self::LowerRight,
        Self::HCenter,
        Self::VCenter,
        Self::Box,
    ];
}

/// Wipe direction (`00 0B 04`). *SysEx only.*
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum WipeDirection {
    Normal = 0,
    Reverse = 1,
    RoundTrip = 2,
}

impl WipeDirection {
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    pub fn from_u8(value: u8) -> Result<Self, RolandError> {
        match value {
            0 => Ok(Self::Normal),
            1 => Ok(Self::Reverse),
            2 => Ok(Self::RoundTrip),
            _ => Err(RolandError::OutOfRange),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_tokens_round_trip() {
        for &source in Source::ALL {
            assert_eq!(Source::parse(source.as_str()).unwrap(), source);
        }
        assert_eq!(Source::parse("HDMI").unwrap(), Source::Hdmi1);
        assert_eq!(Source::parse("BLACK").unwrap(), Source::Black);
        assert!(Source::parse("HDMI6").is_err());
    }

    #[test]
    fn tally_index_mapping() {
        assert_eq!(Source::Hdmi1.tally_index(), Some(0));
        assert_eq!(Source::Still2.tally_index(), Some(6));
        assert_eq!(Source::Input1.tally_index(), Some(7));
        assert_eq!(Source::Input8.tally_index(), Some(14));
        assert_eq!(Source::Black.tally_index(), None);
        for index in 0..15 {
            assert_eq!(
                Source::from_tally_index(index).unwrap().tally_index(),
                Some(index)
            );
        }
    }

    #[test]
    fn output_port_is_limited_to_hdmi3_and_hdmi4() {
        assert_eq!(OutputPort::new(3).unwrap(), OutputPort::HDMI3);
        assert_eq!(OutputPort::new(4).unwrap(), OutputPort::HDMI4);
        assert!(OutputPort::new(1).is_err());
        assert!(OutputPort::new(5).is_err());
    }

    #[test]
    fn output_assign_round_trip() {
        assert_eq!(OutputAssign::parse("PGM").unwrap(), OutputAssign::Pgm);
        assert_eq!(
            OutputAssign::parse("INPUT5").unwrap(),
            OutputAssign::Input(InputChannel::new(5).unwrap())
        );
        assert_eq!(
            OutputAssign::Input(InputChannel::new(5).unwrap()).token(),
            "INPUT5"
        );
        assert!(OutputAssign::parse("INPUT9").is_err());
    }

    #[test]
    fn transition_target_accepts_qtim_spelling() {
        assert_eq!(
            TransitionTarget::parse("DSK").unwrap(),
            TransitionTarget::Dsk1
        );
        assert_eq!(TransitionTarget::Dsk1.as_str(), "DSK1");
        assert_eq!(
            TransitionTarget::parse("OUTPUTFADE").unwrap(),
            TransitionTarget::OutputFade
        );
    }

    #[test]
    fn audio_level_handles_neg_inf() {
        assert_eq!(AudioLevel::parse("-INF").unwrap(), AudioLevel::NEG_INF);
        assert_eq!(AudioLevel::NEG_INF.token(), "-INF");
        assert!(AudioLevel::from_tenths(-801).unwrap().is_neg_inf());
        assert!(AudioLevel::from_tenths(-802).is_err());
        assert!(AudioLevel::from_tenths(101).is_err());
        assert_eq!(AudioLevel::from_tenths(0).unwrap().token(), "0");
        assert_eq!(AudioLevel::from_tenths(-80).unwrap().token(), "-80");
    }

    #[test]
    fn test_tone_zero_db_keeps_unit() {
        assert_eq!(TestTone::ZeroDb.as_str(), "0dB");
        assert_eq!(TestTone::parse("0dB").unwrap(), TestTone::ZeroDb);
        assert_eq!(TestTone::parse("-20").unwrap(), TestTone::Minus20);
    }

    #[test]
    fn tally_bits_are_a_bit_field() {
        assert!(TallyState::Both.is_program());
        assert!(TallyState::Both.is_preview());
        assert!(!TallyState::Program.is_preview());
        assert_eq!(TallyState::from_bits(3), TallyState::Both);
        assert_eq!(TallyState::from_bits(7), TallyState::Both);
        assert_eq!(TallyState::Both.bits(), 3);
    }

    #[test]
    fn memory_and_camera_tokens() {
        assert_eq!(MemorySlot::new(3).unwrap().token(), "MEMORY3");
        assert_eq!(MemorySlot::parse("MEMORY8").unwrap().number(), 8);
        assert!(MemorySlot::new(9).is_err());
        assert_eq!(CameraPreset::new(100).unwrap().token(), "PRESET100");
        assert!(CameraPreset::new(101).is_err());
        assert_eq!(Camera::parse("CAMERA5").unwrap().number(), 5);
        assert!(Camera::new(6).is_err());
    }

    #[test]
    fn ranges_reject_out_of_range() {
        assert!(VideoFaderLevel::new(4096).is_err());
        assert!(TransitionTime::new(41).is_err());
        assert!(PinpPosition::new(501, 0).is_err());
        assert!(SplitPosition::new(0, 0, -501).is_err());
        assert!(RoiZoom::new(999).is_err());
        assert!(RoiPosition::new(1921, 0).is_err());
        assert!(PtSpeed::new(0).is_err());
        assert!(AudioDelay::new(5001).is_err());
    }
}
