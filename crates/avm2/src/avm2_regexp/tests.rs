#[cfg(test)]
mod tests {
    use super::*;

    fn re(pattern: &str, flags: &str) -> Regex {
        Regex::compile(pattern, flags).expect("compile failed")
    }

    fn span(re: &Regex, text: &str) -> Option<(usize, usize)> {
        re.find_at(text, 0).map(|m| (m.start, m.end))
    }

    #[test]
    fn literal_and_from() {
        let r = re("abc", "");
        assert_eq!(span(&r, "xxabcyy"), Some((2, 5)));
        assert_eq!(span(&r, "abc"), Some((0, 3)));
        assert_eq!(r.find_at("xxabcyy", 3), None);
        assert_eq!(r.find_at("xxabcyy", 2).map(|m| (m.start, m.end)), Some((2, 5)));
    }

    #[test]
    fn dot_and_s_flag() {
        assert_eq!(span(&re("a.b", ""), "a\nb"), None);
        assert_eq!(span(&re("a.b", "s"), "a\nb"), Some((0, 3)));
    }

    #[test]
    fn dot_is_one_code_unit() {
        // U+1F600 is two UTF-16 code units.
        assert_eq!(span(&re(".", ""), "\u{1F600}"), Some((0, 1)));
        assert_eq!(span(&re("..", ""), "\u{1F600}"), Some((0, 2)));
        assert_eq!(span(&re("...", ""), "\u{1F600}"), None);
    }

    #[test]
    fn anchors() {
        assert_eq!(span(&re("^a", ""), "ba"), None);
        assert_eq!(span(&re("^a", ""), "ab"), Some((0, 1)));
        assert_eq!(span(&re("a$", ""), "ab"), None);
        assert_eq!(span(&re("a$", ""), "ba"), Some((1, 2)));
    }

    #[test]
    fn multiline_anchors() {
        assert_eq!(span(&re("^c", "m"), "ab\ncd"), Some((3, 4)));
        assert_eq!(span(&re("b$", "m"), "ab\ncd"), Some((1, 2)));
        assert_eq!(span(&re("^b", ""), "ab\ncd"), None);
        assert_eq!(span(&re("a$", "m"), "a\nb"), Some((0, 1)));
    }

    #[test]
    fn character_classes() {
        assert_eq!(span(&re("[abc]+", ""), "xxbbyy"), Some((2, 4)));
        assert_eq!(span(&re("[^a]+", ""), "xaxb"), Some((0, 1)));
        assert_eq!(span(&re("[a-z]+", ""), "HELLO world"), Some((6, 11)));
        assert_eq!(span(&re("[]]", ""), "]x"), Some((0, 1))); // ] first is literal
        assert_eq!(span(&re("[a-]", ""), "-a"), Some((0, 1))); // trailing - literal
    }

    #[test]
    fn shorthands() {
        assert_eq!(span(&re("\\d+", ""), "ab12cd34"), Some((2, 4)));
        assert_eq!(span(&re("\\D+", ""), "ab12cd34"), Some((0, 2)));
        assert_eq!(span(&re("\\w+", ""), " ab"), Some((1, 3)));
        assert_eq!(span(&re("\\s+", ""), "a  b"), Some((1, 3)));
        assert_eq!(span(&re("\\W", ""), "a b"), Some((1, 2)));
        assert_eq!(span(&re("\\S+", ""), "  x"), Some((2, 3)));
        // Negated shorthands inside a class.
        assert_eq!(span(&re("[\\D]+", ""), "ab12"), Some((0, 2)));
        assert_eq!(span(&re("[^\\d]+", ""), "ab12"), Some((0, 2)));
    }

    #[test]
    fn word_boundaries() {
        assert_eq!(span(&re("\\bfoo\\b", ""), "afoobar"), None);
        assert_eq!(span(&re("\\bfoo\\b", ""), "foo bar"), Some((0, 3)));
        assert_eq!(span(&re("\\bfoo\\b", ""), "foo"), Some((0, 3)));
        assert_eq!(span(&re("\\Bfoo", ""), "afoo"), Some((1, 4)));
        assert_eq!(span(&re("\\Bfoo", ""), "foo"), None);
    }

