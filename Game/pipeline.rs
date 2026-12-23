//! A single renderer in transit is also the frame credit. Simulation may
//! advance while the previous frame encodes, but cannot publish twice.
use crate::error::{Error, Res};
use crate::metal::{Commands, MTLCommandBuffer, Texture};
use crate::profile::Phase;
use crate::renderer::{Eye, Interface, Renderer, Snapshot, World};
use objc2::{
    rc::{Retained, autoreleasepool},
    runtime::ProtocolObject,
};
use objc2_quartz_core::CAMetalDrawable;
use std::{
    cell::OnceCell,
    ops::{Deref, DerefMut},
    sync::Arc,
    sync::mpsc::{Receiver, SyncSender, sync_channel},
    thread::JoinHandle,
};

pub(crate) struct Drawable(pub Retained<ProtocolObject<dyn CAMetalDrawable>>);
// SAFETY: retained CAMetalDrawable is acquired by MTKView on the main thread,
// then handed off for exclusive Metal submission. No AppKit view is sent.
unsafe impl Send for Drawable {}

struct Owner(Box<Renderer>);
// SAFETY: the renderer consists of owned CPU data, immutable Core Text fonts
// and retained Metal resources. Its encoders never cross a thread boundary.
// This private wrapper transfers ownership, never shared access.
unsafe impl Send for Owner {}

struct Frame {
    owner: Owner,
    snapshot: Snapshot,
    command: Commands,
    texture: Texture,
    drawable: Option<Drawable>,
}
// SAFETY: an uncommitted Metal command buffer may pass between threads after
// ending all encoders. Only the receiver may encode or commit it from here.
unsafe impl Send for Frame {}
impl Frame {
    fn submit(&mut self) -> Res {
        self.owner.0.encode(&self.command, &self.texture, &self.snapshot)?;
        if let Some(dst) = &self.drawable {
            self.command.presentDrawable(ProtocolObject::from_ref(&*dst.0));
        }
        self.command.commit();
        if let Some(start) = self.snapshot.collected {
            Phase::Latency.record(start);
        }
        if let Some(start) = self.snapshot.oldest {
            Phase::Input.record(start);
        }
        Ok(())
    }
}
struct Lane {
    send: SyncSender<Frame>,
    receive: Receiver<(Owner, Res)>,
    handle: JoinHandle<()>,
}
impl Lane {
    fn new() -> Res<Self> {
        let (send, work) = sync_channel::<Frame>(1);
        let (output, receive) = sync_channel(1);
        let handle = std::thread::Builder::new().name("hewn-render".into()).stack_size(8 << 20).spawn(move || {
            let mut last = None;
            while let Ok(mut frame) = work.recv() {
                debug_assert!(last.is_none_or(|v| v < frame.snapshot.version));
                last = Some(frame.snapshot.version);
                let result = autoreleasepool(|_| frame.submit());
                if output.send((frame.owner, result)).is_err() {
                    break;
                }
            }
        })?;
        Ok(Self { send, receive, handle })
    }
}
/// The uncommitted command stays private while the render worker owns it.
/// Only the originating lane can establish the submission barrier.
pub struct Submission {
    id: Arc<()>,
    version: u64,
    command: Commands,
}
pub struct RenderLane {
    id: Arc<()>,
    ready: OnceCell<(Owner, Res)>,
    lane: Option<Lane>,
    version: u64,
}
impl From<Renderer> for RenderLane {
    fn from(r: Renderer) -> Self {
        Self { id: Arc::new(()), ready: OnceCell::from((Owner(Box::new(r)), Ok(()))), lane: None, version: 0 }
    }
}
impl RenderLane {
    fn collect(&self) -> &(Owner, Res) {
        self.ready.get_or_init(|| {
            let _wait = Phase::Wait.begin();
            self.lane.as_ref().unwrap().receive.recv().expect("render worker stopped")
        })
    }
    /// Offscreen pipelining uses the same single credit as window draws.
    pub fn submit(&mut self, w: &World, eye: Eye, time: f32, dst: &Texture, ui: Option<&Interface>) -> Res<Submission> {
        self.drain()?;
        let (cmd, snapshot) = self.prepare_frame(w, eye, time, dst, ui, 0)?;
        self.publish(cmd.clone(), snapshot, dst.clone(), None)?;
        Ok(Submission { id: self.id.clone(), version: self.version, command: cmd })
    }
    pub fn submitted(&self, ticket: Submission) -> Res<Commands> {
        if !Arc::ptr_eq(&self.id, &ticket.id) {
            return Err(Error::new("Frame belongs to another renderer"));
        }
        // Acquiring a subsequent credit already joined an older ticket.
        if self.version == ticket.version {
            self.drain()?;
        }
        Ok(ticket.command)
    }
    pub fn drain(&self) -> Res {
        self.collect().1.clone()
    }
    pub(crate) fn publish(
        &mut self,
        command: Commands,
        mut snapshot: Snapshot,
        texture: Texture,
        drawable: Option<Drawable>,
    ) -> Res {
        self.drain()?;
        if self.lane.is_none() {
            self.lane = Some(Lane::new()?);
        }
        self.version += 1;
        snapshot.version = self.version;
        let owner = self.ready.take().unwrap().0;
        self.lane
            .as_ref()
            .unwrap()
            .send
            .send(Frame { owner, snapshot, command, texture, drawable })
            .map_err(|_| Error::new("Render worker stopped"))
    }
}
impl Deref for RenderLane {
    type Target = Renderer;
    fn deref(&self) -> &Renderer {
        &self.collect().0.0
    }
}
impl DerefMut for RenderLane {
    fn deref_mut(&mut self) -> &mut Renderer {
        self.collect();
        &mut self.ready.get_mut().unwrap().0.0
    }
}
impl Drop for RenderLane {
    fn drop(&mut self) {
        if let Some(Lane { send, receive, handle }) = self.lane.take() {
            drop(send);
            drop(receive);
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metal::finish;
    use crate::renderer::{AA_MSAA, DisplaySettings};

    #[test]
    #[ignore = "requires Apple Silicon Metal"]
    fn snapshot_retains_published_geometry_during_next_step() {
        autoreleasepool(|_| {
            let mut w = Box::<World>::default();
            w.generate(7);
            w.build(None).unwrap();
            let mut renderer = RenderLane::from(Renderer::new().unwrap());
            renderer.configure(640, 360, AA_MSAA, DisplaySettings::default()).unwrap();
            let eye = w.camera(0.);
            w.step_for_display(eye, 1. / 60.);
            renderer.upload(&w).unwrap();
            let ui = Interface::default();
            let reference = renderer.texture(640, 360, Renderer::PIXEL, true).unwrap();
            let frame = renderer.texture(640, 360, Renderer::PIXEL, true).unwrap();
            let command = renderer.render(&w, eye, 0., &reference, Some(&ui)).unwrap();
            command.commit();
            finish(&command).unwrap();
            let ticket = renderer.submit(&w, eye, 0., &frame, Some(&ui)).unwrap();
            // Immediately overwrite moving vertices, water, poses and tool state.
            w.step_for_display(eye, 1. / 60.);
            let next = renderer.texture(640, 360, Renderer::PIXEL, true).unwrap();
            let second = renderer.submit(&w, eye, 1. / 60., &next, Some(&ui)).unwrap();
            finish(&renderer.submitted(ticket).unwrap()).unwrap();
            finish(&renderer.submitted(second).unwrap()).unwrap();
            let pixels = renderer.read(&frame);
            assert!(pixels == renderer.read(&reference));
            assert!(pixels != renderer.read(&next));
        });
    }
}
