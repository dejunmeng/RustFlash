fn layout_text(
    text: &str,
    runs: &[TextRun],
    default: &TextFormat,
    metrics: &dyn TextMetrics,
    width: f64,
    multiline: bool,
    word_wrap: bool,
) -> Vec<LineLayout> {
    let chars: Vec<char> = text.chars().collect();
    let mut formats: Vec<TextFormat> = vec![default.clone(); chars.len()];
    for run in runs {
        if run.is_image() {
            continue;
        }
        for i in run.start..run.end.min(chars.len()) {
            formats[i] = run.format.clone();
        }
    }
    // Hard lines split at '\r' (multiline only).
    let mut hard_lines: Vec<(usize, usize)> = Vec::new();
    if multiline {
        let mut start = 0;
        for (i, c) in chars.iter().enumerate() {
            if *c == '\r' {
                hard_lines.push((start, i));
                start = i + 1;
            }
        }
        hard_lines.push((start, chars.len()));
    } else {
        hard_lines.push((0, chars.len()));
    }
    let mut lines: Vec<LineLayout> = Vec::new();
    for (paragraph, (hstart, hend)) in hard_lines.into_iter().enumerate() {
        let segments = if word_wrap && width > 0.0 {
            wrap_line(&chars, &formats, hstart, hend, metrics, width, multiline)
        } else {
            vec![(hstart, hend)]
        };
        for (ls, le) in segments {
            let mut w = 0.0;
            let (mut asc, mut desc, mut lead) = (0.0f64, 0.0f64, 0.0f64);
            for i in ls..le {
                let fmt = &formats[i];
                if multiline || chars[i] != '\r' {
                    w += metrics.char_width(chars[i], fmt);
                }
                let (a, d, l) = metrics.line_metrics(fmt);
                asc = asc.max(a);
                desc = desc.max(d);
                lead = lead.max(l);
            }
            if ls == le {
                let (a, d, l) = metrics.line_metrics(default);
                asc = a;
                desc = d;
                lead = l;
            }
            lines.push(LineLayout {
                start: ls,
                end: le,
                width: w,
                height: asc + desc + lead,
                ascent: asc,
                descent: desc,
                leading: lead,
                paragraph,
            });
        }
    }
    if lines.is_empty() {
        let (a, d, l) = metrics.line_metrics(default);
        lines.push(LineLayout {
            start: 0,
            end: 0,
            width: 0.0,
            height: a + d + l,
            ascent: a,
            descent: d,
            leading: l,
            paragraph: 0,
        });
    }
    lines
}

/// Greedy word wrap of one hard line into `[start, end)` segments.
fn wrap_line(
    chars: &[char],
    formats: &[TextFormat],
    start: usize,
    end: usize,
    metrics: &dyn TextMetrics,
    width: f64,
    multiline: bool,
) -> Vec<(usize, usize)> {
    let char_width = |i: usize| -> f64 {
        if !multiline && chars[i] == '\r' {
            0.0
        } else {
            metrics.char_width(chars[i], &formats[i])
        }
    };
    let width_of = |from: usize, to: usize| -> f64 {
        (from..to).map(&char_width).sum()
    };
    let mut lines: Vec<(usize, usize)> = Vec::new();
    let mut line_start = start;
    let mut i = start;
    let mut cursor = 0.0;
    let mut last_break: Option<usize> = None;
    while i < end {
        let w = char_width(i);
        if cursor + w > width && i > line_start {
            match last_break {
                Some(b) if b > line_start => {
                    lines.push((line_start, b));
                    line_start = b;
                    cursor = width_of(b, i);
                    last_break = None;
                    for j in b..i {
                        if chars[j] == ' ' {
                            last_break = Some(j + 1);
                        }
                    }
                    continue;
                }
                _ => {
                    lines.push((line_start, i));
                    line_start = i;
                    cursor = 0.0;
                    last_break = None;
                    continue;
                }
            }
        }
        cursor += w;
        if chars[i] == ' ' {
            last_break = Some(i + 1);
        }
        i += 1;
    }
    if line_start < end || lines.is_empty() {
        lines.push((line_start, end));
    }
    lines
}

// ---------------------------------------------------------------------------
// htmlText serialization (Flash-style tag shape)
// ---------------------------------------------------------------------------

fn escape_html_text(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
    out
}

fn escape_html_attr(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

fn format_number(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{value:.0}")
    } else {
        format!("{value}")
    }
}

fn format_color(color: u32) -> String {
    format!("#{:06X}", color & 0xFFFFFF)
}

/// All font attributes of a format (Flash's outer FONT shape).
fn font_attrs(format: &TextFormat) -> Vec<String> {
    let mut attrs = Vec::new();
    if let Some(font) = &format.font {
        attrs.push(format!("FACE=\"{}\"", escape_html_attr(font)));
    }
    if let Some(size) = format.size {
        attrs.push(format!("SIZE=\"{}\"", format_number(size)));
    }
    if let Some(color) = format.color {
        attrs.push(format!("COLOR=\"{}\"", format_color(color)));
    }
    if let Some(spacing) = format.letter_spacing {
        attrs.push(format!("LETTERSPACING=\"{}\"", format_number(spacing)));
    }
    if let Some(kerning) = format.kerning {
        attrs.push(format!("KERNING=\"{}\"", if kerning { 1 } else { 0 }));
    }
    attrs
}

