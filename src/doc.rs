//! Annotation model and cairo rendering, shared by the editor view and PNG export.
use cairo::{Context, Filter, Format, ImageSurface};

pub type Pt = (f64, f64);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn from_points(a: Pt, b: Pt) -> Self {
        Rect {
            x: a.0.min(b.0),
            y: a.1.min(b.1),
            w: (a.0 - b.0).abs(),
            h: (a.1 - b.1).abs(),
        }
    }
    /// Snap to whole pixels and clip to `bounds`; None when too small to be intentional.
    pub fn clip(self, bounds: Rect) -> Option<Rect> {
        let x = self.x.max(bounds.x).floor();
        let y = self.y.max(bounds.y).floor();
        let w = (self.x + self.w).min(bounds.x + bounds.w).ceil() - x;
        let h = (self.y + self.h).min(bounds.y + bounds.h).ceil() - y;
        (w >= 3.0 && h >= 3.0).then_some(Rect { x, y, w, h })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tool {
    Arrow,
    Rect,
    Ellipse,
    Line,
    Pen,
    Highlight,
    Text,
    Pixelate,
    Crop,
}

#[derive(Clone, Debug)]
pub struct Shape {
    pub tool: Tool,
    pub color: (f64, f64, f64),
    pub width: f64,
    pub points: Vec<Pt>,
    pub text: String,
}

pub struct Doc {
    pub base: ImageSurface,
    shapes: Vec<Shape>,
    redo: Vec<Shape>,
}

impl Doc {
    pub fn new(base: ImageSurface) -> Self {
        Doc {
            base,
            shapes: vec![],
            redo: vec![],
        }
    }

    pub fn full(&self) -> Rect {
        Rect {
            x: 0.0,
            y: 0.0,
            w: self.base.width() as f64,
            h: self.base.height() as f64,
        }
    }
    /// Visible region: the latest crop, or the whole image.
    pub fn view(&self) -> Rect {
        self.shapes
            .iter()
            .rev()
            .filter(|s| s.tool == Tool::Crop)
            .find_map(|s| Rect::from_points(s.points[0], s.points[1]).clip(self.full()))
            .unwrap_or_else(|| self.full())
    }
    pub fn push(&mut self, s: Shape) {
        self.shapes.push(s);
        self.redo.clear();
    }
    pub fn undo(&mut self) {
        if let Some(s) = self.shapes.pop() {
            self.redo.push(s)
        }
    }
    pub fn redo(&mut self) {
        if let Some(s) = self.redo.pop() {
            self.shapes.push(s)
        }
    }

    /// Draw in image coordinates. Pixelation goes first so it never hides other marks.
    pub fn paint(&self, cr: &Context, draft: Option<&Shape>) -> Result<(), cairo::Error> {
        cr.set_source_surface(&self.base, 0.0, 0.0)?;
        cr.paint()?;
        let all = || self.shapes.iter().chain(draft);
        for s in all().filter(|s| s.tool == Tool::Pixelate) {
            self.pixelate(cr, s)?;
        }
        for s in all().filter(|s| s.tool != Tool::Pixelate) {
            draw(cr, s)?;
        }
        Ok(())
    }

    fn pixelate(&self, cr: &Context, s: &Shape) -> Result<(), cairo::Error> {
        const BLOCK: f64 = 16.0;
        let Some(r) = Rect::from_points(s.points[0], s.points[1]).clip(self.full()) else {
            return Ok(());
        };
        let (sw, sh) = ((r.w / BLOCK).ceil().max(1.0), (r.h / BLOCK).ceil().max(1.0));
        let small = ImageSurface::create(Format::ARgb32, sw as i32, sh as i32)?;
        {
            let c = Context::new(&small)?;
            c.scale(sw / r.w, sh / r.h);
            c.set_source_surface(&self.base, -r.x, -r.y)?;
            c.source().set_filter(Filter::Good);
            c.paint()?;
        }
        cr.save()?;
        cr.translate(r.x, r.y);
        cr.scale(r.w / sw, r.h / sh);
        cr.set_source_surface(&small, 0.0, 0.0)?;
        cr.source().set_filter(Filter::Nearest);
        cr.source().set_extend(cairo::Extend::Pad);
        cr.rectangle(0.0, 0.0, sw, sh);
        cr.fill()?;
        cr.restore()
    }

    /// Flatten the visible region with all annotations.
    pub fn export(&self) -> Result<ImageSurface, cairo::Error> {
        let v = self.view();
        let out = ImageSurface::create(Format::ARgb32, v.w as i32, v.h as i32)?;
        let cr = Context::new(&out)?;
        cr.translate(-v.x, -v.y);
        self.paint(&cr, None)?;
        drop(cr);
        Ok(out)
    }
}

fn draw(cr: &Context, s: &Shape) -> Result<(), cairo::Error> {
    let (Some(&a), Some(&b)) = (s.points.first(), s.points.last()) else {
        return Ok(());
    };
    let (r, g, bl) = s.color;
    cr.save()?;
    cr.set_source_rgb(r, g, bl);
    cr.set_line_width(s.width);
    cr.set_line_cap(cairo::LineCap::Round);
    cr.set_line_join(cairo::LineJoin::Round);
    let bx = Rect::from_points(a, b);
    match s.tool {
        Tool::Line => {
            cr.move_to(a.0, a.1);
            cr.line_to(b.0, b.1);
            cr.stroke()?;
        }
        Tool::Arrow => {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len = dx.hypot(dy);
            if len > 1.0 {
                let head = (s.width * 4.0).min(len);
                let (ux, uy) = (dx / len, dy / len);
                let neck = (b.0 - ux * head, b.1 - uy * head);
                cr.move_to(a.0, a.1);
                cr.line_to(neck.0, neck.1);
                cr.stroke()?;
                cr.move_to(b.0, b.1);
                cr.line_to(neck.0 - uy * head * 0.55, neck.1 + ux * head * 0.55);
                cr.line_to(neck.0 + uy * head * 0.55, neck.1 - ux * head * 0.55);
                cr.close_path();
                cr.fill()?;
            }
        }
        Tool::Rect => {
            cr.rectangle(bx.x, bx.y, bx.w, bx.h);
            cr.stroke()?;
        }
        Tool::Ellipse if bx.w > 0.0 && bx.h > 0.0 => {
            cr.save()?;
            cr.translate(bx.x + bx.w / 2.0, bx.y + bx.h / 2.0);
            cr.scale(bx.w / 2.0, bx.h / 2.0);
            cr.arc(0.0, 0.0, 1.0, 0.0, std::f64::consts::TAU);
            cr.restore()?;
            cr.stroke()?;
        }
        Tool::Pen | Tool::Highlight => {
            if s.tool == Tool::Highlight {
                cr.set_source_rgba(r, g, bl, 0.35);
                cr.set_line_width(s.width * 5.0);
            }
            cr.move_to(a.0, a.1);
            for p in &s.points {
                cr.line_to(p.0, p.1);
            }
            cr.stroke()?;
        }
        Tool::Text => {
            cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
            cr.set_font_size(s.width * 6.0);
            cr.move_to(a.0, a.1);
            cr.show_text(&s.text)?;
        }
        _ => {}
    }
    cr.restore()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(tool: Tool, a: Pt, b: Pt) -> Shape {
        Shape {
            tool,
            color: (0.9, 0.1, 0.1),
            width: 4.0,
            points: vec![a, b],
            text: "Capture".into(),
        }
    }
    fn blank() -> Doc {
        let s = ImageSurface::create(Format::ARgb32, 400, 300).unwrap();
        let c = Context::new(&s).unwrap();
        c.set_source_rgb(1.0, 1.0, 1.0);
        c.paint().unwrap();
        for i in 0..20 {
            c.set_source_rgb(0.0, 0.0, 0.0);
            c.rectangle(i as f64 * 20.0, 200.0, 10.0, 80.0);
            c.fill().unwrap();
        }
        drop(c);
        Doc::new(s)
    }

    #[test]
    fn crop_is_undoable_and_sets_export_size() {
        let mut d = blank();
        d.push(shape(Tool::Crop, (100.0, 50.0), (300.0, 150.0)));
        let out = d.export().unwrap();
        assert_eq!((out.width(), out.height()), (200, 100));
        d.undo();
        assert_eq!(d.view(), d.full());
        d.redo();
        assert_eq!(d.view().w, 200.0);
    }

    #[test]
    fn tiny_or_outside_selection_is_ignored() {
        let b = blank().full();
        assert!(Rect::from_points((5.0, 5.0), (6.0, 6.0)).clip(b).is_none());
        assert!(
            Rect::from_points((500.0, 5.0), (600.0, 60.0))
                .clip(b)
                .is_none()
        );
    }

    #[test]
    fn renders_every_tool() {
        let mut d = blank();
        d.push(shape(Tool::Pixelate, (0.0, 190.0), (200.0, 290.0)));
        d.push(shape(Tool::Arrow, (20.0, 20.0), (150.0, 90.0)));
        d.push(shape(Tool::Rect, (170.0, 20.0), (260.0, 90.0)));
        d.push(shape(Tool::Ellipse, (280.0, 20.0), (380.0, 90.0)));
        d.push(shape(Tool::Line, (20.0, 120.0), (150.0, 120.0)));
        d.push(shape(Tool::Highlight, (170.0, 140.0), (300.0, 140.0)));
        d.push(shape(Tool::Pen, (320.0, 120.0), (380.0, 160.0)));
        d.push(shape(Tool::Text, (20.0, 170.0), (20.0, 170.0)));
        let out = d.export().unwrap();
        let path = std::env::temp_dir().join("capture-render-test.png");
        out.write_to_png(&mut std::fs::File::create(&path).unwrap())
            .unwrap();
    }
}
