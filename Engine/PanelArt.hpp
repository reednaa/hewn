#pragma once
#include "Ink.hpp"

namespace sw {
struct PanelArt : Ink {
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
        bool over=ok&&r.contains(ui.pointer);
        bevel(r,4.f,over?cream:ok?(focus?gold:leaf):slate);
        label(r.cx(),r.cy()+6,title,17,over||(ok&&focus)?night:ok?cream:grey,Body,.5f,1,0,r.w-12);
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
        if(a.matter.iron||a.matter.ore){
            snprintf(str,sizeof(str),"%lld g iron   /   %lld g ore   /   %.0f °C",a.matter.iron/1000,a.matter.ore/1000,a.matter.temperature);
            return str;
        }
        if(a.item==Item::Stone||a.item==Item::Assembly){
            auto p=ContactProfile::measure(a.shape,X,Y,a.wear);
            snprintf(str,sizeof(str),"Face %.1f × %.1f mm    •    Cutting %.0f%%    •    Piercing %.0f%%    •    %.1f g lost",
                     p.span*1000,p.depth*1000,100*p.edge,100*p.point,a.edgeLoss()*.001);
            return str;
        }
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
    void cap(float x,float y,const std::string& text,C color=gold,float limit=0){
        label(x,y,text,14,color,Mono,0,1,1.1f,limit);
    }
    void tab(const Interface& ui,Rect r,const std::string& text,bool active){
        bool hover=r.contains(ui.pointer);
        if(active||hover)bevel(r,4,active?0x27413f:slate);
        if(active)line(r.x+4,r.y+r.h-2,r.w-8,2,gold);
        label(r.cx(),r.cy()+6,text,18,active?gold:cream,Body,.5f);
    }
    void frame(const Interface& ui){
        fill({-5000,-5000,10000,10000},0x031015,.53f);
        auto r=ui.panel;
        bevel({r.x-5,r.y+4,r.w+10,r.h+5},10,night,.58f);
        bevel(r,8,0xa38453);
        bevel(r.inset(2),6,0x102025);
        line(129,125,1023,1,slate);
        line(476,140,1,498,slate);
        tab(ui,ui.kitTab,"Backpack",!ui.bench.open&&!ui.storing()&&!ui.projects);
        tab(ui,ui.bookTab,"Journal",ui.catalog);
        tab(ui,ui.workTab,"Workbench",ui.working());
        if(ui.basket>=0)tab(ui,ui.storageTab,"Basket",ui.storing());
        else tab(ui,ui.storageTab,"Projects",ui.projects);
        if(!ui.bench.open&&ui.basket<0)button(ui,ui.combineToggle,ui.layering?"Stack ▾":"Combine ▾",true,ui.layering);
        button(ui,ui.newButton,"+ New recipe",true);
        button(ui,ui.shareButton,"Share...",true);
        button(ui,ui.closeButton,"Close",true);
    }
    void slot(const Interface& ui,Rect r,ArtifactRef obj,Item kind,C border,bool faint=false){
        bool over=r.contains(ui.pointer);
        bevel(r,4,over?cream:border);
        bevel(r.inset(border==slate?1:2),3,over?leaf:obj?0x24393e:0x152b30);
        if(obj&&kind!=Item::Cord&&kind!=Item::Arrow&&kind!=Item::Fibre){
            preview({r.x+6,r.y+6,r.w-12,r.h-29},obj,.78f,-.54f);
        }else if(validItem(kind))icon(kind,r.cx(),r.cy()-8,31,faint?.48f:1);
        if(validItem(kind))label(r.cx(),r.y+r.h-7,itemName(kind),13,cream,Body,.5f,1,0,r.w-6);
    }
    void packView(const World& w,const Interface& ui,bool right,float x){
        auto& pack=ui.layout(w,right).packing;
        auto hover=ui.idAt(w,ui.pointer,right);
        auto dragging=ui.find(w,ui.drag.id,ui.drag.right);
        int to=ui.packAt(w,ui.pointer,right);
        PackingLayout::Entry ghost{};
        bool fits=false,combine=false;
        if(dragging&&ui.drag.moving&&to!=ui.outside){
            if(ui.layout(w,ui.drag.right).packing.find(dragging->id)){
                ghost=ui.landing(w,ui.drag,to,right);fits=pack.fits(ghost);
                auto obj=ui.find(w,hover,right);
                combine=!ui.layering&&!ui.storing()&&obj&&obj!=dragging&&ui.pairing(dragging->item,obj->item)!=work::Op::Guide;
            }
        }
        for(int at=right?0:PackingLayout::tow;at<pack.cols*pack.rows;at++){
            auto r=ui.packCell(pack,at,right);
            auto id=pack.top(at);
            if(at==PackingLayout::tow&&w.survival.inv.hauled())id=w.survival.inv.hauled()->id;
            bool preview=ghost.id&&pack.covers(ghost,at);
            C edge=preview?(combine||fits?mint:coral):id&&id==hover?cream:id&&id==ui.focus?gold:slate;
            bevel(r.inset(.8f),3,edge);
            bevel(r.inset(edge==slate?1.7f:2.8f),2,preview?leaf:id?teal:night);
            if(at<0){
                if(auto obj=ui.find(w,id,right))this->preview({r.x+3,r.y+2,r.w-6,31},obj,1.35f);
                label(r.cx(),r.y+45,std::array{"Left","Right","Sling","Frame","Haul"}[-at-1],12,id?cream:grey,Body,.5f);
            }
        }
        for(auto& e:pack.entries){
            if(e.at<0||pack.top(pack.first(e))!=e.id)continue;
            auto r=ui.packCell(pack,e.at,right);
            r.w*=e.shape.w;r.h*=e.shape.h;
            auto obj=ui.find(w,e.id,right);
            if(e.kind==Item::Cord||e.kind==Item::Fibre)icon(e.kind,r.cx(),r.cy(),31);
            else preview(r.inset(2),obj,e.turn*pi*.5f,0);
            int n=0;
            for(auto& other:pack.entries)n+=other.at==e.at;
            auto start=ui.packCell(pack,pack.first(e),right);
            if(n>1){
                bevel({start.x+2,start.y+2,22,16},3,night);
                label(start.x+13,start.y+15,std::to_string(n),13,cream,Mono,.5f);
            }
            float depth=float(pack.occupied(pack.first(e)))/pack.depth;
            line(start.x+4,start.y+start.h-6,(start.w-8)*depth,3,depth>.85f?gold:mint);
        }
        auto e=pack.find(ui.focus);
        bool ok=e&&e->at>=0;
        button(ui,ui.packOption(0,right),"Rotate",ok);
        button(ui,ui.packOption(1,right),"Next layer",e&&pack.occupied(pack.first(*e),e->id));
        if(!right)button(ui,ui.packOption(2),"Name",bool(e));
        if(right)label(x,477,"Bars show packed thickness",15,muted);
    }
    void grid(const World& w,const Interface& ui,bool right=false){
        auto& inv=w.survival.inv;
        auto& layout=ui.layout(w,right);
        const Basket* basket=right?&w.storage.baskets[ui.basket]:nullptr;
        int grams=basket?basket->grams():inv.grams(),capacity=basket?basketArt::limit(*basket):inv.capacity();
        int page=right?ui.storagePage:ui.packPage;
        float x=right?817:129;
        bool models=!right&&ui.mockups();
        bool paged=ui.working()&&!models&&layout.pages()>1;
        if(paged)cap(x+49,158,"PAGE "+std::to_string(page+1)+" / "+std::to_string(layout.pages()));
        else cap(x,159,models?"MODELS":right?"BASKET":inv.has(Item::Pack)?"FRAME PACK":"DAY PACK");
        label(x+(paged?286:335),159,paged?mass(grams):models?"Planning only":mass(grams)+" / "+mass(capacity),15,muted,Mono,1);
        if(!models)bar(x,173,335,grams,capacity);
        auto& b=ui.bench;
        auto focused=ui.selected(w);
        if(!ui.bench.open)packView(w,ui,right,x);
        else{
        for(int i=0;i<Pockets::pageSize;i++){
            auto r=ui.cell(i,right);
            if(models){
                if(i<itemCount)slot(ui,r,{},Item(i),ui.selectedModel==Item(i)?gold:slate);
                continue;
            }
            auto id=layout.at(page*Pockets::pageSize+i);
            auto obj=ui.find(w,id,right);
            bool marked=id&&ui.working()&&(id==b.a||(id==b.b&&b.cursor.needsTool()&&!b.showResult));
            if(!right&&ui.working()&&id&&!b.showResult)for(auto& part:b.inputs)marked|=id==part.id;
            auto edge=id&&id==ui.focus?gold:marked||(id&&id==ui.pinned)?mint:slate;
            if(ui.drag.moving&&ui.drag.right!=right&&ui.storing())edge=id?slate:mint;
            slot(ui,r,obj,obj?obj->item:Item::Count,edge);
            if(r.contains(ui.pointer)&&obj)focused=obj;
            if(!obj)continue;
            if(marked){
                bevel({r.x+3,r.y+3,16,16},2,mint);
                label(r.x+11,r.y+16,id==b.a?"1":id==b.b?"2":"+",12,night,Mono,.5f);
            }
            if(obj==inv.hauled()||(!right&&w.actions.held==obj->item&&inv.find(obj->item)==obj))
                line(r.cx()-10,r.y+r.h-3,20,2,gold);
        }
        if(models){
            label(x,431,"Drag a model into a slot to plan a step.",16,mint);
            label(x,456,"Models never use up your materials.",15,muted);
        }
        if(ui.working()){
            if(paged){
                button(ui,ui.workPager(false),"<",page>0);
                button(ui,ui.workPager(true),">",page+1<layout.pages());
            }
            if(b.following){
                cap(x,536,"CHOOSING MATERIALS");
                label(x,568,"The slots fill with pieces that fit.",16,cream);
                label(x,594,"Drag an item to a slot to swap it,",16,muted);
                label(x,619,"or click the item and then the slot.",16,muted);
                return;
            }
            if(b.showResult){
                button(ui,ui.workMore,"Work on this piece",true);
                auto next=ui.suggestion();
                if(!next.empty())button(ui,ui.nextRecipe,"Next   /   "+b.book->entries.at(next).name,true,ui.axePractice);
                button(ui,ui.learnButton,"Trace steps",true);
                button(ui,ui.saveButton,"Save recipe",true);return;
            }
            button(ui,ui.modelButton,"Models",!b.following&&!b.showResult&&!b.grouped(),models);
            button(ui,ui.realButton,"My items",true,!models);
            button(ui,ui.addButton,"Add step",!b.following&&!b.showResult);
            button(ui,ui.undoButton,"Undo step",!b.following&&!b.showResult&&!b.draft.steps.empty());
            button(ui,ui.learnButton,"Trace steps",bool(b.a)||b.cursor.placed());
            button(ui,ui.saveButton,"Save recipe",true);
            return;
        }
        button(ui,ui.pager(false,right),"<",page>0);
        button(ui,ui.pager(true,right),">",page+1<layout.pages());
        auto text=std::to_string(page+1)+" / "+std::to_string(layout.pages());
        label(x+167,531,"Page "+text,15,muted,Mono,.5f);
        }
        if(ui.storing()){
            if(focused&&ui.find(w,focused->id,right)){
                label(x,590,std::string(itemName(focused->item))+"   "+weight(focused->grams),19,cream);
                label(x,619,dimensions(*focused),14,muted,Mono,0,1,0,330);
            }
            return;
        }
        cap(x,569,"QUICK BAR");
        label(x+335,569,"Drag here to pin",14,muted,Body,1);
        for(int i=0;i<5;++i){
            auto r=ui.quick(i);auto obj=ui.shortcut(inv,i);
            bool pinned=i&&obj&&inv.shortcuts[i-1]==obj->id;
            bevel(r,4,pinned?mint:r.contains(ui.pointer)?cream:slate);
            bevel(r.inset(1),3,night);
            if(obj&&(obj->item==Item::Cord||obj->item==Item::Arrow||obj->item==Item::Fibre))
                icon(obj->item,r.cx()+4,r.cy()+3,34);
            else if(obj)preview({r.x+12,r.y+8,44,44},obj);
            else if(!i)icon(Item::Count,r.cx()+4,r.cy()+3,34);
            else label(r.cx(),r.cy()+7,"+",21,grey,Body,.5f);
            label(r.x+6,r.y+16,std::to_string(i+1),13,pinned?mint:cream,Mono);
        }
    }
    void storage(const World& w,const Interface& ui){
        grid(w,ui,true);
        auto obj=ui.selected(w);
        label(640,165,"Storage",27,cream,Book,.5f);
        label(640,193,"Drag to an empty slot on either side.",15,mint,Body,.5f);
        if(obj){
            preview({531,216,218,66},obj,1.2f,-.55f);
            label(640,308,std::string(itemName(obj->item))+"   "+ui.tag(obj->id),16,cream,Mono,.5f);
        }
        button(ui,ui.storeButton,ui.carried?"Store one  >":"<  Take one",bool(obj),true);
        button(ui,ui.storeAllButton,ui.carried?"Store matching items":"Take matching items",bool(obj));
        label(640,450,"Double-click to move one piece.",15,muted,Body,.5f);
        button(ui,ui.dismantleButton,"Dismantle empty basket",w.storage.baskets[ui.basket].empty());
    }
    void projectView(const World& w,const Interface& ui){
        auto& h=w.industry.hearth;auto& c=w.industry.cart;
        bool cart=ui.wagon,ready=cart?c.complete():h.complete();
        auto& parts=cart?c.parts:h.parts;
        int n=int(cart?c.bill.size():h.bill.size());
        auto a=ui.selected(w);
        tab(ui,ui.siteTab(false),"Charcoal bloomery",!cart);
        tab(ui,ui.siteTab(true),"Roller cart",cart);
        for(int i=0;i<n;i++){
            bool fitted=i<int(parts.size());
            auto kind=cart?c.bill[i]:h.bill[i];
            slot(ui,{489.f+i*110,202,103,85},fitted?parts[i]:ArtifactRef{},kind,
                 fitted?mint:i==int(parts.size())?gold:slate,!fitted);
        }
        bool fits=a&&(cart?c.accepts(parts.size(),*a):h.accepts(parts.size(),*a));
        if(!ready){
            auto action=parts.empty()?"Start on the ground ahead":"Fit next piece";
            button(ui,ui.siteAction(0),fits?action:"Select the highlighted material",fits,true);
            label(489,405,cart?"Fit two rails, two round axles and a cord on each end.":"Fit three stones, a wooden air pipe and a cord.",19,cream);
            label(489,444,cart?"Choose sticks over 38 cm long. Thick axles roll farther per turn.":"Use stones over 100 g. Save rust-colored ore for the furnace.",16,mint);
            label(489,488,"Drag a piece here to fit it. Close the pack to see your work.",16,muted);
        }else if(cart){
            cap(489,346,c.hitched?"HITCHED":"PARKED");
            label(489,395,"Cargo    "+mass(stockGrams(c.cargo))+" / "+mass(c.limit()),24,cream);
            bar(489,415,635,stockGrams(c.cargo),c.limit());
            label(489,453,c.cargo.empty()?"Drag cargo here to load it.":"On top    "+specimenName(*c.cargo.back()),16,mint);
            button(ui,ui.siteAction(1),c.hitched?"Park cart":"Hitch and pull",true,true);
            button(ui,ui.siteAction(2),"Load selected",bool(a));
            button(ui,ui.siteAction(3),"Take top piece",!c.cargo.empty());
        }else{
            label(489,339,std::to_string(int(h.heat))+" °C",29,cream,Book);
            label(1146,339,std::to_string(h.fuel/1000)+" g charcoal   /   "+mass(stockGrams(h.charge))+" loaded",16,mint,Mono,1);
            bar(489,361,659,int(h.heat),1310);
            auto tip=h.ready()?"Draw the iron, then drop a stone onto it while it is hot.":
                !h.fuel?"Char a stick for fuel. Look for rust bands on exposed rocks.":
                h.charge.empty()?"Load ore or a piece of iron to reheat.":h.reheating()?"Pump the bellows to 850 °C.":
                "Pump above 1020 °C. Hold heat for "+std::to_string(3-int(h.soak))+" seconds.";
            label(489,410,tip,18,cream);
            label(489,443,"Each stroke advances the fire by one second. It burns while you walk.",16,muted);
            button(ui,ui.siteAction(1),"Char selected stick",a&&a->item==Item::Stick);
            button(ui,ui.siteAction(2),"Load ore or iron",a&&(a->matter.ore||a->matter.iron));
            button(ui,ui.siteAction(3),"Pump bellows",h.fuel,!h.ready());
            button(ui,ui.siteAction(4),"Draw iron",h.ready(),h.ready());
            button(ui,ui.siteAction(6),"Bank and unload",true);
        }
        button(ui,ui.siteAction(5),"Recover parts",!parts.empty());
    }
    void kit(const World& w,const Interface& ui){
        if(ui.projects){projectView(w,ui);return;}
        if(ui.storing()){storage(w,ui);return;}
        auto obj=ui.subjectObject(w);
        auto& inv=w.survival.inv;
        if(!obj){
            for(int i=0;i<3;i++)icon(std::array{Item::Stick,Item::Stone,Item::Fibre}[i],735+i*85,287,65);
            label(820,387,"Empty hands",31,cream,Book,.5f);
            label(820,427,"Look down at fallen sticks, stones or flax and gather with E.",17,mint,Body,.5f);
            label(820,460,"You can plan a recipe with models before you gather.",16,muted,Body,.5f);
            button(ui,ui.makeButton,"See recipes",true,true);return;
        }
        auto& a=*obj;
        bool sub=!ui.lineage.empty(),many=inv.count(a.item)>1;
        auto title=std::string(sub?"Part   /   ":"")+specimenName(a);
        label(820,167,title,27,cream,Book,.5f,1,0,540);
        button(ui,ui.previousObject,"<",many||sub);
        button(ui,ui.nextObject,">",many||sub);
        bevel(ui.previewBox.inset(-6),5,night);
        preview(ui.previewBox,obj,a.item==Item::Pack||a.item==Item::Stone?.31f:1.33f,ui.rotation);
        label(489,404,dimensions(a),18,cream,Mono,0,1,0,536);
        label(1152,404,ui.tag(a.id),16,muted,Mono,1);
        label(489,433,property(a,inv),16,mint,Body,0,1,0,657);
        if(a.parts.empty()){
            auto& pack=inv.pockets.packing;
            if(auto e=pack.find(a.id);e&&e->at>=0){
                auto text=std::to_string(e->shape.w)+" × "+std::to_string(e->shape.h)+" cells     "+
                    std::to_string(pack.occupied(pack.first(*e)))+" / "+std::to_string(pack.depth)+" mm packed";
                if(a.item==Item::Fibre||a.item==Item::Cord)text+="    •    Compressed";
                label(489,476,text,16,cream);
            }
            std::string tip=a.item==Item::Stone?"Drop onto stone to strike or wood to scrape. Drop wood onto stone to bind.":
                a.item==Item::Fibre?"Work on two fibres to twist cord. Drag the top layer to separate it.":
                a.item==Item::Stick?"Drop onto stone to bind, or a second stick for a bow.":w.survival.guidance(a.item);
            if(a.matter.ore)tip="Open Projects to load this ore into a bloomery.";
            if(a.matter.iron)tip=a.matter.temperature>=640?"Drop a stone onto this piece to hammer it.":"Reheat in a bloomery or drop a handle onto the iron to bind it.";
            label(489,510,tip,16,mint,Body,0,1,0,652);
        }
        for(size_t i=0;i<6&&ui.page+i<a.parts.size();i++){
            auto part=a.parts[ui.page+i];slot(ui,ui.partCell(int(i)),part,part->item,slate);
        }
        button(ui,ui.turnButton,"Turn",true);
        button(ui,ui.parentButton,"Back",sub);
        if(a.parts.size()>6)button(ui,ui.moreButton,"More parts",true);
        if(!sub&&ui.canUnlash(a.item))button(ui,ui.unlashButton,"Unlash",true);
        if(!sub&&a.item==Item::Stick&&many)
            button(ui,ui.pairButton,ui.pinned?(ui.pinned==a.id?"Release first":"Pair for bow"):"Hold first stick",true);
        button(ui,ui.makeButton,"Work on",!sub,true);
        button(ui,ui.putButton,"Equip",!sub&&obj!=inv.hauled());
        button(ui,ui.placeButton,"Place in world",!sub&&a.item!=Item::Fibre&&a.item!=Item::Cord);
        button(ui,ui.dropButton,"Drop",!sub);
        button(ui,ui.throwButton,"Throw",!sub&&obj!=inv.hauled());
    }
    static Item resultKind(const work::Step& s){
        using enum work::Op;
        switch(s.op){
            case Twist:return Item::Cord;
            case Bind:case Weave:return Item::Assembly;
            case String:return Item::Bow;
            case Basket:return Item::Pack;
            default:return s.target.kind;
        }
    }
    static Cost needs(const work::Step& s){
        using enum work::Op;
        if(s.op==Guide)return recipeFor(s.target.kind)->inputs;
        if(s.op==Basket)return Storage::cost();
        Cost cost;
        auto add=[&](Item item,int count){
            for(auto& part:cost)if(part.item==item){part.count+=count;return;}
            cost.push_back({item,count});
        };
        if(s.target.from<0)add(s.target.kind,1);
        if(s.needsTool()&&s.tool.from<0)add(s.tool.kind,1);
        if(s.op==Bind||s.op==String)add(Item::Cord,s.op==Bind?1:2);
        if(s.op==Weave)add(Item::Fibre,s.strands);
        return cost;
    }
    static std::string purpose(const work::Step& s){
        using enum work::Op;
        switch(s.op){
            case Strike:return "Strike one piece with another.";
            case Split:return "Cut along the gold line.";
            case Scrape:return "Shave the surface with a sharp edge.";
            case Grind:return "Wear a face down with a hard tool.";
            case Bend:return "Curve a piece of flexible wood.";
            case Twist:return "Twist two fibres into cord.";
            case Bind:return "Fit two pieces and tie them with cord.";
            case String:return "Join two limbs and add a bowstring.";
            case Weave:return "Stretch fibre between two rails.";
            case Unbind:return "Separate a joint and recover its parts.";
            case Place:return "Position a member at the building site.";
            case Hinge:return "Fit a swinging part to a support.";
            case Guide:return recipeFor(s.target.kind)->action;
            case Basket:return "Weave a basket on dry ground.";
            default:return "Add another recipe.";
        }
    }
    void recipesView(const World& w,const Interface& ui){
        auto& b=ui.bench;auto& inv=w.survival.inv;
        button(ui,ui.searchButton,b.filter.empty()?"Find a recipe...":"Search   "+b.filter,true);
        int count=int(b.visible.size());
        for(int i=b.first();i<std::min(b.first()+b.rows,count);i++){
            auto& key=b.visible[i];
            auto& d=b.book->entries.at(key);
            auto r=ui.recipeCell(i-b.first());
            auto& last=d.steps.back();
            bool active=key==b.key;
            bevel(r,4,active?gold:r.contains(ui.pointer)?mint:slate);
            bevel(r.inset(active?2:1),3,active?0x36443d:0x1c3237);
            icon(resultKind(last),r.x+25,r.cy(),32);
            label(r.x+53,r.cy()+6,d.name,17,active?gold:cream,Body,0,1,0,207);
        }
        button(ui,ui.previousList,"<",b.first()>0);
        button(ui,ui.nextList,">",b.first()+b.rows<count);
        label(625,626,count?std::to_string(1+b.first()/b.rows)+" / "+std::to_string((count+b.rows-1)/b.rows):"0",15,muted,Mono,.5f);
        if(!count||!b.book){
            label(789,181,"No recipes found",25,cream,Book);
            label(789,223,"Clear the search to see all your recipes.",17,mint);
            return;
        }
        auto& d=b.book->entries.at(b.key);
        auto steps=b.book->plan(b.key);
        auto& s=steps.front();
        auto cost=needs(s);
        cap(789,161,d.collection.empty()?"PERSONAL RECIPE":d.collection,gold,223);
        label(1152,161,"v"+std::to_string(d.revision),15,muted,Mono,1);
        label(789,201,d.name,29,cream,Book,0,1,0,363);
        label(789,229,d.author.empty()?d.description:"By "+d.author+"   /   "+d.description,15,muted,Body,0,1,0,363);
        line(789,247,363,1,slate);
        cap(789,276,"STEP 1 OF "+std::to_string(steps.size()),mint);
        label(789,303,purpose(s),17,cream,Body,0,1,0,363);
        for(int i=0;i<int(cost.size());i++){
            auto [item,n]=cost[i];
            auto have=inv.count(item);
            float y=319+i*51;
            bevel({789,y,363,45},4,have>=n?0x203c39:0x352e2a);
            icon(item,815,y+22,32);
            label(844,y+28,itemName(item),17,cream);
            label(1138,y+28,std::to_string(have)+" / "+std::to_string(n),16,have>=n?mint:coral,Mono,1);
        }
        std::string line=inv.has(cost)?"Materials on hand. Check the fit next.":"Gather the missing pieces to do this step.";
        if(s.tool.sharp)line="Needs a sharp edge. Try Knap stone first.";
        if(!b.status.empty()&&(b.status.starts_with("Imported")||b.status.starts_with("Exported")))line=b.status;
        label(789,519,line,16,inv.has(cost)?mint:gold,Body,0,1,0,362);
        button(ui,ui.includeButton,"Add to current draft",!b.following);
        button(ui,ui.followButton,"Start recipe",true,true);
        button(ui,ui.editButton,"Edit a copy",true);
    }
    void controls(const World& w,const Interface& ui){
        auto& b=ui.bench;auto& s=b.cursor;
        bool use=ui.usingTool||b.showResult;
        if(use){
            cap(896,158,"HOW TO USE IT");
            for(int i=0;i<5;i++)button(ui,ui.motionChoice(i),b.modes[i+1],true,i+1==b.motion);
            button(ui,ui.useButton,ui.grip?"Click the model to set grip":"Set grip",true,ui.grip);
            button(ui,ui.returnButton,b.showResult?"View in inventory":"Back to work",true);
            button(ui,ui.anotherButton,b.showResult&&!b.key.empty()?"More recipes":"Work on this piece",true);
            return;
        }
        if(!ui.adjusting||b.grouped()){
            auto& inv=w.survival.inv;
            if(b.following){
                cap(896,158,"THIS STEP");
                icon(resultKind(s),921,200,42);
                label(954,207,s.op==work::Op::Guide?"Assemble":work::verb(s.op),22,cream,Book,0,1,0,195);
                line(896,234,256,1,slate);
                cap(896,264,"HAVE / NEED",muted);
                auto cost=needs(s);
                for(size_t i=0;i<cost.size();i++){
                    auto [kind,n]=cost[i];
                    float y=277+i*46;
                    bevel({896,y,256,40},4,inv.has(kind,n)?0x213b38:0x402e2c);
                    icon(kind,918,y+20,29);
                    label(941,y+26,itemName(kind),16,cream);
                    label(1138,y+26,std::to_string(inv.count(kind))+" / "+std::to_string(n),15,
                        inv.has(kind,n)?mint:coral,Mono,1);
                }
                if(s.tool.sharp)label(896,456,"Use a sharp edge for this step.",15,mint);
                if(b.multiPass())label(896,483,"Repeat to work the same piece.",15,muted);
                if(s.op<=work::Op::Grind)label(896,505,"Drag to move the white outline.",15,muted);
                else if(s.op==work::Op::Bind)label(896,505,"Drag to position the second part.",15,muted);
                else if(b.grouped())label(896,505,"Check the selected materials.",15,muted);
                button(ui,ui.leaveButton,"Browse recipes",true);
            }else{
                cap(896,158,"CHOOSE AN ACTION");
                auto base=inv.find(b.a);
                for(int i=0;i<int(work::Op::Guide);i++)button(ui,ui.operationCell(i),
                    base&&base->matter.iron?work::forgingVerb(work::Op(i)):work::verb(work::Op(i)),true,i==int(s.op));
                line(896,335,256,1,slate);
                auto count=int(b.draft.steps.size())+!b.alreadyAdded();
                bool shaping=s.op<=work::Op::Grind;
                if(shaping){
                    auto r=ui.effortBar;
                    cap(896,364,"STRIKE ENERGY",mint);
                    label(1152,364,std::to_string(int(s.effort))+" J",16,cream,Mono,1);
                    line(r.x,r.cy()-2,r.w,4,slate);
                    line(r.x,r.cy()-2,r.w*s.effort/50,4,gold);
                    bevel({r.x+r.w*s.effort/50-5,r.cy()-10,10,20},3,cream);
                    label(896,424,"Double-click the surface to work it.",15,muted,Body,0,1,0,256);
                }
                int first=std::max(0,count-(shaping?3:5));
                float y0=shaping?454:364;
                cap(896,y0,"DRAFT   /   "+std::to_string(count)+(count==1?" STEP":" STEPS"),muted);
                for(int i=first;i<count;++i){
                    bool active=i==count-1;
                    auto& step=i==int(b.draft.steps.size())?s:b.draft.steps[i];
                    float y=y0+26+(i-first)*39;
                    label(896,y+6,std::to_string(i+1),15,active?gold:muted,Mono);
                    icon(resultKind(step),947,y,27);
                    label(973,y+6,step.target.substance==1+int(cells::Kind::Iron)?work::forgingVerb(step.op):work::verb(step.op),16,active?gold:cream,Body,0,1,0,172);
                }
            }
            if(!b.grouped())button(ui,ui.adjustButton,"Adjust fit and angle",true);
            return;
        }
        cap(896,158,"ADJUSTMENTS");
        button(ui,ui.adjustButton,"Done",true);
        button(ui,ui.gripButton,ui.grip?"Grip on":"Set grip",true,ui.grip);
        button(ui,ui.flipButton,s.placed()?(s.side?"On ground":"At height"):(s.side?"Side B":"Side A"),true);
        std::string settings[]={s.op==work::Op::Weave?std::to_string(s.strands)+" fibres":std::to_string(int(s.effort))+" J",
            "Tilt","Turn","Roll","Depth"};
        for(int i=0;i<5;i++){
            auto m=ui.minus(i);
            button(ui,m,"-",true);button(ui,ui.plus(i),"+",true);
            auto text=settings[i];
            if(i&&i<4)text+="  "+std::to_string(int(roundf(s.angles[i-1]*180/pi)))+" deg";
            if(i==4)text+="  "+std::to_string(int(roundf(s.at.z*1000)))+" mm";
            label(1024,m.cy()+5,text,15,cream,Body,.5f,1,0,161);
        }
        button(ui,ui.sizeButton,"Size 1",true);button(ui,ui.toolSizeButton,"Size 2",s.needsTool());
        bool link=!b.following&&!b.draft.steps.empty();
        button(ui,ui.linkButton,s.target.from<0?"Link 1":"Unlink 1",link);
        button(ui,ui.linkToolButton,s.tool.from<0?"Link 2":"Unlink 2",link&&s.needsTool());
    }
    void workbench(const World& w,const Interface& ui){
        auto& b=ui.bench;auto& s=b.cursor;auto& inv=w.survival.inv;
        auto& job=w.notebook.job;
        auto target=inv.find(b.a);
        bool use=ui.usingTool||b.showResult;
        std::string heading=b.following?(b.guideTitle.empty()?"Recipe":b.guideTitle):
            b.showResult?"Finished":ui.usingTool?"Equip":"Free work";
        label(489,163,heading,23,cream,Book,0,1,0,235);
        if(b.following)label(873,162,std::to_string(job.done.size()+1)+" / "+std::to_string(job.steps.size()),15,mint,Mono,1);
        else if(!use){
            if(b.draft.steps.size())label(750,161,"Step "+std::to_string(b.draft.steps.size()+!b.alreadyAdded()),14,mint,Mono,.5f);
            button(ui,ui.tryButton,"Use",bool(target)&&!b.grouped());
        }
        bool ready=true;
        if(use&&target){
            label(489,207,std::string(itemName(target->item))+"   "+weight(target->grams),21,gold);
            label(489,236,"Trace steps to learn how this piece was made.",15,muted,Body,0,1,0,384);
        }else if(b.grouped()){
            for(int i=0;i<int(b.inputs.size());i++){
                auto& part=b.inputs[i];
                auto obj=inv.find(part.id);
                slot(ui,ui.supplyCell(i),obj,part.kind,obj?slate:coral,true);
                ready&=bool(obj);
            }
        }else for(int i=0;i<2;i++){
            auto& role=i?s.tool:s.target;
            auto obj=inv.find(i?b.b:b.a);
            Rect r=ui.roleCell(i);
            if(i&&!s.needsTool()){
                bevel(r,4,bark);icon(Item::Count,r.x+35,r.cy(),35);
                label(r.x+68,r.cy()+6,"By hand",16,muted);continue;
            }
            ready&=bool(obj);
            auto border=r.contains(ui.pointer)?cream:obj?mint:b.following?coral:gold;
            if(ui.drag.moving&&ui.drag.id){
                auto piece=inv.find(ui.drag.id);
                bool valid=piece&&(i?b.a:b.b)!=piece->id&&(!b.following||job.choose(inv,role,piece->id)==piece);
                border=valid?mint:coral;
            }
            bevel(r,5,border);bevel(r.inset(2),4,0x1d3438);
            if(obj)preview({r.x+7,r.y+8,45,46},obj);
            else icon(role.kind,r.x+30,r.cy(),38,.55f);
            auto name=obj?specimenName(*obj):std::string(itemName(role.kind));
            auto text=obj?weight(obj->grams):role.from>=0?"Step "+std::to_string(role.from+1):
                b.following?(role.sharp?"Need sharp edge":"Missing"):"Model";
            std::string part=i?(s.op==work::Op::Bind?"Attach":s.op==work::Op::Twist||s.op==work::Op::Weave||
                s.op==work::Op::String?"Pair":"Tool"):"Base";
            label(r.x+58,r.y+24,part+" / "+name,15,cream,Body,0,1,0,125);
            label(r.x+58,r.y+46,text,14,border,Body,0,1,0,124);
            bevel({r.x+3,r.y+3,16,16},2,border);
            label(r.x+11,r.y+16,std::to_string(i+1),12,night,Mono,.5f);
        }
        auto view=ui.viewRect(b);
        bevel(view,5,night);
        for(int i=1;i<12;i++)line(view.x+i*32,view.y+2,1,view.h-4,slate,.34f);
        for(int i=1;i<view.h/32;i++)line(view.x+2,view.y+32*i,view.w-4,1,slate,.34f);
        if(b.grouped()&&!b.showResult&&(!ready||s.op==work::Op::Basket)){
            icon(resultKind(s),view.cx(),view.cy()-13,74);
            label(view.cx(),view.cy()+50,purpose(s),15,cream,Body,.5f,1,0,365);
        }else if(b.preview)preview(view,b.preview,0,0,b.zoom);
        button(ui,ui.aimButton,"Aim",!b.grouped()&&!b.showResult,!ui.orbiting&&!ui.grip&&!b.grouped()&&!b.showResult);
        button(ui,ui.orbitButton,"Turn",true,ui.orbiting||(b.showResult&&!ui.grip)||b.grouped());
        button(ui,ui.resetButton,"Reset",true);button(ui,ui.zoomOut,"-",true);button(ui,ui.zoomIn,"+",true);
        std::string hint=ui.grip?"Click the preview to set your grip.":ui.orbiting?"Drag the preview to turn it.":
            use?b.detail:!ready?"Drag a piece to each slot or click one, then its slot.":purpose(s);
        bool forge=inv.find(b.a)&&inv.find(b.a)->matter.iron&&s.op<=work::Op::Grind;
        if(forge&&!use)hint="Aim on the hot iron. Turn to work another face.";
        label(489,546,hint,16,cream,Body,0,1,0,384);
        std::string detail=b.status.empty()?b.detail:b.status;
        if(b.status.empty()&&!use){
            if(s.op==work::Op::Bind&&!inv.has(Item::Cord))detail="Needs 1 cord. Twist two fibres first.";
            if(s.op==work::Op::String)detail="Cord   "+std::to_string(inv.count(Item::Cord))+" / 2";
            if(s.op==work::Op::Weave)detail="Fibre   "+std::to_string(inv.count(Item::Fibre))+" / "+std::to_string(s.strands);
        }
        label(489,571,detail,15,b.status.empty()?mint:gold,Body,0,1,0,384);
        for(auto need:needs(s))if(!inv.has(need.item,need.count))ready=false;
        if(use){
            button(ui,ui.motionButton,b.modes[b.motion],true);button(ui,ui.equipButton,"Equip",true,true);
        }else{
            auto go=s.op==work::Op::Guide?"Make "+std::string(itemName(s.target.kind)):std::string(work::verb(s.op));
            if(forge)go=work::forgingVerb(s.op);
            if(b.multiPass()){
                button(ui,ui.singleButton,go,ready);button(ui,ui.repeatButton,"Repeat passes",ready,true);
            }else button(ui,ui.applyButton,ready?go:"Needs materials",ready,true);
        }
        controls(w,ui);
    }
    void panels(const World& w,const Interface& ui,const std::string& message){
        frame(ui);grid(w,ui);
        if(ui.catalog)recipesView(w,ui);
        else if(ui.working())workbench(w,ui);
        else kit(w,ui);
        if(!message.empty()){
            // A transient message must leave every tab visible and clickable,
            // including at maximum zoom on a widescreen display.
            float y=std::max(viewport.topLeft().y+2,ui.panel.y-30);
            float width=std::min(1000.f,measure(message,16)+34);
            bevel({640-width*.5f,y,width,24},4,night);
            label(640,y+17,message,16,gold,Body,.5f,1,0,width-24);
        }
        if(message.empty()&&!ui.drag.moving&&!ui.mockups()){
            bool right=ui.storing()&&ui.pointer.x>800;
            auto id=ui.idAt(w,ui.pointer,right);
            std::string note;
            if(auto obj=ui.find(w,id,right))
                note=specimenName(*obj)+"   "+weight(obj->grams)+"   "+ui.tag(id);
            if(!ui.working()&&!ui.storing())for(int i=1;i<=4;i++)
                if(ui.quick(i).contains(ui.pointer)&&w.survival.inv.shortcuts[i-1])note="Right-click to unpin";
            if(!note.empty()&&ui.basket<0){
                float width=std::min(365.f,measure(note,15)+24);
                float x=std::min(ui.pointer.x+12,1150-width),y=std::max(126.f,ui.pointer.y-34);
                bevel({x,y,width,26},4,night);
                label(x+12,y+18,note,15,mint,Body,0,1,0,width-24);
            }
        }
        if(ui.drag.moving){
            auto obj=ui.find(w,ui.drag.id,ui.drag.right);
            auto kind=obj?obj->item:ui.drag.model;
            auto p=simd_min(ui.pointer,viewport.bottomRight()-V2{137,55});
            bevel({p.x+8,p.y+8,125,43},5,gold);
            icon(kind,p.x+31,p.y+29,30);
            std::string action=itemName(kind);
            if(obj&&!ui.layering&&!ui.bench.open&&!ui.storing())if(auto other=ui.find(w,ui.idAt(w,ui.pointer));other&&other!=obj){
                auto op=ui.pairing(kind,other->item);
                if(op!=work::Op::Guide)action=op==work::Op::Strike?"Strike":op==work::Op::Bind?"Bind":
                    op==work::Op::Twist?"Twist":op==work::Op::String?"String":"Scrape";
            }
            label(p.x+52,p.y+35,action,15,night,Body,0,1,0,73);
        }
    }
};
}
