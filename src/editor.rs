//! Annotation window.
use crate::{
    doc::{Doc, Pt, Shape, Tool},
    output,
};
use gtk4::{self as gtk, gdk, glib, prelude::*};
use std::{cell::RefCell, path::PathBuf, rc::Rc};

const TOOLS: [(Tool, &str, &str); 9] = [
    (Tool::Arrow, "Arrow", "a"),
    (Tool::Rect, "Box", "r"),
    (Tool::Ellipse, "Ellipse", "o"),
    (Tool::Line, "Line", "l"),
    (Tool::Pen, "Pen", "p"),
    (Tool::Highlight, "Highlight", "h"),
    (Tool::Text, "Text", "t"),
    (Tool::Pixelate, "Pixelate", "b"),
    (Tool::Crop, "Crop", "c"),
];
const COLORS: [(&str, (f64, f64, f64)); 6] = [
    ("Red", (1.0, 0.23, 0.19)),
    ("Yellow", (1.0, 0.8, 0.0)),
    ("Green", (0.2, 0.78, 0.35)),
    ("Blue", (0.0, 0.48, 1.0)),
    ("Black", (0.0, 0.0, 0.0)),
    ("White", (1.0, 1.0, 1.0)),
];

struct State {
    doc: Doc,
    tool: Tool,
    color: (f64, f64, f64),
    width: f64,
    draft: Option<Shape>,
}

/// Widget coordinates -> image coordinates, with the image fitted and centred.
fn fit(doc: &Doc, w: f64, h: f64) -> (f64, f64, f64) {
    let v = doc.view();
    let k = (w / v.w).min(h / v.h).min(1.0);
    (
        k,
        (w - v.w * k) / 2.0 - v.x * k,
        (h - v.h * k) / 2.0 - v.y * k,
    )
}

