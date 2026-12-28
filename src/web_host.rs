//! The page's side of [`crate::host`]: `window.trentsStudio`, an object the page around the
//! editor calls, and the `studio:change` event it listens for.
//!
//! * `state()`: the document as last told (`host::news`), or `null` before the editor runs;
//! * `select(scene)`, `selectElement(scene, elementId)`, `render(scene)`,
//!   `renderFrame(scene, frame)`, `pack(scene, name, url)`, `place([{piece, name, data}])`,
//!   `inspect(scene)`, `ensurePieces([{name, width, height}])`, `addFonts([bytes])`: promises,
//!   settled by the editor on its next frames, one request a frame.

use crate::app::App;
use crate::host::{self, Artwork, Reply, Request, Told, Wanted};
use js_sys::{Array, Function, Object, Promise, Reflect, Uint8Array, Uint8ClampedArray};
use std::cell::RefCell;
use std::collections::VecDeque;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

const OBJECT: &str = "trentsStudio";
const CHANGED: &str = "studio:change";

struct Call {
    request: Request,
    /// The promise's resolve and reject, when the page waits on one.
    answer: Option<(Function, Function)>,
}

thread_local! {
    static CALLS: RefCell<VecDeque<Call>> = const { RefCell::new(VecDeque::new()) };
    static TOLD: RefCell<Told> = RefCell::new(Told::default());
    static STATE: RefCell<JsValue> = const { RefCell::new(JsValue::NULL) };
}

fn set(target: &Object, key: &str, value: &JsValue) {
    let _ = Reflect::set(target, &JsValue::from_str(key), value);
}

fn get(source: &JsValue, key: &str) -> JsValue {
    Reflect::get(source, &JsValue::from_str(key)).unwrap_or(JsValue::UNDEFINED)
}

fn text(v: &JsValue) -> String {
    v.as_string().unwrap_or_default()
}

/// A scene's index as the page gives it; one no document has when it isn't a number.
fn index(v: &JsValue) -> usize {
    v.as_f64().filter(|n| *n >= 0.0 && *n < 1e6).map_or(usize::MAX, |n| n as usize)
}

/// An element id as the page gives it (string from `inspect` or integer); 0 when invalid.
fn element_id(v: &JsValue) -> u64 {
    if let Some(s) = v.as_string() {
        s.trim().parse::<u64>().unwrap_or(0)
    } else {
        v.as_f64().filter(|n| n.is_finite() && n.fract() == 0.0 && (1.0..=9_007_199_254_740_991.0).contains(n)).map_or(0, |n| n as u64)
    }
}

/// A frame as the page gives it, counted from 0; the first when it isn't a number.
fn frame_of(v: &JsValue) -> u32 {
    v.as_f64().filter(|n| n.is_finite()).map_or(0, |n| n.clamp(0.0, f64::from(u32::MAX)) as u32)
}

/// A size as the page gives it; 0, which no piece has, when it isn't a whole number of pixels.
fn pixels(v: &JsValue) -> u32 {
    v.as_f64().filter(|n| n.fract() == 0.0 && (1.0..=100_000.0).contains(n)).map_or(0, |n| n as u32)
}

/// The bytes of a typed array or an array buffer the page passes; none for anything else.
pub(crate) fn bytes(v: &JsValue) -> Vec<u8> {
    if v.is_instance_of::<Uint8Array>() || v.is_instance_of::<js_sys::ArrayBuffer>() {
        Uint8Array::new(v).to_vec()
    } else {
        Vec::new()
    }
}

/// The elements of a JS array the page passes; empty for anything else.
fn list(v: &JsValue) -> Vec<JsValue> {
    if Array::is_array(v) { Array::from(v).iter().collect() } else { Vec::new() }
}

fn call(request: Request) -> Promise {
    let mut request = Some(request);
    let promise = Promise::new(&mut |resolve, reject| {
        if let Some(request) = request.take() {
            CALLS.with(|c| c.borrow_mut().push_back(Call { request, answer: Some((resolve, reject)) }));
        }
    });
    crate::web::repaint();
    promise
}

/// Fonts the page handed over too late for the start, added on the next frame.
pub fn add_fonts_later(files: Vec<Vec<u8>>) {
    CALLS.with(|c| c.borrow_mut().push_back(Call { request: Request::AddFonts(files), answer: None }));
    crate::web::repaint();
}

