//! Finished artwork on the pieces of a takeover: `file.place_piece` puts a picture that is exactly
//! a scene's size over that scene, on a layer of its own that the next placed picture replaces.

use crate::params::*;
use crate::{CommandSpec, EngineError, Result, Session};
use anicraft_doc::ads::{TAKEOVER, TakeoverPiece};
use anicraft_doc::{Document, Keyframe, Layer, LayerId};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;

/// The layer a placed picture is on.
pub const PLACED_LAYER: &str = "Placed artwork";

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: "file.place_piece",
        label: "Place Artwork on Scene…",
        menu: "",
        shortcut: None,
        params: "{path (.png, .jpg, .bmp, .webp or .gif, exactly the scene's size), scene? (index; default: the one being edited)} → {scene, layer, replaced}",
        mutates: true,
        run: place_piece,
    }]
}

/// The scene that holds `piece`: the one named after it, else one of its size that is no other
/// piece by name. Renamed skins are matched to the pieces no scene is named after, in order.
pub fn scene_of(doc: &Document, piece: &TakeoverPiece) -> Option<usize> {
    let sized: Vec<usize> = (0..doc.scenes.len())
        .filter(|i| {
            let z = doc.scene_stage(*i);
            (z.width, z.height) == (piece.width, piece.height)
        })
        .collect();
    let named = |p: &TakeoverPiece| sized.iter().copied().find(|i| doc.scenes[*i].name == p.name);
    if let Some(scene) = named(piece) {
        return Some(scene);
    }
    let nth = TAKEOVER.iter().filter(|p| (p.width, p.height) == (piece.width, piece.height) && named(p).is_none()).position(|p| p.name == piece.name)?;
    sized.iter().copied().filter(|i| TakeoverPiece::of(&doc.scenes[*i].name, piece.width, piece.height).is_none()).nth(nth)
}

fn place_piece(s: &mut Session, p: &Value) -> Result<Value> {
    let path = PathBuf::from(str_req(p, "path")?);
    let scene = crate::cmds_scene::target_scene(s, p)?;
    if !crate::cmds_file::is_image(&path) {
        return Err(EngineError::Param("artwork is placed from PNG, JPEG, BMP, WebP or GIF".into()));
    }
    let bytes = crate::vfs::read(&path)?;
    let picture = crate::cmds_file::import_image(s, &path, bytes)?;
    let stage = s.doc.scene_stage(scene);
    if (picture.width, picture.height) != (stage.width as f32, stage.height as f32) {
        return Err(EngineError::Param(format!("{} is {}×{}; {} is {}×{}", path.display(), picture.width, picture.height, s.doc.scenes[scene].name, stage.width, stage.height)));
    }
    let elements = picture
        .layers
        .into_iter()
        .flat_map(|l| l.elements)
        .map(|e| {
            let id = anicraft_doc::ElementId(s.doc.alloc_id());
            Arc::new(anicraft_doc::Element { id, name: e.name, transform: e.transform, color: anicraft_doc::ColorEffect::opacity(e.alpha), kind: e.kind })
        })
        .collect();
    let mut key = Keyframe::new(0, s.doc.timeline(scene).frame_count().max(1));
    key.elements = elements;
    let keys = vec![Arc::new(key)];
    let fresh = LayerId(s.doc.alloc_id());
    let layers = &mut s.doc.timeline_mut(scene).layers;
    let old = layers.iter_mut().find(|l| l.name == PLACED_LAYER);
    let replaced = old.is_some();
    let layer = match old {
        Some(l) => {
            let l = Arc::make_mut(l);
            l.keyframes = keys;
            l.visible = true;
            l.id
        }
        None => {
            let mut l = Layer::new(fresh, PLACED_LAYER);
            l.keyframes = keys;
            layers.insert(0, Arc::new(l));
            fresh
        }
    };
    Ok(json!({"scene": scene, "layer": layer.0, "replaced": replaced}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft_image_codecs::{ChannelLayout, EncodeOptions, Format, Image, encode};

    fn png(dir: &std::path::Path, name: &str, w: u32, h: u32) -> String {
        let image = Image::from_u8(w, h, ChannelLayout::Rgb, [200, 30, 40].repeat((w * h) as usize)).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, encode(&image, Format::Png, &EncodeOptions::default()).unwrap()).unwrap();
        path.display().to_string()
    }

    #[test]
    fn a_picture_covers_its_piece_and_the_next_one_replaces_it() {
        let dir = std::env::temp_dir().join(format!("anicraft-place-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Session::new(crate::sample::takeover());
        let banner = scene_of(&s.doc, &TAKEOVER[4]).unwrap();
        let before = s.doc.timeline(banner).layers.len();
        let path = png(&dir, "a.png", 728, 90);
        let first = s.execute("file.place_piece", &json!({"path": path, "scene": banner})).unwrap();
        assert_eq!(first["replaced"], false);
        let (_, _, rgba) = crate::ad::picture(&s.doc.scene_movie(banner), 0).unwrap();
        assert!(rgba.as_chunks::<4>().0.iter().all(|p| *p == [200, 30, 40, 255]), "it covers the whole piece");
        let second = s.execute("file.place_piece", &json!({"path": path, "scene": banner})).unwrap();
        assert_eq!((&second["replaced"], &second["layer"]), (&json!(true), &first["layer"]));
        assert_eq!(s.doc.timeline(banner).layers.len(), before + 1);
        assert_eq!(s.scene, 0, "the scene being edited stays");
        s.execute("edit.undo", &json!({})).unwrap();
        s.execute("edit.undo", &json!({})).unwrap();
        assert_eq!(s.doc, crate::sample::takeover());
        let wrong = s.execute("file.place_piece", &json!({"path": path, "scene": 0})).unwrap_err().to_string();
        assert!(wrong.contains("728×90") && wrong.contains("1920×1442"), "{wrong}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_renamed_skin_is_found_by_its_place() {
        let mut doc = crate::sample::takeover();
        assert_eq!(TAKEOVER.iter().map(|p| scene_of(&doc, p)).collect::<Vec<_>>(), (0..TAKEOVER.len()).map(Some).collect::<Vec<_>>());
        Arc::make_mut(&mut doc.scenes[1]).name = "Night".into();
        assert_eq!(scene_of(&doc, &TAKEOVER[1]), Some(1));
        assert_eq!(scene_of(&Document::default(), &TAKEOVER[1]), None);
    }

    #[test]
    fn a_deleted_skin_is_missing_not_the_next_one() {
        let mut doc = crate::sample::takeover();
        doc.scenes.remove(0);
        assert_eq!([0, 1, 2].map(|i| scene_of(&doc, &TAKEOVER[i])), [None, Some(0), Some(1)]);
    }
}