/// Font attributes that differ from `base`.
fn font_attrs_diff(format: &TextFormat, base: &TextFormat) -> Vec<String> {
    let mut attrs = Vec::new();
    if format.font != base.font {
        if let Some(font) = &format.font {
            attrs.push(format!("FACE=\"{}\"", escape_html_attr(font)));
        }
    }
    if format.size != base.size {
        if let Some(size) = format.size {
            attrs.push(format!("SIZE=\"{}\"", format_number(size)));
        }
    }
    if format.color != base.color {
        if let Some(color) = format.color {
            attrs.push(format!("COLOR=\"{}\"", format_color(color)));
        }
    }
    if format.letter_spacing != base.letter_spacing {
        if let Some(spacing) = format.letter_spacing {
            attrs.push(format!("LETTERSPACING=\"{}\"", format_number(spacing)));
        }
    }
    if format.kerning != base.kerning {
        if let Some(kerning) = format.kerning {
            attrs.push(format!("KERNING=\"{}\"", if kerning { 1 } else { 0 }));
        }
    }
    attrs
}

/// TEXTFORMAT attributes with non-zero values.
fn textformat_attrs(format: &TextFormat) -> Vec<String> {
    let mut attrs = Vec::new();
    if let Some(leading) = format.leading {
        if leading != 0.0 {
            attrs.push(format!("LEADING=\"{}\"", format_number(leading)));
        }
    }
    if let Some(margin) = format.left_margin {
        if margin != 0.0 {
            attrs.push(format!("LEFTMARGIN=\"{}\"", format_number(margin)));
        }
    }
    if let Some(margin) = format.right_margin {
        if margin != 0.0 {
            attrs.push(format!("RIGHTMARGIN=\"{}\"", format_number(margin)));
        }
    }
    if let Some(indent) = format.indent {
        if indent != 0.0 {
            attrs.push(format!("INDENT=\"{}\"", format_number(indent)));
        }
    }
    if let Some(indent) = format.block_indent {
        if indent != 0.0 {
            attrs.push(format!("BLOCKINDENT=\"{}\"", format_number(indent)));
        }
    }
    attrs
}

fn split_paragraphs(chars: &[char]) -> Vec<(usize, usize)> {
    let mut paragraphs = Vec::new();
    let mut start = 0;
    for (i, c) in chars.iter().enumerate() {
        if *c == '\r' {
            paragraphs.push((start, i));
            start = i + 1;
        }
    }
    paragraphs.push((start, chars.len()));
    paragraphs
}

/// Flash-style `htmlText` serialization of the field's runs.
fn serialize_html(text: &str, runs: &[TextRun], default: &TextFormat) -> String {
    if text.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = text.chars().collect();
    let tf_attrs = textformat_attrs(default);
    let wrap_tf = !tf_attrs.is_empty();
    let mut out = String::new();
    if wrap_tf {
        out.push_str(&format!("<TEXTFORMAT {}>", tf_attrs.join(" ")));
    }
    let paragraphs = split_paragraphs(&chars);
    for (ps, pe) in paragraphs {
        let base = runs
            .iter()
            .find(|run| !run.is_image() && run.start <= ps && ps < run.end)
            .map(|run| run.format.clone())
            .unwrap_or_else(|| default.clone());
        let align = base.align_or(default);
        out.push_str(&format!("<P ALIGN=\"{}\">", align.as_str()));
        // The paragraph's base font wraps its content.
        let base_attrs = font_attrs(&base);
        if !base_attrs.is_empty() {
            out.push_str(&format!("<FONT {}>", base_attrs.join(" ")));
        }
        out.push_str(&serialize_range(&chars, runs, &base, ps, pe));
        if !base_attrs.is_empty() {
            out.push_str("</FONT>");
        }
        out.push_str("</P>");
    }
    if wrap_tf {
        out.push_str("</TEXTFORMAT>");
    }
    out
}

fn serialize_range(
    chars: &[char],
    runs: &[TextRun],
    base: &TextFormat,
    ps: usize,
    pe: usize,
) -> String {
    let mut out = String::new();
    let mut cursor = ps;
    let mut previous = base.clone();
    for run in runs {
        if run.end <= ps || run.start >= pe {
            continue;
        }
        if run.is_image() {
            if let Some(src) = &run.image {
                out.push_str(&format!("<IMG SRC=\"{}\">", escape_html_attr(src)));
            }
            continue;
        }
        let rs = run.start.max(ps);
        let re = run.end.min(pe);
        if rs > cursor {
            let text: String = chars[cursor..rs].iter().collect();
            out.push_str(&escape_html_text(&text));
        }
        if re > rs {
            let text: String = chars[rs..re].iter().collect();
            out.push_str(&serialize_run(&text, &run.format, &previous));
            previous = run.format.clone();
            cursor = re;
        }
    }
    if cursor < pe {
        let text: String = chars[cursor..pe].iter().collect();
        out.push_str(&escape_html_text(&text));
    }
    out
}

