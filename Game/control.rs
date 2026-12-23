use crate::{walker::Walker, world::*};
#[derive(Default)]
pub struct Control {
    pub timeout: u32,
    pub using: u32,
    pub axes: V2,
    pub run: bool,
    pub crouch: bool,
    pub ticks: u32,
    pub goal: Option<V3>,
    pub status: String,
}
impl Control {
    pub fn walk(&mut self, w: &mut World, e: &mut Eye, walker: &mut Walker, dt: f32) {
        let mut axes = self.axes;
        let moving = self.ticks > 0;
        if self.ticks == 0 {
            axes = V2::ZERO;
        } else {
            self.ticks -= 1;
            if let Some(p) = self.goal {
                let d = p.xz() - e.p.xz();
                if length(d) < 0.36 {
                    self.status = "arrived".into();
                    self.ticks = 0;
                    axes = V2::ZERO;
                } else {
                    let f = normalize(d);
                    axes = v2(dot(e.right().xz(), f), dot(cross(Y, e.right()).xz(), f));
                }
            }
            if self.ticks == 0 && self.status == "running" {
                self.status = if self.goal.is_some() { "blocked" } else { "complete" }.into();
            }
        }
        walker.advance(w, e, axes, self.run, self.crouch && moving, dt);
    }
}

