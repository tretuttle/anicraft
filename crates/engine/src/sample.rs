//! The sample documents the app offers. The takeover opens by default: the eight pieces of one
//! campaign, drawn with editable type and shapes and sharing one emblem. Its artwork is
//! `takeover.json`: rectangles, outlines and lines of type in stage pixels, in layers from the
//! bottom up. The smaller samples are the document crate's own.

use crate::cmds_text::lay_out_block;
use anicraft_doc::ads::{TAKEOVER, TAKEOVER_SIZES, campaign};
pub use anicraft_doc::sample::{arm, demo, interactive};
use anicraft_doc::{BlendMode, ColorEffect, Document, Easing, Element, ElementId, ElementKind, GradientStop, Keyframe, Layer, LayerId, LayerKind, LoopMode, Paint, Rgba, Shape, Symbol, SymbolId, SymbolKind, TextBlock, Timeline, Tween};
use anicraft_geom::{Affine, FillRule, Path, Vec2};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::Arc;

const FPS: f32 = 30.0;
/// How long a banner runs before it starts over, in frames: four seconds.
const BANNER_FRAMES: u32 = 120;

#[derive(Deserialize)]
struct Artwork {
    symbols: BTreeMap<String, Vec<Outline>>,
    scenes: Vec<Artboard>,
}

#[derive(Deserialize)]
struct Artboard {
    groups: Vec<Group>,
}

#[derive(Deserialize)]
struct Group {
    name: String,
    items: Vec<Item>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Item {
    Rect { x: f32, y: f32, w: f32, h: f32, fill: Fill },
    Path(Outline),
    Symbol { symbol: String, x: f32, y: f32, scale: f32 },
    Text(Line),
}

#[derive(Deserialize)]
struct Outline {
    d: String,
    fill: Fill,
    #[serde(default, rename = "evenOdd")]
    even_odd: bool,
}

/// One line of type: `x`, `y` is the end of its baseline `anchor` names, and `width` what it was
/// drawn at, which it keeps on a computer without the face.
#[derive(Deserialize)]
struct Line {
    text: String,
    x: f32,
    y: f32,
    family: String,
    weight: u16,
    size: f32,
    track: f32,
    width: f32,
    fill: String,
    anchor: String,
    rot: f32,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Fill {
    Solid(String),
    Linear { x1: f32, y1: f32, x2: f32, y2: f32, stops: Vec<(f32, String)> },
}

fn color(hex: &str) -> Rgba {
    Rgba::hex(u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or_default())
}

impl Fill {
    fn paint(&self) -> Paint {
        match self {
            Fill::Solid(c) => Paint::Solid(color(c)),
            Fill::Linear { x1, y1, x2, y2, stops } => Paint::linear(Vec2::new(*x1, *y1), Vec2::new(*x2, *y2), stops.iter().map(|(offset, c)| GradientStop { offset: *offset, color: color(c) }).collect()),
        }
    }
}

impl Outline {
    fn shape(&self) -> Option<Shape> {
        let path = anicraft_svg::parse_path_data(&self.d).ok()?;
        Some(Shape { fill_rule: if self.even_odd { FillRule::EvenOdd } else { FillRule::NonZero }, ..Shape::filled(path, self.fill.paint()) })
    }
}

/// The family that draws `weight` of `family`, and whether it is asked for in bold: a family of the
/// weight's own ("Inter Black") where there is one.
fn face(family: &str, weight: u16) -> (String, bool) {
    let own = match weight {
        500 => "Medium",
        800 => "ExtraBold",
        900 => "Black",
        _ => return (family.to_string(), weight >= 600),
    };
    let own = format!("{family} {own}");
    let installed = anicraft_text::Fonts::get().families().contains(&own);
    if installed { (own, false) } else { (family.to_string(), weight >= 600) }
}

impl Line {
    /// The laid-out line and where it goes; `None` when there is no face at all to set it in.
    fn element(&self) -> Option<(ElementKind, Affine)> {
        let (font, bold) = face(&self.family, self.weight);
        let block = |text: &str, size: f32| TextBlock {
            text: text.to_string(),
            font: font.clone(),
            size,
            bold,
            color: color(&self.fill),
            letter_spacing: self.track * size,
            ..TextBlock::default()
        };
        let lay = |text: &str, size: f32| lay_out_block(&block(text, size)).ok().map(|(b, ..)| b);
        let first = lay(&self.text, self.size)?;
        let fit = if first.box_width > 0.0 { (self.width / first.box_width).clamp(0.5, 1.5) } else { 1.0 };
        let (size, text) = if (fit - 1.0).abs() < 0.01 { (self.size, first) } else { (self.size * fit, lay(&self.text, self.size * fit)?) };
        // Capitals stand on the baseline, so an H says how far below the box's top it is.
        let baseline = lay("H", size)?.outline.bounds().max.y;
        let lead = match self.anchor.as_str() {
            "middle" => text.box_width / 2.0,
            "end" => text.box_width,
            _ => 0.0,
        };
        let at = Affine::translate(self.x, self.y).mul(&Affine::rotate(self.rot.to_radians())).mul(&Affine::translate(-lead, -baseline));
        Some((ElementKind::Text(Arc::new(text)), at))
    }
}

struct Builder {
    doc: Document,
    symbols: BTreeMap<String, SymbolId>,
}

impl Builder {
    fn element(&mut self, name: &str, transform: Affine, kind: ElementKind) -> Arc<Element> {
        Arc::new(Element { id: ElementId(self.doc.alloc_id()), name: name.into(), transform, color: ColorEffect::default(), kind })
    }

