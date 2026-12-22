//! Tests of the readers and of the import.
//!
//! No disk image or archive is stored in the repository. The tests build
//! their input in memory with the helpers of `testutil`, and check the
//! decoders against a few short byte arrays that a standard tool produced
//! (`vectors`).

mod amigados;
mod blank;
mod fuzz;
mod gzip;
mod import;
mod inflate;
mod mfm;
mod rp9;
mod vectors;
mod zip;
