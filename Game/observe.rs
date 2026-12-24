//! Opt-in, current-user, read-only requests. There is no path or code
//! supplied by the client. Only the final game texture can be read.
use crate::{
    error::{Error, Res},
    metal::*,
    renderer::Renderer,
    session::Session,
    world::*,
};
use serde_json::{Value, json};
use std::{
    io::{self, Read, Write},
    os::unix::{
        fs::{DirBuilderExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    time::Duration,
};

#[derive(Default)]
pub struct Events(pub std::collections::VecDeque<Value>);
impl Events {
    pub fn push(&mut self, record: Value) {
        if self.0.len() == 48 {
            self.0.pop_front();
        }
        self.0.push_back(record);
    }
}
pub fn xyz(p: V3) -> [f32; 3] {
    [p.x, p.y, p.z]
}
fn describe(s: &Session, name: &str, frame: i32, wall: f64) -> Value {
    let w = &s.world;
    let a = &w.actions;
    // A hit clears the predictive marker. Keep a sight line available
    // while the crack spreads or the player has both hands free.
    let mut sight = WoodImpact::default();
    let mut h = &w.aim.estimate.contact;
    if !h.valid() && matches!(name, "target" | "snapshot" | "fracture") {
        let eye = s.player;
        let tip = eye.p + eye.forward() * 3.;
        if w.rock_index.trace_face(&w.props, eye.p, tip, &mut sight.point, &mut sight.face) && Actions::visible(w, eye, sight.point) {
            let v = &w.props.v[sight.face as usize..];
            sight.surface = Impact::Rock;
            sight.normal = face(v[0].pos(), v[1].pos(), v[2].pos());
            h = &sight;
        }
    }
    let mut out = json!({"frame":frame,"time":s.time,"query":name});
    if name == "snapshot" || name == "inventory" {
        let item = |b: &ArtifactRef| {
            json!({"id":b.id,"form":b.form.label(),"item":item_name(b.item),"mg":b.milligrams(),
            "length_m":b.length,"diameter_m":b.diameter,"wear":b.wear,"material":format!("{:?}",cells::kind(b))})
        };
        out["inventory"] = json!({"carried":w.survival.inv.stock().iter().map(item).collect::<Vec<_>>(),
            "capacity_g":w.survival.inv.capacity(),"held":item_name(a.held),"grip":xyz(a.edge.grip),
            "face":a.quarter,"area":a.edge.profile.area,"tool":a.edge.tool});
    }
    if matches!(name, "snapshot" | "fracture" | "target") {
        out["eye"] = json!({"p":xyz(s.player.p),"forward":xyz(s.player.forward())});
        out["action"] = json!({"message":a.message,"resource":Actions::resource(w,s.player),"inventory_open":s.ui.open});
        if let Some(job)=&w.limbing { out["action"]["limbing"]=job.inspect(); }
        if w.industry.hearth.tends(w.party.active) { out["action"]["bellows"]=json!(w.industry.hearth.status()); }
        if let Some(job)=&w.breaking { out["action"]["breaking"]=job.inspect(); }
        if h.valid() || h.face >= 0 && h.surface == Impact::Rock {
            out["target"] = json!({"type":format!("{:?}",h.surface),"swing":h.valid(),"point":xyz(h.point),"normal":xyz(h.normal),
                "source":h.source,"tree":h.tree,"body":h.body,"face":h.face,"energy_J":h.energy,"impulse":h.momentum});
            if h.surface == Impact::Rock
                && let Some(r) = w.stone_damage.rocks.iter().find(|r| r.owns(h.face))
            {
                out["fracture"] = json!({"id":r.source,"density":r.density,"hardness":r.hardness,"remaining_mg":r.remaining(),
                    "removed_cells":r.removed.len(),"cracked_grains":r.wear.len(),"damaged_connections":r.fracture.bonds.len(),
                    "front":r.front.as_ref().map(|f|json!({"visited":f.cursor,"queue":f.cells.len(),"work_J":f.work})),
                    "cracks":r.fracture.bonds.iter().take(64).map(|b|json!({"p":xyz(b.point),"J":b.work,"area":b.area})).collect::<Vec<_>>()});
            }
        }
        if !h.valid()
            && let Some(i) = w.forest.debris.aimed_slab(s.player, Survival::REACH, |p| Actions::visible(w, s.player, p))
        {
            let c = &w.forest.debris.chips[i];
            out["target"] = json!({"type":"Fragment","source":i,"settled":true,
                "point":xyz(c.pose.point(w.forest.debris.slab_center(i).unwrap()))});
            out["fracture"] =
                json!({"id":c.origin,"cells":c.atoms.len(),"remaining_mg":c.milligrams,"damaged_connections":c.fracture.bonds.len()});
        }
        out["prediction"] =
            json!({"refining":w.aim.refining(),"surface_triangles":w.aim.marks.v.iter().filter(|v|v.attrs==RELEASE_PATCH).count()/3});
        if let Some(f) = w.aim.forecast() {
            out["prediction"]["section"] = json!({"will_release":f.release,"remaining_paths":f.paths,
                "remaining_work_J":f.remaining,"delivered_J":f.spent,"depth_m":f.depth});
        }
        let obj = match h.surface {
            Impact::Source if h.valid() => w.survival.contact(h.source, h.face).object,
            Impact::House if h.valid() => w
                .housing
                .member_at(h.face)
                .filter(|m| m.house < 0)
                .and_then(|m| w.housing.structure.nodes.get(m.slot as usize))
                .map(|j| j.article().clone()),
            _ => None,
        };
        if let Some(obj) = obj {
            out["fracture"] = json!({"id":obj.id,"material":format!("{:?}",cells::kind(&obj)),
                "remaining_mg":obj.milligrams(),"damaged_connections":obj.fracture.bonds.len(),
                "strain":obj.fracture.bonds.iter().map(|b|b.strain).fold(0.,f32::max),
                "joint_load":obj.joint_load,"joint_limit":obj.joint_limit});
        }
        if h.valid() && h.surface == Impact::Tree {
            let mesh = if h.tree >= 0 {
                w.forest.trees.get(h.tree as usize).map(|t| &t.shape)
            } else {
                w.forest.wood.get(h.body as usize).map(|d| &d.shape)
            };
            if let Some(mesh) = mesh
                && let Some(limb) = mesh.limbs.get(wood::selected_limb(mesh, h.face) as usize)
            {
                let grid = mesh.grids.iter().find(|g| g.uid == limb.uid);
                out["fracture"] = json!({"id":mesh.tree_id,"material":"Wood","limb":limb.uid,"grams":limb.grams,
                    "cut_rows":grid.map_or(0,|g|g.state.rows.iter().filter(|r|r.is_some()).count()),
                    "fractured_rows":grid.map_or(0,|g|g.bonds.rows.iter().filter(|r|r.is_some()).count())});
            }
        }
        if h.surface == Impact::Fragment
            && let Some(c) = w.forest.debris.chips.get(h.source as usize)
        {
            out["fracture"] =
                json!({"id":c.origin,"cells":c.atoms.len(),"remaining_mg":c.milligrams,"damaged_connections":c.fracture.bonds.len()});
        }
    }
    if name == "snapshot" || name == "events" {
        out["events"] = json!(w.events.0);
    }
    if name == "snapshot" || name == "performance" {
        out["performance"] = json!({"frame_ms":wall*1000.,"marker_vertices":w.aim.marks.v.len(),
            "preview":w.aim.metrics(),"active_fronts":w.stone_damage.rocks.iter().filter(|r|r.front.is_some()).count(),
            "bond_limit":crate::cleavage::BONDS_PER_TICK});
    }
    out
}
type Image = (Vec<u8>, usize, usize);
type Reply = (Value, Option<Image>);
struct Query {
    name: String,
    reply: SyncSender<Reply>,
}
fn serve(mut stream: UnixStream, tx: &SyncSender<Query>, active: &AtomicBool) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    let deadline = Some(Duration::from_secs(3));
    stream.set_read_timeout(deadline)?;
    stream.set_write_timeout(deadline)?;
    let mut line = vec![];
    for byte in (&mut stream).take(16).bytes() {
        let b = byte?;
        if b == b'\n' {
            break;
        }
        line.push(b);
    }
    let name = String::from_utf8_lossy(&line);
    if !matches!(name.as_ref(), "snapshot" | "inventory" | "target" | "fracture" | "events" | "performance") {
        return stream.write_all(b"{\"error\":\"Unknown query\"}\n");
    }
    let (reply, rx) = mpsc::sync_channel(1);
    if tx.try_send(Query { name: name.into_owned(), reply }).is_err() {
        return Ok(());
    }
    let Ok((mut v, pixels)) = rx.recv_timeout(Duration::from_secs(4)) else {
        return stream.write_all(b"{\"error\":\"Frame unavailable\"}\n");
    };
    let png = if let Some((data, w, h)) = pixels {
        objc2::rc::autoreleasepool(|_| Renderer::encode_png(data, w, h)).map_err(|e| io::Error::other(e.0))?
    } else {
        vec![]
    };
    if !active.load(Ordering::Acquire) {
        return Ok(());
    }
    v["png_bytes"] = json!(png.len());
    writeln!(stream, "{v}")?;
    stream.write_all(&png)
}

pub struct Inspector {
    path: PathBuf,
    active: Arc<AtomicBool>,
    inbox: Receiver<Query>,
    pending: Option<(Query, Value, Commands, Texture)>,
}
// SAFETY: only the coordinator accesses the receiver and pending texture.
// Its retained command is queried for completion after submission.
unsafe impl Send for Inspector {}
impl Drop for Inspector {
    fn drop(&mut self) {
        self.active.store(false, Ordering::Release);
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_dir(self.path.parent().unwrap());
    }
}
impl Inspector {
    pub fn start() -> Res<Self> {
        let dir = PathBuf::from(std::env::var_os("HOME").ok_or_else(|| Error::new("No home directory"))?)
            .join("Library/Caches")
            .join(format!("Hewn-inspect-{}", std::process::id()));
        std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
        let path = dir.join("game.sock");
        let listener = UnixListener::bind(&path)?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;
        let (tx, inbox) = mpsc::sync_channel(1);
        let active = Arc::new(AtomicBool::new(true));
        let watch = active.clone();
        std::thread::Builder::new().name("hewn-inspect".into()).spawn(move || {
            while watch.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = serve(stream, &tx, &watch);
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(35)),
                    _ => break,
                }
            }
        })?;
        Ok(Self { path, active, inbox, pending: None })
    }
    pub fn poll(&mut self, s: &Session, cmd: &Commands, src: &TextureRef, frame: i32, wall: f64) {
        if let Some((q, v, previous, t)) = self.pending.take() {
            if !done(&previous) {
                self.pending = Some((q, v, previous, t));
                return;
            }
            if previous.error().is_none() {
                let _ = q.reply.try_send((v, Some((s.renderer.read(&t), t.width(), t.height()))));
            }
        }
        let Ok(q) = self.inbox.try_recv() else { return };
        let v = describe(s, &q.name, frame, wall);
        if q.name != "snapshot" {
            let _ = q.reply.try_send((v, None));
            return;
        }
        if let Ok(t) = s.renderer.texture(src.width() as i32, src.height() as i32, src.pixelFormat(), true)
            && let Some(blit) = cmd.blitCommandEncoder()
        {
            // SAFETY: single-sample textures of identical size and format.
            // Framebuffer-only mode is disabled while inspection is enabled.
            unsafe { blit.copyFromTexture_toTexture(src, &t) }
            blit.endEncoding();
            self.pending = Some((q, v, cmd.clone(), t));
        } else {
            let _ = q.reply.try_send((json!({"error":"Capture unavailable"}), None));
        }
    }
}