    #[test]
    fn escapes() {
        assert_eq!(span(&re("\\.", ""), "a.b"), Some((1, 2)));
        assert_eq!(span(&re("a\\*b", ""), "a*b"), Some((0, 3)));
        assert_eq!(span(&re("\\\\", ""), "a\\b"), Some((1, 2)));
        assert_eq!(span(&re("\\$", ""), "a$"), Some((1, 2)));
        assert_eq!(span(&re("\\x41", ""), "xAs"), Some((1, 2)));
        assert_eq!(span(&re("\\u0041", ""), "xAs"), Some((1, 2)));
        assert_eq!(span(&re("\\t", ""), "a\tb"), Some((1, 2)));
        assert_eq!(span(&re("[\\r\\n]+", ""), "a\r\nb"), Some((1, 3)));
        assert_eq!(re("[\\r\\n]", "g").replace("hello\nworld", "\\n"), "hello\\nworld");
    }

    #[test]
    fn quantifier_greedy_and_lazy() {
        assert_eq!(span(&re("a+", ""), "aaa"), Some((0, 3)));
        assert_eq!(span(&re("a+?", ""), "aaa"), Some((0, 1)));
        assert_eq!(span(&re("ab?", ""), "a"), Some((0, 1)));
        assert_eq!(span(&re("ab?", ""), "ab"), Some((0, 2)));
        assert_eq!(span(&re("a*", ""), "bbb"), Some((0, 0)));
        assert_eq!(span(&re("a*?b", ""), "aab"), Some((0, 3)));
    }

    #[test]
    fn brace_quantifiers() {
        assert_eq!(span(&re("a{2}", ""), "zaaz"), Some((1, 3)));
        assert_eq!(span(&re("a{2}", ""), "xa"), None);
        assert_eq!(span(&re("a{2,3}", ""), "zaaaa"), Some((1, 4)));
        assert_eq!(span(&re("a{2,3}?", ""), "zaaaa"), Some((1, 3)));
        assert_eq!(span(&re("a{2,}", ""), "zaaa"), Some((1, 4)));
        assert_eq!(span(&re("a{0}", ""), "za"), Some((0, 0)));
        assert_eq!(span(&re("a{0}b", ""), "ab"), Some((1, 2))); // a{0} vanishes: just b
        assert_eq!(span(&re("(ab){2}", ""), "xabab"), Some((1, 5)));
    }

    #[test]
    fn alternation() {
        assert_eq!(span(&re("cat|dog|bird", ""), "xxbird"), Some((2, 6)));
        assert_eq!(span(&re("a|ab", ""), "ab"), Some((0, 1))); // first alternative wins
        assert_eq!(span(&re("a|", ""), "b"), Some((0, 0)));
        assert_eq!(span(&re("^a|b$", ""), "b"), Some((0, 1)));
    }

    #[test]
    fn captures() {
        let r = re("(a)(b)", "");
        let m = r.find_at("xaby", 0).unwrap();
        assert_eq!((m.start, m.end), (1, 3));
        assert_eq!(m.captures[1], Some((1, 2)));
        assert_eq!(m.captures[2], Some((2, 3)));
        let r = re("((a)(b))", "");
        let m = r.find_at("ab", 0).unwrap();
        assert_eq!(m.captures[1], Some((0, 2)));
        assert_eq!(m.captures[2], Some((0, 1)));
        assert_eq!(m.captures[3], Some((1, 2)));
    }

    #[test]
    fn non_capturing_groups() {
        let r = re("(?:ab)+", "");
        let m = r.find_at("xabab", 0).unwrap();
        assert_eq!((m.start, m.end), (1, 5));
        assert_eq!(m.captures.len(), 1); // only the whole match
    }

    #[test]
    fn backreferences() {
        assert_eq!(span(&re("(a)\\1", ""), "xaa"), Some((1, 3)));
        assert_eq!(span(&re("(ab)\\1", ""), "abab"), Some((0, 4)));
        assert_eq!(span(&re("(ab)\\1", ""), "abx"), None);
        // Case-insensitive backreference.
        assert_eq!(span(&re("(abc)\\1", "i"), "ABCabc"), Some((0, 6)));
    }

    #[test]
    fn backreference_unset_matches_empty() {
        // Group 1 never participates; \1 matches empty, so "y" matches.
        assert_eq!(span(&re("(?:(x))?\\1y", ""), "y"), Some((0, 1)));
        assert_eq!(span(&re("(?:(x))?\\1y", ""), "xy"), Some((1, 2)));
    }

    #[test]
    fn lookahead_positive() {
        assert_eq!(span(&re("b(?=c)", ""), "abc"), Some((1, 2)));
        let r = re("(a)(?=b)", "");
        let m = r.find_at("ab", 0).unwrap();
        assert_eq!((m.start, m.end), (0, 1));
        assert_eq!(m.captures[1], Some((0, 1)));
        assert_eq!(span(&re("(?=ab)", ""), "abc"), Some((0, 0)));
        assert_eq!(span(&re("(?=ab)c", ""), "abc"), None);
    }

