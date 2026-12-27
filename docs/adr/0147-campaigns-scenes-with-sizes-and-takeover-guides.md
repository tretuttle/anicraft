# ADR 0147: Campaigns: scenes with a stage size each, and the takeover guides

* Status: accepted (2026-12-27), in the trents ads fork
* Relates to: ADR 0028 (HTML canvas), ADR 0060 (Publish), ADR 0076 (guides), ADR 0148

## Context

A display campaign is one idea in many sizes: a takeover needs a 1920 × 1442 skin, 970 × 250,
728 × 90, 300 × 250, 640 × 100 and 320 × 50. AniCraft has one stage size per document, so a
campaign was six files, each with its own copy of the logo.

## Decision

* **A scene may have a stage size** (`Scene.size`). A document with any such scene is a campaign.
  Every scene uses the document's one Library, so changing a symbol changes every size. The frame
  rate and background stay the document's.
* **`Document::scene_movie(i)`** is one size as a document of its own. Exporters, the ad packer and
  Test Movie are given that and know nothing of campaigns. In the editor, `Session::stage()` is the
  size being edited.
* **Export runs on the current size; Publish runs each format once per size** and names the files
  by it (`{size}`, or `_970x250` added at the end). A second scene of one size gets `_2`.
* **The sizes, their limits and the page's lines are one table**, `anicraft_doc::ads`, with the
  numbers of the ads.trents.tech takeover specification. The start screen, the packer and the
  guides read it.
* **View › Takeover Guides** adds ordinary guides to a skin: the bottom of the page's header
  (page y 192, skin y 112), the 1064 px column, and the 105, 185 and 265 px rails of 1280, 1440 and
  1600 px windows. They save, snap and hide as guides do; there is no second overlay.
* **File version 7** is written for campaigns only, so an older build refuses one with a message
  instead of showing every scene at one size. Any other document opens where it did before.

## Not chosen

* Artboards on one canvas: the timeline, camera and player work per scene already.
* Resizing one master to every size by rule: ad layouts differ too much; shared symbols do the
  part that repeats.
