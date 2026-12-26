//! KL wordmark and terminal-prompt geometry for the empty-state morph.

use std::sync::LazyLock;

pub(super) const GRID: usize = 160;
pub(super) const EXTENT: f64 = 1.08;
pub(super) const STEP: f64 = EXTENT * 2.0 / (GRID - 1) as f64;

type Point = [f64; 2];
type Segment = (Point, Point);

const KL: &[Segment] = &[
    ([-0.72, -0.78], [-0.72, 0.78]),
    ([-0.54, 0.00], [0.08, 0.78]),
    ([-0.54, 0.00], [0.08, -0.78]),
    ([0.38, -0.78], [0.38, 0.78]),
    ([0.38, -0.78], [0.96, -0.78]),
];

const TERMINAL: &[Segment] = &[
    ([-0.78, 0.62], [-0.18, 0.00]),
    ([-0.18, 0.00], [-0.78, -0.62]),
    ([-0.02, -0.62], [0.78, -0.62]),
    ([-0.86, 0.78], [-0.86, -0.78]),
    ([0.86, 0.78], [0.86, -0.78]),
];

pub(super) static FIELDS: LazyLock<[Vec<f32>; 2]> =
    LazyLock::new(|| [field(KL, 0.18), field(TERMINAL, 0.16)]);

fn field(strokes: &[Segment], half_width: f64) -> Vec<f32> {
    let mut inside = vec![false; GRID * GRID];
    for row in 0..GRID {
        let y = row as f64 * STEP - EXTENT;
        for column in 0..GRID {
            let x = column as f64 * STEP - EXTENT;
            inside[row * GRID + column] = strokes
                .iter()
                .any(|&(a, b)| distance_to_segment([x, y], a, b) <= half_width);
        }
    }

    let mut distance = vec![GRID as f32; GRID * GRID];
    for row in 1..GRID - 1 {
        for column in 1..GRID - 1 {
            let i = row * GRID + column;
            if [i - 1, i + 1, i - GRID, i + GRID]
                .into_iter()
                .any(|neighbor| inside[i] != inside[neighbor])
            {
                distance[i] = 0.5;
            }
        }
    }
    for reverse in [false, true] {
        for row in 1..GRID - 1 {
            for column in 1..GRID - 1 {
                let i = if reverse {
                    (GRID - 1 - row) * GRID + GRID - 1 - column
                } else {
                    row * GRID + column
                };
                let neighbors = if reverse {
                    [i + 1, i + GRID, i + GRID - 1, i + GRID + 1]
                } else {
                    [i - 1, i - GRID, i - GRID - 1, i - GRID + 1]
                };
                let value = neighbors
                    .into_iter()
                    .zip([1.0, 1.0, std::f64::consts::SQRT_2, std::f64::consts::SQRT_2])
                    .fold(f64::from(distance[i]), |value, (neighbor, step)| {
                        value.min(f64::from(distance[neighbor]) + step)
                    });
                distance[i] = value as f32;
            }
        }
    }
    for (i, value) in distance.iter_mut().enumerate() {
        *value = (f64::from(*value) * STEP * if inside[i] { 1.0 } else { -1.0 }) as f32;
    }
    distance
}

fn distance_to_segment(point: Point, a: Point, b: Point) -> f64 {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let ap = [point[0] - a[0], point[1] - a[1]];
    let length_squared = ab[0] * ab[0] + ab[1] * ab[1];
    let t = if length_squared == 0.0 {
        0.0
    } else {
        ((ap[0] * ab[0] + ap[1] * ab[1]) / length_squared).clamp(0.0, 1.0)
    };
    let nearest = [a[0] + ab[0] * t, a[1] + ab[1] * t];
    (point[0] - nearest[0]).hypot(point[1] - nearest[1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_marks_have_ink_and_change_shape() {
        assert!(FIELDS[0].iter().any(|value| *value > 0.0));
        assert!(FIELDS[1].iter().any(|value| *value > 0.0));
        let differing = FIELDS[0]
            .iter()
            .zip(&FIELDS[1])
            .filter(|(left, right)| left.signum() != right.signum())
            .count();
        assert!(differing > GRID * 8, "marks need distinct silhouettes");
    }
}
