//! Color math shared across the app.

/// Approximate the red, green, and blue weights of a color temperature in Kelvin,
/// each from 0.0 to 1.0. Based on Tanner Helland's widely used approximation.
pub fn kelvin_to_rgb(kelvin: f32) -> (f32, f32, f32) {
    let t = (kelvin / 100.0).clamp(10.0, 400.0);

    let red = if t <= 66.0 {
        255.0
    } else {
        329.6987 * (t - 60.0).powf(-0.1332048)
    };

    let green = if t <= 66.0 {
        99.4708 * t.ln() - 161.1196
    } else {
        288.1222 * (t - 60.0).powf(-0.0755148)
    };

    let blue = if t >= 66.0 {
        255.0
    } else if t <= 19.0 {
        0.0
    } else {
        138.5177 * (t - 10.0).ln() - 305.0448
    };

    (
        (red / 255.0).clamp(0.0, 1.0),
        (green / 255.0).clamp(0.0, 1.0),
        (blue / 255.0).clamp(0.0, 1.0),
    )
}
