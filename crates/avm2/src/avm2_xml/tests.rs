#[cfg(test)]
mod tests {
    use super::*;

    fn opts() -> XmlParseOptions {
        XmlParseOptions::default()
    }

    fn ignore_ws() -> XmlParseOptions {
        XmlParseOptions { ignore_whitespace: true, ..Default::default() }
    }

    fn no_comments() -> XmlParseOptions {
        XmlParseOptions { ignore_comments: true, ..Default::default() }
    }

    fn no_pis() -> XmlParseOptions {
        XmlParseOptions { ignore_processing_instructions: true, ..Default::default() }
    }

    #[test]
    fn parse_simple_element_roundtrip() {
        let src = "<a href=\"x\">hi</a>";
        let doc = parse_document(src, &opts()).unwrap();
        assert_eq!(doc.node_kind(), "element");
        assert_eq!(doc.local_name(), Some("a"));
        assert_eq!(doc.attributes().len(), 1);
        assert_eq!(doc.text().len(), 1);
        assert_eq!(doc.text_content(), "hi");
        assert_eq!(doc.to_xml_string(), src);
    }

    #[test]
    fn empty_element_serializes_self_closing() {
        let a = parse_document("<a/>", &opts()).unwrap();
        assert_eq!(a.to_xml_string(), "<a/>");
        // <a></a> has no children either -> same canonical form.
        let b = parse_document("<a></a>", &opts()).unwrap();
        assert_eq!(b.to_xml_string(), "<a/>");
        assert_eq!(a, b);
    }

    #[test]
    fn nested_children_and_elements_filters() {
        let doc = parse_document("<r><a/><b/><a/></r>", &opts()).unwrap();
        assert_eq!(doc.children().len(), 3);
        assert_eq!(doc.elements("a").len(), 2);
        assert_eq!(doc.elements("b").len(), 1);
        assert_eq!(doc.elements("c").len(), 0);
        assert_eq!(doc.descendants("a").len(), 2);
        assert_eq!(doc.length(), 1); // XML nodes are singletons
        assert_eq!(doc.element_data().unwrap().to_xml_string(), "<r><a/><b/><a/></r>");
    }

    #[test]
    fn named_entities_decode() {
        let doc = parse_document("<a>&lt;&gt;&amp;&quot;&apos;</a>", &opts()).unwrap();
        assert_eq!(doc.text_content(), "<>&\"'");
        // Re-serialization escapes < > & but leaves " and ' as-is in text.
        assert_eq!(doc.to_xml_string(), "<a>&lt;&gt;&amp;\"'</a>");
    }

    #[test]
    fn numeric_entities_decode() {
        let doc = parse_document("<a>&#65;&#x42;&#0;&#x1F600;</a>", &opts()).unwrap();
        assert_eq!(doc.text_content(), "AB\0\u{1F600}");
    }

    #[test]
    fn illegal_char_refs_preserved() {
        // Control characters and surrogates are illegal in XML char refs;
        // Flash keeps the entity text verbatim.
        let doc = parse_document("<a>&#1;&#xD800;</a>", &opts()).unwrap();
        assert_eq!(doc.text_content(), "&#1;&#xD800;");
    }

    #[test]
    fn dangling_amp_and_unknown_entities_preserved() {
        let doc = parse_document("<a>A& &foo; &amp</a>", &opts()).unwrap();
        assert_eq!(doc.text_content(), "A& &foo; &amp");
    }

    #[test]
    fn cdata_preserved_raw() {
        let doc = parse_document("<a><![CDATA[ <&> &amp; ]]></a>", &opts()).unwrap();
        assert_eq!(doc.text_content(), " <&> &amp; ");
        assert_eq!(doc.to_xml_string(), "<a><![CDATA[ <&> &amp; ]]></a>");
        // to_string of simple content yields the raw CDATA data.
        assert_eq!(doc.to_string(), " <&> &amp; ");
    }

    #[test]
    fn comments_parse_serialize_and_option() {
        let nodes = parse_nodes("<!-- hi --><a/>", &opts()).unwrap();
        assert_eq!(nodes.len(), 2);
        assert_eq!(nodes[0].node_kind(), "comment");
        assert_eq!(nodes[0].to_xml_string(), "<!-- hi -->");
        let filtered = parse_nodes("<!-- hi --><a/>", &no_comments()).unwrap();
        assert_eq!(filtered.len(), 1);
        assert!(filtered[0].is_element());
    }

