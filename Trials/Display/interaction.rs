//! Exercise the application view with local mouse events. The renderer writes
//! the same scene to a texture for a walkthrough. No events leave this window.
use hewn::app::*;
use hewn::error::{Error, Res};
use hewn::metal::{MTLCommandBuffer, MTLCommandQueue, MTLTexture, Texture, finish};
use hewn::panel_layout::{PanelLayout, Rect};
use hewn::workbench::work;
use objc2::msg_send;
use objc2::rc::{Retained, autoreleasepool};
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::*;
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::*;
use objc2_foundation::{NSPoint, NSSize, NSString, ns_string};
use objc2_quartz_core::CATransaction;
use std::cell::RefMut;
use std::io::Write;
use std::sync::Arc;

fn mid(r: Rect) -> V2 { v2(r.cx(), r.cy()) }
fn same(a: &ArtifactRef, b: Option<ArtifactRef>) -> bool { b.is_some_and(|b| Arc::ptr_eq(a, &b)) }

struct Inputs {
    mtm: MainThreadMarker,
    view: Retained<IslandView>,
    window: Retained<NSWindow>,
    target: Option<Texture>,
    position: V2,
    button: bool,
    tick: isize,
}
impl Drop for Inputs {
    fn drop(&mut self) {
        self.window.setDelegate(None);
        self.view.setDelegate(None);
        self.window.close();
    }
}
impl Inputs {
    fn new(mtm: MainThreadMarker, mut game: Session) -> Res<Inputs> {
        let (width, height) = (game.options.width, game.options.height);
        assert!(game.display(width, height));
        let target = if game.options.raw == "-" { Some(game.renderer.texture(width, height, Renderer::PIXEL, true)?) } else { None };
        let view = IslandView::new(mtm, game);
        view.setPaused(true);
        let window = unsafe {
            let w = NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(mtm), view.frame(),
                NSWindowStyleMask::Titled | NSWindowStyleMask::Resizable, NSBackingStoreType::Buffered, false);
            w.setReleasedWhenClosed(false);
            w
        };
        window.setContentView(Some(&view));
        window.makeFirstResponder(Some(&view));
        window.layoutIfNeeded();
        window.center();
        Ok(Inputs { mtm, view, window, target, position: v2(640., 515.), button: false, tick: 0 })
    }
    fn recording(&self) -> bool { self.target.is_some() }
    fn game(&self) -> RefMut<'_, Session> { RefMut::map(self.view.play(), |p| &mut p.session) }
    fn ui(&self) -> RefMut<'_, Interface> { RefMut::map(self.game(), |g| &mut g.ui) }
    fn world(&self) -> RefMut<'_, World> { RefMut::map(self.game(), |g| &mut *g.world) }
    fn find_object(&self, id: u64) -> Option<ArtifactRef> { self.world().survival.inv.find_id(id) }
    fn status(&self) -> String { self.ui().bench.status.clone() }
    fn id_at(&self, p: V2, right: bool) -> u64 { let g = self.game(); g.ui.id_at(&g.world, p, right) }
    fn event(&mut self, kind: NSEventType, cursor: V2) -> Retained<NSEvent> {
        self.position = cursor;
        let vp = self.game().renderer.hud.viewport;
        let uv = vp.pixel(cursor) / vp.pixels;
        let size = self.view.bounds().size;
        let y = if self.view.isFlipped() { uv.y } else { 1. - uv.y };
        let p = self.view.convertPoint_toView(NSPoint::new(uv.x as f64 * size.width, y as f64 * size.height), None);
        let e = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
            kind, p, NSEventModifierFlags::empty(), seconds(), self.window.windowNumber(), None, self.tick, 1, self.button as i32 as f32).unwrap();
        assert!(distance(self.view.panel_point(&e), cursor) < 1.2);
        e
    }
    /// The system cursor is drawn by the window server, outside Metal. Make
    /// the pointer and the press state visible in the exported frames.
    fn cursor(&self, pixels: &mut [u8], width: usize, height: usize) {
        let vp = self.game().renderer.hud.viewport;
        let p = vp.pixel(self.position);
        let space = CGColorSpace::new_device_rgb();
        let info = CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0;
        // SAFETY: the context is dropped before the pixels are used again.
        let ctx = unsafe { CGBitmapContextCreate(pixels.as_mut_ptr().cast(), width, height, 8, width * 4, space.as_deref(), info) };
        let c = ctx.as_deref();
        CGContext::translate_ctm(c, p.x as f64, height as f64 - p.y as f64);
        CGContext::scale_ctm(c, vp.scale as f64, -vp.scale as f64);
        if self.button {
            let ring = CGRect::new(CGPoint::new(-16., -16.), CGSize::new(32., 32.));
            CGContext::set_rgb_fill_color(c, 1., 0.73, 0.35, 0.35);
            CGContext::fill_ellipse_in_rect(c, ring);
            CGContext::set_rgb_stroke_color(c, 1., 0.83, 0.55, 0.87);
            CGContext::set_line_width(c, 1.5);
            CGContext::stroke_ellipse_in_rect(c, ring);
        }
        CGContext::set_line_width(c, 1.7);
        CGContext::set_line_join(c, CGLineJoin::Round);
        if self.button { CGContext::set_rgb_fill_color(c, 1., 0.78, 0.46, 1.); } else { CGContext::set_rgb_fill_color(c, 1., 0.99, 0.94, 1.); }
        CGContext::set_rgb_stroke_color(c, 0.04, 0.09, 0.11, 1.);
        CGContext::move_to_point(c, 0., 0.);
        for (x, y) in [(1., 22.), (6., 17.), (10., 25.), (15., 23.), (11., 15.), (19., 14.)] { CGContext::add_line_to_point(c, x, y); }
        CGContext::close_path(c);
        CGContext::draw_path(c, CGPathDrawingMode::FillStroke);
    }
    fn pause(&mut self, frames: i32) -> Res {
        let Some(target) = self.target.clone() else { return Ok(()) };
        for _ in 0..frames {
            autoreleasepool(|_| -> Res {
                let mut bytes = {
                    let mut game = self.game();
                    let g = &mut *game;
                    let mut dt = 1. / 30.;
                    if g.ui.open { g.world.actions.notice = max(0., g.world.actions.notice - dt); dt = 0.; }
                    g.time += dt;
                    g.world.step(g.player, dt as f64);
                    let cmd = g.renderer.render(&g.world, g.player, g.time, &target, Some(&g.ui))?;
                    cmd.commit();
                    finish(&cmd)?;
                    g.renderer.read(&target)
                };
                self.cursor(&mut bytes, target.width(), target.height());
                std::io::stdout().write_all(&bytes).map_err(|_| Error::new("Output failed"))?;
                self.tick += 1;
                Ok(())
            })?;
        }
        Ok(())
    }
    fn shift_in(&mut self, dest: V2, frames: i32) -> Res {
        let p = self.position;
        for i in 1..=frames {
            autoreleasepool(|_| {
                let pos = p + (dest - p) * smooth(0., 1., i as f32 / frames as f32);
                if self.button { let e = self.event(NSEventType::LeftMouseDragged, pos); self.view.mouseDragged(&e); }
                else { let e = self.event(NSEventType::MouseMoved, pos); self.view.mouseMoved(&e); }
                self.pause(1)
            })?;
        }
        Ok(())
    }
    fn shift(&mut self, dest: V2) -> Res { self.shift_in(dest, clamp(5 + (distance(self.position, dest) * 0.025) as i32, 7, 22)) }
    fn down(&mut self, p: V2) -> Res {
        self.shift(p)?;
        self.pause(4)?;
        self.button = true;
        let e = self.event(NSEventType::LeftMouseDown, p);
        self.view.mouseDown(&e);
        self.pause(5)
    }
    fn up(&mut self) -> Res {
        self.button = false;
        let e = self.event(NSEventType::LeftMouseUp, self.position);
        self.view.mouseUp(&e);
        self.pause(6)
    }
    fn click(&mut self, r: Rect) -> Res { self.down(mid(r))?; self.up() }
    fn drag(&mut self, from: Rect, to: Rect) -> Res {
        self.down(mid(from))?;
        self.shift_in(mid(to), 25)?;
        assert!(self.ui().drag.moving);
        self.pause(7)?;
        self.up()?;
        assert!(self.ui().gesture == Gesture::None);
        Ok(())
    }
    fn turn(&mut self, r: Rect) -> Res {
        self.down(mid(r) - v2(47., 5.))?;
        self.shift_in(mid(r) + v2(54., -16.), 24)?;
        self.up()
    }
    /// An empty place in a pack for an object, nearest to the last cell.
    fn room(&self, a: &ArtifactRef, right: bool, turn: i32) -> Rect {
        let g = self.game();
        let pack = &g.ui.layout(&g.world, right).packing;
        for rotation in 0..4 {
            let turn = (turn + rotation) % 4;
            for at in (0..pack.cols * pack.rows).rev() {
                let e = PackingEntry { id: a.id, at, turn, shape: PackingLayout::project(a, turn), kind: a.item };
                let first = pack.first(&e);
                if pack.fits(&e) && pack.top(first) == 0 { return PanelLayout::pack_cell(pack, first, right); }
            }
        }
        panic!("No room for {}", a.name)
    }
    fn find(&mut self, id: u64, right: bool) -> Res<Rect> {
        if self.ui().bench.open {
            let g = self.game();
            let slot = g.ui.layout(&g.world, right).locate(id);
            assert!((0..Pockets::PAGE_SIZE as i32).contains(&(slot as i32)));
            return Ok(PanelLayout::cell(slot as i32, right));
        }
        let top = |x: &Inputs| {
            let g = x.game();
            let pack = &g.ui.layout(&g.world, right).packing;
            let at = pack.first(pack.find(id).unwrap());
            (pack.top(at), PanelLayout::pack_cell(pack, at, right), pack.entries.len())
        };
        let (mut found, r, count) = top(self);
        if found != id {
            self.click(r)?;
            for _ in 0..count {
                found = top(self).0;
                if found == id { break; }
                self.click(PanelLayout::pack_option(1, right))?;
            }
        }
        assert!(top(self).0 == id);
        Ok(r)
    }
    fn pack_turn(&self, id: u64) -> i32 { self.world().survival.inv.pockets.packing.find(id).unwrap().turn }
    fn recipe(&mut self, key: &str) -> Res {
        self.click(PanelLayout::BOOK_TAB)?;
        assert!(self.ui().catalog);
        let id = format!("field.{key}@1");
        let n = self.ui().bench.visible.iter().position(|v| *v == id).unwrap() as i32;
        let rows = work::Bench::ROWS;
        loop {
            let first = self.ui().bench.first();
            if n < first { self.click(PanelLayout::PREVIOUS_LIST)?; }
            else if n >= first + rows { self.click(PanelLayout::NEXT_LIST)?; }
            else { self.click(PanelLayout::recipe_cell(n - first))?; break; }
        }
        self.pause(12)?;
        self.click(PanelLayout::FOLLOW_BUTTON)?;
        self.following(&id);
        eprintln!("Frame {}, working on {id}", self.tick);
        self.pause(15)
    }
    fn following(&self, id: &str) { let ui = self.ui(); assert!(ui.working() && ui.bench.following && ui.bench.key == id); }
    /// The result on the bench after an applied step.
    fn result(&self, step: &str) -> ArtifactRef {
        let (a, shown) = { let b = &self.ui().bench; (b.a, b.show_result) };
        assert!(shown, "{step} failed, {}", self.status());
        self.find_object(a).unwrap()
    }
    fn choose(&self, menu: &NSMenu, title: &str) {
        let item = menu.itemWithTitle(&NSString::from_str(title)).unwrap();
        assert!(self.view.validate_item(&item));
        assert!(unsafe { NSApplication::sharedApplication(self.mtm).sendAction_to_from(item.action().unwrap(), item.target().as_deref(), Some(&item)) });
    }
    fn menu(&self, title: &str) -> Retained<NSMenu> {
        let bar = NSMenu::new(self.mtm);
        self.view.install_menus(&bar);
        bar.itemWithTitle(&NSString::from_str(title)).unwrap().submenu().unwrap()
    }
    fn snapshot(&self) -> Res<hewn::archive::Bytes> {
        let mut g = self.game();
        let (player, time) = (g.player, g.time);
        hewn::archive::capture(&mut g.world, player, time)
    }
}

