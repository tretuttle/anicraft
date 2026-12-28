//! The page's requests against a whole editor: they answer for the document that is open, and
//! artwork placed from outside undoes as one step.

use super::*;
use anicraft_engine::Session;
use anicraft_engine::doc::ads::TAKEOVER;

fn app() -> App {
    let ctx = egui::Context::default();
    App::with_context(&ctx, Session::new(anicraft_engine::sample::takeover()), Some(PathBuf::from("unused.png")))
}

fn artwork(app: &App, piece: &TakeoverPiece, rgb: u8) -> Artwork {
    // A picture of the piece's size, as this editor itself writes one.
    let mut movie = app.s.doc.scene_movie(scene_of(&app.s.doc, piece).unwrap());
    let n = movie.scenes.len();
    for i in 0..n {
        movie.timeline_mut(i).layers.truncate(1);
    }
    movie.stage.background = anicraft_engine::doc::Rgba::hex(u32::from(rgb) << 16);
    let (data, _) = ad::still(&movie, 0, 400, &LeftOut::default()).unwrap();
    Artwork { piece: piece.name.into(), file: format!("client/{}.jpg", piece.tag), data }
}

#[test]
fn the_page_hears_of_every_piece_and_only_of_changes() {
    let mut app = app();
    let mut told = Told::default();
    let first = news(&app, &mut told).unwrap();
    let names: Vec<&str> = first["scenes"].as_array().unwrap().iter().map(|s| s["piece"].as_str().unwrap()).collect();
    assert_eq!(names, TAKEOVER.map(|p| p.name));
    assert!(news(&app, &mut told).is_none());
    serve(&mut app, Request::Select(4)).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(news(&app, &mut told).unwrap()["scene"], 4);
    assert!(app.view.fit, "a picked piece shows whole");
    app.run("layer.new", json!({})).unwrap();
    app.run("draw.rect", json!({"x": 1, "y": 1, "w": 9, "h": 9})).unwrap();
    let after = news(&app, &mut told).unwrap();
    let changed: Vec<usize> = (0..TAKEOVER.len()).filter(|i| first["scenes"][i]["stamp"] != after["scenes"][i]["stamp"]).collect();
    assert_eq!(changed, [4], "only the edited piece needs a new picture");
}

#[test]
fn a_new_background_or_name_is_news() {
    let mut app = app();
    let mut told = Told::default();
    let first = news(&app, &mut told).unwrap();
    app.run("doc.set_stage", json!({"background": "#ff0000"})).unwrap();
    let after = news(&app, &mut told).unwrap();
    assert!((0..TAKEOVER.len()).all(|i| first["scenes"][i]["stamp"] != after["scenes"][i]["stamp"]), "every scene is drawn on it");
    app.s.path = Some(PathBuf::from("spring.anicraft"));
    let named = news(&app, &mut told).unwrap();
    assert_ne!(named["name"], after["name"]);
    assert_eq!(named["scenes"], after["scenes"], "a name redraws nothing");
}

#[test]
fn picking_a_piece_leaves_the_last_ones_timeline() {
    let mut app = app();
    app.playing = true;
    app.tl_scroll = 40.0;
    serve(&mut app, Request::Select(4)).unwrap_or_else(|e| panic!("{e}"));
    assert!(!app.playing && app.tl_scroll == 0.0);
}

#[test]
fn a_picture_that_is_not_whole_says_so() {
    // Symbols that double at each level: more artwork than one frame draws.
    let mut doc = anicraft_engine::doc::sample::doubling(31);
    (doc.stage.width, doc.stage.height) = (1920, 1442);
    let mut app = App::with_context(&egui::Context::default(), Session::new(doc), Some(PathBuf::from("unused.png")));
    let Err(why) = serve(&mut app, Request::Render { scene: 0, frame: None }) else { panic!("a partial picture is refused") };
    assert_eq!(why, anicraft_engine::left_out::WARNING);
    let Ok(Reply::File { info, .. }) = serve(&mut app, Request::Package { scene: 0, name: "spring".into(), url: String::new() }) else { panic!("packs") };
    assert_eq!(info["notes"], json!([anicraft_engine::left_out::WARNING]));
}

