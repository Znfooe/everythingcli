//! everythingcli's terminal mark and the label mark for the independent sample editor.
//! Supersample the same source for Explorer and the native window title bar.
pub fn rgba(size: u32, label: bool) -> Vec<u8> {
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let (mut inside, mut ink) = (0, 0);
            for sy in 0..4 {
                for sx in 0..4 {
                    let px = ((4 * x + sx) as f32 + 0.5) * 16.0 / size as f32;
                    let py = ((4 * y + sy) as f32 + 0.5) * 16.0 / size as f32;
                    if (px - px.clamp(15., 49.)).powi(2) + (py - py.clamp(15., 49.)).powi(2) > 225.
                    {
                        continue;
                    }
                    inside += 1;
                    let white = if label {
                        let shape = |inset: f32| {
                            px >= 11. + inset
                                && (py - 32.).abs() <= 16. - inset
                                && px + (py - 32.).abs() <= 55. - 1.35 * inset
                        };
                        (shape(0.) && !shape(5.)) || (px - 39.).powi(2) + (py - 32.).powi(2) < 12.
                    } else {
                        let arm = (py - 31.).abs();
                        (px >= 13. && arm < 14. && (px + arm - 28.).abs() < 4.)
                            || ((33.0..51.0).contains(&px) && (39.0..45.0).contains(&py))
                    };
                    ink += i32::from(white);
                }
            }
            let background = if label { [24, 98, 87] } else { [17, 102, 64] };
            pixels.extend(
                background.map(|v| ((v * (inside - ink) + 255 * ink) / inside.max(1)) as u8),
            );
            pixels.push((inside * 255 / 16) as u8);
        }
    }
    pixels
}
