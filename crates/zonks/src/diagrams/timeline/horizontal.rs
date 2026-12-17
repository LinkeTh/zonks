//! The horizontal timeline (`timelineRenderer.ts`'s `draw`): sections
//! side by side with their tasks and events below.

use super::db::Task;
use super::draw::title;
use super::{Draw, Node};
use crate::output::dom::Dom;
use anyhow::{Context, Result};

/// The width of the task and event nodes and the column pitch, as
/// [`crate::config::zonks_defaults::timeline_node_width`] grows Mermaid's
/// literal 150 for the content: the widest task or event, and each
/// section's title over its columns.
fn node_width(d: &mut Draw, tasks: &[Task], sections: &[String]) -> Result<f64> {
    let mut width = 0.0_f64;
    for task in tasks {
        width = width.max(d.natural_width(&task.task)?);
        for event in &task.events {
            width = width.max(d.natural_width(event)?);
        }
    }
    for section in sections {
        // A section spans its columns: `(w + 50) · n − 50` wide.
        let columns = tasks.iter().filter(|t| t.section == *section).count().max(1) as f64;
        width = width.max((d.natural_width(section)? + GAP) / columns - GAP);
    }
    Ok(crate::config::zonks_defaults::timeline_node_width(width))
}

/// The gap between two columns' nodes, their padding included: Mermaid's
/// column pitch 200 less the node width 150.
const GAP: f64 = 50.0;

pub(super) fn horizontal(
    d: &mut Draw,
    tasks: &[Task],
    sections: &[String],
    left_margin: f64,
    multicolor: bool,
    title_text: &str,
    id: &str,
) -> Result<()> {
    let node_width = node_width(d, tasks, sections)?;
    let pitch = node_width + GAP;
    let mut max_section_height = 0.0_f64;
    let mut max_task_height = 0.0_f64;
    let mut master_x = 50.0 + left_margin;
    let mut master_y;
    let section_begin_y = 50.0;
    let mut section_number = 0;
    for section in sections {
        let h = d.virtual_height(&Node {
            descr: section.clone(),
            width: node_width,
            padding: 20.0,
            max_height: max_section_height,
        })?;
        max_section_height = max_section_height.max(h + 20.0);
    }
    let mut max_event_line = 0.0_f64;
    for task in tasks {
        // Mermaid passes the task object (`descr: task`, measured as
        // `[object Object]`); the intent is the task's text.
        let h = d.virtual_height(&Node {
            descr: task.task.clone(),
            width: node_width,
            padding: 20.0,
            max_height: max_task_height,
        })?;
        max_task_height = max_task_height.max(h + 20.0);
        let mut temp = 0.0;
        for event in &task.events {
            temp += d.virtual_height(&Node {
                descr: event.clone(),
                width: node_width,
                padding: 20.0,
                max_height: 50.0,
            })?;
        }
        if !task.events.is_empty() {
            temp += (task.events.len() - 1) as f64 * 10.0;
        }
        max_event_line = max_event_line.max(temp);
    }
    let has_sections = !sections.is_empty();
    let marker = format!("url(#{id}-arrowhead)");
    let draw_tasks = |d: &mut Draw,
                      tasks: &[&Task],
                      mut section_color: i64,
                      mut master_x: f64,
                      mut master_y: f64,
                      mut max_task_height: f64,
                      without_sections: bool|
     -> Result<()> {
        for task in tasks {
            let g = d.wrapper(Some("taskWrapper"));
            let (h, _) = d.node(
                g,
                &Node {
                    descr: task.task.clone(),
                    width: node_width,
                    padding: 20.0,
                    max_height: max_task_height,
                },
                section_color,
                false,
            )?;
            d.place(g, master_x, master_y);
            max_task_height = max_task_height.max(h);
            let lw = d.wrapper(Some("lineWrapper"));
            // `masterY += 100`, then `drawEvents` from `masterY + 100`.
            master_y += 100.0;
            let mut y = master_y + 100.0;
            for event in &task.events {
                let eg = d.wrapper(Some("eventWrapper"));
                let (eh, _) = d.node(
                    eg,
                    &Node {
                        descr: event.clone(),
                        width: node_width,
                        padding: 20.0,
                        max_height: 50.0,
                    },
                    section_color,
                    true,
                )?;
                d.place(eg, master_x, y);
                y = y + 10.0 + eh;
            }
            master_y -= 100.0;
            // The node's centre: its width with both paddings (`190 / 2`).
            let x = master_x + (node_width + 2.0 * 20.0) / 2.0;
            let l = d.line(
                lw,
                x,
                master_y + max_task_height,
                x,
                master_y + max_task_height + 100.0 + max_event_line + 100.0,
            );
            d.dom.attr(l, "stroke-width", "2");
            d.dom.attr(l, "stroke", "black");
            d.dom.attr(l, "marker-end", marker.clone());
            d.dom.attr(l, "stroke-dasharray", "5,5");
            master_x += pitch;
            if without_sections && multicolor {
                section_color += 1;
            }
        }
        Ok(())
    };
    if has_sections {
        for section in sections {
            let for_section: Vec<&Task> = tasks.iter().filter(|t| t.section == *section).collect();
            let g = d.wrapper(None);
            d.node(
                g,
                &Node {
                    descr: section.clone(),
                    width: pitch * (for_section.len().max(1) as f64) - GAP,
                    padding: 20.0,
                    max_height: max_section_height,
                },
                section_number,
                false,
            )?;
            d.place(g, master_x, section_begin_y);
            master_y = section_begin_y;
            master_y += max_section_height + 50.0;
            if !for_section.is_empty() {
                draw_tasks(d, &for_section, section_number, master_x, master_y, max_task_height, false)?;
            }
            master_x += pitch * (for_section.len().max(1) as f64);
            section_number += 1;
        }
    } else {
        let all: Vec<&Task> = tasks.iter().collect();
        draw_tasks(d, &all, 0, master_x, 50.0, max_task_height, true)?;
    }
    let b = d.boxes.of(&d.dom, Dom::ROOT).context("empty timeline")?;
    if !title_text.is_empty() {
        title(d, title_text, b.x * 2.0 + left_margin)?;
    }
    let depth = if has_sections {
        max_section_height + max_task_height + 150.0
    } else {
        max_task_height + 100.0
    };
    let lw = d.wrapper(Some("lineWrapper"));
    let l = d.line(lw, left_margin, depth, b.w + 3.0 * left_margin, depth);
    d.dom.attr(l, "stroke-width", "4");
    d.dom.attr(l, "stroke", "black");
    d.dom.attr(l, "marker-end", marker);
    Ok(())
}

#[cfg(test)]
mod tests;
