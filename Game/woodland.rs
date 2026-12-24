//! Woody plants of worlds from revision 3: birch, oak and willow, and the
//! bushes that grow below them. They are rods and thin plates like every other
//! tree, so they are cut, bent, broken, hauled and saved by the same rules.
use crate::growth::*;
use treeparts::Species;

/// The shape a broad-leaved species grows towards when it has room.
struct Habit {
    species: Species,
    /// Radius of the stem at the ground, as a share of the height.
    width: [f32; 2],
    lean: f32,
    /// Height of the lowest bough, and centre of the crown.
    clear: f32, heart: f32,
    /// Half extent of the crown, as shares of the height.
    reach: V3,
    /// Fall of the outer twigs, from upright at -1 to hanging at 1.
    droop: f32,
    /// Thickness of a bough as a share of the stem that bears it.
    bough: f32,
    /// Where the stem ends, as a share of the height. Above it only boughs go on.
    top: f32,
    bark: [C; 2], twig: C,
    leaf: [f32; 2],
    /// How far the plates of one tuft open.
    open: f32,
}
const BIRCH: Habit = Habit { species: Species::Birch, width: [0.011, 0.016], lean: 0.05, clear: 0.34, heart: 0.66, reach: v3(0.17, 0.33, 0.17),
    droop: 0.45, bough: 0.40, top: 0.93, bark: [0x8f8a80, 0xd8d3c6], twig: 0x5b3b35, leaf: [0.46, 0.21], open: 1. };
const OAK: Habit = Habit { species: Species::Oak, width: [0.031, 0.045], lean: 0.03, clear: 0.24, heart: 0.60, reach: v3(0.46, 0.37, 0.46),
    droop: -0.2, bough: 0.66, top: 0.70, bark: [0x5a4d40, 0x6d5d4c], twig: 0x6a5746, leaf: [0.66, 0.33], open: 1.15 };
const WILLOW: Habit = Habit { species: Species::Willow, width: [0.026, 0.037], lean: 0.13, clear: 0.20, heart: 0.58, reach: v3(0.38, 0.36, 0.38),
    droop: 0.95, bough: 0.60, top: 0.66, bark: [0x665a49, 0x7d7054], twig: 0x8b8440, leaf: [0.80, 0.21], open: 0.42 };

