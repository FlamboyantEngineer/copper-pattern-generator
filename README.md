# copper-pattern-generator

Generates parts that are drawn in the copper of a circuit board, as footprints for KiCad and Altium: coils of inductive
position sensors and planar transformers. Give the size, the turns and the rules of the board maker, and get the copper
with a net for each winding, the figures to choose the parts around it by, and an error with a reason where it cannot be
made.

| Crate | What it makes |
| --- | --- |
| [`planar-transformer`](specs/PLANAR-TRANSFORMER.md) | Spirals and serpentines around the pillars of E, U and matrix cores, on 2 to 32 layers, with the ferrite as a 3D model |
| [`position-sensor`](specs/POSITION-SENSOR.md) | Receiver and excitation coils of rotary position sensors, as a full turn or an arc, and the metal target |
| [`copper-layout`](specs/LAYOUT.md) | What the generators share: conductors, gaps between them, the footprint |
| [`copper-lab`](specs/LAB.md) | A window to try them in, native and on the web |

Each generator implements [`ecad_generate::Generator`](https://github.com/FlamboyantEngineer/pcb-viewer-rust/blob/dev/specs/GENERATE.md):
a list of parameters and a function from values to a footprint. A program builds its form from the list and needs no code
for the single generator.

## Use

Use Rust 1.95 or later. Clone the repository and the ones it builds on side by side.

```sh
for repo in copper-pattern-generator pcb-viewer-rust rusty-components kicad-tools-rust altium-tools-rust \
  footprint-tools-rust schematic-tools-rust; do
  git clone https://github.com/FlamboyantEngineer/$repo
done
```

```rust
use ecad_generate::{Values, run};
use position_sensor::CoilGenerator;

let values = Values::default().with("windings", 2.0).with("period", 60.0);
let coils = run(&CoilGenerator, &values)?;
let file = kicad_tools::write::footprint(&coils.board, &Default::default())?;
```

## Try it

```sh
cargo run --release -p copper-lab       # or with the id of a generator: -- position-sensor-coil
scripts/build-web.sh                    # the same as a web page in dist/web
python3 -m http.server -d dist/web
```

Change the values and see the footprint in 2D and 3D with its figures. The page copies the footprint for KiCad's footprint
editor, and the desktop window saves it as a file. The panel `Designs` keeps values under a name.

The same program makes parts without a window:

```sh
copperlab position-sensor-coil inner_diameter=20 outer_diameter=40 --out coil.kicad_mod
copperlab planar-transformer --parameters    # what it takes, with the usual values
copperlab --help
```

## Limits

- Inductances are estimates. Simulate or measure a coil or a transformer before you rely on one.
- KiCad's design rule check passes on samples of every kind, with a warning about pads on inner layers. Altium files are
  read back by `altium-tools` and were not opened in Altium Designer.

## License

MIT or Apache-2.0, at your choice. [THIRD-PARTY.md](THIRD-PARTY.md) lists what it builds on.
