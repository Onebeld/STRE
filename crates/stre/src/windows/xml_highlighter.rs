use std::ops::Range;

use gpui::{Context, FontStyle, FontWeight, HighlightStyle, Hsla, SharedString, Window, rgb};
use gpui_base::input::{EditorState, FoldRange, HighlightStyleResolver, InputEdit, InputHighlighter, Rope};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XmlTokenKind {
    Bracket,
    Tag,
    Attribute,
    Operator,
    String,
    Comment,
    ProcessingInstruction,
    Doctype,
    Cdata,
    Entity,
    Number,
}

impl XmlTokenKind {
    pub const fn scope(self) -> &'static str {
        match self {
            Self::Bracket => "xml.bracket",
            Self::Tag => "xml.tag",
            Self::Attribute => "xml.attr",
            Self::Operator => "xml.operator",
            Self::String => "xml.string",
            Self::Comment => "xml.comment",
            Self::ProcessingInstruction => "xml.pi",
            Self::Doctype => "xml.doctype",
            Self::Cdata => "xml.cdata",
            Self::Entity => "xml.entity",
            Self::Number => "xml.number",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XmlToken {
    pub range: Range<usize>,
    pub kind: XmlTokenKind,
}

/// Theme-aware `HighlightStyleResolver` for XML tokens.
pub struct XmlHighlightTheme {
    is_dark: bool,
}

impl XmlHighlightTheme {
    pub fn new(is_dark: bool) -> Self {
        Self { is_dark }
    }
}

impl HighlightStyleResolver for XmlHighlightTheme {
    fn style(&self, name: &str) -> Option<HighlightStyle> {
        let style = if self.is_dark {
            match name {
                "xml.bracket" => color_style(0x808080),
                "xml.tag" => HighlightStyle {
                    color: Some(Hsla::from(rgb(0x569CD6))),
                    font_weight: Some(FontWeight::MEDIUM),
                    ..Default::default()
                },
                "xml.attr" => color_style(0x9CDCFE),
                "xml.operator" => color_style(0xD4D4D4),
                "xml.string" => color_style(0xCE9178),
                "xml.comment" => HighlightStyle {
                    color: Some(Hsla::from(rgb(0x6A9955))),
                    font_style: Some(FontStyle::Italic),
                    ..Default::default()
                },
                "xml.pi" => color_style(0xC586C0),
                "xml.doctype" => color_style(0xC586C0),
                "xml.cdata" => color_style(0xD7BA7D),
                "xml.entity" => color_style(0x4EC9B0),
                "xml.number" => color_style(0xB5CEA8),
                _ => return None,
            }
        } else {
            match name {
                "xml.bracket" => color_style(0x6E7781),
                "xml.tag" => HighlightStyle {
                    color: Some(Hsla::from(rgb(0x0550AE))),
                    font_weight: Some(FontWeight::MEDIUM),
                    ..Default::default()
                },
                "xml.attr" => color_style(0x953800),
                "xml.operator" => color_style(0x24292F),
                "xml.string" => color_style(0x0A3069),
                "xml.comment" => HighlightStyle {
                    color: Some(Hsla::from(rgb(0x116329))),
                    font_style: Some(FontStyle::Italic),
                    ..Default::default()
                },
                "xml.pi" => color_style(0x8250DF),
                "xml.doctype" => color_style(0x8250DF),
                "xml.cdata" => color_style(0x7D4E00),
                "xml.entity" => color_style(0x1B7C83),
                "xml.number" => color_style(0x0550AE),
                _ => return None,
            }
        };
        Some(style)
    }
}

fn color_style(hex: u32) -> HighlightStyle {
    HighlightStyle {
        color: Some(Hsla::from(rgb(hex))),
        ..Default::default()
    }
}

/// Incremental-interface XML syntax highlighter and fold provider for `gpui_base::input::EditorState`.
#[derive(Default)]
pub struct XmlHighlighter {
    tokens: Vec<XmlToken>,
    folds: Vec<FoldRange>,
}

impl InputHighlighter for XmlHighlighter {
    fn language(&self) -> SharedString {
        "xml".into()
    }

    fn update(
        &mut self,
        _edit: Option<InputEdit>,
        text: &Rope,
        folding: bool,
        _window: &mut Window,
        _cx: &mut Context<EditorState>,
    ) {
        let src = text.to_string();
        let (tokens, folds) = tokenize_xml(&src);
        self.tokens = tokens;
        self.folds = if folding { folds } else { Vec::new() };
    }

    fn styles(
        &self,
        range: &Range<usize>,
        resolver: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        if range.is_empty() {
            return Vec::new();
        }

        let mut result = Vec::new();
        let mut cursor = range.start;
        let start_idx = self.tokens.partition_point(|tok| tok.range.end <= range.start);

        for tok in &self.tokens[start_idx..] {
            if tok.range.start >= range.end {
                break;
            }
            let tok_start = tok.range.start.max(range.start);
            let tok_end = tok.range.end.min(range.end);

            if tok_start > cursor {
                result.push((cursor..tok_start, HighlightStyle::default()));
            }
            if tok_end > tok_start {
                let style = resolver.style(tok.kind.scope()).unwrap_or_default();
                result.push((tok_start..tok_end, style));
                cursor = tok_end;
            }
        }

        if cursor < range.end {
            result.push((cursor..range.end, HighlightStyle::default()));
        }

        result
    }

    fn fold_ranges(&self, _text: &Rope) -> Vec<FoldRange> {
        self.folds.clone()
    }
}

fn is_xml_name_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':') || !b.is_ascii()
}

