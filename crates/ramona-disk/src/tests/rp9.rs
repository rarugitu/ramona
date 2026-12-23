//! RP9 packages (requirement LIB-17). Every package here is made up for the
//! tests, after Cloanto's published description of the format.

use crate::rp9::read_manifest;
use crate::testutil::{Random, ZipFile, dos_disk, gzip, zip};
use crate::{ADF_SIZE, ImportReport, Limits, SkipReason, UnsupportedFormat, inspect};
use crate::{SizeClass, inspect_with_limits};

const PNG: &[u8] = b"\x89PNG\r\n\x1A\nand so on";
const TITLE_PNG: &[u8] = b"\x89PNG\r\n\x1A\nthe title";

/// A manifest with this between the tags of `application`.
fn manifest(application: &str) -> String {
    format!(
        "\u{FEFF}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
         <rp9 xmlns=\"http://www.retroplatform.com\">\r\n\
         <requirements><host>Test</host><playerversion>2.2.0.0</playerversion></requirements>\r\n\
         <application score=\"100\">{application}</application>\r\n</rp9>\r\n"
    )
}

const FULL: &str = r#"
  <description><type>game</type><entity type="publisher">Nobody</entity>
    <title>Moon &amp; Rally: <![CDATA[<II>]]></title><year>1995</year><systemrom>120</systemrom></description>
  <configuration><system>a-500</system><!-- a <system>comment</system> --><rom>130</rom><video>ntsc</video>
    <compatibility>something</compatibility></configuration>
  <media><floppy priority="2">Disks/Second.adf</floppy><floppy priority="1">third.adf</floppy></media>
  <extras><image root="embedded" type="screen-title" priority="1">title.png</image>
    <image root="embedded" type="screen-running" width="160" priority="2">other.png</image>
    <image root="embedded" type="screen-running" priority="1">preview.png</image>
    <document type="help">help.txt</document></extras>"#;

fn package(application: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut members: Vec<ZipFile> = files
        .iter()
        .map(|(name, data)| ZipFile::deflated(name, data))
        .collect();
    members.push(ZipFile::deflated(
        "rp9-manifest.xml",
        manifest(application).as_bytes(),
    ));
    zip(&members)
}

fn names(report: &ImportReport) -> Vec<&str> {
    report.images.iter().map(|i| i.name.as_str()).collect()
}

fn skipped(report: &ImportReport) -> Vec<(&str, SkipReason)> {
    report
        .skipped
        .iter()
        .map(|s| (s.name.as_str(), s.reason))
        .collect()
}

#[test]
fn a_package_gives_its_disks_in_order_and_what_it_says_about_them() {
    let (first, second) = (dos_disk(0, b"First"), dos_disk(1, b"Second"));
    let data = package(
        FULL,
        &[
            ("disks/second.adf", &second),
            ("third.adf", &first),
            ("not-named.adf", &dos_disk(0, b"Other")),
            ("help.txt", b"Help"),
            ("title.png", TITLE_PNG),
            ("preview.png", PNG),
            ("other.png", TITLE_PNG),
        ],
    );
    // The content decides, not the name.
    for name in ["Moon.rp9", "MOON.RP9", "moon.zip"] {
        let report = inspect(name, &data);
        assert_eq!(names(&report), ["third.adf", "disks/second.adf"]);
        assert!(report.images[0].data == first && report.images[1].data == second);
        assert_eq!(skipped(&report), []);
        let package = report.package.expect("a package");
        assert_eq!(package.title.as_deref(), Some("Moon & Rally: <II>"));
        assert_eq!(package.system.as_deref(), Some("a-500"));
        assert_eq!(package.rom.as_deref(), Some("130"));
        assert_eq!(package.video.as_deref(), Some("ntsc"));
        assert_eq!(package.picture.as_deref(), Some(PNG));
    }
}

