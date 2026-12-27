# Inductive position sensors

The crate `position-sensor`. An excitation coil makes a field, two or three receiver coils inside it get a signal each,
and a metal target above them changes the signals with its angle. The formulas are from Kuntz, Gerber,
Gerlach and Fella, "Design and Analysis of Receiver Coils with Multiple In-Series Windings for Inductive Eddy Current
Angle Position Sensors Based on Coupling of Coils on Printed Circuit Boards", Sensors 2024, 24, 4880,
<https://doi.org/10.3390/s24154880>. The equation numbers in the code are those of the paper.

Sources: `crates/position-sensor/src/`. Tests: `crates/position-sensor/tests/`. `reference.json` holds the
coils of kicad-ips-coil-generator for 54 sets of values.

## CP-POS-1 Values

- **1.1** Lengths are in millimetres and angles in degrees. Values that make no coil are refused, all at once, and each
  error names its parameters.
- **1.2** The period divides a full turn. There are more poles than phases, or the windings cannot be connected
  (`sensor.no-connection`).
- **1.3** The vias at the inner diameter fit side by side (`sensor.via-crowding`).
- **1.4** An arc that is no full turn snaps to whole periods, since a part of one gives an offset
  (`sensor.arc-snapped`).
- **1.5** Two receiver coils are sine and cosine. Three are a third of a period apart.

## CP-POS-2 Receiver coils

- **2.1** Each winding is two lines that swing between the inner and the outer diameter, half a period apart. It changes
  the layer at both, so that no two lines cross on a layer.
- **2.2** The shapes are cosine, modified cosine, triangle and modified rectangle. The mean radius of each is 0, unless the
  slopes of the rectangle differ (`sensor.not-differential`).
- **2.3** Windings of a coil are in series and evenly apart. With reversal points each is cut and its direction turned
  once.
- **2.4** In a full turn the connections are arcs at both sides of the lines, nested so that none crosses another.
- **2.5** In an arc the lines end where they meet at the mean radius, and are joined there.

## CP-POS-3 Excitation coil

- **3.1** It is around the receiver coils: full turns, or loops with round corners around an arc. The start angle turns
  all coils clockwise, as KiCad shows them.
- **3.2** With two layers the second one goes on in the same direction and comes back.
- **3.3** The middle can be brought out. Of an odd number of turns it is not the middle (`sensor.uneven-tap`).
- **3.4** A turn goes to the next by a slanted piece at a gap that also has the ends.
- **3.5** The gap to the receiver coils is at least what their vias need.
- **3.6** It can be left out, for receiver coils alone.

## CP-POS-4 Rules

- **4.1** Tracks, vias and holes keep the clearance. A via with a thin ring keeps more, for the clearance of its hole.
- **4.2** A gap to the receiver coils that had to grow is said (`sensor.gap-raised`).
- **4.3** The result is measured. The smallest gap is the one of the reference.

## CP-POS-5 The part

- **5.1** `RX1+` and `RX1-` are the ends of the first receiver coil, and so on, `TX+` and `TX-` those of the excitation
  coil and `TXCT` its middle. The list of ends begins with the excitation coil and follows each coil.
- **5.2** Figures: signal and strongest harmonic over one winding, the length, resistance and greatest inductance of each
  coil, the turns and the inductance of the excitation coil and the capacitors for its frequency, how far the chords of a
  curve are from it, and the smallest gap of the copper. The inductances are estimates and say so.
- **5.3** Board layers besides the outer two stay empty, which is said (`sensor.outer-layers`).
- **5.4** Coils closer than the clearance give a warning with the place (`sensor.clearance`), and coils that touch are
  refused (`sensor.short`).
- **5.5** Coils that are refused for touching can still be drawn, to show where.

## CP-POS-6 The target

- **6.1** A petal of metal for each period, of half a period unless told otherwise, reaching past the coils on both sides.
- **6.2** As a board it is copper on a round outline. The copper has no net, since nothing connects to it.
- **6.3** A hub joins the petals. A bore goes through the board, and the hub keeps the edge margin to it.
- **6.4** Cut from metal it is the outline of a board and has no copper. A bore needs a hub there.
- **6.5** A bore that leaves too little metal is refused (`target.bore`).
