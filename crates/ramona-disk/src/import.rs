//! The import of game disk images (requirements LIB-1 and LIB-3).
//!
//! [`inspect`] takes one file as the user supplied it and reports which disk
//! images it holds and what was left out, with the reason.

use std::fmt;

use crate::adf::{ADF_HD_SIZE, ADF_SIZE, SizeClass};
use crate::gzip::{GzipError, gunzip, is_gzip};
use crate::rp9::{
    DEFAULT_PICTURE, MANIFEST_NAME, MAX_MANIFEST_SIZE, Manifest, Reference, read_manifest,
};
use crate::zip::{METHOD_DEFLATED, METHOD_STORED, ZipArchive, ZipEntry, ZipError, is_zip};

/// The text a DMS file starts with. DMS is a compressed disk format that is
/// planned for after version 1.0.
const DMS_SIGNATURE: &[u8; 4] = b"DMS!";

/// How many bytes are enough to recognise a file by its signature.
const SIGNATURE_SIZE: usize = 4;

/// What each further member of a gzip file counts as decompressed in vain. A
/// member costs work even if it is empty.
const WASTE_PER_MEMBER: usize = 64 * 1024;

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
    /// The title of an RP9 package comes on a hard disk, which Ramona does
    /// not have. Support is planned for after version 1.0.
    HardDisk,
    /// The title of an RP9 package has no floppy disk: it comes on a CD or a
    /// tape, or without anything.
    NoFloppy,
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
    /// The manifest of an RP9 package names the file, and the package does
    /// not hold it.
    Missing,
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
                UnsupportedFormat::HardDisk => {
                    "Unsupported format: the title is on a hard disk, and hard disks are not supported yet."
                }
                UnsupportedFormat::NoFloppy => {
                    "Unsupported format: the title is not on floppy disks."
                }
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
            SkipReason::Missing => {
                f.write_str("The package names this file and does not hold it.")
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

/// What the manifest of an RP9 package says about its title (requirement
/// LIB-17), in the words of the manifest.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct PackageInfo {
    /// The title.
    pub title: Option<String>,
    /// The model of the machine, such as `a-1200`.
    pub system: Option<String>,
    /// The version of the Kickstart, such as `310`.
    pub rom: Option<String>,
    /// The television standard.
    pub video: Option<String>,
    /// A picture of the title: a PNG or JPEG file.
    pub picture: Option<Vec<u8>>,
}

impl fmt::Debug for PackageInfo {
    /// Leaves out the data of the picture.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PackageInfo")
            .field("title", &self.title)
            .field("system", &self.system)
            .field("rom", &self.rom)
            .field("video", &self.video)
            .field("picture", &self.picture.as_ref().map(Vec::len))
            .finish()
    }
}