fn serialize_run(text: &str, format: &TextFormat, base: &TextFormat) -> String {
    let mut open = String::new();
    let mut close = String::new();
    if let Some(url) = &format.url {
        open.push_str(&format!("<A HREF=\"{}\">", escape_html_attr(url)));
        close.insert_str(0, "</A>");
    }
    if format.bold_or(base) {
        open.push_str("<B>");
        close.insert_str(0, "</B>");
    }
    if format.italic_or(base) {
        open.push_str("<I>");
        close.insert_str(0, "</I>");
    }
    if format.underline_or(base) {
        open.push_str("<U>");
        close.insert_str(0, "</U>");
    }
    let diff = font_attrs_diff(format, base);
    if !diff.is_empty() {
        open.push_str(&format!("<FONT {}>", diff.join(" ")));
        close.insert_str(0, "</FONT>");
    }
    format!("{}{}{}", open, escape_html_text(text), close)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    fn field_with_text(text: &str) -> TextField {
        let mut field = TextField::new();
        field.multiline = true;
        field.set_text(text);
        field
    }

    // -- enums and formats -----------------------------------------------------

    #[test]
    fn enum_string_values() {
        assert_eq!(TextFieldType::Dynamic.as_str(), "dynamic");
        assert_eq!(TextFieldType::Input.as_str(), "input");
        assert_eq!(TextFieldType::from_str("input"), Some(TextFieldType::Input));
        assert_eq!(TextFieldType::from_str("bogus"), None);
        assert_eq!(TextFieldAutoSize::None.as_str(), "none");
        assert_eq!(TextFieldAutoSize::Center.as_str(), "center");
        assert_eq!(TextFieldAutoSize::from_str("right"), Some(TextFieldAutoSize::Right));
        assert_eq!(TextFormatAlign::Justify.as_str(), "justify");
        assert_eq!(TextFormatAlign::from_str("end"), Some(TextFormatAlign::End));
        assert_eq!(GridFitType::SubPixel.as_str(), "subpixel");
        assert_eq!(AntiAliasType::Advanced.as_str(), "advanced");
        assert_eq!(TextFormatDisplay::Inline.as_str(), "inline");
    }

    #[test]
    fn flash_default_format() {
        let default = TextFormat::flash_default();
        assert_eq!(default.font.as_deref(), Some("Times"));
        assert_eq!(default.size, Some(12.0));
        assert_eq!(default.color, Some(0));
        assert_eq!(default.align, Some(TextFormatAlign::Left));
        assert_eq!(default.display, Some(TextFormatDisplay::Block));
        assert_eq!(default.kerning, Some(false));
        assert_eq!(default.bold, Some(false));
        assert_eq!(default.left_margin, Some(0.0));
        assert_eq!(default.leading, Some(0.0));
    }

    #[test]
    fn textformat_merge_and_resolve() {
        let base = TextFormat::flash_default();
        let over = TextFormat {
            size: Some(20.0),
            bold: Some(true),
            ..TextFormat::default()
        };
        let merged = base.merged(&over);
        assert_eq!(merged.size, Some(20.0));
        assert_eq!(merged.bold, Some(true));
        assert_eq!(merged.font.as_deref(), Some("Times"));
        assert_eq!(merged.color, Some(0));
        let resolved = over.resolved(&base);
        assert_eq!(resolved.size_or(&base), 20.0);
        assert_eq!(resolved.font_or(&base), "Times");
        assert!(resolved.bold_or(&base));
        assert!(!resolved.italic_or(&base));
    }

    #[test]
    fn error_ids_and_messages() {
        let err = TextFieldError::index_out_of_bounds();
        assert_eq!(err.error_id(), 2006);
        assert_eq!(err.message, "The supplied index is out of bounds.");
        assert_eq!(err.to_string(), "Error #2006: The supplied index is out of bounds.");
        let err = TextFieldError::must_be_non_null("format");
        assert_eq!(err.error_id(), 2007);
        assert_eq!(err.message, "Parameter format must be non-null.");
        let err = TextFieldError::must_be_accepted_value("autoSize");
        assert_eq!(err.error_id(), 2008);
        assert_eq!(err.message, "Parameter autoSize must be one of the accepted values.");
    }

    // -- restrict ----------------------------------------------------------------

    #[test]
    fn restrict_ranges_and_negation() {
        let restrict = Restrict::from_string("a-z");
        assert!(restrict.is_allowed('m'));
        assert!(!restrict.is_allowed('A'));
        assert!(!restrict.is_allowed('0'));
        let restrict = Restrict::from_string("^a-z");
        assert!(!restrict.is_allowed('m'));
        assert!(restrict.is_allowed('A'));
        assert!(restrict.is_allowed('0'));
        let restrict = Restrict::from_string("a-z^0-9");
        assert!(restrict.is_allowed('m'));
        assert!(!restrict.is_allowed('5'));
    }

    #[test]
    fn restrict_truncated_and_escaped_patterns() {
        // Left-truncated "-z" is equivalent to \0-z.
        let restrict = Restrict::from_string("-z");
        assert!(restrict.is_allowed('a'));
        assert!(restrict.is_allowed('A'));
        assert!(!restrict.is_allowed('{'));
        // Right-truncated "a-" is equivalent to "a".
        let restrict = Restrict::from_string("a-");
        assert!(restrict.is_allowed('a'));
        assert!(!restrict.is_allowed('b'));
        // Inverted range "z-a" collapses to the first char.
        let restrict = Restrict::from_string("z-a");
        assert!(restrict.is_allowed('z'));
        assert!(!restrict.is_allowed('a'));
        // Backslash escapes the next char.
        let restrict = Restrict::from_string("\\-");
        assert!(restrict.is_allowed('-'));
        assert!(!restrict.is_allowed('a'));
        // Empty pattern allows nothing; None allows everything.
        assert!(!Restrict::from_string("").is_allowed('a'));
        assert!(Restrict::from_pattern(None).is_allowed('a'));
    }

    #[test]
    fn restrict_case_fallback_and_filter() {
        let restrict = Restrict::from_string("A-Z");
        assert_eq!(restrict.to_allowed('a'), Some('A'));
        assert_eq!(restrict.to_allowed('B'), Some('B'));
        assert_eq!(restrict.to_allowed('1'), None);
        assert_eq!(restrict.filter("a1B"), "AB");
        let restrict = Restrict::from_string("a-z");
        assert_eq!(restrict.filter("a1b!"), "ab");
    }

    // -- text / htmlText -----------------------------------------------------------

    #[test]
    fn set_text_normalizes_newlines() {
        let mut field = TextField::new();
        field.set_text("a\nb");
        assert_eq!(field.text(), "a\rb");
        field.set_text("a\r\nb");
        assert_eq!(field.text(), "a\rb");
        assert_eq!(field.length(), 3);
        // Plain text does not decode entities.
        field.set_text("&amp;&lt;");
        assert_eq!(field.text(), "&amp;&lt;");
        assert!(!field.is_html);
    }

    #[test]
    fn set_text_creates_default_run() {
        let mut field = TextField::new();
        field.set_text("hello");
        assert_eq!(field.runs.len(), 1);
        assert_eq!(field.runs[0].start, 0);
        assert_eq!(field.runs[0].end, 5);
        assert_eq!(field.runs[0].format.font.as_deref(), Some("Times"));
    }

    #[test]
    fn html_text_basic_parse() {
        let mut field = TextField::new();
        field.set_html_text("hello");
        assert_eq!(field.text(), "hello");
        assert!(field.is_html);
        assert_eq!(field.runs.len(), 1);
        assert_eq!(field.runs[0].format.bold, Some(false));
    }

    #[test]
    fn html_tags_bold_italic_underline() {
        let mut field = TextField::new();
        field.set_html_text("hello <b>bold</b> <i>italic</i> <u>under</u>");
        assert_eq!(field.text(), "hello bold italic under");
        let runs = field.text_runs();
        assert!(runs.iter().any(|run| run.format.bold == Some(true)
            && slice_chars(field.text(), run.start, run.end) == "bold"));
        assert!(runs.iter().any(|run| run.format.italic == Some(true)));
        assert!(runs.iter().any(|run| run.format.underline == Some(true)));
        // Nested tags compose.
        let mut field = TextField::new();
        field.set_html_text("<b><i>x</i></b>");
        assert_eq!(field.text(), "x");
        let run = &field.runs[0];
        assert_eq!(run.format.bold, Some(true));
        assert_eq!(run.format.italic, Some(true));
    }

    #[test]
    fn html_font_and_link_attributes() {
        let mut field = TextField::new();
        field.set_html_text("<font face=\"Arial\" size=\"14\" color=\"#FF0000\">x</font>");
        let run = &field.runs[0];
        assert_eq!(run.format.font.as_deref(), Some("Arial"));
        assert_eq!(run.format.size, Some(14.0));
        assert_eq!(run.format.color, Some(0xFF0000));
        let mut field = TextField::new();
        field.set_html_text("<a href=\"http://example.com\" target=\"_blank\">link</a>");
        let run = &field.runs[0];
        assert_eq!(run.format.url.as_deref(), Some("http://example.com"));
        assert_eq!(run.format.target.as_deref(), Some("_blank"));
    }

    #[test]
    fn html_paragraph_and_breaks() {
        let mut field = TextField::new();
        field.set_html_text("a<p>b</p>");
        assert_eq!(field.text(), "a\rb");
        let mut field = TextField::new();
        field.set_html_text("a<br>b");
        assert_eq!(field.text(), "a\rb");
        let mut field = TextField::new();
        field.set_html_text("a\nb");
        assert_eq!(field.text(), "a\rb");
        // Paragraph alignment.
        let mut field = TextField::new();
        field.set_html_text("<p align=\"center\">x</p>");
        assert_eq!(field.runs[0].format.align, Some(TextFormatAlign::Center));
    }

    #[test]
    fn html_entity_decoding() {
        let mut field = TextField::new();
        field.set_html_text("&amp;&lt;&gt;&quot;&apos;&nbsp;&#65;&#x42;");
        assert_eq!(field.text(), "&<>\"'\u{A0}AB");
        // Unknown entities pass through literally.
        let mut field = TextField::new();
        field.set_html_text("&bogus; &");
        assert_eq!(field.text(), "&bogus; &");
    }

    #[test]
    fn html_condense_white() {
        let mut field = TextField::new();
        field.condense_white = true;
        field.set_html_text("  a   b  ");
        assert_eq!(field.text(), "a b");
        // Whitespace-only content collapses to nothing.
        field.set_html_text("\n");
        assert_eq!(field.text(), "");
        assert_eq!(field.runs.len(), 0);
        field.set_html_text(" ");
        assert_eq!(field.text(), "");
        // Without condensing, whitespace is preserved.
        let mut field = TextField::new();
        field.set_html_text("  a   b  ");
        assert_eq!(field.text(), "  a   b  ");
    }

    #[test]
    fn html_image_run() {
        let mut field = TextField::new();
        field.set_html_text("a<img src=\"pic.png\">b");
        assert_eq!(field.text(), "ab");
        let image = field
            .runs
            .iter()
            .find(|run| run.is_image())
            .expect("image run");
        assert_eq!(image.image.as_deref(), Some("pic.png"));
        assert_eq!(image.start, 1);
    }

    #[test]
    fn html_text_serialization() {
        let mut field = TextField::new();
        field.set_text("hello");
        assert_eq!(
            field.html_text(),
            "<P ALIGN=\"left\"><FONT FACE=\"Times\" SIZE=\"12\" COLOR=\"#000000\" LETTERSPACING=\"0\" KERNING=\"0\">hello</FONT></P>"
        );
        // Bold runs serialize with <B> tags.
        let mut field = TextField::new();
        field.set_html_text("hello <b>bold</b> world");
        let html = field.html_text();
        assert!(html.contains("<B>bold</B>"), "html: {html}");
        assert!(html.contains("hello "), "html: {html}");
        // TEXTFORMAT wrapper for non-zero leading.
        let mut field = TextField::new();
        let mut default = TextFormat::flash_default();
        default.leading = Some(2.0);
        field.set_default_text_format(Some(default)).unwrap();
        field.set_text("test");
        assert!(field.html_text().starts_with("<TEXTFORMAT LEADING=\"2\">"));
        // Paragraph alignment serialization.
        let mut field = TextField::new();
        field.set_html_text("<p align=\"center\">x</p>");
        assert!(field.html_text().contains("<P ALIGN=\"center\">"));
    }

    // -- editing methods -------------------------------------------------------------

    #[test]
    fn append_insert_replace_text() {
        let mut field = field_with_text("hello");
        field.append_text("!").unwrap();
        assert_eq!(field.text(), "hello!");
        field.insert_text(0, ">>").unwrap();
        assert_eq!(field.text(), ">>hello!");
        field.replace_text(2, 7, "World").unwrap();
        assert_eq!(field.text(), ">>World!");
        // Invalid ranges raise #2006.
        let err = field.replace_text(-1, 2, "x").unwrap_err();
        assert_eq!(err.error_id(), 2006);
        let err = field.replace_text(5, 2, "x").unwrap_err();
        assert_eq!(err.error_id(), 2006);
        let err = field.replace_text(0, 99, "x").unwrap_err();
        assert_eq!(err.error_id(), 2006);
    }

    #[test]
    fn replace_text_updates_runs() {
        let mut field = field_with_text("hello");
        let bold = TextFormat {
            bold: Some(true),
            ..TextFormat::default()
        };
        field.set_text_format(Some(bold), 1, 3).unwrap();
        assert_eq!(field.runs.len(), 3);
        field.replace_text(1, 3, "XY").unwrap();
        assert_eq!(field.text(), "hXYlo");
        // The inserted text inherits the format at the edit point.
        let run = field.format_at(1).unwrap();
        assert_eq!(run.bold, Some(true));
        assert_eq!(field.runs.len(), 3);
    }

    #[test]
    fn selection_and_replace_selected() {
        let mut field = field_with_text("hello world");
        field.set_selection(6, 11).unwrap();
        assert_eq!(field.selected_text(), "world");
        assert_eq!(field.caret_index, 11);
        field.replace_selected_text("Flash").unwrap();
        assert_eq!(field.text(), "hello Flash");
        assert_eq!(field.selection_begin, 11);
        assert_eq!(field.selection_end, 11);
        // endIndex -1 selects to the end.
        field.set_selection(6, -1).unwrap();
        assert_eq!(field.selected_text(), "Flash");
        // Out-of-range selections raise #2006.
        assert!(field.set_selection(0, 99).is_err());
        assert!(field.set_selection(9, 2).is_err());
        assert!(field.set_selection(-1, 2).is_err());
        assert!(field.set_selection(99, 99).is_err());
    }

    #[test]
    fn max_chars_enforced_on_edit_not_on_set() {
        let mut field = TextField::new();
        field.max_chars = 5;
        field.append_text("abcdef").unwrap();
        assert_eq!(field.text(), "abcde");
        field.append_text("X").unwrap();
        assert_eq!(field.text(), "abcde");
        // Programmatic assignment is not truncated.
        field.set_text("abcdefgh");
        assert_eq!(field.length(), 8);
    }

    #[test]
    fn restrict_filters_inserted_text() {
        let mut field = TextField::new();
        field.restrict = Restrict::from_string("a-z");
        field.insert_text(0, "a1b!").unwrap();
        assert_eq!(field.text(), "ab");
        // Case fallback uppercases disallowed-case chars.
        let mut field = TextField::new();
        field.restrict = Restrict::from_string("A-Z");
        field.insert_text(0, "a").unwrap();
        assert_eq!(field.text(), "A");
    }

    // -- formats -----------------------------------------------------------------------

    #[test]
    fn get_and_set_text_format() {
        let mut field = field_with_text("hello");
        let bold = TextFormat {
            bold: Some(true),
            ..TextFormat::default()
        };
        field.set_text_format(Some(bold), 1, 3).unwrap();
        let tf = field.get_text_format(1, 3).unwrap();
        assert_eq!(tf.bold, Some(true));
        let tf = field.get_text_format(0, 1).unwrap();
        assert_eq!(tf.bold, Some(false));
        // Whole-text and default index conventions.
        let tf = field.get_text_format(-1, -1).unwrap();
        assert!(tf.bold.is_some());
        let tf = field.get_text_format(2, 2).unwrap();
        assert_eq!(tf, TextFormat::default());
        // Invalid indices raise #2006.
        assert!(field.get_text_format(0, 99).is_err());
        assert!(field.get_text_format(99, 99).is_err());
        // Null format raises #2007.
        let err = field.set_text_format(None, 0, 1).unwrap_err();
        assert_eq!(err.error_id(), 2007);
        assert_eq!(err.message, "Parameter format must be non-null.");
        // Only non-null fields are applied.
        let size_only = TextFormat {
            size: Some(20.0),
            ..TextFormat::default()
        };
        field.set_text_format(Some(size_only), 0, 5).unwrap();
        let run = &field.runs[0];
        assert_eq!(run.format.size, Some(20.0));
        assert_eq!(run.format.font.as_deref(), Some("Times"));
    }

    #[test]
    fn default_text_format_setter() {
        let mut field = TextField::new();
        let err = field.set_default_text_format(None).unwrap_err();
        assert_eq!(err.error_id(), 2007);
        let mut custom = TextFormat::flash_default();
        custom.font = Some("Arial".to_string());
        field.set_default_text_format(Some(custom)).unwrap();
        field.set_text("x");
        assert_eq!(field.runs[0].format.font.as_deref(), Some("Arial"));
    }

    #[test]
    fn validated_enum_setters() {
        let mut field = TextField::new();
        field.set_type_str("input").unwrap();
        assert_eq!(field.field_type, TextFieldType::Input);
        let err = field.set_type_str("bogus").unwrap_err();
        assert_eq!(err.error_id(), 2008);
        assert_eq!(err.message, "Parameter type must be one of the accepted values.");
        field.set_auto_size_str("center").unwrap();
        assert_eq!(field.auto_size, TextFieldAutoSize::Center);
        let err = field.set_auto_size_str("middle").unwrap_err();
        assert_eq!(err.error_id(), 2008);
        assert_eq!(
            err.message,
            "Parameter autoSize must be one of the accepted values."
        );
    }

    #[test]
    fn text_run_queries() {
        let mut field = field_with_text("hello");
        let bold = TextFormat {
            bold: Some(true),
            ..TextFormat::default()
        };
        field.set_text_format(Some(bold), 1, 3).unwrap();
        assert_eq!(field.text_runs().len(), 3);
        let run = field.get_text_run_info(2).unwrap();
        assert_eq!(run.format.bold, Some(true));
        assert!(field.get_text_run_info(99).is_none());
        assert_eq!(field.format_at(0).unwrap().bold, Some(false));
    }

    // -- layout and measurement -----------------------------------------------------------

    #[test]
    fn layout_single_line_metrics() {
        let field = field_with_text("hello");
        let metrics = FixedMetrics;
        let lines = field.layout(&metrics, 100.0);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].start, 0);
        assert_eq!(lines[0].end, 5);
        // FixedMetrics: char width = size/2 = 6, ascent 12, descent 2.4.
        assert!(approx(lines[0].width, 30.0));
        assert!(approx(lines[0].height, 14.4));
        assert_eq!(field.num_lines(&metrics, 100.0), 1);
        assert!(approx(field.text_width(&metrics, 100.0), 30.0));
        assert!(approx(field.text_height(&metrics, 100.0), 14.4));
    }

    #[test]
    fn layout_multiline_and_line_queries() {
        let field = field_with_text("a\rb");
        let metrics = FixedMetrics;
        assert_eq!(field.num_lines(&metrics, 100.0), 2);
        assert_eq!(field.get_line_text(0, &metrics, 100.0).unwrap(), "a");
        assert_eq!(field.get_line_text(1, &metrics, 100.0).unwrap(), "b");
        assert_eq!(field.get_line_length(0, &metrics, 100.0).unwrap(), 1);
        let metrics_out = field.get_line_metrics(0, &metrics, 100.0).unwrap();
        assert!(approx(metrics_out.width, 6.0));
        assert!(approx(metrics_out.height, 14.4));
        assert!(approx(metrics_out.ascent, 12.0));
        assert!(approx(metrics_out.descent, 2.4));
        assert_eq!(metrics_out.x, 0.0);
        assert!(field.get_line_metrics(2, &metrics, 100.0).is_err());
        assert!(field.get_line_metrics(-1, &metrics, 100.0).is_err());
        assert!(field.get_line_text(5, &metrics, 100.0).is_err());
        assert!(approx(field.text_height(&metrics, 100.0), 28.8));
    }

    #[test]
    fn layout_word_wrap() {
        let mut field = TextField::new();
        field.multiline = true;
        field.word_wrap = true;
        field.set_text("aa bb");
        let metrics = FixedMetrics;
        // Each char is 6 wide; width 18 fits "aa " then "bb".
        let lines = field.layout(&metrics, 18.0);
        assert_eq!(lines.len(), 2);
        assert_eq!(field.get_line_text(0, &metrics, 18.0).unwrap(), "aa ");
        assert_eq!(field.get_line_text(1, &metrics, 18.0).unwrap(), "bb");
        assert!(approx(lines[0].width, 18.0));
        assert!(approx(lines[1].width, 12.0));
        // Without word wrap it stays on one line.
        field.word_wrap = false;
        assert_eq!(field.num_lines(&metrics, 18.0), 1);
    }

    #[test]
    fn layout_empty_text() {
        let field = TextField::new();
        let metrics = FixedMetrics;
        assert_eq!(field.num_lines(&metrics, 100.0), 1);
        assert!(approx(field.text_height(&metrics, 100.0), 14.4));
        assert_eq!(field.text_width(&metrics, 100.0), 0.0);
    }

    // -- point and char queries -------------------------------------------------------------

    #[test]
    fn char_and_line_index_at_point() {
        let field = field_with_text("hello");
        let metrics = FixedMetrics;
        // Chars are 6 wide: x in (6, 12] is char 1.
        assert_eq!(field.get_char_index_at_point(0.0, 1.0, &metrics, 100.0), 0);
        assert_eq!(field.get_char_index_at_point(7.0, 1.0, &metrics, 100.0), 1);
        assert_eq!(field.get_char_index_at_point(12.0, 1.0, &metrics, 100.0), 1);
        assert_eq!(field.get_char_index_at_point(13.0, 1.0, &metrics, 100.0), 2);
        assert_eq!(field.get_char_index_at_point(100.0, 1.0, &metrics, 100.0), -1);
        assert_eq!(field.get_char_index_at_point(7.0, 100.0, &metrics, 100.0), -1);
        assert_eq!(field.get_line_index_at_point(7.0, 1.0, &metrics, 100.0), 0);
        assert_eq!(field.get_line_index_at_point(7.0, 100.0, &metrics, 100.0), -1);
    }

    #[test]
    fn line_index_of_char() {
        let field = field_with_text("a\rb");
        let metrics = FixedMetrics;
        assert_eq!(field.get_line_index_of_char(0, &metrics, 100.0), 0);
        // The '\r' belongs to the line it terminates.
        assert_eq!(field.get_line_index_of_char(1, &metrics, 100.0), 0);
        assert_eq!(field.get_line_index_of_char(2, &metrics, 100.0), 1);
        assert_eq!(field.get_line_index_of_char(-1, &metrics, 100.0), -1);
        assert_eq!(field.get_line_index_of_char(99, &metrics, 100.0), -1);
    }

    #[test]
    fn paragraph_queries() {
        let field = field_with_text("ab\rcd");
        assert_eq!(field.get_first_char_in_paragraph(0), 0);
        assert_eq!(field.get_first_char_in_paragraph(1), 0);
        assert_eq!(field.get_first_char_in_paragraph(3), 3);
        assert_eq!(field.get_first_char_in_paragraph(4), 3);
        assert_eq!(field.get_first_char_in_paragraph(-1), -1);
        assert_eq!(field.get_first_char_in_paragraph(99), -1);
        // Paragraph lengths include the trailing '\r'.
        assert_eq!(field.get_paragraph_length(0), 3);
        assert_eq!(field.get_paragraph_length(3), 2);
        // At charIndex == length Flash simulates a character.
        assert_eq!(field.get_paragraph_length(5), 3);
        assert_eq!(field.get_paragraph_length(-1), -1);
        assert_eq!(field.get_paragraph_length(99), -1);
    }

    // -- helpers and display properties ---------------------------------------------------------

    #[test]
    fn raw_xml_and_clipboard_helpers() {
        let mut field = field_with_text("a\rb");
        assert_eq!(field.get_raw_text(), "a\nb");
        assert_eq!(field.get_xml_text(), field.html_text());
        field.set_selection(0, 1).unwrap();
        field.copy_to_clipboard();
        assert_eq!(field.clipboard_text(), "a");
    }

    #[test]
    fn display_properties_storage() {
        let mut field = TextField::new();
        field.name = "status".to_string();
        field.selectable = false;
        field.mouse_enabled = false;
        field.mouse_wheel_enabled = false;
        field.display_as_password = true;
        field.background = true;
        field.background_color = 0x112233;
        field.border = true;
        field.border_color = 0x445566;
        field.embed_fonts = true;
        field.grid_fit_type = GridFitType::Pixel;
        field.sharpness = 0.5;
        field.thickness = 0.25;
        field.anti_alias_type = AntiAliasType::Advanced;
        field.always_show_selection = true;
        field.accessibility_properties = Some(AccessibilityProperties {
            name: Some("Status".to_string()),
            silent: true,
            ..AccessibilityProperties::default()
        });
        field.width = 200.0;
        field.height = 50.0;
        field.x = 10.0;
        field.y = 20.0;
        field.alpha = 0.5;
        field.visible = false;
        field.rotation = 45.0;
        field.scale_x = 2.0;
        field.scale_y = 3.0;
        assert_eq!(field.name, "status");
        assert!(!field.selectable);
        assert!(!field.mouse_enabled);
        assert!(!field.mouse_wheel_enabled);
        assert!(field.display_as_password);
        assert!(field.background);
        assert_eq!(field.background_color, 0x112233);
        assert!(field.border);
        assert_eq!(field.border_color, 0x445566);
        assert!(field.embed_fonts);
        assert_eq!(field.grid_fit_type, GridFitType::Pixel);
        assert!(approx(field.sharpness, 0.5));
        assert!(approx(field.thickness, 0.25));
        assert_eq!(field.anti_alias_type, AntiAliasType::Advanced);
        assert!(field.always_show_selection);
        let access = field.accessibility_properties.as_ref().unwrap();
        assert_eq!(access.name.as_deref(), Some("Status"));
        assert!(access.silent);
        assert!(approx(field.width, 200.0));
        assert!(approx(field.height, 50.0));
        assert!(approx(field.x, 10.0));
        assert!(approx(field.y, 20.0));
        assert!(approx(field.alpha, 0.5));
        assert!(!field.visible);
        assert!(approx(field.rotation, 45.0));
        assert!(approx(field.scale_x, 2.0));
        assert!(approx(field.scale_y, 3.0));
    }

    #[test]
    fn new_field_defaults() {
        let field = TextField::new();
        assert_eq!(field.field_type, TextFieldType::Dynamic);
        assert!(field.selectable);
        assert!(field.mouse_enabled);
        assert!(field.mouse_wheel_enabled);
        assert!(!field.multiline);
        assert!(!field.word_wrap);
        assert_eq!(field.auto_size, TextFieldAutoSize::None);
        assert_eq!(field.max_chars, 0);
        assert_eq!(field.length(), 0);
        assert!(approx(field.width, 100.0));
        assert!(approx(field.height, 100.0));
        assert!(approx(field.alpha, 1.0));
        assert!(field.visible);
        assert!(!field.background);
        assert!(!field.border);
        assert!(!field.condense_white);
        assert!(!field.embed_fonts);
        assert_eq!(field.anti_alias_type, AntiAliasType::Normal);
        assert!(!field.always_show_selection);
        assert!(field.accessibility_properties.is_none());
        assert!(field.restrict.is_allowed('a'));
    }

    #[test]
    fn html_nested_font_and_unknown_tags() {
        let mut field = TextField::new();
        field.set_html_text("<font face=\"Times\">a<font face=\"Arial\">b</font>c</font>");
        assert_eq!(field.text(), "abc");
        let html = field.html_text();
        assert!(html.contains("<FONT FACE=\"Arial\">"), "html: {html}");
        // Unknown tags are ignored; spans are transparent.
        let mut field = TextField::new();
        field.set_html_text("a<span>b</span>c<unknown>d</unknown>");
        assert_eq!(field.text(), "abcd");
        // An unterminated tag is treated as literal text.
        let mut field = TextField::new();
        field.set_html_text("a<b");
        assert_eq!(field.text(), "a<b");
    }

    #[test]
    fn non_multiline_lays_out_as_single_line() {
        let mut field = TextField::new();
        field.multiline = false;
        field.set_text("a\rb");
        let metrics = FixedMetrics;
        assert_eq!(field.num_lines(&metrics, 100.0), 1);
        assert_eq!(field.get_line_text(0, &metrics, 100.0).unwrap(), "a\rb");
        assert_eq!(field.get_line_index_of_char(2, &metrics, 100.0), 0);
    }

    #[test]
    fn text_width_is_max_line_width() {
        let mut field = TextField::new();
        field.multiline = true;
        field.set_text("a\nhello");
        let metrics = FixedMetrics;
        let lines = field.layout(&metrics, 100.0);
        assert_eq!(lines.len(), 2);
        assert!(approx(lines[0].width, 6.0));
        assert!(approx(lines[1].width, 30.0));
        assert!(approx(field.text_width(&metrics, 100.0), 30.0));
    }

    #[test]
    fn get_text_format_index_conventions() {
        let field = field_with_text("hello");
        // begin -1 means 0; end -1 means begin+1.
        let tf = field.get_text_format(-1, 3).unwrap();
        assert_eq!(tf.font.as_deref(), Some("Times"));
        let tf = field.get_text_format(2, -1).unwrap();
        assert_eq!(tf.font.as_deref(), Some("Times"));
        assert!(field.get_text_format(-2, 3).is_err());
        // Ruffle: endIndex <= 0 is out of bounds; begin >= end
        // returns the all-null default format.
        assert!(field.get_text_format(0, 0).is_err());
        assert!(field.get_text_format(0, 1).is_ok());
        let tf = field.get_text_format(3, 3).unwrap();
        assert_eq!(tf, TextFormat::default());
    }

    #[test]
    fn restrict_allow_none_blocks_inserts() {
        let mut field = TextField::new();
        field.restrict = Restrict::from_string("");
        field.insert_text(0, "abc").unwrap();
        assert_eq!(field.text(), "");
    }

    #[test]
    fn html_text_escapes_special_chars() {
        let mut field = TextField::new();
        field.set_text("a<b>&\"c");
        let html = field.html_text();
        assert!(html.contains("a&lt;b&gt;&amp;\"c"), "html: {html}");
    }

    #[test]
    fn selection_collapses_after_replace() {
        let mut field = field_with_text("hello world");
        field.set_selection(0, 5).unwrap();
        field.replace_selected_text("Hi").unwrap();
        assert_eq!(field.text(), "Hi world");
        assert_eq!(field.selection_begin, 2);
        assert_eq!(field.selection_end, 2);
        assert_eq!(field.caret_index, 2);
        assert_eq!(field.selected_text(), "");
    }
}
