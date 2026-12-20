//! The import of game disk images (requirements LIB-1 and LIB-3).
//!
//! [`inspect`] takes one file as the user supplied it and reports which disk
//! images it holds and what was left out, with the reason.

use std::fmt;

use crate::adf::{ADF_HD_SIZE, ADF_SIZE, SizeClass};
use crate::gzip::{GzipError, gunzip, is_gzip};
use crate::zip::{METHOD_DEFLATED, METHOD_STORED, ZipArchive, ZipEntry, ZipError, is_zip};

/// The text a DMS file starts with. DMS is a compressed disk format that is
/// planned for after version 1.0.
const DMS_SIGNATURE: &[u8; 4] = b"DMS!";

/// How many bytes are enough to recognise a file by its signature.
const SIGNATURE_SIZE: usize = 4;

/// The limits that the import keeps to, whatever a file claims about itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The largest size in bytes that one decompressed file may have.
    /// Anything that would decompress to more is refused.
    pub max_image_size: usize,
    /// The largest number of entries an archive may have.
    pub max_archive_entries: usize,
    /// The largest total size in bytes of the disk images taken from one
    /// file. Images beyond it are left out. The same number limits how many
    /// bytes may be decompressed in vain, from damaged members of an
    /// archive, before the rest of the archive is left out.
    pub max_total_size: usize,
}

impl Limits {
    /// The limits that [`inspect`] uses: 4 MB per decompressed file, 4,096
    /// entries per archive, and 128 MB of disk images per imported file.
    pub const DEFAULT: Limits = Limits {
        max_image_size: 4 * 1024 * 1024,
        max_archive_entries: 4096,
        max_total_size: 128 * 1024 * 1024,
    };
}

impl Default for Limits {
    fn default() -> Self {
        Limits::DEFAULT
    }
}

/// The kind of a disk image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    /// A standard double-density image: 80 cylinders, 2 heads, 11 sectors of
    /// 512 bytes, 901,120 bytes in all.
    AdfDd,
}

/// How a disk image was packed in the imported file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Packing {
    /// The file is the image (ADF).
    Plain,
    /// The file is the image compressed with gzip (ADZ).
    Gzip,
    /// The image is a file in a ZIP archive. This includes an ADZ file in a
    /// ZIP archive.
    Zip,
}

/// A disk image found in an imported file.
#[derive(Clone, PartialEq, Eq)]
pub struct FoundImage {
    /// The name of the image: the name of the imported file, or for an image
    /// from a ZIP archive its path inside the archive. For a compressed
    /// image the ending is that of the plain image: `Game.adz` and
    /// `Game.adf.gz` both give `Game.adf`.
    pub name: String,
    /// The plain image.
    pub data: Vec<u8>,
    /// The kind of the image.
    pub kind: ImageKind,
    /// How the image was packed.
    pub packing: Packing,
}

impl fmt::Debug for FoundImage {
    /// Leaves out the 880 KB of data.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FoundImage")
            .field("name", &self.name)
            .field("data", &format_args!("{} bytes", self.data.len()))
            .field("kind", &self.kind)
            .field("packing", &self.packing)
            .finish()
    }
}

/// A format that is recognised but not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnsupportedFormat {
    /// A DMS file. Support is planned for after version 1.0.
    Dms,
    /// An RP9 package. Support is planned for after version 1.0; until then
    /// such a file is not opened, not even as the archive it is (decision
    /// D31).
    Rp9,
    /// An IPF file, an image of an original disk with its copy protection,
    /// told by its name. Support is an optional milestone after version 1.0.
    Ipf,
    /// A high-density disk image (1,802,240 bytes).
    HighDensity,
    /// A ZIP archive in the ZIP64 format.
    Zip64,
    /// One part of a ZIP archive that is split over several files.
    SplitZip,
    /// An encrypted file in a ZIP archive.
    Encrypted,
    /// A file in a ZIP archive that is compressed with a method other than
    /// "stored" and "deflated". The value is the method number.
    CompressionMethod(u16),
    /// An archive inside an archive.
    NestedArchive,
}