    fn layer(&mut self, name: &str, keyframes: Vec<Keyframe>) -> Layer {
        let mut l = Layer::new(LayerId(self.doc.alloc_id()), name);
        l.keyframes = keyframes.into_iter().map(Arc::new).collect();
        l
    }

    fn symbol(&mut self, name: &str, parts: &[Outline]) {
        let id = SymbolId(self.doc.alloc_id());
        let elements = parts.iter().filter_map(Outline::shape).collect::<Vec<_>>().into_iter().map(|s| self.element("", Affine::IDENTITY, ElementKind::Shape(s))).collect();
        let art = self.layer("Artwork", vec![key(0, 1, elements)]);
        self.doc.library.push(Arc::new(Symbol { id, name: name.into(), kind: SymbolKind::Graphic, linkage: None, scale_grid_kept: None, scale_grid: None, timeline: Timeline { layers: vec![Arc::new(art)] } }));
        self.symbols.insert(name.to_string(), id);
    }

    /// The group's items as elements, bottom first. Neighbouring rectangles of one colour become one
    /// shape: a scale is a single object, not three hundred.
    fn elements(&mut self, items: &[Item]) -> Vec<Arc<Element>> {
        let mut out: Vec<Arc<Element>> = Vec::new();
        let mut run: Option<(Rgba, Path)> = None;
        for item in items {
            if let Item::Rect { x, y, w, h, fill: Fill::Solid(c) } = item {
                let (c, rect) = (color(c), Path::rect(*x, *y, *w, *h));
                match &mut run {
                    Some((same, path)) if *same == c => path.cmds.extend(rect.cmds),
                    _ => {
                        self.close(&mut run, &mut out);
                        run = Some((c, rect));
                    }
                }
                continue;
            }
            self.close(&mut run, &mut out);
            let made = match item {
                Item::Rect { x, y, w, h, fill } => Some(("", ElementKind::Shape(Shape::filled(Path::rect(*x, *y, *w, *h), fill.paint())), Affine::IDENTITY)),
                Item::Path(o) => o.shape().map(|s| ("", ElementKind::Shape(s), Affine::IDENTITY)),
                Item::Symbol { symbol, x, y, scale } => self.symbols.get(symbol).map(|id| (symbol.as_str(), instance(*id), Affine::translate(*x, *y).mul(&Affine::scale(*scale, *scale)))),
                Item::Text(line) => line.element().map(|(kind, at)| (line.text.as_str(), kind, at)),
            };
            if let Some((name, kind, at)) = made {
                out.push(self.element(name, at, kind));
            }
        }
        self.close(&mut run, &mut out);
        out
    }

    fn close(&mut self, run: &mut Option<(Rgba, Path)>, out: &mut Vec<Arc<Element>>) {
        if let Some((c, path)) = run.take() {
            out.push(self.element("", Affine::IDENTITY, ElementKind::Shape(Shape::filled(path, Paint::Solid(c)))));
        }
    }