    #[test]
    fn processing_instructions() {
        let doc = parse_document("<a><?target content?></a>", &opts()).unwrap();
        let pis = doc.processing_instructions();
        assert_eq!(pis.len(), 1);
        assert_eq!(pis.to_xml_string(), "<?target content?>");
        // No-space PI: target only, empty content; serialization adds a space.
        let pi = parse_nodes("<?foo?>", &opts()).unwrap().pop().unwrap();
        assert_eq!(pi.node_kind(), "processing-instruction");
        assert_eq!(pi.to_xml_string(), "<?foo ?>");
        // PI option: PIs are skipped when ignored.
        let only = parse_nodes("<?t x?><a/>", &no_pis()).unwrap();
        assert_eq!(only.len(), 1);
        assert!(only[0].is_element());
    }

    #[test]
    fn xml_declaration_and_doctype_skipped() {
        let nodes = parse_nodes("<?xml version=\"1.0\"?><!DOCTYPE a><a/>", &opts()).unwrap();
        assert_eq!(nodes.len(), 1);
        assert!(nodes[0].is_element());
    }

    #[test]
    fn default_namespace() {
        let doc = parse_document("<a xmlns=\"urn:x\"><b/></a>", &opts()).unwrap();
        let a = doc.qname().unwrap();
        assert_eq!((a.namespace.as_str(), a.local.as_str()), ("urn:x", "a"));
        let b = doc.children().get(0).unwrap().clone();
        assert_eq!(b.qname().unwrap().namespace, "urn:x");
        // b inherits the default ns but does not re-declare it.
        assert_eq!(doc.to_xml_string(), "<a xmlns=\"urn:x\"><b/></a>");
    }

    #[test]
    fn prefixed_namespace_roundtrip() {
        let src = "<p:a xmlns:p=\"urn:p\"><p:b c=\"1\"/></p:a>";
        let doc = parse_document(src, &opts()).unwrap();
        let q = doc.qname().unwrap();
        assert_eq!((q.prefix.as_str(), q.local.as_str(), q.namespace.as_str()), ("p", "a", "urn:p"));
        assert_eq!(doc.to_xml_string(), src);
    }

    #[test]
    fn unbound_prefix_is_error() {
        assert!(matches!(
            parse_document("<p:a/>", &opts()),
            Err(XmlError::UnknownNamespace(p)) if p == "p"
        ));
    }

    #[test]
    fn attribute_namespace_and_order() {
        let src = "<a p:x=\"1\" xmlns:p=\"urn:p\"/>";
        let doc = parse_document(src, &opts()).unwrap();
        let attr = doc.attributes().get(0).unwrap().clone();
        let q = attr.qname().unwrap();
        assert_eq!((q.prefix.as_str(), q.local.as_str(), q.namespace.as_str()), ("p", "x", "urn:p"));
        // Attributes are emitted before xmlns declarations (Ruffle order).
        assert_eq!(doc.to_xml_string(), src);
    }

    #[test]
    fn duplicate_attribute_is_error() {
        assert!(matches!(
            parse_document("<a x=\"1\" x=\"2\"/>", &opts()),
            Err(XmlError::DuplicateAttribute(_))
        ));
    }

    #[test]
    fn tostring_vs_toxmlstring_corpus_semantics() {
        // The xml_tostring corpus cases:
        let xml = parse_document("<animal id=\"1\">Cow</animal>", &opts()).unwrap();
        assert_eq!(xml.to_string(), "Cow");
        assert_eq!(xml.to_xml_string(), "<animal id=\"1\">Cow</animal>");

        let xml = parse_document("<animals><animal id=\"1\">Cow</animal></animals>", &opts()).unwrap();
        assert_eq!(xml.to_string(), "<animals><animal id=\"1\">Cow</animal></animals>");

        let c = parse_nodes("<!-- some comment -->", &opts()).unwrap().pop().unwrap();
        assert_eq!(c.to_string(), "<!-- some comment -->");
        assert_eq!(c.to_string(), c.to_xml_string());
    }

    #[test]
    fn escape_helpers_exact() {
        assert_eq!(escape_element_value("a<b>&c\0"), "a&lt;b&gt;&amp;c&#x0;");
        assert_eq!(
            escape_attribute_value("a\"b<>&\n\r\t\0"),
            "a&quot;b&lt;>&amp;&#xA;&#xD;&#x9;&#x0;"
        );
        assert_eq!(quote_attribute_value("x\"y"), "\"x&quot;y\"");
    }

    #[test]
    fn attribute_value_escaping_in_document() {
        let src = "<foo><bar x=\"a&quot;b\">&gt;&amp;&lt;</bar></foo>";
        let doc = parse_document(src, &opts()).unwrap();
        // Complex content: toString == toXMLString (corpus case 4).
        assert_eq!(doc.to_string(), src);
    }

