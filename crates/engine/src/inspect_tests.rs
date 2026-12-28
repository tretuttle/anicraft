//! `scene.inspect` against what the scene really draws: boxes checked on the rendered picture,
//! backdrops and masked-away art, hidden layers, text facts, and the piece a scene is.

use super::*;
use anicraft_doc::ads::campaign;
use anicraft_doc::{Rgba, TextRun};
use craft_image_codecs::{ChannelLayout, EncodeOptions, Format, Image, encode};
use serde_json::json;

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn have_fonts() -> bool {
    let none = Fonts::get().families().is_empty();
    if none {
        eprintln!("no fonts on this computer: text inspection tests skipped");
    }
    !none
}

/// A 300 × 250 ad on white.
fn banner() -> Session {
    let mut doc = campaign(&[(300, 250)], 30.0);
    doc.stage.background = Rgba::WHITE;
    Session::new(doc)
}

fn look(s: &Session, scene: usize) -> Inspection {
    super::scene(&s.doc, scene, Fonts::get()).unwrap()
}

/// The box round the picture's pixels that `hit` picks, in whole pixels.
fn pixel_box(s: &Session, scene: usize, hit: impl Fn([u8; 4]) -> bool) -> Rect {
    let movie = s.doc.scene_movie(scene);
    let (w, _, rgba) = crate::ad::picture(&movie, movie.frame_count() - 1).unwrap();
    let mut r = Rect::EMPTY;
    for (i, p) in rgba.as_chunks::<4>().0.iter().enumerate() {
        if hit(*p) {
            let (x, y) = ((i as u32 % w) as f32, (i as u32 / w) as f32);
            r = r.union(&Rect::new(x, y, x + 1.0, y + 1.0));
        }
    }
    r
}

fn near(seen: &Seen, r: &Rect) -> bool {
    [(seen.x, r.min.x), (seen.y, r.min.y), (seen.x + seen.w, r.max.x), (seen.y + seen.h, r.max.y)].iter().all(|(a, b)| (a - b).abs() <= 1.0)
}

#[test]
fn each_box_is_where_the_picture_draws_it() {
    if !have_fonts() {
        return;
    }
    let mut s = banner();
    run(&mut s, "draw.rect", json!({"x": 20, "y": 30, "w": 100, "h": 40, "fill": "#ff0000", "stroke": null}));
    run(&mut s, "text.create", json!({"text": "Hello", "x": 60, "y": 140, "size": 32, "color": "#000000"}));
    let seen = look(&s, 0);
    assert_eq!(seen.elements.iter().map(|e| e.kind).collect::<Vec<_>>(), [Kind::Shape, Kind::Text], "back to front");
    let red = pixel_box(&s, 0, |p| p[0] > 200 && p[1] < 60 && p[2] < 60);
    let ink = pixel_box(&s, 0, |p| p[0] < 128 && p[1] < 128 && p[2] < 128);
    assert!(near(&seen.elements[0], &red), "{:?} vs {red:?}", seen.elements[0]);
    assert!(near(&seen.elements[1], &ink), "the letters, not the text box: {:?} vs {ink:?}", seen.elements[1]);
    assert!(seen.elements.iter().all(|e| !e.background && !e.locked));
}

#[test]
fn art_off_the_piece_keeps_its_box_and_hidden_layers_draw_nothing() {
    let mut s = banner();
    run(&mut s, "draw.rect", json!({"x": -8, "y": 200, "w": 40, "h": 80, "fill": "#336699", "stroke": null}));
    let e = &look(&s, 0).elements[0];
    assert_eq!((e.x, e.y, e.w, e.h), (-8.0, 200.0, 40.0, 80.0), "not cut to the scene");
    Arc::make_mut(&mut s.doc.timeline_mut(0).layers[0]).visible = false;
    assert!(look(&s, 0).elements.is_empty());
}

#[test]
fn backdrops_are_marked_and_masked_away_art_is_left_out() {
    let s = Session::new(crate::sample::takeover());
    let skin = look(&s, 0);
    assert_eq!((skin.piece, skin.width, skin.height, skin.frame), (Some("Skin 1280"), 1920, 1442, 0));
    for e in &skin.elements {
        assert_eq!(e.background, matches!(e.layer.as_str(), "Ground" | "Scale"), "{} on {}", e.name, e.layer);
    }
    assert!(skin.elements.iter().any(|e| e.layer == "Ground" && (e.x, e.y, e.w, e.h) == (0.0, 0.0, 1920.0, 1442.0)));
    assert!(skin.elements.iter().any(|e| e.kind == Kind::Text && !e.background), "the skin's copy is content");
    let billboard = look(&s, 3);
    assert_eq!(billboard.frame, 119, "the last frame, the one its picture is made from");
    assert!(billboard.elements.iter().all(|e| e.layer != "Sheen" && e.layer != "Sheen mask"), "the light has crossed the button and its mask hides it");
}

