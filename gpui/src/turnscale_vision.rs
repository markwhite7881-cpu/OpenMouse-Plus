//! Estimate horizontal camera rotation from two grayscale perspective images.
//! Coordinates and the focal length are measured in resized image pixels.

pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 180;

const CX: f64 = (WIDTH as f64 - 1.0) / 2.0;
const CY: f64 = (HEIGHT as f64 - 1.0) / 2.0;
const RADIUS: usize = 4;
const SEARCH_X: usize = 56;
const SEARCH_Y: usize = 14;

// Choose a corner inside each grid cell. An edge alone cannot constrain both
// components of a displacement (for example the sky against a level roof).
fn corner(image: &[u8], x: usize, y: usize) -> i32 {
    let mut xx = 0;
    let mut yy = 0;
    let mut xy = 0;
    for row in (y - 3..=y + 3).step_by(2) {
        for col in (x - 3..=x + 3).step_by(2) {
            let i = row * WIDTH + col;
            let dx = image[i + 1] as i32 - image[i - 1] as i32;
            let dy = image[i + WIDTH] as i32 - image[i - WIDTH] as i32;
            xx += dx * dx;
            yy += dy * dy;
            xy += dx * dy;
        }
    }
    // det / trace approximates the smaller eigenvalue.
    ((xx as i64 * yy as i64 - xy as i64 * xy as i64) / i64::from((xx + yy).max(1))) as i32
}

// The same 5x5 sample pattern spans a 9x9 pixel patch in both frames.
// Subtracting the mean difference tolerates a uniform brightness change.
fn patch_score(source: &[i32; 25], target: &[u8], x: usize, y: usize) -> i32 {
    let mut sum = 0;
    let mut squares = 0;
    for row in 0..5 {
        let start = (y - RADIUS + 2 * row) * WIDTH + x - RADIUS;
        let strip = &target[start..start + 9];
        for col in 0..5 {
            let difference = source[row * 5 + col] - i32::from(strip[2 * col]);
            squares += difference * difference;
            sum += difference;
        }
    }
    squares - sum * sum / 25
}

#[derive(Clone, Copy)]
struct Match {
    x: f64,
    y: f64,
    u: f64,
    v: f64,
}

fn subpixel(left: i32, middle: i32, right: i32) -> f64 {
    let curvature = left + right - 2 * middle;
    if curvature <= 0 {
        return 0.0;
    }
    (0.5 * f64::from(left - right) / f64::from(curvature)).clamp(-0.5, 0.5)
}

fn correspondence(
    before: &[u8],
    after: &[u8],
    x: usize,
    y: usize,
    scores: &mut Vec<i32>,
) -> Option<Match> {
    let source = std::array::from_fn(|i| {
        i32::from(before[(y - RADIUS + 2 * (i / 5)) * WIDTH + x - RADIUS + 2 * (i % 5)])
    });
    let sum: i32 = source.iter().sum();
    let energy = source.iter().map(|p| p * p).sum::<i32>() - sum * sum / 25;
    if energy < 25 * 8 * 8 {
        return None;
    }
    let x0 = x.saturating_sub(SEARCH_X).max(RADIUS);
    let x1 = (x + SEARCH_X).min(WIDTH - 1 - RADIUS);
    let y0 = y.saturating_sub(SEARCH_Y).max(RADIUS);
    let y1 = (y + SEARCH_Y).min(HEIGHT - 1 - RADIUS);
    let span = x1 - x0 + 1;
    scores.clear();
    let mut best = i32::MAX;
    let mut u = x0;
    let mut v = y0;
    for row in y0..=y1 {
        for col in x0..=x1 {
            let score = patch_score(&source, after, col, row);
            scores.push(score);
            if score < best {
                best = score;
                u = col;
                v = row;
            }
        }
    }
    if best > energy / 3 || u == x0 || u == x1 || v == y0 || v == y1 {
        return None;
    }
    let i = (v - y0) * span + u - x0;
    // Require a unique match outside the winning basin, including ties on
    // repetitive textures. Search bounds also keep this check deterministic.
    for (row, strip) in scores.chunks_exact(span).enumerate() {
        let excluded = (row + y0).abs_diff(v) <= 2;
        if strip.iter().enumerate().any(|(col, &s)| {
            (!excluded || (col + x0).abs_diff(u) > 2) && s <= best + best / 2 + energy / 100
        }) {
            return None;
        }
    }
    Some(Match {
        x: x as f64 - CX,
        y: y as f64 - CY,
        u: u as f64 - CX + subpixel(scores[i - 1], best, scores[i + 1]),
        v: v as f64 - CY + subpixel(scores[i - span], best, scores[i + span]),
    })
}

#[derive(Clone, Copy)]
struct Yaw {
    // For centred coordinates x -> u, x-u = a + b*x*u.
    // a = f*tan(angle), b = tan(angle)/f.
    a: f64,
    b: f64,
    secant: f64,
}

