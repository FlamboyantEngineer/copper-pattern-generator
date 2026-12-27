use std::sync::Arc;

use ecad_model::Owner;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};

use super::*;

type Window = Harness<'static, Lab>;

fn window(size: [f32; 2], generator: &str) -> Window {
    let mut h = Harness::builder()
        .with_size(size)
        .build_ui_state(|ui, lab: &mut Lab| lab.show(ui), Lab::open(Some(generator)));
    rusty_theme::install(&h.ctx, rusty_theme::Flavor::default());
    h.run_steps(4);
    h
}

fn part(h: &Window) -> &Part {
    &h.state().views.as_ref().expect("a part").part
}

/// Waits until the part has followed the values.
fn settle(h: &mut Window) {
    for _ in 0..100 {
        h.run_steps(1);
        if h.state().changed.is_none() {
            h.run_steps(2);
            return;
        }
    }
    panic!("the part does not follow");
}

fn click(h: &mut Window, role: Role, label: &str) {
    h.get_by_role_and_label(role, label).click();
    h.run_steps(3);
}

fn fill(h: &mut Window, label: &str, value: &str) {
    click(h, Role::SpinButton, label);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text(value.into()));
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    settle(h);
}

/// CP-LAB-1.1, CP-LAB-1.2
#[test]
fn every_generator_is_opened_by_its_name() {
    for generator in GENERATORS {
        let about = generator.about();
        let h = window([1400.0, 900.0], about.id);
        assert_eq!(h.state().refused, [""; 0]);
        assert!(!part(&h).scene.meshes.is_empty(), "{}", about.id);
        let choice = h.get_by_role_and_label(Role::RadioButton, about.title);
        assert_eq!(
            choice.accesskit_node().toggled(),
            Some(egui::accesskit::Toggled::True)
        );
    }
    // An unknown one opens the first.
    assert_eq!(window([1400.0, 900.0], "nothing").state().open, 0);
}

/// CP-LAB-2.1, CP-LAB-2.3
#[test]
fn the_part_follows_the_values_and_goes_back() {
    let mut h = window([1400.0, 3000.0], "position-sensor-coil");
    let first = part(&h).size();
    fill(&mut h, "Outer diameter", "60");
    assert!(part(&h).size()[0] > first[0] + 1.0, "{first:?}");
    // The values of a generator are kept while another one is open.
    let changed = part(&h).size();
    click(&mut h, Role::RadioButton, "Position sensor target");
    assert_ne!(part(&h).size(), changed);
    click(&mut h, Role::RadioButton, "Position sensor coils");
    assert_eq!(part(&h).size(), changed);

    click(&mut h, Role::Button, "Back to the usual values");
    settle(&mut h);
    assert_eq!(part(&h).size(), first);
}

/// CP-LAB-2.2
#[test]
fn a_refusal_names_the_fields_and_keeps_the_part() {
    let mut h = window([1400.0, 3000.0], "position-sensor-coil");
    let before = part(&h).drawing.clone();
    fill(&mut h, "Inner diameter", "200");
    assert!(Arc::ptr_eq(&before, &part(&h).drawing));
    let reason = h.state().refused.first().expect("a reason").clone();
    assert!(reason.ends_with("(Outer diameter)"), "{reason}");
    assert!(h.query_all_by_label(&reason).count() > 0);
    fill(&mut h, "Inner diameter", "20");
    assert_eq!(h.state().refused, [""; 0]);
    assert!(!Arc::ptr_eq(&before, &part(&h).drawing));
}

/// CP-LAB-3.1
#[test]
fn a_winding_lights_up_in_both_views() {
    let mut h = window([1400.0, 4000.0], "position-sensor-coil");
    let name = part(&h).windings[1].name.clone();
    let row = |h: &mut Window| {
        let rows: Vec<_> = h.get_all_by_role(Role::Button).collect();
        let row = rows.iter().find(|r| {
            let label = r.accesskit_node().label();
            label.is_some_and(|l| l.starts_with(&name))
        });
        row.expect("a row").click();
    };
    row(&mut h);
    h.run_steps(30);
    let views = h.state().views.as_ref().expect("a part");
    assert_eq!(views.winding, Some(1));
    assert_eq!(views.lit(), views.part.windings[1].nets);
    assert!(views.scene.net_overlay().is_some());
    row(&mut h);
    h.run_steps(3);
    let views = h.state().views.as_ref().expect("a part");
    assert!(views.winding.is_none() && views.scene.net_overlay().is_none());
}

/// CP-LAB-3.1: copper belongs to the winding whose ends it joins.
#[test]
fn all_copper_of_a_transformer_belongs_to_a_winding() {
    let h = window([1400.0, 900.0], "planar-transformer");
    let part = part(&h);
    let board = &part.made.board;
    assert!(part.windings.len() > 1);
    let pads = (0..board.pads.len()).map(Owner::Pad);
    let tracks = (0..board.tracks.len()).map(Owner::Track);
    for owner in pads.chain(tracks) {
        assert!(part.winding_of(&owner).is_some(), "{owner:?}");
    }
}

/// CP-LAB-3.3
#[test]
fn the_core_is_around_the_board_unless_it_is_left_out() {
    let mut h = window([1400.0, 4000.0], "planar-transformer");
    let height = |h: &Window| {
        let (low, high) = part(h).scene.bounds;
        f64::from(high[2] - low[2])
    };
    assert!((height(&h) - 7.0).abs() < 1e-3, "{}", height(&h));
    click(&mut h, Role::Switch, "3D model of the core");
    settle(&mut h);
    assert!(height(&h) < 2.0, "{}", height(&h));
}

/// CP-LAB-3.2
#[test]
fn the_footprint_is_saved_for_kicad() {
    let folder = std::env::temp_dir().join(format!("copper-lab-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a folder");
    let mut h = window([1400.0, 900.0], "planar-transformer");
    h.state_mut().exporter.folder.clone_from(&folder);
    let name = part(&h).name().to_owned();
    // The first file stays when there is another one of the same name.
    for file in [format!("{name}.kicad_mod"), format!("{name}_2.kicad_mod")] {
        click(&mut h, Role::Button, "Save for KiCad");
        assert!(h.query_by_label(&format!("Saved {file}")).is_some());
        let text = std::fs::read_to_string(folder.join(&file)).expect("a file");
        let read = kicad_tools::read_footprint(&file, &text).expect("reads back");
        assert_eq!(read.footprints.len(), 1);
    }
    std::fs::remove_dir_all(&folder).expect("removed");
    click(&mut h, Role::Button, "Save for KiCad");
    assert!(h.query_by_label_contains("Not saved").is_some());
}

/// CP-LAB-1.3
#[test]
fn the_values_open_over_the_views_in_a_narrow_window() {
    let mut h = window([390.0, 800.0], "planar-transformer");
    let forms = |h: &Window| h.query_all_by_role(Role::SpinButton).count();
    assert_eq!(h.get_all_by_label("Fit to view").count(), 2);
    assert_eq!(forms(&h), 0);
    click(&mut h, Role::Button, "Values");
    h.run_steps(20);
    assert!(forms(&h) > 0);
}