/// Why an archive or a compressed file could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Damage {
    /// A gzip file (ADZ) is damaged.
    Gzip(GzipError),
    /// A ZIP archive, or one file in it, is damaged.
    Zip(ZipError),
}

/// Which limit a file went over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    /// [`Limits::max_image_size`].
    ImageSize,
    /// [`Limits::max_archive_entries`].
    ArchiveEntries,
    /// [`Limits::max_total_size`]: the report is full, or too much of the
    /// file was decompressed in vain.
    TotalSize,
}

/// Why something was left out of the import.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    /// The file is empty.
    Empty,
    /// The file is not a disk image.
    NotADiskImage,
    /// The file is named like a disk image (`.adf`, `.adz`, `.adf.gz`) but
    /// does not have the size of one. It may be cut short, or a dump of more
    /// than the standard 80 cylinders.
    WrongSize(SizeClass),
    /// The file is in a format that Ramona does not read.
    Unsupported(UnsupportedFormat),
    /// The archive or compressed file is damaged.
    Damaged(Damage),
    /// The file is larger than the import allows.
    TooLarge(Limit),
}

impl fmt::Display for SkipReason {
    /// One plain sentence for the import report.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SkipReason::Empty => f.write_str("The file is empty."),
            SkipReason::NotADiskImage => f.write_str("Not a disk image."),
            SkipReason::WrongSize(class) => match *class {
                SizeClass::Short { missing } => write!(
                    f,
                    "Not a standard disk image: {missing} bytes are missing. The file may be cut short."
                ),
                SizeClass::Long { extra } => {
                    write!(
                        f,
                        "Not a standard disk image: it is {extra} bytes too long."
                    )
                }
                // `extra` counts from the size of a high-density image, which
                // is one more standard image further on.
                SizeClass::Oversize { extra } => write!(
                    f,
                    "Not a standard disk image: it is {} bytes too long.",
                    extra + (ADF_HD_SIZE - ADF_SIZE)
                ),
                SizeClass::Empty | SizeClass::StandardDd | SizeClass::HighDensity => {
                    f.write_str("Not a standard disk image: the size is wrong.")
                }
            },
            SkipReason::Unsupported(format) => f.write_str(match format {
                UnsupportedFormat::Dms => "Unsupported format: DMS files are not supported yet.",
                UnsupportedFormat::Rp9 => "Unsupported format: RP9 packages are not supported yet.",
                UnsupportedFormat::Ipf => "Unsupported format: IPF files are not supported yet.",
                UnsupportedFormat::HighDensity => {
                    "Unsupported format: high-density disk images are not supported."
                }
                UnsupportedFormat::Zip64 => "Unsupported format: ZIP64 archives are not supported.",
                UnsupportedFormat::SplitZip => {
                    "Unsupported format: this is one part of a split ZIP archive."
                }
                UnsupportedFormat::Encrypted => "Unsupported format: the file is encrypted.",
                UnsupportedFormat::CompressionMethod(_) => {
                    "Unsupported format: the file is compressed in a way that is not supported."
                }
                UnsupportedFormat::NestedArchive => {
                    "Unsupported format: an archive inside an archive is not opened."
                }
            }),
            SkipReason::Damaged(Damage::Gzip(error)) => {
                write!(f, "Damaged compressed file: {error}.")
            }
            SkipReason::Damaged(Damage::Zip(error)) => write!(f, "Damaged archive: {error}."),
            SkipReason::TooLarge(Limit::ImageSize) => {
                f.write_str("Too large: a disk image is never this big.")
            }
            SkipReason::TooLarge(Limit::ArchiveEntries) => {
                f.write_str("Too large: the archive has too many entries.")
            }
            SkipReason::TooLarge(Limit::TotalSize) => {
                f.write_str("Too large: the file holds more than one import takes.")
            }
        }
    }
}

/// Something that was left out of the import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedItem {
    /// The name of the imported file, or the path of a file inside a ZIP
    /// archive.
    pub name: String,
    /// Why it was left out.
    pub reason: SkipReason,
}

/// What [`inspect`] found in one file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImportReport {
    /// The disk images, in the order in which they were found.
    pub images: Vec<FoundImage>,
    /// What was left out, and why.
    pub skipped: Vec<SkippedItem>,
}

