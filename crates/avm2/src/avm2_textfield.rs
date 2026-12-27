//! Clean-room, std-only, AVM2-free model of `flash.text.TextField`
//! and its supporting `flash.text` types, for the AVM2 trace tests.
//!
//! Scope:
//! * Enums `TextFieldType`, `TextFieldAutoSize`, `AntiAliasType`,
//!   `GridFitType`, `TextFormatAlign`, `TextFormatDisplay` with the
//!   exact AS3 string values; `TextLineMetrics`; `TextFormat` with
//!   nullable (inheritable) fields and Flash's default format
//!   (Times 12, black, left, block, kerning off, zero margins).
//! * `TextField` properties: text/htmlText, defaultTextFormat, name,
//!   type, selectable, mouseEnabled, mouseWheelEnabled, multiline,
//!   wordWrap, autoSize, displayAsPassword, maxChars, restrict,
//!   length, numLines, caretIndex, selection indices, textWidth,
//!   textHeight, width/height/x/y/alpha/visible/rotation/scaleX/
//!   scaleY, background/backgroundColor/border/borderColor,
//!   condenseWhite, embedFonts, gridFitType, sharpness, thickness,
//!   antiAliasType, alwaysShowSelection, accessibilityProperties.
//! * Methods: appendText, insertText, replaceText,
//!   replaceSelectedText, setSelection, getLineMetrics, getLineText,
//!   getLineLength, getCharIndexAtPoint, getLineIndexAtPoint,
//!   getLineIndexOfChar, getFirstCharInParagraph,
//!   getParagraphLength, getTextFormat, setTextFormat, textRuns /
//!   getTextRunInfo, getRawText, getXMLText, copyToClipboard.
//! * HTML parsing into formatted text runs (`b/i/u/font/a/p/br/span/
//!   img/textformat` with attributes, entity decoding, whitespace
//!   condensing) and Flash-style `htmlText` serialization.
//! * Line wrapping and measurement behind a pluggable
//!   `TextMetrics` callback (char widths + line ascent/descent/
//!   leading); the host supplies real font metrics.
//!
//! Error ids/messages are derived from Ruffle's AVM2 layer:
//! #2006 "The supplied index is out of bounds." (RangeError),
//! #2007 "Parameter %1 must be non-null.", #2008 "Parameter %1 must
//! be one of the accepted values.".
//!
//! Deliberate simplifications: `restrict` implements Flash's
//! interval-list semantics (not a full regex); `maxChars` is
//! enforced on insert/append/replace (user-input-like methods) but
//! not on programmatic `text`/`htmlText` assignment; images
//! (`<img>`) are recorded as runs without layout boxes; the
//! `htmlText` serializer follows Flash's tag shape but is not
//! guaranteed byte-identical in every attribute combination;
//! `getRawText`/`getXMLText`/`copyToClipboard` are model helpers
//! (not AS3 TextField API) provided for the trace tests.

// ---------------------------------------------------------------------------
// Enums with exact AS3 string values
// ---------------------------------------------------------------------------

include!("avm2_textfield/text_model.rs");
include!("avm2_textfield/text_layout_html.rs");
