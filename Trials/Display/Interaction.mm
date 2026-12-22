#import <QuartzCore/QuartzCore.h>
#include "Session.hpp"
// Compile the exact shipping IslandView, including its private event handlers,
// in this test executable. The interactive app has no automation hooks.
#define main hewnApplicationEntry
#include "main.mm"
#undef main

// Exercise the application view with local mouse events. The renderer writes
// the same scene to a texture for a walkthrough. No events leave this window.
using Box=sw::Rect;
static V2 mid(Box r){return {r.cx(),r.cy()};}
struct Inputs {
    Session& game;
    World& world;
    Interface& ui;
    IslandView* view;
    NSWindow* window;
    id<MTLTexture> target;
    V2 position{640,515};
    bool recording=false,button=false;
    int tick=0;
    Inputs(Session& session):game(session),world(game.world),ui(game.ui){
        auto& opt=game.options;
        recording=opt.raw=="-";
        view=[[IslandView alloc] initWithGame:&game];
        view.paused=YES;
        window=[[NSWindow alloc] initWithContentRect:view.frame
            styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskResizable
            backing:NSBackingStoreBuffered defer:NO];
        window.releasedWhenClosed=NO;
        window.contentView=view;
        [window makeFirstResponder:view];
        [window layoutIfNeeded];
        [window center];
        assert(game.display(opt.width,opt.height));
        if(recording)target=game.renderer.texture(opt.width,opt.height,Renderer::pixel,true);
    }
    ~Inputs(){
        view.delegate=nil;
        [window close];
    }
    NSEvent* event(NSEventType type,V2 cursor){
        position=cursor;
        const auto& vp=game.renderer.hud.viewport;
        V2 uv=vp.pixel(cursor)/vp.pixels;
        NSPoint p=NSMakePoint(uv.x*view.bounds.size.width,(view.flipped?uv.y:1-uv.y)*view.bounds.size.height);
        auto ev=[NSEvent mouseEventWithType:type location:[view convertPoint:p toView:nil]
            modifierFlags:0 timestamp:seconds() windowNumber:window.windowNumber context:nil
            eventNumber:tick clickCount:1 pressure:button?1:0];
        assert(simd_distance([view panelPoint:ev],cursor)<1.2f);
        return ev;
    }
    // The system cursor is drawn by the window server, outside Metal. Make
    // the pointer and the press state visible in the exported frames.
    void cursor(std::vector<unsigned char>& pixels){
        auto& vp=game.renderer.hud.viewport;
        auto p=vp.pixel(position);
        auto space=CGColorSpaceCreateDeviceRGB();
        auto ctx=CGBitmapContextCreate(pixels.data(),target.width,target.height,8,target.width*4,space,
            uint32_t(kCGImageAlphaPremultipliedFirst)|kCGBitmapByteOrder32Little);
        CGColorSpaceRelease(space);
        CGContextTranslateCTM(ctx,p.x,target.height-p.y);
        CGContextScaleCTM(ctx,vp.scale,-vp.scale);
        if(button){
            CGContextSetRGBFillColor(ctx,1,.73,.35,.35);
            CGContextFillEllipseInRect(ctx,CGRectMake(-16,-16,32,32));
            CGContextSetRGBStrokeColor(ctx,1,.83,.55,.87);
            CGContextSetLineWidth(ctx,1.5);
            CGContextStrokeEllipseInRect(ctx,CGRectMake(-16,-16,32,32));
        }
        CGContextSetLineWidth(ctx,1.7);
        CGContextSetLineJoin(ctx,kCGLineJoinRound);
        CGContextSetRGBFillColor(ctx,1,button?.78:.99,button?.46:.94,1);
        CGContextSetRGBStrokeColor(ctx,.04,.09,.11,1);
        CGContextMoveToPoint(ctx,0,0);
        for(auto a:{V2{1,22},V2{6,17},V2{10,25},V2{15,23},V2{11,15},V2{19,14}})CGContextAddLineToPoint(ctx,a.x,a.y);
        CGContextClosePath(ctx);
        CGContextDrawPath(ctx,kCGPathFillStroke);
        CGContextRelease(ctx);
    }
    void pause(int frames){
        if(!recording)return;
        for(int i=0;i<frames;i++)@autoreleasepool {
            float dt=1.f/30;
            if(ui.open){world.actions.notice=std::max(0.f,world.actions.notice-dt);dt=0;}
            game.time+=dt;
            world.step(game.player,dt);
            auto& renderer=game.renderer;
            auto cmd=renderer.render(world,game.player,game.time,target,&ui);
            [cmd commit];[cmd waitUntilCompleted];
            if(cmd.error)throw std::runtime_error(cmd.error.localizedDescription.UTF8String);
            auto bytes=renderer.read(target);
            cursor(bytes);
            if(fwrite(bytes.data(),1,bytes.size(),stdout)!=bytes.size())throw std::runtime_error("Output failed");
            tick++;
        }
    }
    void move(V2 dest,int frames=0){
        auto p=position;
        if(!frames)frames=std::clamp(5+int(simd_distance(p,dest)*.025f),7,22);
        for(int i=1;i<=frames;i++)@autoreleasepool {
            float t=smooth(0,1,float(i)/frames);
            V2 pos=p+(dest-p)*t;
            if(button)[view mouseDragged:event(NSEventTypeLeftMouseDragged,pos)];
            else [view mouseMoved:event(NSEventTypeMouseMoved,pos)];
            pause(1);
        }
    }
    void down(V2 p){
        move(p);
        pause(4);
        button=true;
        [view mouseDown:event(NSEventTypeLeftMouseDown,p)];
        pause(5);
    }
    void up(){
        button=false;
        [view mouseUp:event(NSEventTypeLeftMouseUp,position)];
        pause(6);
    }
    void click(Box r){down(mid(r));up();}
    void drag(Box from,Box to){
        down(mid(from));
        move(mid(to),25);
        assert(ui.drag.moving);
        pause(7);
        up();
        assert(ui.gesture==Interface::Gesture::None);
    }
    void turn(Box r){
        down(mid(r)-V2{47,5});
        move(mid(r)+V2{54,-16},24);
        up();
    }
    Box room(ArtifactRef a,bool right=false,int turn=0){
        auto& pack=ui.layout(world,right).packing;
        PackingLayout::Entry e{a->id,0,turn,PackingLayout::project(*a,turn),a->item};
        for(int rotation=0;rotation<4;rotation++){
        e.turn=(turn+rotation)%4;e.shape=PackingLayout::project(*a,e.turn);
        for(int i=pack.cols*pack.rows-1;i>=0;i--){
            e.at=i;
            if(pack.fits(e)&&!pack.top(pack.first(e)))return ui.packCell(pack,pack.first(e),right);
        }
        }
        assert(false);return {};
    }
    Box find(uint64_t id,bool right=false){
        if(!ui.bench.open){
            auto& pack=ui.layout(world,right).packing;
            auto e=pack.find(id);
            assert(e);
            int at=pack.first(*e);
            auto r=ui.packCell(pack,at,right);
            if(pack.top(at)!=id){
                click(r);
                for(size_t k=0;k<pack.entries.size()&&pack.top(at)!=id;k++)click(ui.packOption(1,right));
            }
            assert(pack.top(at)==id);return r;
        }
        int slot=ui.layout(world,right).locate(id);
        assert(slot>=0&&slot<Pockets::pageSize);
        return ui.cell(slot,right);
    }
    void recipe(std::string key){
        auto& b=ui.bench;
        click(ui.bookTab);
        assert(ui.catalog);
        auto id="field."+key+"@1";
        auto it=std::find(b.visible.begin(),b.visible.end(),id);
        assert(it!=b.visible.end());
        int n=int(it-b.visible.begin());
        while(n<b.first())click(ui.previousList);
        while(n>=b.first()+b.rows)click(ui.nextList);
        click(ui.recipeCell(n-b.first()));
        pause(12);
        click(ui.followButton);
        assert(ui.working()&&b.following&&b.key==id);
        fprintf(stderr,"Frame %d, working on %s\n",tick,id.c_str());
        pause(15);
    }
};

