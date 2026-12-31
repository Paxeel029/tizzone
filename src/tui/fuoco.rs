//! The flame: the fire effect of old videogames, half a character per dot, in the model's color.
use crate::modelli::Rgb;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};

pub const CENERE: Rgb = (124, 116, 104);

pub fn mescola(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    (m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}
pub fn colore(c: Rgb) -> Color { Color::Rgb(c.0, c.1, c.2) }

/// From coal (0) to full color (0.55) to almost white (1).
pub fn calore(c: Rgb, t: f32) -> Rgb {
    let scuro = mescola((24, 20, 18), c, 0.28);
    if t < 0.55 { mescola(scuro, c, t / 0.55) } else { mescola(c, (255, 250, 236), (t - 0.55) / 0.45 * 0.85) }
}

pub struct Dado(u32);
impl Dado {
    pub fn new() -> Self { Dado(std::process::id().wrapping_mul(2654435761) | 1) }
    pub fn f(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 17; self.0 ^= self.0 << 5; (self.0 >> 8) as f32 / (1 << 24) as f32 }
}

pub struct Fuoco { pub l: usize, h: usize, c: Vec<f32>, d: Dado }
impl Fuoco {
    /// `l` columns by `righe` lines of text.
    pub fn new(l: usize, righe: usize) -> Self { Fuoco { l, h: righe * 2, c: vec![0.0; l * righe * 2], d: Dado::new() } }

    /// One step. `forza` from 0 (embers) to 1 (tall flame).
    pub fn passo(&mut self, forza: f32) {
        let (l, h) = (self.l, self.h);
        for x in 0..l {
            let u = (x as f32 + 0.5) / l as f32 * 2.0 - 1.0; // the base is a bell: the sides stay cold
            self.c[(h - 1) * l + x] = ((1.0 - u * u * 1.35).max(0.0).powf(0.6) * (0.55 + 0.45 * forza) * (0.8 + 0.2 * self.d.f())).min(1.0);
        }
        // it narrows as it rises: heat pulls towards the center and the edges cool first, which makes the tip
        let perdita = 0.21 - 0.17 * forza;
        let m = (l as f32 - 1.0) / 2.0;
        for y in 0..h - 1 {
            let su = 1.0 - y as f32 / h as f32;
            for x in 0..l {
                let (u, r) = ((x as f32 - m) / (m + 0.5), self.d.f());
                let verso = if self.d.f() < 0.28 * u.abs() { -u.signum() as isize } else { 0 }; // cells at the edge sample further out, where it is cold
                let sx = (x as isize - verso + (r * 3.0) as isize - 1).clamp(0, l as isize - 1) as usize;
                self.c[y * l + x] = (self.c[(y + 1) * l + sx] - self.d.f() * (perdita + 0.42 * u * u * (0.35 + su))).max(0.0);
            }
        }
    }

    pub fn righe(&self, c: Rgb) -> Vec<Line<'static>> {
        let p = |x: usize, y: usize| { let v = self.c[y * self.l + x]; (v > 0.13).then(|| colore(calore(c, v))) };
        (0..self.h / 2).map(|r| Line::from((0..self.l).map(|x| match (p(x, r * 2), p(x, r * 2 + 1)) {
            (None, None) => Span::raw(" "),
            (Some(a), None) => Span::styled("▀", Style::new().fg(a)),
            (None, Some(b)) => Span::styled("▄", Style::new().fg(b)),
            (Some(a), Some(b)) => Span::styled("▀", Style::new().fg(a).bg(b)),
        }).collect::<Vec<_>>())).collect()
    }
}
