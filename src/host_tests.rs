//! The page's requests against a whole editor: they answer for the document that is open, and
//! artwork placed from outside undoes as one step.

use super::*;
use anicraft_engine::Session;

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
fn each_piece_renders_and_packs_as_it_is_delivered() {
    let mut app = app();
    for (i, piece) in TAKEOVER.iter().enumerate().skip(2) {
        let Ok(Reply::Picture { width, height, rgba }) = serve(&mut app, Request::Render(i)) else { panic!("{} has a picture", piece.name) };
        assert_eq!((width, height, rgba.len()), (piece.width, piece.height, (piece.width * piece.height * 4) as usize));
        let Ok(Reply::File { name, data, info }) = serve(&mut app, Request::Package { scene: i, name: "spring".into(), url: "https://example.com/".into() }) else { panic!("{} packs", piece.name) };
        assert_eq!(name, format!("spring_{}.{}", piece.tag, if piece.rail.is_some() { "jpg" } else { "zip" }));
        assert!(!data.is_empty() && info["over"] == false, "{name}: {info}");
    }
    assert!(serve(&mut app, Request::Render(99)).is_err());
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
}

#[test]
fn the_untouched_sample_gives_way_to_the_artwork() {
    let mut app = app();
    let art = vec![artwork(&app, &TAKEOVER[0], 90)];
    let Ok(Reply::Done(_)) = serve(&mut app, Request::Place(art)) else { panic!("placed") };
    assert_eq!(tabs::infos(&app).len(), 1);
    assert_eq!(app.s.doc.scenes.len(), TAKEOVER.len());
    assert!(app.s.doc.library.is_empty(), "nothing of the sample is left under it");
    assert!(serve(&mut app, Request::Place(vec![Artwork { piece: "Poster".into(), file: "a.jpg".into(), data: vec![] }])).is_err());
}
