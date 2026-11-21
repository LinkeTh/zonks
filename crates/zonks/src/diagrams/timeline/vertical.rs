//! The vertical (`TD`) timeline (`timelineRendererVertical.ts`): sections
//! and tasks down a central line.

use super::db::Task;
use super::draw::title;
use super::{Draw, Node};
use crate::output::dom::Dom;
use anyhow::{Context, Result};

pub(super) fn vertical_layout(d: &mut Draw, tasks: &[Task], sections: &[String], left_margin: f64, multicolor: bool, title_text: &str) -> Result<()> {
    const NODE_WIDTH: f64 = 200.0;
    const NODE_PADDING: f64 = 5.0;
    const NODE_TOTAL_WIDTH: f64 = NODE_WIDTH + NODE_PADDING * 2.0;
    const EVENT_WIDTH: f64 = NODE_WIDTH + 100.0;
    const EVENT_TOTAL_WIDTH: f64 = EVENT_WIDTH + NODE_PADDING * 2.0;
    const EVENT_SPACING: f64 = 10.0;
    const SECTION_TASK_GAP: f64 = 20.0;
    const TASK_AXIS_GAP: f64 = 20.0;
    const TASK_VERTICAL_GAP: f64 = 30.0;
    const EVENT_AXIS_GAP: f64 = 50.0;
    let master_x = 50.0 + left_margin;
    let mut master_y = 50.0;
    let content_top = master_y;
    let left_width = NODE_TOTAL_WIDTH + TASK_AXIS_GAP;
    let right_width = EVENT_TOTAL_WIDTH + EVENT_AXIS_GAP;
    let axis_x = master_x + left_width;
    let has_sections = !sections.is_empty();
    let timeline_x = if has_sections { axis_x } else { master_x + left_width };
    let section_width = (left_width + right_width - NODE_PADDING * 2.0).max(50.0);
    let mut max_section_height = 0.0_f64;
    let mut max_task_height = 0.0_f64;
    for section in sections {
        let h = d.virtual_height(&Node {
            descr: section.clone(),
            width: section_width,
            padding: NODE_PADDING,
            max_height: max_section_height,
        })?;
        max_section_height = max_section_height.max(h);
    }
    let mut max_event_stack = 0.0_f64;
    for task in tasks {
        let h = d.virtual_height(&Node {
            descr: "[object Object]".into(),
            width: NODE_WIDTH,
            padding: NODE_PADDING,
            max_height: max_task_height,
        })?;
        max_task_height = max_task_height.max(h);
        let mut temp = 0.0;
        for event in &task.events {
            temp += d.virtual_height(&Node {
                descr: event.clone(),
                width: EVENT_WIDTH,
                padding: NODE_PADDING,
                max_height: 50.0,
            })?;
        }
        if !task.events.is_empty() {
            temp += (task.events.len() - 1) as f64 * EVENT_SPACING;
        }
        max_event_stack = max_event_stack.max(temp);
    }
    let task_spacing = max_task_height.max(max_event_stack) + TASK_VERTICAL_GAP;
    let draw_tasks =
        |d: &mut Draw, tasks: &[&Task], mut section_color: i64, mut y: f64, mut max_task_height: f64, without_sections: bool| -> Result<()> {
            for task in tasks {
                let g = d.wrapper(Some("taskWrapper"));
                let (h, w) = d.node(
                    g,
                    &Node {
                        descr: task.task.clone(),
                        width: NODE_WIDTH,
                        padding: NODE_PADDING,
                        max_height: max_task_height,
                    },
                    section_color,
                    false,
                )?;
                d.place(g, timeline_x - TASK_AXIS_GAP - w, y);
                max_task_height = max_task_height.max(h);
                let events_x = timeline_x + EVENT_AXIS_GAP;
                let mut cy = y;
                for event in &task.events {
                    let eg = d.wrapper(Some("eventWrapper"));
                    let (eh, _) = d.node(
                        eg,
                        &Node {
                            descr: event.clone(),
                            width: EVENT_WIDTH,
                            padding: NODE_PADDING,
                            max_height: 0.0,
                        },
                        section_color,
                        false,
                    )?;
                    d.place(eg, events_x, cy);
                    let lw = d.wrapper(Some("lineWrapper"));
                    let ly = cy + eh / 2.0;
                    let l = d.line(lw, timeline_x, ly, events_x, ly);
                    d.dom.attr(l, "stroke-width", "2");
                    d.dom.attr(l, "stroke", "black");
                    let marker = format!("url(#{}-arrowhead)", d.id);
                    d.dom.attr(l, "marker-end", marker);
                    d.dom.attr(l, "stroke-dasharray", "5,5");
                    cy = cy + eh + EVENT_SPACING;
                }
                y += task_spacing;
                if without_sections && multicolor {
                    section_color += 1;
                }
            }
            Ok(())
        };
    if has_sections {
        for (n, section) in sections.iter().enumerate() {
            let for_section: Vec<&Task> = tasks.iter().filter(|t| t.section == *section).collect();
            let g = d.wrapper(None);
            let (h, _) = d.node(
                g,
                &Node {
                    descr: section.clone(),
                    width: section_width,
                    padding: NODE_PADDING,
                    max_height: max_section_height,
                },
                n as i64,
                false,
            )?;
            d.place(g, timeline_x - left_width, master_y);
            let task_start = master_y + h + SECTION_TASK_GAP;
            if !for_section.is_empty() {
                draw_tasks(d, &for_section, n as i64, task_start, max_task_height, false)?;
            }
            let count = for_section.len();
            master_y += h + SECTION_TASK_GAP + task_spacing * (count.max(1) as f64) - if count > 0 { TASK_VERTICAL_GAP * 2.0 } else { 0.0 };
        }
    } else {
        let all: Vec<&Task> = tasks.iter().collect();
        draw_tasks(d, &all, 0, master_y, max_task_height, true)?;
    }
    let mut b = d.boxes.of(&d.dom, Dom::ROOT).context("empty timeline")?;
    if !title_text.is_empty() {
        title(d, title_text, b.w / 2.0 - left_margin)?;
        b = d.boxes.of(&d.dom, Dom::ROOT).context("empty timeline")?;
    }
    // `parseFontSize(conf.fontSize)[0] ?? 16`.
    let size = crate::config::js::parse_font_size(&d.font_size_raw).unwrap_or(16.0);
    let lw = d.wrapper(Some("lineWrapper"));
    let l = d.line(lw, timeline_x, content_top - size * 2.0, timeline_x, b.y + b.h + size * 0.5 + 20.0);
    d.dom.attr(l, "stroke-width", "4");
    d.dom.attr(l, "stroke", "black");
    let marker = format!("url(#{}-arrowhead)", d.id);
    d.dom.attr(l, "marker-end", marker);
    d.dom.lower(lw);
    Ok(())
}
