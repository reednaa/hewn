pub use crate::inventory::*;
pub use crate::math::*;

/// Small, original pixel silhouettes. The same glyphs appear in the pack,
/// recipe requirements and quick slots, including empty silhouettes.
#[derive(Clone)]
pub struct Sprite { pub data: [C; Sprite::N * Sprite::N] }
impl Sprite {
    pub const N: usize = 20;
    pub fn pixel(&self, x: i32, y: i32) -> C {
        let n = Self::N as i32;
        if x < 0 || y < 0 || x >= n || y >= n { 0 } else { self.data[(y * n + x) as usize] }
    }
    fn block(&mut self, x: i32, y: i32, w: i32, h: i32, c: C) {
        let n = Self::N as i32;
        for j in y..y + h { for i in x..x + w {
            if i >= 0 && j >= 0 && i < n && j < n { self.data[(j * n + i) as usize] = c; }
        } }
    }
    #[allow(clippy::too_many_arguments)]
    fn line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, thick: i32, c: C) {
        let m = max(1, max((x1 - x0).abs(), (y1 - y0).abs()));
        for k in 0..=m {
            let at = |d: i32| ((d * k) as f32 / m as f32).round() as i32;
            self.block(x0 + at(x1 - x0), y0 + at(y1 - y0), thick, thick, c);
        }
    }
    fn ring(&mut self, x: i32, y: i32, rx: i32, ry: i32, c: C, high: C) {
        const M: i32 = 22;
        for i in 0..M {
            let (a, b) = (TAU * i as f32 / M as f32, TAU * (i + 1) as f32 / M as f32);
            let px = |t: f32| (x as f32 + (rx as f32 * t.cos()).round()) as i32;
            let py = |t: f32| (y as f32 + (ry as f32 * t.sin()).round()) as i32;
            self.line(px(a), py(a), px(b), py(b), 1, if a.sin() < -0.23 { high } else { c });
        }
    }
    pub fn new(kind: Item) -> Sprite {
        const BROWN: C = 0x75412e;
        const RED: C = 0xbd6540;
        const OAK: C = 0xd88c49;
        const LIGHT: C = 0xffcd7e;
        const CREAM: C = 0xffedb0;
        const BLUE: C = 0x485275;
        const SLATE: C = 0x829aba;
        const SKY: C = 0xc6deeb;
        const WHITE: C = 0xf3fff7;
        const STRAW: C = 0xeeb452;
        let mut s = Sprite { data: [0; Self::N * Self::N] };
        match kind {
            Item::Stick => {
                s.line(3, 15, 15, 3, 3, BROWN); s.line(3, 15, 15, 3, 2, OAK);
                s.line(2, 15, 12, 5, 1, LIGHT); s.line(9, 9, 8, 4, 2, BROWN); s.line(9, 9, 8, 4, 1, OAK);
                s.block(15, 3, 2, 2, CREAM); s.block(8, 4, 1, 1, CREAM);
            }
            Item::Log => {
                for i in 0..8 {
                    s.line(1 + i, 10 + i, 10 + i, 2 + i, 2, if i < 2 { LIGHT } else if i < 4 { OAK } else if i < 6 { RED } else { BROWN });
                }
                s.line(7, 7, 10, 4, 1, BROWN); s.line(12, 10, 15, 7, 1, BROWN);
                s.block(2, 10, 7, 7, OAK); s.block(3, 9, 5, 9, BROWN); s.block(1, 11, 9, 5, BROWN);
                s.block(3, 10, 5, 7, LIGHT); s.block(2, 11, 7, 5, LIGHT);
                s.ring(5, 13, 2, 2, OAK, CREAM); s.block(5, 13, 1, 1, BROWN);
            }
            Item::Stone => {
                for j in 0..12 {
                    let (a, b) = (max(0, 5 - j), max(0, j - 7));
                    s.block(2 + a + b, j + 4, 16 - a - b * 2, if j == 11 { 2 } else { 1 }, BLUE);
                    if j < 9 { s.block(2 + a, j + 4, 10 - a + j / 2, 1, SLATE); }
                    if j < 6 { s.block(2 + a, j + 4, 8 - a, 1, SKY); }
                }
                s.line(7, 4, 11, 4, 1, WHITE); s.line(4, 12, 13, 8, 1, SKY);
            }
            Item::Assembly => {
                for i in 0..11 {
                    s.block(3 + i, 15 - i - (i / 2), 13 - i, 1 + i / 2, BLUE);
                    s.block(3 + i, 14 - i - i / 2, 10 - i / 2, 1 + i / 2, SLATE);
                    s.block(3 + i, 13 - i - i / 2, 3, 2, SKY);
                }
                s.line(3, 14, 15, 2, 1, WHITE); s.line(8, 13, 12, 8, 1, SKY);
            }
            Item::Fibre => {
                for i in 0..4 {
                    let (x, y) = (2 + i * 4, if i % 2 != 0 { 4 } else { 7 });
                    s.line(x + 1, y, 10, 17, 1, if i % 2 != 0 { STRAW } else { 0x8cba61 });
                    s.block(x, y - 3, 3, 5, 0x65a7f1); s.block(x - 1, y - 2, 5, 3, 0x86cef5);
                    s.block(x + 1, y - 2, 1, 1, CREAM); s.block(x, y - 3, 2, 1, SKY);
                }
                s.block(7, 13, 6, 2, LIGHT); s.block(8, 15, 4, 1, BROWN);
            }
            Item::Cord => {
                s.line(3, 11, 8, 16, 2, OAK); s.line(7, 16, 15, 16, 1, LIGHT);
                s.block(14, 14, 3, 3, OAK);
                for j in (0..=6).rev() {
                    s.ring(8, 7 + j / 2, 6 - j / 4, 4, OAK, STRAW);
                    if j % 3 == 0 { s.ring(8, 6 + j / 2, 6 - j / 4, 4, RED, CREAM); }
                }
                s.line(13, 5, 16, 11, 2, STRAW); s.block(16, 11, 2, 3, LIGHT);
            }
            Item::Bow => {
                s.line(2, 16, 16, 2, 1, CREAM);
                s.line(1, 15, 4, 16, 2, BROWN); s.line(4, 16, 11, 14, 2, OAK);
                s.line(10, 14, 14, 10, 2, LIGHT); s.line(14, 10, 16, 4, 2, OAK);
                s.line(16, 4, 16, 1, 2, BROWN); s.line(11, 14, 14, 11, 2, RED);
                s.block(4, 15, 3, 1, LIGHT); s.block(16, 3, 1, 4, LIGHT);
                s.line(8, 8, 14, 14, 1, OAK); s.block(7, 7, 3, 2, SKY);
            }
            Item::Arrow => {
                s.line(3, 16, 14, 5, 2, BROWN); s.line(3, 16, 14, 5, 1, LIGHT);
                s.block(2, 13, 3, 5, RED); s.block(3, 15, 4, 3, OAK); s.line(3, 16, 6, 13, 1, CREAM);
                s.line(11, 4, 15, 8, 1, BLUE); s.line(12, 4, 16, 7, 2, SLATE); s.block(14, 3, 3, 3, SKY);
                s.block(16, 2, 2, 2, WHITE);
            }
            Item::Axe | Item::Pick | Item::Spade => {
                s.line(2, 16, 13, 5, 2, BROWN); s.line(2, 16, 13, 5, 1, LIGHT);
                s.line(2, 16, 5, 13, 2, RED);
                if kind == Item::Axe {
                    s.line(8, 4, 14, 10, 4, BLUE); s.line(7, 4, 13, 10, 3, SLATE);
                    s.line(10, 4, 15, 9, 2, SKY); s.line(6, 6, 11, 11, 2, WHITE);
                    s.line(14, 4, 11, 7, 2, BROWN); s.line(11, 5, 14, 8, 1, STRAW);
                } else if kind == Item::Pick {
                    s.line(4, 2, 10, 3, 2, SLATE); s.line(9, 3, 15, 9, 3, BLUE);
                    s.line(9, 3, 15, 9, 2, SKY); s.line(16, 9, 17, 15, 1, SLATE);
                    s.block(11, 5, 3, 3, BROWN); s.line(11, 6, 12, 7, 1, STRAW);
                } else {
                    s.line(9, 6, 13, 10, 3, BLUE); s.line(12, 3, 16, 7, 2, SLATE);
                    s.line(10, 6, 13, 3, 3, SKY); s.line(13, 9, 16, 6, 2, SLATE);
                    s.block(15, 2, 3, 5, WHITE); s.block(12, 2, 5, 1, WHITE);
                    s.line(9, 8, 11, 10, 1, STRAW);
                }
            }
            Item::Pack => {
                s.block(6, 2, 8, 15, BROWN); s.block(5, 4, 10, 13, RED); s.block(3, 8, 14, 8, OAK);
                s.block(4, 4, 12, 4, STRAW); s.block(5, 4, 10, 1, CREAM);
                s.block(3, 9, 14, 1, BROWN); s.block(4, 12, 12, 1, LIGHT);
                for i in [6, 12] {
                    s.block(i, 4, 2, 14, BROWN); s.block(i, 8, 2, 2, LIGHT); s.block(i, 4, 1, 3, RED);
                }
                s.block(8, 11, 4, 4, RED); s.block(8, 11, 4, 1, STRAW);
            }
            Item::Count => {
                for i in 0..4i32 {
                    s.block(4 + i * 3, 2 + (1 - i).abs(), 2, 10, BROWN);
                    s.block(4 + i * 3, 2 + (1 - i).abs(), 2, 8, LIGHT);
                }
                s.block(4, 9, 11, 6, OAK); s.block(5, 9, 9, 4, LIGHT); s.line(14, 12, 16, 8, 2, LIGHT);
                s.block(6, 15, 7, 3, RED);
            }
        }
        let original = s.data;
        let n = Self::N;
        for j in 1..n - 1 { for i in 1..n - 1 {
            let k = i + n * j;
            if original[k] == 0 && (original[k - 1] != 0 || original[k + 1] != 0 || original[k + n] != 0 || original[k - n] != 0) {
                s.data[k] = 0x211b25;
            }
        } }
        s
    }
}
