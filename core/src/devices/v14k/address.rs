//! Text (`DTH` / `RQH`) address map for the V-1-4K.
//!
//! The V-1-4K accepts the same 3-byte address space over text as its SysEx
//! implementation. Only the addresses the simple control commands cannot
//! reach are listed here; everything else has a dedicated command in
//! [`command`](super::command).
//!
//! Addresses marked *measured* were confirmed on hardware; the rest come from
//! the official MIDI implementation chart and the Companion module and must be
//! verified with `examples/v14k_hwcheck.rs` before being relied upon.

use crate::Address;

/// Tally auto-send enable (`DTH:0C0100,01;`). Off at power-on.
pub const TALLY_AUTO_SEND: Address = Address::new(0x0C, 0x01, 0x00);

/// Still-capture source selector (`DTH:0A0500,<code>;`).
pub const STILL_CAPTURE_SOURCE: Address = Address::new(0x0A, 0x05, 0x00);

/// Still-capture destination selector (`DTH:0A0501,<code>;`).
pub const STILL_CAPTURE_TARGET: Address = Address::new(0x0A, 0x05, 0x01);

/// Still-capture trigger (`DTH:0A0502,01;`).
pub const STILL_CAPTURE_TRIGGER: Address = Address::new(0x0A, 0x05, 0x02);

/// Still-delete target selector (`DTH:0A0505,<code>;`).
pub const STILL_DELETE_TARGET: Address = Address::new(0x0A, 0x05, 0x05);

/// Still-delete trigger (`DTH:0A0503,01;`).
pub const STILL_DELETE_TRIGGER: Address = Address::new(0x0A, 0x05, 0x03);

/// Last loaded scene memory (`DTH:0A0003,<hex>;`, read-only, 0-based).
pub const LAST_MEMORY: Address = Address::new(0x0A, 0x00, 0x03);

/// Panel button press/release base (`0B 00 00` – `0B 00 25`). *Unverified.*
pub const PANEL_BUTTON_BASE: Address = Address::new(0x0B, 0x00, 0x00);

/// Internal switch base (`0B 04 00` – `0B 04 3F`). *Unverified.*
pub const INTERNAL_SWITCH_BASE: Address = Address::new(0x0B, 0x04, 0x00);

/// Tally / cross-point lamp address for tally index 0–14 (`DTH:0C01xx,<hex>;`).
///
/// The device pushes these unsolicited once [`TALLY_AUTO_SEND`] is enabled.
/// Out-of-range indices are clamped to the last slot; callers should use
/// [`Source::tally_index`](super::types::Source::tally_index) to obtain a valid
/// value.
pub const fn tally_address(index: u8) -> Address {
    let index = if index >= super::TALLY_COUNT as u8 {
        (super::TALLY_COUNT - 1) as u8
    } else {
        index
    };
    Address::new(0x0C, 0x01, index)
}

/// Scene-memory name character address (`DTH:60MMCC,<hex ascii>;`).
///
/// `slot` is 0-based (0–7), `ch` is 0–7. Values are ASCII codes sent as hex;
/// `0` means a space.
pub const fn memory_name_address(slot: u8, ch: u8) -> Address {
    let slot = if slot > 7 { 7 } else { slot };
    let ch = if ch > 7 { 7 } else { ch };
    Address::new(0x60, slot, ch)
}

/// Last-loaded scene memory (read helper for [`LAST_MEMORY`]).
pub const fn last_memory_address() -> Address {
    LAST_MEMORY
}

// ---------------------------------------------------------------------------
// Hidden-feature addresses (documented in the MIDI implementation chart, not
// reachable from the simple control commands). See
// `docs/v14k-hidden-features.md`.
// ---------------------------------------------------------------------------

/// Video fader base position (`UPPER` / `LOWER`).
pub const FADER_BASE: Address = Address::new(0x00, 0x12, 0x04);

/// Panel cross-point layout (`A/B` / `PGM/PST`).
pub const PANEL_OPERATION: Address = Address::new(0x02, 0x01, 0x05);

/// Output fade time in 0.1 s units.
pub const OUTPUT_FADE_TIME: Address = Address::new(0x02, 0x01, 0x09);

/// Wipe pattern.
pub const WIPE_TYPE: Address = Address::new(0x00, 0x0B, 0x02);

/// Wipe direction.
pub const WIPE_DIRECTION: Address = Address::new(0x00, 0x0B, 0x04);

/// Wipe border colour.
pub const WIPE_BORDER_COLOR: Address = Address::new(0x00, 0x0B, 0x05);

/// Memory save trigger (write only).
pub const MEMORY_SAVE_TRIGGER: Address = Address::new(0x0A, 0x00, 0x01);

/// Memory initialize trigger (write only).
pub const MEMORY_INIT_TRIGGER: Address = Address::new(0x0A, 0x00, 0x02);

/// Memory protect.
pub const MEMORY_PROTECT: Address = Address::new(0x02, 0x03, 0x02);

/// Memory fade time in 0.1 s units (0.0–0.5 s).
pub const MEMORY_FADE_TIME: Address = Address::new(0x02, 0x03, 0x03);

/// Panel lock base (`02 02 00`–`02 02 25`).
pub const PANEL_LOCK_BASE: Address = Address::new(0x02, 0x02, 0x00);

/// Panel-button address (`0B 00 00`–`0B 00 25`).
pub const fn panel_button_address(button: u8) -> Address {
    Address::new(0x0B, 0x00, if button > 0x25 { 0x25 } else { button })
}

/// Internal-switch address (`0B 04 00`–`0B 04 3F`).
pub const fn internal_switch_address(switch: u8) -> Address {
    Address::new(0x0B, 0x04, if switch > 0x3F { 0x3F } else { switch })
}

/// Panel-lock address for one control index (`0`–`0x25`).
pub const fn panel_lock_address(index: u8) -> Address {
    Address::new(0x02, 0x02, if index > 0x25 { 0x25 } else { index })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tally_addresses_start_at_0c0100() {
        assert_eq!(tally_address(0), Address::new(0x0C, 0x01, 0x00));
        assert_eq!(tally_address(14), Address::new(0x0C, 0x01, 0x0E));
        assert_eq!(tally_address(99), Address::new(0x0C, 0x01, 0x0E));
        assert_eq!(TALLY_AUTO_SEND, tally_address(0));
    }

    #[test]
    fn memory_name_address_is_60mmcc() {
        assert_eq!(memory_name_address(0, 0), Address::new(0x60, 0x00, 0x00));
        assert_eq!(memory_name_address(7, 7), Address::new(0x60, 0x07, 0x07));
        assert_eq!(memory_name_address(9, 9), Address::new(0x60, 0x07, 0x07));
    }

    #[test]
    fn still_addresses_match_companion_module() {
        assert_eq!(STILL_CAPTURE_SOURCE, Address::new(0x0A, 0x05, 0x00));
        assert_eq!(STILL_CAPTURE_TRIGGER, Address::new(0x0A, 0x05, 0x02));
        assert_eq!(STILL_DELETE_TRIGGER, Address::new(0x0A, 0x05, 0x03));
        assert_eq!(LAST_MEMORY, Address::new(0x0A, 0x00, 0x03));
    }
}
