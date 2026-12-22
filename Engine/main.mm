#include "Session.hpp"
using namespace sw;

@interface IslandView: MTKView <MTKViewDelegate,NSWindowDelegate>
- (instancetype)initWithGame:(Session*)game;
- (void)installMenus:(NSMenu*)bar;
- (void)updateTitle;
@end

@implementation IslandView {
    Session* session;
    std::array<bool,256> keys;
    bool locked,tour,resumeLock;
    double last,elapsed;
    Eye beforeTour;
    int frames;
    id<MTLCommandBuffer> previous;
    double previousCPU;
}
- (instancetype)initWithGame:(Session*)game{
    const auto& opt=game->options;
    CGFloat maxWidth=MIN(1280,NSScreen.mainScreen.visibleFrame.size.width*.88);
    CGFloat maxHeight=MIN(900,NSScreen.mainScreen.visibleFrame.size.height*.86);
    CGFloat width=MIN(maxWidth,maxHeight*opt.width/opt.height);
    self=[super initWithFrame:NSMakeRect(0,0,width,width*opt.height/opt.width) device:game->renderer.device];
    if(self){
        session=game;
        self.colorPixelFormat=Renderer::pixel;
        self.autoResizeDrawable=NO;
        self.drawableSize=CGSizeMake(opt.width,opt.height);
        self.layer.magnificationFilter=kCAFilterLinear;
        self.preferredFramesPerSecond=60;
        self.delegate=self;
        tour=opt.loop||opt.liveTest;
        beforeTour=game->player;
        keys.fill(false);
    }
    return self;
}
- (BOOL)acceptsFirstResponder{return YES;}
- (void)updateTitle{
    if(session->options.tools){
        self.window.title=@"Subw   ·   Tools sandbox   /   G mower   /   F shovel";
        return;
    }
    const auto& mode=playModes[session->slots.mode];
    self.window.title=[NSString stringWithFormat:@"Subw   ·   %s   /   %s",mode.title,mode.hint];
}
- (void)installMenus:(NSMenu*)bar{
    if(session->options.liveTest)return;
    auto menu=[&](NSString* title){
        auto item=[bar addItemWithTitle:title action:nil keyEquivalent:@""];
        auto m=[[NSMenu alloc] initWithTitle:title];
        item.submenu=m;
        return m;
    };
    auto command=[&](NSMenu* m,NSString* title,SEL action,NSString* key){
        auto item=[m addItemWithTitle:title action:action keyEquivalent:key];
        item.target=self;
        return item;
    };
    auto library=menu(@"Recipes");
    command(library,@"Workshop",@selector(openWorkshop:),@"p");
    command(library,@"Import…",@selector(shareDesign:),@"").tag=0;
    command(library,@"Export Selected…",@selector(shareDesign:),@"").tag=1;
    command(library,@"Export Collection…",@selector(shareDesign:),@"").tag=2;
    command(library,@"Export Entire Library…",@selector(shareDesign:),@"").tag=3;
    auto game=menu(@"Game");
    command(game,@"Save Landscape",@selector(saveLandscape:),@"s");
    command(game,@"Load Saved Landscape",@selector(loadLandscape:),@"o");
    [game addItem:NSMenuItem.separatorItem];
    command(game,@"Field Notes",@selector(fieldNotes:),@"/");
    if(session->options.tools||session->options.study||!session->options.resume.empty())return;
    auto practice=menu(@"Practice");
    for(int i=0;i<int(std::size(playModes));++i){
        NSString *name=i?[NSString stringWithUTF8String:playModes[i].title]:@"Return to Survival";
        command(practice,name,@selector(switchPractice:),@"").tag=i;
        if(!i)[practice addItem:NSMenuItem.separatorItem];
    }
    [practice addItem:NSMenuItem.separatorItem];
    command(practice,@"Restart Current Practice…",@selector(restartPractice:),@"");
}
- (void)openWorkshop:(id)sender{
    if(!session->ui.open||session->ui.basket>=0)[self openPanel:-1 notes:false];
    auto& ui=session->ui;
    ui.bench.show(session->world,ui.carried?ui.selected(session->world):ArtifactRef{});
}
- (void)shareDesign:(NSMenuItem*)item{
    using namespace sw::files;
    if(!session->ui.bench.open)[self openWorkshop:nil];
    auto& b=session->ui.bench;
    auto& lib=session->library;
    try{
        if(item.tag==0){
            auto panel=[NSOpenPanel openPanel];
            panel.title=@"Import recipe book";
            if([panel runModal]!=NSModalResponseOK)return;
            auto incoming=read(Path(panel.URL.fileSystemRepresentation));
            auto next=merged(lib,incoming);
            auto alert=[NSAlert new];
            alert.messageText=[NSString stringWithFormat:@"Import %zu new designs?",next.entries.size()-lib.entries.size()];
            NSMutableString* rows=[NSMutableString string];
            int count=0;
            for(auto& [k,d]:incoming.entries){
                if(count++==12){[rows appendString:@"…"];break;}
                [rows appendFormat:@"%@  ·  %@  ·  %zu steps\n",ns(d.name),ns(d.collection),d.steps.size()];
            }
            alert.informativeText=rows;
            [alert addButtonWithTitle:@"Import"];[alert addButtonWithTitle:@"Cancel"];
            if([alert runModal]!=NSAlertFirstButtonReturn)return;
            session->saveLibrary(std::move(next));b.status="Imported / existing designs kept";
        }else{
            std::set<std::string> exportKeys;
            if(item.tag!=3&&b.key.empty())throw std::runtime_error("Choose a design first");
            for(auto& [k,d]:lib.entries)
                if(item.tag==3||k==b.key||(item.tag==2&&d.collection==lib.entries.at(b.key).collection))exportKeys.insert(k);
            auto package=lib.subset(exportKeys);
            auto panel=[NSSavePanel savePanel];
            panel.title=@"Export designs with dependencies";
            panel.nameFieldStringValue=@"Designs.subwrecipes";
            if([panel runModal]!=NSModalResponseOK)return;
            auto path=Path(panel.URL.fileSystemRepresentation);
            if(std::filesystem::exists(path)&&std::filesystem::exists(session->libraryPath())&&
                std::filesystem::equivalent(path,session->libraryPath()))throw std::runtime_error("Choose a separate export file");
            write(path,package);
            b.status="Exported "+std::to_string(package.entries.size())+" designs";
        }
    }catch(const std::exception& e){b.status=e.what();}
    last=seconds();
}
- (void)editDesign:(NSInteger)mode{
    using namespace sw::files;
    auto& b=session->ui.bench;
    auto& d=b.draft;
    auto alert=[NSAlert new];
    alert.messageText=mode==0?@"Find a design":mode==1?@"Save a recipe":@"Fit and completion";
    NSArray* labels=mode==0?@[@"Search"]:mode==1?@[@"Name",@"Collection",@"Author",@"Description"]:
        @[@"Length (m)",@"Diameter (m)",@"Tolerance (0-2)",@"Tip goal (mm)"];
    auto& r=mode==3?b.cursor.tool:b.cursor.target;
    NSArray* values=mode==0?@[ns(b.filter)]:mode==1?@[ns(d.name),ns(d.collection),ns(d.author),ns(d.description)]:
        @[@(r.length).stringValue,@(r.diameter).stringValue,@(r.tolerance).stringValue,@(b.cursor.goal*1000).stringValue];
    auto view=[[NSView alloc] initWithFrame:NSMakeRect(0,0,422,36*labels.count)];
    NSMutableArray<NSTextField*>* fields=[NSMutableArray array];
    for(NSUInteger i=0;i<labels.count;i++){
        float y=float(labels.count-i-1)*36;
        auto label=[NSTextField labelWithString:labels[i]];
        label.frame=NSMakeRect(0,y,139,25);[view addSubview:label];
        auto field=[NSTextField textFieldWithString:values[i]];
        field.frame=NSMakeRect(140,y,280,26);[view addSubview:field];[fields addObject:field];
    }
    alert.accessoryView=view;
    [alert.window setInitialFirstResponder:fields[0]];
    [alert addButtonWithTitle:mode==1?@"Save variant":@"Apply"];
    if(mode==1&&!d.id.empty()&&!d.id.starts_with("field."))[alert addButtonWithTitle:@"Save revision"];
    [alert addButtonWithTitle:@"Cancel"];
    auto response=[alert runModal];
    last=seconds();
    if(response!=NSAlertFirstButtonReturn&&!(alert.buttons.count==3&&response==NSAlertSecondButtonReturn))return;
    try{
        if(mode==0){b.filter=str(fields[0].stringValue);b.list();return;}
        if(mode==2||mode==3){
            auto s=b.cursor;
            auto& role=mode==3?s.tool:s.target;
            role.length=fields[0].floatValue;role.diameter=fields[1].floatValue;
            role.tolerance=fields[2].floatValue;s.goal=fields[3].floatValue*.001f;
            Book::require(s.valid(1024));b.cursor=s;b.refresh(session->world);return;
        }
        Design saved=d;
        saved.name=str(fields[0].stringValue);saved.collection=str(fields[1].stringValue);
        if(saved.name.empty())throw std::runtime_error("Give the design a name");
        saved.author=str(fields[2].stringValue);saved.description=str(fields[3].stringValue,2048);
        saved.steps.push_back(b.cursor);
        if(!d.id.empty())saved.parent=d.key();
        if(response==NSAlertFirstButtonReturn){
            saved.id=str([NSUUID UUID].UUIDString);saved.revision=1;
        }else while(session->library.entries.contains(saved.key()))++saved.revision;
        auto next=session->library;
        next.entries.emplace(saved.key(),saved);
        next.validate();
        session->saveLibrary(std::move(next));
        b.filter.clear();b.key=saved.key();b.list();b.draft=saved;b.draft.steps.pop_back();b.status="Saved to personal library";
    }catch(const std::exception& e){b.status=e.what();}
}
- (void)workKey:(int)key shift:(bool)shift{
    using namespace sw::work;
    auto& ui=session->ui;
    auto& b=ui.bench;
    auto& w=session->world;
    auto& s=b.cursor;
    int d=shift?-1:1;
    if(key!=12&&key!=14&&key!=1)b.showResult=false;
    try{
        switch(key){
            case 35:ui.bench.open=false;return;
            case 126:case 125:b.browse(key==126?-1:1);break;
            case 33:case 30:b.select(w,shift,key==33?-1:1);break;
            case 3:[self editDesign:0];break;
            case 1:[self editDesign:1];break;
            case 8:[self editDesign:(shift?3:2)];break;
            case 37:b.edit(w,true);break;
            case 2:b.edit(w,false);break;
            case 40:b.learn(w,session->player);break;
            case 0:b.append(false);break;
            case 34:b.append(true);break;
            case 51:if(!b.draft.steps.empty()){s=b.draft.steps.back();b.draft.steps.pop_back();}break;
            case 45:case 46:b.placeholder(key==46,d);break;
            case 31:{
                s.op=Op((int(s.op)+d+int(Op::Guide))%int(Op::Guide));s.at={};s.angles={};
                if(s.op==Op::Scrape||s.op==Op::Grind){s.at=Y*.45f;s.angles.z=.29f;}
                if(s.op==Op::Bind)s.at=Y*.27f;
                if(s.op==Op::Weave)s.at=X*.32f;
                if(s.op==Op::String||s.op==Op::Weave){s.target={Item::Stick};s.tool={Item::Stick};b.a=b.b=0;}
                break;
            }
            case 15:s.angles.z+=d*sw::pi/24;break;
            case 17:s.angles.x+=d*sw::pi/24;break;
            case 16:s.angles.y+=d*sw::pi/24;break;
            case 123:case 124:s.at.z+=(key==123?-1:1)*(shift?.1f:.006f);break;
            case 24:case 27:
                if(s.op==Op::Weave){s.strands=std::clamp(s.strands+(key==24?1:-1),2,40);break;}
                s.effort=std::clamp(s.effort+(key==24?1:-1)*(shift?5.f:1.f),1.f,50.f);break;
            case 9:{
                auto& role=shift?s.tool:s.target;
                role.from=role.from<0?int(b.draft.steps.size())-1:-1;
                if(role.from>=0)(shift?b.b:b.a)=0;
                break;
            }
            case 38:s.side=1-s.side;break;
            case 12:b.motion=1+(b.motion%5);break;
            case 14:{
                auto obj=w.survival.inv.find(b.a);
                if(obj&&w.actions.useObject(w,obj,Motion(b.motion),nearest(*obj,s.grip))){[self closePanel];return;}
                b.status="Choose an object you can hold";break;
            }
            case 36:case 49:b.apply(w,session->player,shift);break;
            case 7:
                b.draft={};b.following=false;w.notebook.job={};b.cursor={};
                b.a=b.b=0;b.show(w);
                b.status="New draft / physical changes kept";break;
        }
        b.refresh(w);
    }catch(const std::exception& e){b.status=e.what();}
}
- (void)workClick:(NSEvent*)event{
    auto& b=session->ui.bench;
    auto p=[self panelPoint:event];
    bool shift=event.modifierFlags&NSEventModifierFlagShift;
    if(Interface::closeButton.contains(p)){[self closePanel];return;}
    if(p.x<380){
        int i=b.first()+int(floorf((p.y-190)/37));
        if(p.y<185)[self editDesign:0];
        else if(p.y>=586)[self workKey:p.x<250?37:2 shift:false];
        else if(i>=0&&i<int(b.visible.size())&&p.y<523){
            b.key=b.visible[i];if(event.clickCount>=2)[self workKey:37 shift:false];
        }
    }else if(p.x>897){
        if(p.y<228)[self workKey:31 shift:shift];
        else if(p.y<320)b.select(session->world,false,shift?-1:1);
        else if(p.y<400)b.select(session->world,true,shift?-1:1);
        else if(p.y<434)[self editDesign:(shift?3:2)];
        else if(p.y<454)[self workKey:9 shift:shift];
        else if(p.y<481)[self workKey:38 shift:false];
        else if(p.y<527)[self workKey:12 shift:false];
        else if(p.y<579)[self workKey:14 shift:false];
        else{auto menu=[NSApp.mainMenu itemWithTitle:@"Recipes"].submenu;[NSMenu popUpContextMenu:menu withEvent:event forView:self];}
    }else if(p.y>590)[self workKey:p.x<540?1:p.x<705?40:36 shift:false];
    else if(p.y>=b.y&&p.y<b.y+b.height)b.point(session->world,p,keys[5]||shift);
    b.refresh(session->world);
}
- (BOOL)validateMenuItem:(NSMenuItem*)item{
    if(item.action==@selector(switchPractice:)){
        bool active=item.tag==session->slots.mode;
        item.state=active?NSControlStateValueOn:NSControlStateValueOff;
        return !active;
    }
    if(item.action==@selector(restartPractice:))return session->slots.mode!=0;
    return YES;
}
- (void)prepareMenuAction{
    [self stopTour];
    [self setLocked:NO];
    keys.fill(false);
    resumeLock=false;
    session->ui.close();
    session->ui.hidden=false;
}
- (void)saveLandscape:(id)sender{
    [self prepareMenuAction];
    session->save();
    last=seconds();
}
- (void)loadLandscape:(id)sender{
    [self prepareMenuAction];
    session->restore();
    last=seconds();
}
- (void)fieldNotes:(id)sender{
    [self prepareMenuAction];
    [self openPanel:-1 notes:true];
}
- (void)switchPractice:(NSMenuItem*)item{
    int mode=int(item.tag);
    if(mode==session->slots.mode)return;
    [self prepareMenuAction];
    session->changeWorld(mode,session->slots.groups.at(mode).lastScene);
    [self updateTitle];
    last=seconds();
}
- (void)restartPractice:(id)sender{
    int mode=session->slots.mode;
    if(!mode)return;
    [self prepareMenuAction];
    NSAlert *alert=[NSAlert new];
    alert.messageText=@"Restart this practice?";
    alert.informativeText=@"Unsaved changes in this practice will be lost. Survival and saved landscapes stay intact.";
    [alert addButtonWithTitle:@"Restart"];
    [alert addButtonWithTitle:@"Cancel"];
    if([alert runModal]==NSAlertFirstButtonReturn){
        try{
            session->load(0,{},mode);
            session->slots.groups[mode]={};
            session->world.actions.flash(playModes[mode].hint,7.f);
        }catch(const std::exception& error){session->world.actions.flash(error.what());}
    }
    last=seconds();
}
- (void)setLocked:(BOOL)state{
    session->ui.locked=state;
    if(locked==state)return;
    locked=state;
    if(state){
        [NSCursor hide];
        CGAssociateMouseAndMouseCursorPosition(false);
    }else{
        CGAssociateMouseAndMouseCursorPosition(true);
        [NSCursor unhide];
        keys.fill(false);
        session->world.tool.tipping=false;
        session->world.actions.release();
        session->world.meadow.mower.powered=false;
    }
}
- (void)windowDidResignKey:(NSNotification*)n{
    resumeLock=false;[self setLocked:NO];keys.fill(false);
}
- (void)windowWillClose:(NSNotification*)n{[self setLocked:NO];[NSApp terminate:nil];}
- (void)stopTour{
    if(tour&&!session->options.liveTest){
        tour=false;
        session->player=beforeTour;
        session->walker={};
    }
}
- (V2)panelPoint:(NSEvent*)event{
    auto p=[self convertPoint:event.locationInWindow fromView:nil];
    auto s=self.bounds.size;
    return Interface::logical(V2{float(p.x),float(self.flipped?p.y:s.height-p.y)},V2{float(s.width),float(s.height)});
}
- (void)closePanel{
    session->ui.close();keys.fill(false);
    [self setLocked:resumeLock];
}
- (void)openPanel:(int)basket notes:(bool)notes{
    [self stopTour];
    resumeLock=locked;
    [self setLocked:NO];
    keys.fill(false);
    auto& ui=session->ui;
    ui.hidden=false;
    ui.show(session->world,basket);
    ui.open=!notes;ui.notes=notes;
}
- (void)pressPanel:(NSEvent*)event alternate:(bool)alternate{
    auto& ui=session->ui;
    if(ui.bench.open){if(!alternate)[self workClick:event];return;}
    if(ui.notes){
        if(ui.closeButton.contains([self panelPoint:event])||ui.craftButton.contains([self panelPoint:event]))[self closePanel];
        return;
    }
    ui.click(session->world,session->player,[self panelPoint:event],event.clickCount==2,alternate,
             event.modifierFlags&NSEventModifierFlagShift);
    if(!ui.open)[self closePanel];
}
- (void)mouseDown:(NSEvent*)event{
    if(session->options.liveTest)return;
    if(session->ui.open||session->ui.notes){[self pressPanel:event alternate:false];return;}
    if(!locked){[self stopTour];[self setLocked:YES];return;}
    auto& w=session->world;
    auto& eye=session->player;
    if(!w.housing.active&&!validItem(w.actions.held)&&!w.tool.equipped&&!w.meadow.mower.equipped){
        int basket=w.storage.target(w,eye);
        if(basket>=0){[self openPanel:basket notes:false];return;}
    }
    w.actions.use(w,eye);
}
- (void)mouseUp:(NSEvent*)event{
    if(locked&&!session->ui.open&&!session->ui.notes)
        session->world.actions.releaseUse(session->world,session->player);
}
- (void)rightMouseDown:(NSEvent*)event{
    if(session->options.liveTest)return;
    if(session->ui.open||session->ui.notes){[self pressPanel:event alternate:true];return;}
    if(!locked)return;
    auto& w=session->world;
    if(w.housing.active){w.actions.buildMode(w);return;}
    if(w.actions.drawingTool()){w.actions.release();return;}
    if(w.tool.equipped){
        w.tool.tipping=true;
        w.tool.fling=event.modifierFlags&NSEventModifierFlagShift;
    }
}
- (void)rightMouseUp:(NSEvent*)event{session->world.tool.tipping=false;}
- (void)mouseMoved:(NSEvent*)e{
    if(session->ui.open||session->ui.notes){session->ui.pointer=[self panelPoint:e];return;}
    if(!locked)return;
    session->player.yaw+=float(e.deltaX)*.0025f;
    session->player.pitch=std::clamp(session->player.pitch-float(e.deltaY)*.0025f,-1.54f,1.54f);
}
- (void)mouseDragged:(NSEvent*)e{
    auto& ui=session->ui;
    if(ui.bench.open){
        auto& b=ui.bench;
        b.point(session->world,[self panelPoint:e],keys[5]||(e.modifierFlags&NSEventModifierFlagShift));
        b.refresh(session->world);return;
    }
    if(ui.open&&ui.carried&&ui.basket<0&&ui.pointer.x>550.f){ui.rotate(float(e.deltaX)*.016f);return;}
    [self mouseMoved:e];
}
- (void)scrollWheel:(NSEvent*)e{
    auto& ui=session->ui;
    if(ui.bench.open){
        auto& b=ui.bench;
        if([self panelPoint:e].x<380)b.browse(e.scrollingDeltaY>0?-1:1);
        else b.zoom=std::clamp(b.zoom*expf(.02f*float(e.scrollingDeltaY)),.35f,6.f);
        b.refresh(session->world);return;
    }
    auto& h=session->world.housing;
    if(h.active&&h.freeBuild){h.reach=std::clamp(h.reach+.018f*float(e.scrollingDeltaY),.55f,3.2f);return;}
    if(ui.open&&ui.carried&&ui.basket<0)ui.rotate(float(e.scrollingDeltaY)*.031f);
}
- (void)rightMouseDragged:(NSEvent*)e{
    auto& b=session->ui.bench;
    if(b.open){b.orbit+=V3{float(e.deltaY),float(e.deltaX),0}*.013f;b.refresh(session->world);return;}
    [self mouseMoved:e];
}
- (void)keyDown:(NSEvent*)e{
    if(session->options.liveTest)return;
    auto& game=*session;
    auto& ui=game.ui;
    auto& w=game.world;
    auto& a=w.actions;
    auto& m=w.meadow.mower;
    auto& eye=game.player;
    int key=e.keyCode;
    bool shift=e.modifierFlags&NSEventModifierFlagShift;
    if(ui.bench.open){
        if(key==53||key==48){[self closePanel];return;}
        if(key==5)keys[5]=true;
        if(!e.isARepeat||key==15||key==16||key==17||key==123||key==124)[self workKey:key shift:shift];
        return;
    }
    if(e.isARepeat&&!ui.open)return;
    if(key==35){[self openWorkshop:nil];return;}
    if(!ui.open&&w.housing.freeBuild){
        if(key==4){w.housing.hinged=!w.housing.hinged;return;}
        if(key==16||key==17){w.housing.tilt+=(key==16?Z:X)*(shift?-sw::pi/24:sw::pi/24);return;}
    }
    if(ui.open||ui.notes){
        if(key==53||key==48||key==34||key==4){[self closePanel];return;}
        if(ui.notes)return;
        switch(key){
            case 123:case 0:ui.navigate(-1,0);break;
            case 124:case 2:ui.navigate(1,0);break;
            case 125:case 1:ui.navigate(0,1);break;
            case 126:case 13:ui.navigate(0,-1);break;
            case 12:if(!e.isARepeat)ui.toggleSide();break;
            case 33:case 30:if(!e.isARepeat)ui.cycleObject(w,key==33?-1:1);break;
            case 15:ui.rotate(shift?-.48f:.48f);break;
            case 51:ui.back();break;
            case 32:if(!e.isARepeat)ui.unlash(w);break;
            case 5:
                if(!e.isARepeat&&ui.carried&&ui.basket<0&&ui.lineage.empty()&&a.cast(w,eye,ui.selected(w)))
                    [self closePanel];
                break;
            case 7:if(!e.isARepeat)ui.discard(w,eye,shift);break;
            case 36:case 49:case 14:
                if(!e.isARepeat)ui.primary(w,shift);
                if(!ui.open)[self closePanel];
                break;
        }
        return;
    }
    if(key==53){
        if(w.housing.active)w.housing.toggle();
        else [self setLocked:NO];
        return;
    }
    if(key==17){
        if(tour)[self stopTour];
        else{
            if(w.housing.active)w.housing.toggle();
            [self setLocked:NO];beforeTour=eye;elapsed=0;tour=true;
        }
        return;
    }
    if(key==48||key==34||key==4){[self openPanel:-1 notes:key==4];return;}
    if(key==38){ui.hidden=!ui.hidden;return;}
    if(key==37){game.renderer.look=(game.renderer.look+1)%4;return;}
    if(key==9){game.renderer.inspect=(game.renderer.inspect+1)%4;return;}
    if(key==40){game.changeAA();last=seconds();return;}
    [self stopTour];
    if(key==26||key==28||key==25||key==101){
        a.release();keys.fill(false);
        if(key==101)game.restore();
        else game.switchTo(key==26?0:key==28?1:2);
        ui.locked=locked;
        last=seconds();
        return;
    }
    if(key==96){game.save();return;}
    if(key<256)keys[key]=true;
    switch(key){
        case 18:case 19:case 20:case 21:case 23:a.equip(w,belt[key==23?4:key-18]);break;
        case 14:{
            if(w.housing.active)break;
            if(shift){a.recoverChip(w,eye);break;}
            int id=w.storage.target(w,eye);
            if(id>=0)[self openPanel:id notes:false];
            else a.interact(w,eye);
            break;
        }
        case 11:a.buildMode(w);w.housing.freeBuild=w.housing.active;break;
        case 12:if(w.housing.active)w.housing.cycle();break;
        case 15:if(w.housing.active)w.housing.rotate();break;
        case 7:
            if(w.housing.active)a.build(w,eye,true);
            else if(w.survival.inv.hauled())a.setDown(w,eye);
            else if(w.storage.target(w,eye)>=0){
                if(w.storage.dismantle(w,eye,w.survival.inv))a.sound(Cue::Knock);
                a.flash(w.storage.feedback);
            }
            break;
        case 8:
            if(!w.housing.active){
                [self openWorkshop:nil];
                ui.bench.guide(w,"basket");
            }
            break;
        case 49:
            if(m.equipped)m.powered=!m.powered;
            else game.walker.jump(w);
            break;
        case 3:
            if(game.options.tools){
                bool equip=!w.tool.equipped;
                if(a.equip(w,Item::Count)){w.tool.equipped=equip;w.tool.primitive=false;}
            }else a.equip(w,Item::Spade);
            break;
        case 46:case 5:
            if(key==5&&!game.options.tools&&!w.housing.active){
                a.cast(w,eye,w.survival.inv.find(validItem(a.held)?a.held:Item::Stone));
                break;
            }
            if(game.options.tools||playModes[game.slots.mode].poweredTrial){
                bool equip=!m.equipped||key==5;
                if(a.equip(w,Item::Count)){
                    m.equipped=equip;m.primed=m.powered=false;
                    if(key==5){eye=w.grassCamera(0);game.walker={};}
                }
            }else a.flash("Powered equipment is available in the tools sandbox");
            break;
        case 33:m.clearance=std::max(.045f,m.clearance-.025f);break;
        case 30:m.clearance=std::min(.237f,m.clearance+.025f);break;
    }
}
- (void)keyUp:(NSEvent*)e{if(e.keyCode<256)keys[e.keyCode]=false;}
- (void)mtkView:(MTKView*)view drawableSizeWillChange:(CGSize)size{}
- (void)drawInMTKView:(MTKView*)view{
    @autoreleasepool {
        auto& game=*session;
        double begin=seconds(),interval=last?begin-last:0;
        last=begin;
        float dt=std::min(.05,interval);
        elapsed+=dt;
        game.time+=dt;
        auto& eye=game.player;
        auto& world=game.world;
        const auto& opt=game.options;
        auto& ui=game.ui;
        if(tour){
            float t=opt.liveTest?frames/float(opt.liveTest):.5f-.5f*cosf(elapsed*.32);
            if(opt.liveTest)eye=game.animate(t,1.f/opt.fps);
            else{eye=world.camera(t);world.step(eye,dt);}
        }else if(!ui.open&&!ui.notes){
            eye.yaw+=1.7f*dt*(keys[124]-keys[123]);
            eye.pitch=std::clamp(eye.pitch+1.5f*dt*(keys[126]-keys[125]),-1.54f,1.54f);
            V2 move{float(keys[2]-keys[0]),float(keys[13]-keys[1])};
            game.walker.advance(world,eye,move,NSEvent.modifierFlags&NSEventModifierFlagShift,
                NSEvent.modifierFlags&NSEventModifierFlagControl,dt);
            world.step(eye,dt);
        }else{
            game.time-=dt;
            world.actions.notice=std::max(0.f,world.actions.notice-dt);
            world.step(eye,0);
        }
        auto drawable=view.currentDrawable;
        if(!drawable)return;
        ui.locked=locked||opt.liveTest;
        auto cmd=game.renderer.render(world,eye,game.time,drawable.texture,tour&&!opt.hud?nullptr:&ui);
        [cmd presentDrawable:drawable];
        [cmd commit];
        double cpu=(seconds()-begin)*1000;
        if(opt.liveTest){
            if(previous){
                [previous waitUntilCompleted];
                if(previous.error){NSLog(@"%@",previous.error);std::exit(2);}
                if(frames>30){
                    game.times.wall.push_back(interval*1000);
                    game.times.cpu.push_back(previousCPU);
                    game.times.gpu.push_back((previous.GPUEndTime-previous.GPUStartTime)*1000);
                }
            }
            previous=cmd;
            previousCPU=cpu;
        }
        frames++;
        if(opt.liveTest&&frames>opt.liveTest){
            [cmd waitUntilCompleted];
            game.stats();
            [self.window close];
        }
    }
}
@end