#[test]
fn everything_but_the_disks_may_be_missing() {
    let disk = dos_disk(0, b"Only");
    let media = "<media><floppy>only.adz</floppy><floppy>ONLY.ADZ</floppy></media>";
    let report = inspect("a.rp9", &package(media, &[("only.adz", &gzip(&disk))]));
    assert_eq!(names(&report), ["only.adf"], "named twice and taken once");
    assert_eq!(report.package, Some(crate::PackageInfo::default()));

    // The description names a Kickstart if the configuration does not, and
    // the picture has a name of its own (KB 19-108). One that is no picture
    // is passed over.
    let text = format!(
        "<description><systemrom>204</systemrom></description>{media}\
         <extras><image type=\"screen-running\">fake.png</image></extras>"
    );
    let files: [(&str, &[u8]); 3] = [
        ("only.adz", &gzip(&disk)),
        ("fake.png", b"no picture"),
        ("rp9-preview.png", PNG),
    ];
    let package = inspect("a.rp9", &package(&text, &files))
        .package
        .expect("a package");
    assert_eq!(package.rom.as_deref(), Some("204"));
    assert_eq!(package.picture.as_deref(), Some(PNG));
}

#[test]
fn a_title_without_floppy_disks_is_left_out_with_one_reason() {
    for (media, format) in [
        (
            "<harddrive priority=\"1\">a.hdf</harddrive><harddrive>b.hdf</harddrive><cd>c.iso</cd>",
            UnsupportedFormat::HardDisk,
        ),
        ("<cd>c.iso</cd>", UnsupportedFormat::NoFloppy),
        ("<tape>c.tap</tape>", UnsupportedFormat::NoFloppy),
        ("", UnsupportedFormat::NoFloppy),
    ] {
        let data = package(
            &format!("<description><title>X</title></description><media>{media}</media>"),
            &[("a.hdf", &[0; 2048]), ("rp9-preview.png", PNG)],
        );
        let report = inspect("X.rp9", &data);
        assert!(report.images.is_empty() && report.package.is_none());
        assert_eq!(
            skipped(&report),
            [("X.rp9", SkipReason::Unsupported(format))]
        );
    }
    // With a floppy disk as well, that one is taken.
    let disk = dos_disk(0, b"Boot");
    let media = "<media><floppy>a.adf</floppy><harddrive>a.hdf</harddrive></media>";
    let report = inspect("X.rp9", &package(media, &[("a.adf", &disk)]));
    assert_eq!(names(&report), ["a.adf"]);
    assert_eq!(report.skipped.len(), 1);
}

#[test]
fn a_disk_that_is_not_there_or_not_right_is_reported() {
    let disk = dos_disk(0, b"Good");
    let media = "<media><floppy>gone.adf</floppy><floppy root=\"absolute\">good.adf</floppy>\
                 <floppy>good.adf</floppy><floppy>short.adf</floppy></media>";
    let report = inspect(
        "X.rp9",
        &package(media, &[("good.adf", &disk), ("short.adf", &disk[..1024])]),
    );
    assert_eq!(names(&report), ["good.adf"]);
    let missing = ADF_SIZE - 1024;
    assert_eq!(
        skipped(&report),
        [
            ("gone.adf", SkipReason::Missing),
            ("good.adf", SkipReason::Missing),
            (
                "short.adf",
                SkipReason::WrongSize(SizeClass::Short { missing })
            ),
        ]
    );
}

#[test]
fn a_package_without_a_readable_manifest_is_an_archive() {
    let disk = dos_disk(0, b"Plain");
    let archive = zip(&[ZipFile::deflated("disk.adf", &disk)]);
    let report = inspect("Game.rp9", &archive);
    assert_eq!(names(&report), ["disk.adf"]);
    assert_eq!(report.package, None);
    let archive = zip(&[
        ZipFile::deflated("disk.adf", &disk),
        ZipFile::stored("rp9-manifest.xml", b"<rp9><application>"),
    ]);
    let report = inspect("Game.rp9", &archive);
    assert_eq!((names(&report).len(), report.package.is_none()), (1, true));
    assert_eq!(
        skipped(&inspect("x.rp9", b"text")),
        [("x.rp9", SkipReason::NotADiskImage)]
    );
}

