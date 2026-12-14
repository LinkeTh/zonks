//! Mermaid's `timelineDb.js` and the common db fields it uses.
use crate::text::sanitize::sanitize_text;
#[cfg(test)]
use serde::Serialize;
use serde_json::Value;

type Res<T> = Result<T, String>;

/// A raw task: its period, section and events.
#[derive(Clone, Debug)]
#[cfg_attr(test, derive(Serialize))]
pub(crate) struct Task {
    pub(crate) section: String,
    pub(crate) task: String,
    pub(crate) events: Vec<String>,
}

#[derive(Debug)]
#[cfg_attr(test, derive(Serialize))]
#[cfg_attr(test, serde(rename_all = "camelCase"))]
pub(crate) struct Db<'c> {
    #[cfg_attr(test, serde(skip))]
    config: &'c Value,
    pub(crate) direction: String,
    pub(crate) sections: Vec<String>,
    pub(crate) tasks: Vec<Task>,
    #[cfg_attr(test, serde(skip))]
    current_section: String,
    pub(crate) title: String,
    pub(crate) acc_title: String,
    pub(crate) acc_description: String,
}

impl<'c> Db<'c> {
    pub(crate) fn new(config: &'c Value) -> Self {
        Self {
            config,
            direction: "LR".into(),
            sections: vec![],
            tasks: vec![],
            current_section: String::new(),
            title: String::new(),
            acc_title: String::new(),
            acc_description: String::new(),
        }
    }

    fn sanitize(&self, t: &str) -> Res<String> {
        sanitize_text(t, self.config)
            .map(|t| crate::text::sanitize::text_value(&t))
            .map_err(String::from)
    }

    /// `commonDb.setDiagramTitle`.
    pub(crate) fn set_title(&mut self, t: &str) -> Res<()> {
        self.title = self.sanitize(t)?;
        Ok(())
    }

    pub(super) fn set_acc_title(&mut self, t: &str) -> Res<()> {
        self.acc_title = self.sanitize(t)?.trim_start_matches(crate::parse::js_space).to_owned();
        Ok(())
    }

    /// `sanitizeText(txt).replace(/\n\s+/g, '\n')`.
    pub(super) fn set_acc_description(&mut self, t: &str) -> Res<()> {
        let t = self.sanitize(t)?;
        let mut out = String::new();
        let mut chars = t.chars().peekable();
        while let Some(c) = chars.next() {
            out.push(c);
            if c == '\n' {
                while chars.peek().is_some_and(|c| crate::parse::js_space(*c)) {
                    chars.next();
                }
            }
        }
        self.acc_description = out;
        Ok(())
    }

    pub(super) fn add_section(&mut self, t: &str) {
        self.current_section = t.to_owned();
        self.sections.push(t.to_owned());
    }

    /// `addTask(period, 0, '')`.
    pub(super) fn add_task(&mut self, period: &str) {
        self.tasks.push(Task {
            section: self.current_section.clone(),
            task: period.to_owned(),
            events: vec![],
        });
    }

    /// `addEvent(event)`: on the last task; false without one.
    pub(super) fn add_event(&mut self, event: &str) -> bool {
        let Some(task) = self.tasks.last_mut() else {
            return false;
        };
        task.events.push(event.to_owned());
        true
    }
}
