pub use crate::housing_parts::*;

pub mod house_art {
    use super::*;
    use super::shaping::{self, Frame};

    pub const R: f32 = HousePlan::RADIUS;
    pub const EAVE: f32 = HousePlan::EAVE;
    pub const DOORWAY: f32 = HousePlan::DOOR_HALF;
    pub const REACH: f32 = R + HousePlan::OVERHANG;
    pub const RIDGE: f32 = EAVE + 0.782;
    pub const SKIRT: f32 = EAVE;
    pub const POST_OFFSET: f32 = R - 0.103;

    /// Retain the exact world-to-specimen mapping for an impact. No nearest
    /// part guess is needed, even where a lashing crosses several rods.
    #[derive(Clone, Copy, Debug)]
    pub struct Member { pub id: u64, pub pose: Frame, pub first: i32, pub end: i32, pub house: i32, pub slot: i32 }

    pub struct Assembly<'a> { pub mesh: &'a mut Mesh, pub members: Option<&'a mut Vec<Member>>, pub house: i32, pub slot: i32 }
    impl<'a> Assembly<'a> {
        /// Geometry alone, without a record of its members.
        pub fn new(mesh: &'a mut Mesh) -> Assembly<'a> { Assembly { mesh, members: None, house: -1, slot: -1 } }
        pub fn listed(mesh: &'a mut Mesh, members: &'a mut Vec<Member>, house: i32, slot: i32) -> Assembly<'a> { Assembly { mesh, members: Some(members), house, slot } }
        fn note(&mut self, a: &Artifact, f: &Frame, first: usize) {
            let end = self.mesh.v.len() as i32;
            if let Some(list) = &mut self.members { list.push(Member { id: a.id, pose: *f, first: first as i32, end, house: self.house, slot: self.slot }); }
        }
        pub fn put(&mut self, a: &Artifact, f: &Frame) {
            let start = self.mesh.v.len();
            shaping::rigid(self.mesh, &a.shape, f);
            self.note(a, f, start);
        }
    }

    pub fn piece(stock: &Stock, kind: Item, index: i32) -> &Artifact {
        // A plan is validated as a complete assembly before any rendering.
        stock.iter().filter(|a| a.item == kind).nth(index as usize).expect("incomplete house plan")
    }
    pub fn stem(a: &Artifact, y: f32) -> V3 {
        let (mut nearest, mut best) = (v3(0., y, 0.), f32::INFINITY);
        for l in &a.shape.limbs {
            if l.role != TreeRole::Trunk { continue; }
            let span = l.b.y - l.a.y;
            let t = if span.abs() < 1.0e-7 { 0. } else { saturate((y - l.a.y) / span) };
            let p = blend(l.a, l.b, t);
            let diff = (p.y - y).abs();
            if diff < best { best = diff; nearest = p; }
            if diff < 0.0001 { break; }
        }
        nearest
    }