/// Grow one broad-leaved tree. `quality` is 0 for scenery, 1 for a tree in the
/// field and 2 for one beside the path.
pub fn tree(g: &mut Mesh, species: Species, r: &mut RNG, base: V3, h: f32, tint: C, quality: i32) {
    crown(g, r, base, h, tint, quality as usize, match species { Species::Oak => &OAK, Species::Willow => &WILLOW, _ => &BIRCH });
}
fn crown(g: &mut Mesh, r: &mut RNG, base: V3, h: f32, tint: C, q: usize, k: &Habit) {
    // An old tree has filled out. A sapling is thin for its height.
    let age = smooth(2., 9., h);
    let width = h * r.range(k.width[0], k.width[1]) * blend(0.62, 1., age);
    let (lean, bow) = (radial(r.f() * TAU) * r.range(0.2, 1.) * k.lean * h, radial(r.f() * TAU) * r.range(0.004, 0.026) * h);
    let tone = r.range(0.88, 1.1);
    let heights: &[f32] = [&[0., 0.48, 1.][..], &[0., 0.32, 0.62, 1.], &[0., 0.25, 0.44, 0.63, 0.82, 1.]][q];
    let points: Vec<_> = heights.iter().map(|&t| {
        let p = base + Y * (h * t * k.top) + lean * t * t + bow * (PI * 2. * t).sin();
        (if t == 0. { base - Y * 0.30 } else { p }, width * (1.15 - 1.03 * t.powf(1.3)))
    }).collect();
    let sides = [6, 9, 13][q];
    let bark = |t: f32| shade(mix_color(k.bark[0], k.bark[1], smooth(0., 0.35, t)), tone);
    let first = g.v.len();
    let trunk = stem(g, -1, TreeRole::Trunk, &points, sides, bark, k.species);
    // One tone runs up the whole trunk, so no joint shows as a band.
    let count = (g.v.len() - first) / (points.len() - 1);
    for (i, part) in g.v[first..].chunks_exact_mut(count).enumerate() {
        let (a, b) = (points[i].0, points[i + 1].0);
        for v in part {
            let t = saturate(dot(v.pos() - a, b - a) / distance_squared(a, b));
            v.tint(bark((i as f32 + t.round()) / (points.len() - 1) as f32));
        }
    }
    if q > 0 { roots(g, r, trunk[0], base, width, [0, 4, 6][q], bark(0.), k.species); }
    let small = clamp(h / 5.5, 0.35, 1.);
    let size = [1.65, 1.15, 0.85][q] * small;
    let hue = |r: &mut RNG| Shoot { species: k.species, length: k.leaf[0] * size, width: k.leaf[1] * size, tint: shade(tint, r.range(0.86, 1.14)) };
    let heart = base + Y * (h * k.heart) + lean * 0.4;
    let reach = k.reach * h * r.range(0.9, 1.1);
    let angle = r.f() * TAU;
    let boughs = [6, 9, 12][q];
    for j in 0..boughs {
        let f = (j as f32 + 0.5 * r.f()) / boughs as f32;
        let (i, a, rad) = at_height(&points, base.y + h * blend(k.clear, 0.98 * k.top, f));
        let up = blend(-0.25, 0.94, f.powf(0.85));
        let n = radial(angle + j as f32 * 2.39996 + r.range(-0.24, 0.24));
        let target = heart + (n * (1. - up * up).max(0.05).sqrt() + Y * up) * reach * r.range(0.68, 0.90);
        let run = target - a;
        let elbow = a + run * 0.48 + (n * 0.12 + Y * r.range(0.03, 0.14)) * length(run);
        let wide = min(k.bough * rad, 0.010 + 0.034 * length(run));
        let bough = if q > 0 { vec![(a, wide), (elbow, wide * 0.64), (target, wide * 0.22)] } else { vec![(a, wide), (target, wide * 0.24)] };
        let limbs = stem(g, trunk[i], TreeRole::Branch, &bough, [3, 5, 7][q], |t| shade(mix_color(k.bark[1], k.twig, 0.3 + 0.6 * t), tone), k.species);
        let last = *limbs.last().unwrap();
        let hang = |d: V3| unit(d - Y * (0.95 * k.droop));
        let s = hue(r);
        tuft(g, r, last, target, hang(target - elbow), [4, 5, 7][q], k.open, &s, 1.04, heart);
        // A wide crown needs more twigs to close.
        let twigs = [2, 4, 7][q] + if k.reach.x > 0.3 { [1, 2, 3][q] } else { 0 };
        for t in 0..twigs {
            let f = blend(0.28, 0.96, (t as f32 + r.f()) / twigs as f32);
            let (m, p, rad) = along(&bough, f);
            let d = hang(unit(radial(r.f() * TAU) * 0.85 + unit(p - heart) * 0.8 + Y * r.range(-0.15, 0.6)));
            let tip = p + d * (h * r.range(0.055, 0.12) * (1. + 0.7 * k.droop.max(0.)));
            let s = hue(r);
            let deep = saturate(length((tip - heart) / reach));
            let light = blend(0.70, 1.1, deep) * blend(0.9, 1.08, saturate(0.5 + 0.5 * (tip.y - heart.y) / reach.y));
            let bearer = if q > 0 { treeparts::rod(g, limbs[m], TreeRole::Branch, p, tip, max(0.005, rad * 0.44), 0.0035, [0, 4, 5][q], shade(k.twig, tone), k.species) } else { limbs[m] };
            tuft(g, r, bearer, if q > 0 { tip } else { p }, d, [3, 4, 6][q], k.open * 1.05, &s, light, heart);
            if q == 2 { tuft(g, r, bearer, blend(p, tip, 0.5), d, 3, k.open * 1.1, &s, light * 0.92, heart); }
        }
    }
    let (top, below) = (points[points.len() - 1].0, points[points.len() - 2].0);
    let s = hue(r);
    tuft(g, r, *trunk.last().unwrap(), top, top - below, [4, 5, 7][q], k.open.max(0.8), &s, 1.08, heart);
}

