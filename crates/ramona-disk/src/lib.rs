//! Reading of floppy disk image files (ADF, ADZ, ZIP archives of ADF files,
//! RP9 packages),
//! the encoding of their tracks as bit streams, and the making of an empty
//! disk.
//!
//! Imported files are untrusted input: every reader here limits the sizes it
//! accepts and never panics on malformed data.
//!
//! - [`inspect`] is the entry point of the import (requirements LIB-1 and
//!   LIB-3): it takes a file and reports the disk images in it and what was
//!   left out, with the reason.
//! - [`adf`] describes plain disk images and gives access to their tracks,
//!   sectors and blocks.
//! - [`amigados`] reads the boot block and the volume name, for the game
//!   library.
//! - [`blank`] makes a formatted, empty disk to save on (requirement
//!   DISK-6).
//! - [`mfm`] turns a track of a disk image into the bit stream that the
//!   drive delivers, and a bit stream back into sectors.
//! - [`gzip`], [`zip`] and [`inflate`] are the readers of the containers.
//!   They are written here from the published specifications (RFC 1952,
//!   PKWARE's APPNOTE and RFC 1951) and use no other code.
//!
//! The crate has no dependencies and no `unsafe` code.

#![forbid(unsafe_code)]

pub mod adf;
pub mod amigados;
pub mod blank;
mod crc32;
pub mod gzip;
mod import;
pub mod inflate;
pub mod mfm;
mod rp9;
pub mod zip;

pub use adf::{ADF_HD_SIZE, ADF_SIZE, Adf, SizeClass};
pub use amigados::{BootBlock, BootBlockKind, DiskInfo, FileSystem, disk_info, volume_name};
pub use blank::{DiskDate, VolumeNameError, blank_data_disk};
pub use crc32::crc32;
pub use import::{
    Damage, FoundImage, ImageKind, ImportReport, Limit, Limits, PackageInfo, Packing, SkipReason,
    SkippedItem, UnsupportedFormat, inspect, inspect_with_limits,
};
pub use mfm::{
    DecodeError, DecodedSector, DecodedTrack, MfmTrack, SectorHeader, SectorStatus, decode_track,
    encode_track,
};

#[cfg(test)]
mod tests;
#[cfg(test)]
mod testutil;