    #[test]
    fn lookahead_negative() {
        assert_eq!(span(&re("x(?!y)", ""), "xy"), None);
        assert_eq!(span(&re("x(?!y)", ""), "xz"), Some((0, 1)));
        assert_eq!(span(&re("(?!x)a", ""), "ba"), Some((1, 2)));
        // Negative lookahead at a position where the subprogram fails.
        assert_eq!(span(&re("(?!x)", ""), "a"), Some((0, 0)));
    }

    #[test]
    fn lookahead_captures_persist() {
        let r = re("(?=(\\d+))\\1!", "");
        let m = r.find_at("123!", 0).unwrap();
        assert_eq!((m.start, m.end), (0, 4));
        assert_eq!(m.captures[1], Some((0, 3)));
    }

    #[test]
    fn lookahead_nested() {
        assert_eq!(span(&re("a(?=b(?=c))", ""), "abc"), Some((0, 1)));
        assert_eq!(span(&re("a(?!b(?=c))d", ""), "ad"), Some((0, 2)));
    }

    #[test]
    fn lookahead_memo_regression() {
        // LookRet must not be memoized: the same LookRet position can be
        // reached from different lookahead starts with different restored
        // positions. (?=a?)b against "ab" must still find the b at index 1.
        assert_eq!(span(&re("(?=a?)b", ""), "ab"), Some((1, 2)));
        assert_eq!(span(&re("(?=a?)b", ""), "abab"), Some((1, 2)));
    }

    #[test]
    fn case_insensitive() {
        assert_eq!(span(&re("abc", "i"), "xxABCxx"), Some((2, 5)));
        assert_eq!(span(&re("[A-F]", "i"), "b"), Some((0, 1)));
        assert_eq!(span(&re("[a-f]", "i"), "B"), Some((0, 1)));
        // Latin-1 folding.
        assert_eq!(span(&re("caf\u{00e9}", "i"), "CAF\u{00c9}"), Some((0, 4)));
    }

    #[test]
    fn replace_basic_and_g_flag() {
        assert_eq!(re("a", "g").replace("banana", "X"), "bXnXnX");
        assert_eq!(re("a", "").replace("banana", "X"), "bXnana");
        assert_eq!(re("a", "g").replace("bbb", "X"), "bbb");
    }

    #[test]
    fn replace_special_templates() {
        // Match is the 'a' in "xay"; replace keeps the surrounding text.
        assert_eq!(re("a", "").replace("xay", "[$&]"), "x[a]y");
        assert_eq!(re("a", "").replace("xay", "<$`>"), "x<x>y");
        assert_eq!(re("a", "").replace("xay", "$'!"), "xy!y");
        assert_eq!(re("a", "").replace("xay", "$$"), "x$y");
        assert_eq!(re("a", "").replace("xay", "$"), "x$y"); // lone $ literal
    }

    #[test]
    fn replace_groups() {
        assert_eq!(re("(a)(n)", "g").replace("banana", "X$2$1"), "bXnaXnaa");
        // $10 with two groups: group 10 does not exist -> $1 then literal 0.
        assert_eq!(re("(a)(b)", "").replace("ab", "$10"), "a0");
        // Unmatched group expands to empty.
        assert_eq!(re("(?:a)|(b)", "").replace("a", "[$1]"), "[]");
        // Out-of-range group reference is literal (surrounding text kept).
        assert_eq!(re("a", "").replace("xa", "$2"), "x$2");
    }

    #[test]
    fn replace_callback() {
        let r = re("(a)(n)", "g");
        let out = r.replace_with("banana", |m| {
            format!("{}!", m.group_str("banana", 1).unwrap())
        });
        assert_eq!(out, "ba!a!a");
        let r1 = re("a", "");
        let out = r1.replace_with("banana", |m| m.matched_str("banana").to_uppercase());
        assert_eq!(out, "bAnana");
    }

    #[test]
    fn replace_empty_matches() {
        assert_eq!(re("a*", "g").replace("bbb", "-"), "-b-b-b-");
        assert_eq!(re("", "g").replace("xy", "-"), "-x-y-");
    }

    #[test]
    fn find_all_helper() {
        let ms = re("a*", "").find_all("aa");
        let spans: Vec<(usize, usize)> = ms.iter().map(|m| (m.start, m.end)).collect();
        assert_eq!(spans, vec![(0, 2), (2, 2)]);
        let ms = re("b", "g").find_all("abab");
        let spans: Vec<(usize, usize)> = ms.iter().map(|m| (m.start, m.end)).collect();
        assert_eq!(spans, vec![(1, 2), (3, 4)]);
    }