fn count_newlines(bytes: &[u8]) -> usize {
    bytes.iter().filter(|&&b| b == b'\n').count()
}

fn find_bytes(haystack: &[u8], start: usize, needle: &[u8]) -> Option<usize> {
    haystack[start..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|rel| start + rel)
}

fn push_token(tokens: &mut Vec<XmlToken>, range: Range<usize>, kind: XmlTokenKind) {
    if !range.is_empty() {
        tokens.push(XmlToken { range, kind });
    }
}

pub fn tokenize_xml(src: &str) -> (Vec<XmlToken>, Vec<FoldRange>) {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut tokens = Vec::new();
    let mut folds = Vec::new();
    let mut tag_stack: Vec<(Range<usize>, usize)> = Vec::new();
    let mut i = 0usize;
    let mut line = 0usize;

    while i < len {
        if bytes[i] == b'<' {
            // Comment: <!-- ... -->
            if bytes[i..].starts_with(b"<!--") {
                let start = i;
                let start_line = line;
                let end = find_bytes(bytes, i + 4, b"-->")
                    .map(|pos| pos + 3)
                    .unwrap_or(len);
                line += count_newlines(&bytes[start..end]);
                push_token(&mut tokens, start..end, XmlTokenKind::Comment);
                if line > start_line {
                    folds.push(FoldRange::new(start_line, line));
                }
                i = end;
                continue;
            }

            // CDATA: <![CDATA[ ... ]]>
            if bytes[i..].starts_with(b"<![CDATA[") {
                let open_end = i + 9;
                push_token(&mut tokens, i..open_end, XmlTokenKind::Bracket);
                let body_end = find_bytes(bytes, open_end, b"]]>").unwrap_or(len);
                line += count_newlines(&bytes[i..body_end]);
                push_token(&mut tokens, open_end..body_end, XmlTokenKind::Cdata);
                if body_end + 3 <= len && bytes[body_end..].starts_with(b"]]>") {
                    push_token(&mut tokens, body_end..body_end + 3, XmlTokenKind::Bracket);
                    i = body_end + 3;
                } else {
                    i = body_end;
                }
                continue;
            }

            // Processing instruction: <? ... ?>
            if bytes[i..].starts_with(b"<?") {
                push_token(&mut tokens, i..i + 2, XmlTokenKind::Bracket);
                i += 2;
                let target_start = i;
                while i < len && is_xml_name_byte(bytes[i]) {
                    i += 1;
                }
                push_token(&mut tokens, target_start..i, XmlTokenKind::ProcessingInstruction);
                i = scan_tag_attributes(bytes, i, &mut line, &mut tokens, b"?>");
                if i + 2 <= len && bytes[i..].starts_with(b"?>") {
                    push_token(&mut tokens, i..i + 2, XmlTokenKind::Bracket);
                    i += 2;
                }
                continue;
            }

            // DOCTYPE / declaration: <! ... >
            if bytes[i..].starts_with(b"<!") {
                let start = i;
                i += 2;
                let mut quote: Option<u8> = None;
                while i < len {
                    let b = bytes[i];
                    if b == b'\n' {
                        line += 1;
                    }
                    if let Some(q) = quote {
                        if b == q {
                            quote = None;
                        }
                    } else if b == b'"' || b == b'\'' {
                        quote = Some(b);
                    } else if b == b'>' {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                push_token(&mut tokens, start..i, XmlTokenKind::Doctype);
                continue;
            }

            // Closing tag: </name>
            if bytes[i..].starts_with(b"</") {
                push_token(&mut tokens, i..i + 2, XmlTokenKind::Bracket);
                i += 2;
                while i < len && bytes[i].is_ascii_whitespace() {
                    if bytes[i] == b'\n' {
                        line += 1;
                    }
                    i += 1;
                }
                let name_start = i;
                while i < len && is_xml_name_byte(bytes[i]) {
                    i += 1;
                }
                let name_range = name_start..i;
                push_token(&mut tokens, name_range.clone(), XmlTokenKind::Tag);

                while i < len && bytes[i] != b'>' {
                    if bytes[i] == b'\n' {
                        line += 1;
                    }
                    i += 1;
                }
                if i < len && bytes[i] == b'>' {
                    push_token(&mut tokens, i..i + 1, XmlTokenKind::Bracket);
                    i += 1;
                }

                if !name_range.is_empty() {
                    let close_name = &src[name_range];
                    if let Some(pos) = tag_stack
                        .iter()
                        .rposition(|(open_range, _)| &src[open_range.clone()] == close_name)
                    {
                        let (_, start_line) = tag_stack.remove(pos);
                        tag_stack.truncate(pos);
                        if line > start_line {
                            folds.push(FoldRange::new(start_line, line));
                        }
                    }
                }
                continue;
            }

            // Opening / self-closing tag: <name ...>
            let open_line = line;
            push_token(&mut tokens, i..i + 1, XmlTokenKind::Bracket);
            i += 1;
            let name_start = i;
            while i < len && is_xml_name_byte(bytes[i]) {
                i += 1;
            }
            let name_range = name_start..i;
            push_token(&mut tokens, name_range.clone(), XmlTokenKind::Tag);

            i = scan_tag_attributes(bytes, i, &mut line, &mut tokens, b"/>");

            if i + 2 <= len && bytes[i..].starts_with(b"/>") {
                push_token(&mut tokens, i..i + 2, XmlTokenKind::Bracket);
                i += 2;
            } else if i < len && bytes[i] == b'>' {
                push_token(&mut tokens, i..i + 1, XmlTokenKind::Bracket);
                i += 1;
                if !name_range.is_empty() {
                    tag_stack.push((name_range, open_line));
                }
            }
            continue;
        }

        // Entity reference inside text content: &...;
        if bytes[i] == b'&'
            && let Some(semi_rel) = bytes[i + 1..].iter().position(|&b| {
                b == b';' || b == b'<' || b.is_ascii_whitespace()
            })
        {
            let semi = i + 1 + semi_rel;
            if bytes[semi] == b';' && semi > i + 1 && semi - i <= 16 {
                push_token(&mut tokens, i..semi + 1, XmlTokenKind::Entity);
                i = semi + 1;
                continue;
            }
        }

        // Standalone numeric or hex literals in text content
        if is_number_start(bytes, i) {
            let num_end = scan_number_end(bytes, i);
            if num_end > i {
                push_token(&mut tokens, i..num_end, XmlTokenKind::Number);
                i = num_end;
                continue;
            }
        }

        if bytes[i] == b'\n' {
            line += 1;
        }
        i += 1;
    }

    folds.sort_by_key(|f| (f.start_line, f.end_line));
    folds.dedup_by_key(|f| f.start_line);

    (tokens, folds)
}

fn scan_tag_attributes(
    bytes: &[u8],
    mut i: usize,
    line: &mut usize,
    tokens: &mut Vec<XmlToken>,
    alt_close: &[u8],
) -> usize {
    let len = bytes.len();
    while i < len {
        if bytes[i] == b'>' || bytes[i..].starts_with(alt_close) {
            break;
        }

        let b = bytes[i];
        if b.is_ascii_whitespace() {
            if b == b'\n' {
                *line += 1;
            }
            i += 1;
            continue;
        }

        if b == b'=' {
            push_token(tokens, i..i + 1, XmlTokenKind::Operator);
            i += 1;
            continue;
        }

        if b == b'"' || b == b'\'' {
            let quote = b;
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == b'\n' {
                    *line += 1;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            push_token(tokens, start..i, XmlTokenKind::String);
            continue;
        }

        if is_xml_name_byte(b) {
            let start = i;
            while i < len && is_xml_name_byte(bytes[i]) {
                i += 1;
            }
            push_token(tokens, start..i, XmlTokenKind::Attribute);
            continue;
        }

        // Unexpected byte inside tag: advance safely by char
        if b == b'\n' {
            *line += 1;
        }
        i += 1;
    }
    i
}

fn is_number_start(bytes: &[u8], i: usize) -> bool {
    let prev_ok = i == 0 || bytes[i - 1].is_ascii_whitespace() || bytes[i - 1] == b'>';
    if !prev_ok {
        return false;
    }
    let b = bytes[i];
    b.is_ascii_digit()
        || (b == b'-' && bytes.get(i + 1).is_some_and(u8::is_ascii_digit))
}

fn scan_number_end(bytes: &[u8], start: usize) -> usize {
    let len = bytes.len();
    let mut i = start;
    if bytes[i] == b'-' {
        i += 1;
    }
    if bytes[i..].starts_with(b"0x") || bytes[i..].starts_with(b"0X") {
        i += 2;
        let hex_start = i;
        while i < len && bytes[i].is_ascii_hexdigit() {
            i += 1;
        }
        if i == hex_start {
            return start;
        }
    } else {
        let mut saw_dot = false;
        while i < len {
            let b = bytes[i];
            if b.is_ascii_digit() {
                i += 1;
            } else if b == b'.' && !saw_dot && bytes.get(i + 1).is_some_and(u8::is_ascii_digit) {
                saw_dot = true;
                i += 1;
            } else {
                break;
            }
        }
    }

    let next_ok = i == len || bytes[i].is_ascii_whitespace() || bytes[i] == b'<';
    if next_ok { i } else { start }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizes_xml_tags_attributes_comments_entities_and_numbers() {
        let xml = concat!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n",
            "<!-- Sample tuning -->\n",
            "<I c=\"Trait\" i=\"trait\" m=\"traits.trait\" n=\"TestTrait\" s=\"12345\">\n",
            "  <T n=\"weight\">0.75</T>\n",
            "  <T n=\"label\">A &amp; B</T>\n",
            "  <L n=\"empty\" />\n",
            "</I>\n",
        );

        let (tokens, folds) = tokenize_xml(xml);
        assert!(tokens.iter().any(|t| t.kind == XmlTokenKind::ProcessingInstruction));
        assert!(tokens.iter().any(|t| t.kind == XmlTokenKind::Comment));
        assert!(tokens.iter().any(|t| t.kind == XmlTokenKind::Tag && &xml[t.range.clone()] == "I"));
        assert!(tokens.iter().any(|t| t.kind == XmlTokenKind::Attribute && &xml[t.range.clone()] == "n"));
        assert!(tokens.iter().any(|t| t.kind == XmlTokenKind::String && &xml[t.range.clone()] == "\"TestTrait\""));
        assert!(tokens.iter().any(|t| t.kind == XmlTokenKind::Number && &xml[t.range.clone()] == "0.75"));
        assert!(tokens.iter().any(|t| t.kind == XmlTokenKind::Entity && &xml[t.range.clone()] == "&amp;"));
        assert_eq!(folds, vec![FoldRange::new(2, 6)]);

        // Verify sorted, non-overlapping UTF-8 boundaries
        let mut prev_end = 0;
        for tok in &tokens {
            assert!(tok.range.start >= prev_end);
            assert!(tok.range.start < tok.range.end);
            assert!(xml.is_char_boundary(tok.range.start));
            assert!(xml.is_char_boundary(tok.range.end));
            prev_end = tok.range.end;
        }
    }

    #[test]
    fn styles_cover_subranges_completely() {
        let xml = "<T n=\"a\"><!-- Привет -->123</T>";
        let (tokens, _) = tokenize_xml(xml);
        let highlighter = XmlHighlighter {
            tokens,
            folds: Vec::new(),
        };
        let theme = XmlHighlightTheme::new(true);

        let range = 3..xml.len() - 2;
        let styles = highlighter.styles(&range, &theme);
        let mut cursor = range.start;
        for (r, _) in styles {
            assert_eq!(r.start, cursor);
            assert!(r.start < r.end);
            cursor = r.end;
        }
        assert_eq!(cursor, range.end);
    }
}
