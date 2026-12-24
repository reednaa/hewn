use hewn::error::Res;
use hewn::frame_upload::*;
use hewn::geometry::Geometry;
use hewn::metal::*;
use hewn::metal::finish;
use hewn::page_manager::PageManager;
use hewn::visibility::*;
use objc2::rc::autoreleasepool;
use std::mem::offset_of;

fn bytes<T: Copy>(v: &[T]) -> &[u8] { unsafe { std::slice::from_raw_parts(v.as_ptr().cast(), size_of_val(v)) } }
fn copy(e: &BlitRef, src: &Buffer, from: usize, dst: &Buffer, to: usize, n: usize) {
    assert!(from + n <= src.length() && to + n <= dst.length());
    unsafe { e.copyFromBuffer_sourceOffset_toBuffer_destinationOffset_size(src, from, dst, to, n); }
}

/// All spatial bins receive interleaved fixed, anchored and excluded
/// triangles. Check stable source order even between parallel workers.
fn batches() {
    const SIDE: usize = 64;
    let mut source = Mesh::default();
    let mut expected = [vec![Vec::new(); SIDE * SIDE], vec![Vec::new(); SIDE * SIDE]];
    for i in 0..35003usize {
        let (key, kind) = (i * 137 % (SIDE * SIDE), i / 7 % 3);
        let p = v3(4. * (key % SIDE) as f32 - 127., 0., 4. * (key / SIDE) as f32 - 127.);
        source.tri_n(p, p + X, p + Z, i as u32, kind as u32, Y);
        if kind < 2 { expected[kind][key].push(i as u32); }
    }
    let mut ranges: [Batches; 2] = Default::default();
    let mut output: [Vec<Vertex>; 2] = Default::default();
    let (fixed, anchored) = ranges.split_at_mut(1);
    let mut slots = output.each_mut().map(Some);
    Batches::group(&source.v, V2::ZERO, &mut fixed[0], Some(&mut anchored[0]), |v| if v.attrs == 2 { -1 } else { v.attrs as i32 }, |kind, count| {
        let out = slots[kind].take().unwrap();
        out.resize(count, Vertex::default());
        out
    });
    for kind in 0..2 {
        let mut vertices = output[kind].iter();
        let mut next = 0;
        let mut bins = ranges[kind].groups.iter();
        for ids in expected[kind].iter().filter(|ids| !ids.is_empty()) {
            let range = bins.next().unwrap();
            assert!(range.start as usize == next && range.count as usize == ids.len() * 3);
            assert!(range.bounds.lo.y == if kind == 1 { -1.2 } else { 0. } && range.bounds.hi.y == 0.);
            next += ids.len() * 3;
            for id in ids { for _ in 0..3 { assert!(vertices.next().unwrap().albedo == *id); } }
        }
        assert!(vertices.next().is_none() && bins.next().is_none());
    }
    println!("35,003 interleaved triangles retained stable order and correct anchored bounds.");
}

/// Exercise a large parallel copy, an append over an outstanding reader,
/// replacement while busy and in-place reuse after the queue has drained.
fn generations(device: &DeviceRef, queue: &QueueRef) -> Res {
    const COUNT: usize = 3 * 65537;
    let vertex = |k: usize| Vertex::new(v3(k as f32, 0., 0.), Y, 0x302010, LOOSE);
    let mut source = Mesh { v: (0..COUNT).map(vertex).collect(), ..Mesh::default() };
    let mut chips = Geometry::default();
    let mut pending = Vec::new();
    for i in 0..3 {
        if i == 1 { source.v.extend((COUNT..COUNT + 3).map(vertex)); }
        if i == 2 { for v in &mut source.v { v.y = 1.; } }
        let cmd = queue.commandBuffer().unwrap();
        let previous = chips.vertices.clone();
        chips.append(device, &source, (i == 2) as i32, Some(&cmd))?;
        assert!(i == 0 || (previous == chips.vertices) == (i == 1));
        let n = size_of_val(&source.v[..]);
        let snapshot = Buffer::shared(device, n).unwrap();
        let e = cmd.blitCommandEncoder().unwrap();
        copy(&e, chips.vertices.as_ref().unwrap(), 0, &snapshot, 0, n);
        e.endEncoding();
        pending.push((cmd, snapshot, source.v.len()));
    }
    for (cmd, ..) in &pending { cmd.commit(); }
    for (i, (cmd, snapshot, n)) in pending.iter().enumerate() {
        finish(cmd)?;
        let vertices = unsafe { snapshot.slice::<Vertex>(*n) };
        assert!(vertices.iter().enumerate().all(|(k, v)| v.x == k as f32 && v.y == (i == 2) as i32 as f32));
    }
    let previous = chips.vertices.clone().unwrap();
    for v in &mut source.v { v.y = 2.; }
    let cmd = queue.commandBuffer().unwrap();
    chips.append(device, &source, 2, Some(&cmd))?;
    assert!(chips.vertices.as_ref() == Some(&previous));
    assert!(bytes(unsafe { previous.slice::<Vertex>(source.v.len()) }) == bytes(&source.v));
    cmd.commit();
    finish(&cmd)?;
    println!("Debris generations retained exact vertex ranges and reused only idle storage.");
    Ok(())
}