#[test]
fn each_piece_renders_and_packs_as_it_is_delivered() {
    let mut app = app();
    for (i, piece) in TAKEOVER.iter().enumerate().skip(2) {
        let Ok(Reply::Picture { width, height, rgba }) = serve(&mut app, Request::Render { scene: i, frame: None }) else { panic!("{} has a picture", piece.name) };
        assert_eq!((width, height, rgba.len()), (piece.width, piece.height, (piece.width * piece.height * 4) as usize));
        let Ok(Reply::File { name, data, info }) = serve(&mut app, Request::Package { scene: i, name: "spring".into(), url: "https://example.com/".into() }) else { panic!("{} packs", piece.name) };
        assert_eq!(name, format!("spring_{}.{}", piece.tag, if piece.rail.is_some() { "jpg" } else { "zip" }));
        assert!(!data.is_empty() && info["over"] == false, "{name}: {info}");
    }
    assert!(serve(&mut app, Request::Render { scene: 99, frame: None }).is_err());
    assert!(serve(&mut app, Request::Package { scene: 4, name: "spring".into(), url: "javascript:1".into() }).is_err());
}

#[test]
fn artwork_goes_to_its_piece_as_one_step() {
    let mut app = app();
    app.run("draw.rect", json!({"x": 1, "y": 1, "w": 9, "h": 9}));
    let before = app.s.doc.clone();
    let art = [4, 7].map(|i| artwork(&app, &TAKEOVER[i], 90)).into_iter().collect();
    let Ok(Reply::Done(v)) = serve(&mut app, Request::Place(art)) else { panic!("placed") };
    assert_eq!((v["placed"].as_array().unwrap().len(), v["failed"].as_array().unwrap().len()), (2, 0), "{v}");
    assert_eq!(tabs::infos(&app).len(), 1, "the open takeover takes them");
    app.run("edit.undo", json!({}));
    assert!(app.s.doc == before, "one undo takes both back");
    assert!(!std::env::temp_dir().join("728x90.jpg").exists(), "nothing is left beside the document");
    let broken = Artwork { piece: TAKEOVER[4].name.into(), file: "broken.jpg".into(), data: vec![0; 9] };
    let Ok(Reply::Done(v)) = serve(&mut app, Request::Place(vec![broken])) else { panic!("answers") };
    assert_eq!(v["failed"].as_array().unwrap().len(), 1, "{v}");
    assert!(app.status.as_ref().is_some_and(|s| s.error), "the status bar says why");
}

#[test]
fn the_untouched_sample_gives_way_to_the_artwork() {
    let mut app = app();
    let art = vec![artwork(&app, &TAKEOVER[0], 90)];
    match serve(&mut app, Request::Place(art)) {
        Ok(Reply::Done(_)) => {}
        Ok(_) => panic!("unexpected reply"),
        Err(e) => panic!("place failed: {e}"),
    }
    assert_eq!(tabs::infos(&app).len(), 1);
    assert_eq!(app.s.doc.scenes.len(), TAKEOVER.len());
    assert!(app.s.doc.library.is_empty(), "nothing of the sample is left under it");
    assert!(serve(&mut app, Request::Place(vec![Artwork { piece: "Poster".into(), file: "a.jpg".into(), data: vec![] }])).is_err());
}

/// A picture of a piece's size that no scene needs to hold yet.
fn sized_artwork(piece: &TakeoverPiece) -> Artwork {
    let mut doc = anicraft_engine::doc::ads::campaign(&[(piece.width, piece.height)], 30.0);
    doc.stage.background = anicraft_engine::doc::Rgba::hex(0x30_80_c0);
    let (data, _) = ad::still(&doc.scene_movie(0), 0, 400, &LeftOut::default()).unwrap();
    Artwork { piece: piece.name.into(), file: format!("client/{}.jpg", piece.tag), data }
}

fn wanted(name: &str, width: u32, height: u32) -> Wanted {
    Wanted { name: name.into(), width, height }
}

#[test]
fn any_frame_of_a_piece_renders_for_video() {
    let mut app = app();
    let mut told = Told::default();
    assert_eq!(news(&app, &mut told).unwrap()["fps"], 30.0);
    let mut at = |frame: Option<u32>| match serve(&mut app, Request::Render { scene: 3, frame }) {
        Ok(Reply::Picture { width, height, rgba }) => (width, height, rgba),
        _ => panic!("the billboard has a picture at {frame:?}"),
    };
    let (first, crossing, last, past) = (at(Some(0)), at(Some(50)), at(None), at(Some(100_000)));
    assert_eq!((first.0, first.1), (970, 250));
    assert_ne!(first.2, crossing.2, "the light is crossing the button at frame 50");
    assert_eq!(past.2, last.2, "a frame past the end is the last one");
    let (_, _, end) = at(Some(119));
    assert_eq!(end, last.2);
}

