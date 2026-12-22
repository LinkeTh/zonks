use super::has_markdown;

#[test]
fn emphasis_pairs_are_markdown() {
    for text in [
        "**bold**",
        "a **b** c",
        "*i*",
        "_i_",
        "__b__",
        "a (*b*)",
        "*two words*",
        "x\\n*y*",
        "*x**",
        "**x*",
        "`code` *i*",
        "$$x$$ _i_",
        "*a `b* c`",
        "*x*.",
        "*i* **",
        "é *ü*",
    ] {
        assert!(has_markdown(text, false), "{text:?}");
    }
    for text in [
        "snake_case",
        "my_file_name.ts",
        "__init__.py",
        "2*3*4",
        "a * b * c",
        "[*]",
        "*",
        "**",
        "****",
        "* a *",
        "*a\nb*",
        "a*b*",
        "*a*b",
        "`*code*`",
        "$$a*b*c$$",
        "$$x _i_ y$$",
        "_a__b",
        "*a_",
        "**",
    ] {
        assert!(!has_markdown(text, false), "{text:?}");
    }
}

#[test]
fn links_with_a_destination_are_markdown() {
    for text in [
        "[a](https://x.org)",
        "see [a](/docs) now",
        "[a](b.md)",
        "[a](#sec)",
        "[a](mailto:x)",
        "[a](<b c.md>)",
        "[a](b.md \"t\")",
        "[a [b]](c.md)",
        "x<br>[a](b.md)",
        "\\![a](b.md)",
        "`x` [a](b(c).md)",
        "[1](2) [a](b.md)",
    ] {
        assert!(has_markdown(text, false), "{text:?}");
    }
    for text in [
        "see [1](2)",
        "[TODO](later)",
        "a[i](x.y)",
        "![a](b.png)",
        "[ ](b.md)",
        "`[a](b.md)`",
        "[a](b.md",
        "[a](b.md x)",
        "[a]\\(b.md)",
        "\\[a](b.md)",
        "$$[a](b.md)$$",
        "[a<br>b](c.md)",
        "[a]()",
        "f(x)",
    ] {
        assert!(!has_markdown(text, false), "{text:?}");
    }
    assert!(has_markdown("![a](b.png)", true));
    assert!(!has_markdown("x![a](b.png)", true));
}

/// Hostile labels take linear time.
#[test]
fn long_labels_are_read_in_linear_time() {
    for part in [
        "*a ", "_a ", "**a ", "`", "$$ ", "[", "[a](", "[a](b", "[a](<b ", "<a \"", "](", "\\", "$$`",
    ] {
        assert!(!has_markdown(&part.repeat(200_000 / part.len()), true) || part.contains('$'), "{part:?}");
    }
}
