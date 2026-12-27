//! The Netuner mark (assets/netuner.svg), drawn as ARGB32 for the tray.
fn segment(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}

const STROKES: [&[(f32, f32)]; 3] = [
    &[(12.0, 46.0), (12.0, 20.0), (26.0, 46.0), (26.0, 20.0)],
    &[(33.0, 20.0), (40.0, 20.0), (43.0, 23.0), (43.0, 46.0)],
    &[(53.0, 20.0), (46.0, 20.0), (43.0, 23.0)],
];

pub fn draw(size: i32, merging: bool) -> Vec<u8> {
    let shade = if merging { 255 } else { 125 };
    let scale = size as f32 / 48.0;
    let mut data = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let p = ((x as f32 + 0.5) / scale + 8.5, (y as f32 + 0.5) / scale + 9.0);
            // N, then a T whose two arms merge into one stem. Matches the SVG path.
            let mark = STROKES.iter().flat_map(|line| line.windows(2))
                .map(|w| segment(p, w[0], w[1]) - 3.25).fold(f32::MAX, f32::min);
            let alpha = ((0.5 - mark * scale).clamp(0.0, 1.0) * 255.0) as u8;
            data.extend([alpha, shade, shade, shade]);
        }
    }
    data
}