#[test]
fn the_other_products_pieces_are_added_named_rendered_and_packed() {
    let mut app = app();
    let before = app.s.doc.clone();
    let mut told = Told::default();
    news(&app, &mut told);
    let ask = vec![wanted("Half Page", 300, 600), wanted("Sponsor Footer", 300, 200), wanted("Sponsor Footer", 300, 100), wanted("Poster", 1, 1), wanted("Medium Rect", 300, 250)];
    let Ok(Reply::Done(v)) = serve(&mut app, Request::EnsurePieces(ask)) else { panic!("answers") };
    assert_eq!((&v["added"], &v["existing"]), (&json!(["Half Page", "Sponsor Footer"]), &json!(["Medium Rect"])));
    let failed: Vec<&str> = v["failed"].as_array().unwrap().iter().map(|f| f["name"].as_str().unwrap()).collect();
    assert_eq!(failed, ["Sponsor Footer", "Poster"], "the wrong size and no such piece: {v}");
    let after = news(&app, &mut told).expect("the page hears of them");
    let pieces: Vec<&str> = after["scenes"].as_array().unwrap().iter().map(|s| s["piece"].as_str().unwrap()).collect();
    assert_eq!(pieces[8..], ["Half Page", "Sponsor Footer"]);
    for (scene, piece) in [(8, &PIECES[8]), (9, &PIECES[12])] {
        let Ok(Reply::Picture { width, height, .. }) = serve(&mut app, Request::Render { scene, frame: None }) else { panic!("{} has a picture", piece.name) };
        assert_eq!((width, height), (piece.width, piece.height));
        let Ok(Reply::File { name, .. }) = serve(&mut app, Request::Package { scene, name: "spring".into(), url: String::new() }) else { panic!("{} packs", piece.name) };
        assert_eq!(name, format!("spring_{}.zip", piece.tag));
        let Ok(Reply::Done(seen)) = serve(&mut app, Request::Inspect(scene)) else { panic!("inspects") };
        assert_eq!((&seen["piece"], &seen["elements"]), (&json!(piece.name), &json!([])));
    }
    let Ok(Reply::Done(again)) = serve(&mut app, Request::EnsurePieces(vec![wanted("Half Page", 300, 600)])) else { panic!("answers") };
    assert_eq!((&again["added"], &again["existing"]), (&json!([]), &json!(["Half Page"])));
    app.run("edit.undo", json!({}));
    assert!(app.s.doc == before, "one undo takes them back");
    assert!(serve(&mut app, Request::Inspect(99)).is_err());
}

#[test]
fn artwork_for_a_piece_the_document_lacks_adds_it_in_the_same_step() {
    let mut app = app();
    app.run("draw.rect", json!({"x": 1, "y": 1, "w": 9, "h": 9}));
    let before = app.s.doc.clone();
    let art = vec![sized_artwork(&PIECES[9]), artwork(&app, &TAKEOVER[4], 90)];
    let Ok(Reply::Done(v)) = serve(&mut app, Request::Place(art)) else { panic!("placed") };
    assert_eq!((v["placed"].as_array().unwrap().len(), v["failed"].as_array().unwrap().len()), (2, 0), "{v}");
    assert_eq!(tabs::infos(&app).len(), 1, "the open takeover takes them");
    assert_eq!(app.s.doc.scenes.len(), TAKEOVER.len() + 1);
    assert_eq!(scene_of(&app.s.doc, &PIECES[9]), Some(8));
    assert!(app.s.doc.scenes[..8].iter().zip(&before.scenes).enumerate().all(|(i, (now, was))| i == 4 || now == was), "the other pieces keep their artwork");
    app.run("edit.undo", json!({}));
    assert!(app.s.doc == before, "one undo takes the piece and the artwork back");
}

