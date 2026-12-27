//! One conductor that passes all pillars of a layer.
//!
//! It goes half around each pillar on circles that touch, so there is no straight piece, and changes the side from one
//! to the next.

use copper_layout::Vec2;
use ecad_model::Diagnostic;

use crate::core::{Opening, Pillars};
use crate::stack::Sheet;
use crate::strand::{Coil, Strand};
use crate::transformer::{Role, Transformer};
use crate::units::um;

/// The parallel conductors of a layer.
struct Lanes {
    /// How far each is from the middle of the circles.
    offsets: Vec<i64>,
    /// Half the width each needs.
    half: i64,
    /// How far filled copper may reach from the middle of one.
    reach: Option<i64>,
}

/// The serpentine of each layer.
///
/// # Errors
///
/// `transformer.uneven-pitch` for rows with another pitch than the columns, and `transformer.too-many-turns` for
/// conductors that do not fit between the pillars.
pub(crate) fn coils(
    of: &Transformer,
    pillars: &Pillars,
    sheets: &[Sheet],
) -> Result<Vec<Coil>, Vec<Diagnostic>> {
    let [pitch, pitch_y] = pillars.pitch;
    if pillars.rows > 1 && pitch != pitch_y {
        let message = "A serpentine goes from one row to the next where their circles touch, so both pitches must be the \
                       same.";
        let note = Diagnostic::error("transformer.uneven-pitch", message);
        return Err(vec![note.about("pitch_y").about("pitch_x")]);
    }
    let radius = pitch / 2;
    let corner = pillars.wound.first().map_or(0, Opening::corner);
    let keepout = corner + um(of.copper_gap);
    let mut problems = Vec::new();
    let mut out = Vec::new();
    for (layer, sheet) in sheets.iter().enumerate() {
        let Some(winding) = sheet.winding else {
            continue;
        };
        let lanes = lanes(of, pillars, sheet, radius - keepout);
        let outermost = lanes.offsets.iter().map(|o| o.abs()).max().unwrap_or(0);
        let needed = keepout + lanes.half + outermost;
        if radius < needed {
            let message = format!(
                "The conductors of layer {} need a pitch of {} mm to pass between the pillars. Take a larger pitch, \
                 fewer conductors, a narrower track or smaller pillars.",
                layer + 1,
                (2 * needed) as f64 / 1000.0
            );
            let note = Diagnostic::error("transformer.too-many-turns", message);
            problems.push(note.about("pitch_x").about("layers"));
            continue;
        }
        // The ends of the secondary are on the other side of the board than those of the primary.
        let from_right = of.windings.get(winding).map(|w| w.role) == Some(Role::Secondary);
        let mut quarters = vec![0; pillars.wound.len()];
        let mut strands = Vec::new();
        for offset in lanes.offsets {
            quarters.fill(0);
            let strand = strand(pillars, from_right, radius, offset, &mut quarters);
            strands.push(strand.mirrored(sheet.mirror));
        }
        out.push(Coil {
            name: format!("L{}", layer + 1),
            winding,
            layer,
            strands,
            reach: lanes.reach,
            quarters: mirrored(pillars, &quarters, sheet.mirror),
            vias: false,
        });
    }
    if problems.is_empty() {
        Ok(out)
    } else {
        Err(problems)
    }
}

/// How a second layer is mirrored so that both together go around every pillar the same number of times.
pub(crate) fn completing(pillars: &Pillars) -> [bool; 2] {
    let mut once = vec![0; pillars.wound.len()];
    strand(pillars, false, pillars.pitch[0] / 2, 0, &mut once);
    let ways = [[false, true], [true, false], [true, true]];
    let spread = |mirror: &[bool; 2]| {
        let twice = mirrored(pillars, &once, *mirror);
        let sums = || once.iter().zip(&twice).map(|(a, b)| (a + b).abs());
        let (least, most) = (sums().min().unwrap_or(0), sums().max().unwrap_or(0));
        (most - least, -most)
    };
    ways.into_iter().min_by_key(spread).unwrap_or([true, true])
}

