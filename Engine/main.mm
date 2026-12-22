#include "Session.hpp"
using namespace sw;

static bool bundledGame(){
    return [NSBundle.mainBundle.bundleIdentifier isEqualToString:@"game.hewn.prototype"];
}

@interface IslandView: MTKView <MTKViewDelegate,NSWindowDelegate,NSMenuItemValidation,NSMenuDelegate>
- (instancetype)initWithGame:(Session*)game;
- (void)installMenus:(NSMenu*)bar;
- (void)updateTitle;
- (void)updateRefresh;
@end

@implementation IslandView {
    Session* session;
    std::array<bool,256> keys;
    bool locked,tour,resumeLock;
    double last,elapsed;
    Eye beforeTour;
    int frames;
    std::string tooltip;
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
        self.autoresizingMask=NSViewWidthSizable|NSViewHeightSizable;
        self.autoResizeDrawable=opt.nativeWindow();
        if(!opt.nativeWindow())self.drawableSize=CGSizeMake(opt.width,opt.height);
        [self updateRefresh];
        self.delegate=self;
        tour=opt.loop||opt.liveTest;
        beforeTour=game->player;
        keys.fill(false);
    }
    return self;
}
- (BOOL)acceptsFirstResponder{return YES;}
- (void)updateRefresh{
    NSScreen* screen=self.window.screen ?: NSScreen.mainScreen;
    NSInteger maximum=screen.maximumFramesPerSecond;
    NSInteger target=session->options.liveTest?session->options.fps:120;
    self.preferredFramesPerSecond=std::min(maximum>0?maximum:NSInteger(60),target);
}
- (void)windowDidChangeScreen:(NSNotification*)n{[self updateRefresh];}
- (void)updateTitle{
    if(session->options.tools){
        self.window.title=@"Hewn   ·   Tools sandbox   /   G mower   /   F shovel";
        return;
    }
    if(session->world.terrain){
        self.window.title=[NSString stringWithFormat:@"Hewn   ·   Valley %llu   /   I inventory   /   B build   /   Game menu for worlds",session->options.worldSeed];
        return;
    }
    const auto& mode=playModes[session->slots.mode];
    self.window.title=[NSString stringWithFormat:@"Hewn   ·   %s   /   %s",mode.title,mode.hint];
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
    auto submenu=[](NSMenu* parent,NSString* title){
        auto item=[parent addItemWithTitle:title action:nil keyEquivalent:@""];
        item.submenu=[[NSMenu alloc] initWithTitle:title];
        return item.submenu;
    };
    auto view=menu(@"View");
    view.delegate=self;
    [view addItemWithTitle:@"Display" action:nil keyEquivalent:@""];
    [view addItem:NSMenuItem.separatorItem];
    command(view,@"Larger Interface",@selector(zoomInterface:),@"=").tag=5;
    command(view,@"Smaller Interface",@selector(zoomInterface:),@"-").tag=-5;
    command(view,@"Default Interface Size",@selector(zoomInterface:),@"0").tag=0;
    [view addItem:NSMenuItem.separatorItem];
    auto resolution=submenu(view,@"World Resolution");
    for(int value:DisplaySettings::renderScales){
        NSString* label=value==100?@"Native (100%)":[NSString stringWithFormat:@"%d%%",value];
        command(resolution,label,@selector(renderScale:),@"").tag=value;
    }
    auto aa=submenu(view,@"Anti-Aliasing");
    for(int i=0;i<int(std::size(aaNames));i++)
        command(aa,[NSString stringWithUTF8String:aaNames[i]],@selector(setAA:),@"").tag=i;
    command(view,@"White Contact Estimates",@selector(toggleEstimate:),@"");
    command(view,@"Reset Display Settings",@selector(resetDisplay:),@"");
    [view addItem:NSMenuItem.separatorItem];
    auto full=command(view,@"Enter Full Screen",@selector(fullScreen:),@"f");
    full.keyEquivalentModifierMask=NSEventModifierFlagCommand|NSEventModifierFlagControl;
    auto library=menu(@"Recipes");
    command(library,@"Inventory",@selector(openInventory:),@"i");
    command(library,@"Recipes and Workshop",@selector(openWorkshop:),@"p");
    command(library,@"Import…",@selector(shareDesign:),@"").tag=0;
    command(library,@"Export Selected…",@selector(shareDesign:),@"").tag=1;
    command(library,@"Export Collection…",@selector(shareDesign:),@"").tag=2;
    command(library,@"Export Entire Library…",@selector(shareDesign:),@"").tag=3;
    auto game=menu(@"Game");
    if(!session->options.study&&!session->options.tools){
        command(game,@"New Valley…",@selector(newValley:),@"n");
        command(game,@"Continue Last Saved Valley",@selector(continueValley:),@"");
        command(game,@"Open Valley…",@selector(openValley:),@"");
        command(game,@"Return to Valley",@selector(selectLandscape:),@"").tag=3;
        [game addItem:NSMenuItem.separatorItem];
        command(game,@"Sea Arch",@selector(selectLandscape:),@"").tag=0;
        command(game,@"Amber River",@selector(selectLandscape:),@"").tag=1;
        command(game,@"Twilight Tarn",@selector(selectLandscape:),@"").tag=2;
        [game addItem:NSMenuItem.separatorItem];
    }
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
- (void)menuNeedsUpdate:(NSMenu*)menu{
    auto size=session->renderer.frame.size;
    if(!size.width)return;
    [menu itemAtIndex:0].title=[NSString stringWithFormat:@"Display  %d × %d   ·   Interface  %d%%",
            size.width,size.height,session->options.display.zoom];
}
- (void)fullScreen:(id)sender{[self.window toggleFullScreen:sender];}
- (void)applyView:(DisplaySettings)settings aa:(int)aa{
    auto& o=session->options;
    bool relayout=settings.zoom!=o.display.zoom;
    if(!session->updateView(aa,settings))return;
    if(!o.liveTest&&bundledGame()){
        NSUserDefaults* defaults=NSUserDefaults.standardUserDefaults;
        [defaults setInteger:settings.zoom forKey:@"InterfaceSize"];
        [defaults setInteger:settings.renderScale forKey:@"WorldResolution"];
        [defaults setInteger:aa forKey:@"AntiAliasing"];
    }
    if(relayout)[self refreshPointer];
    session->world.actions.flash("World "+std::to_string(settings.renderScale)+"%    /    "+
        aaNames[aa]+"    /    Interface "+std::to_string(settings.zoom)+"%");
    last=seconds();
}
- (void)adjustZoom:(int)step{
    auto settings=session->options.display;
    settings.zoom=step?std::clamp(settings.zoom+step,DisplaySettings::minZoom,DisplaySettings::maxZoom)
                          :DisplaySettings::defaultZoom;
    if(settings.zoom!=session->options.display.zoom)[self applyView:settings aa:session->options.aa];
}
- (void)zoomInterface:(NSMenuItem*)item{[self adjustZoom:int(item.tag)];}
- (BOOL)performKeyEquivalent:(NSEvent*)e{
    // Also support Command-Plus on shifted and keypad layouts.
    auto flags=e.modifierFlags&(NSEventModifierFlagCommand|NSEventModifierFlagControl|NSEventModifierFlagOption);
    if(e.type==NSEventTypeKeyDown&&flags==NSEventModifierFlagCommand&&[e.characters isEqualToString:@"+"]){
        [self adjustZoom:5];
        return YES;
    }
    return [super performKeyEquivalent:e];
}
- (void)renderScale:(NSMenuItem*)item{
    auto settings=session->options.display;
    settings.renderScale=int(item.tag);
    [self applyView:settings aa:session->options.aa];
}
- (void)setAA:(NSMenuItem*)item{[self applyView:session->options.display aa:int(item.tag)];}
- (void)toggleEstimate:(id)sender{
    auto& w=session->world;
    w.actions.estimates=!w.actions.estimates;
    if(session->ui.working())session->ui.bench.refresh(w);
}
- (void)resetDisplay:(id)sender{[self applyView:DisplaySettings{} aa:Renderer::MSAA];}
- (void)openInventory:(id)sender{
    if(!session->ui.open)[self openPanel:-1 notes:false];
    session->ui.inventory(session->world);
}
- (void)openWorkshop:(id)sender{
    auto& ui=session->ui;
    auto& w=session->world;
    if(!ui.open)[self openPanel:-1 notes:false];
    if(w.notebook.job.active()||ui.bench.showResult||!ui.bench.draft.steps.empty())ui.workView(w);
    else ui.library(w);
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
            panel.nameFieldStringValue=@"Designs.hewnrecipes";
            if([panel runModal]!=NSModalResponseOK)return;
            auto path=Path(panel.URL.fileSystemRepresentation);
            auto library=session->options.forReading(session->libraryPath());
            if(std::filesystem::exists(path)&&std::filesystem::exists(library)&&
                std::filesystem::equivalent(path,library))throw std::runtime_error("Choose a separate export file");
            write(path,package);
            b.status="Exported "+std::to_string(package.entries.size())+" designs";
        }
    }catch(const std::exception& e){b.status=e.what();session->world.actions.flash(b.status);}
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
        Design saved=b.proposal();
        saved.name=str(fields[0].stringValue);saved.collection=str(fields[1].stringValue);
        if(saved.name.empty())throw std::runtime_error("Give the design a name");
        saved.author=str(fields[2].stringValue);saved.description=str(fields[3].stringValue,2048);
        if(!d.id.empty())saved.parent=d.key();
        if(response==NSAlertFirstButtonReturn){
            saved.id=str([NSUUID UUID].UUIDString);saved.revision=1;
        }else while(session->library.entries.contains(saved.key()))++saved.revision;
        auto next=session->library;
        next.entries.emplace(saved.key(),saved);
        next.validate();
        session->saveLibrary(std::move(next));
        b.filter.clear();b.key=saved.key();b.list();b.draft=saved;b.cursor=saved.steps.back();b.draft.steps.pop_back();b.recorded=false;b.refresh(session->world);b.status="Saved to personal library";
    }catch(const std::exception& e){b.status=e.what();}
}
- (void)workKey:(int)key shift:(bool)shift{
    using namespace sw::work;
    auto& ui=session->ui;
    auto& b=ui.bench;
    auto& w=session->world;
    auto& s=b.cursor;
    int d=shift?-1:1;
    try{
        if(key==35){ui.inventory(w);return;}
        if(key==126||key==125){ui.library(w);b.browse(key==126?-1:1);return;}
        if(key==3){ui.library(w);[self editDesign:0];return;}
        if(key==37||key==2||(ui.catalog&&key==36)){ui.follow(w,key!=2);return;}
        if(key==7){ui.newWork(w);return;}
        if(ui.catalog)ui.workView(w);
        switch(key){
            case 38:case 40:b.select(w,shift,key==38?-1:1);break;
            case 1:
                if(b.showResult){b.learn(w,session->player);b.refresh(w);if(b.showResult)return;}
                [self editDesign:1];return;
            case 8:[self editDesign:(shift?3:2)];return;
            case 32:b.learn(w,session->player);break;
            case 0:case 34:if(!b.following)b.append(key==34);break;
            case 51:ui.undo(w);break;
            case 45:case 46:if(!b.following&&!b.grouped()){b.showResult=false;b.placeholder(key==46,d);}break;
            case 31:b.operation(w,Op((int(s.op)+d+int(Op::Guide))%int(Op::Guide)));ui.usingTool=false;break;
            case 15:case 17:case 16:ui.adjust(key==15?3:key==17?1:2,d);break;
            case 123:case 124:s.at.z+=(key==123?-1:1)*(shift?.1f:.006f);break;
            case 24:case 27:ui.adjust(0,(key==24?1:-1)*(shift&&s.op!=Op::Weave?5:1));break;
            case 9:ui.link(shift);break;
            case 6:s.side=1-s.side;break;
            case 12:b.motion=1+(b.motion%5);break;
            case 14:{
                auto obj=w.survival.inv.find(b.a);
                if(obj&&w.actions.useObject(w,obj,Motion(b.motion),nearest(*obj,s.grip))){[self closePanel];return;}
                b.status="Choose an object you can hold";break;
            }
            case 36:case 49:ui.apply(w,session->player,shift);return;
        }
        b.refresh(w);
    }catch(const std::exception& e){b.status=e.what();}
}
- (BOOL)validateMenuItem:(NSMenuItem*)item{
    auto& opt=session->options;
    if(item.action==@selector(renderScale:)||item.action==@selector(setAA:)){
        int active=item.action==@selector(renderScale:)?opt.display.renderScale:opt.aa;
        item.state=item.tag==active?NSControlStateValueOn:NSControlStateValueOff;
        return YES;
    }
    if(item.action==@selector(toggleEstimate:)){item.state=session->world.actions.estimates?NSControlStateValueOn:NSControlStateValueOff;return YES;}
    if(item.action==@selector(zoomInterface:)){
        if(item.tag==0)return opt.display.zoom!=DisplaySettings::defaultZoom;
        return item.tag>0?opt.display.zoom<DisplaySettings::maxZoom:opt.display.zoom>DisplaySettings::minZoom;
    }
    if(item.action==@selector(fullScreen:)){
        item.title=self.window.styleMask&NSWindowStyleMaskFullScreen?@"Exit Full Screen":@"Enter Full Screen";
        return YES;
    }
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
- (void)selectLandscape:(NSMenuItem*)item{
    [self prepareMenuAction];
    session->changeWorld(0,int(item.tag));
    [self updateTitle];last=seconds();
}
- (void)newValley:(id)sender{
    [self prepareMenuAction];
    NSAlert* alert=[NSAlert new];
    alert.messageText=@"Where will you start?";
    alert.informativeText=@"Leave the seed blank to explore somewhere new. Your current valley will be saved separately.";
    NSTextField* input=[[NSTextField alloc] initWithFrame:NSMakeRect(0,0,270,24)];
    input.placeholderString=@"Optional seed (decimal digits)";
    alert.accessoryView=input;
    [alert addButtonWithTitle:@"Start with empty hands"];
    [alert addButtonWithTitle:@"Cancel"];
    [alert.window setInitialFirstResponder:input];
    if([alert runModal]==NSAlertFirstButtonReturn){
        try{
            std::string seed=input.stringValue.UTF8String;
            session->valley(seed.empty()?Options::randomSeed():Options::parseSeed(seed));
        }catch(const std::exception& e){session->world.actions.flash(e.what());}
    }
    [self updateTitle];last=seconds();
}
- (void)continueValley:(id)sender{
    [self prepareMenuAction];
    try{session->valley(0,session->latest());}
    catch(const std::exception& e){session->world.actions.flash(e.what());}
    [self updateTitle];last=seconds();
}
- (void)openValley:(id)sender{
    [self prepareMenuAction];
    NSOpenPanel* panel=[NSOpenPanel openPanel];
    panel.directoryURL=[NSURL fileURLWithPath:[NSString stringWithUTF8String:session->worlds().c_str()]];
    panel.allowsMultipleSelection=NO;
    if([panel runModal]==NSModalResponseOK){
        try{session->valley(0,panel.URL.fileSystemRepresentation);}
        catch(const std::exception& e){session->world.actions.flash(e.what());}
    }
    [self updateTitle];last=seconds();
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
    session->ui.cancel();resumeLock=false;[self setLocked:NO];keys.fill(false);
}
- (void)windowWillClose:(NSNotification*)n{[self setLocked:NO];[NSApp terminate:nil];}
- (void)stopTour{
    if(tour&&!session->options.liveTest){
        tour=false;
        session->player=beforeTour;
        session->walker={};
    }
}
- (V2)pointInInterface:(NSPoint)location{
    auto p=[self convertPoint:location fromView:nil];
    auto s=self.bounds.size;
    if(s.width<=0||s.height<=0)return V2{-1,-1};
    return session->renderer.hud.viewport.fromView(
        {float(p.x),float(self.flipped?p.y:s.height-p.y)},{float(s.width),float(s.height)});
}
- (V2)panelPoint:(NSEvent*)event{return [self pointInInterface:event.locationInWindow];}
- (void)refreshPointer{
    // A drag started under the old layout could now be over a different
    // slot. Leave the object in place and refresh hover at the real cursor.
    session->ui.cancel();
    if(!locked)session->ui.pointer=[self pointInInterface:self.window.mouseLocationOutsideOfEventStream];
}
- (void)closePanel{
    session->ui.close();keys.fill(false);
    [self setLocked:resumeLock||session->world.housing.active];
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
    [self refreshPointer];
}
- (void)pressPanel:(NSEvent*)event alternate:(bool)alternate{
    auto& ui=session->ui;
    auto p=[self panelPoint:event];
    if(ui.notes){
        if(ui.closeButton.contains(p)||ui.craftButton.contains(p))[self closePanel];
        return;
    }
    bool shift=event.modifierFlags&NSEventModifierFlagShift;
    try{
        auto action=ui.press(session->world,session->player,p,event.clickCount==2,alternate,shift,keys[5]||shift);
        switch(action){
            case PanelAction::Rename:{
                auto obj=ui.selected(session->world);
                if(!obj)break;
                auto alert=[NSAlert new];
                alert.messageText=@"Name this piece";
                auto field=[[NSTextField alloc] initWithFrame:NSMakeRect(0,0,270,26)];
                field.stringValue=[NSString stringWithUTF8String:obj->name.c_str()];
                alert.accessoryView=field;
                [alert.window setInitialFirstResponder:field];
                [alert addButtonWithTitle:@"Save"];[alert addButtonWithTitle:@"Cancel"];
                if([alert runModal]==NSAlertFirstButtonReturn){
                    auto changed=std::make_shared<Artifact>(*obj);
                    changed->name=field.stringValue.UTF8String;
                    if(changed->name.size()<=96)session->world.survival.inv.updateTool(obj,changed);
                    else session->world.actions.flash("Choose a shorter name");
                }
                break;
            }
            case PanelAction::Search:[self editDesign:0];break;
            case PanelAction::Save:[self editDesign:1];break;
            case PanelAction::Size:[self editDesign:2];break;
            case PanelAction::ToolSize:[self editDesign:3];break;
            case PanelAction::Share:{
                auto menu=[NSApp.mainMenu itemWithTitle:@"Recipes"].submenu;
                [NSMenu popUpContextMenu:menu withEvent:event forView:self];break;
            }
            default:break;
        }
    }catch(const std::exception& error){session->world.actions.flash(error.what());}
    if(!ui.open)[self closePanel];
}
- (void)mouseDown:(NSEvent*)event{
    if(session->options.liveTest)return;
    if(session->ui.open||session->ui.notes){[self pressPanel:event alternate:false];return;}
    if(!locked&&session->world.body.inspect&&session->world.body.practice&&
       (event.modifierFlags&NSEventModifierFlagShift)){
        auto& w=session->world;
        auto& body=w.body;
        auto& view=session->renderer.hud.viewport;
        auto p=([self panelPoint:event]-Viewport::center)*(2*view.scale/view.pixels.y);
        auto camera=body.camera();
        auto ray=camera.forward()+(p.x*camera.right()-p.y*camera.top())*tanf(camera.fov*sw::pi/360);
        V3 target=camera.p+ray*simd_dot(body.pose[anatomy::Hips].origin-camera.p,camera.forward());
        if(w.actions.bow.incoming(w,target,ray))w.actions.sound(Cue::Twang);
        else w.actions.flash("Need a bow and an arrow");
        return;
    }
    if(!locked){
        auto p=[self panelPoint:event];
        if(!session->ui.hidden&&!tour&&!session->world.body.inspect){
            if(Interface::kitEntry.contains(p)){[self openInventory:nil];return;}
            if(Interface::workEntry.contains(p)){[self openWorkshop:nil];return;}
        }
        [self stopTour];[self setLocked:YES];return;
    }
    auto& w=session->world;
    auto& eye=session->player;
    if(!w.housing.active&&!validItem(w.actions.held)&&!w.tool.equipped&&!w.meadow.mower.equipped){
        int basket=w.storage.target(w,eye);
        if(basket>=0){[self openPanel:basket notes:false];return;}
    }
    w.actions.use(w,eye);
}
- (void)mouseUp:(NSEvent*)event{
    auto& ui=session->ui;
    if(ui.open){
        ui.release(session->world,session->player,[self panelPoint:event],event.clickCount==2,
                   event.modifierFlags&NSEventModifierFlagShift);
        if(!ui.open)[self closePanel];
        return;
    }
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
    if(w.actions.striking()){[self openInventory:nil];return;}
    if(!validItem(w.actions.held)&&!w.tool.equipped&&!w.meadow.mower.equipped){
        [self openInventory:nil];return;
    }
    if(w.tool.equipped){
        w.tool.tipping=true;
        w.tool.fling=event.modifierFlags&NSEventModifierFlagShift;
    }
}
- (void)rightMouseUp:(NSEvent*)event{session->ui.cancel();session->world.tool.tipping=false;}
- (void)mouseMoved:(NSEvent*)e{
    if(!locked){session->ui.pointer=[self panelPoint:e];return;}
    auto& body=session->world.body;
    if(body.inspect){
        body.orbit=remainderf(body.orbit+float(e.deltaX)*.006f,tau);
        return;
    }
    session->player.yaw+=float(e.deltaX)*.0025f;
    session->player.pitch=std::clamp(session->player.pitch-float(e.deltaY)*.0025f,-1.54f,1.54f);
}
- (void)mouseDragged:(NSEvent*)e{
    auto& ui=session->ui;
    if(!ui.open){[self mouseMoved:e];return;}
    auto p=[self panelPoint:e];
    ui.move(session->world,p,p-ui.pointer,keys[5]||(e.modifierFlags&NSEventModifierFlagShift));
}
- (void)scrollWheel:(NSEvent*)e{
    auto& ui=session->ui;
    if(ui.open){ui.scroll(session->world,[self panelPoint:e],float(e.scrollingDeltaY));return;}
    auto& w=session->world;
    if(w.body.inspect){
        w.body.zoom=std::clamp(w.body.zoom-float(e.scrollingDeltaY)*.008f,.30f,1.4f);
        return;
    }
    if(locked&&w.actions.striking()&&!w.housing.active){
        if(e.phase==NSEventPhaseBegan||(!e.hasPreciseScrollingDeltas&&e.scrollingDeltaY!=0))w.actions.turnFace(w,e.scrollingDeltaY>0?1:-1);
        return;
    }
    auto& h=session->world.housing;
    if(h.active&&h.freeBuild)h.reach=std::clamp(h.reach+((e.modifierFlags&NSEventModifierFlagShift)?.003f:.018f)*float(e.scrollingDeltaY),.55f,3.2f);
}
- (void)rightMouseDragged:(NSEvent*)e{[self mouseDragged:e];}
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
        if(w.housing.expanded){
            auto& h=w.housing;
            if(key==3){h.nextFit();return;}
            if(key==4){h.fit=Housing::Join;h.hinged=!h.hinged;return;}
            if(key==15||key==16||key==17){
                h.tilt+=(key==15?Y:key==16?Z:X)*(shift?sw::pi/180:sw::pi/12);
                return;
            }
        }
        if(key==4){w.housing.hinged=!w.housing.hinged;return;}
        if(key==16||key==17){w.housing.tilt+=(key==16?Z:X)*(shift?-sw::pi/24:sw::pi/24);return;}
    }
    if(ui.open||ui.notes){
        if(key==53||key==48||key==34||key==4){[self closePanel];return;}
        if(ui.notes)return;
        switch(key){
            case 123:case 0:ui.navigate(w,-1,0);break;
            case 124:case 2:ui.navigate(w,1,0);break;
            case 125:case 1:ui.navigate(w,0,1);break;
            case 126:case 13:ui.navigate(w,0,-1);break;
            case 12:if(!e.isARepeat){if(ui.storing())ui.toggleSide(w);else ui.library(w);}break;
            case 38:case 40:if(!e.isARepeat)ui.cycleObject(w,key==38?-1:1);break;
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
    if(key==32){ui.hidden=!ui.hidden;return;}
    if(key==37){game.renderer.look=(game.renderer.look+1)%4;return;}
    if(key==9){game.renderer.inspect=(game.renderer.inspect+1)%4;return;}
    if(key==31){[self applyView:game.options.display aa:(game.options.aa+1)%int(std::size(aaNames))];return;}
    [self stopTour];
    if(key==26||key==28||key==25||key==101){
        a.release();keys.fill(false);
        if(key==101)game.restore();
        else game.switchTo(key==26?0:key==28?1:2);
        [self updateTitle];
        ui.locked=locked;
        last=seconds();
        return;
    }
    if(key==96){game.save();return;}
    auto& human=w.body;
    if(human.active&&!w.housing.active){
        if(key==12){human.inspect=!human.inspect;return;}
        if(key==46){
            bool same=human.inspect&&human.inside&&human.vascular==shift;
            human.inside=!same;
            human.vascular=shift&&!same;
            human.inspect=true;return;
        }
        if(human.practice&&key==15){
            if(shift){[self restartPractice:nil];return;}
            if(a.bow.incoming(w))a.sound(Cue::Twang);
            else a.flash(a.bow.drawing?"Lower the bow first":"Need a bow and an arrow");
            return;
        }
        if((human.practice||human.inspect)&&(key==38||key==40)){
            int count=anatomy::targetCount;
            human.target=(human.target+(key==38?-1:1)+count)%count;
            return;
        }
    }
    if(w.arm.active&&!w.housing.active&&(key==15||key==38||key==40)){
        if(shift&&key==15){[self restartPractice:nil];return;}
        if(key==15){
            if(w.arm.inspecting||w.arm.turn>0)a.flash("Q   Return the arm to rest first");
            else if(a.striking())a.flash("Equip the bow to try a shot");
            else if(a.bow.incoming(w))a.sound(Cue::Twang);
            else a.flash(a.bow.drawing||w.arm.reach>0?"Lower the bow first":"Need a bow and an arrow");
        }else w.arm.lane=(w.arm.lane+(key==38?-1:1)+Forearm::laneCount)%Forearm::laneCount;
        return;
    }
    if(key<256)keys[key]=true;
    switch(key){
        case 18:case 19:case 20:case 21:case 23:ui.quickUse(w,key==23?4:key-18);break;
        case 14:{
            if(w.housing.active)break;
            if(shift){a.recoverChip(w,eye);break;}
            int id=w.storage.target(w,eye);
            if(id>=0)[self openPanel:id notes:false];
            else a.interact(w,eye);
            break;
        }
        case 11:w.body.inspect=false;a.buildMode(w);w.housing.freeBuild=w.housing.active&&!shift;break;
        case 45:
            if(ui.survival){
                if(shift)ui.homeHints=!ui.homeHints;
                else if(w.housing.survey)w.housing.toggle();
                else{
                    ui.homeHints=true;
                    w.home.work(w,eye);
                    if(w.housing.survey)[self setLocked:YES];
                }
            }
            break;
        case 12:
            if(w.housing.active)w.housing.cycle();
            else if(w.arm.active&&!a.bow.drawing&&!a.striking())w.arm.inspecting=!w.arm.inspecting;
            break;
        case 15:if(w.housing.active)w.housing.rotate();break;
        case 7:
            if(w.housing.active)a.build(w,eye,true);
            else if(w.survival.inv.hauled())a.setDown(w,eye);
            else if(w.home.aimed(w,eye))w.home.packUp(w,eye);
            else if(w.storage.target(w,eye)>=0){
                if(w.storage.dismantle(w,eye,w.survival.inv))a.sound(Cue::Knock);
                a.flash(w.storage.feedback);
            }
            break;
        case 8:
            if(!w.housing.active){
                [self openWorkshop:nil];
                ui.bench.guide(w,"basket");ui.workView(w);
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
        case 38:m.clearance=std::max(.045f,m.clearance-.025f);break;
        case 40:m.clearance=std::min(.237f,m.clearance+.025f);break;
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
        world.housing.assist=!(NSEvent.modifierFlags&NSEventModifierFlagOption);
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
        int width=int(drawable.texture.width),height=int(drawable.texture.height);
        auto& size=game.renderer.frame.size;
        if(size.width!=width||size.height!=height){
            if(!game.display(width,height))return;
            [self refreshPointer];
        }
        ui.locked=locked||opt.liveTest;
        auto overlay=tour&&!opt.hud?nullptr:&ui;
        auto cmd=game.renderer.render(world,eye,game.time,drawable.texture,overlay);
        const auto& hint=game.renderer.hud.fullLabel;
        if(!overlay||ui.hidden){
            if(!tooltip.empty()){tooltip.clear();self.toolTip=nil;}
        }else if(tooltip!=hint){
            tooltip=hint;
            self.toolTip=hint.empty()?nil:[NSString stringWithUTF8String:hint.c_str()];
        }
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
    [menu addItemWithTitle:@"Quit Hewn" action:@selector(terminate:) keyEquivalent:@"q"];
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
    if(game.options.nativeWindow()){
        auto available=NSScreen.mainScreen.visibleFrame.size;
        window.contentMinSize=NSMakeSize(MIN(1010.,available.width*.88),MIN(600.,available.height*.86));
        window.collectionBehavior=NSWindowCollectionBehaviorFullScreenPrimary;
    }else window.contentAspectRatio=view.frame.size;
    window.delegate=view;
    window.acceptsMouseMovedEvents=YES;
    [window center];
    [view updateRefresh];
    if(game.options.liveTest)fprintf(stderr,"Frame target %ld Hz, display maximum %ld Hz\n",
        (long)view.preferredFramesPerSecond,(long)window.screen.maximumFramesPerSecond);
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
            if(bundledGame()){
                NSURL *support=[NSFileManager.defaultManager URLsForDirectory:NSApplicationSupportDirectory
                    inDomains:NSUserDomainMask].firstObject;
                if(support){
                    auto base=std::filesystem::path(support.fileSystemRepresentation);
                    if(opt.saveRoot=="Saves")opt.saveRoot=base/"Hewn"/"Saves";
                    if(opt.saveRoot.parent_path()==base/"Hewn")
                        opt.previousSaveRoot=base/"Subw"/opt.saveRoot.filename();
                }
            }
            if(opt.nativeWindow()&&!opt.liveTest&&bundledGame()){
                NSUserDefaults* defaults=NSUserDefaults.standardUserDefaults;
                [defaults addSuiteNamed:@"game.subw.prototype"];
                NSInteger zoom=[defaults integerForKey:@"InterfaceSize"];
                NSInteger scale=[defaults integerForKey:@"WorldResolution"];
                NSInteger aa=[defaults integerForKey:@"AntiAliasing"];
                if(!opt.explicitZoom&&zoom>=DisplaySettings::minZoom&&zoom<=DisplaySettings::maxZoom)
                    opt.display.zoom=int(zoom);
                if(!opt.explicitScale)for(int q:DisplaySettings::renderScales)if(q==scale)opt.display.renderScale=q;
                if(!opt.explicitAA&&[defaults objectForKey:@"AntiAliasing"]&&aa>=0&&aa<NSInteger(std::size(aaNames)))
                    opt.aa=int(aa);
            }
            Session game(opt);
            if(opt.window())play(game);else game.capture();
            return 0;
        }catch(const std::exception& e){fprintf(stderr,"%s\n",e.what());return 1;}
    }
}
