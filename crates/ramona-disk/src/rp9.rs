//! The manifest of an RP9 package (requirement LIB-17).
//!
//! An RP9 package is a ZIP archive with one title in it: disk images,
//! pictures, and the XML file `rp9-manifest.xml`, which describes them.
//! Sources, all published by Cloanto: "RP9 File Format Information"
//! (<https://www.retroplatform.com/kb/15-122>), "RP9 Manifest Examples and
//! Test Cases" (<https://www.retroplatform.com/kb/19-109>), "RP9 Preview
//! Images" (<https://www.retroplatform.com/kb/19-108>) and the XML schema
//! (<https://www.retroplatform.com/xsd/rp9.xsd>). The schema lacks what
//! later packages have: the attributes `priority` and `root`, the element
//! `systemrom`, and `extras` with its pictures.
//!
//! [`read_manifest`] takes what Ramona has a use for and passes over the
//! rest. The XML reader knows the part of XML that such a file needs:
//! elements, attributes, text, CDATA, comments, processing instructions, and
//! the predefined and numeric entities. A document type declaration is
//! refused, and with it every entity a file could define for itself.

/// The name of the manifest in the archive.
pub(crate) const MANIFEST_NAME: &str = "rp9-manifest.xml";
/// The picture of a package whose manifest names none (KB 19-108).
pub(crate) const DEFAULT_PICTURE: &str = "rp9-preview.png";
/// The largest manifest that is read. Real ones have a few kilobytes.
pub(crate) const MAX_MANIFEST_SIZE: usize = 256 * 1024;
/// The most elements inside each other. The schema needs five.
const MAX_DEPTH: usize = 32;
/// The most characters that are kept of a text.
const MAX_TEXT: usize = 256;

/// A file that the manifest names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Reference {
    /// The path as the manifest has it.
    pub path: String,
    /// Whether the file is in the package, and not somewhere on the
    /// computer the package was made on (KB 19-112).
    pub embedded: bool,
    /// Its place among those of its kind, counted from 1.
    priority: u32,
}

/// What a manifest says, as far as Ramona has a use for it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Manifest {
    pub title: Option<String>,
    pub system: Option<String>,
    pub rom: Option<String>,
    pub video: Option<String>,
    /// The floppy disks, in the order in which the title uses them.
    pub floppies: Vec<Reference>,
    /// The title comes with a hard disk.
    pub hard_disk: bool,
    /// The title comes with a CD, a tape or a snapshot.
    pub other_media: bool,
    /// Pictures of the screen, the one to show first in front.
    pub pictures: Vec<Reference>,
}

/// An element that is open.
struct Open {
    /// Its name without a namespace prefix.
    name: String,
    attributes: Vec<(String, String)>,
    text: String,
}

impl Open {
    fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    fn reference(&self) -> Reference {
        Reference {
            path: self.text.trim().to_owned(),
            embedded: self
                .attribute("root")
                .is_none_or(|root| root.eq_ignore_ascii_case("embedded")),
            priority: self
                .attribute("priority")
                .and_then(|value| value.trim().parse().ok())
                .unwrap_or(u32::MAX),
        }
    }
}

/// Reads a manifest. `None`: it is not well-formed, or not the manifest of
/// an RP9 package.
pub(crate) fn read_manifest(data: &[u8]) -> Option<Manifest> {
    let data = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data);
    let text = String::from_utf8_lossy(data);
    let mut found = Found::default();
    let mut open: Vec<Open> = Vec::new();
    let mut rest: &str = &text;
    let mut finished = false;

    while !rest.is_empty() {
        let Some(at) = rest.find('<') else {
            // Only space may follow the last element.
            if !rest.trim().is_empty() {
                return None;
            }
            break;
        };
        let (before, markup) = rest.split_at(at);
        match open.last_mut() {
            Some(element) => push_text(&mut element.text, &decode(before)),
            None if before.trim().is_empty() => {}
            None => return None,
        }
        if let Some(after) = markup.strip_prefix("<!--") {
            rest = after.split_once("-->")?.1;
        } else if let Some(after) = markup.strip_prefix("<![CDATA[") {
            let (content, after) = after.split_once("]]>")?;
            push_text(&mut open.last_mut()?.text, content);
            rest = after;
        } else if let Some(after) = markup.strip_prefix("<?") {
            rest = after.split_once("?>")?.1;
        } else if markup.starts_with("<!") {
            return None;
        } else if let Some(after) = markup.strip_prefix("</") {
            let (name, after) = after.split_once('>')?;
            let element = open.pop()?;
            if local_name(name.trim_end()) != element.name {
                return None;
            }
            found.close(&open, &element);
            finished = open.is_empty();
            rest = after;
        } else {
            // A second element beside the outermost one is not XML.
            if finished || open.len() >= MAX_DEPTH {
                return None;
            }
            let (element, is_empty, after) = start_tag(&markup[1..])?;
            if open.is_empty() && element.name != "rp9" {
                return None;
            }
            if is_empty {
                found.close(&open, &element);
                finished = open.is_empty();
            } else {
                open.push(element);
            }
            rest = after;
        }
    }
    finished.then(|| found.finish())
}

