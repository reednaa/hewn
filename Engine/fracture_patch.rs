pub use crate::math::*;

pub mod shaping {
    use crate::error::FastMap;
    use crate::math::*;

    /// Triangulate a section in the guide plane before lifting samples onto
    /// their chosen bonds. Only interior edges can flip. The original skin
    /// keeps its entire boundary, including thin facets and collinear points.
    #[derive(Clone, Debug, Default)]
    pub struct FracturePatch {
        pub points: Vec<V2>,
        /// Counter-clockwise corners `[a, b, c]`.
        pub faces: Vec<[i32; 3]>,
        owner: FastMap<u64, i32>,
    }
    impl FracturePatch {
        #[inline(always)] fn edge(i: i32, j: i32) -> u64 { ((i as u64) << 32) | j as u32 as u64 }
        #[inline(always)] fn cross2(a: V2, b: V2) -> f64 { a.x as f64 * b.y as f64 - a.y as f64 * b.x as f64 }
        #[inline(always)] fn side(&self, a: i32, b: i32, p: V2) -> f64 {
            let a = self.points[a as usize];
            Self::cross2(self.points[b as usize] - a, p - a)
        }
        fn set(&mut self, i: i32, a: i32, b: i32, c: i32) {
            if i as usize == self.faces.len() { self.faces.push([0; 3]); }
            self.faces[i as usize] = [a, b, c];
            for (a, b) in [(c, a), (b, c), (a, b)] { self.owner.insert(Self::edge(a, b), i); }
        }
        /// Restore the local Delaunay condition after adding p inside a face.
        fn relax(&mut self, i: i32, p: i32, a: i32, b: i32) {
            let Some(&j) = self.owner.get(&Self::edge(b, a)) else { return };
            let t = self.faces[j as usize];
            let d = if t[0] == b { t[2] } else if t[1] == b { t[0] } else { t[1] };
            let (q, v) = (self.points[p as usize], self.points[d as usize]);
            let (u, w) = (self.side(a, b, q), self.side(b, a, v));
            let (pa, pb) = (self.points[a as usize], self.points[b as usize]);
            if u <= 0. || w <= 0. || self.side(p, a, v) <= 0. || self.side(p, d, pb) <= 0. { return; }
            // Sum of cotangents is negative for an illegal diagonal.
            let test = dot(pa - q, pb - q) as f64 * w + dot(pa - v, pb - v) as f64 * u;
            if test >= -1.0e-8 * u * w { return; }
            self.owner.remove(&Self::edge(a, b));
            self.owner.remove(&Self::edge(b, a));
            self.set(i, p, a, d);
            self.set(j, p, d, b);
            self.relax(i, p, a, d);
            self.relax(j, p, d, b);
        }
        pub fn start(&mut self) -> bool {
            // A closed, star-shaped section admits a fan as the initial
            // triangulation. Open strips and folded contours keep their guide.
            if self.points.len() < 4 || distance_squared(self.points[1], self.points[self.points.len() - 1]) > 1.0e-6 { return false; }
            self.points.pop();
            let n = self.points.len() as i32;
            let mut winding = 0;
            for j in 1..n {
                let k = if j + 1 == n { 1 } else { j + 1 };
                let area = Self::cross2(self.points[j as usize], self.points[k as usize]);
                if area.abs() < 1.0e-9 || area * (winding as f64) < 0. { return false; }
                winding = if area > 0. { 1 } else { -1 };
                let (a, b) = if area > 0. { (j, k) } else { (k, j) };
                self.set(self.faces.len() as i32, 0, a, b);
            }
            true
        }
        pub fn insert(&mut self, q: V2) -> bool {
            let found = self.faces.iter().position(|&[a, b, c]| {
                let (a, b, c) = (self.points[a as usize], self.points[b as usize], self.points[c as usize]);
                !(Self::cross2(b - a, q - a) <= 1.0e-5 || Self::cross2(c - b, q - b) <= 1.0e-5 || Self::cross2(a - c, q - c) <= 1.0e-5)
            });
            let Some(i) = found else { return false };
            let [a, b, c] = self.faces[i];
            let (i, p, j) = (i as i32, self.points.len() as i32, self.faces.len() as i32);
            self.points.push(q);
            self.set(i, p, a, b);
            self.set(j, p, b, c);
            self.set(j + 1, p, c, a);
            self.relax(i, p, a, b);
            self.relax(j, p, b, c);
            self.relax(j + 1, p, c, a);
            true
        }
    }
}
