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

/// The markup of a static definition (`insert*Icon`, `insert*Head`): our own
/// drawings, on Mermaid's ids, marker sizes and reference points so message
/// endpoints stay where they are.
fn static_def(name: &str, id: &str) -> String {
    let markup = match name {
        "computer" => {
            r##"<defs><symbol id="ID-computer" width="24" height="24"><path transform="scale(.5)" d="M3 3h18v12h-18zm2 2v8h14v-8zm5 10h4v3h-4zm-4 3h12v2h-12z"></path></symbol></defs>"##
        }
        "database" => {
            r##"<defs><symbol id="ID-database" fill-rule="evenodd" clip-rule="evenodd"><path transform="scale(.5)" d="M4 5a8 3 0 0 1 16 0v14a8 3 0 0 1-16 0zm2 0a6 1.8 0 1 0 12 0a6 1.8 0 1 0-12 0zm-2 4.5a8 3 0 0 0 16 0v1.2a8 3 0 0 1-16 0zm0 4.5a8 3 0 0 0 16 0v1.2a8 3 0 0 1-16 0z"></path></symbol></defs>"##
        }
        "clock" => {
            r##"<defs><symbol id="ID-clock" width="24" height="24"><path transform="scale(.5)" d="M12 2a10 10 0 1 1 0 20a10 10 0 1 1 0-20zM12 4a8 8 0 1 0 0 16a8 8 0 1 0 0-16zM11 6h2v7h-2zM12 11h5v2h-5z"></path></symbol></defs>"##
        }
        "arrowhead" => {
            r##"<defs><marker id="ID-arrowhead" refX="7.9" refY="5" markerUnits="userSpaceOnUse" markerWidth="12" markerHeight="12" orient="auto-start-reverse"><path d="M 0 0.5 L 10 5 L 0 9.5 L 1.5 5 z"></path></marker></defs>"##
        }
        "crosshead" => {
            r##"<defs><marker id="ID-crosshead" markerWidth="15" markerHeight="8" orient="auto" refX="4" refY="4.5"><path fill="none" stroke="#000000" stroke-width="1pt" d="M 1.5,2 L 6.5,7 M 6.5,2 L 1.5,7" style="stroke-dasharray: 0, 0;"></path></marker></defs>"##
        }
        "filled-head" => {
            r##"<defs><marker id="ID-filled-head" refX="15.5" refY="7" markerWidth="20" markerHeight="28" orient="auto"><path d="M 18,7 L 9,12.5 L 12,7 L 9,1.5 Z"></path></marker></defs>"##
        }
        "sequencenumber" => {
            r##"<defs><marker id="ID-sequencenumber" refX="15" refY="15" markerWidth="60" markerHeight="40" orient="auto"><circle cx="15" cy="15" r="6"></circle></marker></defs>"##
        }
        "solidTopArrowHead" => {
            r##"<defs><marker id="ID-solidTopArrowHead" refX="7.9" refY="7.25" markerUnits="userSpaceOnUse" markerWidth="12" markerHeight="12" orient="auto-start-reverse"><path d="M 0 0.5 L 10 8 L 1 8 z"></path></marker></defs>"##
        }
        "solidBottomArrowHead" => {
            r##"<defs><marker id="ID-solidBottomArrowHead" refX="7.9" refY="0.75" markerUnits="userSpaceOnUse" markerWidth="12" markerHeight="12" orient="auto-start-reverse"><path d="M 1 0 L 10 0 L 0 7.5 z"></path></marker></defs>"##
        }
        "stickTopArrowHead" => {
            r##"<defs><marker id="ID-stickTopArrowHead" refX="7.5" refY="7" markerUnits="userSpaceOnUse" markerWidth="12" markerHeight="12" orient="auto-start-reverse"><path d="M 0.5 1 L 7 7" stroke="black" stroke-width="1.5" fill="none" stroke-linecap="round"></path></marker></defs>"##
        }
        "stickBottomArrowHead" => {
            r##"<defs><marker id="ID-stickBottomArrowHead" refX="7.5" refY="0" markerUnits="userSpaceOnUse" markerWidth="12" markerHeight="12" orient="auto-start-reverse"><path d="M 0.5 6 L 7 0" stroke="black" stroke-width="1.5" fill="none" stroke-linecap="round"></path></marker></defs>"##
        }
        _ => return String::new(),
    };
    markup.replacen("ID", id, 1)
}
