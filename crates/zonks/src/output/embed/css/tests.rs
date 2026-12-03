use super::*;

/// The computed (families, weight, italic) of the element with id `target`.
fn computed(svg: &str, target: &str) -> Result<(Option<String>, u16, bool)> {
    let doc = roxmltree::Document::parse(svg).unwrap();
    let sheet = Sheet::parse(&doc, Keep::Fonts(&var_references(svg)))?;
    let mut chain: Vec<Node> = doc
        .descendants()
        .find(|n| n.attribute("id") == Some(target))
        .unwrap()
        .ancestors()
        .filter(Node::is_element)
        .collect();
    chain.reverse();
    let mut state = Computed::initial();
    for node in chain {
        state = sheet.compute(node, &state)?;
    }
    Ok((state.families, state.weight, state.italic))
}

fn svg(style: &str, body: &str) -> String {
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\" id=\"r\"><style>{style}</style>{body}</svg>")
}

#[test]
fn the_cascade_follows_specificity_order_and_importance() {
    let body = "<g class=\"a b\"><text id=\"t\" class=\"c\" font-family=\"attr\">x</text></g>";
    let family = |style: &str| computed(&svg(style, body), "t").unwrap().0;
    assert_eq!(family("").as_deref(), Some("attr"));
    assert_eq!(family("#r{font-family:root}").as_deref(), Some("attr"));
    assert_eq!(family("#r text{font-family:x}text{font-family:y}").as_deref(), Some("x"));
    assert_eq!(family(".a.b .c{font-family:x}#r .c{font-family:y}").as_deref(), Some("y"));
    assert_eq!(family(".c{font-family:x}.c{font-family:y}").as_deref(), Some("y"));
    assert_eq!(family(".c{font-family:x!important}#r .c{font-family:y}").as_deref(), Some("x"));
    assert_eq!(family("g>text{font-family:x}svg>text{font-family:y}").as_deref(), Some("x"));
    assert_eq!(family(".c:hover{font-family:x}").as_deref(), Some("attr"));
    assert_eq!(family(".c::before{font-family:x}").as_deref(), Some("attr"));
    assert_eq!(family(":not(.b) .c{font-family:x}").as_deref(), Some("x"));
    assert_eq!(family("svg :not(.b)>.c{font-family:x}").as_deref(), Some("attr"));
    assert_eq!(family("[class~=\"b\"] text:first-child{font-family:x}").as_deref(), Some("x"));
    assert_eq!(family("text:nth-of-type(2n){font-family:x}").as_deref(), Some("attr"));
    assert_eq!(
        family("@media screen{.c{font-family:x}}@keyframes k{from{font-family:y}}").as_deref(),
        Some("x")
    );
    // Inline styles beat rules, `!important` rules beat inline styles.
    let inline = "<text id=\"t\" class=\"c\" style=\"font-family: inline\">x</text>";
    assert_eq!(computed(&svg("#r .c{font-family:x}", inline), "t").unwrap().0.as_deref(), Some("inline"));
    assert_eq!(
        computed(&svg(".c{font-family:x !important}", inline), "t").unwrap().0.as_deref(),
        Some("x")
    );
}

#[test]
fn values_inherit_and_resolve() {
    let body = "<g id=\"g\" style=\"font-weight: 600; --f: Foo, serif\"><text id=\"t\" class=\"c\">x</text></g>";
    let get = |style: &str| computed(&svg(style, body), "t").unwrap();
    assert_eq!(get(""), (None, 600, false));
    assert_eq!(get(".c{font-family:var(--f)}"), (Some("Foo, serif".into()), 600, false));
    assert_eq!(get(".c{font-family:var(--missing, Bar)}").0.as_deref(), Some("Bar"));
    assert_eq!(get("#r{font-family:a}.c{font-family:inherit}").0.as_deref(), Some("a"));
    assert_eq!(get("#r{font-family:a}.c{font-family:initial}").0, None);
    assert_eq!(get(".c{font-weight:bolder}").1, 900);
    assert_eq!(get(".c{font-weight:lighter}").1, 400);
    assert!(get(".c{font-style:oblique 10deg}").2);
}

#[test]
fn unsupported_css_fails_explicitly() {
    let body = "<text id=\"t\" class=\"c\">x</text>";
    let error = |style: &str| format!("{:#}", computed(&svg(style, body), "t").unwrap_err());
    assert!(error(".c{font:bold 12px x}").contains("`font` shorthand"));
    assert!(error(".c:has(x){font-family:x}").contains(":has"));
    assert!(error("svg|text{font-weight:bold}").contains("cannot be resolved"));
    assert!(error(".c{font-weight:heavy}").contains("heavy"));
    // A rule that sets no font property is never resolved.
    assert!(computed(&svg(".c:has(x){fill:red}", body), "t").is_ok());
}

#[test]
fn many_sequential_vars_are_not_a_cycle() {
    let body = "<g style=\"--f: a\"><text id=\"t\" class=\"c\">x</text></g>";
    let style = format!(".c{{font-family:{}}}", vec!["var(--f)"; 20].join(", "));
    assert_eq!(computed(&svg(&style, body), "t").unwrap().0.unwrap(), vec!["a"; 20].join(", "));
    let cyclic = "<g style=\"--f: var(--g); --g: var(--f)\"><text id=\"t\" class=\"c\">x</text></g>";
    assert!(computed(&svg(".c{font-family:var(--f)}", cyclic), "t").is_err());
    // Neither a long run of references nor references fanning out on every
    // level may exhaust the stack or expand without bound.
    let style = format!(".c{{font-family:{}}}", "var(--f)".repeat(200_000));
    assert!(computed(&svg(&style, body), "t").is_err());
    let mut vars = String::from("--a0: x");
    for i in 1..=12 {
        vars += &format!("; --a{i}: {}", format!("var(--a{}) ", i - 1).repeat(8));
    }
    let fan = format!("<g style=\"{vars}\"><text id=\"t\" class=\"c\">x</text></g>");
    assert!(computed(&svg(".c{font-family:var(--a12)}", &fan), "t").is_err());
}

#[test]
fn extreme_nth_arguments_do_not_overflow() {
    // The text is the second child, after `<style>`.
    let body = "<text id=\"t\" class=\"c\">x</text>";
    let family = |style: &str| computed(&svg(style, body), "t").unwrap().0;
    assert_eq!(family("text:nth-child(2n-9223372036854775808){font-family:x}").as_deref(), Some("x"));
    assert_eq!(family("text:nth-child(2n-9223372036854775807){font-family:x}"), None);
    assert_eq!(family("text:nth-child(-n+9223372036854775807){font-family:x}").as_deref(), Some("x"));
    assert_eq!(family("text:nth-child(-n-9223372036854775808){font-family:x}"), None);
}
