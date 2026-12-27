//! Ad ZIPs and static JPEGs (ADR 0148), and campaigns that publish every size (ADR 0147). The
//! packages are read back with the hardened ZIP reader and the JPEG decoder, not with the code
//! that wrote them.

use super::*;
use crate::format;
use anicraft_doc::ads::{TAKEOVER, TAKEOVER_SIZES, campaign};
use anicraft_xfl::zip::Archive;
use craft_image_codecs::decode;
use std::path::Path;

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("anicraft-ad-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

fn new_ad(sizes: &[(u32, u32)]) -> Session {
    let mut s = Session::default();
    run(&mut s, "file.new", json!({"sizes": sizes, "fps": 24.0}));
    s
}

/// A box on the stage, so the picture isn't one flat colour.
fn draw(s: &mut Session) {
    run(s, "draw.rect", json!({"x": 5, "y": 5, "w": 40, "h": 30}));
}

fn text(zip: &[u8], name: &str) -> String {
    String::from_utf8(Archive::open(zip).unwrap().read(name).unwrap().unwrap()).unwrap()
}

/// Width, height and density a JPEG says it has, from its own headers.
fn jpeg_facts(b: &[u8]) -> (u32, u32, u8, (u8, u16, u16)) {
    let be = |i: usize| u16::from_be_bytes([b[i], b[i + 1]]);
    assert_eq!(&b[..4], &[0xff, 0xd8, 0xff, 0xe0], "JFIF first");
    let density = (b[13], be(14), be(16));
    let mut i = 2;
    loop {
        let (marker, len) = (b[i + 1], be(i + 2) as usize);
        if matches!(marker, 0xc0..=0xc2) {
            assert_eq!(b[i + 4], 8, "8 bits a channel");
            return (be(i + 7).into(), be(i + 5).into(), b[i + 9], density);
        }
        i += 2 + len;
    }
}

#[test]
fn an_ad_stops_on_the_last_frame_of_a_whole_loop_inside_its_time() {
    assert_eq!(stop_after(24, 24.0, 0), 0, "no limit: it plays on");
    assert_eq!(stop_after(1, 24.0, 30), 0, "a still never moves");
    for (frames, fps, seconds) in [(24, 24.0, 15), (100, 24.0, 15), (100, 30.0, 30), (360, 12.0, 30)] {
        let steps = stop_after(frames, fps, seconds);
        assert_eq!(steps % frames, frames - 1, "it stands on the last frame");
        let shown = |loops: u32| (loops * frames) as f32 / fps;
        let loops = steps / frames + 1;
        assert!(shown(loops) <= seconds as f32 || loops == 1, "{frames} at {fps}");
        assert!(shown(loops + 1) > seconds as f32, "one more loop would not fit");
    }
    // Longer than its time: it stops where the time is up.
    assert_eq!(stop_after(1000, 24.0, 15), 359);
}

#[test]
fn an_ad_zip_is_a_page_and_its_files_in_the_root() {
    let dir = temp("flat");
    let mut s = new_ad(&[(300, 250)]);
    draw(&mut s);
    let out = dir.join("rect.zip");
    let v = run(&mut s, "file.export_ad_zip", json!({"path": out.display().to_string(), "url": "https://example.com/a?b=1&c=</script>"}));
    let zip = std::fs::read(&out).unwrap();
    assert_eq!(v["bytes"], zip.len());
    assert_eq!((v["width"].as_u64(), v["height"].as_u64(), v["limit_kb"].as_u64(), v["over_limit"].as_bool()), (Some(300), Some(250), Some(150), Some(false)));
    let names: Vec<&str> = v["files"].as_array().unwrap().iter().map(|f| f["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["index.html", "backup_300x250.jpg"]);
    assert!(names.iter().all(|n| !n.contains('/')), "a flat root");
    let page = text(&zip, "index.html");
    assert!(page.contains("<meta name=\"ad.size\" content=\"width=300,height=250\">"));
    assert!(page.contains("var clickTag = \"https://example.com/a?b=1&c=\\u003c/script>\";"), "the address can't end the script");
    assert!(page.contains("window.open(window.clickTag, \"_blank\")"));
    assert!(!page.contains("base64,"), "nothing is embedded");
    let backup = Archive::open(&zip).unwrap().read("backup_300x250.jpg").unwrap().unwrap();
    assert_eq!(jpeg_facts(&backup), (300, 250, 3, (1, 72, 72)));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn each_ad_server_gets_its_own_click_code() {
    let mut s = new_ad(&[(728, 90)]);
    draw(&mut s);
    for (click, has, hasnt) in [
        ("click_tag", "var clickTag = \"\"", "exitapi.js"),
        ("google_ads", "ExitApi.exit()", "clickTag"),
        ("studio", "Enabler.exit(\"Background Exit\")", "clickTag"),
    ] {
        run(&mut s, "publish.settings_set", json!({"format": "ad_zip", "click": click}));
        let p = package(&s.doc.scene_movie(0), "lead", &s.doc.publish.ad_zip).unwrap();
        let page = text(&p.zip, "index.html");
        assert!(page.contains(has) && !page.contains(hasnt), "{click}");
        assert_eq!(p.notes.iter().any(|n| n.contains("click address")), click == "click_tag", "{:?}", p.notes);
    }
    for bad in [json!({"click": "popup"}), json!({"url": "javascript:alert(1)"}), json!({"url": "ftp://x"})] {
        let mut p = bad.clone();
        p["format"] = json!("ad_zip");
        assert!(s.execute("publish.settings_set", &p).is_err(), "{bad}");
    }
}

#[test]
fn an_ads_pictures_are_files_the_page_names() {
    let dir = temp("assets");
    // Noise: an opaque picture that is far smaller as a JPEG.
    let mut x = 7u32;
    let rgba: Vec<u8> = (0..120 * 90)
        .flat_map(|_| {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            [(x >> 24) as u8, (x >> 16) as u8, (x >> 8) as u8, 255]
        })
        .collect();
    let png = dir.join("photo.png");
    std::fs::write(&png, anicraft_render::encode_png(120, 90, &rgba).unwrap()).unwrap();
    let mut s = new_ad(&[(300, 250)]);
    run(&mut s, "file.import", json!({"path": png.display().to_string()}));
    let p = package(&s.doc.scene_movie(0), "photo", &s.doc.publish.ad_zip).unwrap();
    let images: Vec<&Path> = p.files.iter().map(|(n, _)| n.as_path()).filter(|n| n.to_string_lossy().starts_with("image_")).collect();
    assert_eq!(images, [Path::new("image_1.jpg")]);
    assert!(text(&p.zip, "index.html").contains("\"image_1.jpg\""));
    let picture = Archive::open(&p.zip).unwrap().read("image_1.jpg").unwrap().unwrap();
    assert_eq!(&jpeg_facts(&picture).0, &120);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_skin_is_delivered_as_one_still_picture_in_its_budget() {
    let mut s = new_ad(&[(1920, 1442)]);
    draw(&mut s);
    let p = package(&s.doc.scene_movie(0), "my skin!", &s.doc.publish.ad_zip).unwrap();
    assert_eq!(p.files.iter().map(|(n, _)| n.display().to_string()).collect::<Vec<_>>(), ["my_skin__1920x1442.jpg"]);
    assert!(!p.over());
    let jpg = Archive::open(&p.zip).unwrap().read("my_skin__1920x1442.jpg").unwrap().unwrap();
    assert_eq!(jpeg_facts(&jpg), (1920, 1442, 3, (1, 72, 72)));
}

#[test]
fn a_still_takes_the_best_quality_that_fits() {
    let s = Session::new(anicraft_doc::sample::demo());
    let cut = LeftOut::default();
    let (roomy, best) = still(&s.doc, 10, 5000, &cut).unwrap();
    assert_eq!(best, QUALITIES[0]);
    let kb = (roomy.len() / 1024 / 2) as u32;
    let (tight, less) = still(&s.doc, 10, kb, &cut).unwrap();
    assert!(less < best && tight.len() <= kb as usize * 1024, "{} in {kb} KB at {less}", tight.len());
    let picture = decode(&tight).unwrap();
    assert_eq!((picture.width(), picture.height()), (s.doc.stage.width, s.doc.stage.height));
    let err = still(&s.doc, 10, 1, &cut).unwrap_err().to_string();
    assert!(err.contains("1 KB"), "{err}");
}

#[test]
fn an_ad_over_its_limit_says_so() {
    let mut s = new_ad(&[(300, 250)]);
    draw(&mut s);
    run(&mut s, "publish.settings_set", json!({"format": "ad_zip", "limit_kb": 1}));
    let w = weigh(&s.doc, 0, "rect").unwrap();
    assert_eq!(w.limit_kb, 1);
    assert!(w.bytes > 1024);
    let p = package(&s.doc.scene_movie(0), "rect", &s.doc.publish.ad_zip).unwrap();
    assert_eq!(p.zip.len(), w.bytes, "the meter weighs the real package");
    assert!(p.over() && p.notes[0].ends_with("over the 1 KB limit"), "{:?}", p.notes);
}

#[test]
fn a_skin_weighs_what_its_picture_does() {
    // Blank, so a ZIP of it would weigh next to nothing.
    let s = new_ad(&[(1920, 1442)]);
    let w = weigh(&s.doc, 0, "skin").unwrap();
    let (jpg, _) = still(&s.doc, 0, w.limit_kb, &LeftOut::default()).unwrap();
    assert_eq!(w.bytes, jpg.len());
}

#[test]
fn a_campaign_publishes_every_size_in_one_pass() {
    let dir = temp("campaign");
    let mut s = new_ad(&TAKEOVER_SIZES);
    for i in 0..TAKEOVER_SIZES.len() {
        run(&mut s, "scene.select", json!({"scene": i}));
        draw(&mut s);
    }
    run(&mut s, "file.save", json!({"path": dir.join("spring.anicraft").display().to_string()}));
    let v = run(&mut s, "file.publish", json!({}));
    let failed: Vec<&Value> = v["formats"].as_array().unwrap().iter().filter(|f| f["status"] == "failed").collect();
    assert!(failed.is_empty(), "{failed:?}");
    for ads::TakeoverPiece { width: w, height: h, tag, .. } in TAKEOVER {
        let jpg = std::fs::read(dir.join(format!("spring_{tag}.jpg"))).unwrap();
        let facts = jpeg_facts(&jpg);
        assert_eq!((facts.0, facts.1), (w, h));
        assert!(jpg.len() <= ads::still_kb(w, h) as usize * 1024);
        let zip = dir.join(format!("spring_{tag}.zip"));
        assert_eq!(zip.is_file(), (w, h) != (1920, 1442), "the skin is its JPEG");
        if zip.is_file() {
            assert!(text(&std::fs::read(zip).unwrap(), "index.html").contains(&format!("width={w},height={h}")));
        }
    }
    // The editor's own document is untouched, and reads back with every size.
    assert_eq!(s.doc.scenes.len(), TAKEOVER_SIZES.len());
    let mut t = Session::default();
    run(&mut t, "file.open", json!({"path": dir.join("spring.anicraft").display().to_string()}));
    let sizes: Vec<_> = (0..t.doc.scenes.len()).map(|i| t.doc.scene_stage(i)).map(|z| (z.width, z.height)).collect();
    assert_eq!(sizes, TAKEOVER_SIZES);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn two_versions_of_one_size_get_files_of_their_own() {
    let doc = campaign(&[(300, 250), (300, 250), (728, 90)], 24.0);
    let steps = crate::publish::plan(&doc, Some(Path::new("art/spring.anicraft")), Some(&[anicraft_doc::publish::PublishFormat::AdZip])).unwrap();
    let names: Vec<String> = steps.iter().map(|s| s.outputs[0].file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!(names, ["spring_300x250.zip", "spring_300x250_2.zip", "spring_728x90.zip"]);
}

#[test]
fn two_versions_of_one_skin_get_files_of_their_own() {
    let mut doc = campaign(&TAKEOVER_SIZES, 24.0);
    std::sync::Arc::make_mut(&mut doc.scenes[1]).name = TAKEOVER[0].name.into();
    let steps = crate::publish::plan(&doc, Some(Path::new("art/spring.anicraft")), Some(&[anicraft_doc::publish::PublishFormat::Jpeg])).unwrap();
    let names: Vec<String> = steps.iter().take(3).map(|s| s.outputs[0].file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!(names, ["spring_1280.jpg", "spring_1280_2.jpg", "spring_1600.jpg"]);
}

#[test]
fn sizes_share_one_library_and_change_on_their_own() {
    let mut s = new_ad(&[(300, 250), (728, 90)]);
    draw(&mut s);
    run(&mut s, "edit.select_all", json!({}));
    run(&mut s, "modify.convert_to_symbol", json!({"name": "Logo"}));
    let logo = s.doc.library[0].id;
    run(&mut s, "scene.select", json!({"scene": 1}));
    assert_eq!((s.stage().width, s.stage().height), (728, 90));
    assert_eq!(s.doc.scene_movie(1).library[0].id, logo, "the other size has the same library");
    run(&mut s, "scene.new", json!({"name": "Sky", "width": 160, "height": 600}));
    assert_eq!((s.stage().width, s.stage().height), (160, 600));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(s.doc.scenes.len(), 2);
}

#[test]
fn only_a_campaign_needs_a_newer_reader() {
    let plain = Document::default();
    let sized = campaign(&[(300, 250)], 24.0);
    assert!(format::version_for(&plain) < format::FORMAT_VERSION);
    assert_eq!(format::version_for(&sized), format::FORMAT_VERSION);
    let back = format::from_json(&format::to_json(&sized).unwrap()).unwrap();
    assert_eq!((back.scene_stage(0).width, back.scene_stage(0).height), (300, 250));
}

#[test]
fn the_takeover_guides_show_and_hide_on_a_skin_only() {
    let mut s = new_ad(&[(1920, 1442), (970, 250)]);
    let v = run(&mut s, "view.carbon_rail_1440", json!({}));
    assert_eq!(v["on"], true);
    let mut xs: Vec<f32> = s.guides().iter().map(|g| g.at).collect();
    xs.sort_by(f32::total_cmp);
    assert_eq!(xs, [240.0, 425.0, 1495.0, 1680.0]);
    run(&mut s, "view.carbon_header", json!({"on": true}));
    assert!(s.guides().iter().any(|g| g.at == 112.0));
    run(&mut s, "view.carbon_rail_1440", json!({}));
    assert_eq!(s.guides().len(), 1);
    run(&mut s, "scene.select", json!({"scene": 1}));
    assert!(s.execute("view.carbon_header", &json!({})).is_err());
}
