//! Optional on-device checks. Use the same render path as the live window
//! without changing the user's preferences, camera, inventory or saves.
use hewn::error::Res;
use hewn::metal::{MTLCommandBuffer, MTLTexture, TextureRef, finish};
use hewn::panel_layout::PanelLayout;
use hewn::session::*;
use objc2::rc::autoreleasepool;

/// Referencing the same workpiece from the bench, the selection and the
/// item grid should produce separate nonoverlapping preview tiles.
fn inspect(hud: &HUD) {
    let sheet = hud.inspector.sheet.as_ref().unwrap();
    let wanted = &hud.inspector.wanted;
    assert!(wanted.len() >= 2);
    for (i, view) in wanted.iter().enumerate() {
        let a = view.tile;
        assert!(a.x + a.w <= sheet.width() && a.y + a.h <= sheet.height());
        for other in &wanted[i + 1..] {
            let b = other.tile;
            assert!(a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y);
        }
    }
}
fn draw(game: &mut Session, target: &TextureRef) -> Res<hewn::metal::Commands> {
    let cmd = game.renderer.render(&game.world, game.player, game.time, target, Some(&game.ui))?;
    cmd.commit();
    Ok(cmd)
}
fn check() -> Res {
    let mut opt = Options::new(std::env::args().skip(1))?;
    opt.generated = false; // Use the fixed cove and its starter materials.
    assert!(opt.native_window() && opt.aa == AA_MSAA);
    assert!(opt.display.render_scale == 100 && opt.display.zoom == DisplaySettings::DEFAULT_ZOOM);
    let mut game = Session::new(opt)?;
    show_hatchet(&mut game.ui, &mut game.world)?;
    assert!(game.ui.working());
    let snapshot = |game: &mut Session| hewn::archive::capture(&mut game.world, game.player, game.time);
    let before = snapshot(&mut game)?;
    assert!(!game.display(0, 0));
    assert!(game.display(2560, 1440));
    assert!(game.renderer.frame.river.is_none());
    let presentation = game.renderer.texture(2560, 1440, Renderer::PIXEL, true)?;
    finish(&*draw(&mut game, &presentation)?)?;
    inspect(&game.renderer.hud);
    let reference = game.renderer.read(&presentation);
    let sheet = game.renderer.hud.inspector.sheet.clone().unwrap();
    println!("Native workshop preview sheet {} x {}, {} tiles", sheet.width(), sheet.height(), game.renderer.hud.inspector.wanted.len());
    assert!(sheet.width() * sheet.height() < 2560 * 1440 / 2);
    for q in [85, 70, 50] {
        let display = DisplaySettings { render_scale: q, ..game.options.display };
        assert!(game.update_view(AA_MSAA, display));
        assert!(!game.renderer.frame.direct());
        finish(&*draw(&mut game, &presentation)?)?;
        assert!(game.renderer.hud.inspector.sheet.as_ref() == Some(&sheet));
        let scaled = game.renderer.read(&presentation);
        let r = PanelLayout::PANEL.inset(12.);
        let vp = game.renderer.hud.viewport;
        let (a, b) = (vp.pixel(v2(r.x, r.y)), vp.pixel(v2(r.x + r.w, r.y + r.h)));
        let mut total = 0;
        for y in a.y.ceil() as usize..b.y as usize {
            let start = 4 * (y * 2560 + a.x.ceil() as usize);
            let count = b.x as usize - a.x.ceil() as usize;
            assert!(reference[start..start + 4 * count] == scaled[start..start + 4 * count]);
            total += count;
        }
        println!("{q}% world, {total} identical interface pixels");
    }
    let hud = &mut game.renderer.hud;
    let unicode = hud.lettering.get("Älg · 大きな枝", 0, 16., 0., 160.)?;
    assert!(!unicode.shortened && unicode.advance > 0.);
    let abbreviated = hud.lettering.get("A long title for a user-created workpiece", 0, 18., 0., 98.)?;
    assert!(abbreviated.shortened && abbreviated.advance <= 98. * hud.lettering.scale + 0.1);
    let original = std::mem::replace(&mut game.ui.bench.guide_title, "Hand-fitted workshop hatchet with a very long name".into());
    game.ui.pointer = v2(510., 153.);
    hud.paint(&game.world, game.player, &game.ui)?;
    assert!(hud.full_label == game.ui.bench.guide_title);
    game.ui.pointer = v2(-1., -1.);
    game.ui.bench.guide_title = original;
    hud.paint(&game.world, game.player, &game.ui)?;
    assert!(hud.full_label.is_empty());
    assert!(hud.lettering.get("Älg · 大きな枝", 0, 16., 0., 160.)?.start == unicode.start);
    // SAFETY: the GPU never writes the glyph buffer.
    let bytes = unsafe { hud.lettering.bytes.as_ref().unwrap().slice::<u8>((unicode.start + unicode.pitch * unicode.height) as usize) };
    assert!(bytes[unicode.start as usize..].iter().filter(|&&b| b > 0).count() > 50);
    // Swap targets with earlier frames in flight, including odd sizes,
    // scaled history sampling, and the largest and smallest UI settings.
    let mut last = None;
    let mut draws = 0;
    for mode in AA_OFF..=AA_ULTRA {
        for q in [70, 100] {
            autoreleasepool(|_| -> Res {
                let zoom = if q == 70 { DisplaySettings::MAX_ZOOM } else { DisplaySettings::MIN_ZOOM };
                let d = DisplaySettings { zoom, render_scale: q };
                let (width, height) = if q == 70 { (1171, 641) } else { (1280, 833) };
                assert!(game.display(width, height));
                assert!(game.update_view(mode, d));
                assert!(game.renderer.frame.size == FrameSize::for_display(width, height, q, mode == AA_SSAA || mode == AA_ULTRA));
                assert!(game.renderer.sequence == 0);
                let target = game.renderer.texture(width, height, Renderer::PIXEL, true)?;
                for _ in 0..if game.renderer.temporal() { 3 } else { 1 } {
                    let next = draw(&mut game, &target)?;
                    if let Some(last) = last.replace(next) { finish(&*last)?; }
                    draws += 1;
                }
                inspect(&game.renderer.hud);
                let vp = game.renderer.hud.viewport;
                let p = PanelLayout::PANEL;
                assert!(vp.pixels == v2(width as f32, height as f32));
                assert!(vp.pixel(v2(p.x, p.y)).ge(0.).all());
                assert!(vp.pixel(v2(p.x + p.w, p.y + p.h)).lt(vp.pixels).all());
                for r in [PanelLayout::KIT_TAB, PanelLayout::BOOK_TAB, PanelLayout::WORK_TAB, PanelLayout::CLOSE_BUTTON, PanelLayout::PREVIEW_WORK, PanelLayout::cell(12, false)] {
                    assert!(r.contains(vp.from_view(vp.pixel(v2(r.cx(), r.cy())) * 0.5, vp.pixels * 0.5)));
                }
                let original = game.renderer.frame.color.clone();
                let history = game.renderer.sequence;
                assert!(game.update_view(mode, DisplaySettings { zoom: 100, ..d }));
                assert!(original == game.renderer.frame.color && game.renderer.sequence == history);
                Ok(())
            })?;
        }
    }
    finish(&*last.unwrap())?;
    assert!(snapshot(&mut game)? == before);
    println!("{draws} frames across all AA modes, zoom and resizing passed. World unchanged.");
    Ok(())
}

