pub use crate::field_run::*;
use crate::error::{fail, Res};

/// Reproducible camera positions only. Every swing, crack, release and
/// landing goes through the same fixed-step player actions as a live run.
#[derive(Clone, Copy, Debug)]
pub struct ImpactStudy {
    pub player: Eye,
    pub site: V3, pub normal: V3, pub edge_point: V3, pub foundation: V3,
    pub swings: i32, pub tree: i32,
    pub clock: f32,
}
impl Default for ImpactStudy {
    fn default() -> Self {
        ImpactStudy { player: Eye::default(), site: V3::ZERO, normal: V3::ZERO, edge_point: V3::ZERO, foundation: V3::ZERO, swings: 0, tree: -1, clock: 0. }
    }
}
/// An eye with its own field of view, turned towards `target`.
pub(crate) fn watching(p: V3, fov: f32, target: V3) -> Eye {
    let mut e = Eye { p, yaw: 0., pitch: 0., fov };
    e.look_at(target);
    e
}
impl ImpactStudy {
    pub fn has(name: &str) -> bool { matches!(name, "knap" | "scar" | "worn" | "fresh" | "ruin" | "pickwood" | "post" | "struck") }
    pub fn start(&mut self, w: &mut World, name: &str) -> Res {
        let mut f = FieldRun::new(w);
        f.first_tools()?;
        if name == "ruin" || name == "post" {
            f.backpack()?;
            f.house(6)?;
            f.equip(Item::Axe)?;
            let p = &f.w.housing.houses[0].plan;
            self.foundation = up(p.center, p.level);
            self.site = house_art::post(p, 0, 0).at_height(p.level + 1.29);
            let post = p.stock[1][0].clone();
            let ok = f.aim_post(&post, self.site, 0);
            f.require(ok, "reach supporting post")?;
        } else if name == "pickwood" {
            f.backpack()?;
            f.eye = f.w.camera(0.);
            self.tree = f.face_tree(false)?;
            self.site = FieldRun::cut_site(&f.w.forest.trees[self.tree as usize]);
            f.equip(Item::Pick)?;
            let ok = f.aim_blow(self.tree, 0);
            f.require(ok, "pick edge meets wood")?;
        } else {
            if f.w.scene != 0 { fail!("The quarry camera is on the coast"); }
            f.equip(Item::Axe)?;
            f.eye = f.quarry();
            let hit = f.forecast(f.eye);
            f.require(hit.surface == Impact::Rock, "quarry")?;
            self.site = hit.point;
            self.normal = hit.normal;
            self.edge_point = hit.tool_point;
            if name == "worn" || name == "struck" {
                for _ in 0..4 { f.chop()?; }
                f.wait(0.74);
                // No aiming mark across the scar being inspected.
                if name == "struck" { f.w.actions.held = Item::Count; }
            }
        }
        if name == "fresh" || name == "worn" {
            // Turn towards open sky to inspect the exact retained flake.
            f.eye = f.w.camera(0.33);
            f.eye.yaw = -0.64;
            f.eye.pitch = 0.1;
        }
        self.player = f.eye;
        w.actions.notice = 0.;
        w.actions.cues.clear();
        Ok(())
    }
    pub fn frame(&mut self, w: &mut World, name: &str, t: f32, dt: f32) -> Eye {
        let house = name == "ruin" || name == "post";
        let wood = name == "pickwood";
        let blade = name == "worn" || name == "fresh";
        if !blade && name != "struck" && w.actions.swing == 0. && self.clock >= 0.19 + self.swings as f32 * 0.67 {
            let mut swing = self.swings < if name == "knap" { 4 } else { 1 };
            let mut route = FieldRun::new(w);
            if house && self.swings != 0 && !route.w.housing.houses.is_empty() {
                let p = &route.w.housing.houses[0].plan;
                swing = p.panels[0] != HousePart::Empty && {
                    let post = p.stock[1][0].clone();
                    route.aim_post(&post, self.site, self.swings)
                };
                if swing { self.player = route.eye; }
            }
            if wood && self.swings != 0 && self.swings < 3 {
                swing = route.aim_blow(self.tree, self.swings);
                if swing { self.player = route.eye; }
            }
            if swing {
                Actions::use_(w, self.player);
                Actions::release_use(w, self.player);
                self.swings += 1;
            }
        }
        w.step(self.player, dt as f64);
        self.clock += dt;
        let site = self.site;
        if blade {
            let frame = stroke_pose(self.player, &w.actions.edge, 0., w.meadow.clock, 0.).frame;
            let target = frame.point(self.edge_point) - frame.x * 0.014;
            let view = frame.z * if dot(frame.z, self.player.p - target) > 0. { 1f32 } else { -1. };
            return watching(target + unit(view + frame.x * (1.42 - 0.76 * t) + frame.y * 0.23) * 0.124, 34., target);
        }
        if name == "scar" || name == "struck" {
            let scar = name == "scar";
            return watching(site + unit(self.normal * 0.76 + self.player.right() * (0.96 - t * 0.36) + Y * 0.16) * if scar { 0.223f32 } else { 0.133 },
                if scar { 40. } else { 32. }, site);
        }
        if name == "post" { return watching(site + v3(0.41, 0.12, 0.442), 37., site); }
        if house {
            let center = self.foundation + Y * blend(1.37, 0.81, smooth(0.38, 1.25, self.clock));
            return watching(center + v3(-3.1 + 1.2 * t, 2.01 + 0.54 * t, 4.62), 51., center);
        }
        if wood && self.clock > 0.87 { return watching(site + radial(1.03) * 0.735 + Y * 0.085, 42., site); }
        self.player
    }
}
