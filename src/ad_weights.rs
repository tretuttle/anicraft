//! The weight meter in Publish Settings (ADR 0148): what the ad ZIP of each size weighs with the
//! settings as they are, against what it may weigh. Weighing makes the real package, so it waits
//! until the document has been still for a moment, and does one size per frame.

use crate::app::App;
use crate::theme::{T, TARGET, Type, text};
use anicraft_engine::StateId;
use anicraft_engine::ad::{self, Weight};

/// How long the document stays as it is before it is weighed, in seconds.
const SETTLE: f64 = 0.4;

/// The weights last made, and of what (view state).
#[derive(Default)]
pub struct AdWeights {
    of: Option<(StateId, String)>,
    since: f64,
    sizes: Vec<Result<Weight, String>>,
}

/// How many ads the document makes: one per size in a campaign.
fn count(app: &App) -> usize {
    if app.s.doc.is_campaign() { app.s.doc.scenes.len() } else { 1 }
}

/// Moves the weighing along: starts over when the document changed, else weighs the next size.
fn tick(app: &mut App, ctx: &egui::Context, name: &str) {
    let now = ctx.input(|i| i.time);
    let same = app.ad_weights.of.as_ref().is_some_and(|(state, n)| *state == app.s.state && n == name);
    if !same {
        app.ad_weights = AdWeights { of: Some((app.s.state, name.to_string())), since: now, sizes: Vec::new() };
    }
    let next = app.ad_weights.sizes.len();
    if next >= count(app) {
        return;
    }
    let wait = SETTLE - (now - app.ad_weights.since);
    if wait > 0.0 {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
        return;
    }
    let weight = ad::weigh(&app.s.doc, next, name).map_err(|e| e.to_string());
    app.ad_weights.sizes.push(weight);
    ctx.request_repaint();
}

/// One row per size: its dimensions, a bar, and KB of KB.
pub fn show(app: &mut App, ui: &mut egui::Ui, name: &str) {
    tick(app, ui.ctx(), name);
    ui.add_space(6.0);
    ui.label(text(Type::Label, tr!("Weight")));
    for i in 0..count(app) {
        let stage = app.s.doc.scene_stage(i);
        let size = format!("{} × {}", stage.width, stage.height);
        ui.horizontal(|ui| {
            ui.set_min_height(TARGET);
            ui.allocate_ui_with_layout(egui::vec2(96.0, TARGET), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_min_size(egui::vec2(96.0, TARGET));
                ui.label(text(Type::Data, size.as_str()));
            });
            match app.ad_weights.sizes.get(i) {
                Some(Ok(w)) => meter(ui, &size, w),
                Some(Err(e)) => {
                    ui.label(text(Type::Caption, crate::i18n::t_dyn(e)).color(T.error));
                }
                None => {
                    ui.label(text(Type::Caption, tr!("Weighing…")));
                }
            }
        });
    }
}

fn meter(ui: &mut egui::Ui, size: &str, w: &Weight) {
    let kb = w.bytes.div_ceil(1024);
    let over = w.bytes > w.limit_kb as usize * 1024;
    let said = if over { tr!("{kb} KB, over the {limit} KB limit", kb = kb, limit = w.limit_kb) } else { tr!("{kb} KB of {limit} KB", kb = kb, limit = w.limit_kb) };
    let (r, resp) = ui.allocate_exact_size(egui::vec2(150.0, 8.0), egui::Sense::hover());
    let part = (w.bytes as f32 / (w.limit_kb.max(1) as f32 * 1024.0)).clamp(0.0, 1.0);
    ui.painter().rect_filled(r, T.rc(), T.field);
    let filled = egui::Rect::from_min_size(r.min, egui::vec2(r.width() * part, r.height()));
    ui.painter().rect_filled(filled, T.rc(), if over { T.error } else { T.ok });
    ui.painter().rect_stroke(r, T.rc(), egui::Stroke::new(1.0, T.control_edge), egui::StrokeKind::Inside);
    crate::a11y::control(ui, &resp, egui::Role::ProgressIndicator, &tr!("Weight of {size}: {weight}", size = size, weight = said), None);
    ui.label(text(Type::Data, said).color(if over { T.error } else { T.text }));
}