use crate::{aid::Aid, interface::Interface, observe::xyz};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Public operations are requests from one pair of eyes and hands. There is
/// deliberately no world mutation, camera selection, file or console command.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Move {
        right: f32,
        forward: f32,
        ticks: u32,
        #[serde(default)]
        run: bool,
        #[serde(default)]
        crouch: bool,
    },
    Walk {
        to: [f32; 3],
        ticks: u32,
    },
    Look {
        yaw: f32,
        pitch: f32,
    },
    Aim {
        at: [f32; 3],
    },
    Gather {
        id: String,
    },
    Equip {
        id: Option<String>,
    },
    Grip {
        id: String,
        motion: String,
        hand: [f32; 3],
    },
    Select {
        id: String,
        #[serde(default)]
        stored: bool,
    },
    Transfer {
        id: String,
        deposit: bool,
    },
    Drop {
        id: String,
    },
    Build {
        tilt: [f32; 3],
        reach: f32,
        hinged: bool,
    },
    Modifiers {
        run: bool,
        crouch: bool,
        precision: bool,
    },
    Place {
        id: String,
    },
    Throw {
        id: String,
    },
    Use {
        ticks: u32,
    },
    Key {
        code: u16,
        down: bool,
        #[serde(default)]
        shift: bool,
        #[serde(default)]
        repeat: bool,
    },
    Pointer {
        kind: String,
        #[serde(default)]
        x: f32,
        #[serde(default)]
        y: f32,
        #[serde(default)]
        dx: f32,
        #[serde(default)]
        dy: f32,
        #[serde(default)]
        shift: bool,
        #[serde(default)]
        twice: bool,
    },
    Scroll {
        x: f32,
        y: f32,
        delta: f32,
        #[serde(default)]
        shift: bool,
    },
    Bench {
        at: [f32; 3],
        angles: [f32; 3],
        grip: [f32; 3],
        effort: f32,
        goal: f32,
        side: i32,
        strands: i32,
    },
    Size {
        tool: bool,
        length: f32,
        diameter: f32,
        tolerance: f32,
    },
    Apply {
        #[serde(default)]
        repeat: bool,
    },
    Design {
        name: String,
        #[serde(default)]
        collection: String,
        #[serde(default)]
        description: String,
        #[serde(default)]
        revise: bool,
    },
    Search {
        text: String,
    },
    Rename {
        text: String,
    },
    Write {
        text: String,
    },
    Craft {
        kind: Aid,
    },
    Treat {
        kind: Aid,
        #[serde(default)]
        patient: Option<String>,
        #[serde(default)]
        part: Option<usize>,
    },
    Respawn,
    Chat {
        text: String,
    },
    Point,
    Cancel,
}
pub fn in_view(w: &World, e: Eye, p: V3) -> bool {
    if w.body.inspect || w.body.vision() <= 0. || w.carving.active() {
        return false;
    }
    let d = p - e.p;
    let z = dot(d, e.forward());
    let h = z * (e.fov * PI / 360.).tan();
    z > 0. && z < 64. && dot(d, e.top()).abs() < h && dot(d, e.right()).abs() < h * w.party.aspect && Actions::visible(w, e, p)
}
pub fn visible_nodes(w: &World, e: Eye) -> impl Iterator<Item = (usize, &Resource, V3)> {
    w.survival.nodes.iter().enumerate().filter_map(move |(i, n)| {
        if n.objects.is_empty() || distance_squared(n.p, e.p) > 24. * 24. {
            return None;
        }
        let p = w.survival.focus(i as i32);
        in_view(w, e, p).then_some((i, n, p))
    })
}
pub fn observe(w: &World, e: Eye, ui: &Interface, c: &Control) -> Value {
    let b = &w.body;
    let bag = &w.survival.inv;
    let stock: Vec<_> = bag
        .stock()
        .iter()
        .map(|a| {
            json!({"id":a.id.to_string(),"item":item_name(a.item),"name":a.name,"form":a.form.label(),
        "length":a.length,"diameter":a.diameter,"wear":a.wear})
        })
        .collect();
    let mut nodes: Vec<_> = visible_nodes(w, e).collect();
    nodes.sort_by(|a, b| distance_squared(a.2, e.p).total_cmp(&distance_squared(b.2, e.p)));
    let target = Actions::resource(w, e);
    let nodes: Vec<_> = nodes
        .iter()
        .take(60)
        .map(|(i, n, p)| json!({"id":n.objects[0].id.to_string(),"item":item_name(n.item()),"at":xyz(*p),"targeted":*i as i32==target}))
        .collect();
    let others: Vec<_> = w
        .party
        .players
        .iter()
        .filter(|p| p.present())
        .filter_map(|p| {
            let parts: Vec<_> = p
                .body
                .pose
                .iter()
                .enumerate()
                .filter(|(_, s)| in_view(w, e, s.origin))
                .map(|(i, s)| {
                    json!({"part":i,"at":xyz(s.origin),"name":anatomy::NAMES[i],"dressing":p.body.care.worn.iter().any(|d|d.part==i),
                "wound":p.body.fluid.holes.iter().any(|h|h.part==i as i32)})
                })
                .collect();
            (!parts.is_empty()).then(|| json!({"id":p.id.to_string(),"name":if p.id==0{"Host"}else{&p.name},"visible":parts}))
        })
        .collect();
    let parts: Vec<_> = (0..anatomy::PARTS)
        .map(|i| {
            json!({"part":i,"name":anatomy::NAMES[i],
        "wounds":b.wounds.keys().filter(|&id|id>>24==i as i32).count(),"openings":b.fluid.holes.iter().filter(|h|h.part==i as i32).count(),
        "worn":b.care.worn.iter().filter(|d|d.part==i).map(|d|(d.item.form.label(),d.item.wear)).collect::<Vec<_>>()})
        })
        .collect();
    let basket = if ui.open && w.storage.valid(ui.basket) && Storage::target(w, e) == ui.basket {
        Some(
            w.storage.baskets[ui.basket as usize]
                .contents
                .iter()
                .map(|a| {
                    json!({
                        "id":a.id.to_string(),"name":a.name,"item":item_name(a.item),"form":a.form.label(),"wear":a.wear
                    })
                })
                .collect::<Vec<_>>(),
        )
    } else {
        None
    };
    let notes = crate::logbook::current(w).filter(|_| ui.hands.reading).and_then(|book| {
        book.pages.as_ref().map(|pages| pages.notes.iter().map(|(p, t)| json!({"xz":[p.x,p.y],"text":t})).collect::<Vec<_>>())
    });
    let h = &w.housing;
    let preview = h.active.then(|| {
        json!({"valid":h.valid,"title":h.title,"hint":h.hint,"cost":h.cost,"feedback":h.feedback,
        "tilt":xyz(h.tilt),"reach":h.reach,"hinged":h.hinged,"member":h.selected_member.to_string()})
    });
    let mut p = e.p + e.forward() * 48.;
    let target = sweep_contact(w, e.p, p, &mut p);
    let aim = (target != Impact::Flight && !ui.open && !ui.notes && !b.inspect && b.vision() > 0. && !w.carving.active())
        .then(|| json!({"at":xyz(p),"material":format!("{:?}",target),"distance":distance(e.p,p)}));
    let t = &ui.bench.cursor;
    let bench = ui.bench.open.then(|| {
        json!({"status":ui.bench.status,"at":xyz(t.at),"angles":xyz(t.angles),"grip":xyz(t.grip),
        "effort":t.effort,"goal":t.goal,"side":t.side,"strands":t.strands,"following":ui.bench.following,"op":format!("{:?}",t.op)})
    });
    let marks: Vec<_> = w.party.marks.iter().filter(|m| in_view(w, e, m.1)).map(|m| (m.0.to_string(), xyz(m.1))).collect();
    let hands = json!({"grip":xyz(w.actions.grip),"face":w.actions.quarter,"swing":w.actions.swing,
        "draw":w.actions.bow.draw,"drawing":w.actions.bow.drawing,"soil":w.tool.load.volume(),"hauling":bag.hauled().map(|a|a.id.to_string())});
    json!({"aim":aim,"hands":hands,"basket":basket,"logbook":notes,"preview":preview,"id":w.party.active.to_string(),"tick":w.party.tick,"status":c.status,"ticks_left":c.ticks.max(c.using),
        "eye":{"at":xyz(e.p),"forward":xyz(e.forward()),"yaw":e.yaw,"pitch":e.pitch,"fov":e.fov},
        "inventory":stock,"held":if valid_item(w.actions.held){item_name(w.actions.held)}else{""},
        "body":{"status":b.status(),"blood":b.blood,"pace":b.pace(),"grip":[b.grip(0),b.grip(1)],"collapsed":b.physics.falling,
            "parts":parts,"treatment":w.party.treatment.map(|t|(t.kind,t.part,t.elapsed))},
        "people":others,"resources":nodes,"chat":w.party.chat,"points":marks,
        "hint":if b.vision()>0. && !b.inspect {Actions::hint(w,e,None)}else{String::new()},
        "feedback":w.actions.message,
        "ui":{"locked":ui.locked,"open":ui.open,"notes":ui.notes,"pointer":[ui.pointer.x,ui.pointer.y],"selection":ui.focus.to_string(),
            "reading":ui.hands.reading,"building":w.housing.active,"bench":bench}})
}
