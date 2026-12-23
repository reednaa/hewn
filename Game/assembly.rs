pub use crate::material_work::*;

pub mod workshop {
    use crate::material_work::*;
    pub use crate::material_work::shaping::*;
    use std::sync::Arc;

    pub fn of(parts: &[ArtifactRef], key: Item) -> Stock { parts.iter().filter(|p| p.item == key).cloned().collect() }
    /// Exactly two objects of a kind.
    fn pair(parts: &[ArtifactRef], key: Item) -> Option<[&Artifact; 2]> {
        let mut found = parts.iter().filter(|p| p.item == key).map(|p| &**p);
        let two = [found.next()?, found.next()?];
        if found.next().is_some() { None } else { Some(two) }
    }
    /// An empty shape with the identity, mass and parts of a new object.
    pub fn join(item: Item, parts: &[ArtifactRef]) -> Artifact {
        let origin = parts.iter().fold(0x710000 + item as u64, |id, part| specimen_id(id ^ part.id, item as u32));
        let mut object = Artifact { item, parts: parts.to_vec(), id: origin, seed: (origin >> 32) as u32, ..Default::default() };
        object.set_mass(stock_milligrams(parts));
        object
    }

    /// Subdivide a source triangle only where a curved binding needs more
    /// vertices. The original cross section, tint and attachment follow it.
    pub fn flex_mesh(dst: &mut Mesh, src: &Mesh, pitch: f32, mut map: impl FnMut(V3) -> V3) {
        dst.v.reserve(src.v.len());
        for t in src.v.chunks_exact(3) {
            let corner = [t[0].pos(), t[1].pos(), t[2].pos()];
            let mut p = corner;
            if p[0].y > p[1].y { p.swap(0, 1); }
            if p[1].y > p[2].y { p.swap(1, 2); }
            if p[0].y > p[1].y { p.swap(0, 1); }
            // Bent wood keeps the place it grew in, before the bend.
            let stock = crate::grain::Stock::fit(t);
            let bare = t[0].plain();
            let mut emit = |[a, b, c]: [(V3, V3); 3]| {
                dst.tri(a.1, b.1, c.1, bare.albedo, bare.attrs);
                let first = dst.v.len() - 3;
                if let Some(stock) = stock { for (v, (p, _)) in dst.v[first..].iter_mut().zip([a, b, c]) { v.set_grain(stock.grain(p)); } }
            };
            if p[2].y - p[0].y <= pitch {
                emit(corner.map(|p| (p, map(p))));
                continue;
            }
            let split = blend(p[0], p[2], (p[1].y - p[0].y) / (p[2].y - p[0].y));
            for tip in [p[0], p[2]] {
                let n = clamp(((tip.y - p[1].y).abs() / pitch).ceil() as i32, 1, 96);
                let mut a = (tip, map(tip));
                let mut b = a;
                for j in 1..=n {
                    let f = j as f32 / n as f32;
                    let [c, d] = [blend(tip, p[1], f), blend(tip, split, f)].map(|p| (p, map(p)));
                    emit([a, d, c]);
                    if j > 1 { emit([a, b, d]); }
                    (a, b) = (c, d);
                }
            }
        }
    }
    pub fn binding(dst: &mut Mesh, strand: &Artifact, axis: &Frame, radius: f32, width: f32) {
        let length = max(0.001, strand.length);
        let width = min(width, length * 0.8);
        let sweep = max(0., length * length - width * width).sqrt() / radius;
        let phase = 6.28 * (strand.seed & 255) as f32 / 255.;
        flex_mesh(dst, &strand.shape, max(0.015, radius * 0.72), |p| {
            let f = p.y / length;
            let (s, c) = (f * sweep + phase).sin_cos();
            axis.origin + (axis.x * c + axis.z * s) * (radius + p.x) + axis.y * (f * width + p.z)
        });
    }
    pub fn twist(parts: &[ArtifactRef]) -> ArtifactRef {
        let mut c = join(Item::Cord, parts);
        let (a, b) = (&parts[0], &parts[1]);
        c.length = a.length + b.length - 0.16 * min(a.length, b.length);
        c.diameter = 0.5 * (a.diameter + b.diameter);
        c.flex = 1.;
        for (fibre, sign, turn) in [(a, -1f32, 0.), (b, 1., PI)] {
            let mid = sign * 0.5 * (c.length - fibre.length);
            // Compress the cross section of the plant during twisting,
            // keeping the source's kinks and every strand in the splice.
            let radius = max(0.001, fibre.diameter * 0.29);
            let squeeze = |f: f32| radius * (f / max(0.004, fibre.diameter)).tanh();
            // Splice the overlapping ends and roll the loose fibres together.
            flex_mesh(&mut c.shape, &fibre.shape, 0.066, |p| {
                let y = p.y + mid;
                let (sin, cos) = (y * 47.3 + turn).sin_cos();
                let (x, z) = (squeeze(p.x) + 0.0011, squeeze(p.z));
                v3(x * cos + z * sin, y, z * cos - x * sin)
            });
        }
        Arc::new(c)
    }
    pub fn branch_strength(limb: &Artifact) -> f32 {
        // Relative bending stiffness. The second moment for a circular shaft
        // grows with radius to the fourth power. Length enters cubically.
        let ratio = clamp(limb.diameter / 0.035, 0.37, 2.3);
        let span = clamp(0.675 / max(0.01, limb.length), 0.35, 2.25);
        let wood = crate::world::treeparts::timber(&limb.shape).modulus / crate::world::treeparts::Species::Pine.wood().modulus;
        clamp(wood * (1.65 - limb.flex * 1.25) * sq(sq(ratio)) * span * span * span, 0.13, 5.2)
    }
    #[derive(Clone, Copy, Debug, Default)]
    pub struct BowProfile { pub span: f32, pub stiffness: f32, pub capacity: f32, pub efficiency: f32, pub drift: f32 }
    impl BowProfile {
        pub fn speed(&self, arrow: &Artifact, draw: f32) -> f32 {
            let pull = min(0.78 * arrow.length, self.capacity) * (0.21 + 0.79 * saturate(draw));
            // Limit by the arm's work. The limb match determines energy loss.
            let work = min(0.5 * self.stiffness * pull * pull, 136. * pull);
            (2. * work * self.efficiency / max(0.001, arrow.grams as f32 * 0.001)).sqrt()
        }
    }
    pub fn profile(parts: &[ArtifactRef]) -> BowProfile {
        let (Some([a, b]), Some(_)) = (pair(parts, Item::Stick), pair(parts, Item::Cord)) else { return BowProfile::default() };
        let (k0, k1) = (branch_strength(a), branch_strength(b));
        let span = a.length + b.length - 0.105;
        let crooked = (a.curve - b.curve) / max(0.12, span);
        BowProfile {
            span,
            stiffness: 800. * k0 * k1 / (k0 + k1),
            capacity: min(span * 0.43, 0.62) * (0.69 + 0.26 * (a.flex + b.flex)),
            efficiency: 0.52 + 0.31 * (1. - (k0 - k1).abs() / (k0 + k1)),
            drift: clamp(crooked * 0.14, -0.025, 0.025),
        }
    }
    #[derive(Clone, Copy, Debug, Default)]
    pub struct BowPose { pub rest: V3, pub nock: V3 }
    pub fn limb_pose(parts: &[ArtifactRef], draw: f32, pull: f32, mut out: Option<&mut Mesh>) -> BowPose {
        let (Some(limbs), Some([lash, string])) = (pair(parts, Item::Stick), pair(parts, Item::Cord)) else { return BowPose::default() };
        let radius = max(0.015, 0.25 * (limbs[0].diameter + limbs[1].diameter));
        let rest = v3(radius + 0.012, 0.056, 0.);
        let nock = rest + v3(-0.052 * draw, -0.041 * draw, 0.146 + pull * draw);
        let mut tips = [V3::ZERO; 2];
        for ((limb, tip), sign) in limbs.into_iter().zip(&mut tips).zip([-1f32, 1.]) {
            let ratio = 1. / (0.54 + branch_strength(limb));
            let angle = 0.26 + 0.22 * limb.flex + (0.33 + 0.185 * ratio) * draw;
            let bent = |p: V3| {
                let (sin, cos) = (angle * (p.y + 0.5 * limb.length) / max(0.001, limb.length)).sin_cos();
                let r = limb.length / angle;
                // Circular neutral axis keeps arc length and every side fork.
                v3(p.x + sign * 0.49 * radius, sign * ((r - p.z) * sin - 0.0525), r * (1. - cos) + p.z * cos)
            };
            *tip = bent(v3(0., limb.length * 0.5, 0.));
            if let Some(out) = &mut out { deform(out, &limb.shape, bent); }
        }
        if let Some(out) = out {
            binding(out, lash, &along(V3::ZERO, Y), radius * 1.53, 0.107);
            let (low, high) = (distance(tips[0], nock), distance(tips[1], nock));
            let ratio = low / (low + high);
            flex_mesh(out, &string.shape, 0.033, |p| {
                let s = p.y / string.length + 0.5;
                let line = if s < ratio { blend(tips[0], nock, s / ratio) } else { blend(nock, tips[1], (s - ratio) / (1. - ratio)) };
                line + X * p.x + Z * p.z
            });
        }
        BowPose { rest, nock }
    }
    pub fn bow(parts: &[ArtifactRef]) -> ArtifactRef {
        let mut object = join(Item::Bow, parts);
        let p = profile(parts);
        object.length = p.span;
        object.diameter = max(parts[0].diameter, parts[1].diameter);
        object.flex = p.efficiency;
        object.curve = p.drift;
        limb_pose(parts, 0., p.capacity, Some(&mut object.shape));
        Arc::new(object)
    }
    pub fn arrow(shaft: &ArtifactRef, point: &ArtifactRef, lash: &ArtifactRef) -> ArtifactRef {
        let mut a = join(Item::Arrow, &[shaft.clone(), point.clone(), lash.clone()]);
        a.length = shaft.length + 0.74 * point.length;
        (a.curve, a.diameter, a.flex) = (shaft.curve, shaft.diameter, shaft.flex);
        let y = 0.5 * (shaft.length - a.length);
        rigid(&mut a.shape, &shaft.shape, &along(Y * y, Y));
        a.mounted(shaft, along(Y * y, Y), false);
        rigid(&mut a.shape, &point.shape, &along(Y * (a.length - point.length) * 0.5, Y));
        a.mounted(point, along(Y * (a.length - point.length) * 0.5, Y), false);
        let frame = along(Y * (y + 0.5 * shaft.length - 0.012), Y);
        binding(&mut a.shape, lash, &frame, max(0.007, 0.61 * shaft.diameter), 0.047);
        a.mounted(lash, frame, true);
        Arc::new(a)
    }
    /// Geometry, collision and damage all use this same mount. Losing a tip
    /// must not slide the remaining flake out of its lashings to compensate.
    pub fn stone_mount(item: Item, length: f32, i: i32, count: i32, c: &Artifact) -> Frame {
        let width = bounds(c.original()).size().x;
        let across = i as f32 - 0.5 * (count - 1) as f32;
        let head = 0.5 * length - 0.062;
        match (item, i) {
            (Item::Spade, _) => along_ref(v3(across * 0.82 * width, 0.5 * length - 0.018 + c.length * 0.33, 0.), Y, X),
            (Item::Pick, 2) => along_ref(v3(0.004, head, -0.019), X, Y),
            (Item::Pick, _) => {
                let axis = if i == 1 { -X } else { X };
                along_ref(axis * (0.42 * c.length) + v3(0., head, 0.008), axis, Y)
            }
            _ => along_ref(v3(0.35 * c.length, head + across * width * 0.72, 0.), X, Y),
        }
    }
    pub fn handled(item: Item, parts: &[ArtifactRef]) -> ArtifactRef {
        let (grips, chips, cords) = (of(parts, Item::Stick), of(parts, Item::Stone), of(parts, Item::Cord));
        let mut result = join(item, parts);
        let first = &grips[0];
        (result.diameter, result.curve, result.flex) = (first.diameter, first.curve, first.flex);
        let dig = item == Item::Spade;
        let double = grips.len() == 2;
        let length = first.length + if double { grips[1].length - 0.13 } else { 0. };
        let mut heel = -length * 0.5;
        let joint = Y * (heel + first.length - 0.065);
        for (stick, sign) in grips.iter().zip([-1f32, 1.]) {
            let side = if double { sign * 0.205 * stick.diameter } else { 0. };
            rigid(&mut result.shape, &stick.shape, &along(Y * (heel + 0.5 * stick.length) + Z * side, Y));
            result.mounted(stick, along(Y * (heel + 0.5 * stick.length) + Z * side, Y), false);
            heel += stick.length - 0.13;
        }
        let mut reach = 0f32;
        for (i, c) in chips.iter().enumerate() {
            rigid(&mut result.shape, &c.shape, &stone_mount(item, length, i as i32, chips.len() as i32, c));
            result.mounted(c, stone_mount(item, length, i as i32, chips.len() as i32, c), false);
            reach = max(reach, c.length);
        }
        let mount = Y * (0.5 * length - if dig { 0.018 } else { 0.062 });
        let head = along_ref(mount, if dig { Y } else { unit(v3(0.47, 0.8, 0.)) }, Z);
        let radius = 0.5 * grips[grips.len() - 1].diameter;
        for (j, cord) in cords.iter().enumerate() {
            let (frame, girth, width) = if j == 1 { (along(joint, Y), 1.29, 0.11) } else { (head, 1.56, 0.062) };
            binding(&mut result.shape, cord, &frame, max(0.021, radius * girth), width);
            result.mounted(cord, frame, true);
        }
        result.length = length + if dig { reach * 0.74 } else { 0. };
        Arc::new(result)
    }
    pub fn frame_pack(parts: &[ArtifactRef]) -> ArtifactRef {
        let mut pack = join(Item::Pack, parts);
        let sticks: Vec<_> = parts.iter().filter(|a| matches!(a.item, Item::Stick | Item::Log)).collect();
        let (flax, cords) = (of(parts, Item::Fibre), of(parts, Item::Cord));
        pack.length = max(sticks[0].length, sticks[1].length);
        pack.diameter = 0.36;
        let width = min(0.37, 0.75 * flax[0].length);
        for ((stick, cord), x) in sticks.iter().zip(&cords).zip([0.5 * width, -0.5 * width]) {
            rigid(&mut pack.shape, &stick.shape, &along(X * x, Y));
            let radius = cord.length / TAU;
            flex_mesh(&mut pack.shape, &cord.shape, 0.047, |p| {
                let (sin, cos) = (p.y / radius).sin_cos();
                v3(x + p.x, radius * sin, radius * (1. - cos) + p.z)
            });
        }
        let gap = min(sticks[0].length, sticks[1].length) * 0.137;
        for (i, source) in flax.iter().enumerate() {
            let y = (i as f32 - 2.5) * gap;
            flex_mesh(&mut pack.shape, &source.shape, 0.056, |p| {
                let s = p.y / source.length + 0.5;
                v3(width * (s - 0.5), y + p.x, p.z - 0.21 * (PI * s).sin())
            });
        }
        Arc::new(pack)
    }
}

