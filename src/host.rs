//! What a page around the editor may ask of it: which pieces the document holds, a piece's
//! picture or its ad, another piece to edit, finished artwork to place. `web_host.rs` carries the
//! requests between the page and the editor; everything they do to a document is a command, so it
//! undoes like any other edit.

use crate::app::App;
use crate::tabs;
use anicraft_engine::ad;
use anicraft_engine::cmds_takeover::scene_of;
use anicraft_engine::doc::ads::{AdSize, Delivery, TAKEOVER, TAKEOVER_SIZES, TakeoverPiece};
use anicraft_engine::doc::{Bitmap, Scene, Stage, Symbol};
use anicraft_engine::left_out::LeftOut;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;

/// One picture to place: the piece's name, the file's name and its bytes.
pub struct Artwork {
    pub piece: String,
    pub file: String,
    pub data: Vec<u8>,
}

pub enum Request {
    /// Edit this scene.
    Select(usize),
    /// The scene's last frame, at its size.
    Render(usize),
    /// The scene as it is delivered: an ad ZIP, or a page skin's JPEG.
    Package { scene: usize, name: String, url: String },
    /// Artwork onto its pieces, as one undo step.
    Place(Vec<Artwork>),
}

pub enum Reply {
    Done(Value),
    Picture { width: u32, height: u32, rgba: Vec<u8> },
    File { name: String, data: Vec<u8>, info: Value },
}

/// What was last told to the page, and what the pictures of the scenes depend on: a scene's
/// `stamp` changes when its picture may have.
#[derive(Default)]
pub struct Told {
    key: Option<(u64, u64, usize, bool, String)>,
    stage: Option<Stage>,
    scenes: Vec<(Arc<Scene>, u64)>,
    library: Vec<Arc<Symbol>>,
    bitmaps: Vec<Arc<Bitmap>>,
    stamp: u64,
}

fn same<X>(a: &[Arc<X>], b: &[Arc<X>]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| Arc::ptr_eq(a, b))
}

/// The document as the page shows it, when that changed since `told`.
pub fn news(app: &App, told: &mut Told) -> Option<Value> {
    let key = (app.tabs.active_id(), app.s.state, app.s.scene, app.s.is_dirty(), tabs::active_name(app));
    if told.key.as_ref() == Some(&key) {
        return None;
    }
    let moved = told.key.as_ref().is_none_or(|k| k.0 != key.0);
    let doc = &app.s.doc;
    let shared = !moved && told.stage.as_ref() == Some(&doc.stage) && same(&told.library, &doc.library) && same(&told.bitmaps, &doc.bitmaps);
    let mut scenes = Vec::with_capacity(doc.scenes.len());
    for (i, scene) in doc.scenes.iter().enumerate() {
        let kept = told.scenes.get(i).filter(|(old, _)| shared && Arc::ptr_eq(old, scene)).map(|(_, stamp)| *stamp);
        let stamp = kept.unwrap_or_else(|| {
            told.stamp += 1;
            told.stamp
        });
        scenes.push((scene.clone(), stamp));
    }
    (told.scenes, told.library, told.bitmaps, told.stage) = (scenes, doc.library.clone(), doc.bitmaps.clone(), Some(doc.stage));
    let pieces: Vec<Option<usize>> = TAKEOVER.iter().map(|p| scene_of(doc, p)).collect();
    let list: Vec<Value> = told
        .scenes
        .iter()
        .enumerate()
        .map(|(i, (scene, stamp))| {
            let z = doc.scene_stage(i);
            let piece = pieces.iter().position(|at| *at == Some(i)).map(|n| TAKEOVER[n].name);
            json!({"index": i, "name": scene.name, "width": z.width, "height": z.height, "piece": piece, "frames": scene.timeline.frame_count(), "stamp": stamp})
        })
        .collect();
    let news = json!({"document": key.0, "name": key.4, "unsaved": key.3, "scene": key.2, "scenes": list});
    told.key = Some(key);
    Some(news)
}

fn movie(app: &App, scene: usize) -> Result<anicraft_engine::doc::Document, String> {
    if scene < app.s.doc.scenes.len() { Ok(app.s.doc.scene_movie(scene)) } else { Err(tr!("The document has no such scene.").to_string()) }
}

/// Why the last command did nothing, as the status bar says it.
fn refusal(app: &App) -> String {
    app.status.as_ref().filter(|s| s.error).map_or_else(|| tr!("Finish with the open dialog first.").to_string(), |s| s.text.clone())
}