#[derive(Clone, Copy)]
#[repr(C)]
struct Sample { support: V2, anchor: V2, bent: GrassPose, cut: GrassPose, v: Vertex }

/// A generated valley appends support IDs on demand, in a different order
/// from map tiles. Reuse two slots across edits, growth and house changes.
fn valley_supports(device: &DeviceRef) -> Res {
    let mut w = Box::<World>::default();
    w.generate(7);
    w.bed.open(w.base.terrain.as_ref().unwrap().clone());
    let mut slots = FrameUploads::default();
    for i in 0..12 {
        for j in 0..180 {
            w.bed.activate(w.bed.extent.key(19 * i - 80, 3 * j - 90));
        }
        // Edit both an old block and the growing tail. Even and odd slots
        // must pick up changes made while the other one was resident.
        let id = if i % 2 == 0 { i as usize } else { w.bed.cells.len() - 1 };
        let amount = w.bed.cells[id].units(0.009);
        w.bed.cells[id].extract(amount);
        w.bed.touch(id as i32);
        w.bed.update_meshes();
        if i == 4 || i == 8 {
            w.structure_revision += 1;
            w.housing.footprint_revision = w.structure_revision;
            w.covered = if i == 4 { vec![0, 6, 255, 456] } else { Vec::new() };
        }
        w.update_cover();
        let mut expected = w.bed.supports.to_vec();
        for &k in &w.covered { expected[k as usize].y = 2.; }
        if !w.covered.is_empty() { assert_eq!(w.support_mask, expected); }
        let frame = &mut slots.slots[i as usize % 2];
        frame.ground(device, &w)?;
        // SAFETY: neither slot is in flight.
        let actual = unsafe { frame.supports.as_ref().unwrap().slice::<V2>(expected.len()) };
        assert_eq!(bytes(actual), bytes(&expected));
    }
    println!("Growing valley supports matched the full terrain and house mask in both slots.");
    Ok(())
}

/// Check every streamed panel against a direct CPU build. A cut crossing
/// the panel edge also adds vertical faces below its original bounds.
fn valley_page(device: &DeviceRef) -> Res {
    let mut w = Box::<World>::default();
    w.generate(7);
    let g = w.base.terrain.as_ref().unwrap().clone();
    let page = PageManager::index(g.extent(), V2::ZERO);
    let full = PageManager::fine(device, &g, page)?;
    assert_eq!(full.batches.groups.len(), PageManager::PANELS);
    assert_eq!(full.count as usize, PageManager::PANELS * PageManager::VERTICES);
    // SAFETY: the worker has returned and no draw uses this buffer.
    let data = unsafe { full.vertices.as_ref().unwrap().slice::<Vertex>(full.count as usize) };
    let check = |panel: &Mesh, actual: &Bounds| {
        let mut expected = Bounds::default();
        for v in &panel.v { expected.include_vertex(v); }
        assert_eq!((actual.lo, actual.hi), (expected.lo, expected.hi));
    };
    let mut panel = Mesh::default();
    for (k, group) in full.batches.groups.iter().enumerate() {
        panel.v.clear();
        PageManager::panel(&mut panel, &g, page, k, None);
        assert_eq!(group.start as usize, k * PageManager::VERTICES);
        assert_eq!(group.count as usize, panel.v.len());
        assert_eq!(bytes(&data[group.start as usize..][..panel.v.len()]), bytes(&panel.v));
        check(&panel, &group.bounds);
    }
    w.bed.open(g.clone());
    let id = w.bed.activate(w.bed.extent.key(-1, 2));
    let depth = w.bed.cells[id as usize].units(0.4);
    w.bed.cells[id as usize].extract(depth);
    w.bed.touch(id);
    panel.v.clear();
    let bounds = PageManager::panel(&mut panel, &g, page, 0, Some(&w.bed));
    assert!(panel.v.len() > PageManager::VERTICES);
    check(&panel, &bounds);
    println!("Streamed terrain bytes and panel bounds matched, including an edited edge.");
    Ok(())
}

