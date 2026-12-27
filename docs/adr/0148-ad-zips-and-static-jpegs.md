# ADR 0148: Ad ZIPs and static JPEGs

* Status: accepted (2026-12-27), in the trents ads fork
* Relates to: ADR 0028 (HTML canvas), ADR 0060 (Publish), ADR 0147

## Context

The HTML canvas export is one page with everything inside it. An ad server wants a ZIP with the
page and its files in the root, a declared size, its own click code, and a weight under a limit.

## Decision

* **`file.export_ad_zip`** packs the same player and data as the HTML canvas (`html::to_ad` beside
  `html::to_html`, which is unchanged). Images and sounds are files next to `index.html`; an opaque
  image becomes a JPEG when that is smaller.
* **The page declares `ad.size`** and holds one button over the whole stage. The button runs the
  chosen click code: `window.open(window.clickTag, "_blank")`, `ExitApi.exit()` or
  `Enabler.exit("Background Exit")`. The last two load Google's own script, as Google requires;
  nothing else in the package is loaded from another site. A click address is http or https.
* **Ads stop.** The page plays whole loops and stands on the last frame inside 30 seconds (15, or
  never, by choice).
* **`file.export_jpeg`** writes baseline RGB at 72 DPI, at the best of fourteen qualities that fits
  the budget, or says it can't. The backup picture in a ZIP is made the same way.
* **A page skin is a still**: its ad ZIP holds one JPEG, and Publish skips that ZIP when Static JPEG
  makes the picture anyway.
* **The weight meter weighs the real package.** Publish Settings packs each size once the document
  has been still for 0.4 seconds, one size per frame. An estimate would be wrong exactly near the
  limit, where it matters.

## Not shipped: MP4 in the browser

WebCodecs could encode H.264 without ffmpeg. It is left out. Open Chromium builds, the ones our
checks run in, have no H.264 encoder, so the export could not be verified; support differs by
browser and by computer; and an MP4 also needs a muxer the tree doesn't have. Video stays with the
desktop app and ffmpeg. In a browser the item is dimmed and says why.