#[test]
fn fonts_the_page_adds_are_ready_at_once() {
    let mut app = app();
    let mut faces: Vec<Vec<u8>> = crate::theme::embedded_fonts().iter().map(|f| f.to_vec()).collect();
    if faces.is_empty() {
        faces.extend(egui::FontDefinitions::default().font_data.get("Ubuntu-Light").map(|f| (*f.font).as_ref().to_vec())); // i18n-exempt: a font key
    }
    app.font_families = Some(Vec::new());
    let Ok(Reply::Done(v)) = serve(&mut app, Request::AddFonts(faces)) else { panic!("added") };
    let families: Vec<&str> = v.as_array().unwrap().iter().map(|f| f.as_str().unwrap()).collect();
    assert!(!families.is_empty());
    assert!(families.iter().all(|f| Fonts::get().has_family(f)), "{families:?}");
    assert!(app.font_families.is_none(), "the font lists are made again");
    assert!(serve(&mut app, Request::AddFonts(vec![b"not a font".to_vec()])).is_err());
}

/// Minimal valid TrueType font whose letters are solid boxes `advance` font units wide, carrying
/// OpenType grouping IDs (16/17) so tests prove both grouping stripping and live text redraw.
fn synth_ttf(family: &str, group_family: &str, advance: u16) -> Vec<u8> {
    let be16 = |out: &mut Vec<u8>, v: u16| out.extend(v.to_be_bytes());
    let be32 = |out: &mut Vec<u8>, v: u32| out.extend(v.to_be_bytes());
    let cps: Vec<char> = "AB".chars().collect();
    let n = cps.len() as u16 + 1;
    let right = advance.saturating_sub(40).max(60) as i16;
    let (mut glyf, mut loca) = (Vec::new(), vec![0u32]);
    for g in 0..n {
        let top = if g == 0 { 300i16 } else { 750i16 };
        for v in [1i16, 40, 0, right, top] {
            glyf.extend(v.to_be_bytes());
        }
        be16(&mut glyf, 3);
        be16(&mut glyf, 0);
        glyf.extend([1u8; 4]);
        for v in [40i16, 0, right - 40, 0, 0, top, 0, -top] {
            glyf.extend(v.to_be_bytes());
        }
        while glyf.len() % 4 != 0 {
            glyf.push(0);
        }
        loca.push(glyf.len() as u32);
    }
    let loca: Vec<u8> = loca.iter().flat_map(|o| o.to_be_bytes()).collect();
    let mut head = Vec::new();
    for v in [0x0001_0000u32, 0x0001_0000, 0, 0x5F0F_3CF5] {
        be32(&mut head, v);
    }
    be16(&mut head, 3);
    be16(&mut head, 1000);
    head.extend([0u8; 16]);
    for v in [0i16, 0, right, 750] {
        head.extend(v.to_be_bytes());
    }
    be16(&mut head, 0);
    be16(&mut head, 8);
    for v in [2i16, 1, 0] {
        head.extend(v.to_be_bytes());
    }
    let mut hhea = Vec::new();
    be32(&mut hhea, 0x0001_0000);
    for v in [800i16, -200, 0] {
        hhea.extend(v.to_be_bytes());
    }
    be16(&mut hhea, advance);
    for v in [0i16, 0, right, 1, 0, 0, 0, 0, 0, 0, 0] {
        hhea.extend(v.to_be_bytes());
    }
    be16(&mut hhea, n);
    let mut maxp = Vec::new();
    be32(&mut maxp, 0x0001_0000);
    for v in [n, 4, 1, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0] {
        be16(&mut maxp, v);
    }
    let mut hmtx = Vec::new();
    for _ in 0..n {
        be16(&mut hmtx, advance);
        be16(&mut hmtx, 40);
    }
    let mut cmap = Vec::new();
    for v in [0u16, 1, 3, 10] {
        be16(&mut cmap, v);
    }
    be32(&mut cmap, 12);
    be16(&mut cmap, 12);
    be16(&mut cmap, 0);
    be32(&mut cmap, 16 + 12 * cps.len() as u32);
    be32(&mut cmap, 0);
    be32(&mut cmap, cps.len() as u32);
    for (i, c) in cps.iter().enumerate() {
        for v in [*c as u32, *c as u32, i as u32 + 1] {
            be32(&mut cmap, v);
        }
    }
    let ps = family.replace(' ', "-");
    let names = [(1u16, family), (2, "Regular"), (4, family), (6, ps.as_str()), (16, group_family), (17, "ExtraLight")];
    let (mut name, mut strings) = (Vec::new(), Vec::new());
    be16(&mut name, 0);
    be16(&mut name, names.len() as u16);
    be16(&mut name, 6 + 12 * names.len() as u16);
    for (id, s) in &names {
        let utf16: Vec<u8> = s.encode_utf16().flat_map(u16::to_be_bytes).collect();
        for v in [3u16, 1, 0x0409, *id, utf16.len() as u16, strings.len() as u16] {
            be16(&mut name, v);
        }
        strings.extend(utf16);
    }
    name.extend(strings);
    let mut post = Vec::new();
    be32(&mut post, 0x0003_0000);
    be32(&mut post, 0);
    post.extend((-100i16).to_be_bytes());
    post.extend(50i16.to_be_bytes());
    post.extend([0u8; 20]);
    let tables: [(&[u8; 4], Vec<u8>); 9] = [(b"cmap", cmap), (b"glyf", glyf), (b"head", head), (b"hhea", hhea), (b"hmtx", hmtx), (b"loca", loca), (b"maxp", maxp), (b"name", name), (b"post", post)];
    let mut out = Vec::new();
    be32(&mut out, 0x0001_0000);
    for v in [9u16, 128, 3, 16] {
        be16(&mut out, v);
    }
    let mut offset = 12 + 16 * tables.len() as u32;
    let mut body = Vec::new();
    for (tag, data) in &tables {
        let mut padded = data.clone();
        while padded.len() % 4 != 0 {
            padded.push(0);
        }
        let sum = padded.as_chunks::<4>().0.iter().fold(0u32, |a, w| a.wrapping_add(u32::from_be_bytes(*w)));
        out.extend(*tag);
        be32(&mut out, sum);
        be32(&mut out, offset);
        be32(&mut out, data.len() as u32);
        offset += padded.len() as u32;
        body.extend(padded);
    }
    out.extend(body);
    out
}

