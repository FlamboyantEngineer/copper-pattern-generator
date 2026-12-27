//! `copperlab [GENERATOR]`: the lab of the copper pattern generators.

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let asked = std::env::args().nth(1);
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Copper pattern lab")
            .with_inner_size([1400.0, 860.0]),
        depth_buffer: 24,
        multisampling: 4,
        ..Default::default()
    };
    eframe::run_native(
        "copper-lab",
        options,
        Box::new(move |cc| Ok(Box::new(copper_lab::Lab::new(cc, asked.as_deref())))),
    )
}

#[cfg(target_arch = "wasm32")]
fn main() {}
