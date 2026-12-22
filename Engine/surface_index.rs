pub use crate::shaping::*;

#[derive(Clone, Copy, Debug)]
struct Range { lo: V3, hi: V3, first: i32, end: i32 }
impl Range {
    #[inline(always)] fn outside(&self, a: V3, b: V3) -> bool { self.hi.lt(a).any() || self.lo.gt(b).any() }
}
#[derive(Clone, Copy, Debug)]
struct Node { range: Range, left: i32, right: i32 }

/// Read-only ranges of contiguous faces. A BVH query can be shared by
/// a swept edge, an arrow and the many samples on a moving trunk. Face
/// addresses still refer to the original placement even after partitioning.
#[derive(Clone, Debug, Default)]
pub struct SurfaceIndex { ranges: Vec<Range>, nodes: Vec<Node>, revision: Option<i32> }
impl SurfaceIndex {
    fn branch(&mut self, first: usize, end: usize) -> i32 {
        let index = self.nodes.len();
        let span = &mut self.ranges[first..end];
        let (mut low, mut high) = (span[0].lo, span[0].hi);
        for r in &span[1..] { low = vmin(low, r.lo); high = vmax(high, r.hi); }
        self.nodes.push(Node { range: Range { lo: low, hi: high, first: first as i32, end: end as i32 }, left: -1, right: -1 });
        if end - first > 5 {
            let size = high - low;
            let mut axis = if size.x > size.y { 0 } else { 1 };
            if size.z > size[axis] { axis = 2; }
            let mid = (first + end) / 2;
            let middle = |r: &Range| r.lo[axis] + r.hi[axis];
            span.select_nth_unstable_by(mid - first, |a, b| middle(a).total_cmp(&middle(b)).then(a.first.cmp(&b.first)));
            let (left, right) = (self.branch(first, mid), self.branch(mid, end));
            self.nodes[index].left = left;
            self.nodes[index].right = right;
        }
        index as i32
    }
    fn query(&self, index: i32, lo: V3, hi: V3, visit: &mut impl FnMut(i32, i32)) {
        let node = &self.nodes[index as usize];
        if node.range.outside(lo, hi) { return; }
        if node.left >= 0 {
            self.query(node.left, lo, hi, visit);
            self.query(node.right, lo, hi, visit);
        } else {
            for span in &self.ranges[node.range.first as usize..node.range.end as usize] {
                if !span.outside(lo, hi) { visit(span.first, span.end); }
            }
        }
    }
    /// Rebuild if `stamp` differs from the previous one.
    pub fn fit(&mut self, mesh: &Mesh, stamp: i32) {
        if self.revision.unwrap_or(-1) == stamp { return; }
        self.ranges.clear();
        self.nodes.clear();
        for (i, run) in mesh.v.chunks(24).enumerate() {
            let mut cuboid = shaping::Extents::default();
            for v in run { cuboid.add(v.pos()); }
            let first = i * 24;
            self.ranges.push(Range { lo: cuboid.lo, hi: cuboid.hi, first: first as i32, end: (first + run.len()) as i32 });
        }
        if !self.ranges.is_empty() { self.branch(0, self.ranges.len()); }
        self.revision = Some(stamp);
    }
    /// `f(first, end)` for each run of vertices whose bounds meet the box.
    #[inline] pub fn visit(&self, lo: V3, hi: V3, mut f: impl FnMut(i32, i32)) {
        if !self.nodes.is_empty() { self.query(0, lo, hi, &mut f); }
    }
}
