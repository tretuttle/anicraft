//! What a scene draws, element by element (`scene.inspect`): where each top-level element's
//! artwork lands at the scene's last frame, the frame its picture and its still are made from,
//! and the text it holds. A page around the editor runs its design checks on this: art under the
//! page's header or column, cut off or off the piece, fonts that aren't installed, text that
//! doesn't fit its box, type too small for a phone.

use crate::cmds_takeover::{PLACED_LAYER, scene_of};
use crate::{CommandSpec, Result, Session};
use anicraft_doc::ads::PIECES;
use anicraft_doc::{ColorTransform, DisplayItem, DisplayList, Document, Element, ElementId, ElementKind, LayerId, LayerKind, MAX_SYMBOL_DEPTH, Paint, Stroke, SymbolId, TextBlock, evaluate, evaluate_layer_elements};
use anicraft_geom::Rect;
use anicraft_text::Fonts;
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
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

fn paint_visible(paint: &Paint, color: &ColorTransform) -> bool {
    match paint {
        Paint::Solid(c) => color.apply(*c).a > 0.0,
        Paint::Linear { stops, .. } | Paint::Radial { stops, .. } => stops.iter().any(|s| color.apply(s.color).a > 0.0),
        Paint::Bitmap { .. } => color.opacity() > 0.0,
    }
}

fn stroke_visible(stroke: &Stroke, color: &ColorTransform) -> bool {
    stroke.width.is_finite() && stroke.width > 0.0 && color.apply(stroke.color).a > 0.0
}

fn item_visible(list: &DisplayList, item: &DisplayItem) -> bool {
    if list.effective_alpha(item) <= 0.0 {
        return false;
    }
    let has_fill = item.fill.as_ref().is_some_and(|p| paint_visible(p, &item.color));
    let has_stroke = item.stroke.as_ref().is_some_and(|s| stroke_visible(s, &item.color));
    has_fill || has_stroke
}

fn ink(item: &DisplayItem, with_stroke: bool) -> Rect {
    let mut r = Rect::EMPTY;
    let mut any = false;
    for poly in item.path.flatten(&item.transform, 0.25) {
        for &p in &poly.points {
            r.include(p);
            any = true;
        }
    }
    if !any {
        r = item.path.transformed(&item.transform).bounds();
        if !r.min.x.is_finite() || !r.min.y.is_finite() {
            return Rect::EMPTY;
        }
    }
    if with_stroke
        && let Some(s) = item.stroke.as_ref().filter(|s| stroke_visible(s, &item.color))
    {
        let reach = s.reach();
        if reach > 0.0 {
            let [a, b, c, d, _, _] = item.transform.m;
            let rx = reach * a.hypot(c);
            let ry = reach * b.hypot(d);
            r.min.x -= rx;
            r.max.x += rx;
            r.min.y -= ry;
            r.max.y += ry;
        }
    }
    r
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
            *c = c.union(&ink(item, false));
        }
    }
    for c in 0..clips.len() {
        if let Some(parent) = list.clip_parents.get(c).copied().flatten().and_then(|p| clips.get(p as usize).copied()) {
            clips[c] = clips[c].intersect(&parent);
        }
    }
    let mut drawn: Vec<((LayerId, ElementId), Rect, bool)> = Vec::new();
    for item in list.items.iter().filter(|i| !i.guide && i.masks.is_none() && item_visible(&list, i)) {
        let mut r = ink(item, true);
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
    let mut symbol_blocks: HashMap<(SymbolId, usize), Vec<Arc<TextBlock>>> = HashMap::new();
    let mut visiting: HashSet<SymbolId> = HashSet::new();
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
                collect_blocks(&movie, e, 0, &mut blocks, &mut symbol_blocks, &mut visiting);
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

/// The text blocks in `el`: itself, or those across its group or every keyframe of its symbol's
/// visible layers. Memoizes per `(SymbolId, depth)` so deeply nested symbol DAGs stay linear.
/// Returns whether a symbol cycle was encountered (cyclic partial results are not cached).
fn collect_blocks(
    doc: &Document,
    el: &Element,
    depth: usize,
    out: &mut Vec<Arc<TextBlock>>,
    cache: &mut HashMap<(SymbolId, usize), Vec<Arc<TextBlock>>>,
    visiting: &mut HashSet<SymbolId>,
) -> bool {
    if depth > MAX_SYMBOL_DEPTH || out.len() >= MAX_BLOCKS {
        return false;
    }
    match &el.kind {
        ElementKind::Text(t) => {
            out.push(t.clone());
            false
        }
        ElementKind::Group { .. } => {
            let mut cyclic = false;
            for member in el.kind.group_members() {
                cyclic |= collect_blocks(doc, &member, depth + 1, out, cache, visiting);
                if out.len() >= MAX_BLOCKS {
                    break;
                }
            }
            cyclic
        }
        ElementKind::Symbol { symbol, .. } => {
            if let Some(cached) = cache.get(&(*symbol, depth)) {
                let room = MAX_BLOCKS.saturating_sub(out.len());
                out.extend(cached.iter().take(room).cloned());
                return false;
            }
            if !visiting.insert(*symbol) {
                return true;
            }
            let mut sym_out = Vec::new();
            let mut cyclic = false;
            if let Some(sym) = doc.symbol(*symbol) {
                for (layer_idx, layer) in sym.timeline.layers.iter().enumerate() {
                    if !layer.visible || sym.timeline.hidden_by_folder(layer_idx) || matches!(layer.kind, LayerKind::Guide | LayerKind::Mask | LayerKind::Folder | LayerKind::Camera) {
                        continue;
                    }
                    let mut seen_text: Vec<(ElementId, Arc<TextBlock>)> = Vec::new();
                    let mut seen_syms: HashSet<(ElementId, SymbolId)> = HashSet::new();
                    for kf in &layer.keyframes {
                        for child in &kf.elements {
                            match &child.kind {
                                ElementKind::Text(t) => {
                                    if !seen_text.iter().any(|(id, prev)| *id == child.id && prev.as_ref() == t.as_ref()) {
                                        seen_text.push((child.id, t.clone()));
                                        if sym_out.len() < MAX_BLOCKS {
                                            sym_out.push(t.clone());
                                        }
                                    }
                                }
                                ElementKind::Symbol { symbol: child_sym, .. } => {
                                    if seen_syms.insert((child.id, *child_sym)) {
                                        cyclic |= collect_blocks(doc, child, depth + 1, &mut sym_out, cache, visiting);
                                    }
                                }
                                _ => {
                                    cyclic |= collect_blocks(doc, child, depth + 1, &mut sym_out, cache, visiting);
                                }
                            }
                            if sym_out.len() >= MAX_BLOCKS {
                                break;
                            }
                        }
                        if sym_out.len() >= MAX_BLOCKS {
                            break;
                        }
                    }
                    if sym_out.len() >= MAX_BLOCKS {
                        break;
                    }
                }
            }
            visiting.remove(symbol);
            let room = MAX_BLOCKS.saturating_sub(out.len());
            out.extend(sym_out.iter().take(room).cloned());
            if !cyclic {
                cache.insert((*symbol, depth), sym_out);
            }
            cyclic
        }
        _ => false,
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