#[test]
fn adding_a_font_redraws_existing_text_and_bumps_its_scene_stamp() {
    let mut app = app();
    let family = "Zz Live Upload ExtraLight";
    let still_missing = "Zz Still Missing";
    // Put a two-run text block on Leaderboard (scene 4): run 0 asks for `family` (not yet loaded),
    // run 1 asks for `still_missing`. Its initial outlines come from a narrow fallback.
    serve(&mut app, Request::Select(4)).unwrap_or_else(|e| panic!("{e}"));
    app.run("layer.new", json!({}));
    app.run("text.create", json!({"text": "AB", "x": 20, "y": 10, "size": 40, "color": "#ff0000"}));
    {
        let layer = &mut app.s.doc.timeline_mut(4).layers[0];
        let key = Arc::make_mut(&mut Arc::make_mut(layer).keyframes[0]);
        let el = Arc::make_mut(key.elements.last_mut().unwrap());
        let anicraft_engine::doc::ElementKind::Text(t) = &mut el.kind else { panic!("text") };
        let t = Arc::make_mut(t);
        let mut r0 = t.char_style();
        r0.font = family.into();
        let mut r1 = t.char_style();
        r1.font = still_missing.into();
        let paras = t.paragraph_styles();
        t.set_styles(vec![anicraft_engine::doc::TextRun { chars: 1, style: r0 }, anicraft_engine::doc::TextRun { chars: 1, style: r1 }], paras);
    }
    app.s.mark_saved();
    let mut told = Told::default();
    let before_news = news(&app, &mut told).unwrap();
    let Ok(Reply::Picture { rgba: before_px, .. }) = serve(&mut app, Request::Render { scene: 4, frame: None }) else { panic!("renders before") };
    let Ok(Reply::Done(before_seen)) = serve(&mut app, Request::Inspect(4)) else { panic!("inspects before") };
    let before_el = before_seen["elements"].as_array().unwrap().iter().find(|e| e["text"] == "AB").unwrap();
    assert_eq!(before_el["fontLoaded"], false);

    // Upload a wide synthetic face whose ID 16 would fold it into "Zz Live Upload" unless stripped.
    let font_bytes = synth_ttf(family, "Zz Live Upload", 1200);
    let Ok(Reply::Done(added)) = serve(&mut app, Request::AddFonts(vec![font_bytes])) else { panic!("added") };
    assert_eq!(added, json!([family]), "weight face keeps its distinct family name");
    assert!(!app.s.is_dirty(), "uploading a font does not dirty a clean document");

    let after_news = news(&app, &mut told).expect("studio:change fires after text redraws");
    let changed: Vec<usize> = (0..TAKEOVER.len()).filter(|i| before_news["scenes"][i]["stamp"] != after_news["scenes"][i]["stamp"]).collect();
    assert_eq!(changed, [4], "only the scene with re-laid-out text bumps its stamp");

    let Ok(Reply::Picture { rgba: after_px, .. }) = serve(&mut app, Request::Render { scene: 4, frame: None }) else { panic!("renders after") };
    assert_ne!(before_px, after_px, "rendered pixels change immediately when the uploaded font redraws text");

    let Ok(Reply::Done(after_seen)) = serve(&mut app, Request::Inspect(4)) else { panic!("inspects after") };
    let after_el = after_seen["elements"].as_array().unwrap().iter().find(|e| e["text"] == "AB").unwrap();
    assert_eq!(after_el["fontFamily"], still_missing, "the still-missing run keeps its requested family name");
    assert_eq!(after_el["fontLoaded"], false);
    assert!(after_el["w"].as_f64().unwrap() > before_el["w"].as_f64().unwrap(), "wide 1200-unit box widens the laid-out text");

    // Uploading the second run's font clears FONT_MISSING completely and redraws again.
    let Ok(Reply::Done(added2)) = serve(&mut app, Request::AddFonts(vec![synth_ttf(still_missing, "Zz Still", 1200)])) else { panic!("added second") };
    assert_eq!(added2, json!([still_missing]));
    let Ok(Reply::Done(final_seen)) = serve(&mut app, Request::Inspect(4)) else { panic!("inspects final") };
    let final_el = final_seen["elements"].as_array().unwrap().iter().find(|e| e["text"] == "AB").unwrap();
    assert_eq!(final_el["fontLoaded"], true);
    let Ok(Reply::Picture { rgba: final_px, .. }) = serve(&mut app, Request::Render { scene: 4, frame: None }) else { panic!("renders final") };
    assert_ne!(after_px, final_px);
}