/// Examines one imported file with the default [`Limits`].
///
/// See [`inspect_with_limits`] for the rules.
pub fn inspect(file_name: &str, data: &[u8]) -> ImportReport {
    inspect_with_limits(file_name, data, &Limits::DEFAULT)
}

/// Examines one imported file and reports the disk images in it and
/// everything that was left out.
///
/// # How a file is recognised
///
/// The content decides, in this order:
///
/// 1. A file that starts with the gzip signature is decompressed (ADZ). A
///    file that starts with a ZIP signature is opened as an archive, and
///    every file in it is examined by these same rules, except that an
///    archive inside an archive is not opened.
/// 2. A file of exactly 901,120 bytes is a standard double-density disk
///    image. This also holds for a file that looked like gzip or ZIP in
///    step 1 but could not be read as such: a disk image may start with any
///    bytes.
/// 3. A file that starts with `DMS!` is a DMS file, which is not supported.
/// 4. Any other file is not a disk image. The report is more specific where
///    it can be: a file of 1,802,240 bytes is a high-density image, and a
///    file named `.adf`, `.adz` or `.adf.gz` has the wrong size.
///
/// The file name is used for two things only: for the wording in step 4,
/// and to leave `.rp9` packages unopened (decision D31), which would
/// otherwise be read as the ZIP archives they are.
///
/// # Safety against hostile files
///
/// The function never panics, whatever the input. Decompression stops with
/// an error as soon as a file would grow beyond [`Limits::max_image_size`],
/// archives with more than [`Limits::max_archive_entries`] entries are
/// refused, and no more than [`Limits::max_total_size`] bytes of disk images
/// are returned. Inside an archive only files that can be disk images are
/// decompressed in full; of the others only the first bytes are looked at.
/// The work spent on files that turn out to be damaged is limited as well:
/// once more than [`Limits::max_total_size`] bytes were decompressed in
/// vain, the rest of the archive is left out. Checksums of gzip files and of
/// the archive members that are read are verified.
pub fn inspect_with_limits(file_name: &str, data: &[u8], limits: &Limits) -> ImportReport {
    let mut import = Import {
        limits,
        report: ImportReport::default(),
        wasted: 0,
    };
    import.file(file_name, data);
    import.report
}

/// The state of one call of [`inspect_with_limits`].
struct Import<'a> {
    limits: &'a Limits,
    report: ImportReport,
    /// How many bytes were decompressed and then thrown away, counted by
    /// their upper bound.
    wasted: usize,
}

