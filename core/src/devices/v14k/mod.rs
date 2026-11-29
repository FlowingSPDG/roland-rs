//! Roland V-1-4K LAN control protocol (Sans I/O).
//!
//! The V-1-4K is controlled over **TCP 8023** with an 8-character network
//! password. Its LAN interface speaks two command families on the same socket:
//!
//! * simple control commands — `PGM:HDMI1;`, `CUT;`, `TLY;`, `ATO;`, …
//! * the SysEx text wrapper shared with the V-160HD — `DTH:aaaaaa,vv;`,
//!   `RQH:aaaaaa,ssssss;`, `VER;`
//!
//! Everything in this module is pure logic: no sockets, no timers, no globals.
//! [`session::V14kSession`] accepts received bytes plus a caller-supplied
//! `now_ms` and yields the next command to send, which makes it usable from a
//! blocking client, a Tokio task, or firmware without changing the protocol
//! code.
//!
//! # References
//!
//! * Roland, *V-1-4K Remote Control Guide* (eng01)
//! * Roland, *LAN/RS-232 Basic Control Commands* (eng02), V-1-4K column
//! * `bitfocus/companion-module-roland-v1-4k` (MIT) as a behaviour cross-check
//!
//! # Example
//!
//! ```
//! use roland_core::devices::v14k::{command, types::Source};
//!
//! assert_eq!(command::pgm(Source::Hdmi1).encode_line(), "PGM:HDMI1;\n");
//! assert_eq!(command::cut().encode_line(), "CUT;\n");
//! ```

pub mod address;
pub mod command;
pub mod error;
pub mod parse;
pub mod session;
pub mod state;
pub mod types;

pub use address::{
    last_memory_address, memory_name_address, tally_address, STILL_CAPTURE_SOURCE,
    STILL_CAPTURE_TARGET, STILL_CAPTURE_TRIGGER, STILL_DELETE_TARGET, STILL_DELETE_TRIGGER,
    TALLY_AUTO_SEND,
};
pub use command::V14kCommand;
pub use error::{AuthFailure, Error, SessionError};
pub use parse::{parse_line, Data, DeviceError, DthResponse, Segment};
pub use session::{Event, LoginState, PollPlan, SessionConfig, V14kSession};
pub use state::{MemoryNames, StateUpdate, V14kState};

/// LAN control TCP port.
pub const TCP_PORT: u16 = 8023;

/// Product name reported by `VER;`.
pub const PRODUCT: &str = "V-1-4K";

/// Network password length (8 characters).
pub const PASSWORD_LEN: usize = 8;

/// Settle time after triggering a still capture / delete, in milliseconds.
///
/// The device needs a moment before the next command is accepted; the
/// Companion module waits 100 ms as well.
pub const CAPTURE_SETTLE_MS: u64 = 100;

/// Maximum number of tally / cross-point entries (`TLY` payload length).
pub const TALLY_COUNT: usize = 15;

/// Number of scene memories.
pub const MEMORY_COUNT: u8 = 8;

/// Characters per scene-memory name.
pub const MEMORY_NAME_LEN: usize = 8;