#[test]
fn select_element_switches_scene_and_picks_the_element() {
    let mut app = app();
    let Ok(Reply::Done(seen)) = serve(&mut app, Request::Inspect(3)) else { panic!("inspects billboard") };
    let target = seen["elements"].as_array().unwrap().iter().find(|e| e["kind"] == "text" && e["locked"] == false).unwrap();
    let id: u64 = target["id"].as_str().unwrap().parse().unwrap();
    let Ok(Reply::Done(v)) = serve(&mut app, Request::SelectElement { scene: 3, element: id }) else { panic!("selects element") };
    assert_eq!(app.s.scene, 3);
    assert_eq!(v["selected"], json!([id]));
    assert!(app.s.selection.has_id(anicraft_engine::doc::ElementId(id)));
    assert!(serve(&mut app, Request::SelectElement { scene: 99, element: id }).is_err());
    assert!(serve(&mut app, Request::SelectElement { scene: 3, element: 999_999_999 }).is_err());
}

#[test]
fn multi_run_missing_fonts_stay_distinct_and_survive_undo_redo() {
    let mut app = app();
    let fam_a = "Zz Multi Run A";
    let fam_b = "Zz Multi Run B";
    let fam_c = "Zz Multi Run C";
    serve(&mut app, Request::Select(4)).unwrap_or_else(|e| panic!("{e}"));
    app.run("layer.new", json!({}));
    app.run("text.create", json!({"text": "AAABBBCCC", "x": 20, "y": 10, "size": 36, "color": "#ff0000"}));
    {
        let layer = &mut app.s.doc.timeline_mut(4).layers[0];
        let key = Arc::make_mut(&mut Arc::make_mut(layer).keyframes[0]);
        let el = Arc::make_mut(key.elements.last_mut().unwrap());
        let anicraft_engine::doc::ElementKind::Text(t) = &mut el.kind else { panic!("text") };
        let t = Arc::make_mut(t);
        let mk = |font: &str| {
            let mut st = t.char_style();
            st.font = font.into();
            anicraft_engine::doc::TextRun { chars: 3, style: st }
        };
        let paras = t.paragraph_styles();
        t.set_styles(vec![mk(fam_a), mk(fam_b), mk(fam_c)], paras);
    }
    // Capture a pre-font-load edit in undo history so we can verify undo/redo re-lays out text.
    app.run("draw.rect", json!({"x": 4, "y": 4, "w": 8, "h": 8}));
    let Ok(Reply::Done(before_seen)) = serve(&mut app, Request::Inspect(4)) else { panic!("inspects before") };
    let before_w = before_seen["elements"].as_array().unwrap().iter().find(|e| e["text"] == "AAABBBCCC").unwrap()["w"].as_f64().unwrap();

    // Load only fam_a; adjacent missing runs [fam_b, fam_c] must NOT collapse into [fam_b, fam_b].
    let Ok(Reply::Done(_)) = serve(&mut app, Request::AddFonts(vec![synth_ttf(fam_a, "Zz Multi", 1300)])) else { panic!("added a") };
    let runs_after_a: Vec<(u32, String)> = {
        let layer = &app.s.doc.timeline(4).layers[0];
        let el = layer.keyframes[0].elements.iter().find(|e| matches!(&e.kind, anicraft_engine::doc::ElementKind::Text(t) if t.text == "AAABBBCCC")).unwrap();
        let anicraft_engine::doc::ElementKind::Text(t) = &el.kind else { panic!("text") };
        t.styled_runs().into_iter().map(|r| (r.chars, r.style.font)).collect()
    };
    assert_eq!(runs_after_a, vec![(3, fam_a.into()), (3, fam_b.into()), (3, fam_c.into())], "adjacent missing runs stay distinct by character range");

    let Ok(Reply::Done(after_a_seen)) = serve(&mut app, Request::Inspect(4)) else { panic!("inspects after a") };
    let after_a_w = after_a_seen["elements"].as_array().unwrap().iter().find(|e| e["text"] == "AAABBBCCC").unwrap()["w"].as_f64().unwrap();
    assert!(after_a_w > before_w, "loaded wide font widens text");

    // Undo back to the snapshot taken BEFORE fam_a was loaded: text must still render in fam_a!
    app.run("edit.undo", json!({}));
    let Ok(Reply::Done(after_undo_seen)) = serve(&mut app, Request::Inspect(4)) else { panic!("inspects after undo") };
    let after_undo_w = after_undo_seen["elements"].as_array().unwrap().iter().find(|e| e["text"] == "AAABBBCCC").unwrap()["w"].as_f64().unwrap();
    assert!((after_undo_w - after_a_w).abs() < 1.0, "undo keeps loaded font outlines: {after_undo_w} vs {after_a_w}");

    // Load fam_b while undone, then redo: both fam_a and fam_b apply, and fam_c stays preserved.
    let Ok(Reply::Done(_)) = serve(&mut app, Request::AddFonts(vec![synth_ttf(fam_b, "Zz Multi B", 1300)])) else { panic!("added b") };
    app.run("edit.redo", json!({}));
    let runs_after_redo: Vec<(u32, String)> = {
        let layer = &app.s.doc.timeline(4).layers[0];
        let el = layer.keyframes[0].elements.iter().find(|e| matches!(&e.kind, anicraft_engine::doc::ElementKind::Text(t) if t.text == "AAABBBCCC")).unwrap();
        let anicraft_engine::doc::ElementKind::Text(t) = &el.kind else { panic!("text") };
        t.styled_runs().into_iter().map(|r| (r.chars, r.style.font)).collect()
    };
    assert_eq!(runs_after_redo, vec![(3, fam_a.into()), (3, fam_b.into()), (3, fam_c.into())]);
    let Ok(Reply::Done(after_redo_seen)) = serve(&mut app, Request::Inspect(4)) else { panic!("inspects after redo") };
    let after_redo_w = after_redo_seen["elements"].as_array().unwrap().iter().find(|e| e["text"] == "AAABBBCCC").unwrap()["w"].as_f64().unwrap();
    assert!(after_redo_w > after_a_w, "redo re-lays out with fam_b too: {after_redo_w} vs {after_a_w}");
}