pub fn serve(app: &mut App, request: Request) -> Result<Reply, String> {
    match request {
        Request::Select(scene) => {
            if app.modal_open() {
                return Err(tr!("Finish with the open dialog first.").to_string());
            }
            app.start = None;
            let done = app.perform("scene.select", json!({"scene": scene})).ok_or_else(|| refusal(app))?;
            // The pieces run from 320 to 1920 px across, so each opens whole.
            app.view.fit = true;
            Ok(Reply::Done(done))
        }
        Request::Render(scene) => {
            let movie = movie(app, scene)?;
            let (width, height, rgba) = ad::picture(&movie, movie.frame_count().saturating_sub(1)).map_err(|e| e.to_string())?;
            Ok(Reply::Picture { width, height, rgba })
        }
        Request::Package { scene, name, url } => package(app, scene, &name, &url),
        Request::Place(art) => place(app, art),
    }
}

fn package(app: &App, scene: usize, name: &str, url: &str) -> Result<Reply, String> {
    let movie = movie(app, scene)?;
    let (w, h) = (movie.stage.width, movie.stage.height);
    let tag = TAKEOVER.iter().find(|p| scene_of(&app.s.doc, p) == Some(scene)).map_or_else(|| format!("{w}x{h}"), |p| p.tag.to_string());
    if AdSize::of(w, h).is_some_and(|a| a.delivery == Delivery::Still) {
        let limit = anicraft_engine::doc::ads::still_kb(w, h);
        let cut = LeftOut::default();
        let (data, _) = ad::still(&movie, movie.frame_count().saturating_sub(1), limit, &cut).map_err(|e| e.to_string())?;
        let notes: Vec<&str> = cut.any().then_some(anicraft_engine::left_out::WARNING).into_iter().collect();
        return Ok(Reply::File { name: format!("{name}_{tag}.jpg"), data, info: json!({"limitKb": limit, "over": false, "notes": notes}) });
    }
    let mut options = movie.publish.ad_zip.clone();
    if !url.trim().is_empty() {
        if !anicraft_engine::doc::publish::valid_click_url(url) {
            return Err(tr!("The click address must start with http:// or https://.").to_string());
        }
        options.url = url.trim().to_string();
    }
    let made = ad::package(&movie, name, &options).map_err(|e| e.to_string())?;
    let info = json!({"limitKb": made.limit_kb, "over": made.over(), "notes": made.notes});
    Ok(Reply::File { name: format!("{name}_{tag}.zip"), data: made.zip, info })
}

fn place(app: &mut App, art: Vec<Artwork>) -> Result<Reply, String> {
    let wanted: Vec<(&'static TakeoverPiece, Artwork)> = art.into_iter().filter_map(|a| TAKEOVER.iter().find(|p| p.name == a.piece).map(|p| (p, a))).collect();
    if wanted.is_empty() {
        return Err(tr!("None of these files is a piece of a takeover.").to_string());
    }
    if app.modal_open() {
        return Err(tr!("Finish with the open dialog first.").to_string());
    }
    // Onto the open takeover; the untouched sample gives way to an empty one.
    let fits = |app: &App| wanted.iter().all(|(p, _)| scene_of(&app.s.doc, p).is_some());
    if tabs::gives_way(app) || !fits(app) {
        let fps = app.s.doc.stage.fps;
        if app.perform("file.new", crate::start::ad_params(&TAKEOVER_SIZES, fps)).is_none() {
            return Err(refusal(app));
        }
    }
    app.start = None;
    app.s.begin_gesture("Import Takeover"); // i18n-exempt: history labels are command labels, in English in the document
    let mut placed = Vec::new();
    let mut failed = Vec::new();
    for (piece, a) in wanted {
        let Some(scene) = scene_of(&app.s.doc, piece) else { continue };
        let file: String = std::path::Path::new(&a.file).file_name().map_or_else(|| "artwork".into(), |n| n.to_string_lossy().chars().take(128).collect()); // i18n-exempt: a file name
        // In the browser files are kept in memory; elsewhere this one goes with the other temporary ones.
        let path = if cfg!(target_arch = "wasm32") { PathBuf::from(&file) } else { std::env::temp_dir().join(&file) };
        let done = match anicraft_engine::vfs::put(&path, a.data) {
            Ok(()) => app.run("file.place_piece", json!({"path": path, "scene": scene})).ok_or_else(|| refusal(app)),
            Err(e) => Err(e.to_string()),
        };
        // The document holds the picture now.
        let _ = anicraft_engine::vfs::remove_file(&path);
        match done {
            Ok(_) => placed.push(json!({"piece": piece.name, "file": file})),
            Err(e) => failed.push(json!({"piece": piece.name, "file": file, "error": e})),
        }
    }
    app.s.end_gesture();
    // With nothing placed, the status bar keeps the last refusal.
    if !placed.is_empty() {
        app.status_ok(trn!("Placed {n} piece.", "Placed {n} pieces.", placed.len()));
    }
    Ok(Reply::Done(json!({"placed": placed, "failed": failed})))
}

#[cfg(test)]
#[path = "host_tests.rs"]
mod tests;