fn assemble(x: &mut Inputs) -> Res {
    assert!(x.world().survival.inv.stock().is_empty());
    let survival = x.snapshot()?;
    let practice = x.menu("Practice");
    x.choose(&practice, "Inventory and Crafting");
    {
        let g = x.game();
        assert!(g.ui.open && g.ui.axe_practice && !g.world.survival.inv.has(Item::Assembly, 1) && !g.world.survival.inv.has(Item::Cord, 1));
        assert!(g.file().file_name().unwrap() == "practice-workshop-0.hewn");
    }
    let weigh = |x: &Inputs| stock_milligrams(x.world().survival.inv.stock());
    let weight = weigh(x);
    let (twig, rock) = {
        let w = x.world();
        eprintln!("Started empty, gathered {} objects, {weight} mg", w.survival.inv.stock().len());
        let last = |item| w.survival.inv.of(item).last().unwrap().clone();
        (last(Item::Stick), last(Item::Stone))
    };
    x.pause(40)?;
    let to = x.room(&twig, false, x.pack_turn(twig.id));
    let from = x.find(twig.id, false)?;
    x.drag(from, to)?;
    assert!(x.id_at(mid(to), false) == twig.id);
    x.click(to)?;
    assert!({ let g = x.game(); same(&twig, g.ui.selected(&g.world)) });
    let angle = x.ui().rotation;
    x.turn(PanelLayout::PREVIEW_BOX)?;
    assert!(x.ui().rotation != angle);
    eprintln!("Frame {}, moved stick, inspected and turned it", x.tick);
    if !x.recording() {
        let slots = |x: &Inputs| x.world().survival.inv.pockets.slots.clone();
        let s = slots(x);
        let (from, to) = (x.find(rock.id, false)?, x.find(twig.id, false)?);
        x.drag(from, to)?;
        { let ui = x.ui(); let b = &ui.bench; assert!(ui.working() && b.a == twig.id && b.b == rock.id && b.cursor.op == work::Op::Scrape); }
        x.click(PanelLayout::KIT_TAB)?;
        assert!(s == slots(x));
        let from = x.find(twig.id, false)?;
        x.down(mid(from))?;
        x.shift(mid(PanelLayout::DROP_BUTTON))?;
        assert!(x.ui().drag.moving);
        let step = if x.game().options.display.zoom == 115 { -5 } else { 5 };
        x.view.play().adjust_zoom(&x.view, step);
        x.up()?;
        assert!(same(&twig, x.find_object(twig.id)) && !x.ui().drag.moving && s == slots(x));
        eprintln!("Paired stone and wood and safely cancelled a drop by changing zoom");
    }
    x.recipe("Stone")?;
    let before = x.ui().bench.a;
    x.click(PanelLayout::ADJUST_BUTTON)?;
    assert!(x.ui().adjusting);
    let effort = x.ui().bench.cursor.effort;
    x.click(PanelLayout::plus(0))?;
    assert!(x.ui().bench.cursor.effort > effort);
    x.click(PanelLayout::minus(0))?;
    assert!(x.ui().bench.cursor.effort == effort);
    x.click(PanelLayout::ADJUST_BUTTON)?;
    assert!(!x.ui().adjusting);
    x.click(PanelLayout::APPLY_BUTTON)?;
    let sharp = x.result("Strike");
    assert!(x.find_object(before).is_none() && work::measure(&sharp).sharp());
    x.pause(20)?;
    assert!(x.ui().suggestion() == "field.Cord@1");
    x.click(PanelLayout::NEXT_RECIPE)?;
    x.following("field.Cord@1");
    x.pause(28)?;
    x.click(PanelLayout::APPLY_BUTTON)?;
    let cord = x.result("Making cord");
    assert!(cord.item == Item::Cord);
    x.pause(20)?;
    assert!(x.ui().suggestion() == "field.hatchet@1");
    x.click(PanelLayout::NEXT_RECIPE)?;
    x.following("field.hatchet@1");
    x.pause(25)?;
    assert!(x.ui().pack_page == 0);
    for (i, a) in [&twig, &sharp].into_iter().enumerate() {
        let from = x.find(a.id, false)?;
        x.drag(from, PanelLayout::role_cell(i as i32))?;
    }
    { let ui = x.ui(); assert!(ui.bench.a == twig.id && ui.bench.b == sharp.id); }
    x.click(PanelLayout::ORBIT_BUTTON)?;
    let bench_view = Interface::view_rect(&x.ui().bench);
    x.turn(bench_view)?;
    x.click(PanelLayout::APPLY_BUTTON)?;
    let axe = x.result("Assembling axe");
    let chosen = [&twig, &sharp, &cord];
    assert!(axe.item == Item::Assembly && axe.parts.len() == 3 && axe.parts.iter().zip(chosen).all(|(a, b)| Arc::ptr_eq(a, b)));
    eprintln!("Frame {}, exact mount parts verified, IDs {} {} {}", x.tick, Interface::tag(twig.id), Interface::tag(sharp.id), Interface::tag(cord.id));
    x.pause(24)?;
    x.click(PanelLayout::RETURN_BUTTON)?;
    { let g = x.game(); assert!(same(&axe, g.ui.selected(&g.world)) && !g.ui.bench.open); }
    x.pause(16)?;
    let from = x.find(axe.id, false)?;
    x.drag(from, PanelLayout::quick(1))?;
    { let w = x.world(); assert!(w.survival.inv.shortcuts[0] == axe.id && same(&axe, Interface::shortcut(&w.survival.inv, 1))); }
    x.click(PanelLayout::quick(1))?;
    assert!(!x.ui().open);
    { let w = x.world(); assert!(w.actions.held == Item::Assembly && same(&axe, w.survival.inv.find(Item::Assembly))); }
    x.pause(20)?;
    x.click(PanelLayout::KIT_ENTRY)?;
    let r = x.find(axe.id, false)?;
    x.click(r)?;
    x.turn(PanelLayout::PREVIEW_BOX)?;
    x.shift(v2(905., 419.))?;
    x.pause(44)?;
    assert!(weigh(x) == weight);
    eprintln!("Frame {}, equipped the assembled axe and preserved all {weight} mg", x.tick);
    if !x.recording() {
        x.click(PanelLayout::UNLASH_BUTTON)?;
        assert!(same(&twig, x.find_object(twig.id)) && same(&sharp, x.find_object(sharp.id)) && !x.world().survival.inv.has(Item::Assembly, 1));
        eprintln!("Unlashed the joint and recovered the exact selected parts");
        let loosened = x.snapshot()?;
        x.choose(&practice, "Return to Survival");
        { let ui = x.ui(); assert!(!ui.axe_practice && !ui.open); }
        assert!(x.snapshot()? == survival);
        x.choose(&practice, "Inventory and Crafting");
        assert!(x.ui().axe_practice && x.snapshot()? == loosened);
        x.choose(&practice, "Return to Survival");
        assert!(!x.ui().axe_practice && x.snapshot()? == survival);
        eprintln!("Original survival state and practice restored byte for byte");
    }
    Ok(())
}
fn transfer(x: &mut Inputs) -> Res {
    {
        let mut play = x.view.play();
        play.session.player = Exhibit::default().animate(&mut play.session.world, "store", 0., 1. / 60.)?;
        play.open_panel(&*x.view, 0, false);
        assert!(play.session.ui.storing());
    }
    let weigh = |x: &Inputs| { let w = x.world(); stock_milligrams(w.survival.inv.stock()) + stock_milligrams(&w.storage.baskets[0].contents) };
    let (rock, branch) = { let w = x.world(); (w.storage.baskets[0].of(Item::Stone).last().unwrap().clone(), w.survival.inv.of(Item::Stick).last().unwrap().clone()) };
    let weight = weigh(x);
    let into = x.room(&branch, true, x.pack_turn(branch.id));
    let from = x.find(branch.id, false)?;
    x.drag(from, into)?;
    assert!(x.find_object(branch.id).is_none() && x.id_at(mid(into), true) == branch.id);
    let back = x.room(&rock, false, 0);
    let from = x.find(rock.id, true)?;
    x.drag(from, back)?;
    assert!(same(&rock, x.find_object(rock.id)) && x.id_at(mid(back), false) == rock.id);
    let turn = x.world().storage.baskets[0].pockets.packing.find(branch.id).unwrap().turn;
    let to = x.room(&branch, true, turn);
    let from = x.find(branch.id, true)?;
    x.drag(from, to)?;
    assert!(x.id_at(mid(to), true) == branch.id && weigh(x) == weight);
    eprintln!("Basket transfer, reverse transfer, and internal move passed");
    Ok(())
}
fn resize_window(x: &mut Inputs) -> Res {
    // These tabs belong to the design editor. Survival opens the
    // physical logbook at this location and needs a bench to edit.
    let practice = x.menu("Practice");
    x.choose(&practice, "Inventory and Crafting");
    let menu = x.menu("View");
    let frame = |x: &Inputs| {
        x.window.layoutIfNeeded();
        CATransaction::flush();
        x.view.draw();
        let b = x.view.convertRectToBacking(x.view.bounds()).size;
        let d = x.view.drawableSize();
        let (size, scale) = { let g = x.game(); (g.renderer.frame.size, g.options.display.render_scale) };
        assert!(size.width == b.width as i32 && size.height == b.height as i32);
        assert!(size.width == d.width as i32 && size.height == d.height as i32);
        assert!(size.native() == (scale == 100));
        let _: () = unsafe { msg_send![&*x.view, menuNeedsUpdate: &*menu] };
        assert!(menu.itemAtIndex(0).unwrap().title().to_string().contains(&format!("{} × {}", size.width, size.height)));
    };
    if x.ui().open { x.click(PanelLayout::CLOSE_BUTTON)?; }
    x.choose(&menu, "Reset Display Settings");
    x.window.orderBack(None);
    for (w, h) in [(1280., 720.), (1061., 661.), (1361., 601.), (1010., 807.), (1010., 600.)] {
        autoreleasepool(|_| -> Res {
            x.window.setContentSize(NSSize::new(w, h));
            frame(x);
            x.click(PanelLayout::KIT_ENTRY)?;
            assert!(x.ui().open && !x.ui().catalog);
            let plus = ns_string!("+");
            let e = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
                NSEventType::KeyDown, NSPoint::ZERO, NSEventModifierFlags::Command | NSEventModifierFlags::Shift, seconds(), x.window.windowNumber(), None,
                plus, plus, false, 24).unwrap();
            assert!(x.view.performKeyEquivalent(&e));
            assert!(x.game().options.display.zoom == DisplaySettings::MAX_ZOOM);
            frame(x);
            x.click(PanelLayout::BOOK_TAB)?;
            assert!(x.ui().catalog);
            let resolution = menu.itemWithTitle(ns_string!("World Resolution")).unwrap().submenu().unwrap();
            x.choose(&resolution, "70%");
            frame(x);
            x.click(PanelLayout::WORK_TAB)?;
            assert!(x.ui().working());
            while x.game().options.display.zoom > DisplaySettings::MIN_ZOOM { x.choose(&menu, "Smaller Interface"); }
            frame(x);
            x.click(PanelLayout::KIT_TAB)?;
            assert!(!x.ui().bench.open && x.ui().open);
            x.click(PanelLayout::CLOSE_BUTTON)?;
            assert!(!x.ui().open);
            frame(x);
            x.click(PanelLayout::WORK_ENTRY)?;
            assert!(x.ui().catalog || x.ui().working());
            x.choose(&menu, "Reset Display Settings");
            x.click(PanelLayout::CLOSE_BUTTON)?;
            assert!(!x.ui().open);
            Ok(())
        })?;
    }
    let fence = x.game().renderer.queue.commandBuffer().unwrap();
    fence.commit();
    finish(&fence)?;
    x.window.orderOut(None);
    eprintln!("Window, menu and clickable tab alignment passed");
    Ok(())
}
fn main() -> Res {
    let mtm = MainThreadMarker::new().unwrap();
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    app.finishLaunching();
    let options = Options::new(std::env::args().skip(1))?;
    let store = options.shot == "store";
    let mut pointer = Inputs::new(mtm, Session::new(options)?)?;
    if store { transfer(&mut pointer)?; }
    else {
        assemble(&mut pointer)?;
        if !pointer.recording() { resize_window(&mut pointer)?; }
    }
    eprintln!("AppKit mouse input checks passed");
    Ok(())
}