static void assemble(Inputs& x){
    auto& w=x.world;
    auto& ui=x.ui;auto& b=ui.bench;
    auto& inv=w.survival.inv;
    assert(inv.stock().empty());
    auto snapshot=[&]{return archive::capture(w,x.game.player,x.game.time);};
    auto survival=snapshot();
    auto bar=[NSMenu new];
    [x.view installMenus:bar];
    auto practice=[bar itemWithTitle:@"Practice"].submenu;
    auto choose=[&](NSString* name){
        auto item=[practice itemWithTitle:name];
        assert(item&&[x.view validateMenuItem:item]);
        assert([NSApp sendAction:item.action to:item.target from:item]);
    };
    choose(@"Inventory and Crafting");
    assert(ui.open&&ui.axePractice&&!inv.has(Item::Assembly)&&!inv.has(Item::Cord));
    assert(x.game.file().filename()=="practice-workshop-0.hewn");
    auto weight=stockMilligrams(inv.stock());
    fprintf(stderr,"Started empty, gathered %zu objects, %lld mg\n",inv.stock().size(),(long long)weight);
    auto twig=inv.of(Item::Stick).back();
    auto rock=inv.of(Item::Stone).back();
    x.pause(40);
    auto to=x.room(twig,false,inv.pockets.packing.find(twig->id)->turn);
    x.drag(x.find(twig->id),to);
    assert(ui.idAt(w,mid(to))==twig->id);
    x.click(to);
    assert(ui.selected(w)==twig);
    float angle=ui.rotation;
    x.turn(ui.previewBox);
    assert(ui.rotation!=angle);
    fprintf(stderr,"Frame %d, moved stick, inspected and turned it\n",x.tick);
    if(!x.recording){
        auto s=inv.pockets.slots;
        x.drag(x.find(rock->id),x.find(twig->id));
        assert(ui.working()&&b.a==twig->id&&b.b==rock->id&&b.cursor.op==work::Op::Scrape);
        x.click(ui.kitTab);
        assert(s==inv.pockets.slots);
        x.down(mid(x.find(twig->id)));
        x.move(mid(ui.dropButton));
        assert(ui.drag.moving);
        [x.view adjustZoom:x.game.options.display.zoom==115?-5:5];
        x.up();
        assert(inv.find(twig->id)==twig&&!ui.drag.moving&&s==inv.pockets.slots);
        fprintf(stderr,"Paired stone and wood and safely cancelled a drop by changing zoom\n");
    }
    x.recipe("Stone");
    auto before=inv.find(b.a);
    x.click(ui.adjustButton);
    assert(ui.adjusting);
    float effort=b.cursor.effort;
    x.click(ui.plus(0));assert(b.cursor.effort>effort);
    x.click(ui.minus(0));assert(b.cursor.effort==effort);
    x.click(ui.adjustButton);assert(!ui.adjusting);
    x.click(ui.applyButton);
    if(!b.showResult)fprintf(stderr,"Strike failed, %s\n",b.status.c_str());
    assert(b.showResult&&inv.find(b.a)&&!inv.find(before->id));
    auto sharp=inv.find(b.a);
    assert(work::measure(*sharp).sharp());
    x.pause(20);
    assert(ui.suggestion()=="field.Cord@1");
    x.click(ui.nextRecipe);
    assert(ui.working()&&b.following&&b.key=="field.Cord@1");
    x.pause(28);
    x.click(ui.applyButton);
    if(!b.showResult)fprintf(stderr,"Making cord failed, %s\n",b.status.c_str());
    assert(b.showResult&&inv.find(b.a)->item==Item::Cord);
    auto cord=inv.find(b.a);
    x.pause(20);
    assert(ui.suggestion()=="field.hatchet@1");
    x.click(ui.nextRecipe);
    assert(ui.working()&&b.following&&b.key=="field.hatchet@1");
    x.pause(25);
    assert(ui.packPage==0);
    x.drag(x.find(twig->id),ui.roleCell(0));
    x.drag(x.find(sharp->id),ui.roleCell(1));
    Stock chosen{twig,sharp,cord};
    assert(b.a==twig->id&&b.b==sharp->id);
    x.click(ui.orbitButton);
    x.turn(ui.viewRect(b));
    x.click(ui.applyButton);
    if(!b.showResult)fprintf(stderr,"Assembling axe failed, %s\n",b.status.c_str());
    auto axe=inv.find(b.a);
    assert(b.showResult&&axe&&axe->item==Item::Assembly&&axe->parts==chosen);
    fprintf(stderr,"Frame %d, exact mount parts verified, IDs %s %s %s\n",x.tick,
        ui.tag(chosen[0]->id).c_str(),ui.tag(chosen[1]->id).c_str(),ui.tag(chosen[2]->id).c_str());
    x.pause(24);
    x.click(ui.returnButton);
    assert(ui.selected(w)==axe&&!b.open);
    x.pause(16);
    x.drag(x.find(axe->id),ui.quick(1));
    assert(inv.shortcuts[0]==axe->id&&ui.shortcut(inv,1)==axe);
    x.click(ui.quick(1));
    assert(!ui.open&&w.actions.held==Item::Assembly&&inv.find(Item::Assembly)==axe);
    x.pause(20);
    x.click(ui.kitEntry);
    x.click(x.find(axe->id));
    x.turn(ui.previewBox);
    x.move({905,419});
    x.pause(44);
    assert(stockMilligrams(inv.stock())==weight);
    fprintf(stderr,"Frame %d, equipped the assembled axe and preserved all %lld mg\n",x.tick,(long long)weight);
    if(!x.recording){
        x.click(ui.unlashButton);
        assert(inv.find(twig->id)==twig&&inv.find(sharp->id)==sharp&&!inv.has(Item::Assembly));
        fprintf(stderr,"Unlashed the joint and recovered the exact selected parts\n");
        auto loosened=snapshot();
        choose(@"Return to Survival");
        assert(!ui.axePractice&&!ui.open&&snapshot()==survival);
        choose(@"Inventory and Crafting");
        assert(ui.axePractice&&snapshot()==loosened);
        choose(@"Return to Survival");
        assert(!ui.axePractice&&snapshot()==survival);
        fprintf(stderr,"Original survival state and practice restored byte for byte\n");
    }
}
static void transfer(Inputs& x){
    auto& w=x.world;
    auto& ui=x.ui;
    auto& inv=w.survival.inv;
    Exhibit exhibit;
    x.game.player=exhibit.animate(w,"store",0,1./60.);
    [x.view openPanel:0 notes:NO];
    assert(ui.storing());
    auto& basket=w.storage.baskets[0];
    auto rock=basket.of(Item::Stone).back();
    auto branch=inv.of(Item::Stick).back();
    auto weight=stockMilligrams(inv.stock())+stockMilligrams(basket.contents);
    auto into=x.room(branch,true,inv.pockets.packing.find(branch->id)->turn);
    x.drag(x.find(branch->id),into);
    assert(!inv.find(branch->id)&&ui.idAt(w,mid(into),true)==branch->id);
    auto back=x.room(rock);
    x.drag(x.find(rock->id,true),back);
    assert(inv.find(rock->id)==rock&&ui.idAt(w,mid(back))==rock->id);
    auto to=x.room(branch,true,basket.pockets.packing.find(branch->id)->turn);
    x.drag(x.find(branch->id,true),to);
    assert(ui.idAt(w,mid(to),true)==branch->id);
    assert(stockMilligrams(inv.stock())+stockMilligrams(basket.contents)==weight);
    fprintf(stderr,"Basket transfer, reverse transfer, and internal move passed\n");
}
static void resizeWindow(Inputs& x){
    auto& ui=x.ui;
    auto view=x.view;
    auto bar=[NSMenu new];
    [view installMenus:bar];
    auto menu=[bar itemWithTitle:@"View"].submenu;
    auto choose=[&](NSMenu* parent,NSString* title){
        auto item=[parent itemWithTitle:title];
        assert(item&&[view validateMenuItem:item]);
        assert([NSApp sendAction:item.action to:item.target from:item]);
    };
    auto frame=[&]{
        [x.window layoutIfNeeded];
        [CATransaction flush];
        [view draw];
        auto b=[view convertRectToBacking:view.bounds].size;
        auto size=x.game.renderer.frame.size;
        assert(size.width==int(b.width)&&size.height==int(b.height));
        assert(size.width==int(view.drawableSize.width)&&size.height==int(view.drawableSize.height));
        assert(size.native()==(x.game.options.display.renderScale==100));
        [view menuNeedsUpdate:menu];
        auto pixels=[NSString stringWithFormat:@"%d × %d",size.width,size.height];
        assert([[menu itemAtIndex:0].title containsString:pixels]);
    };
    if(ui.open)x.click(ui.closeButton);
    choose(menu,@"Reset Display Settings");
    [x.window orderBack:nil];
    for(auto wh:{NSMakeSize(1280,720),NSMakeSize(1061,661),NSMakeSize(1361,601),
                 NSMakeSize(1010,807),NSMakeSize(1010,600)})@autoreleasepool {
        [x.window setContentSize:wh];
        frame();
        x.click(ui.kitEntry);assert(ui.open&&!ui.catalog);
        auto plus=[NSEvent keyEventWithType:NSEventTypeKeyDown location:NSZeroPoint
            modifierFlags:NSEventModifierFlagCommand|NSEventModifierFlagShift timestamp:seconds()
            windowNumber:x.window.windowNumber context:nil characters:@"+" charactersIgnoringModifiers:@"+"
            isARepeat:NO keyCode:24];
        assert([view performKeyEquivalent:plus]);
        assert(x.game.options.display.zoom==DisplaySettings::maxZoom);
        frame();
        x.click(ui.bookTab);assert(ui.catalog);
        choose([menu itemWithTitle:@"World Resolution"].submenu,@"70%");
        frame();
        x.click(ui.workTab);assert(ui.working());
        while(x.game.options.display.zoom>DisplaySettings::minZoom)
            choose(menu,@"Smaller Interface");
        frame();
        x.click(ui.kitTab);assert(!ui.bench.open&&ui.open);
        x.click(ui.closeButton);assert(!ui.open);
        frame();
        x.click(ui.workEntry);assert(ui.catalog||ui.working());
        choose(menu,@"Reset Display Settings");
        x.click(ui.closeButton);assert(!ui.open);
    }
    auto fence=[x.game.renderer.queue commandBuffer];
    [fence commit];[fence waitUntilCompleted];
    [x.window orderOut:nil];
    fprintf(stderr,"Window, menu and clickable tab alignment passed\n");
}
int main(int argc,char** argv){
    @autoreleasepool{
        try{
            auto app=NSApplication.sharedApplication;
            [app setActivationPolicy:NSApplicationActivationPolicyAccessory];
            [app finishLaunching];
            Options settings(argc,argv);
            auto game=std::make_unique<Session>(settings);
            Inputs pointer(*game);
            if(settings.shot=="store")transfer(pointer);
            else{
                assemble(pointer);
                if(!pointer.recording)resizeWindow(pointer);
            }
            fprintf(stderr,"AppKit mouse input checks passed\n");
        }catch(const std::exception& e){fprintf(stderr,"%s\n",e.what());return 1;}
    }
    return 0;
}