    #[test]
    fn utf16_indices() {
        let r = re("(\u{1F600})", "");
        let m = r.find_at("x\u{1F600}y", 0).unwrap();
        assert_eq!((m.start, m.end), (1, 3));
        assert_eq!(m.captures[1], Some((1, 3)));
        assert_eq!(span(&re("a", ""), "\u{1F600}a"), Some((2, 3)));
    }

    #[test]
    fn empty_pattern_and_bounds() {
        let r = re("", "");
        assert_eq!(r.find_at("abc", 0).map(|m| (m.start, m.end)), Some((0, 0)));
        assert_eq!(r.find_at("abc", 3).map(|m| (m.start, m.end)), Some((3, 3)));
        assert_eq!(r.find_at("abc", 4), None);
        assert_eq!(re("a", "").find_at("aa", 5), None);
        assert_eq!(re("a", "").find_at("aa", 1).map(|m| (m.start, m.end)), Some((1, 2)));
    }

    #[test]
    fn no_infinite_loops() {
        // Nullable bodies in unbounded loops must terminate.
        assert_eq!(span(&re("(?:)*", ""), "abc"), Some((0, 0)));
        assert_eq!(span(&re("(a?)*b", ""), "aab"), Some((0, 3)));
        // Lazy quantifier prefers zero iterations: empty match at 0.
        assert_eq!(span(&re("(?:a?)*?", "s"), "aab"), Some((0, 0)));
        assert_eq!(span(&re("(|a)*", ""), "b"), Some((0, 0)));
        assert_eq!(span(&re("(?:a*)*b", ""), "aabc"), Some((0, 3)));
        // Lazy nullable loop over a long run: matches, and a failing tail
        // must unwind rather than spin.
        let a40 = "a".repeat(40);
        assert_eq!(span(&re("(?:a?)*?$", ""), &a40), Some((0, 40)));
        assert_eq!(span(&re("(?:a?)*?$", ""), &format!("{}b", a40)), Some((41, 41)));
    }

    #[test]
    fn catastrophic_backtracking_is_bounded() {
        // Classic evil patterns: with failure memoization these complete
        // quickly instead of exploding exponentially.
        let text = "a".repeat(40);
        assert_eq!(re("(a+)+b", "").find_at(&text, 0), None);
        let text2 = "x".repeat(40);
        assert_eq!(re("(x+x+)+y", "").find_at(&text2, 0), None);
        let text3 = "a".repeat(40);
        assert_eq!(re("(a|a?)+$", "").find_at(&text3, 0).map(|m| (m.start, m.end)), Some((0, 40)));
    }

    #[test]
    fn invalid_patterns_are_rejected() {
        assert!(Regex::compile("(", "").is_err());
        assert!(Regex::compile(")", "").is_err());
        assert!(Regex::compile("[", "").is_err());
        assert!(Regex::compile("a{2,1}", "").is_err());
        assert!(Regex::compile("\\1", "").is_err()); // no groups
        assert!(Regex::compile("^*", "").is_err()); // nothing to repeat
        assert!(Regex::compile("\\1*", "").is_err());
        assert!(Regex::compile("(?<=a)b", "").is_err()); // lookbehind
        assert!(Regex::compile("(?<!a)b", "").is_err());
        assert!(Regex::compile("(?P<na)", "").is_err()); // missing '>'
        assert!(Regex::compile("(?i)a", "").is_err()); // inline flag
        assert!(Regex::compile("\\p{L}", "").is_err());
        assert!(Regex::compile("a**", "").is_err());
        assert!(Regex::compile("\\x", "").is_err());
        assert!(Regex::compile("\\u12", "").is_err());
        assert!(Regex::compile("a", "y").is_err());
        assert!(Regex::compile("a", "gg").is_err());
        assert!(Regex::compile("a", "G").is_err());
        assert!(Regex::compile("a", "xx").is_err()); // duplicate x
        assert!(Regex::compile("a{999999999}", "").is_err());
    }

    #[test]
    fn match_helpers() {
        let r = re("(\\w+)@(\\w+)", "");
        let m = r.find_at("user@host", 0).unwrap();
        assert_eq!(m.matched_str("user@host"), "user@host");
        assert_eq!(m.group_str("user@host", 1).unwrap(), "user");
        assert_eq!(m.group_str("user@host", 2).unwrap(), "host");
        assert_eq!(m.group_str("user@host", 3), None);
    }