/// What [`inspect`] found in one file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImportReport {
    /// The disk images, in the order in which they were found.
    pub images: Vec<FoundImage>,
    /// What was left out, and why.
    pub skipped: Vec<SkippedItem>,
    /// For an RP9 package: what it says about its title. Its images are then
    /// in the order in which the title uses them.
    pub package: Option<PackageInfo>,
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
///    archive inside an archive is not opened. An archive with a readable
///    `rp9-manifest.xml` is an RP9 package: the floppy disks that the
///    manifest names are taken, in its order, and what else is in the
///    package is no concern of the import.
/// 2. A file of exactly 901,120 bytes is a standard double-density disk
///    image. This also holds for a file that looked like gzip or ZIP in
///    step 1 but could not be read as such: a disk image may start with any
///    bytes.
/// 3. A file that starts with `DMS!` is a DMS file, which is not supported.
/// 4. Any other file is not a disk image. The report is more specific where
///    it can be: a file of 1,802,240 bytes is a high-density image, and a
///    file named `.adf`, `.adz` or `.adf.gz` has the wrong size.
///
/// The file name is used for the wording in step 4 only.
///
/// # Safety against hostile files
///
/// The function never panics, whatever the input. Decompression stops with
/// an error as soon as a file would grow beyond [`Limits::max_image_size`],
/// archives with more than [`Limits::max_archive_entries`] entries are
/// refused, and no more than [`Limits::max_total_size`] bytes of disk images
/// are returned. Inside an archive only files that can be disk images are
/// decompressed in full; of the others only the first bytes are looked at.
/// The work spent on files that turn out to be damaged is limited as well,
/// also if they hold next to nothing (see [`gunzip`] and
/// [`InflateError::TooManyBlocks`](crate::inflate::InflateError::TooManyBlocks)):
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
                Ok(archive) => match self.manifest(&archive) {
                    Some(manifest) => self.package(name, &archive, manifest),
                    None => {
                        for entry in archive.entries() {
                            self.zip_entry(&archive, entry);
                        }
                    }
                },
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

    /// The manifest, if the archive is an RP9 package that can be read as
    /// one.
    fn manifest(&mut self, archive: &ZipArchive<'_>) -> Option<Manifest> {
        let entry = find_entry(archive, MANIFEST_NAME)?;
        read_manifest(&archive.read(entry, MAX_MANIFEST_SIZE).ok()?)
    }

    /// Takes the floppy disks of an RP9 package, and what it says about its
    /// title. `name` is the name of the package.
    fn package(&mut self, name: &str, archive: &ZipArchive<'_>, manifest: Manifest) {
        let mut taken: Vec<&str> = Vec::new();
        for floppy in &manifest.floppies {
            let path = floppy.path.as_str();
            match find_reference(archive, floppy) {
                Some(entry) if taken.contains(&entry.name.as_str()) => {}
                Some(entry) => {
                    taken.push(&entry.name);
                    self.zip_entry(archive, entry);
                }
                None => self.skip(path, SkipReason::Missing),
            }
        }
        // One line for the title, however many of them there are.
        if manifest.hard_disk {
            self.skip(name, SkipReason::Unsupported(UnsupportedFormat::HardDisk));
        } else if manifest.other_media || manifest.floppies.is_empty() {
            self.skip(name, SkipReason::Unsupported(UnsupportedFormat::NoFloppy));
        }
        if self.report.images.is_empty() {
            return;
        }
        let picture = manifest
            .pictures
            .iter()
            .filter_map(|picture| find_reference(archive, picture))
            .chain(find_entry(archive, DEFAULT_PICTURE))
            .find_map(|entry| self.picture(archive, entry));
        self.report.package = Some(PackageInfo {
            title: manifest.title,
            system: manifest.system,
            rom: manifest.rom,
            video: manifest.video,
            picture,
        });
    }

    /// Reads a picture of a package. One that cannot be read is no loss that
    /// has to be reported.
    fn picture(&mut self, archive: &ZipArchive<'_>, entry: &ZipEntry) -> Option<Vec<u8>> {
        if self.has_wasted_too_much() {
            return None;
        }
        let data = archive.read(entry, self.limits.max_image_size).ok();
        let picture = data.filter(|data| is_picture(data));
        if picture.is_none() {
            self.waste((entry.uncompressed_size as usize).min(self.limits.max_image_size));
        }
        picture
    }

    /// Examines one file of a ZIP archive.
    fn zip_entry(&mut self, archive: &ZipArchive<'_>, entry: &ZipEntry) {
        let name = entry.name.as_str();
        if entry.is_directory() {
            // A folder is not a file that was left out.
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
                    self.waste((unpacked.members - 1) * WASTE_PER_MEMBER);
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

/// The file of an archive with this path. Capital and small letters mean the
/// same, as on the systems that packages are made on, and so do the two kinds
/// of slashes.
fn find_entry<'a>(archive: &'a ZipArchive<'_>, path: &str) -> Option<&'a ZipEntry> {
    let same = |a: u8, b: u8| {
        a.eq_ignore_ascii_case(&b) || (matches!(a, b'/' | b'\\') && matches!(b, b'/' | b'\\'))
    };
    archive.entries().iter().find(|entry| {
        entry.name.len() == path.len()
            && entry
                .name
                .bytes()
                .zip(path.bytes())
                .all(|(a, b)| same(a, b))
    })
}

fn find_reference<'a>(archive: &'a ZipArchive<'_>, file: &Reference) -> Option<&'a ZipEntry> {
    if file.embedded {
        find_entry(archive, &file.path)
    } else {
        None
    }
}

/// Whether a file is a PNG or JPEG picture, by its signature.
fn is_picture(data: &[u8]) -> bool {
    data.starts_with(b"\x89PNG\r\n\x1A\n") || data.starts_with(b"\xFF\xD8\xFF")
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
