//! Area selection over a frozen screenshot, one fullscreen window per monitor.
use crate::doc::{Pt, Rect};
use cairo::ImageSurface;
use gtk4::{self as gtk, gdk, glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

/// What the user picked. `area` is in screenshot pixels, `desktop` in desktop coordinates.
pub enum Choice {
    Area { area: Rect, desktop: Rect },
    Screen { desktop: Rect },
    Window,
    Cancel,
}

type Done = Rc<dyn Fn(Choice)>;

pub const AUDIO: [(&str, &str); 4] = [
    ("none", "No audio"),
    ("mic", "Microphone"),
    ("system", "System audio"),
    ("both", "Microphone and system"),
];

/// `audio` turns the overlay into the recording bar and receives the audio choice.
pub fn select(
    app: &gtk::Application,
    shot: &ImageSurface,
    audio: Option<Rc<RefCell<String>>>,
    done: impl Fn(Choice) + 'static,
) {
    let Some(display) = gdk::Display::default() else {
        return done(Choice::Cancel);
    };
    let monitors: Vec<gdk::Monitor> = display
        .monitors()
        .iter::<gdk::Monitor>()
        .flatten()
        .collect();
    let geos: Vec<gdk::Rectangle> = monitors.iter().map(|m| m.geometry()).collect();
    // Map the logical desktop layout onto screenshot pixels.
    let left = geos.iter().map(|g| g.x()).min().unwrap_or(0);
    let top = geos.iter().map(|g| g.y()).min().unwrap_or(0);
    let right = geos.iter().map(|g| g.x() + g.width()).max().unwrap_or(1);
    let scale = shot.width() as f64 / (right - left).max(1) as f64;

    let windows: Rc<RefCell<Vec<gtk::Window>>> = Rc::default();
    let done: Done = {
        let windows = windows.clone();
        let fired = Cell::new(false);
        Rc::new(move |r| {
            if fired.replace(true) {
                return;
            }
            done(r);
            for w in windows.borrow().iter() {
                w.close();
            }
        })
    };

    for (index, (monitor, geo)) in monitors.iter().zip(geos).enumerate() {
        let origin = (
            (geo.x() - left) as f64 * scale,
            (geo.y() - top) as f64 * scale,
        );
        let window = gtk::ApplicationWindow::builder()
            .application(app)
            .title("Capture")
            .decorated(false)
            .build();
        let area = gtk::DrawingArea::new();
        area.set_cursor_from_name(Some("crosshair"));
        let sel: Rc<Cell<Option<(Pt, Pt)>>> = Rc::default();

        let (shot2, sel2) = (shot.clone(), sel.clone());
        area.set_draw_func(move |_, cr, w, h| {
            let _ = cr.save();
            cr.scale(1.0 / scale, 1.0 / scale);
            let _ = cr.set_source_surface(&shot2, -origin.0, -origin.1);
            let _ = cr.paint();
            let _ = cr.restore();
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.3);
            cr.rectangle(0.0, 0.0, w as f64, h as f64);
            let r = sel2.get().map(|(a, b)| Rect::from_points(a, b));
            if let Some(r) = r {
                cr.set_fill_rule(cairo::FillRule::EvenOdd);
                cr.rectangle(r.x, r.y, r.w, r.h);
            }
            let _ = cr.fill();
            if let Some(r) = r {
                cr.set_source_rgb(1.0, 1.0, 1.0);
                cr.set_line_width(1.0);
                cr.rectangle(r.x + 0.5, r.y + 0.5, r.w, r.h);
                let _ = cr.stroke();
                cr.set_font_size(13.0);
                cr.move_to(r.x + r.w + 8.0, r.y + r.h + 16.0);
                let _ = cr.show_text(&format!("{:.0} × {:.0}", r.w * scale, r.h * scale));
            }
        });

        let drag = gtk::GestureDrag::new();
        let (s, a) = (sel.clone(), area.clone());
        drag.connect_drag_begin(move |_, x, y| {
            s.set(Some(((x, y), (x, y))));
            a.queue_draw();
        });
        let (s, a) = (sel.clone(), area.clone());
        drag.connect_drag_update(move |_, dx, dy| {
            if let Some((p, _)) = s.get() {
                s.set(Some((p, (p.0 + dx, p.1 + dy))));
                a.queue_draw();
            }
        });
        let (s, a, d, shot3) = (sel.clone(), area.clone(), done.clone(), shot.clone());
        drag.connect_drag_end(move |_, _, _| {
            let Some((p, q)) = s.get() else { return };
            let map = |p: Pt| (p.0 * scale + origin.0, p.1 * scale + origin.1);
            let bounds = Rect {
                x: 0.0,
                y: 0.0,
                w: shot3.width() as f64,
                h: shot3.height() as f64,
            };
            match Rect::from_points(map(p), map(q)).clip(bounds) {
                Some(r) => d(Choice::Area {
                    area: r,
                    desktop: Rect {
                        x: r.x / scale + left as f64,
                        y: r.y / scale + top as f64,
                        w: r.w / scale,
                        h: r.h / scale,
                    },
                }),
                None => {
                    s.set(None);
                    a.queue_draw();
                } // stray click, keep selecting
            }
        });
        area.add_controller(drag);

        let keys = gtk::EventControllerKey::new();
        let d = done.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                d(Choice::Cancel);
            }
            glib::Propagation::Proceed
        });
        window.add_controller(keys);
        let root = gtk::Overlay::new();
        root.set_child(Some(&area));
        if let (0, Some(audio)) = (index, &audio) {
            let desktop = Rect {
                x: geo.x() as f64,
                y: geo.y() as f64,
                w: geo.width() as f64,
                h: geo.height() as f64,
            };
            root.add_overlay(&record_bar(audio.clone(), desktop, done.clone()));
        }
        window.set_child(Some(&root));
        window.fullscreen_on_monitor(monitor);
        window.present();
        windows.borrow_mut().push(window.upcast());
    }
}

fn record_bar(audio: Rc<RefCell<String>>, screen: Rect, done: Done) -> gtk::Box {
    let bar = gtk::Box::builder()
        .spacing(8)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::End)
        .margin_bottom(64)
        .css_classes(["toolbar", "osd"])
        .build();
    bar.set_cursor_from_name(Some("default"));
    bar.append(&gtk::Label::new(Some("Drag to record an area")));

    let full = gtk::Button::with_label("Record Entire Screen");
    let d = done.clone();
    full.connect_clicked(move |_| d(Choice::Screen { desktop: screen }));
    bar.append(&full);

    let list = gtk::DropDown::from_strings(&AUDIO.map(|a| a.1));
    let selected = AUDIO
        .iter()
        .position(|a| a.0 == *audio.borrow())
        .unwrap_or(0);
    list.set_selected(selected as u32);
    list.connect_selected_notify(move |l| {
        if let Some(a) = AUDIO.get(l.selected() as usize) {
            *audio.borrow_mut() = a.0.into();
        }
    });
    bar.append(&list);

    let window = gtk::Button::with_label("Screenshot Window");
    let d = done.clone();
    window.connect_clicked(move |_| d(Choice::Window));
    bar.append(&window);

    let cancel = gtk::Button::with_label("Cancel");
    cancel.connect_clicked(move |_| done(Choice::Cancel));
    bar.append(&cancel);
    bar
}
