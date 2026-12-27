//! Recovery copies in a browser (ADR 0149): IndexedDB, which holds documents of any size the
//! browser has room for (its local storage stops at about 5 MB for the whole site).
//!
//! IndexedDB answers later, so the editor asks and is told: every request goes through one queue
//! that runs in order, and its answer waits here until the next frame. A copy and its description
//! are written in one transaction: a tab closed in the middle leaves the copy before it whole.

use anicraft_engine::recovery::{Entry, Outcome, RecoveryMeta, WriteStats};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::{IdbDatabase, IdbOpenDbRequest, IdbRequest, IdbTransaction, IdbTransactionMode};

const DATABASE: &str = "anicraft.recovery";
/// The descriptions (JSON text) and the documents (bytes), both by session id.
const META: &str = "meta";
const DOCS: &str = "docs";

/// Where a session's writer finds out how its writes went.
pub type Done = Rc<RefCell<Vec<Outcome>>>;
/// A copy read back: the document's JSON and its description, or `None` when it is gone.
pub type Loaded = (String, Option<(Vec<u8>, RecoveryMeta)>);

enum Op {
    Write { id: String, doc: String, meta: String, tag: u64, serialize_ms: f64, done: Done },
    Remove { id: String },
    Load { id: String },
    List,
}

thread_local! {
    static QUEUE: RefCell<VecDeque<Op>> = const { RefCell::new(VecDeque::new()) };
    static WORKING: Cell<bool> = const { Cell::new(false) };
    static DB: RefCell<Option<IdbDatabase>> = const { RefCell::new(None) };
    static LISTED: RefCell<Option<Vec<Entry>>> = const { RefCell::new(None) };
    static LOADED: RefCell<Vec<Loaded>> = const { RefCell::new(Vec::new()) };
}

/// Whether this browser has a database for the site at all.
pub fn available() -> bool {
    web_sys::window().and_then(|w| w.indexed_db().ok().flatten()).is_some()
}

pub fn write(id: &str, doc: String, meta: String, tag: u64, serialize_ms: f64, done: Done) {
    push(Op::Write { id: id.to_string(), doc, meta, tag, serialize_ms, done });
}

pub fn remove(id: &str) {
    push(Op::Remove { id: id.to_string() });
}

/// Reads a copy; it arrives through [`take_loaded`].
pub fn load(id: &str) {
    push(Op::Load { id: id.to_string() });
}

pub fn take_loaded() -> Option<Loaded> {
    LOADED.with(|l| l.borrow_mut().pop())
}

/// Lists the copies anew; they are in [`listed`] once the browser has answered.
pub fn list() {
    LISTED.with(|l| *l.borrow_mut() = None);
    push(Op::List);
}

pub fn listed() -> Option<Vec<Entry>> {
    LISTED.with(|l| l.borrow().clone())
}

fn push(op: Op) {
    QUEUE.with(|q| q.borrow_mut().push_back(op));
    if !WORKING.with(|w| w.replace(true)) {
        wasm_bindgen_futures::spawn_local(async {
            while let Some(op) = QUEUE.with(|q| q.borrow_mut().pop_front()) {
                run(op).await;
                crate::web::repaint();
            }
            WORKING.with(|w| w.set(false));
        });
    }
}

async fn run(op: Op) {
    match op {
        Op::Write { id, doc, meta, tag, serialize_ms, done } => {
            let t = web_time::Instant::now();
            let bytes = doc.len() as u64;
            let outcome = match put(&id, &doc, &meta).await {
                Ok(()) => Outcome::Written { tag, stats: WriteStats { bytes, serialize_ms, write_ms: t.elapsed().as_secs_f64() * 1000.0 } },
                Err(e) => Outcome::Failed { tag, error: why(&e) },
            };
            done.borrow_mut().push(outcome);
        }
        Op::Remove { id } => log(delete(&id).await),
        Op::Load { id } => {
            let found = get(&id).await.unwrap_or_else(|e| {
                log(Err(e));
                None
            });
            LOADED.with(|l| l.borrow_mut().push((id, found)));
        }
        Op::List => {
            let found = entries().await.unwrap_or_else(|e| {
                log(Err(e));
                Vec::new()
            });
            LISTED.with(|l| *l.borrow_mut() = Some(found));
        }
    }
}

fn log(r: Result<(), JsValue>) {
    if let Err(e) = r {
        web_sys::console::warn_2(&JsValue::from_str("recovery copies:"), &e); // i18n-exempt: console
    }
}

/// Why a write failed, for the status bar.
fn why(e: &JsValue) -> String {
    let name = e.dyn_ref::<web_sys::DomException>().map(web_sys::DomException::name).unwrap_or_default();
    if name == "QuotaExceededError" { // i18n-exempt: a DOM error name
        return tr!("the browser has no more room for this site").to_string();
    }
    tr!("the browser could not keep the copy").to_string()
}

// ----- the database -----------------------------------------------------------------------------