impl Import<'_> {
    fn skip(&mut self, name: &str, reason: SkipReason) {
        self.report.skipped.push(SkippedItem {
            name: name.to_owned(),
            reason,
        });
    }

    /// How many more bytes of disk images the report may take.
    fn room(&self) -> usize {
        let taken: usize = self
            .report
            .images
            .iter()
            .map(|image| image.data.len())
            .sum();
        self.limits.max_total_size.saturating_sub(taken)
    }

    /// Notes that `bytes` bytes were decompressed for nothing.
    fn waste(&mut self, bytes: usize) {
        self.wasted = self.wasted.saturating_add(bytes);
    }

    /// Whether so much was decompressed for nothing that no further file is
    /// decompressed.
    fn has_wasted_too_much(&self) -> bool {
        self.wasted > self.limits.max_total_size
    }

    /// Examines the imported file itself.
    fn file(&mut self, name: &str, data: &[u8]) {
        if data.is_empty() {
            self.skip(name, SkipReason::Empty);
        } else if has_extension(name, ".rp9") {
            self.skip(name, SkipReason::Unsupported(UnsupportedFormat::Rp9));
        } else if is_gzip(data) {
            match gunzip(data, self.limits.max_image_size) {
                Ok(unpacked) => self.unpacked(name, unpacked.data, Packing::Gzip),
                // Not gzip after all, but exactly the size of a disk image.
                Err(_) if data.len() == ADF_SIZE => {
                    self.image(name, name, data.to_vec(), Packing::Plain)
                }
                Err(error) => self.skip(name, gzip_skip_reason(error)),
            }
        } else if is_zip(data) {
            match ZipArchive::open(data, self.limits.max_archive_entries) {
                Ok(archive) => {
                    for entry in archive.entries() {
                        self.zip_entry(&archive, entry);
                    }
                }
                // Not ZIP after all, but exactly the size of a disk image.
                Err(_) if data.len() == ADF_SIZE => {
                    self.image(name, name, data.to_vec(), Packing::Plain)
                }
                Err(error) => self.skip(name, zip_skip_reason(error)),
            }
        } else if data.len() == ADF_SIZE {
            self.image(name, name, data.to_vec(), Packing::Plain);
        } else {
            let signature = &data[..data.len().min(SIGNATURE_SIZE)];
            self.skip(name, reason_for_other_file(name, signature, data.len()));
        }
    }

    /// Examines one file of a ZIP archive.
    fn zip_entry(&mut self, archive: &ZipArchive<'_>, entry: &ZipEntry) {
        let name = entry.name.as_str();
        if entry.is_directory() {
            // A folder is not a file that was left out.
            return;
        }
        if has_extension(name, ".rp9") {
            self.skip(name, SkipReason::Unsupported(UnsupportedFormat::Rp9));
            return;
        }
        if entry.is_encrypted() {
            self.skip(name, SkipReason::Unsupported(UnsupportedFormat::Encrypted));
            return;
        }
        if entry.method != METHOD_STORED && entry.method != METHOD_DEFLATED {
            let format = UnsupportedFormat::CompressionMethod(entry.method);
            self.skip(name, SkipReason::Unsupported(format));
            return;
        }
        let size = entry.uncompressed_size as usize;
        if size == 0 {
            self.skip(name, SkipReason::Empty);
            return;
        }

        // What the file is shows in its first bytes, which are cheap to get.
        let signature = match archive.read_prefix(entry, SIGNATURE_SIZE) {
            Ok(signature) => signature,
            Err(error) => {
                self.skip(name, zip_skip_reason(error));
                return;
            }
        };
        let is_packed_image = is_gzip(&signature);
        if !is_packed_image && size != ADF_SIZE {
            let reason = if is_zip(&signature) {
                SkipReason::Unsupported(UnsupportedFormat::NestedArchive)
            } else {
                reason_for_other_file(name, &signature, size)
            };
            self.skip(name, reason);
            return;
        }

        // A disk image, plain or compressed with gzip (ADZ): read the file
        // in full, which also verifies its checksum.
        if size > self.limits.max_image_size {
            self.skip(name, SkipReason::TooLarge(Limit::ImageSize));
            return;
        }
        // These two are checked before the work is done, so that an archive
        // of thousands of images costs no more than the images that are
        // taken, and an archive of thousands of damaged files not much more.
        if self.has_wasted_too_much() || (!is_packed_image && size > self.room()) {
            self.skip(name, SkipReason::TooLarge(Limit::TotalSize));
            return;
        }
        let data = match archive.read(entry, self.limits.max_image_size) {
            Ok(data) => data,
            Err(error) => {
                self.waste(size);
                self.skip(name, zip_skip_reason(error));
                return;
            }
        };
        if is_packed_image {
            match gunzip(&data, self.limits.max_image_size) {
                Ok(unpacked) => {
                    let images = self.report.images.len();
                    self.unpacked(name, unpacked.data, Packing::Zip);
                    if self.report.images.len() == images {
                        // Reading the member was for nothing too. Members
                        // may share their data, so this is not limited by
                        // the size of the archive.
                        self.waste(size);
                    }
                    return;
                }
                // Not gzip after all, but exactly the size of a disk image:
                // the same exception as for a file outside an archive.
                Err(_) if size == ADF_SIZE => {}
                Err(error) => {
                    self.waste(size.saturating_add(self.limits.max_image_size));
                    self.skip(name, gzip_skip_reason(error));
                    return;
                }
            }
        }
        self.image(name, name, data, Packing::Zip);
    }

    /// Decides about data that came out of the gzip file `packed_name`.
    fn unpacked(&mut self, packed_name: &str, data: Vec<u8>, packing: Packing) {
        if data.len() == ADF_SIZE {
            self.image(&plain_image_name(packed_name), packed_name, data, packing);
            return;
        }
        self.waste(data.len());
        let signature = &data[..data.len().min(SIGNATURE_SIZE)];
        let reason = if is_gzip(signature) || is_zip(signature) {
            SkipReason::Unsupported(UnsupportedFormat::NestedArchive)
        } else {
            reason_for_other_file(packed_name, signature, data.len())
        };
        self.skip(packed_name, reason);
    }

    /// Adds a disk image to the report under the name `name`, unless the
    /// total would grow too large. `file_name` is the name of the file the
    /// image came from, which is the name to report if it is left out.
    fn image(&mut self, name: &str, file_name: &str, data: Vec<u8>, packing: Packing) {
        debug_assert_eq!(data.len(), ADF_SIZE);
        if data.len() > self.room() {
            self.waste(data.len());
            self.skip(file_name, SkipReason::TooLarge(Limit::TotalSize));
            return;
        }
        self.report.images.push(FoundImage {
            name: name.to_owned(),
            data,
            kind: ImageKind::AdfDd,
            packing,
        });
    }
}