#[test]
fn what_is_not_well_formed_is_refused() {
    let title = |text: &str| read_manifest(text.as_bytes()).map(|m| m.title);
    let wrap = |title: &str| {
        format!(
            "<r:rp9><r:application><description><title a='>' b = \"/\">{title}</title ></description></r:application></r:rp9>"
        )
    };
    assert_eq!(
        title(&wrap(" A \n B&#33;&#x41; &nope; & ")),
        Some(Some("A B!A &nope; &".into()))
    );
    assert_eq!(title(&wrap("")), Some(None));
    assert_eq!(title("<rp9/>"), Some(None));
    let long = title(&wrap(&"é".repeat(5000))).flatten().expect("a title");
    assert_eq!(long.chars().count(), 256);
    for text in [
        "",
        "text",
        "<rp9>",
        "<rp9></other>",
        "<other></other>",
        "<rp9/><rp9/>",
        "<rp9/>text",
        "<rp9 a></rp9>",
        "<rp9 a=b></rp9>",
        "<rp9 a=\"b></rp9>",
        "<rp9><!-- </rp9>",
        "<rp9><![CDATA[ </rp9>",
        "<rp9",
        "< rp9/>",
        "<!DOCTYPE rp9 [<!ENTITY a \"b\">]><rp9/>",
    ] {
        assert_eq!(title(text), None, "{text}");
    }
    let deep = format!("<rp9>{}{}</rp9>", "<a>".repeat(40), "</a>".repeat(40));
    assert_eq!(title(&deep), None);
}

#[test]
fn damaged_manifests_and_packages_never_panic() {
    let mut random = Random::new(0x5250_3921);
    let good = manifest(FULL).into_bytes();
    assert!(read_manifest(&good).is_some());
    for _ in 0..20_000 {
        let mut data = good.clone();
        for _ in 0..=random.below(4) {
            let at = random.below(data.len());
            match random.below(4) {
                0 => data[at] = random.byte(),
                1 => data[at] = b"<>/&;\"'=! ?-"[random.below(12)],
                2 => data.truncate(at + 1),
                _ => {
                    data.remove(at);
                    if data.is_empty() {
                        data.push(b'<');
                    }
                }
            }
        }
        if let Some(found) = read_manifest(&data) {
            assert!(found.title.is_none_or(|title| title.chars().count() <= 256));
        }
    }
    let limits = Limits {
        max_image_size: 2 * ADF_SIZE,
        max_archive_entries: 16,
        max_total_size: ADF_SIZE,
    };
    let two = package(
        "<media><floppy>a.adf</floppy><floppy>b.adf</floppy></media>",
        &[("a.adf", &dos_disk(0, b"A")), ("b.adf", &dos_disk(0, b"B"))],
    );
    let report = inspect_with_limits("X.rp9", &two, &limits);
    assert_eq!((report.images.len(), report.skipped.len()), (1, 1));
}

#[test]
fn a_floppy_whose_name_is_in_the_old_character_set_is_found() {
    // The manifest is UTF-8; the archive has the name in code page 437.
    let disk = dos_disk(0, b"South");
    let mut floppy = ZipFile::deflated("x", &disk);
    floppy.name = b"S\x81d.adf".to_vec();
    let text = manifest("<media><floppy>S\u{FC}d.adf</floppy></media>");
    let data = zip(&[
        floppy,
        ZipFile::deflated("rp9-manifest.xml", text.as_bytes()),
    ]);
    let report = inspect("South.rp9", &data);
    assert_eq!(names(&report), ["S\u{FC}d.adf"]);
    assert_eq!(skipped(&report), []);
}