#[test]
fn ensure_pieces_keeps_placeholder_giving_way_until_edited() {
    // Untouched sample -> ensurePieces([Half Page]) -> place([Skin 1280]) must wipe all sample art
    // while keeping the requested Half Page artboard.
    let mut app = app();
    let Ok(Reply::Done(_)) = serve(&mut app, Request::EnsurePieces(vec![wanted("Half Page", 300, 600)])) else { panic!("ensured") };
    assert!(tabs::gives_way(&app), "adding empty artboards to untouched sample still gives way");
    let art = vec![artwork(&app, &TAKEOVER[0], 90)];
    match serve(&mut app, Request::Place(art)) {
        Ok(Reply::Done(_)) => {}
        Ok(_) => panic!("unexpected reply"),
        Err(e) => panic!("place failed: {e}"),
    }
    assert_eq!(app.s.doc.scenes.len(), TAKEOVER.len() + 1, "Half Page artboard is preserved");
    assert_eq!(scene_of(&app.s.doc, &PIECES[8]), Some(8));
    let Ok(Reply::Done(skin0)) = serve(&mut app, Request::Inspect(0)) else { panic!("inspects skin 0") };
    let els0 = skin0["elements"].as_array().unwrap();
    assert_eq!(els0.len(), 1, "only placed artwork sits on Skin 1280, zero sample art: {els0:?}");
    assert_eq!(els0[0]["layer"], anicraft_engine::cmds_takeover::PLACED_LAYER);
    let Ok(Reply::Done(skin1)) = serve(&mut app, Request::Inspect(1)) else { panic!("inspects skin 1") };
    assert!(skin1["elements"].as_array().unwrap().is_empty(), "other skins have zero sample art left");

    // Once the user edits after ensurePieces, place keeps their edits instead of wiping.
    let mut edited = self::app();
    let Ok(Reply::Done(_)) = serve(&mut edited, Request::EnsurePieces(vec![wanted("Half Page", 300, 600)])) else { panic!("ensured") };
    edited.run("draw.rect", json!({"x": 10, "y": 10, "w": 40, "h": 40}));
    assert!(!tabs::gives_way(&edited), "a real edit ends placeholder status");
    let art = vec![artwork(&edited, &TAKEOVER[0], 90)];
    let Ok(Reply::Done(_)) = serve(&mut edited, Request::Place(art)) else { panic!("placed") };
    let Ok(Reply::Done(skin1_kept)) = serve(&mut edited, Request::Inspect(1)) else { panic!("inspects skin 1") };
    assert!(!skin1_kept["elements"].as_array().unwrap().is_empty(), "edited document kept its artwork");
}

