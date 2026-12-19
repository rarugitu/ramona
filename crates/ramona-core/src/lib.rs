//! The Ramona emulation core.
//!
//! Everything in this crate is written from scratch for this project, under the
//! clean-room policy in `CONTRIBUTING.md`. Hardware behaviour is derived only
//! from the allowed sources (manufacturer manuals and data sheets, schematics,
//! published prose research outside GPL projects, measurements on real
//! machines, results of our own test programs), and behaviour that is not
//! obvious carries a note of its source.
//!
//! The core has no dependency on a browser or an operating system: it is plain
//! computation, so that it runs natively under `cargo test` and in WebAssembly.
//!
//! [`machine::Machine`] is the computer as a whole, and [`state`] saves and
//! restores it.

#![forbid(unsafe_code)]

pub mod agnus;
pub mod blitter;
pub mod bus;
pub mod chip_memory;
pub mod cia;
pub mod clock;
pub mod cpu;
pub mod denise;
pub mod floppy;
pub mod keyboard;
pub mod machine;
pub mod paula;
pub mod state;

pub use bus::{Bus, BusError, FunctionCode, InterruptAck};
pub use cpu::Cpu;