/// Puts the object on the page.
pub fn install() {
    let Some(window) = web_sys::window() else { return };
    let api = Object::new();
    let state = Closure::<dyn FnMut() -> JsValue>::new(|| STATE.with(|s| s.borrow().clone()));
    let select = Closure::<dyn FnMut(JsValue) -> Promise>::new(|scene: JsValue| call(Request::Select(index(&scene))));
    let select_element = Closure::<dyn FnMut(JsValue, JsValue) -> Promise>::new(|scene: JsValue, element: JsValue| call(Request::SelectElement { scene: index(&scene), element: element_id(&element) }));
    let render = Closure::<dyn FnMut(JsValue) -> Promise>::new(|scene: JsValue| call(Request::Render { scene: index(&scene), frame: None }));
    let render_frame = Closure::<dyn FnMut(JsValue, JsValue) -> Promise>::new(|scene: JsValue, frame: JsValue| call(Request::Render { scene: index(&scene), frame: Some(frame_of(&frame)) }));
    let pack = Closure::<dyn FnMut(JsValue, JsValue, JsValue) -> Promise>::new(|scene: JsValue, name: JsValue, url: JsValue| call(Request::Package { scene: index(&scene), name: text(&name), url: text(&url) }));
    let place = Closure::<dyn FnMut(JsValue) -> Promise>::new(|files: JsValue| {
        let art = list(&files).into_iter().map(|f| Artwork { piece: text(&get(&f, "piece")), file: text(&get(&f, "name")), data: bytes(&get(&f, "data")) }).collect();
        call(Request::Place(art))
    });
    let inspect = Closure::<dyn FnMut(JsValue) -> Promise>::new(|scene: JsValue| call(Request::Inspect(index(&scene))));
    let ensure = Closure::<dyn FnMut(JsValue) -> Promise>::new(|pieces: JsValue| {
        let wanted = list(&pieces).into_iter().map(|p| Wanted { name: text(&get(&p, "name")), width: pixels(&get(&p, "width")), height: pixels(&get(&p, "height")) }).collect();
        call(Request::EnsurePieces(wanted))
    });
    let fonts = Closure::<dyn FnMut(JsValue) -> Promise>::new(|files: JsValue| call(Request::AddFonts(list(&files).into_iter().map(|f| bytes(&f)).collect())));
    let methods = [
        ("state", state.as_ref()),
        ("select", select.as_ref()),
        ("selectElement", select_element.as_ref()),
        ("render", render.as_ref()),
        ("renderFrame", render_frame.as_ref()),
        ("pack", pack.as_ref()),
        ("place", place.as_ref()),
        ("inspect", inspect.as_ref()),
        ("ensurePieces", ensure.as_ref()),
        ("addFonts", fonts.as_ref()),
    ];
    for (key, value) in methods {
        set(&api, key, value);
    }
    // They live as long as the page.
    state.forget();
    select.forget();
    select_element.forget();
    render.forget();
    render_frame.forget();
    pack.forget();
    place.forget();
    inspect.forget();
    ensure.forget();
    fonts.forget();
    set(&window, OBJECT, &api);
}

fn json(v: &serde_json::Value) -> JsValue {
    js_sys::JSON::parse(&v.to_string()).unwrap_or(JsValue::NULL)
}

fn answer(reply: Reply) -> JsValue {
    let out = Object::new();
    match reply {
        Reply::Done(v) => return json(&v),
        Reply::Picture { width, height, rgba } => {
            set(&out, "width", &width.into());
            set(&out, "height", &height.into());
            set(&out, "data", &Uint8ClampedArray::from(rgba.as_slice()));
        }
        Reply::File { name, data, info } => {
            set(&out, "name", &JsValue::from_str(&name));
            set(&out, "data", &Uint8Array::from(data.as_slice()));
            set(&out, "info", &json(&info));
        }
    }
    out.into()
}

/// Serves the oldest request, and tells the page when the document it shows changed.
pub fn frame(app: &mut App) {
    if let Some(c) = CALLS.with(|c| c.borrow_mut().pop_front()) {
        let served = host::serve(app, c.request);
        let _ = match (served, c.answer) {
            (Ok(reply), Some((resolve, _))) => resolve.call1(&JsValue::NULL, &answer(reply)),
            (Err(e), Some((_, reject))) => reject.call1(&JsValue::NULL, &js_sys::Error::new(&e)),
            (_, None) => Ok(JsValue::UNDEFINED),
        };
        if CALLS.with(|c| !c.borrow().is_empty()) {
            crate::web::repaint();
        }
    }
    let Some(news) = TOLD.with(|t| host::news(app, &mut t.borrow_mut())) else { return };
    STATE.with(|s| *s.borrow_mut() = json(&news));
    if let Some(window) = web_sys::window()
        && let Ok(event) = web_sys::Event::new(CHANGED)
    {
        let _ = window.unchecked_ref::<web_sys::EventTarget>().dispatch_event(&event);
    }
}
