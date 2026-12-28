// Compile this next to the unmodified ruled/grid.rs at the revision in README.md.
mod grid;

use image::GrayImage;
use std::io::Read;

fn main() {
    let mut args = std::env::args().skip(1);
    let mut dimension = || args.next().unwrap().parse::<u32>().unwrap();
    let (width, height) = (dimension(), dimension());
    assert!(width <= 12000 && height <= 12000 && width * height <= 40_000_000);
    let mut bytes = vec![0; (width * height) as usize];
    std::io::stdin().read_exact(&mut bytes).unwrap();
    let gray = GrayImage::from_raw(width, height, bytes).unwrap();
    for (panel, rows) in grid::locate(&gray).into_iter().enumerate() {
        for band in rows {
            let [x, y, r, b] = band.rect;
            let ink = usize::from(band.ink.is_some());
            println!("{panel} {} {} {x} {y} {r} {b} {ink}", band.row, band.col);
        }
    }
}