static void play(Session& game){
    NSApplication* app=NSApplication.sharedApplication;
    [app setActivationPolicy:NSApplicationActivationPolicyRegular];
    NSMenu* bar=[NSMenu new];
    NSMenuItem* root=[NSMenuItem new];
    [bar addItem:root];
    NSMenu* menu=[NSMenu new];
    [menu addItemWithTitle:@"Quit Subw" action:@selector(terminate:) keyEquivalent:@"q"];
    root.submenu=menu;
    auto view=[[IslandView alloc] initWithGame:&game];
    [view installMenus:bar];
    app.mainMenu=bar;
    auto window=[[NSWindow alloc] initWithContentRect:view.frame
                    styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable|NSWindowStyleMaskMiniaturizable|NSWindowStyleMaskResizable
                    backing:NSBackingStoreBuffered defer:NO];
    window.releasedWhenClosed=NO;
    window.contentView=view;
    [view updateTitle];
    window.contentAspectRatio=view.frame.size;
    window.delegate=view;
    window.acceptsMouseMovedEvents=YES;
    [window center];
    [window makeFirstResponder:view];
    [window makeKeyAndOrderFront:nil];
    if(!game.options.liveTest)[app activate];
    [app run];
    view.paused=YES;
    view.delegate=nil;
}
int main(int argc,char** argv){
    @autoreleasepool {
        try {
            Options opt(argc,argv);
            if([NSBundle.mainBundle.bundleIdentifier isEqualToString:@"game.subw.prototype"]&&opt.saveRoot=="Saves"){
                NSURL *support=[NSFileManager.defaultManager URLsForDirectory:NSApplicationSupportDirectory
                    inDomains:NSUserDomainMask].firstObject;
                if(support)opt.saveRoot=std::filesystem::path(support.fileSystemRepresentation)/"Subw"/"Saves";
            }
            Session game(opt);
            if(opt.window())play(game);else game.capture();
            return 0;
        }catch(const std::exception& e){fprintf(stderr,"%s\n",e.what());return 1;}
    }
}
