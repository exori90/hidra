//! Corsair peripheral protocol codecs. Pure functions over byte slices; no I/O.
//!
//! Protocol facts come from the notes in `docs/protocol/`, which cite their
//! sources. Write builders exist only for what a milestone needs (Bragi mode,
//! heartbeat, key enable map). There are none for firmware, reset, bootloader,
//! pairing or arbitrary properties: a request that can't be built can't be
//! sent by accident.

#![forbid(unsafe_code)]

pub mod battery;
pub mod bragi;
pub mod descriptor;
pub mod framing;
pub mod headset_legacy;
pub mod nxp;

/// Corsair's USB vendor ID.
pub const CORSAIR_VID: u16 = 0x1B1C;
