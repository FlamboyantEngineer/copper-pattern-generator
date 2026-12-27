# The lab

The crate `copper-lab`: a window with the values of a generator beside its footprint in 2D and 3D, native and on the web.
Tests: [`crates/copper-lab/src/tests.rs`](../crates/copper-lab/src/tests.rs).

## CP-LAB-1 The window

- **1.1** `copperlab [GENERATOR]` opens a generator by its id, such as `planar-transformer`, or the one that was open last. On the web
  the id is behind a `#` in the address.
- **1.2** The bar chooses the generator. Every generator of this repository is there, with a form made from its
  parameters alone ([PV-GEN-4](https://github.com/FlamboyantEngineer/pcb-viewer-rust/blob/dev/specs/GENERATE.md)).
- **1.3** In a narrow window the values open over the views, which are one above the other.
- **1.4** `scripts/build-web.sh` builds the web version into `dist/web`. It needs WebGL 2 and nothing from the network.

## CP-LAB-2 Values

- **2.1** The part follows a changed value after 0.15 s. The views stay where they are unless the part has another size.
- **2.2** Values that make no part give the reasons with the labels of their fields, and the views keep the last part.
- **2.3** Each generator keeps its values while another one is open. A button puts the usual ones back.
- **2.4** The coils of a sensor and its target share the diameters, the period and the start angle: the one that is opened
  takes them from the other.
- **2.5** Refused values are drawn in 2D where the generator can, with a red box at each fault. Nothing can be exported then.
  Boxes in amber are the places of warnings.

## CP-LAB-3 The part

- **3.1** The windings are listed with the pads at their ends. A click on one, or on its copper in 2D, lights it up in both
  views and dims the rest.
- **3.2** On the web `Copy for KiCad` puts the footprint on the clipboard, to be pasted in KiCad's footprint editor or on
  a board. On the desktop `Save for KiCad` writes a `.kicad_mod` file into the current folder and leaves files that are
  there as they are.
- **3.3** The 3D view shows bare copper and the model of the part. The solder mask and the models are in its list of layers.
  The board has the thickness that the generator gives, or 1.6 mm. A part without a
  board edge of its own is on a board that ends 1 mm beside it.
- **3.4** For a transformer the 2D view can show the layers of the board from the side, with their windings, thicknesses and
  materials.
- **3.5** The menu beside the button of 3.2 has the drawing as SVG, with the layers that are shown, and the core as STEP. They
  go the same way as the footprint.

## CP-LAB-4 Designs

- **4.1** The panel `Designs` keeps the values of the open generator under a name, opens them again and deletes them. A name
  has letters, digits, spaces and simple signs.
- **4.2** The desktop keeps a JSON file for each in the folder `copper-lab` of the user's settings. The web keeps them in the
  storage of the browser, and says so where a page has none.
- **4.3** A design is a text, `{"generator": "...", "values": {...}}`, with the values that differ from the usual ones. The panel
  copies it and opens a pasted one. A text that is no design gives the reason.
- **4.4** The lab opens with the values that all generators had last.

## CP-LAB-5 The command line

- **5.1** `copperlab GENERATOR PARAMETER=VALUE... --out FILE` writes a `.kicad_mod`, `.svg`, `.step` or `.json` file without a
  window, and the figures and notes to the output. A file that is there stays, unless `--force` is given.
- **5.2** `--design FILE` takes the generator and the values of a design. Without `--out` the window opens with the values.
- **5.3** `--figures` writes the figures only, `--parameters` lists what a generator takes and `--help` lists the generators. What
  is wrong is told on the error output, with a failure as exit code.
