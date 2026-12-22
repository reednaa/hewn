#pragma once
#include "Ink.hpp"
#include "PlanUI.hpp"
namespace sw {
struct HUD : Ink {
    static constexpr C night=0x0b161b,bark=0x17272b,leaf=0x2b4543,teal=0x1c3b3a,slate=0x314446;
    static constexpr C gold=0xffc578,cream=0xfff2d7,mint=0x9bdfb4,muted=0xb7c6b9,grey=0x899c96,coral=0xff997a;
    static std::string mass(int grams){
        char s[32];snprintf(s,sizeof(s),"%.2f kg",grams*.001);return s;
    }
    void bar(float x,float y,float w,int grams,int capacity){
        line(x,y,w,5,0x050e12,.8f);
        float ratio=saturate(float(grams)/capacity);
        line(x,y,w*ratio,5,ratio<.89f?mint:gold);
        for(int i=1;i<8;i++)line(x+i*w/8,y,1,5,bark,.8f);
    }
    void button(const Interface& ui,Rect r,const std::string& title,bool ok,bool focus=false){
        bool over=r.contains(ui.pointer);
        bevel(r,4.f,over?cream:ok?(focus?gold:leaf):slate);
        label(r.cx(),r.cy()+6,title,17,over||(ok&&focus)?night:ok?cream:grey,Body,.5f,1,0,r.w-12);
    }
    void title(const Interface& ui,const std::string& name,const std::string& prompt){
        fill({-5000,-5000,10000,10000},0x06171d,.43f);
        auto panel=ui.panel;
        bevel({panel.x-4,panel.y+6,panel.w+8,panel.h+3},10,night,.53f);
        bevel(panel,8,0xa38453);
        bevel(panel.inset(2),7,bark,.997f);
        bevel(panel.inset(2),7,0x111f23,.86f);
        line(135,138,1008,1,0x657170,.66f);
        label(143,114,name,36,cream,Book);
        label(427,110,prompt,16,muted,Body,0,1,0,634);
        bevel(ui.closeButton,4,ui.closeButton.contains(ui.pointer)?leaf:slate);
        label(ui.closeButton.cx(),105,"ESC",14,cream,Mono,.5f);
    }
    void advice(const World& w,const Interface& ui){
        title(ui,"Field notes","Gather by hand, make a tool, then choose somewhere to build.");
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
        pair(1,7,"J  /  T","Hide the interface or tour the view.");
        pair(1,8,"Esc","Close panels or release the mouse.");
        line(143,560,993,1,slate);
        label(143,609,w.survival.guidance(),19,mint);
        button(ui,ui.craftButton,"H   Close",true,true);
    }
    static std::string weight(int grams){
        return grams<1000?std::to_string(grams)+" g":mass(grams);
    }
    static std::string dimensions(const Artifact& a){
        char str[120];
        snprintf(str,sizeof(str),"%.1f cm   /   %.1f mm thick   /   %s",
                 a.length*100,a.diameter*1000,weight(a.grams).c_str());
        return str;
    }
    static std::string property(const Artifact& a,const Inventory& inv){
        char str[128];
        if(a.item==Item::Axe||a.item==Item::Pick){
            StoneEdge edge;
            edge.mount(a);
            if(!edge.loss)return "Fresh stone edge";
            snprintf(str,sizeof(str),"%.2f g chipped    %.1f mm edge loss    %.0f%% cut",
                     edge.loss*.001f,edge.recession*1000,edge.cutting*100);
            return str;
        }
        if(a.mineralState){
            snprintf(str,sizeof(str),"%.2f g chipped    %zu cells lost    %zu cracks",
                     a.edgeLoss()*.001f,a.mineralState->removed.size(),a.mineralState->cracks.size());
            return str;
        }
        if(a.item==Item::Bow){
            auto profile=workshop::profile(a.parts);
            if(auto arrow=inv.find(Item::Arrow))
                snprintf(str,sizeof(str),"%.0f N/m    %.1f m/s with arrow %s",profile.stiffness,
                         profile.speed(*arrow,1),Interface::tag(arrow->id).c_str());
            else snprintf(str,sizeof(str),"%.0f N/m stiffness    %.0f cm draw",profile.stiffness,profile.capacity*100);
            return str;
        }
        if(a.item==Item::Arrow){
            if(auto weapon=inv.find(Item::Bow)){
                float speed=workshop::profile(weapon->parts).speed(a,1);
                snprintf(str,sizeof(str),"%.1f m/s   at full draw with bow %s",speed,Interface::tag(weapon->id).c_str());
                return str;
            }
        }
        if((a.item==Item::Stick||a.item==Item::Log)&&a.shape.treeId){
            auto m=treeparts::measure(a.shape);
            snprintf(str,sizeof(str),"Flex %.0f%%    Bend %.1f mm    %d side shoots",a.flex*100,fabsf(a.curve)*1000,m.branches);
            return str;
        }
        if(a.parts.size()==1)return "Split from "+std::string(itemName(a.parts.front()->item))+"  "+Interface::tag(a.parts.front()->id);
        if(a.parts.size()>1)return std::to_string(a.parts.size())+" joined parts   /   Select one to inspect it";
        return "Gathered intact";
    }
    void specimen(const World& w,const Interface& ui,const ArtifactRef& object){
        auto& a=*object;
        auto& inv=w.survival.inv;
        auto list=ui.choices(w);
        bool paired=ui.pairing(list);
        auto lead=paired?list[1]:list[0];
        int before=0;
        for(auto& o:list)before+=o->id<lead->id;
        auto name=std::string(itemName(a.item));
        bool sub=!ui.lineage.empty();
        label(586,176,sub?"ORIGIN":paired?"SECOND BRANCH":"SELECTED",15,gold,Mono,0,1,1.6f);
        label(1136,176,"[ ]   Choose     R   Turn     Q   Craft",15,muted,Body,1);
        bevel({586,196,549,188},4,0x0c1b20);
        for(int x=0;x<27;x++){
            float h=x%5==0?7:3;
            line(601+20*x,382-h,1,h,slate);
        }
        label(655,232,name+"   "+Interface::tag(a.id),21,cream,Book);
        label(1065,231,sub?"PART":std::to_string(before+1)+" / "+std::to_string(list.size()),15,mint,Mono,1);
        button(ui,ui.previousObject,"<",list.size()>1);
        button(ui,ui.nextObject,">",list.size()>1);
        float roll=a.item==Item::Pack||a.item==Item::Stone?.31f:1.34f;
        preview({612,244,497,127},object,roll,ui.rotation);
        label(586,412,dimensions(a),18,cream,Mono,0,1,0,544);
        label(586,440,property(a,inv),16,mint,Body,0,1,0,544);
        if(a.parts.empty()){
            if(a.shape.treeId){
                label(586,492,"SOURCE WOOD   "+Interface::tag(a.shape.treeId),15,gold,Mono);
                label(586,523,paired?"First branch held   "+Interface::tag(ui.pinned)+"   /   Choose its partner.":
                      a.item==Item::Stick?"Hold a first branch to choose the pair for a bow.":"The whole section is available to fit into a frame.",16,muted);
            }else{
                label(586,493,"FROM THE LAND",15,gold,Mono);
                label(586,525,w.survival.guidance(a.item),16,muted,Body,0,1,0,536);
            }
        }else for(int k=0;k<5&&k+ui.page<a.parts.size();k++){
            auto& part=a.parts[k+ui.page];
            Rect box=ui.partCell(k);
            bevel(box,3,box.contains(ui.pointer)?leaf:0x263638);
            preview({box.x+5,box.y+4,box.w-10,48},part,.96f,-.54f);
            label(box.cx(),box.y+70,Interface::tag(part->id),14,cream,Mono,.5f);
        }
        button(ui,ui.turnButton,"Turn",true);
        button(ui,ui.parentButton,"Back",sub);
        button(ui,ui.makeButton,"Workshop",true,true);
        bool undo=!sub&&ui.canUnlash(a.item);
        button(ui,ui.moreButton,a.parts.size()>5?"More parts":undo?"Unlash":"More parts",a.parts.size()>5||undo);
    }
    void kit(const World& w,const Interface& ui){
        auto& inv=w.survival.inv;
        bool storage=w.storage.valid(ui.basket);
        title(ui,storage?"Storehouse":"Inventory",
              storage?"[ ]   Select an object. Double click or press Enter to move it.":
              "Choose an object to inspect it. Select a recipe to see the materials.");
        auto grid=[&](bool right,auto& stuff){
            float x=right?653:143,width=right?481:379;
            int cap=right?basketArt::limit(w.storage.baskets[ui.basket]):inv.capacity();
            label(x,176,right?"WOVEN BASKET":inv.has(Item::Pack)?"FRAME PACK":"CARRIED",15,gold,Mono,0,1,1.6f);
            label(x+width,176,mass(stuff.grams())+"  /  "+std::to_string(cap/1000)+" kg",15,muted,Mono,1);
            bar(x,185,width,stuff.grams(),cap);
            for(int i=0;i<itemCount;i++){
                auto r=ui.cell(i,right);
                Item item=Item(i);
                int n=stuff.count(item);
                bool focus=ui.carried!=right&&ui.slot==i,hover=r.contains(ui.pointer);
                bevel(r,4,focus?gold:hover?mint:n?slate:0x233236);
                bevel(r.inset(focus?2:1),3,n?(hover?leaf:0x253839):0x18272b);
                if(n){
                    ArtifactRef object;
                    if(right)object=workshop::of(w.storage.baskets[ui.basket].contents,item).front();
                    else object=inv.find(item);
                    preview({r.x+6,r.y+6,r.w-12,49},object,.86f,-.65f);
                }else icon(item,r.cx(),r.y+35,48,.21f);
                if(n){
                    auto txt=std::to_string(n);
                    float ww=measure(txt,15,Mono)+8;
                    bevel({r.x+r.w-ww-5,r.y+5,ww,21},2,night,.9f);
                    label(r.x+r.w-9,r.y+21,txt,15,cream,Mono,1);
                }
                label(r.cx(),r.y+76,itemName(item),15,n?cream:grey,Body,.5f);
                if(!right&&w.actions.held==item)line(r.cx()-13,r.y+82,26,2,mint);
            }
        };
        grid(false,inv);
        line(552,158,1,472,slate);
        if(storage){
            auto& b=w.storage.baskets[ui.basket];
            grid(true,b);
            auto lineFor=[&](const Stock& list){
                if(list.empty())return std::string("No ")+itemLabel(Item(ui.slot),2)+" here";
                auto& obj=*list.front();
                return std::string(itemName(obj.item))+"  "+ui.tag(obj.id)+"  /  "+weight(obj.grams);
            };
            label(143,538,lineFor(inv.of(Item(ui.slot))),16,ui.carried?gold:muted,Mono);
            button(ui,ui.putButton,"Store",inv.has(Item(ui.slot)),true);
            button(ui,ui.craftButton,"Take",b.count(Item(ui.slot))>0,true);
            label(652,538,lineFor(workshop::of(b.contents,Item(ui.slot))),16,ui.carried?muted:gold,Mono);
            return;
        }
        Item slot=Item(ui.slot);
        auto stack=inv.count(slot);
        if(ui.carried){
            label(143,520,itemName(slot),23,cream,Book);
            label(521,519,weight(stockGrams(inv.of(slot))),15,muted,Mono,1);
            auto tip=stack&&ui.canUnlash(slot)?"U   Unlash and recover the original parts.":w.survival.guidance(slot);
            if(slot==Item::Stick&&stack>1)tip="Hold one branch, then choose the other.";
            if(slot==Item::Arrow&&stack)tip="The selected arrow is nocked first.";
            label(143,550,tip,16,mint,Body,0,1,0,379);
        }else{
            label(143,520,inv.has(Item::Pack)?"Frame pack fitted":"Carry more",21,cream,Book);
            label(143,548,inv.has(Item::Pack)?"C   Weave a basket for stored supplies.":"Weave a frame pack to carry 26 kg.",16,muted,Body,0,1,0,375);
        }
        bool pair=ui.carried&&slot==Item::Stick&&stack>1;
        button(ui,ui.putButton,pair?(ui.pairing(ui.choices(w))?"Free first":"Hold first"):"Equip",
               ui.carried&&stack&&(slotFor(slot)>0||pair),ui.carried);
        button(ui,ui.dropButton,"Drop one",ui.carried&&stack>0);
        if(ui.carried)if(auto obj=ui.subjectObject(w)){specimen(w,ui,obj);return;}
        label(586,176,"FIELD GUIDES",15,gold,Mono,0,1,1.6f);
        label(1136,176,"P   Workshop",15,grey,Body,1);
        for(int i=0;i<int(recipes.size());i++){
            auto& r=recipes[i];
            auto cell=ui.recipeCell(i);
            bool active=ui.recipe==i;
            bool ready=inv.canCraft(r.item);
            bevel(cell,4,active?gold:cell.contains(ui.pointer)?leaf:0x293c3e);
            if(active)bevel(cell.inset(2),3,0x3a453c);
            icon(r.item,cell.x+27,cell.cy(),36);
            auto title=r.item==Item::Stone?"Knap stone":std::string(itemName(r.item));
            if(r.yield>1)title+="   x"+std::to_string(r.yield);
            label(cell.x+55,cell.cy()+6,title,17,cream);
            if(ready)label(cell.x+cell.w-14,cell.cy()+5,"Ready",14,mint,Body,1);
            else if(r.item==Item::Pack&&inv.has(Item::Pack))label(cell.x+cell.w-14,cell.cy()+5,"Worn",14,gold,Body,1);
        }
        auto& selected=recipes[ui.recipe];
        label(586,448,selected.action,22,cream,Book,0,1,0,544);
        float x=586;
        auto ingredient=[&](Item item,int count){
            bool ok=inv.has(item,count);
            bevel({x,469,176,65},4,ok?0x223c36:0x392d2b);
            icon(item,x+26,502,35);
            label(x+54,495,itemName(item),15,cream);
            label(x+54,519,std::to_string(inv.count(item))+" / "+std::to_string(count),
                  16,ok?mint:coral,Mono);
            x+=185;
        };
        for(auto s:selected.inputs)ingredient(s.item,s.count+(s.item==selected.tool));
        bool ok=inv.canCraft(selected.item);
        std::string choice=ok?"Ready to make":inv.reason(selected.item);
        auto materials=inv.ingredients(selected.item);
        if(ok&&!materials.empty()){
            choice.clear();
            for(int k=0;k<std::min(3,int(materials.size()));k++){
                if(k)choice+="   ";
                choice+=ui.tag(materials[k]->id);
            }
        }
        label(586,590,choice,17,ok?mint:coral,ok?Mono:Body,0,1,0,350);
        std::string tip=ok?"Enter   Follow in workshop":w.survival.guidance(selected.item);
        if(ok&&selected.item==Item::Bow){
            auto profile=workshop::profile(materials);
            tip=std::to_string(int(lroundf(profile.stiffness)))+" N/m    "+std::to_string(int(lroundf(profile.capacity*100)))+" cm draw";
        }else if(ok)tip="Click a material to choose its source.";
        if(tip==inv.reason(selected.item))tip="Leave spare supplies in a basket.";
        label(586,618,tip,16,muted,Body,0,1,0,346);
        button(ui,ui.craftButton,"Open guide",true,true);
    }
    void chip(float x,float y,const std::string& text,C color=cream,float alpha=1){
        if(text.empty())return;
        float width=measure(text,17)+36;
        bevel({x-width*.5f,y-24,width,36},4,night,.84f*alpha);
        label(x,y,text,17,color,Body,.5f,alpha);
    }
    void field(const World& w,Eye eye,const Interface& ui){
        auto& a=w.actions;
        auto& inv=w.survival.inv;
        if(!ui.locked){
            chip(640,637,"Click to look   /   WASD to walk   /   H for field notes");
            return;
        }
        if(!w.housing.active){
            for(int i=0;i<5;i++){
                Item item=belt[i];
                bool available=i==0||inv.has(item);
                bool selected=item==a.held&&!w.meadow.mower.equipped&&!w.tool.equipped;
                if(w.tool.equipped)selected=i==4;
                float x=640.f+60*(i-2);
                Rect r{x-27,643,54,54};
                bevel(r,4,selected?gold:night,selected?1.f:.73f);
                if(selected)bevel(r.inset(2),3,teal);
                if(auto object=inv.find(item))preview({x-16,651,36,39},object);
                else icon(item,x+3,671,38,available?1.f:.35f);
                label(x-20,659,std::to_string(i+1),12,available?cream:grey,Mono);
            }
            label(640,634,w.meadow.mower.equipped?"Mower":itemName(a.held),15,night,Body,.5f);
            label(640,632,w.meadow.mower.equipped?"Mower":itemName(a.held),15,cream,Body,.5f);
            int basket=w.storage.target(w,eye);
            std::string hint=basket>=0?"E   Open basket":a.hint(w,eye);
            if(a.held==Item::Bow){
                bevel({806,661,91,34},4,night,.77f);
                icon(Item::Arrow,825,678,26);
                label(877,684,std::to_string(inv.count(Item::Arrow)),17,cream,Mono,1);
            }
            if(w.tool.equipped){
                char str[72];snprintf(str,sizeof(str),"%.2f L   %.2f kg",w.tool.load.volume()/double(litre),w.tool.load.kg());
                chip(916,678,str);
            }
            if(w.housing.sheltered(eye.p.xz))chip(117,64,"Sheltered",mint);
            chip(640,596,hint);
        }else{
            auto& h=w.housing;
            planUI(*this,h,eye);
            bevel({31,480,435,205},5,night,.89f);
            line(32,490,3,185,h.valid?mint:gold);
            label(55,521,h.title,25,cream,Book);
            label(55,556,h.cost,17,muted,Body,0,1,0,393);
            label(55,590,h.hint,17,h.valid?mint:gold,Body,0,1,0,393);
            label(55,631,"Click   Fit part       X   Salvage",16,cream);
            label(55,659,"Q   Choose       R   Turn       B   Finish",15,muted);
        }
        // Fine, two-tone reticle remains visible on bright sea and dark wood.
        if(!w.housing.active){
            bevel({636,356,8,8},2,night,.74f);
            fill({638,358,4,4},cream);
        }
        if(a.bow.drawing){
            line(605,382,70,5,night,.81f);line(606,383,68*a.bow.draw,3,a.bow.draw>.99f?mint:gold);
        }
        if(!w.housing.active&&!w.meadow.mower.equipped&&!w.study){
            bevel({24,648,294,47},4,night,.76f);
            label(40,677,"I   Kit   P   Work",16,cream);
            label(299,677,mass(inv.grams())+" / "+std::to_string(inv.capacity()/1000)+" kg",14,muted,Mono,1);
            bar(40,684,259,inv.grams(),inv.capacity());
            bevel({1029,648,227,47},4,night,.76f);
            label(1045,677,"B   Build      H   Field notes",16,cream);
        }
    }
    void bench(const World& w,const Interface& ui){
        using namespace work;
        auto& b=ui.bench;
        auto& s=b.cursor;
        auto& job=w.notebook.job;
        title(ui,"Workshop","P   Inventory      /   Drag to aim      /   Right drag to turn      /   Wheel to zoom");
        auto row=[&](float x,float y,float width,std::string name,bool hot=false){
            Rect r{x,y,width,33};
            bevel(r,4,hot?leaf:r.contains(ui.pointer)?slate:0x1d3135);
            label(x+10,y+22,name,15,hot?gold:cream,Body,0,1,0,width-16);
        };
        label(136,175,b.filter.empty()?"DESIGNS   /   F SEARCH":b.filter,15,gold,Mono,0,1,0,230);
        for(int i=b.first();i<std::min(int(b.visible.size()),b.first()+9);i++){
            auto& k=b.visible[i];auto& d=b.book->entries.at(k);
            row(136,190+(i-b.first())*37,230,d.name+"   v"+std::to_string(d.revision),k==b.key);
        }
        if(!b.key.empty()){
            auto& d=b.book->entries.at(b.key);
            label(137,548,d.collection+" / "+d.author,14,mint,Body,0,1,0,227);
            label(137,570,d.description,14,muted,Body,0,1,0,227);
        }
        row(136,586,109,"L   Follow",true);row(251,586,115,"D   Edit");
        bevel({b.x,b.y,b.width,b.height},5,night);
        if(b.preview)preview({b.x,b.y,b.width,b.height},b.preview,0,0,b.zoom);
        auto small=[&](float y,std::string text,C color){label(391,y,text,15,color,Body,0,1,0,486);};
        small(505,b.detail,mint);
        small(532,b.following?"Following step "+std::to_string(job.done.size()+1)+" of "+std::to_string(job.steps.size())+
            (s.op==Op::Scrape||s.op==Op::Grind?"    /    Shift Enter   Repeat passes":""):
            "Draft step "+std::to_string(b.draft.steps.size()+1)+"    /    A append    I include    Backspace undo",cream);
        small(555,"R T Y   Rotate    /    Shift reverses    /    G + click grip    /    +/- effort",muted);
        small(581,b.status,gold);
        row(385,596,152,"S   Save design");row(545,596,152,"K   Learn");row(705,596,175,"Enter   Apply",true);
        auto role=[&](const Role& r,uint64_t id){
            auto p=w.survival.inv.find(id);
            if(p)return std::string(itemName(p->item))+"  "+Interface::tag(id);
            if(r.from>=0)return "From step "+std::to_string(r.from+1);
            return std::string(itemName(r.kind))+"  /  mock";
        };
        label(902,175,"WORK   /   O CYCLE",15,gold,Mono);
        row(902,190,238,std::string(verb(s.op))+"    "+(s.op==Op::Weave?std::to_string(s.strands)+" fibres":std::to_string(int(s.effort))+" J"),true);
        label(902,249,"TARGET    [ ]",15,muted,Mono);
        row(902,258,238,role(s.target,b.a));
        label(902,312,b.info,14,muted,Mono,0,1,0,237);
        label(902,348,"TOOL    SHIFT + [ ]",15,muted,Mono);
        row(902,358,238,s.needsTool()?role(s.tool,b.b):"Hands");
        label(902,417,"N M   Mocks   /   C   Size",15,muted);
        label(902,442,"V   Link previous output",15,muted);
        label(902,467,s.op==Op::Place?(s.side?"J   Seat on ground":"J   Fit at height"):"J   Choose cut side "+std::to_string(s.side+1),15,muted);
        row(902,487,238,std::string("Q   ")+b.modes[b.motion]);
        row(902,531,238,"E   Equip with this grip");
        row(902,586,238,"Recipes menu   /   Share");
    }
    void paint(const World& w,Eye eye,const Interface& ui){
        vertices.clear();inspector.start();
        if(ui.notes)advice(w,ui);
        else if(ui.open&&ui.bench.open)bench(w,ui);
        else if(ui.open)kit(w,ui);
        else field(w,eye,ui);
        if(w.actions.notice>0)chip(640,ui.open||ui.notes?38:62,w.actions.message,gold,smooth(0,.25f,w.actions.notice));
    }
};
}