/// `target` is an existing capture to update in place instead of creating a new file.
pub fn open(app: &gtk::Application, doc: Doc, target: Option<PathBuf>) {
    let view = doc.view();
    let st = Rc::new(RefCell::new(State {
        doc,
        tool: Tool::Arrow,
        color: COLORS[0].1,
        width: 5.0,
        draft: None,
    }));
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Capture")
        .default_width((view.w as i32 + 40).clamp(900, 1600))
        .default_height((view.h as i32 + 100).clamp(400, 900))
        .build();
    let area = gtk::DrawingArea::builder()
        .hexpand(true)
        .vexpand(true)
        .build();
    area.set_cursor_from_name(Some("crosshair"));

    let s = st.clone();
    area.set_draw_func(move |_, cr, w, h| {
        let s = s.borrow();
        let (k, ox, oy) = fit(&s.doc, w as f64, h as f64);
        let v = s.doc.view();
        cr.translate(ox, oy);
        cr.scale(k, k);
        cr.rectangle(v.x, v.y, v.w, v.h);
        cr.clip();
        let draft = s.draft.as_ref().filter(|d| d.tool != Tool::Crop);
        let _ = s.doc.paint(cr, draft);
        if let Some(d) = s.draft.as_ref().filter(|d| d.tool == Tool::Crop) {
            let r = crate::doc::Rect::from_points(d.points[0], d.points[1]);
            cr.set_source_rgb(1.0, 1.0, 1.0);
            cr.set_dash(&[8.0, 6.0], 0.0);
            cr.set_line_width(2.0 / k);
            cr.rectangle(r.x, r.y, r.w, r.h);
            let _ = cr.stroke();
        }
    });

    let entry = gtk::Entry::builder()
        .placeholder_text("Type text, then press Enter")
        .width_chars(28)
        .build();
    let popover = gtk::Popover::builder().child(&entry).build();
    popover.set_parent(&area);

    let drag = gtk::GestureDrag::new();
    let to_image = |s: &State, a: &gtk::DrawingArea, p: Pt| {
        let (k, ox, oy) = fit(&s.doc, a.width() as f64, a.height() as f64);
        ((p.0 - ox) / k, (p.1 - oy) / k)
    };
    let (s, a, pop, en) = (st.clone(), area.clone(), popover.clone(), entry.clone());
    drag.connect_drag_begin(move |_, x, y| {
        let mut s = s.borrow_mut();
        let p = to_image(&s, &a, (x, y));
        s.draft = Some(Shape {
            tool: s.tool,
            color: s.color,
            width: s.width,
            points: vec![p, p],
            text: String::new(),
        });
        if s.tool == Tool::Text {
            drop(s);
            en.set_text("");
            pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
            pop.popup();
            en.grab_focus();
        }
    });
    let (s, a) = (st.clone(), area.clone());
    drag.connect_drag_update(move |g, dx, dy| {
        let Some((x, y)) = g.start_point() else {
            return;
        };
        let mut s = s.borrow_mut();
        let p = to_image(&s, &a, (x + dx, y + dy));
        if let Some(d) = s.draft.as_mut() {
            match d.tool {
                Tool::Pen | Tool::Highlight => d.points.push(p),
                Tool::Text => {}
                _ => d.points[1] = p,
            }
        }
        a.queue_draw();
    });
    let (s, a) = (st.clone(), area.clone());
    drag.connect_drag_end(move |_, dx, dy| {
        let mut s = s.borrow_mut();
        if s.tool == Tool::Text {
            return;
        }
        if let Some(d) = s.draft.take()
            && dx.hypot(dy) >= 3.0
        {
            s.doc.push(d);
        }
        a.queue_draw();
    });
    area.add_controller(drag);

    let (s, a, pop) = (st.clone(), area.clone(), popover.clone());
    entry.connect_activate(move |e| {
        let mut s = s.borrow_mut();
        if let Some(mut d) = s.draft.take() {
            d.text = e.text().into();
            if !d.text.is_empty() {
                s.doc.push(d);
            }
        }
        drop(s);
        pop.popdown();
        a.queue_draw();
    });

    // Toolbar.
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    for side in [
        gtk::Widget::set_margin_start,
        gtk::Widget::set_margin_end,
        gtk::Widget::set_margin_top,
        gtk::Widget::set_margin_bottom,
    ] {
        side(bar.upcast_ref(), 6);
    }
    let mut buttons: Vec<gtk::ToggleButton> = vec![];
    for (tool, label, key) in TOOLS {
        let b = gtk::ToggleButton::builder()
            .label(label)
            .tooltip_text(format!("Key {}", key.to_uppercase()))
            .build();
        if let Some(first) = buttons.first() {
            b.set_group(Some(first));
        } else {
            b.set_active(true);
        }
        let s = st.clone();
        b.connect_toggled(move |b| {
            if b.is_active() {
                s.borrow_mut().tool = tool
            }
        });
        bar.append(&b);
        buttons.push(b);
    }
    let colors = gtk::DropDown::from_strings(&COLORS.map(|c| c.0));
    let s = st.clone();
    colors.connect_selected_notify(move |d| {
        if let Some(c) = COLORS.get(d.selected() as usize) {
            s.borrow_mut().color = c.1
        }
    });
    bar.append(&colors);
    let size = gtk::SpinButton::with_range(2.0, 20.0, 1.0);
    size.set_value(5.0);
    size.set_tooltip_text(Some("Line width and text size"));
    let s = st.clone();
    size.connect_value_changed(move |b| s.borrow_mut().width = b.value());
    bar.append(&size);

    let spacer = gtk::Box::builder().hexpand(true).build();
    bar.append(&spacer);

    // Actions, shared by buttons and shortcuts.
    let finish: Rc<dyn Fn(bool, bool)> = {
        let (s, w) = (st.clone(), window.clone());
        Rc::new(move |save: bool, copy: bool| {
            let result = s.borrow().doc.export().map_err(Into::into).and_then(|img| {
                let mut msg = vec![];
                if copy {
                    output::copy(&img)?;
                    msg.push("Copied to clipboard".to_string());
                }
                if save {
                    let path = match &target {
                        Some(p) => {
                            output::overwrite(&img, p)?;
                            p.clone()
                        }
                        None => output::save(&img)?,
                    };
                    msg.push(format!("Saved: {}", path.display()));
                }
                Ok::<_, Box<dyn std::error::Error>>(msg.join("\n"))
            });
            match result {
                Ok(msg) => {
                    output::notify(&msg);
                    w.close();
                }
                // Keep the window open so the annotations are not lost.
                Err(e) => output::notify(&format!("Failed: {e}")),
            }
        })
    };
    let step: Rc<dyn Fn(bool)> = {
        let (s, a) = (st.clone(), area.clone());
        Rc::new(move |redo| {
            let mut s = s.borrow_mut();
            if redo {
                s.doc.redo()
            } else {
                s.doc.undo()
            }
            a.queue_draw();
        })
    };
    for (label, redo) in [("Undo", false), ("Redo", true)] {
        let b = gtk::Button::with_label(label);
        let step = step.clone();
        b.connect_clicked(move |_| step(redo));
        bar.append(&b);
    }
    for (label, tip, save, copy) in [
        ("Copy", "Ctrl+C", false, true),
        ("Save", "Ctrl+S", true, false),
        ("Done", "Enter: save and copy", true, true),
    ] {
        let b = gtk::Button::builder()
            .label(label)
            .tooltip_text(tip)
            .build();
        if save && copy {
            b.add_css_class("suggested-action");
        }
        let f = finish.clone();
        b.connect_clicked(move |_| f(save, copy));
        bar.append(&b);
    }

    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let (w, pop) = (window.clone(), popover.clone());
    keys.connect_key_pressed(move |_, key, _, mods| {
        if pop.is_visible() {
            return glib::Propagation::Proceed;
        }
        let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
        let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
        let ch = key
            .to_unicode()
            .map(|c| c.to_ascii_lowercase().to_string())
            .unwrap_or_default();
        match (ctrl, ch.as_str()) {
            _ if key == gdk::Key::Escape => w.close(),
            _ if key == gdk::Key::Return => finish(true, true),
            (true, "z") => step(shift),
            (true, "c") => finish(false, true),
            (true, "s") => finish(true, false),
            (false, k) => match TOOLS.iter().position(|t| t.2 == k) {
                Some(i) => buttons[i].set_active(true),
                None => return glib::Propagation::Proceed,
            },
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    });
    window.add_controller(keys);

    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.append(&bar);
    root.append(&area);
    window.set_child(Some(&root));
    window.present();
}