#[test]
fn placed_artwork_is_a_backdrop_image() {
    let mut s = Session::new(crate::sample::takeover());
    let dir = std::env::temp_dir().join(format!("anicraft-inspect-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let image = Image::from_u8(728, 90, ChannelLayout::Rgb, [10, 200, 40].repeat(728 * 90)).unwrap();
    let path = dir.join("banner.png");
    std::fs::write(&path, encode(&image, Format::Png, &EncodeOptions::default()).unwrap()).unwrap();
    run(&mut s, "file.place_piece", json!({"path": path, "scene": 4}));
    let seen = look(&s, 4);
    let placed: Vec<&Seen> = seen.elements.iter().filter(|e| e.layer == PLACED_LAYER).collect();
    assert_eq!(placed.len(), 1);
    assert_eq!((placed[0].kind, placed[0].background), (Kind::Image, true));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn text_says_what_it_is_set_in_and_whether_it_fits() {
    if !have_fonts() {
        return;
    }
    let mut s = banner();
    run(&mut s, "text.create", json!({"text": "Open the studio", "x": 10, "y": 10, "size": 14, "color": "#000000"}));
    let facts = look(&s, 0).elements[0].text.clone().unwrap();
    assert_eq!((facts.text.as_str(), facts.font_size, facts.font_loaded, facts.text_overflow), ("Open the studio", 14.0, true, false));
    assert!(Fonts::get().has_family(&facts.font_family));
    run(&mut s, "text.field", json!({"type": "dynamic", "lines": "multiline", "width": 40, "height": 12}));
    assert!(look(&s, 0).elements[0].text.as_ref().unwrap().text_overflow, "three lines in a box one line tall");
    run(&mut s, "text.field", json!({"height": 200}));
    assert!(!look(&s, 0).elements[0].text.as_ref().unwrap().text_overflow);
    let layer = &mut s.doc.timeline_mut(0).layers[0];
    let key = Arc::make_mut(&mut Arc::make_mut(layer).keyframes[0]);
    let ElementKind::Text(t) = &mut Arc::make_mut(&mut key.elements[0]).kind else { panic!("text") };
    let t = Arc::make_mut(t);
    let mut runs: Vec<TextRun> = t.styled_runs();
    runs[0].style.font = "Zz No Such Family".into();
    let paras = t.paragraph_styles();
    t.set_styles(runs, paras);
    let facts = look(&s, 0).elements[0].text.clone().unwrap();
    assert_eq!((facts.font_family.as_str(), facts.font_loaded), ("Zz No Such Family", false));
}

#[test]
fn text_in_a_symbol_is_the_symbols() {
    if !have_fonts() {
        return;
    }
    let mut s = banner();
    run(&mut s, "text.create", json!({"text": "Tap", "x": 10, "y": 10, "size": 11}));
    run(&mut s, "modify.convert_to_symbol", json!({"name": "Button"}));
    let e = &look(&s, 0).elements[0];
    assert_eq!(e.kind, Kind::Symbol);
    assert_eq!(e.text.as_ref().map(|t| (t.text.as_str(), t.font_size)), Some(("Tap", 11.0)));
}

#[test]
fn the_command_answers_in_the_pages_words() {
    let mut s = Session::new(crate::sample::takeover());
    run(&mut s, "scene.add_pieces", json!({"pieces": ["Half Page"]}));
    run(&mut s, "draw.rect", json!({"x": 1, "y": 1, "w": 9, "h": 9}));
    let v = run(&mut s, "scene.inspect", json!({"scene": 8}));
    assert_eq!((&v["piece"], &v["width"], &v["height"], &v["elements"]), (&json!("Half Page"), &json!(300), &json!(600), &json!([])));
    assert!(v["loadedFonts"].is_array());
    let skin = run(&mut s, "scene.inspect", json!({}));
    let text = skin["elements"].as_array().unwrap().iter().find(|e| e["kind"] == "text").unwrap();
    for key in ["id", "layer", "name", "x", "y", "w", "h", "background", "locked", "text", "fontFamily", "fontSize", "fontLoaded", "textOverflow"] {
        assert!(text.get(key).is_some(), "{key} in {text}");
    }
    assert!(s.execute("scene.inspect", &json!({"scene": 99})).is_err());
}

#[test]
fn rotated_circle_keeps_tight_bounds_and_hairlines_still_show() {
    let mut s = banner();
    run(&mut s, "draw.ellipse", json!({"x": 50, "y": 50, "w": 100, "h": 100, "fill": "#ff0000", "stroke": null}));
    run(&mut s, "element.set_transform", json!({"rotation": 45}));
    let seen = look(&s, 0);
    let e = &seen.elements[0];
    let red = pixel_box(&s, 0, |p| p[0] > 200 && p[1] < 60 && p[2] < 60);
    assert!(near(e, &red), "rotated circle box matches pixels: {e:?} vs {red:?}");
    assert!((e.w - 100.0).abs() <= 1.5 && (e.h - 100.0).abs() <= 1.5, "not 141px AABB bloat: {e:?}");

    // Axis-aligned horizontal stroked hairline (zero path height before stroke reach) is kept.
    let mut s2 = banner();
    run(&mut s2, "draw.line", json!({"x0": 20, "y0": 80, "x1": 180, "y1": 80, "stroke": "#000000", "stroke_width": 4}));
    let seen2 = look(&s2, 0);
    assert_eq!(seen2.elements.len(), 1);
    assert!((seen2.elements[0].w - 164.0).abs() <= 1.5 && (seen2.elements[0].h - 4.0).abs() <= 1.5, "{:?}", seen2.elements[0]);
}

#[test]
fn zero_opacity_art_is_left_out() {
    let mut s = banner();
    run(&mut s, "draw.rect", json!({"x": 20, "y": 20, "w": 80, "h": 60, "fill": "#ff0000", "stroke": null}));
    run(&mut s, "modify.convert_to_symbol", json!({"name": "Faded"}));
    // Instance alpha 0 draws nothing and must not be reported.
    {
        let layer = &mut s.doc.timeline_mut(0).layers[0];
        let key = Arc::make_mut(&mut Arc::make_mut(layer).keyframes[0]);
        Arc::make_mut(&mut key.elements[0]).color = anicraft_doc::ColorEffect::Alpha(0.0);
    }
    assert!(look(&s, 0).elements.is_empty(), "zero-alpha symbol draws nothing");

    // Layer opacity 0 also hides its contents.
    let mut s2 = banner();
    run(&mut s2, "draw.rect", json!({"x": 20, "y": 20, "w": 80, "h": 60, "fill": "#00ff00", "stroke": null}));
    Arc::make_mut(&mut s2.doc.timeline_mut(0).layers[0]).opacity = 0.0;
    assert!(look(&s2, 0).elements.is_empty(), "zero-opacity layer draws nothing");

    // Transparent solid fill (#00000000) with no stroke draws nothing.
    let mut s3 = banner();
    run(&mut s3, "draw.rect", json!({"x": 20, "y": 20, "w": 80, "h": 60, "fill": "#00000000", "stroke": null}));
    assert!(look(&s3, 0).elements.is_empty(), "transparent fill without stroke draws nothing");
}

#[test]
fn symbol_text_on_a_later_keyframe_is_reported() {
    if !have_fonts() {
        return;
    }
    // Build a text element with a missing font so we can place it on keyframes 1 & 2 of a symbol.
    let mut tmp = banner();
    run(&mut tmp, "text.create", json!({"text": "Late Reveal", "x": 16, "y": 18, "size": 12, "color": "#ffffff"}));
    let mut late_el = (*tmp.doc.timeline(0).layers[0].keyframes[0].elements[0]).clone();
    if let ElementKind::Text(t) = &mut late_el.kind {
        let t = Arc::make_mut(t);
        let mut runs = t.styled_runs();
        runs[0].style.font = "Zz Missing Late Font".into();
        let paras = t.paragraph_styles();
        t.set_styles(runs, paras);
    }
    let late_el = Arc::new(late_el);

    let mut s = banner();
    run(&mut s, "draw.rect", json!({"x": 10, "y": 10, "w": 120, "h": 40, "fill": "#224466", "stroke": null}));
    run(&mut s, "modify.convert_to_symbol", json!({"name": "Card"}));
    // Add a Copy layer inside the symbol: blank on frame 0, missing-font text on frames 10 and 20.
    let copy_id = LayerId(s.doc.alloc_id());
    let mut copy_layer = anicraft_doc::Layer::new(copy_id, "Copy");
    let base_kf = (*copy_layer.keyframes[0]).clone();
    copy_layer.keyframes = vec![
        Arc::new(anicraft_doc::Keyframe { start: 0, duration: 10, elements: vec![], ..base_kf.clone() }),
        Arc::new(anicraft_doc::Keyframe { start: 10, duration: 10, elements: vec![late_el.clone()], ..base_kf.clone() }),
        Arc::new(anicraft_doc::Keyframe { start: 20, duration: 10, elements: vec![late_el], ..base_kf }),
    ];
    Arc::make_mut(&mut s.doc.library[0]).timeline.layers.push(Arc::new(copy_layer));

    let seen = look(&s, 0);
    assert_eq!(seen.elements.len(), 1);
    let facts = seen.elements[0].text.as_ref().expect("later-keyframe symbol text is found");
    assert_eq!(facts.text, "Late Reveal", "identical text across tweened keyframes is not duplicated");
    assert_eq!((facts.font_family.as_str(), facts.font_loaded), ("Zz Missing Late Font", false));
}

#[test]
fn deep_doubling_symbols_inspect_quickly() {
    let doc = anicraft_doc::sample::doubling(28);
    let start = std::time::Instant::now();
    let seen = super::scene(&doc, 0, Fonts::get()).expect("inspects");
    assert!(start.elapsed() < std::time::Duration::from_secs(1), "memoized symbol traversal stays linear: {:?}", start.elapsed());
    assert!(!seen.elements.is_empty());
}
