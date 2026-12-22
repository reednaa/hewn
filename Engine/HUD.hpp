#pragma once
#include "PanelArt.hpp"
#include "PlanUI.hpp"
namespace sw {
struct HUD : PanelArt {
    std::string panelMessage;
    // Cache intersections only. The prompt itself is rebuilt each frame.
    // These are the revisions behind Actions::downed, resource and tree.
    struct Aim {
        Eye eye{};
        Item held=Item::Count;
        std::array<int,7> revisions{};
        Actions::HintTargets targets{};
        Actions::HintTargets* at(const World& w,Eye e){
            std::array now={w.forest.revision,w.survival.revision,w.housing.revision,w.storage.revision,
                            w.stoneDamage.revision,w.bed.revision,w.structureRevision};
            if(held!=w.actions.held||revisions!=now||!simd_equal(eye.p,e.p)||eye.pitch!=e.pitch||eye.yaw!=e.yaw){
                held=w.actions.held;
                revisions=now;
                eye=e;
                targets={};
            }
            return &targets;
        }
    } aim;
    void title(const Interface& ui,const std::string& name,const std::string& prompt){
        fill({-5000,-5000,10000,10000},0x06171d,.43f);
        auto panel=ui.panel;
        bevel({panel.x-4,panel.y+6,panel.w+8,panel.h+3},10,night,.53f);
        bevel(panel,8,0xa38453);
        bevel(panel.inset(2),7,bark,.997f);
        bevel(panel.inset(2),7,0x111f23,.86f);
        line(135,138,1008,1,0x657170,.66f);
        label(143,114,name,36,cream,Book);
        label(427,110,panelMessage.empty()?prompt:panelMessage,17,panelMessage.empty()?muted:gold,Body,0,1,0,634);
        bevel(ui.closeButton,4,ui.closeButton.contains(ui.pointer)?leaf:slate);
        label(ui.closeButton.cx(),105,"Close",14,cream,Mono,.5f);
    }
    void advice(const World& w,const Interface& ui){
        title(ui,"Field notes",ui.survival?"Stake a spindle with three sticks and four flax. Load two flax per cord.":"Gather by hand, make a tool, then choose somewhere to build.");
        auto pair=[&](int col,int row,const std::string& keys,const std::string& note){
            float x=143+col*508,y=204+row*40;
            label(x,y,keys,16,gold,Mono,0,1,0,148);
            label(x+154,y,note,16,cream,Body,0,1,0,321);
        };
        pair(0,0,"W A S D","Move. Hold Shift to run.");
        pair(0,1,"Click / E","Gather or recover with free hands.");
        pair(0,2,"Right-click","Open pack. Drop pieces together.");
        pair(0,3,"1  2  3  4  5","Hands and four pinned items.");
        pair(0,4,"Scroll","Turn the tool. White shows contact.");
        pair(0,5,"Bow","Hold to draw. Release to shoot.");
        pair(0,6,"Right hold","Pour a spade. Add Shift to throw.");
        pair(0,7,"C","Weave a basket on clear ground.");
        pair(0,8,"Ctrl","Crouch to reach a fallen limb.");
        if(w.terrain)pair(1,0,"B  /  F  /  H","Build. Rest, embed or join. Hinge.");
        else pair(1,0,"B  /  H","Build freely. H toggles a hinge.");
        pair(1,1,"Journal","Trace, design and share recipes.");
        if(w.terrain)pair(1,2,"R T Y  /  ⌥","Turn. Option frees aim. Shift refines.");
        else pair(1,2,"R T Y","Rotate. Wheel changes distance.");
        pair(1,3,"Q","Select a piece for placement.");
        pair(1,4,"X","Release timber or dismantle a part.");
        pair(1,5,"7  8  9","Cove, river and high lake.");
        pair(1,6,"F5  /  F9","Save or load the current world.");
        if(ui.survival){
            pair(1,7,"N  /  Shift+N","Plan or deliver. Toggle home hints.");
            pair(1,8,"Shift+B","Edit a house, repair or add brush.");
        }else{
            pair(1,7,"U  /  T","Hide the interface or tour the view.");
            pair(1,8,"Esc","Close panels or release the mouse.");
        }
        line(143,560,993,1,slate);
        label(143,609,ui.survival?"N delivers near the spindle. Aim at it and press X to pack it up.":w.survival.guidance(),18,mint);
        button(ui,ui.craftButton,"H   Close",true,true);
    }
    // Point to a single material or the player's own spindle. Use the
    // vertical field of view so the cue follows zoom and aspect changes.
    std::string bearing(Eye e,V3 p){
        V3 d=p-e.p;
        float ahead=simd_dot(d,e.forward()),side=simd_dot(d,e.right()),rise=simd_dot(d,e.top());
        float focal=viewport.pixels.y/(2*viewport.scale*tanf(e.fov*pi/360));
        auto limit=Viewport::center-viewport.topLeft()-V2{30,95};
        if(ahead>0){
            auto pos=V2{side,-rise}*(focal/ahead);
            if(simd_all(simd_abs(pos)<limit)){
                pos+=Viewport::center;
                if(simd_distance(pos,Viewport::center)>36){
                    bevel({pos.x-6,pos.y-6,12,12},3,night);
                    bevel({pos.x-4,pos.y-4,8,8},2,gold);
                }
                return "Ahead";
            }
        }
        if(simd_dot(d.xz,cross(Y,e.right()).xz)<0)return "Turn around";
        if(fabsf(rise)>fabsf(side))return rise<0?"Look down":"Look up";
        return side<0?"Turn left":"Turn right";
    }
    void homeGuide(const World& w,Eye e){
        auto& home=w.home;
        auto& bag=w.survival.inv;
        auto& targets=*aim.at(w,e);
        int resource=w.actions.hintResource(w,e,targets);
        auto guide=home.guide(w,e,resource);
        auto& stage=guide.stage;
        bool site=home.marked(),near=site&&home.near(w,e);
        if(stage.finished()&&!near&&home.feed.empty()&&!home.finding)return;
        std::string title=site?stage.finished()?"Wind spindle":houseName(stage.part):"Build a home";
        if(stage.repair)title="Repair "+title;
        std::string hint;
        if(guide.node>=0&&home.aimed(w,e)){
            if(guide.deposit)hint="N   Deliver materials";
            else hint=std::to_string(home.feed.size())+" flax loaded    /    "+
                       std::to_string(stockCount(home.supplies,Item::Cord))+" cord ready";
        }else if(guide.node>=0){
            auto target=w.survival.focus(guide.node);
            const char* name=guide.want==Item::Fibre?"Blue flax":guide.want==Item::Stick?"Fallen sticks":
                             guide.want==Item::Log?"Fallen pole":"Loose stones";
            float distance=simd_distance(target.xz,e.p.xz);
            hint=std::string(name)+"   "+std::to_string(int(ceilf(distance)))+" m   "+bearing(e,target);
            if(resource==guide.node){
                if(w.housing.doorNear(e)||w.actions.hintBody(w,e,targets)>=0||w.storage.target(w,e)>=0)
                    hint="Approach from the other side";
                else hint=std::string("E   ")+(guide.want==Item::Fibre?"Strip blue flax":guide.want==Item::Log?
                    "Lift a fallen pole":guide.want==Item::Stick?"Gather fallen sticks":"Gather loose stones");
            }
        }else if(!site)hint=validItem(guide.want)?"Free space to gather":"N   Choose a site for your spindle";
        else if(!near)hint="Spindle   "+std::to_string(int(ceilf(simd_distance(e.p.xz,home.position()))))+
            " m   "+bearing(e,home.base(w)+Y*.5f);
        else if(stage.finished())hint=stockCount(home.supplies,Item::Cord)?"N   Collect cord":"N   Load flax in pairs";
        else if(guide.waiting)hint="N   Fit when the cord is ready";
        else if(!guide.deposit&&validItem(guide.want))hint="Free space or find suitable pieces";
        else hint=guide.deposit?"N   Deliver materials":"N   Fit the next part";

        auto start=viewport.topLeft()+V2{23,23};
        float x=start.x,y=start.y;
        bool spin=!home.feed.empty();
        bool line2=spin||site;
        bevel({x,y,330,line2?132.f:105.f},5,night,.91f);
        label(x+16,y+29,title,21,cream,Book,0,1,0,235);
        if(site&&!stage.finished()){
            for(int i=0;i<6;i++)line(x+234+i*14,y+19,10,6,i<stage.done?mint:i==stage.done?gold:slate);
        }else label(x+314,y+28,"Hide  Shift+N",13,muted,Mono,1);
        if(stage.finished()){
            label(x+16,y+59,"Home built    /    "+std::to_string(stockCount(home.supplies,Item::Cord))+" cord ready",16,mint);
        }else{
            float left=x+16;
            for(auto req:stage.cost){
                if(req.item==Item::Fibre)req.count+=guide.extraFlax;
                int available=Home::count(home.supplies,req.item,stage.part)+Home::count(bag.of(req.item),req.item,stage.part);
                icon(req.item,left+12,y+54,26);
                label(left+29,y+60,std::to_string(std::min(req.count,available))+"/"+std::to_string(req.count),14,
                      available>=req.count?mint:cream,Mono);
                left+=75;
            }
        }
        label(x+16,y+90,hint,16,gold,Body,0,1,0,300);
        if(line2){
            if(spin){
                label(x+16,y+117,"Twisting cord",15,mint);
                bar(x+133,y+109,180,int(home.turns*1000),int(home.required()*1000));
            }else{
                auto text=stage.finished()?"Two flax make one cord":!near?"N   Find the spindle":
                    guide.extraFlax?"N   Load two flax per cord":guide.node>=0&&guide.deposit?
                    "N   Deliver what you have":"The spindle twists flax into cord";
                label(x+16,y+117,text,15,muted);
            }
        }
    }
    void chip(float x,float y,const std::string& text,C color=cream,float alpha=1){
        if(text.empty())return;
        float width=std::min(measure(text,18)+36,1020.f);
        bevel({x-width*.5f,y-25,width,38},5,night,.91f*alpha);
        label(x,y,text,18,color,Body,.5f,alpha,0,width-28);
    }
    void armPanel(const Forearm& arm){
        offset=viewport.topLeft();
        bevel({23,84,357,233},7,night,.94f);
        label(41,114,"Right forearm",23,cream,Book);
        label(361,113,arm.condition(),15,arm.cuts.empty()?mint:coral,Body,1);
        constexpr int half=26;
        constexpr float scale=2.4f,cx=104,cy=193;
        // Rest tissue sites never change. Generate the horizontal runs
        // once and draw the current lane and damage over them every frame.
        struct Band {int x,z,width;Forearm::Tissue tissue;};
        static const auto section=[]{
            std::vector<Band> runs;
            for(int z=-half;z<half;z++){
                int first=-half;
                auto last=Forearm::Air;
                for(int x=-half;x<=half;x++){
                    V3 p={(x+.5f)*Forearm::pitch,0,(z+.5f)*Forearm::pitch};
                    auto t=Forearm::tissue(Forearm::site(Forearm::address(p)));
                    if(t==last)continue;
                    if(last!=Forearm::Air)runs.push_back({first,z,x-first,last});
                    first=x;last=t;
                }
            }
            return runs;
        }();
        for(auto b:section)line(cx+scale*b.x,cy+scale*b.z,scale*b.width,scale,Forearm::colors[b.tissue]);
        auto lane=arm.lanes[arm.lane];
        float y=cy+lane.z/arm.pitch*scale;
        for(int i=0;i<18;i++)line(cx-70+8*i,y,5,1.5f,cream);
        for(auto [id,loss]:arm.cuts){
            auto p=Forearm::site(id);
            line(cx+scale*p.x/arm.pitch-1,cy+scale*p.z/arm.pitch-1,2.7f,2.7f,night,loss);
        }
        auto gauge=[&](float y,const char* name,float value,C color){
            label(189,y,name,16,cream);
            label(361,y,std::to_string(int(lroundf(value*100)))+"%",16,color,Mono,1);
            line(189,y+8,172,5,slate);
            if(value>0)line(189,y+8,172*value,5,color);
        };
        gauge(150,"Draw limit",arm.limit(),mint);
        gauge(198,"Blood",arm.blood,coral);
        label(189,243,"J / K   "+std::string(lane.title),16,gold);
        label(41,277,"R   Incoming shot      Hold click   Draw",16,cream);
        label(41,302,arm.inspecting?"Q   Lower arm":"Q   Inspect arm",15,mint);
        label(361,302,"Shift+R   Restart",15,muted,Body,1);
        offset={};
    }
    void humanPanel(const World& w,const Interface& ui){
        const auto& b=w.body;
        auto& t=anatomy::targets[b.target];
        V2 top=viewport.topLeft(),corner=viewport.bottomRight();
        bool full=b.inspect;
        auto percent=[](float v){return std::to_string(int(lroundf(v*100)))+"%";};
        auto meter=[&](float x,float y,const char* name,float v,C c){
            label(x,y,name,16,cream);
            label(x+217,y,percent(v),15,v<.995f?gold:mint,Mono,1);
            line(x,y+8,217,4,slate);
            if(v>0)line(x,y+8,v*217,4,c);
        };
        offset=top;
        bevel({24,30,258,full?388.f:220.f},7,night,.94f);
        label(44,62,full?(b.inside&&b.vascular?"Circulation":"The living body"):b.status(),23,cream,Book);
        if(full){
            label(44,89,b.status(),16,b.wounds.empty()?mint:coral);
            line(44,105,217,1,slate);
        }
        float y=full?133:95;
        meter(44,y,"Blood",b.blood,coral);
        meter(44,y+39,"Breath",b.breath,0x8ad7e9);
        meter(44,y+78,"Draw",b.draw(),mint);
        meter(44,y+117,"Stride",b.pace(),mint);
        if(full){
            meter(44,y+156,"Vision",b.vision(),mint);
            label(44,334,"Escaped",16,cream);
            label(261,334,std::to_string(b.fluid.ml(b.fluid.escaped()))+" mL",15,coral,Mono,1);
            label(44,359,"Internal loss",16,cream);
            label(261,359,std::to_string(b.fluid.ml(b.fluid.inside))+" mL",15,coral,Mono,1);
            label(44,393,b.lastPart<0?"No wounds":std::string(anatomy::names[b.lastPart])+"   /   "+
                  anatomy::materials[b.lastTissue].name,16,b.lastPart<0?muted:coral,Body,0,1,0,217);
        }
        offset={corner.x-285,top.y};
        bevel({0,30,261,full?324.f:132.f},7,night,.94f);
        label(19,59,"J / K   "+std::string(b.practice?"Aim":"Inspect"),15,gold,Mono);
        label(241,59,std::to_string(b.target+1)+" / "+std::to_string(anatomy::targetCount),13,muted,Mono,1);
        label(19,91,t.label,24,cream,Book);
        if(full){
            // The highlighted plane passes through the actual aim point.
            // Cache the intact sample colours until the aim changes.
            auto& section=anatomy::sections()[t.part];
            float extent=std::max(section.bounds.x,section.bounds.z)+.005f;
            float pixel=extent/42;
            if(sliceTarget!=b.target){
                sliceRuns.clear();sliceTarget=b.target;
                for(int j=-42;j<42;j++){
                    int first=-42,last=0;
                    for(int i=-42;i<=42;i++){
                        V3 p={(i+.5f)*pixel,t.at.y,-(j+.5f)*pixel};
                        int kind=i==42?0:int(section.at(p));
                        if(kind!=last){
                            if(last)sliceRuns.push_back({first,j,i-first,last});
                            first=i;last=kind;
                        }
                    }
                }
            }
            float scale=1.72f,cx=130,cy=183;
            for(auto run:sliceRuns)line(cx+run.x*scale,cy+run.y*scale,scale*run.width,scale+.18f,
                                       anatomy::materials[run.kind].color);
            float x=cx+scale*t.at.x/pixel;
            for(int i=-9;i<=9;i++)line(x-1,cy+8*i,2,4,cream,.95f);
            for(auto [id,loss]:b.wounds)if((id>>24)==t.part){
                auto p=anatomy::Human::site(id);
                if(fabsf(p.y-t.at.y)<.013f)line(cx+scale*p.x/pixel-1,cy-scale*p.z/pixel-1,3,3,night,loss);
            }
            label(130,276,t.behind?"From behind":"From the front",15,muted,Body,.5f);
            line(19,291,223,1,slate);
        }
        if(b.practice){
            label(19,full?329:133,"R   Fire arrow",17,gold);
            label(241,full?329:133,std::to_string(w.survival.inv.count(Item::Arrow))+" left",16,cream,Mono,1);
        }else label(19,329,"Move mouse to rotate",16,mint);
        if(full&&b.inside&&b.vascular){
            auto decimal=[](float value){
                int v=int(lroundf(value*10));
                return std::to_string(v/10)+"."+std::to_string(v%10)+" L/min";
            };
            bevel({0,366,261,131},7,night,.94f);
            label(19,394,"Heartbeat",16,cream);
            label(241,394,std::to_string(int(lroundf(b.circuit.rate*60)))+" bpm",15,gold,Mono,1);
            label(19,425,"Arterial flow",16,coral);
            label(241,425,decimal(b.circuit.output),15,cream,Mono,1);
            label(19,454,"Venous return",16,0xb1afff);
            label(241,454,decimal(b.circuit.returnFlow),15,cream,Mono,1);
            label(19,480,"2 mm voxels",14,muted);
        }
        offset={};
        if(full){
            auto e=b.camera();V3 d=b.mark()-e.p;
            float scale=viewport.pixels.y/(2*viewport.scale*tanf(e.fov*pi/360)*std::max(.05f,simd_dot(e.forward(),d)));
            auto c=Viewport::center+V2{simd_dot(d,e.right()),-simd_dot(d,e.top())}*scale;
            for(int j=0;j<28;j++){
                float angle=j*tau/28;V2 p=c+V2{cosf(angle),sinf(angle)}*13;
                line(p.x-2,p.y-2,4,4,night);line(p.x-1,p.y-1,2,2,gold);
            }
            line(c.x-2,c.y-2,4,4,cream);
            offset={top.x,corner.y-176};
            bevel({24,0,258,153},6,night,.93f);
            label(43,29,"Q     First person",17,cream);
            label(43,56,b.inside&&!b.vascular?"M    Show clothing":"M    Show anatomy",17,mint);
            label(43,83,b.inside&&b.vascular?"Shift+M    Show clothing":"Shift+M    Blood voxels",16,coral);
            label(43,110,ui.locked?"Mouse   Rotate":"Click   Capture mouse",16,cream);
            label(43,136,"Scroll   Zoom to target",16,muted);
            offset={corner.x-285,corner.y-149};
            if(b.practice){
                bevel({0,0,261,126},6,night,.93f);
                label(19,29,"Hold click   Test draw",16,cream);
                label(19,56,"E    Recover arrow",16,mint);
                label(19,83,"Shift+R   Restart",16,cream);
                label(19,109,ui.locked?"Esc   Free aim":"Shift+click   Shoot here",16,muted);
            }
            offset={};
        }else{
            offset=top;
            bevel({24,258,258,60},5,night,.90f);
            label(44,283,"Q    Inspect      M   Anatomy",15,cream);
            label(44,305,"Shift+R   Restart",15,muted);
            offset={};
        }
    }
    struct SliceRun{int x,y,width,kind;};
    int sliceTarget=-1;
    std::vector<SliceRun> sliceRuns;
    void field(const World& w,Eye eye,const Interface& ui){
        auto& a=w.actions;
        auto& inv=w.survival.inv;
        V2 top=viewport.topLeft(),end=viewport.bottomRight()-V2{1280,720};
        float bottom=end.y;
        if(w.body.active&&!w.housing.active&&(w.body.practice||w.body.inspect)){
            humanPanel(w,ui);
            if(w.body.inspect)return;
        }
        if(!ui.locked){
            button(ui,ui.kitEntry,"Backpack",true);
            button(ui,ui.workEntry,"Journal",true,true);
            if(w.terrain)chip(640,539,"Valley "+std::to_string(w.terrain->seed)+"   /   Game menu for worlds",mint);
            chip(640,580,"Click the landscape to look around");
            return;
        }
        if(w.terrain&&!WorldSpec::inside(eye.p.xz,1.2f))chip(640,top.y+63,"Edge of the playable valley",gold);
        bool mower=w.meadow.mower.equipped;
        if(!w.housing.active){
            if(w.arm.active)armPanel(w.arm);
            offset={0,bottom};
            if(mower){
                auto& m=w.meadow.mower;
                bevel({435,627,410,69},6,night,.92f);
                label(455,654,m.powered?"Rotor on":"Rotor off",19,m.powered?mint:cream);
                label(824,654,std::to_string(int(lroundf(1000*m.clearance)))+" mm cut height",16,gold,Mono,1);
                label(640,682,"Click   Power          J   Lower          K   Raise",16,cream,Body,.5f);
            }else{
                for(int i=0;i<5;i++){
                    auto object=ui.shortcut(inv,i);
                    Item item=object?object->item:belt[i];
                    bool available=i==0||object;
                    bool selected=item==a.held&&object==inv.find(a.held)&&available;
                    if(w.tool.equipped&&!w.tool.primitive)selected=i==4;
                    float x=640.f+64*(i-2);
                    Rect r{x-29,638,58,58};
                    bevel(r,4,selected?gold:night,selected?1.f:.86f);
                    if(selected)bevel(r.inset(2),3,teal);
                    if(object)preview({x-16,649,40,42},object);
                    else if(i==0)icon(item,x+4,670,38);
                    else label(x,674,"+",21,grey,Body,.5f);
                    label(x-22,656,std::to_string(i+1),14,selected?gold:available?cream:muted,Mono);
                }
                if(a.held==Item::Bow){
                    bevel({810,652,82,34},4,night,.91f);
                    icon(Item::Arrow,829,669,26);
                    label(878,675,std::to_string(inv.count(Item::Arrow)),17,cream,Mono,1);
                }
                if(w.tool.equipped){
                    char str[72];snprintf(str,sizeof(str),"%.2f L   %.2f kg",w.tool.load.volume()/double(litre),w.tool.load.kg());
                    chip(640,565,str);
                }
                int basket=w.storage.target(w,eye);
                std::string hint=basket>=0?"E   Open basket":a.hint(w,eye,aim.at(w,eye));
                auto held=inv.find(a.held);
                std::string name=w.tool.equipped?"Spade":held?specimenName(*held):itemName(a.held);
                chip(640,617,hint.empty()?name:name+"    /    "+hint);
            }
            offset={};
            if(ui.survival&&ui.homeHints&&!mower)homeGuide(w,eye);
            if(w.housing.sheltered(eye.p.xz))chip(end.x+1182,top.y+58,"Sheltered",mint);
        }else{
            auto& h=w.housing;
            offset=end;
            planUI(*this,h,eye);
            offset={top.x,bottom};
            bevel({31,480,435,205},5,night,.91f);
            line(32,490,3,185,h.valid?mint:gold);
            label(55,521,h.title,25,cream,Book,0,1,0,393);
            label(55,556,h.cost,17,muted,Body,0,1,0,393);
            label(55,590,h.hint,17,h.valid?mint:gold,Body,0,1,0,393);
            if(h.expanded&&h.freeBuild){
                label(55,631,"Q choose   /   X recover   /   H hinge",17,cream);
                label(55,659,"Hold Option and scroll for free aim",16,muted);
            }else{
            label(55,631,h.survey?"Q   Find a clear site     R   Turn":"Click   Fit part       X   Salvage",17,cream);
            label(55,659,h.survey?"Right-click   Cancel":"Q   Choose       R   Turn       B   Finish",16,muted);
            }
            offset={};
        }
        if(!w.housing.active){
            bevel({636,356,8,8},2,night,.86f);
            fill({638,358,4,4},cream);
        }
        if(a.bow.drawing){
            line(605,382,70,5,night,.81f);line(606,383,68*a.bow.draw,3,a.bow.draw>.99f?mint:gold);
        }
        if(!w.housing.active&&!mower&&!w.study){
            offset={top.x,bottom};
            bevel({23,638,326,58},5,night,.88f);
            label(39,668,a.held==Item::Count?"Right-click   Backpack":a.striking()?"Scroll   Turn face":"I   Backpack",16,cream);
            label(334,668,mass(inv.grams())+" / "+std::to_string(inv.capacity()/1000)+" kg",14,mint,Mono,1,1,0,129);
            bar(39,679,294,inv.grams(),inv.capacity());
            offset=end;
            bevel({1006,638,251,58},5,night,.88f);
            label(1132,673,"B   Build       H   Field notes",17,cream,Body,.5f);
            offset={};
        }
    }
    void paint(const World& w,Eye eye,const Interface& ui){
        lettering.begin(viewport.scale);
        vertices.clear();inspector.start();offset={};
        panelMessage.clear();
        fullLabel.clear();
        hover=ui.drag.moving||ui.locked?V2{-1,-1}:ui.pointer;
        bool panel=ui.notes||ui.open;
        if(panel&&w.actions.notice>0&&viewport.topLeft().y>8)panelMessage=w.actions.message;
        if(w.body.active&&!w.body.inspect&&!panel){
            // Dim the periphery on the injured side, leaving the HUD legible.
            auto& b=w.body;
            V2 p=viewport.topLeft();
            if(b.vision()<1){
                float h=2*(360-p.y),span=640-p.x;
                for(int i=0;i<2;i++)for(int j=0;j<48;j++){
                    float fade=smooth(.2f,.98f,float(j)/48);
                    float loss=1-b.sight(i)*b.alert();
                    float x=i?640+span*j/48:640-span*(j+1)/48;
                    line(x,p.y,span/48+.1f,h,0x080f13,std::max(1-2*b.vision(),loss*fade));
                }
            }
        }
        if(ui.hidden)return;
        if(ui.notes)advice(w,ui);
        else if(ui.open)panels(w,ui,panelMessage);
        else field(w,eye,ui);
        if(w.actions.notice>0&&panelMessage.empty())
            chip(640,panel?38:viewport.topLeft().y+58,w.actions.message,gold,smooth(0,.25f,w.actions.notice));
    }
};
}
