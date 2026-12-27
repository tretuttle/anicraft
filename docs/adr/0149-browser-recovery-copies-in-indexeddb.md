# ADR 0149: Browser recovery copies live in IndexedDB

* Status: accepted (2026-12-27), in the trents ads fork
* Relates to: ADR 0015 (autosave), ADR 0036 (the web build), ADR 0137 (the browser check)

## Context

The web editor kept its recovery copies in local storage: about 5 MB for the whole site. One photo
in a document was enough to turn autosave off.

## Decision

* `src/web_store.rs` keeps copies in an IndexedDB database, `anicraft.recovery`: descriptions in
  one store, documents in another, by session id. Both are written in one transaction, so a tab
  closed during a write leaves the copy before it.
* IndexedDB answers later. Requests go through one queue, in order, and answers wait for the next
  frame: `BrowserSaver::poll` for writes (as on the desktop, where a thread writes), `scan` for the
  list, and `take_loaded` for a copy being restored.
* A copy counts as written when its transaction completes, not when it is asked for.
* Preferences and recent pictures stay in local storage: they are small, and are needed before the
  first frame.

## Not chosen

* The origin private file system: it needs a worker for synchronous writes, and gives nothing here
  that IndexedDB doesn't.
* Moving old local-storage copies over: this fork's site never had any.