/// Many stems from one stool. `spread` is how far they lean apart, from 0 for
/// upright rods to 1 for a bush that lies on the ground.
struct Bush { species: Species, stems: [i32; 2], radius: [f32; 2], spread: f32, twigs: i32, bark: C, leaf: [f32; 2], tuft: i32,
    /// Lowest leaves, as a share of a stem, and breadth of the stool in metres.
    low: f32, stool: f32 }
const HAZEL: Bush = Bush { species: Species::Hazel, stems: [6, 11], radius: [0.0065, 0.0135], spread: 0.42, twigs: 3, bark: 0x8a6446, leaf: [0.34, 0.20], tuft: 3, low: 0.26, stool: 0.11 };
const SALLOW: Bush = Bush { species: Species::Willow, stems: [7, 13], radius: [0.005, 0.0105], spread: 0.5, twigs: 3, bark: 0x8b8440, leaf: [0.42, 0.13], tuft: 3, low: 0.22, stool: 0.09 };
const JUNIPER: Bush = Bush { species: Species::Juniper, stems: [8, 13], radius: [0.007, 0.0145], spread: 0.55, twigs: 8, bark: 0x7a5a45, leaf: [0.23, 0.105], tuft: 4, low: 0.05, stool: 0.10 };

/// Grow a bush of height `h`. Its stems are thin enough to break by hand.
pub fn bush(g: &mut Mesh, species: Species, r: &mut RNG, base: V3, h: f32, tint: C) {
    let k = match species { Species::Willow => &SALLOW, Species::Juniper => &JUNIPER, _ => &HAZEL };
    let grown = clamp(h / 2.4, 0.4, 1.3);
    let girth = k.radius[1] * grown;
    // The stool holds every stem, and stays in the ground when they are gone.
    let stool = treeparts::rod(g, -1, TreeRole::Trunk, base - Y * 0.22, base + Y * 0.01, girth * 2.6, girth * 2.1, 7, shade(k.bark, 0.8), k.species);
    let stems = k.stems[0] + r.pick(k.stems[1] - k.stems[0] + 1);
    let turn = r.f() * TAU;
    let heart = base + Y * (h * 0.5);
    for i in 0..stems {
        let n = radial(turn + i as f32 * 2.39996 + r.range(-0.3, 0.3));
        let out = k.spread * (0.25 + 0.75 * ((i as f32 + 0.5) / stems as f32).sqrt()) * r.range(0.75, 1.2);
        let len = h * r.range(0.72, 1.08);
        let wide = r.range(k.radius[0], k.radius[1]) * grown;
        let a = base + n * (k.stool * r.range(0.3, 1.)) - Y * 0.03;
        let elbow = a + unit(Y + n * out) * (len * 0.5);
        let tip = elbow + unit(Y * (1. - 0.25 * k.spread) + n * (out * 1.5)) * (len * 0.5);
        let points = [(a, wide), (elbow, wide * 0.68), (tip, wide * 0.25)];
        let limbs = stem(g, stool, TreeRole::Branch, &points, 5, |t| shade(k.bark, blend(0.86, 1.12, t)), k.species);
        let s = Shoot { species: k.species, length: k.leaf[0] * clamp(grown, 0.55, 1.), width: k.leaf[1] * clamp(grown, 0.55, 1.), tint: shade(tint, r.range(0.84, 1.14)) };
        tuft(g, r, *limbs.last().unwrap(), tip, tip - elbow, k.tuft, 0.8, &s, 1.06, heart);
        for t in 0..k.twigs {
            let f = blend(k.low, 0.93, (t as f32 + r.f()) / k.twigs as f32);
            let (m, p, rad) = along(&points, f);
            let d = unit(radial(r.f() * TAU) * 0.8 + n * 0.45 + Y * r.range(0.25, 0.95));
            let end = p + d * (h * r.range(0.09, 0.2));
            let twig = treeparts::rod(g, limbs[m], TreeRole::Branch, p, end, max(0.0028, rad * 0.5), 0.0018, 4, shade(k.bark, 0.92), k.species);
            tuft(g, r, twig, end, d, k.tuft, 0.95, &s, blend(0.76, 1.06, f), heart);
            if k.species == Species::Juniper { tuft(g, r, twig, blend(p, end, 0.4), d + n * 0.4, 2, 1.1, &s, blend(0.70, 1., f), heart); }
        }
    }
}