/// A promise that settles when `target` fires `ok` (resolved) or one of `bad` (rejected with
/// what `error` says then).
fn settled(ok: impl FnOnce(&js_sys::Function), bad: impl FnOnce(&js_sys::Function), error: impl Fn() -> JsValue + 'static) -> JsFuture {
    let mut ok = Some(ok);
    let mut bad = Some(bad);
    let mut error = Some(error);
    JsFuture::from(js_sys::Promise::new(&mut |resolve, reject| {
        if let (Some(ok), Some(bad), Some(error)) = (ok.take(), bad.take(), error.take()) {
            ok(Closure::once_into_js(move || drop(resolve.call0(&JsValue::NULL))).unchecked_ref());
            // Not `once`: a transaction can report an error and then its abort.
            let failed = Closure::<dyn FnMut()>::new(move || drop(reject.call1(&JsValue::NULL, &error())));
            bad(failed.as_ref().unchecked_ref());
            failed.forget();
        }
    }))
}

/// The request's result. It listens from now on, not from when it is first awaited.
fn answer(r: &IdbRequest) -> impl Future<Output = Result<JsValue, JsValue>> + use<> {
    let (a, b, c, r) = (r.clone(), r.clone(), r.clone(), r.clone());
    let heard = settled(move |f| a.set_onsuccess(Some(f)), move |f| b.set_onerror(Some(f)), move || c.error().ok().flatten().map_or(JsValue::NULL, Into::into));
    async move {
        heard.await?;
        r.result()
    }
}

/// Done when everything asked of `t` is kept (or nothing of it is). It listens from now on.
fn finished(t: &IdbTransaction) -> impl Future<Output = Result<(), JsValue>> + use<> {
    let (a, b, c) = (t.clone(), t.clone(), t.clone());
    let heard = settled(
        move |f| a.set_oncomplete(Some(f)),
        move |f| {
            b.set_onabort(Some(f));
            b.set_onerror(Some(f));
        },
        move || c.error().map_or(JsValue::NULL, Into::into),
    );
    async move { heard.await.map(|_| ()) }
}

async fn database() -> Result<IdbDatabase, JsValue> {
    if let Some(db) = DB.with(|d| d.borrow().clone()) {
        return Ok(db);
    }
    let factory = web_sys::window().and_then(|w| w.indexed_db().ok().flatten()).ok_or(JsValue::NULL)?;
    let open: IdbOpenDbRequest = factory.open_with_u32(DATABASE, 1)?;
    let new = open.clone();
    let upgrade = Closure::once_into_js(move || {
        if let Some(db) = new.result().ok().and_then(|r| r.dyn_into::<IdbDatabase>().ok()) {
            for store in [META, DOCS] {
                log(db.create_object_store(store).map(|_| ()));
            }
        }
    });
    open.set_onupgradeneeded(Some(upgrade.unchecked_ref()));
    let db = answer(&open).await?.dyn_into::<IdbDatabase>()?;
    // The browser can close it (the site's data cleared): the next request opens it again.
    let closed = Closure::once_into_js(|| DB.with(|d| *d.borrow_mut() = None));
    db.set_onclose(Some(closed.unchecked_ref()));
    DB.with(|d| *d.borrow_mut() = Some(db.clone()));
    Ok(db)
}

async fn begin(mode: IdbTransactionMode) -> Result<IdbTransaction, JsValue> {
    let stores = js_sys::Array::of2(&META.into(), &DOCS.into());
    database().await?.transaction_with_str_sequence_and_mode(&stores, mode)
}

async fn put(id: &str, doc: &str, meta: &str) -> Result<(), JsValue> {
    let t = begin(IdbTransactionMode::Readwrite).await?;
    let done = finished(&t);
    t.object_store(DOCS)?.put_with_key(&js_sys::Uint8Array::from(doc.as_bytes()), &id.into())?;
    t.object_store(META)?.put_with_key(&meta.into(), &id.into())?;
    done.await
}

async fn delete(id: &str) -> Result<(), JsValue> {
    let t = begin(IdbTransactionMode::Readwrite).await?;
    let done = finished(&t);
    t.object_store(META)?.delete(&id.into())?;
    t.object_store(DOCS)?.delete(&id.into())?;
    done.await
}

fn described(meta: &JsValue) -> Option<RecoveryMeta> {
    serde_json::from_str(&meta.as_string()?).ok()
}

async fn get(id: &str) -> Result<Option<(Vec<u8>, RecoveryMeta)>, JsValue> {
    let t = begin(IdbTransactionMode::Readonly).await?;
    // Both are asked for at once: a transaction ends when it has nothing left to do.
    let (meta, doc) = (t.object_store(META)?.get(&id.into())?, t.object_store(DOCS)?.get(&id.into())?);
    let (meta, doc) = (answer(&meta), answer(&doc));
    let (meta, doc) = (meta.await?, doc.await?);
    Ok(described(&meta).zip(doc.dyn_ref::<js_sys::Uint8Array>().map(js_sys::Uint8Array::to_vec)).map(|(m, d)| (d, m)))
}

async fn entries() -> Result<Vec<Entry>, JsValue> {
    let t = begin(IdbTransactionMode::Readonly).await?;
    let store = t.object_store(META)?;
    let (ids, metas) = (store.get_all_keys()?, store.get_all()?);
    let (ids, metas) = (answer(&ids), answer(&metas));
    let (ids, metas) = (js_sys::Array::from(&ids.await?), js_sys::Array::from(&metas.await?));
    Ok(ids
        .iter()
        .zip(metas.iter())
        .filter_map(|(id, meta)| Some(Entry { session: id.as_string().filter(|id| anicraft_engine::recovery::valid_id(id))?, document: PathBuf::new(), meta: described(&meta)?, bytes: 0 }))
        .collect())
}
