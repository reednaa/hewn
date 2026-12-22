#pragma once
#include "PanelArt.hpp"
#include "PlanUI.hpp"
namespace sw {
struct HUD : PanelArt {
    std::string panelMessage;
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
        pair(0,1,"E","Gather, haul, recover or use a gate.");
        pair(0,2,"I  /  Tab","Inspect, craft, drop or G to throw.");
        pair(0,3,"1  2  3  4  5","Hands, axe, pick, bow and spade.");
        pair(0,4,"Hold click","Shift your aim as the notch opens.");
        pair(0,5,"Bow","Hold to draw. Release to shoot.");
        pair(0,6,"Right hold","Pour a spade. Add Shift to throw.");
        pair(0,7,"C","Weave a basket on clear ground.");
        pair(0,8,"Ctrl","Crouch to reach a fallen limb.");
        pair(1,0,"B  /  H","Build freely. H toggles a hinge.");
        pair(1,1,"P","Shape, bind or share recipes.");
        pair(1,2,"R T Y","Rotate. Wheel changes distance.");
        pair(1,3,"Q","Select a piece for placement.");
        pair(1,4,"X","Release timber or dismantle a part.");
        pair(1,5,"7  8  9","Cove, river and high lake.");
        pair(1,6,"F5  /  F9","Save or load the current world.");
        if(ui.survival){
            pair(1,7,"N  /  Shift+N","Plan or deliver. Toggle home hints.");
            pair(1,8,"Shift+B","Edit a house, repair or add brush.");
        }else{
            pair(1,7,"J  /  T","Hide the interface or tour the view.");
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
        auto guide=home.guide(w,e);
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
            if(w.actions.resource(w,e)==guide.node){
                if(w.housing.doorNear(e)||w.actions.downed(w,e).body>=0||w.storage.target(w,e)>=0)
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
        // Sample the actual midsection. Combine adjacent cells of the same
        // tissue into a single horizontal run for the overlay.
        for(int z=-half;z<half;z++){
            int first=-half;
            auto last=Forearm::Air;
            for(int x=-half;x<=half;x++){
                V3 p={(x+.5f)*Forearm::pitch,0,(z+.5f)*Forearm::pitch};
                auto t=Forearm::tissue(Forearm::site(Forearm::address(p)));
                if(t==last)continue;
                if(last!=Forearm::Air)line(cx+scale*first,cy+scale*z,scale*(x-first),scale,Forearm::colors[last]);
                first=x;last=t;
            }
        }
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
        label(189,243,"[ ]   "+std::string(lane.title),16,gold);
        label(41,277,"R   Incoming shot      Hold click   Draw",16,cream);
        label(41,302,arm.inspecting?"Q   Lower arm":"Q   Inspect arm",15,mint);
        label(361,302,"Shift+R   Restart",15,muted,Body,1);
        offset={};
    }
    void field(const World& w,Eye eye,const Interface& ui){
        auto& a=w.actions;
        auto& inv=w.survival.inv;
        V2 top=viewport.topLeft(),end=viewport.bottomRight()-V2{1280,720};
        float bottom=end.y;
        if(!ui.locked){
            button(ui,ui.kitEntry,"Inventory",true);
            button(ui,ui.workEntry,"Recipes",true,true);
            chip(640,580,"Click the landscape to look around");
            return;
        }
        bool mower=w.meadow.mower.equipped;
        if(!w.housing.active){
            if(w.arm.active)armPanel(w.arm);
            offset={0,bottom};
            if(mower){
                auto& m=w.meadow.mower;
                bevel({435,627,410,69},6,night,.92f);
                label(455,654,m.powered?"Rotor on":"Rotor off",19,m.powered?mint:cream);
                label(824,654,std::to_string(int(lroundf(1000*m.clearance)))+" mm cut height",16,gold,Mono,1);
                label(640,682,"Click   Power          [   Lower          ]   Raise",16,cream,Body,.5f);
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
                    else icon(item,x+4,670,38,available?1.f:.42f);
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
                std::string hint=basket>=0?"E   Open basket":a.hint(w,eye);
                std::string name=w.tool.equipped?"Spade":itemName(a.held);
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
            label(55,631,h.survey?"Q   Find a clear site     R   Turn":"Click   Fit part       X   Salvage",17,cream);
            label(55,659,h.survey?"Right-click   Cancel":"Q   Choose       R   Turn       B   Finish",16,muted);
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
            label(39,668,a.held==Item::Count?"Right-click   Inventory":"I   Kit     P   Workshop",16,cream);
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
        if(ui.notes)advice(w,ui);
        else if(ui.open)panels(w,ui,panelMessage);
        else field(w,eye,ui);
        if(w.actions.notice>0&&panelMessage.empty())
            chip(640,panel?38:viewport.topLeft().y+58,w.actions.message,gold,smooth(0,.25f,w.actions.notice));
    }
};
}