impl Yaw {
    fn new(a: f64, b: f64) -> Option<Self> {
        let focal_squared = a / b;
        let tangent_squared = a * b;
        // Horizontal FOV about 45 to 135 degrees. Outside this interval
        // nearly uniform translations and very curved warps are unreliable.
        if !(66.0 * 66.0..=387.0 * 387.0).contains(&focal_squared)
            || !(0.00012..=0.12).contains(&tangent_squared)
        {
            return None;
        }
        Some(Self {
            a,
            b,
            secant: (1.0 + tangent_squared).sqrt(),
        })
    }

    fn error(self, p: Match) -> (f64, f64) {
        let denominator = 1.0 + self.b * p.x;
        (
            (p.x - self.a) / denominator - p.u,
            p.y * self.secant / denominator - p.v,
        )
    }

    fn inlier(self, p: Match) -> bool {
        let (ex, ey) = self.error(p);
        ex.abs() < 0.95 && ey.abs() < 0.95
    }
}

fn fit(matches: &[Match]) -> Option<f64> {
    if matches.len() < 18 {
        return None;
    }
    let mut best = None;
    let mut best_score = 0.0;
    // Deterministic two-point consensus. Testing only well-separated radial
    // positions limits ill-conditioned hypotheses.
    for (i, p) in matches.iter().enumerate() {
        for q in &matches[..i] {
            let difference = p.x * p.u - q.x * q.u;
            if difference.abs() < 4500.0 {
                continue;
            }
            let b = (p.x - p.u - (q.x - q.u)) / difference;
            let Some(model) = Yaw::new(p.x - p.u - b * p.x * p.u, b) else {
                continue;
            };
            let mut score = 0.0;
            for &m in matches {
                if model.inlier(m) {
                    let (ex, ey) = model.error(m);
                    score += 1.0 - 0.2 * (ex * ex + ey * ey);
                }
            }
            if score > best_score {
                best_score = score;
                best = Some(model);
            }
        }
    }
    let mut model = best?;
    for _ in 0..2 {
        let inliers = matches
            .iter()
            .copied()
            .filter(|&p| model.inlier(p))
            .collect::<Vec<_>>();
        let n = inliers.len() as f64;
        if inliers.len() < 18 || n < 0.63 * matches.len() as f64 {
            return None;
        }
        let mean_t = inliers.iter().map(|p| p.x * p.u).sum::<f64>() / n;
        let mean_d = inliers.iter().map(|p| p.x - p.u).sum::<f64>() / n;
        let mut variance = 0.0;
        let mut covariance = 0.0;
        for p in inliers {
            let dt = p.x * p.u - mean_t;
            variance += dt * dt;
            covariance += dt * (p.x - p.u - mean_d);
        }
        let b = covariance / variance;
        model = Yaw::new(mean_d - b * mean_t, b)?;
    }

    let inliers = matches
        .iter()
        .copied()
        .filter(|&p| model.inlier(p))
        .collect::<Vec<_>>();
    if inliers.len() < 18 || inliers.len() * 100 < 63 * matches.len() {
        return None;
    }
    let mut columns = [0; 3];
    let mut rows = [0; 2];
    let mut drift_x = [0.0; 3];
    let mut drift_y = 0.0;
    let mut curvature = 0.0_f64;
    for p in &inliers {
        let column = if p.x < -75.0 {
            0
        } else if p.x > 75.0 {
            2
        } else {
            1
        };
        let (ex, ey) = model.error(*p);
        columns[column] += 1;
        drift_x[column] += ex;
        drift_y += ey;
        if p.y < -22.0 {
            rows[0] += 1;
        }
        if p.y > 22.0 {
            rows[1] += 1;
        }
        curvature = curvature.max((model.b * p.x * p.u).abs());
    }
    if columns.iter().any(|&n| n < 4)
        || rows.iter().any(|&n| n < 4)
        || (0..3).any(|i| drift_x[i].abs() > 0.38 * f64::from(columns[i]))
        || drift_y.abs() > 0.38 * inliers.len() as f64
        || curvature < 0.95
    {
        return None;
    }
    Some(
        (model.a * model.b)
            .sqrt()
            .copysign(model.a)
            .atan()
            .to_degrees(),
    )
}