/// Rot at which wood is soft enough for fungi. It holds little by then.
pub const SOFT: u8 = 131;
/// Shelves of fungus and a coat of moss on soft wood, for whoever wants to
/// know where a log gives way first. `above` is up as the wood lies.
/// They are part of the wood: a cut shares them out and a carried log keeps them.
/// They feed on it too, so all their weight comes out of the limb they grow on.
pub fn fruit(g: &mut Mesh, r: &mut RNG, above: V3) -> bool {
    let stout = |l: &TreeLimb| matches!(l.role, TreeRole::Trunk | TreeRole::Branch | TreeRole::Extension) && l.r0 > 0.035 && l.net_volume == 0.;
    let hosts: Vec<usize> = (0..g.limbs.len()).filter(|&i| stout(&g.limbs[i])).collect();
    let grown = |l: &TreeLimb| l.role == TreeRole::Foliage && g.v[l.first as usize].attrs & 255 == PETAL;
    if g.tree_id == 0 || hosts.is_empty() || g.limbs.iter().any(grown) { return false; }
    for &i in &hosts {
        let l = g.limbs[i];
        let axis = unit(l.b - l.a);
        for v in &mut g.v[l.first as usize..(l.first + l.count) as usize] {
            let out = v.pos() - l.a;
            let out = unit(out - axis * dot(out, axis) + axis * 1.0e-6);
            // Moss keeps to the top, or to the foot of a stump.
            let share = max(smooth(0.1, 0.8, dot(out, above)), 0.6 * smooth(0.5, 0.9, dot(axis, above).abs()));
            let bark = rgb(v.albedo & 0xffffff);
            v.tint(hex(bark * blend(V3::splat(1.), v3(0.70, 0.86, 0.50), share)));
        }
    }
    let hue = [0xd9a860, 0xc98a4e, 0xe5d3b0][r.pick(3) as usize];
    for k in 0..6 + r.pick(5) {
        // Most sit on the stem, where the wood is thickest.
        let host = if k % 4 == 3 { hosts[r.pick(hosts.len() as i32) as usize] } else { hosts[k as usize % hosts.len().min(3)] };
        let l = g.limbs[host];
        let axis = unit(l.b - l.a);
        let side = unit(cross(axis, if axis.y.abs() < 0.9 { Y } else { X }));
        let turn = r.f() * TAU;
        let mut n = side * turn.cos() + cross(axis, side) * turn.sin();
        if dot(n, above) < -0.2 { n = -n; }
        let t = r.range(0.12, 0.9);
        let foot = blend(l.a, l.b, t) + n * (blend(l.r0, l.r1, t) * 0.88);
        // A shelf stays level, whichever way the wood fell.
        let flat = above - n * dot(above, n);
        let flat = if length_squared(flat) > 0.05 { unit(flat) } else { axis };
        let (across, size) = (cross(flat, n), clamp(l.r0 * r.range(0.6, 1.4), 0.035, 0.13));
        let first = g.v.len();
        const RIM: usize = 6;
        let rim = |k: usize| { let a = PI * (k as f32 / RIM as f32 - 0.5); foot + (n * a.cos() + across * (0.8 * a.sin())) * size };
        let (top, low) = (foot + flat * (0.3 * size), foot - flat * (0.12 * size));
        for k in 0..RIM {
            for (a, b, c, tone) in [(top, rim(k), rim(k + 1), hue), (low, rim(k + 1), rim(k), 0xefe3c8)] {
                let up = if tone == hue { flat } else { -flat };
                if dot(cross(b - a, c - a), up) >= 0. { g.tri(a, b, c, tone, PETAL); } else { g.tri(a, c, b, tone, PETAL); }
            }
        }
        treeparts::foliage(g, host as i32, foot, first);
        let shelf = g.limbs.len() - 1;
        let grams = g.limbs[shelf].grams.min(g.limbs[host].grams - 1);
        g.limbs[shelf].set_mass(grams as i64 * 1000);
        g.limbs[host].grams -= grams;
    }
    true
}

