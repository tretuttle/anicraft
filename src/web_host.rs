//! The page's side of [`crate::host`]: `window.trentsStudio`, an object the page around the
//! editor calls, and the `studio:change` event it listens for.
//!
//! * `state()`: the document as last told (`host::news`), or `null` before the editor runs;
//! * `select(scene)`, `render(scene)`, `pack(scene, name, url)`, `place([{piece, name, data}])`:
//!   promises, settled by the editor on its next frames, one request a frame.

use crate::app::App;
use crate::host::{self, Artwork, Reply, Request, Told};
use js_sys::{Array, Function, Object, Promise, Reflect, Uint8Array, Uint8ClampedArray};
use std::cell::RefCell;
use std::collections::VecDeque;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

const OBJECT: &str = "trentsStudio";
const CHANGED: &str = "studio:change";

struct Call {
    request: Request,
    resolve: Function,
    reject: Function,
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

fn call(request: Request) -> Promise {
    let mut request = Some(request);
    let promise = Promise::new(&mut |resolve, reject| {
        if let Some(request) = request.take() {
            CALLS.with(|c| c.borrow_mut().push_back(Call { request, resolve, reject }));
        }
    });
    crate::web::repaint();
    promise
}

/// Puts the object on the page.
pub fn install() {
    let Some(window) = web_sys::window() else { return };
    let api = Object::new();
    let state = Closure::<dyn FnMut() -> JsValue>::new(|| STATE.with(|s| s.borrow().clone()));
    let select = Closure::<dyn FnMut(JsValue) -> Promise>::new(|scene: JsValue| call(Request::Select(index(&scene))));
    let render = Closure::<dyn FnMut(JsValue) -> Promise>::new(|scene: JsValue| call(Request::Render(index(&scene))));
    let pack = Closure::<dyn FnMut(JsValue, JsValue, JsValue) -> Promise>::new(|scene: JsValue, name: JsValue, url: JsValue| call(Request::Package { scene: index(&scene), name: text(&name), url: text(&url) }));
    let place = Closure::<dyn FnMut(Array) -> Promise>::new(|files: Array| {
        let art = files.iter().map(|f| Artwork { piece: text(&get(&f, "piece")), file: text(&get(&f, "name")), data: Uint8Array::new(&get(&f, "data")).to_vec() }).collect();
        call(Request::Place(art))
    });
    for (key, value) in [("state", state.as_ref()), ("select", select.as_ref()), ("render", render.as_ref()), ("pack", pack.as_ref()), ("place", place.as_ref())] {
        set(&api, key, value);
    }
    // They live as long as the page.
    state.forget();
    select.forget();
    render.forget();
    pack.forget();
    place.forget();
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
        let _ = match host::serve(app, c.request) {
            Ok(reply) => c.resolve.call1(&JsValue::NULL, &answer(reply)),
            Err(e) => c.reject.call1(&JsValue::NULL, &js_sys::Error::new(&e)),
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
