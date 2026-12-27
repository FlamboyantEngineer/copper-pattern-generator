use std::sync::Arc;

use ecad_model::Owner;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};

use super::*;

type Window = Harness<'static, Lab>;

fn window(size: [f32; 2], generator: &str) -> Window {
    let mut h = Harness::builder().with_size(size).build_ui_state(
        |ui, lab: &mut Lab| lab.show(ui),
        Lab::open(Some(generator), Store::default()),
    );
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

/// An empty folder of its own for a test.
fn folder(of: &str) -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!("copper-lab-{of}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a folder");
    folder
}

fn store(folder: &std::path::Path) -> Store {
    Store {
        folder: Some(folder.to_owned()),
    }
}

/// CP-LAB-2.4
#[test]
fn the_target_has_the_measures_of_the_coils() {
    let mut h = window([1400.0, 3000.0], "position-sensor-coil");
    fill(&mut h, "Outer diameter", "60");
    click(&mut h, Role::RadioButton, "Position sensor target");
    let target = h.state().design().values;
    assert_eq!(target.get("outer_diameter"), Some(&60.0.into()));
    // A transformer has nothing in common with them.
    click(&mut h, Role::RadioButton, "Planar transformer");
    assert_eq!(h.state().design().values, Values::default());
    for generator in ["position-sensor-coil", "position-sensor-target"] {
        let (_, generator) = design::named(generator).expect("a generator");
        let ids: Vec<_> = generator.parameters().iter().map(|p| p.id).collect();
        assert!(SENSOR.iter().all(|id| ids.contains(id)), "{ids:?}");
    }
}

/// CP-LAB-2.5
#[test]
fn refused_values_are_drawn_with_the_places_of_the_faults() {
    let mut h = window([1400.0, 3000.0], "planar-transformer");
    let before = part(&h).drawing.clone();
    let text = r#"{"generator": "planar-transformer", "values": {"pad_diameter": 1.5}}"#;
    let design = Design::read(text).expect("a design");
    h.state_mut().take(design);
    settle(&mut h);
    let lab = h.state();
    assert_ne!(lab.refused, [""; 0]);
    let views = lab.views.as_ref().expect("the last part");
    assert!(views.refused && !Arc::ptr_eq(views.drawing.drawing(), &before));
    assert_ne!(views.places, []);
    assert!(Arc::ptr_eq(&views.part.drawing, &before));
    let save = h.get_by_role_and_label(Role::Button, "Save for KiCad");
    assert!(save.accesskit_node().is_disabled());

    // Values that nothing can be drawn of leave the last part.
    let text = r#"{"generator": "planar-transformer", "values": {"pillar_width": 14.0}}"#;
    let design = Design::read(text).expect("a design");
    h.state_mut().take(design);
    settle(&mut h);
    let lab = h.state();
    assert_ne!(lab.refused, [""; 0]);
    let views = lab.views.as_ref().expect("the last part");
    assert!(!views.refused && Arc::ptr_eq(views.drawing.drawing(), &before));

    click(&mut h, Role::Button, "Back to the usual values");
    settle(&mut h);
    let views = h.state().views.as_ref().expect("a part");
    assert!(!views.refused && views.places.is_empty());
}

/// CP-LAB-3.4
#[test]
fn the_layers_of_a_transformer_are_shown_from_the_side() {
    let mut h = window([1400.0, 900.0], "planar-transformer");
    click(&mut h, Role::RadioButton, "Layers");
    let views = h.state().views.as_ref().expect("a part");
    assert!(views.from_side && views.layers.is_some());
    // The boards of the sensors are not decided by their generators.
    click(&mut h, Role::RadioButton, "Position sensor coils");
    settle(&mut h);
    let layers = h.query_by_role_and_label(Role::RadioButton, "Layers");
    assert!(layers.is_none());
}

/// CP-LAB-3.5
#[test]
fn the_drawing_and_the_core_are_files_too() {
    let folder = folder("files");
    let mut h = window([1400.0, 900.0], "planar-transformer");
    h.state_mut().exporter.folder.clone_from(&folder);
    let name = part(&h).name().to_owned();
    for (entry, file, start) in [
        ("Save drawing as SVG", format!("{name}.svg"), "<svg"),
        ("Save core as STEP", format!("{name}.step"), "ISO-10303-21;"),
    ] {
        click(&mut h, Role::Button, "Other files");
        h.run_steps(10);
        click(&mut h, Role::MenuItem, entry);
        let text = std::fs::read_to_string(folder.join(&file)).expect("a file");
        assert!(text.trim_start().starts_with(start), "{file}");
    }
    std::fs::remove_dir_all(&folder).expect("removed");
}

