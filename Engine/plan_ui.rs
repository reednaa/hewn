use crate::housing::*;
use crate::ink::{ink_tint, Face, Ink, InkPoint};
use crate::panel_art::palette::{CREAM, LEAF, MINT, MUTED, NIGHT};
use crate::panel_layout::rect;

const EDGE: f32 = 36.;
const CENTER: V2 = v2(1157., 583.);

/// Flat shapes in HUD coordinates.
struct Pen<'a> { ui: &'a mut Ink }
impl Pen<'_> {
    fn tri(&mut self, points: [V2; 3], tint: C, alpha: f32) {
        let points = points.map(|p| InkPoint { pos: self.ui.position(p), uv: Ink::WHITE, tint: ink_tint(tint, alpha), ..Default::default() });
        self.ui.vertices.extend(points);
    }
    fn quad(&mut self, [a, b, c, d]: [V2; 4], tint: C, alpha: f32) {
        self.tri([a, b, c], tint, alpha);
        self.tri([a, c, d], tint, alpha);
    }
    fn stroke(&mut self, a: V2, b: V2, width: f32, tint: C, alpha: f32) {
        let d = normalize(b - a) * (width * 0.5);
        let n = v2(-d.y, d.x);
        self.quad([a - n, a + n, b + n, b - n], tint, alpha);
    }
    fn arrow(&mut self, p: V2, size: f32, color: C) {
        for side in [-0.81f32, 0.81] { self.tri([p - v2(0., size), p + v2(0., size * 0.36), p + v2(side, 0.78) * size], color, 1.); }
    }
}

/// A projected plan stays legible after the near wall occludes the other
/// three. Screen up follows the view, so the player's arrow always faces up.
pub fn plan_ui(ui: &mut Ink, h: &Housing, eye: Eye) {
    if !h.active || h.selected() == HousePart::Empty { return; }
    let accent = h.preview_color;
    let plan = h.proposed();
    let (east, north) = (eye.right().xz(), v2(eye.yaw.sin(), -eye.yaw.cos()));
    let project = |d: V2| v2(dot(d, east), -dot(d, north));

    ui.bevel_at(rect(1065., 480., 184., 205.), 5., NIGHT, 0.89);
    ui.label_in(CENTER.x, 509., "Floor plan", 18., CREAM, Face::Book, 0.5);
    for y in [520., 647.] { ui.line(1084., y, 146., 1., MUTED, 0.27); }
    ui.label(1102., 670., "You", 14., CREAM);
    ui.line(1146., 663., 16., 4., accent, 1.);
    ui.label(1170., 670., "Selected", 14., MUTED);
    let mut pen = Pen { ui };
    pen.arrow(v2(1089., 665.), 6., CREAM);

    let (x, z) = (project(plan.right(0)), project(plan.front(0)));
    let square = |at: V2, r: f32| [at - x * r - z * r, at + x * r - z * r, at + x * r + z * r, at - x * r + z * r];
    let floor = h.selected() == HousePart::Deck;
    let roof = h.selected() == HousePart::Roof;
    pen.quad(square(CENTER, EDGE), if floor { accent } else { LEAF }, if floor { 0.23 } else { 0.76 });
    for s in [-1f32, 1.] {
        let row = CENTER + x * (s * (EDGE - 2.));
        pen.stroke(row - z * EDGE, row + z * EDGE, 2., MUTED, 0.46);
    }

    let fitted = h.houses.get(h.selected_house() as usize).map(|h| &h.plan);
    if plan.roof {
        let (length, width) = (project(plan.front(plan.gable)) * EDGE, project(plan.right(plan.gable)) * EDGE);
        let shade = if roof { accent } else { MUTED };
        for s in [-1f32, 1.] {
            let row = CENTER + width * (0.245 * s);
            pen.stroke(row - length, row + length, if roof { 3. } else { 1.5 }, shade, if roof { 0.94 } else { 0.47 });
        }
        for k in -4..=4i32 {
            let row = CENTER + length * (k as f32 * 0.174);
            // The middle rows are laced before the outer ones.
            let ordinal = (k > 0) as i32 + if k.abs() < 3 { 0 } else { 2 };
            let laced = fitted.is_some_and(|p| p.courses(5) > ordinal);
            let (weight, tint, alpha) = if laced { (3., MINT, 0.74) } else { (1.25, shade, if roof { 0.68 } else { 0.25 }) };
            pen.stroke(row - width * 0.307, row + width * 0.307, weight, tint, alpha);
        }
    }

    for i in 0..4 {
        let (right, out) = (project(plan.right(i)), project(plan.front(i)));
        let p = |across: f32, depth: f32| CENTER + right * across + out * (EDGE + depth);
        let chosen = i == h.selected_side();
        let selected = chosen && !floor && !roof;
        let ink = if selected || floor { accent } else { 0xe3be8a };
        let part = plan.panels[i as usize];
        if part == HousePart::Empty {
            for tick in -3..=3 { let u = tick as f32 * 10.; pen.stroke(p(u - 3., 0.), p(u + 3., 0.), 2., ink, 0.62); }
            // This notch marks the first door suggested after grading.
            if floor && chosen { for u in [-8., 8.] { pen.stroke(p(u, -8.), p(0., -2.), 2., accent, 1.); } }
        } else {
            let gap = match part { HousePart::Wall => 0., HousePart::Door => 13., _ => 16. };
            for s in [-1f32, 1.] { pen.stroke(p(s * EDGE, 0.), p(s * gap, 0.), if selected { 6. } else { 4. }, ink, 1.); }
            if part == HousePart::Window {
                for sign in [-1f32, 1.] {
                    pen.stroke(p(-gap, sign * 2.), p(gap, sign * 2.), 1.5, ink, 1.);
                    pen.stroke(p(sign * 5., -2.), p(sign * 5., 2.), 1.5, ink, 1.);
                }
            }
            if part == HousePart::Door {
                let hinge = p(-gap, 0.);
                let mut last = p(gap, 0.);
                for k in 1..=9 {
                    let (sin, cos) = (k as f32 * PI / 18.).sin_cos();
                    let q = hinge + (right * cos - out * sin) * (gap * 2.);
                    pen.stroke(last, q, 1.25, ink, 0.73);
                    last = q;
                }
                pen.stroke(hinge, if plan.open[i as usize] { last } else { p(5., -18.) }, 2.5, ink, 1.);
            }
            let n = fitted.map_or(0, |p| p.courses(i + 1));
            for k in 0..n {
                let u = (k as f32 - 0.5 * (n - 1) as f32) * 10.;
                pen.stroke(p(u - 3., 5.), p(u + 3., 5.), 2.5, MINT, 1.);
            }
            if selected { pen.stroke(p(-EDGE, -5.), p(EDGE, -5.), 2., ink, 0.43); }
        }
        pen.quad(square(p(EDGE, 0.), 3.), if floor { accent } else { CREAM }, 1.);
    }
    let mut player = project(eye.p.xz() - plan.center) * (EDGE / HousePlan::RADIUS);
    if length_squared(player) > sq(53.) { player = normalize(player) * 53.; }
    pen.arrow(CENTER + player, 9., NIGHT);
    pen.arrow(CENTER + player, 6.7, CREAM);
}