/// What was found so far.
#[derive(Default)]
struct Found {
    manifest: Manifest,
    /// The Kickstart that the description names. The one of the
    /// configuration goes before it.
    system_rom: Option<String>,
    title_pictures: Vec<Reference>,
}

impl Found {
    /// Takes note of an element that ends. `open` are those around it.
    fn close(&mut self, open: &[Open], element: &Open) {
        let mut around = open.iter().map(|outer| outer.name.as_str());
        if around.next() != Some("rp9") || around.next() != Some("application") {
            return;
        }
        let (Some(part), None) = (around.next(), around.next()) else {
            return;
        };
        let manifest = &mut self.manifest;
        let words = || {
            let text = element
                .text
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            (!text.is_empty()).then_some(text)
        };
        match (part, element.name.as_str()) {
            ("description", "title") => manifest.title = words(),
            ("description", "systemrom") => self.system_rom = words(),
            ("configuration", "system") => manifest.system = words(),
            ("configuration", "rom") => manifest.rom = words(),
            ("configuration", "video") => manifest.video = words(),
            ("media", "floppy") => manifest.floppies.push(element.reference()),
            ("media", "harddrive") => manifest.hard_disk = true,
            ("media", "cd" | "tape" | "snapshot") => manifest.other_media = true,
            ("extras", "image") => match element.attribute("type") {
                Some("screen-running") => manifest.pictures.push(element.reference()),
                Some("screen-title") => self.title_pictures.push(element.reference()),
                _ => {}
            },
            _ => {}
        }
    }

    fn finish(self) -> Manifest {
        let mut manifest = self.manifest;
        let mut titles = self.title_pictures;
        // Stable: those without a priority stay in the order of the file.
        manifest.floppies.sort_by_key(|floppy| floppy.priority);
        manifest.pictures.sort_by_key(|picture| picture.priority);
        titles.sort_by_key(|picture| picture.priority);
        manifest.pictures.append(&mut titles);
        manifest.rom = manifest.rom.or(self.system_rom);
        manifest
    }
}

/// Reads a start tag from behind its `<`: the element, whether it ends at
/// once, and what follows.
fn start_tag(text: &str) -> Option<(Open, bool, &str)> {
    let end = text.find(|c: char| c.is_whitespace() || c == '/' || c == '>')?;
    let (name, mut rest) = text.split_at(end);
    if name.is_empty() {
        return None;
    }
    let mut element = Open {
        name: local_name(name).to_owned(),
        attributes: Vec::new(),
        text: String::new(),
    };
    loop {
        rest = rest.trim_start();
        if let Some(after) = rest.strip_prefix("/>") {
            return Some((element, true, after));
        }
        if let Some(after) = rest.strip_prefix('>') {
            return Some((element, false, after));
        }
        let (key, after) = rest.split_once('=')?;
        let key = key.trim_end();
        if key.is_empty() || key.contains(|c: char| c.is_whitespace() || "<>/\"'".contains(c)) {
            return None;
        }
        let after = after.trim_start();
        let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let (value, after) = after[1..].split_once(quote)?;
        element.attributes.push((key.to_owned(), decode(value)));
        rest = after;
    }
}

fn local_name(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

fn push_text(text: &mut String, more: &str) {
    let room = MAX_TEXT.saturating_sub(text.chars().count());
    text.extend(more.chars().take(room));
}

/// Puts the characters in the place of the entities. One that is not known
/// stays as it is written.
fn decode(text: &str) -> String {
    let mut decoded = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        decoded.push_str(&rest[..at]);
        rest = &rest[at..];
        // The longest one, `&#x10FFFF;`, has ten characters.
        let entity = rest
            .bytes()
            .take(12)
            .position(|byte| byte == b';')
            .and_then(|end| Some((entity(&rest[1..end])?, end + 1)));
        let (character, length) = entity.unwrap_or(('&', 1));
        decoded.push(character);
        rest = &rest[length..];
    }
    decoded.push_str(rest);
    decoded
}

fn entity(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix('x') {
                Some(hex) => u32::from_str_radix(hex, 16),
                None => number.parse(),
            };
            char::from_u32(code.ok()?).filter(|c| !c.is_control() || c.is_whitespace())
        }
    }
}