#[test]
fn select_element_failure_leaves_editor_state_untouched() {
    let mut app = app();
    crate::start::open(&mut app);
    app.view.fit = false;
    let orig_scene = app.s.scene;
    let orig_frame = app.s.frame;
    let orig_sel = app.s.selection.clone();

    // Missing element id on another scene leaves scene, frame, start screen, fit, and selection intact.
    assert!(serve(&mut app, Request::SelectElement { scene: 3, element: 999_999_999 }).is_err());
    assert_eq!((app.s.scene, app.s.frame, app.view.fit, app.start.is_some()), (orig_scene, orig_frame, false, true));
    assert_eq!(app.s.selection, orig_sel);

    // Locked-layer element on another scene also fails atomically without switching scenes.
    let Ok(Reply::Done(seen)) = serve(&mut app, Request::Inspect(3)) else { panic!("inspects billboard") };
    let locked_el = seen["elements"].as_array().unwrap().iter().find(|e| e["locked"] == true).expect("billboard has a locked layer");
    let locked_id: u64 = locked_el["id"].as_str().unwrap().parse().unwrap();
    assert!(serve(&mut app, Request::SelectElement { scene: 3, element: locked_id }).is_err());
    assert_eq!((app.s.scene, app.s.frame, app.view.fit, app.start.is_some()), (orig_scene, orig_frame, false, true));
    assert_eq!(app.s.selection, orig_sel);
}

#[test]
fn place_into_matching_single_scene_keeps_single_scene() {
    let mut doc = anicraft_engine::doc::Document::default();
    (doc.stage.width, doc.stage.height) = (728, 90);
    let mut app = App::with_context(&egui::Context::default(), Session::new(doc), Some(PathBuf::from("unused.png")));
    app.tabs.keep_first();
    assert!(!app.s.doc.is_campaign());
    let art = vec![sized_artwork(&TAKEOVER[4])];
    let Ok(Reply::Done(v)) = serve(&mut app, Request::Place(art)) else { panic!("placed") };
    assert_eq!(v["placed"].as_array().unwrap().len(), 1);
    assert_eq!(app.s.doc.scenes.len(), 1, "plain matching 728x90 doc stays a single scene");
}

#[test]
fn add_fonts_refuses_while_modal_is_open() {
    let mut app = app();
    app.array_quit_pending = true;
    assert!(app.modal_open());
    assert!(serve(&mut app, Request::AddFonts(vec![synth_ttf("Zz Blocked Modal", "Zz Blocked", 800)])).is_err());
}
