//! A small writer for JSON text (RFC 8259).
//!
//! It produces documents only; nothing in the core reads JSON. The writer
//! keeps track of where commas go, so callers just emit keys and values in
//! order.

/// Builds one JSON document in a `String`.
#[derive(Debug, Default)]
pub struct JsonWriter {
    out: String,
    /// One entry per open object or array: `true` once it has a member, so
    /// that the next one is preceded by a comma.
    has_member: Vec<bool>,
    /// A key was just written, so the next value follows it directly.
    after_key: bool,
}

impl JsonWriter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Ends the document and returns its text.
    ///
    /// # Panics
    ///
    /// If an object or array is still open: that is a mistake in the caller.
    pub fn finish(self) -> String {
        assert!(
            self.has_member.is_empty() && !self.after_key,
            "JSON document is not complete"
        );
        self.out
    }

    /// Writes the comma that separates this value from the one before it.
    fn before_value(&mut self) {
        if self.after_key {
            self.after_key = false;
            return;
        }
        if let Some(has_member) = self.has_member.last_mut() {
            if *has_member {
                self.out.push(',');
            }
            *has_member = true;
        }
    }

    pub fn begin_object(&mut self) -> &mut Self {
        self.before_value();
        self.out.push('{');
        self.has_member.push(false);
        self
    }

    pub fn end_object(&mut self) -> &mut Self {
        assert!(!self.after_key, "JSON key without a value");
        self.has_member.pop().expect("no JSON object is open");
        self.out.push('}');
        self
    }

    pub fn begin_array(&mut self) -> &mut Self {
        self.before_value();
        self.out.push('[');
        self.has_member.push(false);
        self
    }

    pub fn end_array(&mut self) -> &mut Self {
        self.has_member.pop().expect("no JSON array is open");
        self.out.push(']');
        self
    }

    /// Writes the name of the next member of the open object.
    pub fn key(&mut self, name: &str) -> &mut Self {
        self.before_value();
        write_string(&mut self.out, name);
        self.out.push(':');
        self.after_key = true;
        self
    }

    pub fn string(&mut self, value: &str) -> &mut Self {
        self.before_value();
        write_string(&mut self.out, value);
        self
    }

    pub fn number(&mut self, value: u64) -> &mut Self {
        self.before_value();
        self.out.push_str(&value.to_string());
        self
    }

    pub fn boolean(&mut self, value: bool) -> &mut Self {
        self.before_value();
        self.out.push_str(if value { "true" } else { "false" });
        self
    }

    pub fn null(&mut self) -> &mut Self {
        self.before_value();
        self.out.push_str("null");
        self
    }

    /// A number, or `null` when there is none.
    pub fn optional_number(&mut self, value: Option<u64>) -> &mut Self {
        match value {
            Some(number) => self.number(number),
            None => self.null(),
        }
    }

    /// A string, or `null` when there is none.
    pub fn optional_string(&mut self, value: Option<&str>) -> &mut Self {
        match value {
            Some(text) => self.string(text),
            None => self.null(),
        }
    }
}