/// Signed camera yaw in degrees. Positive means the camera turned right.
/// Frames must be full, equally resized game views. Return None when texture,
/// motion or perspective is insufficient to distinguish a yaw from a pan.
pub fn rotation(before: &[u8], after: &[u8]) -> Option<f64> {
    if before.len() != WIDTH * HEIGHT || after.len() != WIDTH * HEIGHT || before == after {
        return None;
    }
    let mut matches = Vec::with_capacity(60);
    let mut scores = Vec::with_capacity((2 * SEARCH_X + 1) * (2 * SEARCH_Y + 1));
    for y in (18..HEIGHT - 10).step_by(34) {
        for x in (16..WIDTH - 9).step_by(26) {
            let mut best = (0, x, y);
            for sy in (y - 4..=y + 4).step_by(2) {
                for sx in (x - 4..=x + 4).step_by(2) {
                    let quality = corner(before, sx, sy);
                    if quality > best.0 {
                        best = (quality, sx, sy);
                    }
                }
            }
            if best.0 >= 650 {
                if let Some(m) = correspondence(before, after, best.1, best.2, &mut scores) {
                    matches.push(m);
                }
            }
        }
    }
    fit(&matches)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(x: i32, y: i32) -> f64 {
        let mut hash = (x as u32).wrapping_mul(0x165667b1) ^ (y as u32).wrapping_mul(0x9e3779b9);
        hash ^= hash >> 15;
        hash = hash.wrapping_mul(0x85ebca6b);
        f64::from(hash >> 24)
    }

    fn texture(x: f64, y: f64) -> f64 {
        let i = x.floor() as i32;
        let j = y.floor() as i32;
        let dx = x - x.floor();
        let dy = y - y.floor();
        (1.0 - dy) * ((1.0 - dx) * noise(i, j) + dx * noise(i + 1, j))
            + dy * ((1.0 - dx) * noise(i, j + 1) + dx * noise(i + 1, j + 1))
    }

    // Ray-cast an independently textured, fixed world plane at z = 1.
    // Camera orientation is a 3-D rotation before the ray-plane intersection.
    fn render(fov: f64, yaw: f64, pitch: f64) -> Vec<u8> {
        let focal = WIDTH as f64 * 0.5 / (fov.to_radians() * 0.5).tan();
        let (sy, cy) = yaw.to_radians().sin_cos();
        let (sp, cp) = pitch.to_radians().sin_cos();
        (0..WIDTH * HEIGHT)
            .map(|i| {
                let x = ((i % WIDTH) as f64 - CX) / focal;
                let y = ((i / WIDTH) as f64 - CY) / focal;
                let z_pitch = cp + sp * y;
                let z_world = cy * z_pitch - sy * x;
                let u = (cy * x + sy * z_pitch) / z_world;
                let v = (cp * y - sp) / z_world;
                (0.72 * texture(84.0 * u, 84.0 * v) + 0.28 * texture(26.0 * u, 26.0 * v)) as u8
            })
            .collect()
    }

    #[test]
    fn recovers_signed_yaw_at_unknown_focal_lengths() {
        for (fov, angle) in [
            (60.0, -4.0),
            (75.0, 3.0),
            (90.0, -7.0),
            (103.0, 5.0),
            (118.0, -2.2),
        ] {
            let before = render(fov, 0.0, 0.0);
            let after = render(fov, angle, 0.0);
            let measured = rotation(&before, &after);
            assert!(
                measured.is_some_and(|m| (m - angle).abs() < 0.17),
                "FOV {fov}, yaw {angle}, result {measured:?}"
            );
        }
    }

    #[test]
    fn tolerates_a_small_stationary_hud() {
        let mut before = render(95.0, 0.0, 0.0);
        let mut after = render(95.0, -4.0, 0.0);
        for y in 0..42 {
            for x in 0..65 {
                let i = y * WIDTH + x;
                before[i] = noise(x as i32, y as i32) as u8;
                after[i] = before[i];
            }
        }
        assert!(rotation(&before, &after).is_some_and(|m| (m + 4.0).abs() < 0.17));
    }

    #[test]
    fn rejects_translation_zoom_pitch_tiny_motion_and_unrealistic_fov() {
        let before = render(90.0, 0.0, 0.0);
        let shifted = (0..WIDTH * HEIGHT)
            .map(|i| before[i / WIDTH * WIDTH + (i % WIDTH + 12) % WIDTH])
            .collect::<Vec<_>>();
        assert_eq!(rotation(&before, &shifted), None);
        for (fov, angle, pitch) in [
            (82.0, 0.0, 0.0),
            (87.0, -4.0, 0.0),
            (90.0, 0.0, 3.0),
            (90.0, 3.0, 2.0),
            (90.0, 0.2, 0.0),
        ] {
            assert_eq!(
                rotation(&before, &render(fov, angle, pitch)),
                None,
                "{fov} {angle} {pitch}"
            );
        }
        assert_eq!(
            rotation(&render(35.0, 0.0, 0.0), &render(35.0, 3.0, 0.0)),
            None
        );
    }

    #[test]
    fn rejects_bad_sizes_low_texture_repetition_and_dominant_overlay() {
        let before = render(90.0, 0.0, 0.0);
        let after = render(90.0, 4.0, 0.0);
        assert_eq!(rotation(&before, &after[1..]), None);
        assert_eq!(rotation(&before, &before), None);
        assert_eq!(rotation(&vec![100; before.len()], &after), None);
        let mut occluded = before.clone();
        occluded[..WIDTH * 35].copy_from_slice(&after[..WIDTH * 35]);
        assert_eq!(rotation(&before, &occluded), None);
        let tiles = (0..before.len())
            .map(|i| noise((i % WIDTH % 12) as i32, (i / WIDTH % 10) as i32) as u8)
            .collect::<Vec<_>>();
        let shifted = (0..tiles.len())
            .map(|i| tiles[(i + 3) % tiles.len()])
            .collect::<Vec<_>>();
        assert_eq!(rotation(&tiles, &shifted), None);
    }
}