/// `room` is the distance from the middle of a circle to where copper may begin on both sides.
fn lanes(of: &Transformer, pillars: &Pillars, sheet: &Sheet, room: i64) -> Lanes {
    let count = i64::from(sheet.turns.max(1));
    let clearance = sheet.clearance;
    // Circles around pillars that are diagonal neighbours do not touch, and filled copper has to stay apart there.
    let shared = if pillars.rows > 1 && pillars.columns > 1 {
        let [x, y] = pillars.pitch.map(|pitch| pitch as f64);
        let between = x.hypot(y).floor() as i64 - pillars.pitch[0] / 2 * 2 - clearance;
        room.min((between / 2).max(0))
    } else {
        room
    };
    let lane = |room: i64| (2 * room - clearance * (count - 1)) / count;
    let width = lane(shared);
    if of.fill && width > 0 {
        let first = width / 2 - shared;
        let outermost = |room: i64| room - lane(room) / 2;
        return Lanes {
            offsets: (0..count)
                .map(|i| first + (width + clearance) * i)
                .collect(),
            half: width / 2,
            reach: Some((lane(room) / 2 + outermost(room) - outermost(shared)).max(0)),
        };
    }
    let half = (sheet.width + clearance + 1) / 2;
    Lanes {
        offsets: (0..count)
            .map(|i| {
                if count > 1 {
                    half * (2 * i - (count - 1))
                } else {
                    0
                }
            })
            .collect(),
        half: sheet.width / 2,
        reach: None,
    }
}

/// One conductor before it is mirrored, from the bottom row up. Adds the quarters it goes around each pillar.
fn strand(
    pillars: &Pillars,
    from_right: bool,
    radius: i64,
    offset: i64,
    quarters: &mut [i32],
) -> Strand {
    let radius = radius as f64;
    // Sides in quarters counter-clockwise from the right.
    let unit = |side: i32| match side.rem_euclid(4) {
        0 => Vec2::new(1.0, 0.0),
        1 => Vec2::new(0.0, 1.0),
        2 => Vec2::new(-1.0, 0.0),
        _ => Vec2::new(0.0, -1.0),
    };
    let to_right = |row: usize| row.is_multiple_of(2) != from_right;
    let mut side = if to_right(0) { 2 } else { 0 };
    // The first bend is on the outside, below the row.
    let mut counter_clockwise = to_right(0);
    let mut out: Option<Strand> = None;
    for row in 0..pillars.rows {
        for step in 0..pillars.columns {
            let column = if to_right(row) {
                step
            } else {
                pillars.columns - 1 - step
            };
            let index = pillars.index(row, column);
            let Some(pillar) = pillars.wound.get(index) else {
                continue;
            };
            let up = step + 1 == pillars.columns && row + 1 < pillars.rows;
            let leave = if up {
                1
            } else if to_right(row) {
                0
            } else {
                2
            };
            // A lane is on the same side of the travel everywhere, so inside of one circle and outside of the next.
            let away = radius + offset as f64 * if counter_clockwise { -1.0 } else { 1.0 };
            let at = |side: i32| pillar.center + unit(side) * away;
            let strand = out.get_or_insert_with(|| Strand::new(at(side)));
            strand.arc(pillar.center, at(leave), !counter_clockwise);
            let turned = if counter_clockwise {
                (leave - side).rem_euclid(4)
            } else {
                -(side - leave).rem_euclid(4)
            };
            if let Some(quarters) = quarters.get_mut(index) {
                *quarters += turned;
            }
            // The next circle is on the other side of the point where both touch.
            side = leave + 2;
            counter_clockwise = !counter_clockwise;
        }
    }
    out.unwrap_or_else(|| Strand::new(Vec2::ZERO))
}

/// The turns around the pillars of a mirrored layer.
fn mirrored(pillars: &Pillars, quarters: &[i32], [x, y]: [bool; 2]) -> Vec<i32> {
    let flip = |mirror: bool, at: usize, count: usize| if mirror { count - 1 - at } else { at };
    let sign = if x == y { 1 } else { -1 };
    let grid = (0..pillars.rows).flat_map(|row| (0..pillars.columns).map(move |c| (row, c)));
    grid.map(|(row, column)| {
        let from = pillars.index(flip(y, row, pillars.rows), flip(x, column, pillars.columns));
        sign * quarters.get(from).copied().unwrap_or_default()
    })
    .collect()
}