/// Radius at the foot of a young shoot.
pub const SHOOT: f32 = 0.0055;
/// Add a hand's breadth to a shoot, or start one on the limb `parent`.
pub fn sprout(g: &mut Mesh, species: Species, r: &mut RNG, parent: i32, a: V3, along: V3, foot: f32, tint: C) {
    let k = if species == Species::Willow { &SALLOW } else { &HAZEL };
    let tip = a + unit(along + radial(r.f() * TAU) * 0.18 + Y * 0.12) * r.range(0.08, 0.14);
    let limb = treeparts::rod(g, parent, TreeRole::Branch, a, tip, foot, foot * 0.9, 5, shade(k.bark, 1.1), k.species);
    let s = Shoot { species: k.species, length: k.leaf[0] * 0.6, width: k.leaf[1] * 0.6, tint: shade(tint, r.range(0.9, 1.14)) };
    tuft(g, r, limb, tip, tip - a, 3, 0.8, &s, 1.06, a);
}

#[cfg(test)]
mod checks {
    use super::*;
    fn grow(id: u64, decay: u8, work: impl Fn(&mut Mesh, &mut RNG)) -> Mesh {
        let mut m = Mesh { tree_id: id, decay, ..Default::default() };
        work(&mut m, &mut RNG::new(id as u32));
        assert!(treeparts::valid(&m));
        m
    }
    #[test]
    fn trees_are_sound_timber() {
        for species in [Species::Birch, Species::Oak, Species::Willow] {
            for quality in 0..3 { for h in [1.6, 5., 11.] {
                let m = grow(77, 0, |m, r| tree(m, species, r, V3::ZERO, h, 0x5f8a3c, quality));
                let top = m.v.iter().fold(0f32, |t, v| t.max(v.y));
                assert!((0.8..1.35).contains(&(top / h)), "{species:?} {quality} {h}: {top}");
                assert!(m.limbs.iter().all(|l| l.role == TreeRole::Foliage || treeparts::species(&m, l) == species));
                if h == 5. { println!("{species:?} {quality}: {} triangles, {} limbs, {:.0} kg", m.v.len() / 3, m.limbs.len(), treeparts::milligrams(&m) as f64 * 1e-6); }
            } }
        }
    }
    #[test]
    fn soft_wood_shows() {
        let mut m = grow(9, SOFT, |m, r| tree(m, Species::Oak, r, V3::ZERO, 6., 0x5f8a3c, 1));
        let (limbs, corners, mass) = (m.limbs.len(), m.v.len(), treeparts::milligrams(&m));
        assert!(fruit(&mut m, &mut RNG::new(4), X) && treeparts::valid(&m));
        assert!(m.limbs.len() >= limbs + 3 && m.v.len() > corners);
        assert!(treeparts::milligrams(&m) == mass, "fungi grew out of nothing");
        let shelves: i64 = m.limbs[limbs..].iter().map(|l| l.milligrams()).sum();
        assert!(shelves >= 1000 && m.limbs[..limbs].iter().map(|l| l.milligrams()).sum::<i64>() == mass - shelves);
        assert!(!fruit(&mut m, &mut RNG::new(4), X), "fungus grew on fungus");
    }
    #[test]
    fn bushes_offer_sticks() {
        for species in [Species::Hazel, Species::Willow, Species::Juniper] { for h in [1.1, 2.4] {
            let m = grow(31, 0, |m, r| bush(m, species, r, V3::ZERO, h, 0x5f8a3c));
            // A hand can take a stem of up to about 25 mm across.
            let sticks = m.limbs.iter().filter(|l| l.role == TreeRole::Branch && l.r0 > 0.003 && 2. * l.r0 < 0.045 && distance(l.a, l.b) > 0.3).count();
            assert!(sticks >= 4, "{species:?} {h}: {sticks}");
            println!("{species:?} {h} m: {} triangles, {sticks} sticks, {:.1} kg", m.v.len() / 3, treeparts::milligrams(&m) as f64 * 1e-6);
        } }
    }
    #[test]
    fn rot_takes_weight_and_strength() {
        let [sound, rotten] = [0, 255].map(|decay| grow(5, decay, |m, r| tree(m, Species::Oak, r, V3::ZERO, 6., 0x5f8a3c, 1)));
        let wood = |m: &Mesh| treeparts::weight(m, &m.limbs[0]) as f32;
        assert!((wood(&rotten) / wood(&sound) - 0.55).abs() < 0.01);
        assert!(treeparts::wood(&rotten, &rotten.limbs[0]).strength < 0.2 * treeparts::wood(&sound, &sound.limbs[0]).strength);
    }
}