/// Two projections share each water upload. Keep all six commands pending
/// while the next level is prepared, then compare with a drained queue.
fn river() -> Res {
    let mut world = Box::<World>::default();
    world.generate(7);
    world.build(None)?;
    let mut r = Renderer::new()?;
    r.configure(641, 379, AA_MSAA, DisplaySettings::default())?;
    assert!(r.frame.river.is_none());
    r.upload(&world)?;
    assert!(r.frame.river.is_some());
    let eye = world.camera(0.);
    // Replace two pieces of the regular ground with irregular cut faces.
    // The indexed runs around them must match the complete triangle stream.
    let camera = Eye::new(eye.p, eye.yaw, -0.9);
    let site = (camera.p + camera.forward() * 2.).xz();
    let bed = &mut world.bed;
    let (from, to) = (bed.at(site), bed.at(site + v2(0.35, 0.)));
    let cell = &mut bed.cells[from as usize];
    let load = cell.extract(cell.units(0.25));
    bed.touch(from);
    assert!(bed.deposit(to, &load));
    bed.update_meshes();
    let dst = r.texture(641, 379, Renderer::PIXEL, true)?;
    let mut ground = Vec::new();
    for culling in [false, true] {
        r.culling = culling;
        r.fixed_dirty = true;
        r.shadow_dirty = true;
        let cmd = r.render(&world, camera, 0., &dst, None)?;
        cmd.commit();
        finish(&cmd)?;
        ground.push(r.read(&dst));
    }
    assert!(ground[0] == ground[1]);
    let center = WaterSystem::id(eye.p.xz());
    let mut reference = Vec::new();
    for queued in [false, true] {
        let mut pending = Vec::new();
        for depth in [0.7, 1.2, 0.4] {
            let level = eye.p.y - depth;
            for z in -10..=10 { for x in -10..=10 {
                let cell = &mut world.water.cells[(center + z * WaterSystem::N + x) as usize];
                cell.depth = (level - cell.bed).max(0.) as f64;
            } }
            world.water.refresh();
            for yaw in [0., 0.4] {
                let camera = Eye::new(eye.p, eye.yaw + yaw, -0.9);
                let dst = r.texture(641, 379, Renderer::PIXEL, true)?;
                let cmd = r.render(&world, camera, 0., &dst, None)?;
                if queued { pending.push((cmd, dst)); }
                else {
                    cmd.commit();
                    finish(&cmd)?;
                    reference.push(r.read(&dst));
                }
            }
        }
        for (cmd, _) in &pending { cmd.commit(); }
        for ((cmd, dst), pixels) in pending.iter().zip(&reference) {
            finish(cmd)?;
            assert!(r.read(dst) == *pixels);
        }
    }
    assert!(reference[0] != reference[2] && reference[2] != reference[4]);
    println!("Three water levels and two projections matched with six frames pending.");
    Ok(())
}
fn main() -> Res {
    autoreleasepool(|_| check())?;
    autoreleasepool(|_| river())
}
