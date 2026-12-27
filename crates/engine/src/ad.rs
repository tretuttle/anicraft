//! HTML5 ads and static ad pictures (ADR 0148): `file.export_ad_zip` packs a movie as an ad
//! server takes it (one page and its files in the root of a ZIP), `file.export_jpeg` makes a
//! picture that fits a weight. A size delivered as a still picture (a page skin) packs its JPEG.

use crate::left_out::LeftOut;
use crate::params::*;
use crate::{CommandSpec, EngineError, Result, Session};
use anicraft_doc::Document;
use anicraft_doc::ads::{self, AdSize, Delivery};
use anicraft_doc::publish::{AdZipSettings, ClickKind, MAX_TITLE_CHARS, MAX_URL_CHARS, valid_click_url};
use anicraft_render::html::{AdOptions, ClickWrapper, HtmlOptions, to_ad};
use anicraft_render::{View, render};
use craft_image_codecs::{ChannelLayout, EncodeOptions, Format, Image, encode};
use serde_json::{Value, json};
use std::path::PathBuf;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: "file.export_ad_zip",
            label: "Export Ad ZIP…",
            menu: "File/Export",
            shortcut: None,
            params: "{path (.zip), click?: click_tag (default) | google_ads | studio, url? (where a click goes; empty: the ad server supplies it), title?, sound?, stop_seconds? (0: it loops for ever; else it stops on the last frame of the last whole loop that fits), limit_kb? (0: the size's own), backup? (default true: a static JPEG beside the page), confirm?}",
            mutates: false,
            run: export_ad_zip,
        },
        CommandSpec {
            id: "file.export_jpeg",
            label: "Export Frame as JPEG…",
            menu: "File/Export",
            shortcut: None,
            params: "{path (.jpg), frame? (in the current scene), max_kb? (0 or left out: the ad size's own), confirm?}",
            mutates: false,
            run: export_jpeg,
        },
    ]
}

/// The qualities a JPEG is tried at, best first.
const QUALITIES: [u8; 14] = [95, 92, 89, 86, 83, 80, 76, 72, 67, 62, 56, 50, 42, 34];
/// From this quality up the colour is kept at full resolution (text edges stay clean).
const FULL_COLOUR: u8 = 80;

/// Movie frame `frame` at the stage's size: its width, height and RGBA pixels. A frame that
/// can't be drawn whole is an error, as pixels carry no warning.
pub fn picture(doc: &Document, frame: u32) -> Result<(u32, u32, Vec<u8>)> {
    let cut = LeftOut::default();
    let (picture, _) = render(&cut.evaluate(doc, frame), &View::stage(doc, 1.0))?;
    if cut.any() {
        return Err(EngineError::State(crate::left_out::WARNING.into()));
    }
    Ok((picture.width, picture.height, picture.to_rgba8()))
}

