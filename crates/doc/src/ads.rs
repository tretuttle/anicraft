//! Ad sizes, what each may weigh, and the lines of the Carbon takeover page (ADR 0147).
//!
//! The numbers are the trents ads takeover specification's: the start screen's presets, the ad
//! ZIP's weight limits, the static JPEG budgets and the takeover guides all read this one table.

use crate::{Document, Guide, GuideAxis, Layer, LayerId, Scene, StageSize};
use std::sync::Arc;

/// How a size is delivered: an animated HTML5 package, or one still JPEG (a page skin).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    Html5,
    Still,
}

/// A standard ad size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdSize {
    /// The English name (translated where it is drawn).
    pub name: &'static str,
    pub width: u32,
    pub height: u32,
    pub delivery: Delivery,
    /// Most an ad of this size may weigh, in KB (1024 bytes).
    pub limit_kb: u32,
    /// What its static JPEG is made to fit, in KB.
    pub still_kb: u32,
}

const fn ad(name: &'static str, width: u32, height: u32, delivery: Delivery, limit_kb: u32, still_kb: u32) -> AdSize {
    AdSize { name, width, height, delivery, limit_kb, still_kb }
}

/// Every size, in the order they are offered.
pub const AD_SIZES: [AdSize; 12] = [
    ad("Billboard", 970, 250, Delivery::Html5, 200, 95),
    ad("Medium Rectangle", 300, 250, Delivery::Html5, 150, 150),
    ad("Leaderboard", 728, 90, Delivery::Html5, 150, 150),
    ad("Mobile Leaderboard 2x", 640, 100, Delivery::Html5, 150, 150),
    ad("Mobile Leaderboard 1x", 320, 50, Delivery::Html5, 150, 45),
    ad("Wide Skyscraper", 160, 600, Delivery::Html5, 150, 150),
    ad("Half Page", 300, 600, Delivery::Html5, 150, 150),
    ad("Mobile Billboard", 860, 310, Delivery::Html5, 150, 150),
    ad("Sponsor Header", 980, 100, Delivery::Html5, 150, 150),
    ad("Bracket Header", 630, 100, Delivery::Html5, 150, 150),
    ad("Sponsor Footer", 300, 200, Delivery::Html5, 150, 150),
    ad("Carbon Takeover Skin", 1920, 1442, Delivery::Still, 1000, 480),
];

/// One piece of a campaign the station page shows: a scene of its document and a file of its
/// delivery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TakeoverPiece {
    /// The English name of its scene.
    pub name: &'static str,
    pub width: u32,
    pub height: u32,
    /// A skin's safe rails: those of the window width it is made for.
    pub rail: Option<CarbonGuide>,
    /// What tells its file from the others.
    pub tag: &'static str,
}

const fn piece(name: &'static str, width: u32, height: u32, rail: Option<CarbonGuide>, tag: &'static str) -> TakeoverPiece {
    TakeoverPiece { name, width, height, rail, tag }
}

/// Every piece the station page shows, across the products it sells: a takeover's eight first,
/// in its scene order, then those of the high impact, content sponsorship and run of site
/// products. The names and sizes are the trents ads specification's slots.
pub const PIECES: [TakeoverPiece; 13] = [
    piece("Skin 1280", 1920, 1442, Some(CarbonGuide::Rail1280), "1280"),
    piece("Skin 1440", 1920, 1442, Some(CarbonGuide::Rail1440), "1440"),
    piece("Skin 1600", 1920, 1442, Some(CarbonGuide::Rail1600), "1600"),
    piece("Billboard", 970, 250, None, "970x250"),
    piece("Leaderboard", 728, 90, None, "728x90"),
    piece("Medium Rect", 300, 250, None, "300x250"),
    piece("Mobile 2x", 640, 100, None, "640x100"),
    piece("Mobile 1x", 320, 50, None, "320x50"),
    piece("Half Page", 300, 600, None, "300x600"),
    piece("Mobile Billboard", 860, 310, None, "860x310"),
    piece("Sponsor Header", 980, 100, None, "980x100"),
    piece("Bracket Header", 630, 100, None, "630x100"),
    piece("Sponsor Footer", 300, 200, None, "300x200"),
];