    #[test]
    fn xml_list_newline_join_and_to_string() {
        let list = XmlList::new(parse_nodes("<a>1</a><b>2</b>", &opts()).unwrap());
        assert_eq!(list.len(), 2);
        assert_eq!(list.to_xml_string(), "<a>1</a>\n<b>2</b>");
        // Element items are never "simple content" as a multi-item list ->
        // newline join (Ruffle has_simple_content_inner).
        assert!(!list.has_simple_content());
        assert_eq!(list.to_string(), "<a>1</a>\n<b>2</b>");
        // Empty list.
        let empty = XmlList::default();
        assert_eq!(empty.to_xml_string(), "");
        assert_eq!(empty.to_string(), "");
    }

    #[test]
    fn xml_list_complex_uses_newline_join() {
        let items = parse_nodes("<r><a/></r><s/>", &opts()).unwrap();
        let list = XmlList::new(items);
        assert!(!list.has_simple_content());
        assert!(list.has_complex_content());
        assert_eq!(list.to_string(), "<r><a/></r>\n<s/>");
    }

    #[test]
    fn xml_list_filters() {
        let list = XmlList::new(parse_nodes("<r><a x=\"1\"/><a x=\"2\"/></r>", &opts()).unwrap());
        // The single item is <r>; its children are the two <a> elements.
        assert_eq!(list.descendants("a").len(), 2);
        assert_eq!(list.elements("a").len(), 2);
        assert_eq!(list.children().len(), 2);
        // attribute() filters each item's OWN attributes; <r> has none.
        assert_eq!(list.attribute("x").len(), 0);
        assert_eq!(list.children().attribute("x").len(), 2);
        assert_eq!(list.text().len(), 0);
        let first_a = list.children().get(0).unwrap().clone();
        assert_eq!(first_a.attribute("x").len(), 1);
    }

    #[test]
    fn node_kind_and_content_predicates() {
        let doc = parse_document("<a>text<b/></a>", &opts()).unwrap();
        assert!(doc.has_complex_content());
        assert!(!doc.has_simple_content());
        let simple = parse_document("<a>text</a>", &opts()).unwrap();
        assert!(simple.has_simple_content());
        assert!(!simple.has_complex_content());
        let c = XmlNode::comment("x");
        assert_eq!(c.node_kind(), "comment");
        assert!(!c.has_simple_content());
        assert!(!c.has_complex_content());
        let cd = XmlNode::cdata("x");
        assert_eq!(cd.node_kind(), "text");
        assert!(cd.has_simple_content());
        let attr = XmlNode::attribute_node("a", "1").unwrap();
        assert_eq!(attr.node_kind(), "attribute");
        assert!(attr.has_simple_content());
    }

    #[test]
    fn text_method_returns_direct_text_children() {
        let doc = parse_document("<a>he<b>ll</b>o</a>", &opts()).unwrap();
        let t = doc.text();
        assert_eq!(t.len(), 2);
        assert_eq!(t.to_string(), "heo"); // Ruffle: direct text children only
        assert_eq!(doc.text_content(), "hello"); // convenience: recursive
    }

    #[test]
    fn mutations_append_prepend_insert_remove() {
        let mut doc = parse_document("<r><b/></r>", &opts()).unwrap();
        doc.append_child(XmlNode::text_node("!"));
        doc.prepend_child(XmlNode::cdata("c"));
        doc.insert_child_at(1, XmlNode::comment("m"));
        assert_eq!(doc.to_xml_string(), "<r><![CDATA[c]]><!--m--><b/>!</r>");
        let removed = doc.remove_child_at(1).unwrap(); // the comment
        assert_eq!(removed.node_kind(), "comment");
        assert_eq!(doc.to_xml_string(), "<r><![CDATA[c]]><b/>!</r>");
        assert!(doc.remove_child(& XmlNode::text_node("!")));
        assert_eq!(doc.to_xml_string(), "<r><![CDATA[c]]><b/></r>");
        assert!(!doc.remove_child(&XmlNode::text_node("!")));
    }

    #[test]
    fn copy_is_independent() {
        let mut doc = parse_document("<r><a/></r>", &opts()).unwrap();
        let copy = doc.copy();
        doc.append_child(XmlNode::text_node("x"));
        assert_eq!(doc.to_xml_string(), "<r><a/>x</r>");
        assert_eq!(copy.to_xml_string(), "<r><a/></r>");
    }