/// Keep several commands uncommitted until all their input buffers have
/// been acquired. A fixed modulo ring would corrupt frame 0 on frame 3.
fn main() -> Res {
    let device = MTLCreateSystemDefaultDevice().unwrap();
    let queue = device.newCommandQueue().unwrap();
    batches();
    generations(&device, &queue)?;
    valley_supports(&device)?;
    valley_page(&device)?;
    let mut w = Box::<World>::default();
    const LAST: usize = Bed::COUNT as usize - 1;
    const COLS: usize = Bed::COLS as usize;
    w.bed.supports = vec![V2::ZERO; LAST + 1].into();
    w.bed.patches.resize_with((Bed::ACROSS * Bed::DOWN) as usize, Default::default);
    w.anchor_cells = vec![0, LAST as i32];
    w.anchor_stone = vec![false, false];
    const COUNT: usize = 279;
    w.meadow.retained = vec![1.; COUNT];
    w.meadow.flex.slot = vec![-1; COUNT];
    let slot: Vec<i32> = (0..COUNT as i32).rev().collect();
    let mut uploads = FrameUploads::default();
    const BATCH: usize = 5;
    for pass in 0..3 {
        autoreleasepool(|_| -> Res {
            let mut pending = Vec::new();
            for i in 0..BATCH {
                let tick = (pass * BATCH + i + 1) as i32;
                let t = tick as f32;
                for k in [0, LAST, 20 + COLS * 20, 40 * COLS - 1] {
                    w.bed.supports[k] = v2(-t * 0.001, t * 0.002);
                    w.bed.patches[Bed::block((k % COLS) as i32, (k / COLS) as i32) as usize].revision += 1;
                }
                w.bed.revision += 1;
                if tick == 6 || tick == 9 {
                    w.structure_revision += 1;
                    w.support_mask = if tick == 6 { w.bed.supports.to_vec() } else { Vec::new() };
                }
                if !w.support_mask.is_empty() {
                    w.support_mask = w.bed.supports.to_vec();
                    w.support_mask[245].y = 2.;
                }
                if tick & 1 != 0 {
                    w.meadow.flex.touch(1).pose.joints.fill(tick as u32);
                    *w.meadow.retained.last_mut().unwrap() = 1. - t * 0.01;
                    w.meadow.cuts += 1;
                } else { w.meadow.flex.erase(1); }
                if tick == 8 { w.anchor_cells.push(245); w.anchor_stone.push(false); }
                w.meadow.revision += 1;
                w.moving.v.clear();
                w.moving.tri(Y * t, X, Z, 0x102030, TIMBER);

                let cmd = queue.commandBuffer().unwrap();
                let id = uploads.acquire(Some(&cmd));
                let frame = &mut uploads.slots[id];
                frame.ground(&device, &w)?;
                frame.meadow(&device, &w.meadow, &slot)?;
                frame.geometry(&device, &w.moving)?;
                let [supports, anchors, poses, moving] = [&frame.supports, &frame.anchors, &frame.poses, &frame.moving].map(|b| b.as_ref().unwrap());
                let expected = if w.support_mask.is_empty() { w.bed.supports.to_vec() } else { w.support_mask.clone() };
                // SAFETY: shared storage that the CPU has just filled.
                unsafe {
                    for (i, a) in anchors.slice::<V2>(w.anchor_cells.len()).iter().enumerate() { assert!(*a == w.anchor_support(i as u32 + 1)); }
                    assert!(bytes(supports.slice::<V2>(expected.len())) == bytes(&expected));
                    let poses = poses.slice::<GrassPose>(COUNT);
                    for k in 0..COUNT { assert!(bytes(&[w.meadow.pose(k as i32)]) == bytes(&[poses[slot[k] as usize]])); }
                }
                let result = Buffer::shared(&device, size_of::<Sample>()).unwrap();
                let e = cmd.blitCommandEncoder().unwrap();
                let (p, pose) = (size_of::<V2>(), size_of::<GrassPose>());
                copy(&e, supports, LAST * p, &result, offset_of!(Sample, support), p);
                copy(&e, anchors, p, &result, offset_of!(Sample, anchor), p);
                copy(&e, poses, slot[1] as usize * pose, &result, offset_of!(Sample, bent), pose);
                copy(&e, poses, slot[COUNT - 1] as usize * pose, &result, offset_of!(Sample, cut), pose);
                copy(&e, moving, 0, &result, offset_of!(Sample, v), size_of::<Vertex>());
                e.endEncoding();
                pending.push((cmd, result, tick));
            }
            for (cmd, ..) in &pending { cmd.commit(); }
            for (cmd, result, tick) in &pending {
                finish(cmd)?;
                let sample = unsafe { result.slice::<Sample>(1) }[0];
                let t = *tick as f32;
                assert!(sample.support.x == -t * 0.001 && sample.anchor.y == t * 0.002);
                assert!(sample.cut.retained == 1. - ((tick - 1) | 1) as f32 * 0.01 && sample.v.y == t);
                assert!(sample.bent.joints[0] == if tick & 1 != 0 { *tick as u32 } else { 0 });
            }
            Ok(())
        })?;
    }
    println!("15 queued frames retained exact terrain, anchor, grass and moving geometry data.");
    Ok(())
}
