use super::*;
#[test]
fn unsupported_icon_resources_and_markup_remain_explicit() {
    for body in [
        "<image href=\"https://example.invalid/icon.svg\"/>",
        "<path d=\"M0 0 L10 10\" onclick=\"foreign()\"/>",
        "<path d=\"M0 0 A10 10 0 0 0 20 20\"/>",
        "<path d=\"M1e2 0 L0 10\"/>",
        "<path d=\"M0 0\">",
    ] {
        assert!(viewport(body, 80, 80, 48.0).is_err(), "{body}");
    }
}