    /// A rigid fit maps the two actual shaft contacts to their seats. Searching
    /// the axis of the bent pole preserves the full length and all side branches.
    #[derive(Clone, Copy)]
    pub struct Pole<'a> { pub source: &'a Artifact, pub frame: Frame }
    impl Pole<'_> {
        pub fn at(&self, y: f32) -> V3 { self.frame.point(stem(self.source, y)) }
        pub fn at_point(&self, q: V3) -> V3 { self.at(dot(q - self.frame.origin, self.frame.y)) }
        pub fn at_height(&self, y: f32) -> V3 {
            let t = (y - self.frame.origin.y) / self.frame.y.y;
            let range = self.source.length * 0.5 - 0.065;
            let t = clamp(t, -range, range);
            let q = self.at(t);
            self.at(clamp(t + (y - q.y) / self.frame.y.y, -range, range))
        }
        pub fn radius(&self) -> f32 { self.source.diameter * 0.5 }
    }
    fn direction(origin: V3, axis: V3, brush: V3) -> Frame {
        let x = cross(axis, brush);
        shaping::along_ref(origin, axis, if length_squared(x) < 1.0e-8 { X } else { unit(x) })
    }
    fn fit_to(src: &Frame, dst: &Frame) -> Frame {
        let rotate = |v: V3| dst.x * dot(v, src.x) + dst.y * dot(v, src.y) + dst.z * dot(v, src.z);
        Frame { origin: dst.origin - rotate(src.origin), x: rotate(X), y: rotate(Y), z: rotate(Z) }
    }
    /// The two contacts on the shaft that are `target` apart, as a frame.
    fn chord(a: &Artifact, target: f32) -> Frame {
        let (mut lo, mut hi) = (0f32, 0.5 * a.length);
        for _ in 0..12 {
            let mid = (lo + hi) * 0.5;
            if distance(stem(a, -mid), stem(a, mid)) < target { lo = mid; } else { hi = mid; }
        }
        let (l, u) = (stem(a, -hi), stem(a, hi));
        let d = u - l;
        direction((l + u) * 0.5, if length_squared(d) > 1.0e-8 { d } else { Y }, Z)
    }
    pub fn span_pose(a: &Artifact, left: V3, right: V3, brush: V3) -> Pole<'_> {
        let dst = direction((left + right) * 0.5, right - left, brush);
        Pole { source: a, frame: fit_to(&chord(a, distance(left, right)), &dst) }
    }
    fn span<'a>(g: &mut Assembly, a: &'a Artifact, left: V3, right: V3, brush: V3) -> Pole<'a> {
        let result = span_pose(a, left, right, brush);
        g.put(a, &result.frame);
        result
    }
    fn tie(g: &mut Assembly, cord: &Artifact, q: V3, axis: V3, radius: f32, width: f32) {
        let f = shaping::along_ref(q, axis, X);
        let start = g.mesh.v.len();
        workshop::binding(g.mesh, cord, &f, radius, width);
        g.note(cord, &f, start);
    }
    fn brush(g: &mut Assembly, a: &Artifact, grip: V3, axis: V3, outward: V3, portion: f32) {
        let mut frame = direction(grip, axis, outward);
        frame.origin -= frame.y * (a.length * portion);
        g.put(a, &frame);
    }

    pub fn site(p: &HousePlan, x: f32, z: f32, side: i32, h: f32) -> V3 {
        let q = p.world(x, z, side);
        up(q, p.grade(q) + h)
    }
    #[inline] fn sign(right: bool) -> f32 { if right { 1. } else { -1. } }

    /// The same frames place the uprights, find the gate pivot and support
    /// the roof. A shift in a particular post's centreline moves all three.
    pub fn post(p: &HousePlan, side: i32, k: i32) -> Pole<'_> {
        let a = piece(&p.stock[side as usize + 1], Item::Log, k);
        let door = p.panels[side as usize] == HousePart::Door;
        let s = sign(k != 0);
        let (right, out) = (up(p.right(side), 0.), up(p.front(side), 0.));
        let foot = site(p, s * if door { DOORWAY } else { POST_OFFSET }, R, side, -0.137);
        let twigs = if door { right * s + out * 0.26 } else { out + right * (s * 0.29) };
        let across = up(p.right(0), 0.);
        let offset = dot(foot.xz() - p.center, p.right(0));
        let mut axis = Y - across * (offset * if door { 0.073 } else { 0.143 } / R);
        if !door { axis -= out * 0.031; }
        let mut frame = direction(V3::ZERO, axis, twigs);
        frame.origin = foot - frame.direction(stem(a, -0.5 * a.length));
        Pole { source: a, frame }
    }

    struct Roll { loss: f32, obstruction: f32, pose: Frame }
    /// Roll the intact sill in its seats. Side shoots should rest above
    /// the soil and leave an ankle-high crossing in the middle, even
    /// if this side is later chosen for a second gate.
    fn roll_sill(p: &HousePlan, a: &Artifact, s: f32, start: V3, end: V3, best: &mut Roll) {
        let shaft = chord(a, distance(start, end));
        let (right, front) = (p.right(0), p.front(0));
        for j in 0..32 {
            let angle = j as f32 * TAU / 32.;
            let twigs = up(right * (s * angle.cos()), angle.sin());
            let pose = fit_to(&shaft, &direction((start + end) * 0.5, end - start, twigs));
            let (mut loss, mut excess) = (0.005 * (1. - angle.cos()), 0f32);
            for limb in &a.shape.limbs {
                if limb.role == TreeRole::Foliage { continue; }
                let (u, v) = (pose.point(limb.a), pose.point(limb.b));
                let (zu, zv) = (dot(u.xz() - p.center, front), dot(v.xz() - p.center, front));
                let width = HousePlan::BODY_RADIUS + 0.096 + max(limb.r0, limb.r1);
                let crosses = min(zu, zv) <= width && max(zu, zv) >= -width;
                for (q, radius) in [(u, limb.r0), (v, limb.r1)] {
                    let h = q.y - p.grade(q.xz());
                    loss += sq(min(0., h - radius + 0.043));
                    if crosses {
                        let x = dot(q.xz() - p.center, right);
                        for d in [-0.21f32, 0.21] { excess = max(excess, q.y + radius - p.grade(p.world(x + d, 0., 0)) - 0.241); }
                    }
                }
            }
            // Keep a continuous walking line across the whole stem,
            // including a fork that enters between its endpoints.
            // A clear crossing always wins over a prettier roll.
            if excess < best.obstruction || (excess == best.obstruction && loss < best.loss) { *best = Roll { loss, obstruction: excess, pose }; }
        }
    }
    pub fn deck(g: &mut Assembly, p: &HousePlan) {
        for i in 0..4 {
            let Some(rock) = p.fitted(0, Item::Stone, i) else { continue };
            let bounds = shaping::bounds(&rock.shape);
            let q = up(p.post(i), p.ground[i as usize] - bounds.lo.y * 0.82);
            g.put(rock, &shaping::along_ref(q, Y, up(p.right(i), 0.)));
        }
        for i in 0..2 {
            let s = sign(i != 0);
            let Some(a) = p.fitted(0, Item::Log, i) else { continue };
            let x = s * (POST_OFFSET + a.diameter * 0.48);
            let mut left = site(p, x, -POST_OFFSET, 0, a.diameter * 0.407);
            let mut right = site(p, x, POST_OFFSET, 0, a.diameter * 0.407);
            // A short bucked length chocks the downhill end of its sill.
            let fraction = 0.93 * a.length / distance(left, right);
            if fraction < 1. {
                if left.y < right.y { right = blend(left, right, fraction); } else { left = blend(right, left, fraction); }
            }
            let mut best = Roll { loss: f32::INFINITY, obstruction: f32::INFINITY, pose: Frame::default() };
            roll_sill(p, a, s, left, right, &mut best);
            if best.obstruction > 0. {
                // Reverse a forked sill, or shift the surplus length along
                // both bearings while keeping the complete stem intact.
                roll_sill(p, a, s, right, left, &mut best);
                let spare = 0.5 * (a.length - distance(left, right)) - 0.08;
                for fraction in [-0.5f32, 0.5, -1., 1.] {
                    if best.obstruction <= 0. || spare <= 0. { break; }
                    let d = unit(right - left) * (fraction * spare);
                    roll_sill(p, a, s, left + d, right + d, &mut best);
                }
            }
            g.put(a, &best.pose);
        }
    }

    #[derive(Clone, Copy, Debug)]
    pub struct Gate { pub pivot: V3, pub hinge: V3, pub x: V3, pub y: V3, pub z: V3, pub collar: f32 }
    impl Gate {
        pub fn new(p: &HousePlan, side: i32) -> Gate {
            let upright = post(p, side, 0);
            let mid = site(p, 0., R, side, 1.025);
            let (lower, upper) = (upright.at_point(mid - Y * 0.392), upright.at_point(mid + Y * 0.392));
            let pivot = (lower + upper) * 0.5;
            let y = unit(upper - lower);
            let right = unit(cross(y, up(p.front(side), 0.)));
            let out = cross(right, y);
            let (x, z) = if p.open[side as usize] { (-out, right) } else { (right, out) };
            let thickness = [1, 0, 2].into_iter().find_map(|k| p.fitted(side + 1, Item::Stick, k)).map_or(0., |s| s.diameter);
            let collar = upright.radius() + thickness * 0.64;
            Gate { pivot, hinge: pivot - z * collar, x, y, z, collar }
        }
        fn rail(&self, a: &Artifact, k: i32) -> Frame {
            // All three bars pivot together at the same edge. Unequal sticks
            // leave visibly unequal ends past the second binding.
            direction(self.hinge + self.x * (a.length * 0.5 - 0.018) + self.y * (0.392 * (k - 1) as f32), self.x, self.z)
        }
    }
    pub fn gate_target(p: &HousePlan, side: i32) -> V3 {
        let Some((k, a)) = [1, 0, 2].into_iter().find_map(|k| Some((k, p.fitted(side + 1, Item::Stick, k)?))) else { return V3::ZERO };
        let frame = Gate::new(p, side).rail(a, k);
        let (mut target, mut best) = (V3::ZERO, f32::INFINITY);
        for t in a.shape.v.chunks_exact(3) {
            let q = (t[0].pos() + t[1].pos() + t[2].pos()) / 3.;
            let d = length_squared(q);
            if d < best { target = frame.point(q); best = d; }
        }
        target
    }
    fn gate(g: &mut Assembly, p: &HousePlan, side: i32) {
        if !p.gate(side) { return; }
        let gate = Gate::new(p, side);
        let mut short_bar = f32::INFINITY;
        for i in 0..3 {
            let Some(stick) = p.fitted(side + 1, Item::Stick, i) else { continue };
            short_bar = min(short_bar, stick.length);
            g.put(stick, &gate.rail(stick, i));
        }
        if let Some(cord) = p.fitted(side + 1, Item::Cord, 0) { tie(g, cord, gate.pivot, gate.y, gate.collar + 0.008, 0.835); }
        if let Some(cord) = p.fitted(side + 1, Item::Cord, 1) { tie(g, cord, gate.hinge + gate.x * (short_bar - 0.106), gate.y, 0.023, 0.832); }
        for k in 0..3 {
            let Some(flax) = p.fitted(side + 1, Item::Fibre, k) else { continue };
            let along = (short_bar - 0.07) * (0.21 + 0.292 * k as f32);
            let grip = gate.hinge + gate.x * along + gate.z * 0.018;
            brush(g, flax, grip, gate.y + gate.x * ((k - 1) as f32 * 0.086), gate.z, if k == 1 { -0.29 } else { 0.19 });
        }
    }

    struct Course<'a> { branches: [&'a Artifact; 2], cord: &'a Artifact }
    impl<'a> Course<'a> {
        fn new(p: &'a HousePlan, slot: i32, layer: i32) -> Course<'a> {
            let first = (p.base_count(slot) + layer * 3) as usize;
            let s = &p.stock[slot as usize][first..first + 3];
            Course { branches: [&s[0], &s[1]], cord: &s[2] }
        }
    }

    /// Estimate which parts of the floor still see sky. This temporary mask
    /// is used only to orient a new bough. Rain and impacts still query the
    /// actual triangles, including the holes between individual leaves.
    struct RoofGaps { used: Mask, center: V2, x: V2, z: V2, low: f32 }
    const GRID: usize = 48;
    type Mask = [u64; GRID];
    impl RoofGaps {
        fn new(p: &HousePlan) -> RoofGaps { RoofGaps { used: [0; GRID], center: p.center, x: p.right(0), z: p.front(0), low: p.level + 1.74 } }
        fn project(&self, v: V3) -> V2 {
            let d = v.xz() - self.center;
            v2(dot(d, self.x), dot(d, self.z)) * (GRID as f32 / (2. * R)) + (GRID - 1) as f32 * 0.5
        }
        fn shadow(&self, v: &[Vertex], frame: &Frame) -> Mask {
            const LAST: f32 = (GRID - 1) as f32;
            let cross2 = |u: V2, v: V2| u.x * v.y - u.y * v.x;
            let mut mask = [0u64; GRID];
            for t in v.chunks_exact(3) {
                let (a, b, c) = (frame.point(t[0].pos()), frame.point(t[1].pos()), frame.point(t[2].pos()));
                if max(max(a.y, b.y), c.y) < self.low { continue; }
                let (p, q, s) = (self.project(a), self.project(b), self.project(c));
                let (lo, hi) = (vmin(p, vmin(q, s)), vmax(p, vmax(q, s)));
                let (x0, x1) = (max(0., lo.x).ceil() as i32, min(LAST, hi.x) as i32);
                let (z0, z1) = (max(0., lo.y).ceil() as i32, min(LAST, hi.y) as i32);
                if x1 < x0 || z1 < z0 { continue; }
                let (mut u, mut v) = (q - p, s - p);
                let det = cross2(u, v);
                if det.abs() < 1.0e-6 { continue; }
                u /= det; v /= det;
                for k in z0..=z1 {
                    let d = v2(x0 as f32, k as f32) - p;
                    let (mut f, mut g) = (cross2(d, v), cross2(u, d));
                    let mut row = 0u64;
                    for i in x0..=x1 {
                        row |= ((f >= 0. && g >= 0. && f + g <= 1.) as u64) << i;
                        f += v.y; g -= u.y;
                    }
                    mask[k as usize] |= row;
                }
            }
            mask
        }
        fn fit(&mut self, v: &[Vertex], source: &Frame, dst: &Frame) -> Frame {
            let (mut best, mut fill, mut high) = (Frame::default(), [0u64; GRID], -1);
            // Roll about the original stem with the same point against the
            // same rail. Earlier courses stay put as more material is added.
            for i in 0..12 {
                let t = i as f32 * TAU / 12.;
                let (c, s) = (t.cos(), t.sin());
                let f = fit_to(source, &Frame { origin: dst.origin, x: dst.x * c + dst.z * s, y: dst.y, z: dst.z * c - dst.x * s });
                let candidate = self.shadow(v, &f);
                let score: i32 = candidate.iter().zip(&self.used).map(|(c, u)| (c & !u).count_ones() as i32).sum();
                if score > high { best = f; fill = candidate; high = score; }
            }
            for (u, f) in self.used.iter_mut().zip(&fill) { *u |= f; }
            best
        }
    }

    /// Seat a point on the offshoot's own bent stem at an actual rail. The
    /// requested tip is only a direction and an approximate reach. A short
    /// branch leaves daylight, and a long butt sticks out beyond its lashing.
    #[allow(clippy::too_many_arguments)]
    fn bough(g: &mut Assembly, a: &Artifact, seat: V3, desired: V3, normal: V3, grip_fraction: f32, gaps: Option<&mut RoofGaps>) {
        let limbs = &a.shape.limbs;
        let d = desired - seat;
        let reach = clamp(length(d), a.length * grip_fraction, a.length * 0.91);
        let (mut grip, mut tip) = (limbs[0].a, limbs[0].b);
        let mut last = 0i32;
        for (k, l) in limbs.iter().enumerate().skip(1) {
            if l.role == TreeRole::Extension && l.parent == last { last = k as i32; tip = l.b; }
        }
        let (mut remaining, mut k) = (reach, last);
        while k >= 0 {
            let l = &limbs[k as usize];
            let length = distance(l.a, l.b);
            if remaining < length { grip = blend(l.b, l.a, remaining / length); break; }
            remaining -= length;
            if l.parent >= k { break; }
            k = l.parent;
        }
        let local = direction(tip, tip - grip, Z);
        // Roll the widest part of the crown across the gap. The brighter
        // side of the real spray faces outward, as it did before the fall.
        let (mut xx, mut zz, mut xz) = (0f32, 0f32, 0f32);
        let (mut light, mut center) = (V3::ZERO, V3::ZERO);
        let (mut brightness, mut total) = (0f32, 0f32);
        for limb in limbs.iter().filter(|l| l.role == TreeRole::Foliage) {
            for v in a.shape.v[limb.first as usize..(limb.first + limb.count) as usize].iter().step_by(3) {
                if v.attrs & 255 != LEAF { continue; }
                let delta = v.pos() - tip;
                let lum = dot(rgb(v.albedo), v3(0.25, 0.68, 0.07));
                light += delta * lum;
                brightness += lum; total += 1.;
                center += delta;
                let (u, w) = (dot(delta, local.x), dot(delta, local.z));
                xx += u * u; zz += w * w; xz += u * w;
            }
        }
        let turn = 0.5 * (2. * xz).atan2(xx - zz);
        let mut exposed = local.z * turn.cos() - local.x * turn.sin();
        if total > 0. && dot(exposed, light - center * (brightness / total)) < 0. { exposed = -exposed; }
        let source = direction(grip, tip - grip, exposed);
        let destination = direction(seat, d, normal);
        let pose = match gaps { Some(gaps) => gaps.fit(&a.shape.v, &source, &destination), None => fit_to(&source, &destination) };
        g.put(a, &pose);
    }

    fn cover_panel(g: &mut Assembly, p: &HousePlan, side: i32, low: &Pole, high: Option<&Pole>) {
        let slot = side + 1;
        let kind = p.panels[side as usize];
        let out = up(p.front(side), 0.);
        for layer in 0..p.courses(slot) {
            let course = Course::new(p, slot, layer);
            for i in 0..2 {
                let s = sign(i != 0);
                let stem = course.branches[i as usize];
                let mut rest = if i != 0 { *high.unwrap_or(low) } else { *low };
                let mut normal = out;
                let (grip, target, height, depth);
                if kind == HousePart::Door {
                    rest = post(p, side, i);
                    grip = rest.at_height(site(p, DOORWAY * s, R, side, 1.355).y);
                    normal = up(p.right(side), 0.) * s;
                    target = s * 1.128;
                    depth = R - 0.54;
                    height = 0.68;
                } else if kind == HousePart::Window {
                    grip = rest.at(s * if layer != 0 { 0.825 } else { 0.294 });
                    normal = -out;
                    target = s * if layer != 0 { 0.89 } else { 0.512 };
                    depth = R - 0.12;
                    height = if layer != 0 { 1.611 } else { 0.302 };
                } else {
                    target = match layer { 0 => 0., 1 => -0.767, _ => 0.767 };
                    grip = rest.at(target * 0.82 + 0.094 * s);
                    depth = R + 0.098;
                    height = if i != 0 { 1.805 } else { 0.326 };
                }
                let seat = grip + normal * (rest.radius() + 0.26 * stem.diameter);
                let mut tip = site(p, target, depth, side, height);
                tip.y = blend(tip.y, p.level + height, 0.27);
                // Tie a long stem close to its butt at the entrance. The tip
                // then projects outwards and the butt stays out of the aisle.
                bough(g, stem, seat, tip, out, if kind == HousePart::Door { 0.883 } else { 0. }, None);
                if i == (layer & 1) { tie(g, course.cord, grip + normal * 0.024, rest.frame.y, rest.radius() + stem.diameter * 0.48, 0.173); }
            }
        }
    }

    pub fn header(p: &HousePlan, side: i32) -> Pole<'_> {
        let out = up(p.front(side), 0.);
        let (a, b) = (post(p, side, 0), post(p, side, 1));
        let source = piece(&p.stock[side as usize + 1], Item::Log, 2);
        let h = site(p, 0., R, side, 2.034).y;
        let point = |post: &Pole| post.at_height(h) + out * (0.75 * post.radius() + 0.315 * source.diameter);
        span_pose(source, point(&a), point(&b), Y + out * 0.51)
    }

    pub fn panel(g: &mut Assembly, p: &HousePlan, side: i32) {
        let kind = p.panels[side as usize];
        if kind == HousePart::Empty { return; }
        let stock = &p.stock[side as usize + 1];
        let (right, out) = (up(p.right(side), 0.), up(p.front(side), 0.));
        let offset = if kind == HousePart::Door { DOORWAY } else { POST_OFFSET };
        let posts = [post(p, side, 0), post(p, side, 1)];
        for upright in &posts { g.put(upright.source, &upright.frame); }
        let crossbar = |g: &mut Assembly, index: i32, h: f32, direction: V3| {
            let log = piece(stock, Item::Log, index);
            let seat = |i: usize| {
                let q = site(p, if i != 0 { offset } else { -offset }, R, side, h);
                posts[i].at_height(q.y) + out * (0.75 * posts[i].radius() + 0.315 * log.diameter)
            };
            span(g, log, seat(0), seat(1), direction)
        };
        match kind {
            HousePart::Door => {
                let lintel = header(p, side);
                g.put(lintel.source, &lintel.frame);
                gate(g, p, side);
                cover_panel(g, p, side, &lintel, None);
            }
            HousePart::Window => {
                let sill = crossbar(g, 2, 0.925, out - Y * 0.44);
                for i in 0..2 {
                    let Some(stick) = p.fitted(side + 1, Item::Stick, i) else { continue };
                    let grip = sill.at(if i != 0 { 0.44 } else { -0.44 }) + out * (sill.radius() * 0.55);
                    brush(g, stick, grip, Y + right * (sign(i != 0) * 0.12), out, -0.37);
                }
                for i in 0..5 {
                    let Some(flax) = p.fitted(side + 1, Item::Fibre, i) else { continue };
                    let x = (i - 2) as f32 * 0.168;
                    brush(g, flax, sill.at(x), -Y + right * (x * 0.4) + out * 0.16, out, -0.293);
                }
                if let Some(cord) = p.fitted(side + 1, Item::Cord, 0) { tie(g, cord, sill.at(-0.44), sill.frame.y, sill.radius() + 0.018, 0.12); }
                cover_panel(g, p, side, &sill, None);
            }
            _ => {
                let rail = crossbar(g, 2, 0.756, out - Y * 0.35);
                let rail2 = crossbar(g, 3, 1.445, out + Y * 0.18);
                for i in 0..6 {
                    let Some(flax) = p.fitted(side + 1, Item::Fibre, i) else { continue };
                    let x = (i as f32 - 2.5) * 0.19;
                    let (top, base) = (rail2.at(x), rail.at(x + if i % 2 != 0 { 0.078 } else { -0.078 }));
                    brush(g, flax, top, base - top, out, -0.427);
                }
                for k in 0..2 {
                    let beam = if k != 0 { &rail2 } else { &rail };
                    let grip = beam.at_point(posts[k as usize].frame.origin);
                    if let Some(cord) = p.fitted(side + 1, Item::Cord, k) { tie(g, cord, grip, beam.frame.y, beam.radius() + 0.019, 0.156); }
                }
                cover_panel(g, p, side, &rail, Some(&rail2));
            }
        }
    }

    /// Match the end of each brace to the opposite brace at the peak and
    /// to its own spot on the lintel. The butt retains all surplus length.
    fn brace<'a>(g: &mut Assembly, a: &'a Artifact, shoulder: V3, apex: V3, brush: V3) -> Pole<'a> {
        let target = distance(shoulder, apex);
        let top = a.length * 0.5 - 0.171;
        let b = stem(a, top);
        let (mut lo, mut hi) = (-a.length * 0.5, top);
        for _ in 0..13 {
            let t = 0.5 * (lo + hi);
            if distance(stem(a, t), b) > target { lo = t; } else { hi = t; }
        }
        let l = stem(a, lo);
        let frame = fit_to(&direction(l, b - l, Z), &direction(shoulder, apex - shoulder, brush));
        g.put(a, &frame);
        Pole { source: a, frame }
    }
    pub fn roof_side(p: &HousePlan) -> i32 {
        let side = p.gable;
        if p.panels[side as usize] != HousePart::Door && p.panels[side as usize + 2] == HousePart::Door { side + 2 } else { side }
    }
    pub fn pitched(p: &HousePlan, side: i32) -> bool {
        p.panels[side as usize] == HousePart::Door && p.panels[((side + 2) & 3) as usize] != HousePart::Empty
    }

    /// While the ends of a shelter are still open, straddle either available
    /// pair of opposing frames with two supports for the longitudinal poles.
    fn open_roof<'a>(g: &mut Assembly, p: &'a HousePlan, side: i32) -> ([Pole<'a>; 2], [Pole<'a>; 2]) {
        let stock = &p.stock[5];
        let (x, z) = (up(p.right(side), 0.), up(p.front(side), 0.));
        let across = p.panels[side as usize] != HousePart::Empty && p.panels[((side + 2) & 3) as usize] != HousePart::Empty;
        let supports = [0, 1].map(|i: i32| {
            let sign = sign(i != 0);
            let beam = piece(stock, Item::Log, i);
            let seat = |k: i32| {
                let wall = if across { (side + if i != 0 { 0 } else { 2 }) & 3 } else { (side + if k != 0 { 1 } else { 3 }) & 3 };
                let index = if across { if i != 0 { k } else { 1 - k } } else if k != 0 { 1 - i } else { i };
                let bearing = post(p, wall, index);
                let mut q = bearing.at(0.);
                q.y = blend(p.grade(q.xz()), p.level, 0.36) + EAVE + 0.08 * sign + 0.285;
                bearing.at_point(q) - z * sign * (bearing.radius() + beam.diameter * 0.5) * 0.79
            };
            span(g, beam, seat(0), seat(1), Y - z * (sign * 0.39))
        });
        // Two boughs rest across opposing frames. Aim their sprays inward
        // and overlap the stem ends over the centre, retaining the canopy gaps.
        let raised = [0, 1].map(|i: i32| {
            let sign = sign(i != 0);
            let at = sign * 0.29;
            let pole = piece(stock, Item::Log, i + 2);
            let seat = |b: &Pole| b.at(at) + Y * (b.radius() + 0.455 * pole.diameter);
            span(g, pole, seat(&supports[0]), seat(&supports[1]), Y * 0.64 - x * sign)
        });
        (supports, raised)
    }

    /// First lash the main courses, then fill the exposed gaps with four
    /// additional pairs. Each layer still requires two boughs and its cord.
    fn roof_row(layer: i32) -> f32 {
        const ROWS: [f32; 4] = [0.34, 1.028, 0.77, 0.087];
        sign(layer & 1 != 0) * ROWS[clamp(layer / 2, 0, 3) as usize]
    }
    pub fn roof(g: &mut Assembly, p: &HousePlan) {
        let first = g.mesh.v.len();
        let stock = &p.stock[5];
        let side = roof_side(p);
        let (x, z) = (up(p.right(side), 0.), up(p.front(side), 0.));
        let gable = pitched(p, side);
        let peak = site(p, 0., R, side, 0.).y + RIDGE;
        let lintel = if gable { Some(header(p, side)) } else { None };
        let (supports, raised) = if let Some(lintel) = &lintel {
            let pairs = [0, 1].map(|k: i32| {
                let s = sign(k != 0);
                let beam = piece(stock, Item::Log, k);
                let top = piece(stock, Item::Log, k + 2);
                let ends = [0, 1].map(|j: i32| {
                    let bearing = post(p, (side + if j != 0 { 0 } else { 2 }) & 3, if j != 0 { k } else { 1 - k });
                    let h = blend(p.grade(bearing.at(0.).xz()), p.level, 0.52) + 2.735;
                    bearing.at_height(h) - x * s * (bearing.radius() + top.diameter * 0.5) * 0.78
                });
                let raised = span(g, top, ends[0], ends[1], Y * 0.63 + x * s);
                let shoulder = lintel.at(s * 0.499) + z * (lintel.radius() + 0.5 * beam.diameter) * 0.87;
                let apex = up(p.world(0., R + 0.155 + s * 0.031, side), peak);
                (brace(g, beam, shoulder, apex, x * s + Y * 0.44 + z * 0.07), raised)
            });
            ([pairs[0].0, pairs[1].0], [pairs[0].1, pairs[1].1])
        } else { open_roof(g, p, side) };

        // Cross the ridge rails with whole flax. A pitched frame reserves six
        // of those stems for a fan of seed heads above the threshold.
        for i in 0..18 {
            let Some(stalk) = p.fitted(5, Item::Fibre, i) else { continue };
            if let Some(lintel) = lintel.as_ref().filter(|_| i >= 12) {
                let off = (i as f32 - 14.5) * 0.152;
                let grip = lintel.at(off) + z * 0.021;
                brush(g, stalk, grip, Y - x * off * 0.906 + z * 0.27, z, -0.374);
                continue;
            }
            let t = if gable { (i as f32 - 5.5) * 0.182 } else { (i as f32 - 8.5) * 0.114 };
            let left = (i & 1) as usize;
            let a = raised[left].at(t) + Y * raised[left].radius();
            let b = raised[1 - left].at(t) + Y * raised[1 - left].radius();
            brush(g, stalk, a, b - a, Y, -0.397);
        }
        for i in 0..3 {
            let b = if gable { &supports[i % 2] } else { &raised[i % 2] };
            let grip = if !gable { b.at_point(supports[i / 2].frame.origin) }
                else if i < 2 { b.at_point(site(p, sign(i != 0) * DOORWAY, R, side, 2.03)) }
                else { b.at_point(up(p.world(0., R, side), peak)) };
            if let Some(cord) = p.fitted(5, Item::Cord, i as i32) { tie(g, cord, grip, b.frame.y, b.radius() + 0.028, 0.141); }
        }
        let mut gaps = RoofGaps::new(p);
        if p.courses(5) != 0 { gaps.used = gaps.shadow(&g.mesh.v[first..], &Frame::default()); }
        for layer in 0..p.courses(5) {
            let course = Course::new(p, 5, layer);
            for k in 0..2 {
                let s = sign(k != 0);
                let stem = course.branches[k as usize];
                let along = roof_row(layer);
                let mut rest = raised[k as usize];
                let (mut grip, mut normal) = (rest.at(along + s * 0.052), Y);
                let mut tip = site(p, s * 0.676, along, side, EAVE + 0.074);
                if gable && layer == 3 {
                    rest = supports[k as usize];
                    grip = rest.at_point(site(p, s * 0.77, R, side, 1.74));
                    normal = -z;
                    tip = site(p, s * 0.48, R - 0.365, side, 2.66);
                } else if gable && layer == 2 {
                    rest = post(p, (side + 2) & 3, 1 - k);
                    grip = rest.at_height(p.level + 1.832);
                    normal = z;
                    tip = site(p, s * 0.4, -0.957, side, 2.613);
                } else if gable {
                    tip = site(p, s * 0.49, along, side, EAVE + 0.242);
                    tip.y = blend(tip.y, p.level + EAVE + 0.192, 0.36);
                }
                let seat = grip + normal * (rest.radius() + stem.diameter * 0.28);
                bough(g, stem, seat, tip, Y, 0., Some(&mut gaps));
                if k == (layer & 1) { tie(g, course.cord, grip + normal * 0.024, rest.frame.y, rest.radius() + stem.diameter * 0.46, 0.136); }
            }
        }
    }

    /// One slot of the plan. An open side draws nothing.
    pub fn draw(g: &mut Assembly, p: &HousePlan, part: HousePart, side: i32) {
        match part {
            HousePart::Deck => deck(g, p),
            HousePart::Roof => roof(g, p),
            _ => panel(g, p, side),
        }
    }

    /// Lines belong only to the temporary plan. They never enter the house's
    /// solid mesh, contact index, save file or salvage bill.
    pub fn lace_guide(g: &mut Mesh, p: &HousePlan, part: HousePart, side: i32, layer: i32, c: C) {
        let side = if part == HousePart::Roof { roof_side(p) } else { side };
        let mut sprig = |a: V3, b: V3, normal: V3| {
            let mut wire = |a: V3, b: V3| g.rod(a, b, 0.014, 0.014, 4, c, BLOOM);
            let width = unit(cross(b - a, normal)) * 0.118;
            wire(a, b);
            for t in [0.23f32, 0.52] { for s in [-1f32, 1.] { wire(blend(a, b, t), blend(a, b, t + 0.236) + width * s); } }
        };
        let q_at = |x: f32, y: f32, z: f32| site(p, x, z, side, y);
        let q = |x: f32, y: f32| q_at(x, y, R + 0.182);
        let out = up(p.front(side), 0.);
        for s in [-1f32, 1.] {
            match part {
                HousePart::Door => sprig(q(s * 0.54, 1.35), q(s * 1.114, 0.65), out),
                HousePart::Window => if layer == 0 { sprig(q(s * 0.27, 0.94), q(s * 0.53, 0.22), out) }
                    else { sprig(q(s * 0.776, 0.94), q(s * 0.926, 1.695), out) },
                HousePart::Wall => {
                    let x = match layer { 0 => 0f32, 1 => -0.767, _ => 0.767 };
                    sprig(q(x, 1.063 + s * 0.117), q(x + s * 0.17, 1.063 + s * 0.815), out);
                }
                _ => {
                    let row = roof_row(layer);
                    let high = if pitched(p, side) { RIDGE + 0.043 } else { 2.53 };
                    sprig(q_at(s * 0.147, high, row), q_at(s * 0.96, high - 0.299, row), Y);
                }
            }
        }
    }

    pub fn outline(g: &mut Mesh, p: &HousePlan, part: HousePart, side: i32, c: C) {
        let mut wire = |a: V3, b: V3| g.rod(a, b, 0.015, 0.015, 4, c, BLOOM);
        let side = if part == HousePart::Roof { roof_side(p) } else { side };
        let q = |x: f32, y: f32, z: f32| site(p, x, z, side, y);
        if part == HousePart::Deck {
            for sign in [-1f32, 1.] {
                wire(q(-R, 0.11, sign * R), q(R, 0.11, sign * R));
                wire(q(sign * R, 0.11, -R), q(sign * R, 0.11, R));
                wire(q(sign * 0.26, 0.11, R - 0.28), q(0., 0.11, R - 0.055));
            }
        } else if part == HousePart::Roof {
            if pitched(p, side) {
                wire(q(0., RIDGE, -R), q(0., RIDGE, R));
                for sign in [-1f32, 1.] {
                    wire(q(sign * R, EAVE, -R), q(sign * R, EAVE, R));
                    wire(q(sign * R, EAVE, -R), q(0., RIDGE, -R));
                    wire(q(sign * 1.57, 0.16, R + 0.08), q(0., RIDGE, R + 0.08));
                }
            } else {
                for sign in [-1f32, 1.] {
                    wire(q(-R, 2.35, R * sign), q(R, 2.35, R * sign));
                    wire(q(sign * R, 2.29, -R), q(sign * R, 2.43, R));
                    wire(q(sign * 0.29, 2.36, -R), q(sign * 0.29, 2.5, R));
                }
            }
        } else {
            let offset = if part == HousePart::Door { DOORWAY } else { POST_OFFSET };
            for sign in [-1f32, 1.] { wire(q(offset * sign, 0., R), q(offset * sign, EAVE, R)); }
            let bars: &[f32] = match part {
                HousePart::Window => &[0.925],
                HousePart::Wall => &[0.756, 1.445],
                HousePart::Door => &[0.63, 1.025, 1.42, EAVE],
                _ => &[],
            };
            for &y in bars { wire(q(-offset, y, R), q(offset, y, R)); }
        }
    }
}
