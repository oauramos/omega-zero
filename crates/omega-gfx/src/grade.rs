/// The last step: white at about 3000 K, on a panel whose own white is 6500 K.
const WARMEST: [f32; 3] = [1.0, 0.72, 0.43];

pub const BLUE_LIGHT_MAX: u8 = 9;

pub fn blue_light_gain(step: u8) -> [f32; 3] {
    let t = step.min(BLUE_LIGHT_MAX) as f32 / BLUE_LIGHT_MAX as f32;
    let mut gain = [1.0f32; 3];
    for (g, warm) in gain.iter_mut().zip(WARMEST) {
        *g = 1.0 + (warm - 1.0) * t;
    }
    gain
}