/// The pieces one takeover campaign holds, in scene order.
pub const TAKEOVER: [TakeoverPiece; 8] = {
    let mut pieces = [PIECES[0]; 8];
    let mut i = 0;
    while i < pieces.len() {
        pieces[i] = PIECES[i];
        i += 1;
    }
    pieces
};

/// [`TAKEOVER`]'s sizes, in scene order.
pub const TAKEOVER_SIZES: [(u32, u32); TAKEOVER.len()] = {
    let mut sizes = [(0, 0); TAKEOVER.len()];
    let mut i = 0;
    while i < sizes.len() {
        sizes[i] = (TAKEOVER[i].width, TAKEOVER[i].height);
        i += 1;
    }
    sizes
};

impl TakeoverPiece {
    /// The piece a scene of this name and size is.
    pub fn of(name: &str, width: u32, height: u32) -> Option<&'static TakeoverPiece> {
        PIECES.iter().find(|p| p.name == name && (p.width, p.height) == (width, height))
    }

    /// An empty scene for the piece: named, at its size, a skin with its guides.
    pub fn scene(&self, layer: LayerId) -> Scene {
        let mut scene = Scene::new(self.name.to_string());
        scene.guides = self.guides();
        scene.size = Some(StageSize { width: self.width, height: self.height });
        scene.timeline.layers.push(Arc::new(Layer::new(layer, "Layer 1")));
        scene
    }

    /// The lines its scene starts with: a skin's header, column and own rails.
    fn guides(&self) -> Vec<Guide> {
        let mut guides = Vec::new();
        for set in self.rail.into_iter().flat_map(|rail| [CarbonGuide::Header, CarbonGuide::Column, rail]) {
            set.set(&mut guides, true);
        }
        guides
    }
}

/// The weights an ad may be held to, in KB, besides its size's own.
pub const WEIGHT_LIMITS_KB: [u32; 3] = [150, 200, 1000];

impl AdSize {
    pub fn of(width: u32, height: u32) -> Option<&'static AdSize> {
        AD_SIZES.iter().find(|a| (a.width, a.height) == (width, height))
    }
}

/// Most an ad of `width` × `height` may weigh, in KB: 150 for a size with no rule of its own.
pub fn limit_kb(width: u32, height: u32) -> u32 {
    AdSize::of(width, height).map_or(WEIGHT_LIMITS_KB[0], |a| a.limit_kb)
}

/// What the static JPEG of `width` × `height` is made to fit, in KB.
pub fn still_kb(width: u32, height: u32) -> u32 {
    AdSize::of(width, height).map_or(150, |a| a.still_kb)
}

/// A new document with one empty scene per size, all sharing one library. The takeover's sizes make
/// its pieces: named, and the skins with their guides.
pub fn campaign(sizes: &[(u32, u32)], fps: f32) -> Document {
    let takeover = sizes == TAKEOVER_SIZES;
    let mut doc = Document::default();
    doc.stage.fps = fps;
    doc.scenes.clear();
    for (i, (width, height)) in sizes.iter().enumerate() {
        let id = LayerId(doc.alloc_id());
        let scene = match TAKEOVER.get(i).filter(|_| takeover) {
            Some(piece) => piece.scene(id),
            None => {
                let named = AdSize::of(*width, *height).map(|a| a.name);
                let mut scene = Scene::new(named.map_or_else(|| format!("{width}×{height}"), str::to_string));
                scene.size = Some(StageSize { width: *width, height: *height });
                scene.timeline.layers.push(Arc::new(Layer::new(id, "Layer 1")));
                scene
            }
        };
        doc.scenes.push(Arc::new(scene));
    }
    if let Some((width, height)) = sizes.first() {
        doc.stage.width = *width;
        doc.stage.height = *height;
    }
    // A campaign is trafficked, not put on a page of its own.
    let publish = Arc::make_mut(&mut doc.publish);
    publish.html.enabled = false;
    publish.ad_zip.enabled = true;
    publish.jpeg.enabled = true;
    doc.sanitize();
    doc
}

// ----- the Carbon takeover page --------------------------------------------------------------

