//! Clean-room E4X / XML core for the RustFlash AVM2 runtime.
//!
//! This module reimplements the Flash `XML` / `XMLList` semantics that the
//! Ruffle AVM2 test corpus (`tools/ruffle_ref/tests/tests/swfs/avm2/xml_*`
//! and `xmldocument_*`) depends on, using plain owned data and no external
//! crates. It is deliberately *not* wired into the interpreter yet; the AVM
//! integration layer will wrap these types.
//!
//! # Conventions
//!
//! * All names, namespace URIs and text are plain `String` (UTF-8). The AVM
//!   layer is responsible for UTF-16 conversion at its boundary (Ruffle does
//!   the same with `WStr`/`AvmString`); no public index in this module is
//!   UTF-16 based.
//! * The tree is owned and parent-less: `XmlNode`s hand out clones, and
//!   mutations are index- or equality-based (`append_child`,
//!   `insert_child_at`, `remove_child`, ...). The E4X `delete xml.a`
//!   operation maps to `remove_child` at the integration layer.
//! * Parsing accepts `&str` (UTF-8). XML declarations (`<?xml ... ?>`) and
//!   doctypes are skipped, never stored.
//!
//! # Semantics replicated from Ruffle / Flash (verified against the corpus)
//!
//! * `to_xml_string()` implements ECMA-357 `ToXMLString`: element text is
//!   escaped with `escape_element_value` (`<` `>` `&`, NUL as `&#x0;`),
//!   attribute values and namespace URIs with `escape_attribute_value`
//!   (`"` `<` `&`, newline/CR/tab as `&#xA;`/`&#xD;`/`&#x9;`, NUL as
//!   `&#x0;`). Attributes are emitted before `xmlns` declarations; empty
//!   elements serialize as `<name/>`; comments as `<!--...-->`;
//!   processing instructions as `<?target content?>` (a space is always
//!   inserted between target and content); CDATA as `<![CDATA[...]]>`.
//! * `to_string()` follows Ruffle's `xml_to_string`: text/CDATA/attribute
//!   nodes yield their raw value; an element with *simple* content (no
//!   element children) yields the concatenation of its children's
//!   `to_string()`, skipping comments and PIs — so
//!   `<animal id="1">Cow</animal>.to_string() == "Cow"` (the corpus
//!   `xml_tostring` test), while complex elements, comments and PIs fall
//!   back to the full `to_xml_string()`.
//! * `XmlList::to_xml_string()` joins item serializations with `'\n'`
//!   (empty list -> empty string). `XmlList::to_string()` concatenates
//!   items' `to_string()` when the list has "simple content" (Ruffle's
//!   `has_simple_content_inner`), otherwise it newline-joins.
//! * `node_kind()` returns `"element"`, `"attribute"`, `"text"` (CDATA
//!   reports `"text"`), `"comment"` or `"processing-instruction"`.
//! * `has_simple_content()` / `has_complex_content()`: an element is simple
//!   when none of its children are elements; text/CDATA/attribute nodes are
//!   simple; comments and PIs are neither.
//! * `text()` returns the *direct* `Text`/`CData` children as a list (Ruffle
//!   behavior); `text_content()` is an extra convenience returning the
//!   recursive concatenation.
//! * The XML constructor rule (`parse_document`): zero nodes -> empty text
//!   node; one node -> that node; several nodes -> exactly one element is
//!   allowed, optionally accompanied by whitespace-only text, CDATA,
//!   comments and PIs; anything else is `MultipleRootElements` (Flash error
//!   1088).
//! * Parser leniency mirrors Flash: dangling `&` and unknown entities are
//!   preserved verbatim; `&#0;` decodes to NUL; illegal numeric character
//!   references are preserved; end tags `</a/>`, `</a />` and `</a b="c">`
//!   are accepted for an open `<a>`; an end tag with no open element is an
//!   error.
//! * `XmlParseOptions` maps to the `new XML(value, ignoreComments,
//!   ignoreProcessingInstructions, ignoreWhitespace)` constructor flags;
//!   the default (all `false`) preserves everything, like Flash. With
//!   `ignore_whitespace`, whitespace-only text nodes are dropped and other
//!   text is trimmed of ASCII whitespace.
//!
//! # Known simplifications
//!
//! * No parent pointers: `parent()` / `childIndex()` are not provided;
//!   `in_scope_namespaces()` returns the cumulative declaration list captured
//!   at parse time (own declarations first, ancestors nearest-first).
//! * Name filters are strings: `"*"` matches any element, `"local"` matches
//!   the local name in any namespace, `"prefix:local"` matches prefix and
//!   local name. Full E4X `Multiname` matching is an integration concern.
//! * No pretty printing: serialization is always the canonical single-line
//!   form (corpus tests run with `XML.prettyPrinting = false`).
//! * Doctype internal subsets are skipped naively (no `>` inside quoted
//!   strings within `[...]` subsets).

include!("avm2_xml/xml_document.rs");
include!("avm2_xml/tests.rs");
