# Troubleshooting and FAQ

When something doesn't work the way you expect, start here. The first half covers practical
problems and their fixes; the second half answers the questions people ask most.

On macOS, press ⌘ where this guide says Ctrl, and ⌥ where it says Alt.

## The stage is slow

Large scenes take longer to draw. If dragging feels heavy, choose **View › Stage Rendering ›
Background**, which never makes the window wait. **Auto** is the best balance for most work.

## Fonts look different or are missing

* **Fonts on your computer** can't be seen from a web page, so text uses the built-in faces.
* **Text in your animation** is stored in the document as outlines, so it looks the same
  everywhere.
* **Animate files** that use another font open with a close substitute, and the import report
  names the missing family. See [Opening Animate files](opening-animate-files.md).

## Video

Video export and video import need a desktop program. Export an animated GIF, animated PNG or
WebP, a PNG sequence or an HTML page instead. See
[Exporting and Publish](exporting-and-publish.md).

## The tab closed unexpectedly

Your unsaved work is probably safe. trents ads keeps a recovery copy in the background (every
minute or every 25 changes by default, see **Preferences › Files › Autosave**).

1. Open the studio again. The **Recover unsaved work** window lists what was left behind.
2. **Restore** opens a copy as unsaved work. Save puts it back where it was (if the file was saved
   after the copy, trents ads asks for a new name instead, so nothing is overwritten).
3. **Discard…** deletes a copy for good, after a second click.
4. **Later** keeps the copies. **File › Recover Autosaved Documents…** brings the window back.

Recovery copies never replace your own files, and they go away when you save or close normally.
If the status bar ever says "Autosave failed", save your work by hand; trents ads keeps trying.

## Where your settings and recovery copies live

Preferences, shortcuts, recent files and recovery copies live in the browser's storage for this
site, on this computer. Clearing the site's data removes them, so save documents you want to keep.

## Limits in the browser

| Not available | What to do |
|---|---|
| Video export | Export a GIF, animated PNG or WebP, a PNG sequence or an HTML page. |
| Installing plug-ins and saving your own templates | Use the built-in templates, or save a document and open it again. |
| Fonts on your computer | Text uses the built-in faces. |
| XFL folders | Open the `.fla` instead. |

Saving and exporting download the file, usually to your Downloads folder. A PNG or SVG
sequence of several frames downloads as one ZIP. F5 inserts a frame; to reload the page use the
browser's button. Ctrl+N and Ctrl+W belong to the browser: use File › New and File › Close.

## FAQ

### Where is my work stored?

In your browser, on your computer. Nothing is uploaded.

### Is it affiliated with Adobe?

No. It is not affiliated with, sponsored by or endorsed by Adobe. It opens Animate documents, but
none of Adobe's code or assets are in it.

### Where are the licences?

**Help › Licenses & Notices** shows them, including those of the fonts and icons. The animations
you make are yours.

### Can it open my `.fla` files?

Yes: `.fla`, `.xfl` and XFL folders, with layers, keyframes, classic and shape tweens, symbols,
bitmaps, text, sounds, masks, filters and more. Anything that doesn't come across is listed in
a report after opening. Motion tweens from Animate files are not imported. See
[Opening Animate files](opening-animate-files.md).

### Can it save back to `.fla`?

No. trents ads saves its own `.anicraft` format. An opened Animate file keeps its name, marked
as imported, but saving always asks for a new `.anicraft` name, so it never overwrites the
original.

### Can it export SWF?

No. trents ads doesn't export SWF, and browsers no longer play it anyway. For the web, use **File › Export › Export HTML Canvas…**, which plays your movie, buttons and
scripts in any browser. trents ads also exports video (with ffmpeg), animated GIF, animated PNG and
WebP, Lottie, sprite sheets, SVG and PNG frames and sequences, and audio as WAV.

### Does ActionScript work?

Partly. Frame scripts in ActionScript 3.0 that control the timeline (stop, play, go to a frame or
label), respond to mouse and keyboard events, and use simple logic run in Test Movie and the HTML
canvas export. Scripts that use more than that are kept with the document but don't run, and the
Actions panel says why. See [Interactivity](interactivity.md).

### Can I open several documents at once?

Yes. Each open document has a tab below the menu bar, and you can copy artwork from one and
paste it into another. See [Document tabs](workspace.md#document-tabs).

### Is the interface available in my language?

The interface is in English.
