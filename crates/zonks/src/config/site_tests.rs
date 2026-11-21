use super::{ConfigState, SITE_SETTINGS};
use serde_json::{Value, json};

/// The settings kept outside a render are the built site's, and the site
/// built per render is `setSiteConfig`'s.
#[test]
fn kept_site_settings_are_the_built_sites() {
    let options = [
        json!({}),
        json!({"maxTextSize": 100}),
        json!({"maxTextSize": null}),
        json!({"maxTextSize": "90"}),
        json!({"maxTextSize": {"a": 1}}),
        json!({"maxTextSize": [1, 1]}),
        json!({"secure": ["a", "b", "a"]}),
        json!({"secure": null, "maxTextSize": 1e8}),
        json!({"secure": "x"}),
        json!({"secure": {"0": "y"}}),
        json!({"theme": "dark", "secure": ["theme"], "maxEdges": 3}),
        json!({"theme": "forest", "themeVariables": {"primaryColor": "#f00"}}),
    ];
    for user in options {
        let mut state = ConfigState::new();
        state.initialize(&user).expect("initialize");
        let site = state.site.build();
        for key in SITE_SETTINGS {
            assert_eq!(state.site.setting(key), site.get(key), "{user} {key}");
        }
        let effective: Value = state.effective();
        assert!(effective.is_object(), "{user}");
    }
}
