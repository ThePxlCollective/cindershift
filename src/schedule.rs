//! Turns the user's daily curves into "what should the screen look like right now".
//!
//! A curve is a handful of points across a 24 hour day, for example "neutral at
//! noon, warm by late evening". Cindershift reads the value for the current time
//! by drawing a straight line between the two nearest points. The day wraps, so
//! the stretch from the last point of the night to the first point of the morning
//! is measured across midnight.

/// One point on a daily curve: a time of day and the value the curve should hit
/// at that time. `hour` runs from 0.0 to 24.0. `value` means Kelvin for the
/// warmth curve and 0.0 to 1.0 for the brightness curve.
#[derive(Clone, Copy, Debug)]
pub struct Point {
    pub hour: f32,
    pub value: f32,
}

/// A daily curve, kept sorted by time so reading a value stays simple.
#[derive(Clone, Debug)]
pub struct Curve {
    points: Vec<Point>,
}

impl Curve {
    /// Build a curve from `(hour, value)` pairs. The points are sorted here once
    /// so the rest of the code can trust the order. A curve needs at least one
    /// point, since an empty curve has no meaning.
    pub fn new(points: Vec<(f32, f32)>) -> Self {
        assert!(!points.is_empty(), "a curve needs at least one point");
        let mut points: Vec<Point> = points
            .into_iter()
            .map(|(hour, value)| Point { hour, value })
            .collect();
        points.sort_by(|a, b| a.hour.partial_cmp(&b.hour).expect("hours are real numbers"));
        Curve { points }
    }

    pub fn points(&self) -> &[Point] {
        &self.points
    }

    /// Move a control point by index. The hour is clamped between its neighbors
    /// so the sorted order is always preserved and the index stays valid mid-drag.
    ///
    /// Part of the multi-point curve-editing API. The `Curve` type already
    /// supports editing; there is no curve-editor UI yet, so these are unused on
    /// the shipping Windows build and covered only by unit tests for now.
    #[allow(dead_code)]
    pub fn drag_point(&mut self, index: usize, hour: f32, value: f32) {
        if index >= self.points.len() {
            return;
        }
        let min_h = if index > 0 {
            self.points[index - 1].hour + 0.05
        } else {
            0.0
        };
        let max_h = if index + 1 < self.points.len() {
            self.points[index + 1].hour - 0.05
        } else {
            24.0
        };
        self.points[index].hour = hour.clamp(min_h, max_h);
        self.points[index].value = value;
    }

    /// Add a point at the given time and value, keeping the list sorted.
    #[allow(dead_code)] // curve-editing API; no editor UI yet (see drag_point)
    pub fn add_point(&mut self, hour: f32, value: f32) {
        self.points.push(Point { hour, value });
        self.points
            .sort_by(|a, b| a.hour.partial_cmp(&b.hour).expect("hours are real numbers"));
    }

    /// Remove the point at `index`. Does nothing if only one point remains.
    #[allow(dead_code)] // curve-editing API; no editor UI yet (see drag_point)
    pub fn remove_point(&mut self, index: usize) {
        if self.points.len() > 1 {
            self.points.remove(index);
        }
    }

    /// The curve's value at a given time of day, where `hour` is 0.0 to 24.0.
    pub fn value_at(&self, hour: f32) -> f32 {
        let points = &self.points;
        if points.len() == 1 {
            return points[0].value;
        }

        // Find the first point that sits later in the day than the time we want.
        // When there is one, and it is not the very first point, the time falls
        // neatly between it and the point before it.
        match points.iter().position(|p| p.hour > hour) {
            Some(index) if index > 0 => {
                let before = points[index - 1];
                let after = points[index];
                let progress = (hour - before.hour) / (after.hour - before.hour);
                lerp(before.value, after.value, progress)
            }
            // Otherwise the time is before the first point or after the last one.
            // Either way we are in the stretch that wraps across midnight, between
            // the final point of the day and the first point of the next.
            _ => {
                let last = points[points.len() - 1];
                let first = points[0];
                let span = (24.0 - last.hour) + first.hour;
                let into_span = if hour >= last.hour {
                    hour - last.hour
                } else {
                    (24.0 - last.hour) + hour
                };
                lerp(last.value, first.value, into_span / span)
            }
        }
    }
}

/// The warmth and brightness the screen should be showing at a moment in time.
#[derive(Clone, Copy, Debug)]
pub struct ScreenTarget {
    pub warmth_kelvin: f32,
    pub brightness: f32,
}

