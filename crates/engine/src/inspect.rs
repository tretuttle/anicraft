//! What a scene draws, element by element (`scene.inspect`): where each top-level element's
//! artwork lands at the scene's last frame, the frame its picture and its still are made from,
//! and the text it holds. A page around the editor runs its design checks on this: art under the
//! page's header or column, cut off or off the piece, fonts that aren't installed, text that
//! doesn't fit its box, type too small for a phone.

use crate::cmds_takeover::{PLACED_LAYER, scene_of};
use crate::{CommandSpec, Result, Session};
use anicraft_doc::ads::PIECES;
use anicraft_doc::{DisplayItem, Document, Element, ElementId, ElementKind, LayerId, LayerKind, MAX_SYMBOL_DEPTH, Stroke, TextBlock, evaluate, evaluate_layer_elements};
use anicraft_geom::Rect;
use anicraft_text::Fonts;
use serde::Serialize;
use serde_json::Value;
use std::sync::Arc;

/// Most text blocks read from one element (its own, or those in its group or symbol).
const MAX_BLOCKS: usize = 256;

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: "scene.inspect",
        label: "Inspect Scene",
        menu: "",
        shortcut: None,
        params: "{scene? (index; default: the one being edited)} \u{2192} {scene, piece, width, height, frame (the last), loadedFonts, elements: [{id, layer, name, kind: text|image|shape|group|symbol, x, y, w, h (what it draws at that frame, in scene pixels), background, locked, text?, fontFamily?, fontSize?, fontLoaded?, textOverflow?}]}",
        mutates: false,
        run: inspect,
    }]
}

fn inspect(s: &mut Session, p: &Value) -> Result<Value> {
    let i = crate::cmds_scene::target_scene(s, p)?;
    Ok(serde_json::to_value(scene(&s.doc, i, Fonts::get())).unwrap_or(Value::Null))
}

/// What an element is, as the page's checks tell elements apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Text,
    /// A shape filled with a bitmap: placed or imported artwork.
    Image,
    Shape,
    Group,
    Symbol,
}

/// The text an element holds, and how it is set.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextFacts {
    /// Every block's text, a group's or symbol's joined by line breaks.
    pub text: String,
    /// The first family that isn't installed, else the first one used.
    pub font_family: String,
    /// The smallest size any of it is set in, in pixels.
    pub font_size: f32,
    /// Whether every family it is set in is installed.
    pub font_loaded: bool,
    /// Whether any block's letters run past its box.
    pub text_overflow: bool,
}

/// One top-level element, as the scene draws it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Seen {
    /// The element's id, which edits keep.
    pub id: String,
    /// Its layer's name.
    pub layer: String,
    /// Its own name, else its layer's.
    pub name: String,
    pub kind: Kind,
    /// The box round what it draws (strokes included, masks applied, through the camera), in
    /// scene pixels from the top-left corner. Not cut to the scene.
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Backdrop rather than content: on the layer placed artwork goes on, on a locked layer, or
    /// covering the whole scene.
    pub background: bool,
    /// On a locked layer (or in a locked folder).
    pub locked: bool,
    #[serde(flatten)]
    pub text: Option<TextFacts>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inspection {
    pub scene: usize,
    /// The piece of the station page the scene is, if it is one.
    pub piece: Option<&'static str>,
    pub width: u32,
    pub height: u32,
    /// The frame looked at: the scene's last.
    pub frame: u32,
    pub loaded_fonts: Vec<String>,
    /// Back to front, as drawn.
    pub elements: Vec<Seen>,
}

fn ink(item: &DisplayItem) -> Rect {
    let reach = item.stroke.as_ref().map_or(0.0, Stroke::reach);
    item.path.bounds().inflate(reach).transformed(&item.transform)
}