    #[test]
    fn normalize_merges_adjacent_text() {
        let mut d2 = parse_document("<r/>", &opts()).unwrap();
        d2.append_child(XmlNode::text_node("a"));
        d2.append_child(XmlNode::text_node("b"));
        d2.append_child(XmlNode::cdata("c"));
        d2.append_child(XmlNode::text_node("d"));
        d2.normalize();
        // Text merges with text; CDATA stays separate.
        assert_eq!(d2.to_xml_string(), "<r>ab<![CDATA[c]]>d</r>");
    }

    #[test]
    fn attributes_set_and_remove() {
        let mut doc = parse_document("<r/>", &opts()).unwrap();
        doc.set_attribute("x", "1").unwrap();
        doc.set_attribute("y", "2").unwrap();
        doc.set_attribute("x", "3").unwrap();
        assert_eq!(doc.to_xml_string(), "<r x=\"3\" y=\"2\"/>");
        assert_eq!(doc.remove_attribute("x"), Some("3".to_string()));
        assert_eq!(doc.remove_attribute("nope"), None);
        assert_eq!(doc.to_xml_string(), "<r y=\"2\"/>");
    }

    #[test]
    fn add_namespace_and_in_scope() {
        let mut doc = parse_document("<a/>", &opts()).unwrap();
        doc.add_namespace("p", "urn:p");
        assert_eq!(doc.in_scope_namespaces().len(), 1);
        assert_eq!(doc.to_xml_string(), "<a xmlns:p=\"urn:p\"/>");
        // Nested element inherits.
        let nested = parse_document("<a xmlns=\"urn:x\"><b/></a>", &opts()).unwrap();
        let b = nested.children().get(0).unwrap().clone();
        assert_eq!(b.in_scope_namespaces().len(), 1);
        assert_eq!(b.in_scope_namespaces()[0].uri, "urn:x");
    }

    #[test]
    fn document_constructor_rules() {
        // Empty -> empty text node.
        let doc = parse_document("", &opts()).unwrap();
        assert_eq!(doc.node_kind(), "text");
        assert_eq!(doc.text_content(), "");
        // Whitespace around a single element is fine.
        let doc = parse_document("  <a/>  ", &opts()).unwrap();
        assert!(doc.is_element());
        // Comments/CDATA may accompany the single element.
        let doc = parse_document("<!--c--><a><![CDATA[x]]></a>", &opts()).unwrap();
        assert!(doc.is_element());
        // Two elements -> error.
        assert!(matches!(parse_document("<a/><b/>", &opts()), Err(XmlError::MultipleRootElements)));
        // Trailing text -> error.
        assert!(matches!(parse_document("<a/>tail", &opts()), Err(XmlError::MultipleRootElements)));
        // Two comments, no element -> error.
        assert!(matches!(parse_document("<!--a--><!--b-->", &opts()), Err(XmlError::MultipleRootElements)));
    }

    #[test]
    fn lenient_end_tags() {
        assert!(parse_document("<a>x</a />", &opts()).is_ok());
        assert!(parse_document("<a>x</a/>", &opts()).is_ok());
        assert!(parse_document("<a>x</a attr=\"y\">", &opts()).is_ok());
        assert!(matches!(
            parse_document("<a>x</b>", &opts()),
            Err(XmlError::MismatchedEndTag { .. })
        ));
        assert!(matches!(parse_document("<a>x</ab>", &opts()), Err(XmlError::MismatchedEndTag { .. })));
        assert!(matches!(parse_document("</a>", &opts()), Err(XmlError::UnmatchedEndTag)));
        assert!(matches!(parse_document("<a>", &opts()), Err(XmlError::UnexpectedEnd)));
        assert!(matches!(parse_document("<a><!--x</a>", &opts()), Err(XmlError::UnexpectedEnd)));
    }

    #[test]
    fn ignore_whitespace_option() {
        let doc = parse_document("<a>  <b/>  </a>", &ignore_ws()).unwrap();
        assert_eq!(doc.children().len(), 1);
        assert_eq!(doc.to_xml_string(), "<a><b/></a>");
        let doc = parse_document("<a> x <b/></a>", &ignore_ws()).unwrap();
        assert_eq!(doc.text().len(), 1);
        assert_eq!(doc.text_content(), "x");
        // Without the option, whitespace is preserved.
        let doc = parse_document("<a>  <b/>  </a>", &opts()).unwrap();
        assert_eq!(doc.text().len(), 2);
    }

