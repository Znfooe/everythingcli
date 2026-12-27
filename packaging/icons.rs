//! Write the platform installer icon from the same mark as the application.
//! rustc --edition=2024 -O packaging/icons.rs -o <temporary path>
mod logo;
use std::{env, fs, io::Write};
fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.len() == 3 && args[0] == "rgba" {
        let n = args[1].parse().expect("image size");
        assert!((16..=1024).contains(&n));
        std::io::stdout()
            .write_all(&logo::rgba(n, args[2] == "label"))
            .unwrap();
        return;
    }
    assert_eq!(
        args.len(),
        1,
        "Supply a .ico output path, or: rgba <size> <main|label>"
    );
    let sizes = [16u32, 24, 32, 48, 64];
    let mut head = vec![0u8, 0, 1, 0, sizes.len() as u8, 0];
    let mut data = Vec::new();
    for n in sizes {
        let mut dib: Vec<u8> = [40, n, 2 * n, 0x0020_0001, 0, n * n * 4, 0, 0, 0, 0]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect();
        for row in logo::rgba(n, false).chunks_exact(4 * n as usize).rev() {
            for px in row.as_chunks::<4>().0 {
                dib.extend([px[2], px[1], px[0], px[3]]);
            }
        }
        dib.resize(dib.len() + (n.div_ceil(32) * 4 * n) as usize, 0);
        head.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        head.extend((dib.len() as u32).to_le_bytes());
        head.extend(((6 + 16 * sizes.len() + data.len()) as u32).to_le_bytes());
        data.extend(dib);
    }
    head.extend(data);
    fs::write(&args[0], head).unwrap();
}