/// The skin starts this far below the top of the page.
const SKIN_TOP: f32 = 80.0;
/// The page's sticky header ends here, from the top of the page.
const HEADER_BOTTOM: f32 = 192.0;
/// The skin's centre line, and the content column that covers its middle.
const SKIN_CENTRE: f32 = 960.0;
const COLUMN_WIDTH: f32 = 1064.0;
/// The safe rails end here on the inside (the column plus a small margin).
const RAIL_INNER: f32 = 425.0;

/// One set of takeover lines, shown or hidden together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarbonGuide {
    /// The bottom of the page header: nothing above it is seen on the skin.
    Header,
    /// The page's 1064 px content column.
    Column,
    /// The rails a 1280, 1440 or 1600 px wide window shows: 105, 185 and 265 px a side.
    Rail1280,
    Rail1440,
    Rail1600,
}

impl CarbonGuide {
    pub const ALL: [CarbonGuide; 5] = [CarbonGuide::Header, CarbonGuide::Column, CarbonGuide::Rail1280, CarbonGuide::Rail1440, CarbonGuide::Rail1600];

    pub fn key(self) -> &'static str {
        match self {
            CarbonGuide::Header => "header",
            CarbonGuide::Column => "column",
            CarbonGuide::Rail1280 => "rail_1280",
            CarbonGuide::Rail1440 => "rail_1440",
            CarbonGuide::Rail1600 => "rail_1600",
        }
    }

    pub fn from_key(key: &str) -> Option<CarbonGuide> {
        CarbonGuide::ALL.into_iter().find(|g| g.key() == key)
    }

    /// Whether a stage of this size is the skin the lines are for.
    pub fn fits(width: u32, height: u32) -> bool {
        AdSize::of(width, height).is_some_and(|a| a.delivery == Delivery::Still)
    }

    /// The window width a rail set belongs to.
    fn window(self) -> Option<f32> {
        match self {
            CarbonGuide::Rail1280 => Some(1280.0),
            CarbonGuide::Rail1440 => Some(1440.0),
            CarbonGuide::Rail1600 => Some(1600.0),
            CarbonGuide::Header | CarbonGuide::Column => None,
        }
    }

    /// The set's guides, in skin pixels.
    pub fn lines(self) -> Vec<Guide> {
        let pair = |half: f32| vec![Guide { axis: GuideAxis::Vertical, at: SKIN_CENTRE - half }, Guide { axis: GuideAxis::Vertical, at: SKIN_CENTRE + half }];
        match self.window() {
            Some(w) => {
                let mut v = pair(w / 2.0);
                v.extend(pair(SKIN_CENTRE - RAIL_INNER));
                v
            }
            None if self == CarbonGuide::Header => vec![Guide { axis: GuideAxis::Horizontal, at: HEADER_BOTTOM - SKIN_TOP }],
            None => pair(COLUMN_WIDTH / 2.0),
        }
    }

    /// Whether every line of the set is among `guides`.
    pub fn shown(self, guides: &[Guide]) -> bool {
        self.lines().iter().all(|l| guides.contains(l))
    }

    /// Shows or hides the set. Lines another shown set shares, and the artist's own, stay.
    pub fn set(self, guides: &mut Vec<Guide>, on: bool) {
        let others: Vec<Guide> = CarbonGuide::ALL.into_iter().filter(|g| *g != self && g.shown(guides)).flat_map(CarbonGuide::lines).collect();
        for l in self.lines() {
            if on && !guides.contains(&l) {
                guides.push(l);
            } else if !on && !others.contains(&l) {
                guides.retain(|g| *g != l);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xs(g: CarbonGuide) -> Vec<f32> {
        let mut v: Vec<f32> = g.lines().iter().map(|l| l.at).collect();
        v.sort_by(f32::total_cmp);
        v
    }

    /// The takeover page as the specification gives it, in skin pixels.
    #[test]
    fn carbon_lines_are_the_takeover_specifications() {
        assert_eq!(CarbonGuide::Header.lines(), vec![Guide { axis: GuideAxis::Horizontal, at: 112.0 }]);
        assert_eq!(xs(CarbonGuide::Column), [428.0, 1492.0]);
        assert_eq!(xs(CarbonGuide::Rail1280), [320.0, 425.0, 1495.0, 1600.0], "105 px rails");
        assert_eq!(xs(CarbonGuide::Rail1440), [240.0, 425.0, 1495.0, 1680.0], "185 px rails");
        assert_eq!(xs(CarbonGuide::Rail1600), [160.0, 425.0, 1495.0, 1760.0], "265 px rails");
    }

    #[test]
    fn hiding_one_rail_keeps_shared_and_drawn_lines() {
        let own = Guide { axis: GuideAxis::Vertical, at: 700.0 };
        let mut g = vec![own];
        CarbonGuide::Rail1280.set(&mut g, true);
        CarbonGuide::Rail1440.set(&mut g, true);
        assert_eq!(g.len(), 7, "the inner pair is shared: {g:?}");
        CarbonGuide::Rail1280.set(&mut g, false);
        assert!(!CarbonGuide::Rail1280.shown(&g) && CarbonGuide::Rail1440.shown(&g));
        CarbonGuide::Rail1440.set(&mut g, false);
        assert_eq!(g, [own]);
    }

    #[test]
    fn a_takeover_holds_every_piece_with_its_own_size() {
        let doc = campaign(&TAKEOVER_SIZES, 30.0);
        assert!(doc.is_campaign());
        let sizes: Vec<_> = (0..doc.scenes.len()).map(|i| doc.scene_stage(i)).map(|s| (s.width, s.height)).collect();
        assert_eq!(sizes, TAKEOVER_SIZES);
        assert!(doc.scenes.iter().zip(&TAKEOVER).all(|(s, p)| s.name == p.name && TakeoverPiece::of(&s.name, p.width, p.height) == Some(p)));
        assert!(TAKEOVER.iter().all(|p| AdSize::of(p.width, p.height).is_some()), "every piece is a size the ads table knows");
        for (scene, piece) in doc.scenes.iter().zip(&TAKEOVER) {
            let shown: Vec<_> = CarbonGuide::ALL.into_iter().filter(|g| g.shown(&scene.guides)).collect();
            assert_eq!(shown, piece.rail.map(|r| vec![CarbonGuide::Header, CarbonGuide::Column, r]).unwrap_or_default(), "{}", piece.name);
        }
        let billboard = doc.scene_movie(3);
        assert!(!billboard.is_campaign());
        assert_eq!((billboard.stage.width, billboard.stage.height, billboard.stage.fps, billboard.scenes.len()), (970, 250, 30.0, 1));
    }

    /// The trents ads specification's slots, as `spec/takeover-spec.json` gives them.
    #[test]
    fn every_piece_is_a_slot_of_the_specification() {
        let slots = [
            ("Skin 1280", 1920, 1442),
            ("Skin 1440", 1920, 1442),
            ("Skin 1600", 1920, 1442),
            ("Billboard", 970, 250),
            ("Leaderboard", 728, 90),
            ("Medium Rect", 300, 250),
            ("Mobile 2x", 640, 100),
            ("Mobile 1x", 320, 50),
            ("Half Page", 300, 600),
            ("Mobile Billboard", 860, 310),
            ("Sponsor Header", 980, 100),
            ("Bracket Header", 630, 100),
            ("Sponsor Footer", 300, 200),
        ];
        assert_eq!(PIECES.map(|p| (p.name, p.width, p.height)), slots);
        assert_eq!(TAKEOVER, PIECES[..8]);
        assert!(PIECES.iter().all(|p| AdSize::of(p.width, p.height).is_some()), "every piece is a size the ads table knows");
        let mut tags: Vec<&str> = PIECES.iter().map(|p| p.tag).collect();
        tags.sort_unstable();
        tags.dedup();
        assert_eq!(tags.len(), PIECES.len(), "each piece's file has a tag of its own");
        for p in &PIECES[8..] {
            let scene = p.scene(LayerId(1));
            assert_eq!((scene.name.as_str(), scene.size), (p.name, Some(StageSize { width: p.width, height: p.height })));
            assert!(scene.guides.is_empty() && scene.timeline.layers.len() == 1);
        }
    }
}