/// The reason to give for a file that is neither a disk image nor an
/// archive: step 3 and step 4 of the rules. `signature` is the beginning of
/// the file and `size` its full size.
fn reason_for_other_file(name: &str, signature: &[u8], size: usize) -> SkipReason {
    if signature.starts_with(DMS_SIGNATURE) {
        return SkipReason::Unsupported(UnsupportedFormat::Dms);
    }
    match SizeClass::of(size) {
        SizeClass::Empty => SkipReason::Empty,
        _ if has_extension(name, ".ipf") => SkipReason::Unsupported(UnsupportedFormat::Ipf),
        SizeClass::HighDensity => SkipReason::Unsupported(UnsupportedFormat::HighDensity),
        class if is_named_like_an_image(name) => SkipReason::WrongSize(class),
        _ => SkipReason::NotADiskImage,
    }
}

fn gzip_skip_reason(error: GzipError) -> SkipReason {
    match error {
        GzipError::TooLarge => SkipReason::TooLarge(Limit::ImageSize),
        other => SkipReason::Damaged(Damage::Gzip(other)),
    }
}

fn zip_skip_reason(error: ZipError) -> SkipReason {
    match error {
        ZipError::Zip64 => SkipReason::Unsupported(UnsupportedFormat::Zip64),
        ZipError::Split => SkipReason::Unsupported(UnsupportedFormat::SplitZip),
        ZipError::Encrypted => SkipReason::Unsupported(UnsupportedFormat::Encrypted),
        ZipError::UnsupportedMethod(method) => {
            SkipReason::Unsupported(UnsupportedFormat::CompressionMethod(method))
        }
        ZipError::TooManyEntries => SkipReason::TooLarge(Limit::ArchiveEntries),
        ZipError::TooLarge => SkipReason::TooLarge(Limit::ImageSize),
        other => SkipReason::Damaged(Damage::Zip(other)),
    }
}

/// Whether `name` ends with `extension`, capital and small letters meaning
/// the same.
fn has_extension(name: &str, extension: &str) -> bool {
    let (name, extension) = (name.as_bytes(), extension.as_bytes());
    name.len() >= extension.len()
        && name[name.len() - extension.len()..].eq_ignore_ascii_case(extension)
}

/// Whether the name says that the file is a disk image.
fn is_named_like_an_image(name: &str) -> bool {
    [".adf", ".adz", ".adf.gz"]
        .iter()
        .any(|extension| has_extension(name, extension))
}

/// The name of the plain image inside a gzip file with the name `name`:
/// `.adz` becomes `.adf`, and `.gz` is dropped.
fn plain_image_name(name: &str) -> String {
    // The extensions are ASCII, so cutting them off keeps `name` valid text.
    if has_extension(name, ".adz") {
        format!("{}.adf", &name[..name.len() - 4])
    } else if has_extension(name, ".gz") && name.len() > 3 {
        name[..name.len() - 3].to_owned()
    } else {
        name.to_owned()
    }
}