/// CP-LAB-4.1, CP-LAB-4.2
#[test]
fn a_design_is_kept_opened_and_deleted() {
    let folder = folder("designs");
    let mut h = window([1400.0, 3000.0], "position-sensor-coil");
    h.state_mut().shelf = Shelf::new(store(&folder));
    fill(&mut h, "Outer diameter", "60");
    let changed = part(&h).size();
    click(&mut h, Role::Tab, "Designs");
    let keep = |h: &mut Window, name: &str| {
        h.get_by_role_and_label(Role::TextInput, "Name").focus();
        h.run_steps(2);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.event(egui::Event::Text(name.into()));
        h.run_steps(2);
        click(h, Role::Button, "Keep design");
    };
    // A name is that of a file.
    keep(&mut h, "../wide");
    assert_eq!(store(&folder).names(), [""; 0]);
    assert!(h.query_all_by_label_contains("A name has letters").count() > 0);
    keep(&mut h, "wide");
    assert_eq!(store(&folder).names(), ["wide"]);

    click(&mut h, Role::Button, "Back to the usual values");
    settle(&mut h);
    assert_ne!(part(&h).size(), changed);
    // It opens from another generator too.
    click(&mut h, Role::RadioButton, "Planar transformer");
    click(&mut h, Role::Button, "wide");
    settle(&mut h);
    assert_eq!(part(&h).size(), changed);

    click(&mut h, Role::Button, "Delete wide");
    assert_eq!(store(&folder).names(), [""; 0]);
    std::fs::remove_dir_all(&folder).expect("removed");
}

/// CP-LAB-4.3
#[test]
fn a_design_is_a_text() {
    let values = Values::default().with("period", 60.0).with("windings", 2.0);
    let (generator, _) = design::named("position-sensor-coil").expect("a generator");
    let design = Design { generator, values };
    assert_eq!(Design::read(&design.text()), Ok(design));
    for (text, reason) in [
        ("period 60", "This is no design"),
        ("[]", "names no generator"),
        (r#"{"generator": "antenna"}"#, "no generator antenna"),
        (
            r#"{"generator": "position-sensor-coil", "values": {"period": "wide"}}"#,
            "(Electrical period",
        ),
    ] {
        let why = Design::read(text).expect_err(text);
        assert!(why.contains(reason), "{why}");
    }
}

/// CP-LAB-4.4
#[test]
fn the_lab_goes_on_where_it_was_left() {
    let folder = folder("last");
    let mut lab = Lab::with(None, store(&folder));
    let text = r#"{"generator": "position-sensor-coil", "values": {"period": 60.0}}"#;
    let left = Design::read(text).expect("a design");
    lab.take(left.clone());
    lab.make();
    assert_eq!(Lab::with(None, store(&folder)).design(), left);
    // The one that is asked for goes first, and the values of the others stay.
    let mut lab = Lab::with(Some("planar-transformer"), store(&folder));
    assert_eq!(lab.design().values, Values::default());
    lab.open = left.generator;
    assert_eq!(lab.design(), left);
    // It is no design of the user's own.
    assert_eq!(store(&folder).names(), [""; 0]);
    std::fs::remove_dir_all(&folder).expect("removed");
}

fn told(arguments: &[&str]) -> Result<Task, String> {
    run_arguments(arguments.iter().map(|a| (*a).to_owned()))
}

/// CP-LAB-5.1, CP-LAB-5.2
#[test]
fn a_part_is_made_from_the_command_line() {
    let folder = folder("command");
    let file = |name: &str| folder.join(name).display().to_string();
    let coil = ["position-sensor-coil", "period=60", "excitation=false"];
    for (name, start) in [
        ("coil.kicad_mod", "(footprint"),
        ("coil.svg", "<svg"),
        ("coil.json", "{"),
    ] {
        let file = file(name);
        let all = [&coil[..], &["--out", &file]].concat();
        let Ok(Task::Say(said)) = told(&all) else {
            panic!("no {name}");
        };
        assert!(said.contains("RX_SIN") && said.contains("Wrote"), "{said}");
        let text = std::fs::read_to_string(&file).expect("a file");
        assert!(text.starts_with(start), "{name}");
        assert!(told(&all).is_err_and(|why| why.contains("--force")));
        assert!(told(&[&all[..], &["--force"]].concat()).is_ok());
    }
    // The design opens in the window, and a value on the line goes before its own.
    let design = file("coil.json");
    let Ok(Task::Window(Some(Opened(opened)))) = told(&["--design", &design, "period=90"]) else {
        panic!("no window");
    };
    assert_eq!(opened.values.get("period"), Some(&90.0.into()));
    assert_eq!(opened.values.get("excitation"), Some(&false.into()));
    // A sensor has no core.
    let step = file("coil.step");
    assert!(told(&[&coil[..], &["--out", &step]].concat()).is_err());
    std::fs::remove_dir_all(&folder).expect("removed");
}

/// CP-LAB-5.3
#[test]
fn the_command_line_says_what_there_is_and_what_is_wrong() {
    assert_eq!(told(&[]), Ok(Task::Window(None)));
    let Ok(Task::Say(usage)) = told(&["--help"]) else {
        panic!("no help");
    };
    for generator in GENERATORS {
        let about = generator.about();
        assert!(usage.contains(about.id));
        let Ok(Task::Say(list)) = told(&[about.id, "--parameters"]) else {
            panic!("no list");
        };
        assert!(generator.parameters().iter().all(|p| list.contains(p.id)));
        assert!(told(&[about.id, "--figures"]).is_ok());
    }
    for wrong in [
        &["antenna"][..],
        &["--nothing"],
        &["planar-transformer", "nothing=1"],
        &["planar-transformer", "pillar_width=wide"],
        &["planar-transformer", "pillar_width=14", "--figures"],
        &["planar-transformer", "--out", "part.txt"],
        &["planar-transformer", "--out"],
    ] {
        assert!(told(wrong).is_err(), "{wrong:?}");
    }
}
