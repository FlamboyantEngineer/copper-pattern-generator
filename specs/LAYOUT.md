# Layouts

The crate `copper-layout`: the copper of a part in millimetres, with x to the right and y up.

## CP-LAY-1 Copper

- **1.1** Tracks, arcs, vias, areas and ends belong to a net. A net is one conductor, such as a coil.
- **1.2** An arc of more than half a turn is drawn as several, since the formats cannot say what a closed arc is.
- **1.3** A path can be a cubic Bézier curve. KiCad takes it as it is, and Altium as short straight tracks.
- **1.4** A layout can be mirrored at the x axis, for formulas with y down.

## CP-LAY-2 Gaps

- **2.1** The smallest gap is measured between the edges of copper on one layer. Vias are on all layers.
- **2.2** Each piece names its traces. Pieces with a trace in common are joined on purpose and not measured. Neighbouring
  turns of a coil are different traces, so a coil is checked against itself.
- **2.3** Arcs are measured as chords, which makes a gap up to 1 µm too small.

## CP-LAY-3 Footprints

- **3.1** The part is at the origin. All copper of a conductor has the net of its first end. Every other end has a net of
  its own, and the ends of the conductor are a net tie, so that a design rule check takes them as joined on purpose.
- **3.2** Ends are round pads of copper on their layer, without openings in the mask and without paste, since a track leads
  away from them. An end can also be a plated hole through the board, on all layers. Vias are covered with solder mask.
- **3.3** The footprint has the copper layers it uses, or more when the layout says so, and never less than two.
- **3.4** The writers of KiCad and Altium take the footprint without a loss, except the words of a net tie in Altium when
  it joins all pads of a part.
