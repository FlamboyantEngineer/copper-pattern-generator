//! `copperlab`: the lab of the copper pattern generators, with a window or for scripts. `copperlab --help` has all options.

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    use std::process::ExitCode;

    let opened = match copper_lab::run_arguments(std::env::args().skip(1)) {
        Ok(copper_lab::Task::Window(opened)) => opened,
        Ok(copper_lab::Task::Say(text)) => {
            print!("{text}");
            return ExitCode::SUCCESS;
        }
        Err(why) => {
            eprintln!("{why}");
            return ExitCode::FAILURE;
        }
    };
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Copper pattern lab")
            .with_inner_size([1400.0, 860.0]),
        depth_buffer: 24,
        multisampling: 4,
        ..Default::default()
    };
    let started = eframe::run_native(
        "copper-lab",
        options,
        Box::new(move |cc| Ok(Box::new(copper_lab::Lab::new(cc, None).opened(opened)))),
    );
    match started {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("The window does not open: {why}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn main() {}
