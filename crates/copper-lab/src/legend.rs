//! The lists of layers and the controls over the views.

use ecad_draw::LayerKind;
use ecad_egui::legend::{LegendOptions, layer_legend_with};
use ecad_egui::{DrawingView, Scene3dView, scene_legend_within};
use ecad_model::Board;
use eframe::egui;
use pcb_scene3d::SceneLayer;
use rusty_components::{Disclosure, IndicatorPosition, Theme};

/// Draws a list over the top right corner of `view`. `list` is given how high its rows can be.
fn over(ui: &egui::Ui, view: egui::Rect, id: &str, list: impl FnOnce(&mut egui::Ui, f32)) {
    let theme = Theme::of(ui);
    egui::Area::new(ui.scope_id().with(id))
        .order(egui::Order::Middle)
        .movable(false)
        .constrain_to(view)
        .pivot(egui::Align2::RIGHT_TOP)
        .fixed_pos(egui::Align2::RIGHT_TOP.pos_in_rect(&view.shrink(10.0)))
        .show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(theme.surface())
                .stroke(egui::Stroke::new(1.0, theme.border()))
                .corner_radius(4)
                .inner_margin(2)
                .show(ui, |ui| {
                    ui.set_width((view.width() * 0.48).min(218.0));
                    Disclosure::new("Layers", "Layers")
                        .indicator_position(IndicatorPosition::End)
                        .default_expanded(view.width() > 420.0 && view.height() > 380.0)
                        .show(ui, |ui| list(ui, (view.height() - 100.0).max(32.0)));
                });
        });
}

/// Controls over the lower left corner of a view. Added after the view, they take the clicks.
pub(crate) fn controls(ui: &mut egui::Ui, view: egui::Rect, add: impl FnOnce(&mut egui::Ui)) {
    let row = egui::Rect::from_min_max(view.left_bottom() + egui::vec2(10.0, -38.0), view.max);
    ui.scope_builder(egui::UiBuilder::new().max_rect(row), |ui| {
        ui.horizontal(add);
    });
}

/// A choice over the upper left corner of a view.
pub(crate) fn corner(ui: &mut egui::Ui, view: egui::Rect, add: impl FnOnce(&mut egui::Ui)) {
    let row = egui::Rect::from_min_max(view.left_top() + egui::vec2(10.0, 10.0), view.max);
    ui.scope_builder(egui::UiBuilder::new().max_rect(row), |ui| {
        ui.horizontal(add);
    });
}

/// Hides what only the makers of the board need.
pub(crate) fn first_layers(view: &mut DrawingView) {
    let hidden = |kind: LayerKind| {
        matches!(
            kind,
            LayerKind::SolderMask | LayerKind::SolderPaste | LayerKind::Fabrication
        )
    };
    let layers = view.drawing().layers.iter();
    let hidden = layers.filter(|l| hidden(l.kind));
    let hidden: Vec<_> = hidden.map(|l| (l.key.clone(), false)).collect();
    view.visible.extend(hidden);
}

/// Leaves the solder mask off a new board, which covers the copper.
pub(crate) fn first_scene_layers(view: &mut Scene3dView) {
    for mask in [SceneLayer::TopMask, SceneLayer::BottomMask] {
        view.layers.set(mask, false);
    }
}

pub(crate) fn drawing(ui: &egui::Ui, rect: egui::Rect, view: &mut DrawingView) {
    over(ui, rect, "layers-2d", |ui, height| {
        let options = LegendOptions {
            max_height: Some(height),
            plain: true,
            ..LegendOptions::default()
        };
        layer_legend_with(ui, view, options);
    });
}

pub(crate) fn scene(ui: &egui::Ui, rect: egui::Rect, view: &mut Scene3dView, board: &Board) {
    over(ui, rect, "layers-3d", |ui, height| {
        scene_legend_within(ui, view, board, height);
    });
}