/// Build a product from exactly the given specimens. Empty if they do not suit.
pub fn fabricate(product: Item, inputs: &[ArtifactRef]) -> Stock {
    if inputs.is_empty() || inputs.iter().any(|p| p.grams <= 0 || p.shape.v.is_empty()) { return Stock::new(); }
    let [sticks, stones, cords, fibres] = [Item::Stick, Item::Stone, Item::Cord, Item::Fibre].map(|i| stock_count(inputs, i));
    match product {
        Item::Cord if fibres == 2 => vec![workshop::twist(inputs)],
        Item::Bow if sticks == 2 && cords == 2 => vec![workshop::bow(inputs)],
        Item::Arrow if sticks == 1 && stones == 1 && cords == 1 => {
            let split = |i: Item, axis: V3| shaping::thirds(inputs.iter().find(|p| p.item == i).unwrap(), i, axis, i == Item::Stick);
            let (shafts, points, ties) = (split(Item::Stick, X), split(Item::Stone, Z), split(Item::Cord, Y));
            if shafts.len() != 3 || points.len() != 3 || ties.len() != 3 { return Stock::new(); }
            (0..3).map(|j| workshop::arrow(&shafts[j], &points[j], &ties[j])).collect()
        }
        Item::Axe | Item::Pick | Item::Spade if sticks == 2 - (product == Item::Axe) as i32 && stones > 0 && cords > 0 => vec![workshop::handled(product, inputs)],
        Item::Pack if sticks == 2 && cords == 2 && fibres == 6 => vec![workshop::frame_pack(inputs)],
        _ => Stock::new(),
    }
}
