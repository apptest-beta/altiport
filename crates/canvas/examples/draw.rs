//! Draws an SVG to a PNG.      node scripts/q.mjs run canvas draw in.svg out.png [font folder] [font file]
use canvas::{Canvas, Fonts, Painter};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect(); let c = Canvas::new((1024, 1024), (1024.0, 1024.0), Fonts::new(a.get(2).map(|f| f.into()).into_iter().collect())); c.set_back("#000000");
    let face = a.get(3).cloned().unwrap_or_default(); let t = std::time::Instant::now(); if let Err(e) = c.root.svg(&std::fs::read_to_string(&a[0]).unwrap(), &|_, _, _| face.clone()) { println!("{e}") } println!("read in {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
    let mut p = Painter::default(); let l = c.list(1.0); p.paint(&l); let t = std::time::Instant::now(); let px = p.paint(&l).to_vec(); println!("{} shapes drawn in {:.1} ms", l.items.len(), t.elapsed().as_secs_f64() * 1e3); image::RgbaImage::from_raw(l.size.0, l.size.1, px).unwrap().save(&a[1]).unwrap()
}