/// Generate warmth and brightness curves anchored to actual sunrise and sunset.
///
/// Produces a standard circadian pattern that transitions smoothly around the
/// provided solar times. Both hours are fractional local time (0.0 = midnight,
/// 6.5 = 06:30). The curve keeps daylight colour and full brightness through the
/// day and eases into warm, dim night lighting around the transitions.
pub fn location_curves(sunrise_hour: f32, sunset_hour: f32) -> (Curve, Curve) {
    // Compute transition anchor points, guarding against degenerate ranges.
    let pre_dawn = (sunrise_hour - 1.5).clamp(0.05, 23.9);
    let post_rise = (sunrise_hour + 0.75).clamp(0.05, 23.9);
    let pre_set = (sunset_hour - 0.75).max(post_rise + 0.1).clamp(0.05, 23.9);
    let post_set = (sunset_hour + 1.5).clamp(0.05, 23.9);

    let warmth = Curve::new(vec![
        (0.0, 1900.0),
        (pre_dawn, 1900.0),
        (post_rise, 6500.0),
        (pre_set, 6500.0),
        (sunset_hour, 4000.0),
        (post_set, 2700.0),
    ]);
    let brightness = Curve::new(vec![
        (0.0, 0.30),
        (pre_dawn, 0.30),
        (post_rise, 1.00),
        (pre_set, 1.00),
        (sunset_hour, 0.70),
        (post_set, 0.40),
    ]);
    (warmth, brightness)
}

/// Read both curves at the same moment to get the full target for that time.
pub fn target_at(warmth: &Curve, brightness: &Curve, hour: f32) -> ScreenTarget {
    ScreenTarget {
        warmth_kelvin: warmth.value_at(hour),
        brightness: brightness.value_at(hour),
    }
}

/// A straight line between `a` and `b`. A `t` of 0.0 gives `a`, 1.0 gives `b`.
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lands_on_the_points_it_was_given() {
        let curve = Curve::new(vec![(6.0, 6500.0), (22.0, 2700.0)]);
        assert_eq!(curve.value_at(6.0), 6500.0);
        assert_eq!(curve.value_at(22.0), 2700.0);
    }

    #[test]
    fn sits_halfway_between_two_points() {
        let curve = Curve::new(vec![(0.0, 0.0), (10.0, 100.0)]);
        assert_eq!(curve.value_at(5.0), 50.0);
    }

    #[test]
    fn wraps_across_midnight() {
        // From 22:00 at value 0 to 02:00 at value 4 is a four hour span, so
        // midnight, two hours in, should read exactly halfway at 2.
        let curve = Curve::new(vec![(22.0, 0.0), (2.0, 4.0)]);
        assert_eq!(curve.value_at(0.0), 2.0);
    }

    #[test]
    fn single_point_curve_always_returns_that_value() {
        let curve = Curve::new(vec![(6.0, 5000.0)]);
        assert_eq!(curve.value_at(0.0), 5000.0);
        assert_eq!(curve.value_at(6.0), 5000.0);
        assert_eq!(curve.value_at(23.9), 5000.0);
    }

    #[test]
    fn unsorted_input_gets_sorted() {
        let curve = Curve::new(vec![(20.0, 100.0), (8.0, 0.0)]);
        assert_eq!(curve.points()[0].hour, 8.0);
        assert_eq!(curve.points()[1].hour, 20.0);
        assert_eq!(curve.value_at(8.0), 0.0);
        assert_eq!(curve.value_at(20.0), 100.0);
    }

    #[test]
    fn drag_point_clamps_to_neighbor_bounds() {
        let mut curve = Curve::new(vec![(4.0, 0.0), (8.0, 1.0), (20.0, 0.5)]);
        // Middle point should not cross either neighbor
        curve.drag_point(1, 2.0, 1.0); // try to drag before first point
        assert!(curve.points()[1].hour > curve.points()[0].hour);
        curve.drag_point(1, 22.0, 1.0); // try to drag past last point
        assert!(curve.points()[1].hour < curve.points()[2].hour);
    }

    #[test]
    fn add_point_maintains_sorted_order() {
        let mut curve = Curve::new(vec![(6.0, 0.0), (18.0, 1.0)]);
        curve.add_point(12.0, 0.5);
        let hours: Vec<f32> = curve.points().iter().map(|p| p.hour).collect();
        assert_eq!(hours, vec![6.0, 12.0, 18.0]);
    }

    #[test]
    fn remove_point_protects_last_point() {
        let mut curve = Curve::new(vec![(12.0, 1.0)]);
        curve.remove_point(0);
        assert_eq!(curve.points().len(), 1);
    }

    #[test]
    fn location_curves_warm_at_night_bright_at_midday() {
        let (warmth, brightness) = location_curves(7.0, 20.0);
        // Pre-dawn should be warm
        assert!(
            warmth.value_at(4.0) < 3000.0,
            "pre-dawn warmth should be warm"
        );
        // Mid-morning should be close to daylight
        assert!(warmth.value_at(10.0) > 5000.0, "daytime should be daylight");
        // After sunset warmth should drop
        assert!(warmth.value_at(22.5) < 3500.0, "post-sunset should be warm");
        // Full brightness during the day
        assert!(
            brightness.value_at(12.0) > 0.9,
            "midday should be full brightness"
        );
        // Dim at night
        assert!(brightness.value_at(3.0) < 0.5, "night should be dim");
    }

    #[test]
    fn location_curves_handle_early_sunrise() {
        // Very early sunrise (polar-adjacent summer); should not panic or produce
        // degenerate points.
        let (warmth, brightness) = location_curves(3.0, 22.0);
        assert!(warmth.points().len() >= 2);
        assert!(brightness.points().len() >= 2);
        assert!(brightness.value_at(12.0) > 0.5);
    }
}
