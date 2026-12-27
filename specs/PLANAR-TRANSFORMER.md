# Planar transformers

The crate `planar-transformer`. The windings are in the copper layers of the board, and the pillars of the core go through
openings in it. All coils of all windings are one footprint, and the circuit joins them.

Sources: `crates/planar-transformer/src/`. Tests: `crates/planar-transformer/tests/`. `reference.json` holds 17 windings
of matrix-transformer-generator. 441 were compared while this was written.

## CP-TRA-1 Core

- **1.1** Lengths are in millimetres and laid out in whole micrometres. Values that make no transformer are refused, and
  each error names its parameters.
- **1.2** A pillar is a rectangle with round corners. A radius of half its width makes it round or oblong. The board has an
  opening around each, and the openings do not meet (`transformer.pillars`).
- **1.3** A core has one wound pillar between two outer ones, two wound pillars, or rows and columns of them. Pillars
  are counted from the bottom left, row by row.
- **1.4** The transformer is a part of a larger board, or has a board edge that fits it, or one of a given size. Copper and
  pillars stay inside that by the clearance (`transformer.outline`).

## CP-TRA-2 Layers

- **2.1** Each layer has one winding or none. Every winding has a layer. A layer can have a track width, a clearance and
  a copper thickness of its own.
- **2.2** From a ratio, each layer has one turn. Interleaved windings take turns and start with the one of more layers.
  Layers that are left are in the middle (`transformer.bare-layer`).
- **2.3** With a balanced field the two outer layers have tracks of twice the width, since they see the field of one side
  only. That needs three layers, or four when the turns divide evenly by the pillars.
- **2.4** The board is as thick as told, with one material between the layers. A layer can have a distance to the next one of
  its own, and the others share what is left. The part has the layers with their windings, thicknesses and material.
- **2.5** Copper and distances that are thicker than the board are refused (`transformer.board-thickness`).

## CP-TRA-3 Spirals

- **3.1** A spiral goes around one pillar and keeps its distance to straight sides and round corners. Its radius grows by the
  track width, the clearance and 2 µm per turn, rounded up to the grid.
- **3.2** A stepped spiral has turns of one radius and a step to the next one on a side. The step takes a larger pitch,
  so that it keeps the clearance to the turn it leaves.
- **3.3** Spirals of neighbouring pillars do not meet (`transformer.too-many-turns`).
- **3.4** With vias on a side, both ends of a spiral go through the board there: one between the pillar and the first
  turn, one outside the last. Vias go through all layers, so the turns of the other layers stay clear of them too.
- **3.5** Vias of two layers are on different sides, or they would join their coils (`transformer.via-side`).

## CP-TRA-4 Serpentines

- **4.1** A serpentine goes half around each pillar on circles that touch, and changes the side from one pillar to the next.
  Both pitches are the same (`transformer.uneven-pitch`). Parallel conductors of a layer are joined at both ends.
- **4.2** Alone it does not go around every pillar the same number of times (`transformer.uneven-turns`).
- **4.3** A second layer completes the turns when it is mirrored the right way. From a ratio every second layer of a winding
  is, and the note of 4.2 names the way.

## CP-TRA-5 Filled copper

- **5.1** Filled copper grows from the middle of a conductor to both sides until it is as close to other copper, an opening
  or the board edge as it may be. Parallel conductors and neighbouring turns share the room.
- **5.2** It is never narrower than the track. Leads to vias stay tracks.

## CP-TRA-6 Coils and checks

- **6.1** Each spiral, and each layer of a serpentine, is a coil with a net and the pads `A`, where it starts, and `B`. Coil
  `L2.3` is on layer 2 around pillar 3. On layers inside the board a pad needs a track and a via of the board
  (`transformer.inner-pads`), or vias as in 3.4.
- **6.2** A winding joins its coils in series, in parallel, or by an expression with `+`, `|`, `!` and brackets that has each
  coil once (`transformer.connection`). Coils that cancel each other are told (`transformer.no-turns`).
- **6.3** Parallel coils have the same turns in the same direction around every pillar (`transformer.parallel-coils`).
- **6.4** Copper that is closer than the clearance to other copper, or closer than the gap to an opening, is refused
  (`transformer.clearance`, `transformer.pillar-clearance`). A curve is measured along chords, which allows 2 µm.
- **6.5** Copper that is refused for a clearance can still be drawn, to show where. Nothing is drawn of values that no
  layout follows from.

## CP-TRA-7 Figures

- **7.1** For each winding: turns around all pillars, ratio of the first primary winding to it, length, resistance at the given
  temperature, magnetizing inductance with its reactance at the frequency, and the least copper section. A winding can
  have a label that says what it is for.
- **7.2** The turns around all wound pillars drive one field, so the inductance grows with the square of their sum. It comes from
  the inductance factor of the core, or from its permeability and the length of its field lines.
- **7.3** Resistance is that of the copper as drawn, filled or not, without vias and for direct current. The skin depth tells
  whether the current fills the copper. Leakage, capacitance and losses are not calculated.
- **7.4** The notes tell the turns around each pillar, the heat of the copper at 1 A, the area of all pillars and how the field
  can be balanced when it is not. The copper has a resistivity at 20 °C and a coefficient for its temperature.

## CP-TRA-8 Ferrite

- **8.1** The core is two plates with the pillars between them. The board is in the middle between the plates. They end at the
  outer pillars, or have a size and round corners.
- **8.2** It has two parts, each one closed body with exact round pillars: equal halves that meet in the middle, or all
  pillars below and a plate on top. The air gap is in the wound pillars where the parts meet, so the outer pillars of an
  E core have none.
- **8.3** `core_height`, `core_above` and `core_volume` are its size and volume. The electrical figures do not follow from
  the plates or the gap: they have the inductance factor or the permeability of 7.2.
- **8.4** A board that does not fit between the plates, a gap as long as the pillars and plates that do not cover the
  pillars are refused (`transformer.ferrite`).
- **8.5** A courtyard on both sides keeps other parts 0.25 mm away from the plates, whose edge is on the fabrication layer.
- **8.6** The footprint holds it as a STEP file, and both file formats keep it. It can be left out, and the copper is the
  same without.

## Differences from the reference

- Stacks with vias had coils that touched: the vias of one layer went through the turns of the others. See 3.4 and 3.5.
- Serpentine layers from a ratio were mirrored both ways, which leaves 1.25 and 0.75 turns around the pillars of a square of
  four and none around a pair. See 4.3.
- Filled spirals were as narrow as tracks, since the check of their edges took neighbouring points for a gap.
- Stepped spirals on a fine grid were refused for the clearance at the step. See 3.2.
- The core is one body per part and not one per plate and pillar, and its plates fit the pillars. The reference has plates
  of a given size, which can leave pillars out, and no air gap.
- The grid is 0.01 mm and not 0.1 mm, for rounder curves. Pads are as wide as the track.