    #[test]
    fn accessors() {
        let r = re("ab", "gi");
        assert_eq!(r.pattern(), "ab");
        assert_eq!(r.flags(), "gi");
        assert!(r.is_global());
        assert_eq!(r.group_count(), 0);
        assert_eq!(re("(a)", "").group_count(), 1);
    }

    #[test]
    fn extended_flag_whitespace_and_comments() {
        // Unescaped whitespace and # comments are ignored in x mode.
        let r = re("a b # trailing comment\nc", "x");
        assert!(r.is_extended());
        assert_eq!(span(&r, "abc"), Some((0, 3)));
        // Without x, whitespace is literal.
        let r2 = re("a b", "");
        assert!(!r2.is_extended());
        assert_eq!(span(&r2, "ab"), None);
        assert_eq!(span(&r2, "a b"), Some((0, 3)));
        // Whitespace inside a character class is significant.
        let r3 = re("[a b]", "x");
        assert_eq!(span(&r3, " "), Some((0, 1)));
        assert_eq!(span(&r3, "c"), None);
        // # inside a character class is literal.
        let r4 = re("[#]", "x");
        assert_eq!(span(&r4, "#x"), Some((0, 1)));
        // Escaped whitespace is preserved.
        let r5 = re("a\\ b", "x");
        assert_eq!(span(&r5, "a b"), Some((0, 3)));
        // Escaped # is preserved (not a comment).
        let r6 = re("a\\#b", "x");
        assert_eq!(span(&r6, "a#b"), Some((0, 3)));
    }

    #[test]
    fn named_groups_and_comment_group() {
        // (?<year>...) form.
        let r = re("(?<year>\\d{4})-(\\d{2})", "");
        assert_eq!(r.capture_names(), vec![("year".to_string(), 1usize)]);
        let m = r.find_at("2024-07", 0).unwrap();
        assert_eq!(m.group_str("2024-07", 1).unwrap(), "2024");
        assert_eq!(m.captures[2], Some((5, 7)));
        // (?P<month>...) form, same numbering scheme.
        let r2 = re("(?P<month>\\d{2})", "");
        assert_eq!(r2.capture_names(), vec![("month".to_string(), 1usize)]);
        let m2 = r2.find_at("07", 0).unwrap();
        assert_eq!(m2.group_str("07", 1).unwrap(), "07");
        // Comment group is zero-width and does not break quantifiers.
        let r3 = re("a(?#skip)b*", "");
        assert_eq!(r3.capture_names().len(), 0);
        assert_eq!(span(&r3, "abbb"), Some((0, 4)));
        // An escaped ')' does not close a comment group.
        let r4 = re("(?#a\\)b)c", "");
        assert_eq!(span(&r4, "c"), Some((0, 1)));
        // Unclosed comment group is rejected.
        assert!(Regex::compile("(?#oops", "").is_err());
    }

    #[test]
    fn extended_url_pattern() {
        let pattern = "(?#comment) ((?P<protocol>[a-zA-Z]+: \\/\\/) (?P<host>[^:\\/]*) (:(?P<port>\\d+))?)? (?P<path>[^?]*)? ((?P<query>.*))? ";
        let r = re(pattern, "x");
        assert!(r.is_extended());
        let names = r.capture_names();
        let expected = vec![
            ("protocol".to_string(), 2usize),
            ("host".to_string(), 3),
            ("port".to_string(), 5),
            ("path".to_string(), 6),
            ("query".to_string(), 8),
        ];
        assert_eq!(names, expected);
        let text = "http://example.org:80/abc?hey";
        let m = r.find_at(text, 0).expect("url should match");
        assert_eq!((m.start, m.end), (0, 29));
        let ix = |n: &str| names.iter().find(|(nm, _)| nm == n).map(|(_, i)| *i).unwrap();
        assert_eq!(m.group_str(text, ix("protocol")).unwrap(), "http://");
        assert_eq!(m.group_str(text, ix("host")).unwrap(), "example.org");
        assert_eq!(m.group_str(text, ix("port")).unwrap(), "80");
        assert_eq!(m.group_str(text, ix("path")).unwrap(), "/abc");
        assert_eq!(m.group_str(text, ix("query")).unwrap(), "?hey");
    }

    #[test]
    fn canonical_flag_order() {
        let r = re("a", "sxgim");
        assert_eq!(r.flags(), "gimsx");
        assert!(r.is_global());
        assert!(r.is_extended());
        let r2 = re("a", "");
        assert_eq!(r2.flags(), "");
        assert!(!r2.is_extended());
    }
}