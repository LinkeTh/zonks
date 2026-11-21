//! The static definitions (icons, arrow heads) and the drop shadow.
use super::Draw;

impl Draw<'_> {
    /// The static definitions the renderer inserts, in order.
    pub(crate) fn insert_defs(&mut self, names: &[&str]) {
        let id = self.id.clone();
        for name in names {
            let markup = static_def(name, &id);
            let root = self.root();
            self.dom.append_raw(root, markup);
        }
    }

    /// `insertDropShadow(elem, conf, diagramId)`.
    pub(crate) fn insert_drop_shadow(&mut self) {
        let flood = if matches!(self.conf.theme.as_str(), "redux" | "redux-color") {
            "#000000"
        } else {
            "#FFFFFF"
        };
        let id = self.id.clone();
        let root = self.root();
        self.dom.append_raw(
            root,
            format!(
                "<defs><filter id=\"{id}-drop-shadow\" height=\"130%\" width=\"130%\"><feDropShadow dx=\"4\" dy=\"4\" stdDeviation=\"0\" flood-opacity=\"0.06\" flood-color=\"{flood}\"></feDropShadow></filter></defs>"
            ),
        );
    }
}

/// The markup of a static definition (`insert*Icon`, `insert*Head`).
fn static_def(name: &str, id: &str) -> String {
    let defs = include_str!("../../../../assets/mermaid-sequence/defs.svg");
    // `defs.svg` holds one `<defs>` per definition, keyed by the id suffix.
    let key = format!("MERMAID_NATIVE_ID-{name}\"");
    let start = defs.find(&key).and_then(|i| defs[..i].rfind("<defs>"));
    match start {
        Some(s) => {
            let end = defs[s..].find("</defs>").map(|e| s + e + "</defs>".len());
            defs[s..end.unwrap_or(defs.len())].replace("MERMAID_NATIVE_ID", id)
        }
        None => String::new(),
    }
}
