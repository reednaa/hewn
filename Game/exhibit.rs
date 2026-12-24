pub use crate::engine_exhibit::EngineExhibit;
pub use crate::field_run::*;
pub use crate::gas_exhibit::*;
pub use crate::impact_study::*;
pub use crate::walker::*;
use crate::error::{fail, Error, Res};
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct Exhibit {
    pub impact: ImpactStudy,
    pub engine: Option<EngineExhibit>,
    pub gas: Option<GasExhibit>,
    pub ready: bool, pub using_tool: bool, pub released: bool,
    pub count: i32, pub id: i32,
    pub elapsed: f32, pub release_time: f32,
    pub site: V3,
    pub operator_eye: Eye,
    pub visitor: Walker,
    pub injury: crate::injury_exhibit::Injury,
}
impl Default for Exhibit {
    fn default() -> Self {
        Exhibit { impact: ImpactStudy::default(), engine: None, gas: None, ready: false, using_tool: false, released: false, count: 0, id: -1, elapsed: 0., release_time: -1.,
            site: V3::ZERO, operator_eye: Eye::default(), visitor: Walker::default(), injury: Default::default() }
    }
}
fn swing(w: &mut World, e: Eye) -> bool {
    let used = Actions::use_(w, e);
    Actions::release_use(w, e);
    used
}
impl Exhibit {
    /// How many moments a frame of film needs. Slow motion needs fewer.
    pub fn shutter(&self, most: i32) -> i32 { self.engine.as_ref().map_or(most, |e| e.shutter(most)) }
    /// Seconds of the world, for a shot that has a pace of its own.
    pub fn clock(&self) -> Option<f64> { self.engine.as_ref().map(|e| e.world) }
    pub fn has(shot: &str) -> bool {
        ImpactStudy::has(shot) || EngineExhibit::has(shot) || GasExhibit::has(shot) || matches!(shot, "smelt" | "drop" | "practice" | "grasscut" | "bough" | "pinewind" | "fern" | "leafwalk" | "meadowwalk"
            | "stone" | "landing" | "canopy" | "notch" | "cutaway" | "specimen" | "select" | "inspectbow" | "frame" | "roof" | "timber"
            | "buck" | "haul" | "start" | "axe" | "pick" | "bow" | "spade" | "archery" | "fell" | "mine" | "build" | "home" | "inside"
            | "pack" | "materials" | "craft" | "fallen" | "entry" | "basket" | "store" | "notes" | "wound" | "limb" | "slice" | "injury")
    }
    /// The pine beside the outcrop in the landing regression. This selects
    /// a specimen. Its broken bonds, direction of fall and contacts are solved.
    pub fn outcrop(f: &mut FieldRun) -> Res<i32> {
        if f.w.scene == 0 {
            f.equip(Item::Axe)?;
            if let Some(i) = f.w.forest.trees.iter().position(|t| distance(t.base.xz(), v2(-13.39, 5.24)) < 0.12) { return Ok(i as i32); }
        }
        f.face_tree(false)
    }
    pub fn start(&mut self, w: &mut World, shot: &str) -> Res {
        if w.study { fail!("A field capture needs natural resources"); }
        if ImpactStudy::has(shot) {
            self.impact.start(w, shot)?;
            self.ready = true;
            return Ok(());
        }
        if EngineExhibit::has(shot) { self.engine = Some(EngineExhibit::new(w)?); self.ready = true; return Ok(()); }
        if GasExhibit::has(shot) { self.gas = Some(GasExhibit::new(w)); self.ready = true; return Ok(()); }
        match shot {
            "leafwalk" | "meadowwalk" => {
                let p = if shot == "leafwalk" { v2(w.path(12.2), 12.2) } else { v2(-2.1, 10.48) };
                self.operator_eye = Eye::new(up(p, w.floor(p) + 1.58), 0., -0.97);
            }
            "start" | "materials" | "notes" => {
                self.operator_eye = w.camera(0.);
                if shot == "materials" { self.operator_eye.look_at(w.survival.focus(0)); }
            }
            "wound" => self.wounded(w)?,
            "smelt" => self.operator_eye = crate::industry::Bloomery::staged(w),
            "injury" => self.injury = crate::injury_exhibit::Injury::new(w)?,
            "slice" => {
                let bench = crate::slice_exhibit::Bench::new(w)?;
                w.figures.push(bench.person(w, crate::skin::Build::Man));
                w.bench = Some(Box::new(bench));
                self.operator_eye = w.camera(0.);
            }
            "limb" => {
                let eye = w.camera(0.);
                let at = eye.p.xz() + eye.forward().xz() * 1.9;
                w.sitter = Some(Box::new(crate::limb::Sitter::new("Assets/Body/male-arm.body", up(at, w.floor(at)), {
                    // Turn the arm's outer side, which the film looks at, to the sun.
                    w.sun.z.atan2(w.sun.x) + 0.35
                })?));
                self.operator_eye = eye;
            }
            _ => self.prepare(&mut FieldRun::new(w), shot)?,
        }
        w.actions.notice = 0.;
        w.actions.cues.clear();
        self.ready = true;
        Ok(())
    }
    /// One living tree that lost its lower branches at different times, some
    /// flush with the stem and some with a stub left standing.
    fn wounded(&mut self, w: &mut World) -> Res {
        const HOURS: [f32; 6] = [0.02, 0.4, 1.6, 4., 6.5, 40.];
        w.age = 200 * Scar::HOUR;
        w.forest.now = w.age;
        let eye = w.camera(0.).p;
        let tall = |t: &crate::forest::Tree| t.shape.limbs.iter().filter(|l| l.role == TreeRole::Branch && l.parent >= 0 && l.r0 > 0.012 && l.a.y < t.base.y + 4.2).count();
        let i = (0..w.forest.trees.len()).filter(|&i| tall(&w.forest.trees[i]) >= 6)
            .min_by(|&a, &b| distance(w.forest.trees[a].base, eye).total_cmp(&distance(w.forest.trees[b].base, eye)));
        let Some(i) = i else { fail!("No tree with low branches") };
        let tree = &mut w.forest.trees[i];
        let stem = tree.base;
        for k in 0..12 {
            let pick = (1..tree.shape.limbs.len()).filter(|&j| {
                let l = &tree.shape.limbs[j];
                l.role == TreeRole::Branch && l.r0 > 0.010 && l.parent >= 0 && tree.shape.limbs[l.parent as usize].role == TreeRole::Trunk
            }).min_by(|&a, &b| tree.shape.limbs[a].a.y.total_cmp(&tree.shape.limbs[b].a.y));
            let Some(j) = pick else { break };
            let l = tree.shape.limbs[j];
            let along = if k % 3 == 2 { min(0.6, (l.r0 + 0.16) / distance(l.a, l.b)) } else { 0. };
            let cut = treeparts::cut_at(&tree.shape, j as i32, along);
            if !treeparts::split(&mut tree.shape, cut, &mut Mesh::default()) { continue; }
            for s in tree.shape.scars.iter_mut().filter(|s| s.born == 0) {
                s.born = w.age - (HOURS[k / 2] * Scar::HOUR as f32) as u64;
                s.torn = k % 4 == 1;
            }
            if along > 0. { tree.shape.limbs.iter_mut().filter(|m| m.uid == l.uid).for_each(|m| m.role = TreeRole::Extension); }
        }
        // Gather the flush wounds on the near side to compare their ages.
        let shape = &mut tree.shape;
        let flush: Vec<usize> = (0..shape.scars.len()).filter(|&k| !shape.scars[k].end).collect();
        let near = unit(v3(eye.x - stem.x, 0., eye.z - stem.z));
        for (n, &k) in flush.iter().enumerate() {
            let s = shape.scars[k];
            let Some(l) = shape.limbs.iter().find(|l| l.role == TreeRole::Trunk) else { continue };
            let Some(stock) = crate::grain::Stock::of(shape, l) else { continue };
            let (row, column) = ((n / 2) as f32, if n % 2 == 0 { -1. } else { 1. });
            let around = unit(near + cross(Y, near) * (0.42 * column));
            let q = blend(l.a, l.b, saturate((stem.y + 0.95 + 0.34 * row + 0.12 * column - l.a.y) / (l.b.y - l.a.y))) + around * l.r0 * 0.93;
            shape.scars[k] = Scar { limb: l.uid, p: stock.local(q), axis: v3(dot(around, stock.x), dot(around, stock.y), dot(around, stock.z)),
                radius: s.radius.max(0.022), born: w.age - (HOURS[n.min(5)] * Scar::HOUR as f32) as u64, ..s };
        }
        w.forest.rebuild(true);
        let p = stem + near * 1.05 + Y * 1.34;
        self.operator_eye = Eye::new(p, 0., 0.);
        self.operator_eye.look_at(stem + Y * 1.30);
        Ok(())
    }
    fn prepare(&mut self, f: &mut FieldRun, shot: &str) -> Res {
        use Item::*;
        if matches!(shot, "craft" | "select") {
            f.start()?;
            f.craft(Stone, 1)?;
            f.craft(Cord, 2)?;
        } else { f.first_tools()?; }
        if !matches!(shot, "grasscut" | "bough" | "pinewind" | "fern" | "drop" | "practice" | "stone" | "landing" | "canopy" | "notch" | "cutaway"
            | "axe" | "bow" | "fell" | "fallen" | "craft" | "select" | "inspectbow" | "specimen") {
            f.backpack()?;
            if !matches!(shot, "pick" | "mine" | "spade") {
                f.stone()?;
                if !matches!(shot, "pack" | "build" | "timber" | "buck" | "haul") {
                    f.house(6)?;
                    if !matches!(shot, "frame" | "archery" | "roof") { f.cladding()?; }
                }
            }
        }
        self.operator_eye = f.w.camera(0.32);
        match shot {
            "axe" | "pick" | "bow" | "spade" => {
                f.equip(match shot { "axe" => Axe, "pick" => Pick, "spade" => Spade, _ => Bow })?;
                if shot == "bow" {
                    Actions::use_(f.w, self.operator_eye);
                    f.eye = self.operator_eye;
                    f.wait(0.84);
                }
            }
            "pack" | "basket" | "store" => {
                f.collect(Stick, 7, Count)?;
                f.collect(Fibre, 17, Count)?;
                f.craft(Cord, 3)?;
                if shot == "pack" { f.collect(Log, 3, Count)?; } else { f.collect(Stone, 2, Count)?; }
                f.equip(Count)?;
                if shot != "pack" { self.fill_basket(f)?; }
            }
            "timber" | "buck" | "haul" => {
                self.id = f.fell(true)?;
                if shot == "buck" {
                    f.face_section(self.id, 1.07)?;
                    self.operator_eye = f.eye;
                    return Ok(());
                }
                let i = f.section(self.id, 1.07)?;
                let a = f.take_wood(i)?;
                if shot == "haul" {
                    f.equip(Count)?;
                    self.operator_eye = f.eye;
                } else {
                    f.house(1)?;
                    let fitted = f.w.housing.houses[0].plan.stock[0].iter().any(|x| Arc::ptr_eq(x, &a));
                    f.require(fitted, "cut timber installed")?;
                    f.equip(Count)?;
                    self.operator_eye = Eye::at(v3(-2.29, f.w.floor(v2(-2.29, 10.3)) + 1.49, 10.3));
                    self.operator_eye.look_at(v3(-0.96, f.w.ground(-0.96, 8.2) + 0.31, 8.2));
                }
            }
            "grasscut" | "bough" | "pinewind" | "fern" => {
                f.equip(Axe)?;
                let (p, height, yaw, pitch) = match shot {
                    "grasscut" => (v2(-2.12, 5.85), 1.13, 0., -1.18),
                    "fern" => (v2(-8.494311, 11.535654), 1.58, 0.221679, 0.342568),
                    _ => (v2(-5.392250, 11.228230), 1.58, -0.097360, 0.393724),
                };
                self.operator_eye = Eye::new(up(p, f.w.floor(p) + height), yaw, pitch);
            }
            "practice" => {
                f.eye = f.w.camera(0.);
                self.id = f.face_tree(false)?;
                self.operator_eye = f.eye;
            }
            "drop" => {
                // A controlled height test. Take a real section cut in
                // this world, suspend it over the same boulder and release.
                let tree = f.fell(true)?;
                self.id = f.section(tree, 1.07)?;
                f.equip(Count)?;
                let forest = &mut f.w.forest;
                let body = &mut forest.wood[self.id as usize];
                let local = treeparts::frame(&body.shape);
                self.site = v3(-5.187, 3.579, 11.009);
                let target = shaping::along_ref(self.site + Y * 1.09 + X * 0.08, unit(Z + Y * 0.029), X);
                let rotate = |d: V3| target.direction(local.rotate(d));
                body.pose = shaping::Frame { origin: target.origin - rotate(local.center), x: rotate(X), y: rotate(Y), z: rotate(Z) };
                body.motion = Default::default();
                body.leaves = Default::default();
                body.resting = true;
                forest.landing = Default::default();
                forest.rebuild(false);
                self.operator_eye = f.eye;
            }
            "stone" | "landing" | "canopy" => {
                f.eye = f.w.camera(0.);
                self.id = Self::outcrop(f)?;
                self.site = FieldRun::cut_site(&f.w.forest.trees[self.id as usize]);
                f.weaken(self.id, (f.w.scene == 0) as i32)?;
                f.equip(Count)?;
                self.operator_eye = f.eye;
            }
            "fell" | "notch" | "cutaway" => {
                f.eye = f.w.camera(0.);
                self.id = if shot == "cutaway" { Self::outcrop(f)? } else { f.face_tree(false)? };
                let i = self.id as usize;
                self.site = FieldRun::cut_site(&f.w.forest.trees[i]);
                // Start filming partway through the actual cut. Keep every
                // released chip and every prior change to the cross section.
                if shot == "cutaway" && f.w.scene == 0 {
                    while self.count < 22 && !f.w.forest.trees[i].falling() && !f.w.forest.trees[i].cut.felled {
                        let ok = f.aim_blow(self.id, self.count);
                        f.require(ok, "cutaway reach")?;
                        f.chop()?;
                        self.count += 1;
                    }
                    f.aim_blow(self.id, self.count);
                }
                if shot == "notch" {
                    for k in 0..3 {
                        if f.w.forest.trees[i].falling() { break; }
                        let ok = f.aim_blow(self.id, k);
                        f.require(ok, "notch")?;
                        f.chop()?;
                    }
                    f.equip(Count)?;
                }
                self.operator_eye = f.eye;
            }
            "fallen" => {
                self.id = f.fell(false)?;
                f.equip(Count)?;
                self.operator_eye = f.fallen_view(self.id, 0.);
            }
            "mine" => {
                self.id = f.face_source(Stone, Pick)?;
                self.operator_eye = f.eye;
            }
            "archery" => {
                f.equip(Bow)?;
                let mut e = f.building_view();
                e.p.z += 3.3;
                e.p.y = f.w.floor(e.p.xz()) + 1.58;
                e.look_at(f.w.housing.gate_target() + Y * 0.17);
                self.operator_eye = e;
            }
            "inside" | "entry" => {
                self.operator_eye = f.building_view();
                if shot == "inside" {
                    let q = f.w.housing.houses[0].plan.world(0.33, 1., 0);
                    f.w.housing.toggle_door(self.operator_eye);
                    self.operator_eye = Eye { p: up(q, f.w.floor(q) + 1.54), yaw: 0., pitch: -0.17, fov: 76. };
                }
            }
            "build" => {
                self.operator_eye = f.building_view();
                Actions::build_mode(f.w);
                Housing::update(f.w, self.operator_eye);
                f.supply(f.w.housing.selected())?;
                Actions::build_mode(f.w);
            }
            _ => f.equip(Count)?,
        }
        Ok(())
    }
    fn fill_basket(&mut self, f: &mut FieldRun) -> Res {
        self.operator_eye = f.building_view();
        if !f.w.housing.houses[0].plan.open[0] { f.w.housing.toggle_door(self.operator_eye); }
        let p = f.w.housing.houses[0].plan.world(0.21, 1.01, 0);
        self.operator_eye = Eye { p: up(p, f.w.floor(p) + 1.58), yaw: -0.26, pitch: -0.67, fov: 69. };
        if !Storage::create(f.w, self.operator_eye) { return Err(Error::new(f.w.storage.feedback.clone())); }
        for (item, what) in [(Item::Stick, "store sticks"), (Item::Stone, "store stone"), (Item::Arrow, "store arrows")] {
            let ok = f.w.storage.shift(0, &mut f.w.survival.inv, item, 2, 0);
            f.require(ok, what)?;
        }
        self.operator_eye.look_at(f.w.storage.focus(0));
        Ok(())
    }
    pub fn animate(&mut self, w: &mut World, shot: &str, t: f32, dt: f32) -> Res<Eye> {
        if !self.ready { self.start(w, shot)?; }
        if ImpactStudy::has(shot) { return Ok(self.impact.frame(w, shot, t, dt)); }
        if let Some(e) = &mut self.engine { return e.animate(w, shot, t, dt); }
        if let Some(gas) = self.gas { return Ok(gas.animate(w, shot, t, dt)); }
        let tick = dt as f64;
        let mut e = self.operator_eye;
        let site = self.site;
        match shot {
            "leafwalk" | "meadowwalk" => {
                let grass = shot == "meadowwalk";
                let speed = if t > 0.093 && t < 0.72 { 1. } else { 0. };
                if !grass { self.operator_eye.yaw = (w.path(e.p.z - 1.) - e.p.x).atan2(1.); }
                self.visitor.advance(w, &mut self.operator_eye, v2(0., speed), !grass, false, dt);
                w.step(self.operator_eye, tick);
                let mut camera = self.operator_eye;
                // A low observer follows the simulated feet from behind.
                camera.p += cross(Y, camera.right()) * -0.92 - Y * 0.71;
                camera.pitch = -0.65 + if grass { -0.46 * smooth(0.64, 0.94, t) } else { 0.67 * smooth(0.65, 1., t) };
                return Ok(camera);
            }
            "bough" | "fern" | "grasscut" | "pinewind" => {
                if t >= 0.16 && !self.using_tool && shot != "pinewind" { self.using_tool = swing(w, e); }
                match shot {
                    "pinewind" => {
                        e.pitch -= 0.29;
                        e.p += e.forward() * (0.39 * smooth(0.12, 0.87, t));
                    }
                    "grasscut" => {
                        e.p.y -= 0.53 * smooth(0.42, 0.94, t);
                        e.pitch += 0.24 * smooth(0.42, 0.94, t);
                    }
                    _ => e.pitch -= 0.68 * smooth(0.37, 0.92, t),
                }
                // Follow the cut after contact. Keep the grip and the gaze in
                // one camera frame, as they are in the live practice modes.
            }
            "drop" => {
                self.elapsed += dt;
                if self.elapsed >= 0.19 && !self.released {
                    w.forest.wood[self.id as usize].wake();
                    w.forest.rebuild(false);
                    self.released = true;
                }
                let center = site + Y * blend(0.49f32, 0.035, smooth(0.28, 0.97, self.elapsed));
                e = watching(center + radial(t * TAU) * 1.97 + Y * 0.273, 47., center);
            }
            "stone" | "landing" | "canopy" => {
                // Independent camera positions at the cove. Actions, contact
                // points, branch paths and ground response are never scripted.
                w.step(self.operator_eye, tick);
                self.elapsed += dt;
                let cove = w.scene == 0;
                let rock = if cove { v3(-8.37, 3.65, 5.82) } else { site };
                let limb = if cove { v3(-9.06, 3.47, 5.56) } else { site };
                let (center, radius, lift) = match shot {
                    "stone" => (limb, 1.32, 0.36),
                    "canopy" => (w.forest.trees[self.id as usize].base + v3(3.1, 1.03, 0.51), 3.4, 1.75),
                    _ => (rock, 1.78, 0.36),
                };
                if shot == "landing" && cove { return Ok(watching(center + radial(1.39 + 0.18 * t) * 0.821 + Y * 0.126, 52., center)); }
                return Ok(watching(center + radial(t * TAU) * radius + Y * lift, 54., center));
            }
            "limb" => {
                let s = w.sitter.as_mut().unwrap();
                s.stage(t);
                let (view, wide) = s.view(t);
                w.step(self.operator_eye, tick);
                return Ok(watching(view, wide, w.sitter.as_ref().unwrap().focus()));
            }
            "injury" => return self.injury.film(w, t),
            "slice" => {
                let (view, wide, focus) = w.bench.as_ref().unwrap().view(t);
                w.look = w.bench.as_ref().unwrap().look(t);
                w.step(self.operator_eye, tick);
                return Ok(watching(view, wide, focus));
            }
            "notch" | "fell" | "cutaway" => return Ok(self.film_cut(w, shot, t, dt)),
            "buck" => if !self.using_tool && t > 0.16 { self.using_tool = swing(w, e); },
            "home" | "frame" | "roof" | "build" => {
                let view = self.film_house(w, shot, t)?;
                let angle = if shot == "home" { blend(-0.49f32, 0.215, smooth(0., 1., t)) } else { blend(-0.43f32, 0.11, t) };
                let p = v2(0., 8.) + v2(angle.sin(), angle.cos()) * if shot == "home" { 6.71 } else { 7.3 };
                let level = w.housing.houses.first().map_or_else(|| w.ground(0., 9.55) + 0.25, |h| h.plan.level);
                e = watching(up(p, level + 2.48 + 0.46 * (PI * t).sin()), 50., v3(0., level + 1.62, 8.));
                w.step(if shot == "build" && self.count < 6 { view } else { e }, tick);
                return Ok(e);
            }
            "fallen" => e = FieldRun::new(w).fallen_view(self.id, t),
            "entry" => {
                if t > 0.11 && !self.using_tool {
                    Actions::interact(w, e);
                    self.using_tool = true;
                }
                let z = 11.5 - 3.69 * smooth(0.2, 0.72, t);
                e.p = v3(0., w.floor(v2(0., z)) + 1.58, z);
                e.pitch = blend(-0.36f32, 0.045, smooth(0., 0.5, t));
                e.yaw = -PI * 0.5 * smooth(0.6, 0.95, t);
            }
            "mine" | "archery" => {
                if t >= 0.125 && !self.using_tool { self.using_tool = Actions::use_(w, e); }
                if self.using_tool && !self.released && t > if shot == "archery" { 0.483 } else { 0.213 } {
                    Actions::release_use(w, e);
                    self.released = true;
                }
                if shot == "archery" {
                    e.p.z -= smooth(0.574, 0.934, t) * 4.1;
                    e.p.y = w.floor(e.p.xz()) + 1.58;
                    e.look_at(w.housing.gate_target());
                }
            }
            _ => {}
        }
        w.step(e, tick);
        Ok(e)
    }
    fn film_cut(&mut self, w: &mut World, shot: &str, t: f32, dt: f32) -> Eye {
        let i = self.id as usize;
        let down = |w: &World| w.forest.trees[i].falling() || w.forest.trees[i].cut.felled;
        if shot != "notch" && self.elapsed > 0.19 && w.actions.swing == 0. && !down(w) {
            let mut f = FieldRun::new(w);
            let aimed = f.aim_blow(self.id, self.count);
            self.count += 1;
            if aimed {
                self.operator_eye = f.eye;
                swing(w, self.operator_eye);
            }
        }
        if self.release_time > 0. && w.actions.held == Item::Axe && w.actions.swing == 0. { Actions::equip(w, Item::Count); }
        w.step(self.operator_eye, dt as f64);
        self.elapsed += dt;
        if down(w) && self.release_time < 0. { self.release_time = self.elapsed; }
        if (shot == "fell" || self.elapsed < 1.267) && shot != "notch" && self.release_time < 0. { return self.operator_eye; }
        let since = self.elapsed - self.release_time;
        if self.release_time < 0. || since < 0.166 {
            let (angle, reach) = if shot == "notch" { (blend(0.61f32, 1.72, t), 0.624) } else { (0.81, 0.743) };
            return watching(self.site + radial(angle) * reach + Y * 0.087, 44., self.site + Z * 0.103);
        }
        let tree = &w.forest.trees[i];
        let (base, h) = (tree.base, tree.height);
        let u = smooth(0.3, 2.63, since);
        if shot == "cutaway" && w.scene == 0 {
            let view = base + v3(h * 0.33, h * 0.31, 0.29);
            return watching(view + radial(4.38 + 0.185 * u) * (0.85 * h) + Y * 1.2, 60., view);
        }
        let view = base + v3(0.11, h * blend(0.46f32, 0.27, u), blend(0.56f32, 1.14, u));
        watching(view + v3(h * blend(0.925f32, 0.77, u), blend(-0.31f32, 0.75, u), h * 0.506), 59., view)
    }
    /// Continue the construction shown in this shot. Returns the builder's view.
    fn film_house(&mut self, w: &mut World, shot: &str, t: f32) -> Res<Eye> {
        let mut f = FieldRun::new(w);
        f.eye = f.building_view();
        let desired = match shot {
            "build" => clamp((t * 20. + 0.2) as i32, 0, 18),
            "roof" => 6 + clamp((t * 13.) as i32, 0, 12),
            _ => return Ok(f.eye),
        };
        if shot == "roof" { self.count = max(self.count, 6); }
        while self.count < desired {
            if self.count >= 6 {
                if !f.lace()? { break; }
                self.count += 1;
                continue;
            }
            let ok = Actions::build(f.w, f.eye, false);
            f.require(ok, "filmed placement")?;
            self.count += 1;
            if self.count < 6 {
                Housing::update(f.w, f.eye);
                f.supply(f.w.housing.selected())?;
                if !f.w.housing.active { Actions::build_mode(f.w); }
            }
        }
        Ok(f.eye)
    }
}