    /// Light crossing the button once: a slanted highlight tweened behind a mask of the button. It
    /// starts and ends outside, so the first and last frames are the still artwork.
    fn sheen(&mut self, button: (f32, f32, f32, f32)) -> [Arc<Layer>; 2] {
        const FROM: u32 = 30;
        const TO: u32 = 75;
        let (x, y, w, h) = button;
        let band = h * 0.9;
        let slant = h * 0.45;
        let mut path = Path::new();
        path.move_to(Vec2::new(slant, 0.0)).line_to(Vec2::new(slant + band, 0.0)).line_to(Vec2::new(band, h)).line_to(Vec2::new(0.0, h)).close();
        let light = |offset: f32, a: f32| GradientStop { offset, color: Rgba { a, ..Rgba::WHITE } };
        let shape = Shape::filled(path, Paint::linear(Vec2::ZERO, Vec2::new(slant + band, 0.0), vec![light(0.0, 0.0), light(0.5, 0.75), light(1.0, 0.0)]));
        let id = ElementId(self.doc.alloc_id());
        let at = |x: f32| vec![Arc::new(Element { id, name: "sheen".into(), transform: Affine::translate(x, y), color: ColorEffect::default(), kind: ElementKind::Shape(shape.clone()) })];
        let (before, after) = (x - band - slant - 2.0, x + w + 2.0);
        let mut cross = key(FROM, TO - FROM, at(before));
        cross.tween = Some(Tween { easing: Easing::CubicInOut, ..Default::default() });
        let mut sheen = self.layer("Sheen", vec![key(0, FROM, at(before)), cross, key(TO, BANNER_FRAMES - TO, at(after))]);
        let window = self.element("button", Affine::IDENTITY, ElementKind::Shape(Shape::filled(Path::rect(x, y, w, h), Paint::Solid(Rgba::WHITE))));
        let mut mask = self.layer("Sheen mask", vec![key(0, BANNER_FRAMES, vec![window])]);
        mask.kind = LayerKind::Mask;
        mask.locked = true;
        sheen.parent = Some(mask.id);
        sheen.locked = true;
        [Arc::new(mask), Arc::new(sheen)]
    }
}

fn instance(symbol: SymbolId) -> ElementKind {
    ElementKind::Symbol { symbol, loop_mode: LoopMode::Loop, first_frame: 0, blend: BlendMode::Normal, filters: Vec::new(), events: Vec::new(), pivot: None }
}

fn key(start: u32, duration: u32, elements: Vec<Arc<Element>>) -> Keyframe {
    let mut k = Keyframe::new(start, duration);
    k.elements = elements;
    k
}

/// The box of a group's first rectangle: an Action group starts with its button.
fn button(group: &Group) -> Option<(f32, f32, f32, f32)> {
    group.items.iter().find_map(|i| match i {
        Item::Rect { x, y, w, h, .. } => Some((*x, *y, *w, *h)),
        _ => None,
    })
}

/// The sample takeover: every piece of [`TAKEOVER`], the skins still and the banners with light
/// crossing their button.
pub fn takeover() -> Document {
    let mut b = Builder { doc: campaign(&TAKEOVER_SIZES, FPS), symbols: BTreeMap::new() };
    // The artwork is built in, and a test reads it; without it the pieces are there, empty.
    let Ok(art) = serde_json::from_str::<Artwork>(include_str!("takeover.json")) else { return b.doc };
    b.doc.stage.background = color("#0e1116");
    for (name, parts) in &art.symbols {
        b.symbol(name, parts);
    }
    for (i, (board, piece)) in art.scenes.iter().zip(&TAKEOVER).enumerate() {
        let frames = if piece.rail.is_some() { 1 } else { BANNER_FRAMES };
        let mut layers: Vec<Arc<Layer>> = Vec::new();
        for group in board.groups.iter().filter(|g| !g.items.is_empty()) {
            let elements = b.elements(&group.items);
            let mut layer = b.layer(&group.name, vec![key(0, frames, elements)]);
            layer.locked = matches!(group.name.as_str(), "Ground" | "Scale");
            layers.insert(0, Arc::new(layer));
            if group.name == "Action"
                && let Some(at) = button(group)
            {
                layers.splice(0..0, b.sheen(at));
            }
        }
        b.doc.timeline_mut(i).layers = layers;
    }
    b.doc.sanitize();
    b.doc
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ad;
    use crate::left_out::LeftOut;
    use anicraft_doc::ads::{CarbonGuide, still_kb};

    #[test]
    fn the_takeover_draws_every_piece() {
        let art: Artwork = serde_json::from_str(include_str!("takeover.json")).unwrap();
        assert_eq!(art.scenes.len(), TAKEOVER.len());
        let doc = takeover();
        assert!(doc.is_campaign());
        let symbols: Vec<&str> = art.symbols.keys().map(String::as_str).collect();
        assert!(!symbols.is_empty());
        assert_eq!(doc.library.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), symbols);
        for (i, piece) in TAKEOVER.iter().enumerate() {
            let scene = &doc.scenes[i];
            assert_eq!((scene.name.as_str(), doc.scene_stage(i).width, doc.scene_stage(i).height), (piece.name, piece.width, piece.height));
            assert_eq!(CarbonGuide::Header.shown(&scene.guides), piece.rail.is_some());
            assert!(scene.timeline.layers.iter().any(|l| l.name == "Mark" && !l.locked), "{}: the emblem can be picked", piece.name);
            let movie = doc.scene_movie(i);
            let (jpeg, quality) = ad::still(&movie, movie.frame_count() - 1, still_kb(piece.width, piece.height), &LeftOut::default()).unwrap();
            assert!(!jpeg.is_empty() && quality >= 80, "{}: quality {quality}", piece.name);
        }
    }

    #[test]
    fn a_banner_ends_as_it_starts_and_moves_between() {
        let doc = takeover();
        let banner = doc.scene_movie(3);
        let frame = |f: u32| ad::still(&banner, f, 400, &LeftOut::default()).unwrap().0;
        assert!(frame(0) == frame(BANNER_FRAMES - 1), "the still is the first frame and the last");
        assert!(frame(0) != frame(52), "light crosses the button");
    }
}