/// Scene `index` of `doc` at its last frame, with `fonts` the ones installed; `None` when the
/// document has no such scene.
pub fn scene(doc: &Document, index: usize, fonts: &Fonts) -> Option<Inspection> {
    if index >= doc.scenes.len() {
        return None;
    }
    let movie = doc.scene_movie(index);
    let frame = movie.frame_count().saturating_sub(1);
    let list = evaluate(&movie, frame);
    // Each clip's area: what its mask artwork covers, inside the clip around it.
    let mut clips = vec![Rect::EMPTY; list.clip_parents.len()];
    for item in &list.items {
        if let Some(c) = item.masks.and_then(|c| clips.get_mut(c as usize)) {
            *c = c.union(&ink(item));
        }
    }
    for c in 0..clips.len() {
        if let Some(parent) = list.clip_parents.get(c).copied().flatten().and_then(|p| clips.get(p as usize).copied()) {
            clips[c] = clips[c].intersect(&parent);
        }
    }
    let mut drawn: Vec<((LayerId, ElementId), Rect, bool)> = Vec::new();
    for item in list.items.iter().filter(|i| !i.guide && i.masks.is_none()) {
        let mut r = ink(item);
        if let Some(c) = item.clip {
            r = r.intersect(clips.get(c as usize).unwrap_or(&Rect::EMPTY));
        }
        if r.is_empty() {
            continue;
        }
        let key = (item.layer, item.element);
        match drawn.iter_mut().find(|(k, ..)| *k == key) {
            Some((_, bounds, image)) => {
                *bounds = bounds.union(&r);
                *image |= item.image.is_some();
            }
            None => drawn.push((key, r, item.image.is_some())),
        }
    }
    let stage = movie.stage;
    let covers = |r: &Rect| r.min.x <= 0.5 && r.min.y <= 0.5 && r.max.x >= stage.width as f32 - 0.5 && r.max.y >= stage.height as f32 - 0.5;
    let timeline = movie.timeline(0);
    let elements = drawn
        .into_iter()
        .filter_map(|((layer_id, element_id), r, image)| {
            let layer = timeline.layer(layer_id)?;
            let (_, elements) = evaluate_layer_elements(layer, frame).unwrap_or_default();
            let element = elements.iter().find(|e| e.id == element_id);
            let kind = match element.map(|e| &e.kind) {
                Some(ElementKind::Text(_)) => Kind::Text,
                Some(ElementKind::Group { .. }) => Kind::Group,
                Some(ElementKind::Symbol { .. }) => Kind::Symbol,
                _ if image => Kind::Image,
                _ => Kind::Shape,
            };
            let locked = layer.locked || timeline.locked_by_folder(layer.id);
            let mut blocks = Vec::new();
            if let Some(e) = element {
                collect_blocks(&movie, e, 0, &mut blocks);
            }
            Some(Seen {
                id: element_id.0.to_string(),
                layer: layer.name.clone(),
                name: element.map(|e| e.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| layer.name.clone()),
                kind,
                x: r.min.x,
                y: r.min.y,
                w: r.width(),
                h: r.height(),
                background: layer.name == PLACED_LAYER || locked || (kind != Kind::Text && covers(&r)),
                locked,
                text: text_facts(&blocks, fonts),
            })
        })
        .collect();
    let z = doc.scene_stage(index);
    Some(Inspection {
        scene: index,
        piece: PIECES.iter().find(|p| scene_of(doc, p) == Some(index)).map(|p| p.name),
        width: z.width,
        height: z.height,
        frame,
        loaded_fonts: fonts.families().to_vec(),
        elements,
    })
}

/// The text blocks in `el`: itself, or those in its group or its symbol's first frame.
fn collect_blocks(doc: &Document, el: &Element, depth: usize, out: &mut Vec<Arc<TextBlock>>) {
    if depth > MAX_SYMBOL_DEPTH || out.len() >= MAX_BLOCKS {
        return;
    }
    match &el.kind {
        ElementKind::Text(t) => out.push(t.clone()),
        ElementKind::Group { .. } => {
            for member in el.kind.group_members() {
                collect_blocks(doc, &member, depth + 1, out);
            }
        }
        ElementKind::Symbol { symbol, .. } => {
            let Some(sym) = doc.symbol(*symbol) else { return };
            for layer in sym.timeline.layers.iter().filter(|l| l.visible && !matches!(l.kind, LayerKind::Guide | LayerKind::Mask | LayerKind::Folder | LayerKind::Camera)) {
                for child in layer.keyframes.first().map(|k| k.elements.as_slice()).unwrap_or_default() {
                    collect_blocks(doc, child, depth + 1, out);
                }
            }
        }
        _ => {}
    }
}

fn text_facts(blocks: &[Arc<TextBlock>], fonts: &Fonts) -> Option<TextFacts> {
    let first = blocks.first()?;
    let runs: Vec<(String, f32)> = blocks.iter().flat_map(|b| b.styled_runs()).map(|r| (r.style.font, r.style.size)).collect();
    let missing = runs.iter().find(|(family, _)| !family.trim().is_empty() && !fonts.has_family(family));
    let family = missing.or(runs.first()).map_or_else(|| first.font.clone(), |(f, _)| f.clone());
    let size = runs.iter().map(|(_, s)| *s).filter(|s| s.is_finite()).fold(f32::INFINITY, f32::min);
    Some(TextFacts {
        text: blocks.iter().map(|b| b.text.as_str()).collect::<Vec<_>>().join("\n"),
        font_family: family,
        font_size: if size.is_finite() { size } else { first.size },
        font_loaded: missing.is_none(),
        text_overflow: blocks.iter().any(|b| overflows(b)),
    })
}

/// Whether a block's letters run past its box: a field's text taller or wider than the field,
/// or wrapped text with a word longer than its width. Letters may reach a quarter of their size
/// past the sides and top (italics, accents) before that counts.
pub fn overflows(t: &TextBlock) -> bool {
    if t.on_path.is_some() {
        return false;
    }
    let ink = t.outline.bounds();
    if ink.is_empty() {
        return false;
    }
    let size = t.styled_runs().iter().map(|r| r.style.size).filter(|s| s.is_finite()).fold(0.0, f32::max);
    let reach = 1.0 + size * 0.25;
    let past_width = t.field.is_none() && t.width.is_some_and(|w| t.box_width > w + 0.5);
    past_width || ink.max.y > t.box_height + 1.0 || ink.min.y < -reach || ink.min.x < -reach || ink.max.x > t.box_width + reach
}

#[cfg(test)]
#[path = "inspect_tests.rs"]
mod tests;
