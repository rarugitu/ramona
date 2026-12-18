//! Reading of floppy disk image files (ADF, ADZ, ZIP archives of ADF files).
//!
//! Imported files are untrusted input: every reader here limits the sizes it
//! accepts and never panics on malformed data.