    #[test]
    fn namespace_shadowing_and_in_scope_order() {
        let src = "<a xmlns:p=\"urn:1\"><b xmlns:p=\"urn:2\"><p:c/></b></a>";
        let doc = parse_document(src, &opts()).unwrap();
        // <p:c> resolves to the inner declaration.
        let b = doc.children().get(0).unwrap().clone();
        let c = b.children().get(0).unwrap().clone();
        assert_eq!(c.qname().unwrap().namespace, "urn:2");
        // Round-trip keeps both declarations.
        assert_eq!(doc.to_xml_string(), src);
        // Standalone serialization of <b> emits its own declaration; the
        // inner <p:c> resolves the prefix through it (no re-declaration).
        assert_eq!(b.to_xml_string(), "<b xmlns:p=\"urn:2\"><p:c/></b>");
    }

    #[test]
    fn default_ns_shadowing() {
        let src = "<a xmlns=\"urn:1\"><b xmlns=\"urn:2\"><c/></b></a>";
        let doc = parse_document(src, &opts()).unwrap();
        let b = doc.children().get(0).unwrap().clone();
        let c = b.children().get(0).unwrap().clone();
        assert_eq!(c.qname().unwrap().namespace, "urn:2");
        assert_eq!(doc.to_xml_string(), src);
    }

    #[test]
    fn qname_parse() {
        assert_eq!(QName::parse("abc").unwrap().local, "abc");
        let q = QName::parse("p:abc").unwrap();
        assert_eq!((q.prefix.as_str(), q.local.as_str()), ("p", "abc"));
        assert!(QName::parse("").is_err());
        assert!(QName::parse(":abc").is_err());
        assert!(QName::parse("abc:").is_err());
        assert!(QName::parse("a b").is_err());
        assert_eq!(QName::unqualified("x").display_name(), "x");
    }

    #[test]
    fn name_filter_matching() {
        assert!(NameFilter::parse("*").matches(&QName::unqualified("any")));
        assert!(NameFilter::parse("a").matches(&QName::unqualified("a")));
        assert!(!NameFilter::parse("a").matches(&QName::unqualified("b")));
        let q = QName { namespace: "u".into(), prefix: "p".into(), local: "a".into() };
        assert!(NameFilter::parse("p:a").matches(&q));
        assert!(!NameFilter::parse("p:b").matches(&q));
        // A bare local name matches in any namespace.
        assert!(NameFilter::parse("a").matches(&q));
    }

    #[test]
    fn nested_document_roundtrip_with_mixed_content() {
        let src = concat!(
            "<catalog xmlns=\"urn:cat\">",
            "<book id=\"1\"><title>Xml &amp; Co</title></book>",
            "<!-- note --><note><![CDATA[a<b]]></note>",
            "</catalog>"
        );
        let doc = parse_document(src, &opts()).unwrap();
        assert_eq!(doc.to_xml_string(), src);
        assert_eq!(doc.elements("book").len(), 1);
        assert_eq!(doc.elements("book").get(0).unwrap().text_content(), "Xml & Co");
        assert_eq!(doc.descendants("title").len(), 1);
    }

    #[test]
    fn attribute_entities_decode() {
        let doc = parse_document("<a x=\"&lt;&amp;&#65;\">v</a>", &opts()).unwrap();
        let attr = doc.attributes().get(0).unwrap().clone();
        match &attr.kind {
            XmlKind::Attribute(_, v) => assert_eq!(v, "<&A"),
            _ => panic!("expected attribute"),
        }
    }

    #[test]
    fn single_child_string_attr_quoting() {
        let doc = parse_document("<a x='single'>v</a>", &opts()).unwrap();
        // Single-quoted input serializes with double quotes.
        assert_eq!(doc.to_xml_string(), "<a x=\"single\">v</a>");
    }

    #[test]
    fn list_to_string_skips_comments_and_pis() {
        // Single comment item: has_simple_content is false for comments ->
        // falls back to newline join (full serialization).
        let list = XmlList::new(parse_nodes("<!--c-->", &opts()).unwrap());
        assert_eq!(list.to_xml_string(), "<!--c-->");
        assert_eq!(list.to_string(), "<!--c-->");
        // Text items concatenate.
        let list = XmlList::new(parse_nodes("a<!--c-->b", &opts()).unwrap());
        assert_eq!(list.to_string(), "ab");
    }

    #[test]
    fn cdata_not_decoded_inside() {
        let doc = parse_document("<a><![CDATA[&lt;]]></a>", &opts()).unwrap();
        assert_eq!(doc.text_content(), "&lt;");
    }

    #[test]
    fn empty_tag_name_and_markup_errors() {
        assert!(parse_document("<>", &opts()).is_err());
        assert!(parse_document("<a b>x</a>", &opts()).is_err()); // attribute without value
        assert!(parse_document("<a b=x>x</a>", &opts()).is_err()); // unquoted value
    }
}