/// Movie frame `frame` as an RGB JPEG at 72 dpi, at the best quality that weighs at most
/// `max_kb`: its bytes and that quality.
pub fn still(doc: &Document, frame: u32, max_kb: u32, cut: &LeftOut) -> Result<(Vec<u8>, u8)> {
    let (picture, _) = render(&cut.evaluate(doc, frame), &View::stage(doc, 1.0))?;
    let rgb: Vec<u8> = picture.to_rgba8().as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
    let fail = |e: craft_image_codecs::CodecError| EngineError::Format(e.to_string());
    let mut image = Image::from_u8(picture.width, picture.height, ChannelLayout::Rgb, rgb).map_err(fail)?;
    image.meta.dpi = Some((72.0, 72.0));
    let max = max_kb as usize * 1024;
    let at = |q: u8| encode(&image, Format::Jpeg, &EncodeOptions { jpeg_quality: q, jpeg_chroma_subsampling: q < FULL_COLOUR, ..Default::default() }).map_err(fail);
    // The first quality that fits; weights fall as quality does.
    let (mut lo, mut hi) = (0, QUALITIES.len());
    let mut best = None;
    while lo < hi {
        let mid = usize::midpoint(lo, hi);
        let bytes = at(QUALITIES[mid])?;
        if bytes.len() <= max {
            best = Some((bytes, QUALITIES[mid]));
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    best.ok_or_else(|| EngineError::State(format!("the picture can't be made to fit {max_kb} KB")))
}

/// An ad ready to hand over.
pub struct Package {
    pub zip: Vec<u8>,
    /// What is in the ZIP, all in its root.
    pub files: Vec<(PathBuf, usize)>,
    pub limit_kb: u32,
    /// What the ad server or the viewer should know: sentences.
    pub notes: Vec<String>,
}

impl Package {
    pub fn over(&self) -> bool {
        self.zip.len() > self.limit_kb as usize * 1024
    }
}

/// Frame steps after which a movie of `frames` frames stands on the last frame of the last
/// whole loop that fits in `seconds` (or on the last frame that does, when none fits).
pub fn stop_after(frames: u32, fps: f32, seconds: u32) -> u32 {
    if seconds == 0 || frames <= 1 {
        return 0;
    }
    let fit = (f64::from(fps) * f64::from(seconds)).floor().max(2.0) as u32;
    let loops = fit / frames;
    if loops == 0 { fit - 1 } else { loops * frames - 1 }
}

/// Packs `doc` (one size) named `name` with `o`'s options.
pub fn package(doc: &Document, name: &str, o: &AdZipSettings) -> Result<Package> {
    let (w, h) = (doc.stage.width, doc.stage.height);
    let limit_kb = if o.limit_kb == 0 { ads::limit_kb(w, h) } else { o.limit_kb };
    let last = doc.frame_count().saturating_sub(1);
    let cut = LeftOut::default();
    let mut notes = Vec::new();
    let mut files: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    if AdSize::of(w, h).is_some_and(|a| a.delivery == Delivery::Still) {
        files.push((format!("{}_{w}x{h}.jpg", file_word(name)).into(), still(doc, last, ads::still_kb(w, h).min(limit_kb), &cut)?.0));
        notes.push("a page skin is delivered as a still picture: its last frame".to_string());
    } else {
        let title = if o.title.trim().is_empty() { name.to_string() } else { o.title.clone() };
        let embedded = crate::embed::embedded_faces(doc);
        let click = match o.click {
            ClickKind::ClickTag => ClickWrapper::ClickTag,
            ClickKind::GoogleAds => ClickWrapper::ExitApi,
            ClickKind::Studio => ClickWrapper::Enabler,
        };
        let page = HtmlOptions { title, sound: o.sound, fit: false, fonts: embedded.faces };
        let ad = to_ad(doc, &page, &AdOptions { click, url: o.url.trim().to_string(), stop_after: stop_after(last + 1, doc.stage.fps, o.stop_seconds) }).map_err(EngineError::Param)?;
        files.push(("index.html".into(), ad.html.into_bytes()));
        files.extend(ad.assets.into_iter().map(|(n, b)| (PathBuf::from(n), b)));
        if o.backup {
            files.push((format!("backup_{w}x{h}.jpg").into(), still(doc, last, ads::still_kb(w, h).min(BACKUP_KB), &cut)?.0));
        }
        if o.url.trim().is_empty() && o.click == ClickKind::ClickTag {
            notes.push("no click address is set: the ad server has to supply it".to_string());
        }
        let left: Vec<String> = ad.report.into_iter().chain(embedded.notes).map(|(k, n)| format!("{k} on {n}")).collect();
        if !left.is_empty() {
            notes.push(format!("approximated or left out: {}", left.join(", ")));
        }
    }
    if cut.any() {
        notes.push(crate::left_out::WARNING.to_string());
    }
    let zip = crate::publish::zip_deflated(&files).map_err(EngineError::State)?;
    let mut p = Package { zip, files: files.into_iter().map(|(n, b)| (n, b.len())).collect(), limit_kb, notes };
    if p.over() {
        p.notes.insert(0, format!("{} KB is over the {limit_kb} KB limit", p.zip.len().div_ceil(1024)));
    }
    Ok(p)
}

/// The backup picture inside an ad is kept small: it counts against the ad's own weight.
const BACKUP_KB: u32 = 40;

/// `name` as a file name every ad server takes: letters, digits, `-` and `_`.
fn file_word(name: &str) -> String {
    let word: String = name.chars().take(64).map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    if word.chars().any(|c| c.is_ascii_alphanumeric()) { word } else { "ad".into() }
}

/// What the ad of one scene weighs with the document's Publish Settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Weight {
    pub bytes: usize,
    pub limit_kb: u32,
}

/// Weighs scene `scene`'s ad (the whole movie's when the document isn't a campaign).
pub fn weigh(doc: &Document, scene: usize, name: &str) -> Result<Weight> {
    let p = if doc.is_campaign() { package(&doc.scene_movie(scene), name, &doc.publish.ad_zip)? } else { package(doc, name, &doc.publish.ad_zip)? };
    // A page skin is delivered as its picture, not in a ZIP.
    let stage = doc.scene_stage(scene);
    let still = AdSize::of(stage.width, stage.height).is_some_and(|a| a.delivery == Delivery::Still);
    let bytes = if still { p.files.iter().map(|(_, n)| n).sum() } else { p.zip.len() };
    Ok(Weight { bytes, limit_kb: p.limit_kb })
}

/// Reads the options `file.export_ad_zip` and `publish.settings_set` share into `o`.
pub(crate) fn read_options(o: &mut AdZipSettings, p: &Value) -> Result<()> {
    if let Some(k) = opt_str(p, "click")? {
        o.click = ClickKind::from_key(k).ok_or_else(|| EngineError::Param(format!("unknown click '{k}' (click_tag, google_ads or studio)")))?;
    }
    if let Some(u) = opt_str(p, "url")? {
        if !valid_click_url(u) {
            return Err(EngineError::Param(format!("param 'url' must be an http:// or https:// address of at most {MAX_URL_CHARS} characters, or empty")));
        }
        o.url = u.trim().to_string();
    }
    if let Some(t) = opt_str(p, "title")? {
        if t.chars().count() > MAX_TITLE_CHARS {
            return Err(EngineError::Param(format!("param 'title' is at most {MAX_TITLE_CHARS} characters")));
        }
        o.title = t.to_string();
    }
    if let Some(b) = opt_bool(p, "sound")? {
        o.sound = b;
    }
    if let Some(b) = opt_bool(p, "backup")? {
        o.backup = b;
    }
    if let Some(n) = opt_u32(p, "stop_seconds")? {
        o.stop_seconds = n.min(anicraft_doc::publish::MAX_STOP_SECONDS);
    }
    if let Some(n) = opt_u32(p, "limit_kb")? {
        o.limit_kb = n.min(anicraft_doc::publish::MAX_LIMIT_KB);
    }
    Ok(())
}

fn export_ad_zip(s: &mut Session, p: &Value) -> Result<Value> {
    let path = PathBuf::from(str_req(p, "path")?);
    let mut o = AdZipSettings::default();
    read_options(&mut o, p)?;
    let name: String = path.file_stem().map_or_else(|| "ad".into(), |n| n.to_string_lossy().chars().take(128).collect());
    let ad = package(&s.doc, &name, &o)?;
    crate::vfs::write(&path, &ad.zip)?;
    let mut report = ad.notes.join("; ");
    if let Some(first) = report.get(..1).map(str::to_uppercase) {
        report.replace_range(..1, &first);
        report.push('.');
    }
    Ok(json!({
        "written": path.display().to_string(),
        "width": s.doc.stage.width,
        "height": s.doc.stage.height,
        "frames": s.doc.frame_count(),
        "bytes": ad.zip.len(),
        "limit_kb": ad.limit_kb,
        "over_limit": ad.over(),
        "files": ad.files.iter().map(|(n, b)| json!({"name": n.display().to_string(), "bytes": b})).collect::<Vec<_>>(),
        "report": report,
    }))
}

fn export_jpeg(s: &mut Session, p: &Value) -> Result<Value> {
    let path = PathBuf::from(str_req(p, "path")?);
    let frame = opt_u32(p, "frame")?.unwrap_or(s.frame);
    let (w, h) = (s.doc.stage.width, s.doc.stage.height);
    let max_kb = opt_u32(p, "max_kb")?.filter(|k| *k > 0).unwrap_or_else(|| ads::still_kb(w, h));
    let cut = LeftOut::default();
    let (bytes, quality) = still(&s.doc, s.doc.scene_start(s.scene).saturating_add(frame), max_kb, &cut)?;
    crate::vfs::write(&path, &bytes)?;
    Ok(cut.noted(json!({"written": path.display().to_string(), "bytes": bytes.len(), "frame": frame, "quality": quality, "width": w, "height": h})))
}

#[cfg(test)]
#[path = "ad_tests.rs"]
mod tests;
