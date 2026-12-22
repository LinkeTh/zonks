use super::{Context, decode_value, placeholder_references};

const A: &str = "\u{fb02}\u{b0}";
const N: &str = "\u{fb02}\u{b0}\u{b0}";
const S: &str = "\u{b6}\u{df}";

fn text(v: &str) -> String {
    decode_value(v, Context::Text).into_owned()
}

#[test]
fn placeholders_decode_to_characters() {
    assert_eq!(text(&format!("a {A}amp{S} b")), "a & b");
    assert_eq!(text(&format!("{N}35{S} x")), "# x");
    assert_eq!(text(&format!("{A}#x41{S}{A}#X41{S}")), "AA");
    assert_eq!(text(&format!("{A}#X3C{S}{A}#X26{S}")), "<&");
    // A lone placeholder is a literal `&` (and `;`).
    assert_eq!(text(&format!("a {A} b{S}")), "a & b;");
    assert_eq!(text(&format!("{A}#;a")), "&#;a");
    assert_eq!(text(&format!("{A}copy{S}{A}nbsp{S}")), "\u{a9}\u{a0}");
    assert_eq!(text(&format!("{A}lt {N}60")), "< <");
    assert_eq!(text(&format!("{A}bogus{S}")), "#bogus;");
    // As do names HTML knows and Mermaid 13 does not.
    assert_eq!(text(&format!("{A}alpha{S}{A}notit{S}{A}a_1{S}")), "#alpha;#notit;#a_1;");
    // Text and attributes differ for legacy names without `;`.
    assert_eq!(text(&format!("{A}copyit{S}")), "\u{a9}it;");
    assert_eq!(decode_value(&format!("{A}copyit{S}"), Context::Attribute), "&copyit;");
    // Literal `&`s and escapes stay literal text.
    assert!(matches!(decode_value("&amp;#1; &lt;", Context::Text), std::borrow::Cow::Borrowed(_)));
    assert_eq!(text(&format!("a&amp;{A}amp{S}&#106;{A} ")), "a&amp;&&#106;& ");
}

#[test]
fn references_to_characters_xml_rejects_are_replaced() {
    for code in ["0", "1", "8", "11", "31", "55296", "57343", "65534", "65535", "1114112"] {
        assert_eq!(text(&format!("a{N}{code}{S}b")), "a\u{fffd}b", "&#{code};");
    }
    for hex in ["1", "D800", "DFFF", "FFFE", "FFFF", "110000", "FFFFFFFFFFFF"] {
        assert_eq!(text(&format!("{A}#x{hex}{S}")), "\u{fffd}", "&#x{hex};");
    }
    // Tab, line feed, carriage return and supplementary characters stay;
    // C1 controls map as HTML maps them.
    assert_eq!(text(&format!("{N}9{S}{N}10{S}{N}13{S}")), "\t\n\r");
    assert_eq!(text(&format!("{N}128{S}{N}129{S}")), "\u{20ac}\u{81}");
    assert_eq!(text(&format!("{N}65536{S}")), "\u{10000}");
}

#[test]
fn values_decode_once() {
    let plain = |v: &str| decode_value(v, Context::Attribute).into_owned();
    assert_eq!(plain(&format!("{N}106{S}avascript{A}colon{S}x")), "javascript:x");
    // A result that spells placeholders is not decoded again.
    let nested = format!("{N}64258{S}{N}176{S}{N}176{S}106{N}182{S}{N}223{S}");
    assert_eq!(plain(&nested), N.to_owned() + "106" + S);
}

#[test]
fn placeholders_are_references_or_as_written() {
    let refs = |v: &str| placeholder_references(v);
    assert_eq!(refs(&format!("a {A}amp{S} {N}35{S} {A}copyright{S}")), "a &amp; &#35; &copyright;");
    assert_eq!(refs(&format!("{A}bogus{S}{A}alpha{S} &alpha;")), "#bogus;#alpha; &alpha;");
    // Without its end, or with nothing in it, a placeholder is no name.
    assert_eq!(refs(&format!("{A}bogus {A}{S} {S}")), "&bogus &; ;");
}

#[test]
fn references_are_those_mermaid_13_decodes() {
    let plain = |v: &str| decode_value(&super::references(v), Context::Text).into_owned();
    assert_eq!(plain("R&D &lt;x&gt; &#35;1 &amp;lt; &copy;"), "R&D <x> #1 &lt; ©");
    assert_eq!(plain("&alpha; && a&b &; &"), "&alpha; && a&b &; &");
}