/// Appends `text` as a JSON string, with quotes.
///
/// RFC 8259, section 7: the quotation mark, the reverse solidus and the
/// control characters U+0000 to U+001F must be escaped. Everything else is
/// written as it is, which is valid because a Rust `str` is always UTF-8.
fn write_string(out: &mut String, text: &str) {
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            control if u32::from(control) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", u32::from(control)));
            }
            other => out.push(other),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    fn string(text: &str) -> String {
        let mut writer = JsonWriter::new();
        writer.string(text);
        writer.finish()
    }

    #[test]
    fn plain_text_is_quoted() {
        assert_eq!(string("Kickstart 1.3"), r#""Kickstart 1.3""#);
        assert_eq!(string(""), r#""""#);
    }

    #[test]
    fn quote_and_backslash_are_escaped() {
        assert_eq!(string(r#"a "b" c"#), r#""a \"b\" c""#);
        assert_eq!(string(r"C:\rom"), r#""C:\\rom""#);
    }

    #[test]
    fn control_characters_are_escaped() {
        assert_eq!(string("a\nb\rc\td"), r#""a\nb\rc\td""#);
        assert_eq!(string("\u{08}\u{0C}"), r#""\b\f""#);
        assert_eq!(string("\u{00}\u{01}\u{1F}"), r#""\u0000\u0001\u001f""#);
    }

    #[test]
    fn every_control_character_is_escaped() {
        for code in 0u32..0x20 {
            let character = char::from_u32(code).unwrap();
            let text = string(&character.to_string());
            assert!(
                text.chars().all(|c| u32::from(c) >= 0x20),
                "U+{code:04X} was written unescaped"
            );
            assert!(text.starts_with("\"\\"), "U+{code:04X}: {text}");
        }
    }

    #[test]
    fn other_characters_are_kept() {
        // The solidus and DEL need no escape, and neither does anything
        // outside ASCII.
        assert_eq!(string("a/b\u{7F}"), "\"a/b\u{7F}\"");
        assert_eq!(string("zażółć gęślą jaźń"), "\"zażółć gęślą jaźń\"");
        assert_eq!(string("\u{2028}😀"), "\"\u{2028}😀\"");
    }

    #[test]
    fn objects_get_their_commas() {
        let mut writer = JsonWriter::new();
        writer
            .begin_object()
            .key("a")
            .number(1)
            .key("b")
            .string("two")
            .key("c")
            .null()
            .end_object();
        assert_eq!(writer.finish(), r#"{"a":1,"b":"two","c":null}"#);
    }

    #[test]
    fn arrays_get_their_commas() {
        let mut writer = JsonWriter::new();
        writer
            .begin_array()
            .number(1)
            .string("x")
            .null()
            .end_array();
        assert_eq!(writer.finish(), r#"[1,"x",null]"#);
    }

    #[test]
    fn booleans() {
        let mut writer = JsonWriter::new();
        writer
            .begin_array()
            .boolean(true)
            .boolean(false)
            .end_array();
        assert_eq!(writer.finish(), "[true,false]");
    }

    #[test]
    fn empty_containers() {
        let mut writer = JsonWriter::new();
        writer.begin_object().end_object();
        assert_eq!(writer.finish(), "{}");

        let mut writer = JsonWriter::new();
        writer.begin_array().end_array();
        assert_eq!(writer.finish(), "[]");
    }

    #[test]
    fn nesting() {
        let mut writer = JsonWriter::new();
        writer
            .begin_object()
            .key("list")
            .begin_array()
            .begin_object()
            .key("n")
            .number(1)
            .end_object()
            .begin_object()
            .end_object()
            .begin_array()
            .end_array()
            .end_array()
            .key("after")
            .optional_string(Some("x"))
            .key("none")
            .optional_string(None)
            .key("count")
            .optional_number(Some(7))
            .key("no-count")
            .optional_number(None)
            .end_object();
        assert_eq!(
            writer.finish(),
            r#"{"list":[{"n":1},{},[]],"after":"x","none":null,"count":7,"no-count":null}"#
        );
    }

    #[test]
    fn keys_are_escaped_too() {
        let mut writer = JsonWriter::new();
        writer.begin_object().key("a\"b").number(0).end_object();
        assert_eq!(writer.finish(), r#"{"a\"b":0}"#);
    }

    #[test]
    fn large_numbers_are_written_in_full() {
        let mut writer = JsonWriter::new();
        writer.number(u64::MAX);
        assert_eq!(writer.finish(), "18446744073709551615");
    }

    #[test]
    #[should_panic(expected = "not complete")]
    fn an_open_object_cannot_be_finished() {
        let mut writer = JsonWriter::new();
        writer.begin_object();
        let _ = writer.finish();
    }

    #[test]
    #[should_panic(expected = "key without a value")]
    fn a_key_needs_a_value() {
        let mut writer = JsonWriter::new();
        writer.begin_object().key("a").end_object();
    }
}
