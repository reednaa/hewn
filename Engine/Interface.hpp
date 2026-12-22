#pragma once
#include "PanelLayout.hpp"

namespace sw {
enum class PanelAction {None,Search,Save,Size,ToolSize,Share,Rename};
struct Interface : PanelLayout {
    work::Bench bench;
    bool projects=false,wagon=false,layering=false;
    bool open=false,notes=false,hidden=false,locked=false;
    bool axePractice=false,survival=false,homeHints=true;
    bool catalog=false,carried=true,models=false,grip=false,orbiting=false,usingTool=false,adjusting=false;
    int basket=-1,packPage=0,storagePage=0;
    Item selectedModel=Item::Count;
    uint64_t focus=0,pinned=0;
    V2 pointer{-1,-1};
    float rotation=-.72f;
    std::vector<size_t> lineage;
    size_t page=0;
    enum class Gesture {None,Item,Aim,Turn,Inspect,Effort};
    Gesture gesture=Gesture::None;
    struct Drag {
        uint64_t id=0;
        Item model=Item::Count;
        bool right=false,moving=false;
        V2 start{};
    } drag;
    static std::string tag(uint64_t id){
        char code[16];snprintf(code,sizeof(code),"%06X",unsigned(id&0xffffff));
        return code;
    }
    void cancel(){gesture=Gesture::None;drag={};}
    void chooseModel(Item kind){
        selectedModel=kind;
        bench.status=std::string(itemName(kind))+" model selected. Click a slot.";
    }
    void resetInspection(){lineage.clear();page=0;}
    void back(){if(!lineage.empty())lineage.pop_back();page=0;}
    void rotate(float amount){rotation=fmodf(rotation+amount,tau);}
    bool working()const{return bench.open&&!catalog;}
    bool storing()const{return basket>=0&&!bench.open;}
    bool mockups()const{return working()&&models;}
    const Pockets& layout(const World& w,bool right=false)const{
        return right?w.storage.baskets.at(basket).pockets:w.survival.inv.pockets;
    }
    ArtifactRef find(const World& w,uint64_t id,bool right=false)const{
        if(!id)return {};
        if(!right)return w.survival.inv.find(id);
        if(w.storage.valid(basket))for(auto& a:w.storage.baskets[basket].contents)if(a->id==id)return a;
        return {};
    }
    ArtifactRef selected(const World& w)const{return find(w,focus,!carried);}
    ArtifactRef subjectObject(const World& w)const{
        auto object=selected(w);
        for(auto k:lineage){
            if(!object||k>=object->parts.size())break;
            object=object->parts[k];
        }
        return object;
    }
    void select(const World& w,uint64_t id,bool right=false,bool reveal=false){
        if(!find(w,id,right))return;
        if(focus!=id)resetInspection();
        focus=id;carried=!right;
        if(reveal)(right?storagePage:packPage)=std::max(0,layout(w,right).locate(id)/Pockets::pageSize);
    }
    void sync(World& w){
        auto& inv=w.survival.inv;
        inv.arrange();
        packPage=std::clamp(packPage,0,inv.pockets.pages()-1);
        if(!w.storage.valid(basket))basket=-1;
        else{
            auto& box=w.storage.baskets[basket];
            box.pockets.sync(box.contents);
            box.pockets.packing.reconcile(box.contents,true);
            storagePage=std::clamp(storagePage,0,box.pockets.pages()-1);
        }
        if(!inv.find(pinned))pinned=0;
        if(!selected(w)||(!carried&&!storing())){
            resetInspection();focus=0;carried=true;
            for(auto id:inv.pockets.slots)if(id){select(w,id,false,true);break;}
            if(!focus&&storing())for(auto id:layout(w,true).slots)if(id){select(w,id,true,true);break;}
        }
    }
    void show(World& w,int storage=-1){
        if(w.housing.active)w.housing.toggle();
        w.actions.release();w.tool.tipping=false;w.meadow.mower.powered=false;
        open=true;notes=false;projects=false;bench.open=catalog=false;cancel();
        resetInspection();pinned=0;rotation=-.72f;pointer={-1,-1};
        basket=storage;storagePage=0;sync(w);
    }
    void close(){cancel();bench.open=catalog=open=notes=false;basket=-1;}
    void inventory(World& w){
        projects=false;bench.open=catalog=false;models=false;sync(w);
        if(bench.showResult)select(w,bench.a,false,true);
    }
    void library(World& w){
        if(bench.key.empty()&&bench.filter.empty())bench.key="field.Stone@1";
        projects=false;bench.open=catalog=true;bench.list();sync(w);
    }
    void workView(World& w){
        projects=false;catalog=false;models=grip=orbiting=usingTool=adjusting=false;selectedModel=Item::Count;
        bench.open=true;
        if(w.notebook.job.active())bench.show(w);
        else if(!bench.preview&&bench.draft.steps.empty())bench.fresh(w);
        else if(bench.showResult&&!w.survival.inv.find(bench.a))bench.fresh(w);
        else bench.refresh(w);
        sync(w);
    }
    void follow(World& w,bool start){
        if(bench.key.empty())return;
        bench.edit(w,start);workView(w);models=!start;
    }
    void newWork(World& w,ArtifactRef obj={}){
        bench.fresh(w,obj);workView(w);
    }
    void cycleObject(World& w,int delta){
        auto p=selected(w);if(!p)return;
        auto list=carried?w.survival.inv.of(p->item):w.storage.baskets[basket].of(p->item);
        int i=int(std::find(list.begin(),list.end(),p)-list.begin());
        int n=int(list.size());
        select(w,list[(i+delta+n)%n]->id,!carried,true);
    }
    void navigate(World& w,int x,int y){
        auto& grid=layout(w,!carried);
        int i=grid.locate(focus),n=grid.pages()*Pockets::pageSize;
        for(int k=0;k<n;k++){
            i=(i+x+Pockets::columns*y+n)%n;
            if(grid.at(i)){select(w,grid.at(i),!carried,true);return;}
        }
    }
    void toggleSide(const World& w){
        if(!storing())return;
        for(auto id:layout(w,carried).slots)if(id){select(w,id,carried,true);break;}
    }
    static bool canUnlash(Item item){
        return item==Item::Assembly||item==Item::Bow||item==Item::Axe||item==Item::Pick||item==Item::Spade||item==Item::Pack;
    }
    void unlash(World& w){
        if(storing()||!carried||!lineage.empty())return;
        auto obj=selected(w);
        if(w.actions.unlash(w,obj)){pinned=0;sync(w);select(w,obj->parts[0]->id,false,true);}
    }
    void pairBranch(World& w){
        auto obj=selected(w);
        if(!obj||obj->item!=Item::Stick)return;
        if(pinned==obj->id){pinned=0;return;}
        if(pinned){
            auto& inv=w.survival.inv;
            newWork(w,inv.find(pinned));
            bench.operation(w,work::Op::String);
            bench.assign(w,1,obj);bench.refresh(w);pinned=0;
        }else{pinned=obj->id;cycleObject(w,1);}
    }
    static ArtifactRef shortcut(const Inventory& inv,int slot){
        if(slot<=0||slot>4)return {};
        auto obj=inv.find(inv.shortcuts[slot-1]);
        return obj&&obj!=inv.hauled()?obj:inv.find(belt[slot]);
    }
    static bool equip(World& w,const ArtifactRef& obj){
        auto& inv=w.survival.inv;
        if(!obj||obj==inv.hauled())return false;
        if(obj->item==Item::Arrow&&inv.has(Item::Bow)){
            if(!w.actions.equip(w,Item::Bow))return false;
            inv.prefer(obj->id);
            return true;
        }
        if(slotFor(obj->item)>0){
            if(w.tool.busy()||w.tool.load.volume()){
                w.actions.flash("Finish using the spade first");return false;
            }
            inv.prefer(obj->id);
            return w.actions.equip(w,obj->item);
        }
        return w.actions.useObject(w,obj,Motion::Swing,work::nearest(*obj,obj->grip));
    }
    static bool quickUse(World& w,int slot){
        auto object=shortcut(w.survival.inv,slot);
        return object?equip(w,object):w.actions.equip(w,belt[slot]);
    }
    void place(World& w,ArtifactRef obj){
        if(!obj)return;
        auto& inv=w.survival.inv;
        if(obj->item==Item::Cord||obj->item==Item::Fibre){
            w.actions.flash("Weave or bind loose strands before building");return;
        }
        if(!w.actions.buildMode(w))return;
        auto& h=w.housing;
        h.freeBuild=true;h.hinged=false;h.tilt={};h.selectedMember=obj->id;
        auto& stock=inv.stock();
        h.choiceIndex=obj==inv.hauled()?0:int(bool(inv.hauled()))+int(std::find(stock.begin(),stock.end(),obj)-stock.begin());
        close();
    }
    void transfer(World& w,bool all=false,int destination=-1,int turn=0){
        auto& st=w.storage;auto& inv=w.survival.inv;
        auto obj=selected(w);if(!storing()||!obj)return;
        bool deposit=carried;
        auto kind=obj->item;
        if(deposit&&obj==inv.hauled()){w.actions.flash("Set the timber down first");return;}
        bool held=deposit&&kind==w.actions.held&&(all||obj==inv.find(kind));
        if(held&&(w.tool.busy()||w.tool.load.volume()||w.actions.swing>0)){
            w.actions.flash("Finish using the tool first");return;
        }
        auto& to=deposit?st.baskets[basket].pockets:inv.pockets;
        auto planned=to.packing;
        if(destination>=0&&!planned.move(obj,destination,turn)){
            w.actions.flash("That shape won't fit here");return;
        }
        int qty=all?st.transferLimit(basket,inv,kind,deposit):1;
        if(st.move(basket,inv,kind,deposit?qty:-qty,all?0:obj->id)){
            if(held)w.actions.equip(w,Item::Count);
            w.actions.sound(Cue::Pickup);
            sync(w);
            if(destination>=0)to.packing=std::move(planned);
            select(w,obj->id,deposit,true);
        }
        w.actions.flash(st.feedback);
    }
    void primary(World& w,bool all=false){
        if(storing()){transfer(w,all);return;}
        auto obj=selected(w);if(!obj)return;
        if(slotFor(obj->item)>0){if(equip(w,obj))close();}
        else if(obj->item==Item::Stick&&w.survival.inv.has(Item::Stick,2))pairBranch(w);
        else newWork(w,obj);
    }
    void discard(World& w,Eye e,bool all){
        auto obj=selected(w);
        if(!open||!carried||storing()||!obj||!lineage.empty())return;
        Item item=obj->item;
        w.actions.discard(w,e,{item,all?w.survival.inv.count(item):1},all?0:obj->id);
        sync(w);
    }
    void apply(World& w,Eye eye,bool repeat){
        auto& b=bench;
        if(b.showResult)return;
        b.apply(w,eye,repeat);
        models=usingTool=grip=orbiting=false;
        sync(w);
        if(b.showResult){
            adjusting=false;
            select(w,b.a,false,true);
            if(auto result=w.survival.inv.find(b.a)){
                if(result->item==Item::Assembly)b.cursor.grip=result->grip;
                b.motion=result->item==Item::Bow?5:result->item==Item::Spade?4:1;
            }
        }
        b.refresh(w);
    }
    void undo(World& w){
        auto& b=bench;
        if(b.draft.steps.empty()||b.following)return;
        b.cursor=b.draft.steps.back();b.draft.steps.pop_back();b.recorded=false;
        b.a=b.b=0;b.showResult=false;b.gather(w.survival.inv);b.status="Last step reopened";
    }
    void link(bool second){
        auto& b=bench;
        if(b.following||b.grouped()||b.draft.steps.empty()||(second&&!b.cursor.needsTool()))return;
        auto& role=second?b.cursor.tool:b.cursor.target;
        role.from=role.from<0?int(b.draft.steps.size())-1:-1;
        (second?b.b:b.a)=0;
        b.status=role.from<0?"Link removed":"Linked to step "+std::to_string(role.from+1);
    }
    void adjust(int index,int d){
        auto& s=bench.cursor;
        if(index==0){
            if(s.op==work::Op::Weave)s.strands=std::clamp(s.strands+d,2,40);
            else s.effort=std::clamp(s.effort+d,1.f,50.f);
        }else if(index==4)s.at.z+=d*.006f;
        else s.angles[index-1]+=d*pi/24;
    }
    int socketAt(V2 p)const{
        if(!working()||bench.showResult||usingTool)return -1;
        if(bench.grouped()){
            for(int i=0;i<int(bench.inputs.size());i++)if(supplyCell(i).contains(p))return i;
        }else for(int i=0;i<=int(bench.cursor.needsTool());i++)if(roleCell(i).contains(p))return i;
        return -1;
    }
    static Rect viewRect(const work::Bench& b){
        auto r=previewWork;
        if(b.grouped()&&!b.showResult&&b.inputs.size()>7){r.y+=62;r.h-=62;}
        return r;
    }
    int tileAt(V2 p,bool right)const{
        for(int i=0;i<Pockets::pageSize;i++)if(cell(i,right).contains(p))return i;
        return -1;
    }
    int indexAt(V2 p,bool right)const{
        int i=tileAt(p,right);
        return i<0?-1:i+(right?storagePage:packPage)*Pockets::pageSize;
    }
    static constexpr int outside=-99;
    int packAt(const World& w,V2 p,bool right=false)const{
        auto& pack=layout(w,right).packing;
        for(int at=right?0:PackingLayout::tow;at<pack.cols*pack.rows;at++)
            if(packCell(pack,at,right).contains(p))return at;
        return outside;
    }
    uint64_t idAt(const World& w,V2 p,bool right=false)const{
        if(bench.open)return layout(w,right).at(indexAt(p,right));
        int at=packAt(w,p,right);
        if(at==PackingLayout::tow&&w.survival.inv.hauled())return w.survival.inv.hauled()->id;
        return layout(w,right).packing.top(at);
    }
    static work::Op pairing(Item a,Item b){
        using enum Item;
        if(a==Fibre&&b==Fibre)return work::Op::Twist;
        if(a==Stone&&b==Stone)return work::Op::Strike;
        if(a==Stick&&b==Stick)return work::Op::String;
        if(a==Stone&&(b==Stick||b==Log))return work::Op::Scrape;
        if((a==Stick||a==Log||a==Assembly)&&(b==Stone||b==Assembly))return work::Op::Bind;
        return work::Op::Guide;
    }
    void combine(World& w,ArtifactRef source,ArtifactRef dest){
        auto op=pairing(source->item,dest->item);
        if(op==work::Op::Bind)std::swap(source,dest);
        newWork(w,dest);
        bench.b=source->id;
        bench.cursor.tool={source->item};
        bench.operation(w,op);
        bench.refresh(w);
    }
    PackingLayout::Entry landing(const World& w,const Drag& d,int to,bool right)const{
        auto& src=layout(w,d.right).packing;
        auto& dst=layout(w,right).packing;
        auto e=src.find(d.id);
        if(!e)return {0,outside};
        auto result=*e;
        result.at=to;
        if(to<0)return result;
        int from=packAt(w,d.start,d.right);
        auto obj=find(w,d.id,d.right);
        for(int i=0;i<4;i++){
            auto trial=*e;
            trial.turn=(trial.turn+i)%4;
            if(i)trial.shape=PackingLayout::project(*obj,trial.turn);
            if(trial.shape.cells.empty())continue;
            int offset=trial.shape.cells.front();
            int dx=offset%trial.shape.w,dy=offset/trial.shape.w;
            if(!i&&e->at>=0&&src.covers(*e,from)){
                dx=from%src.cols-e->at%src.cols;dy=from/src.cols-e->at/src.cols;
            }
            int x=to%dst.cols-dx,y=to/dst.cols-dy;
            trial.at=x<0||y<0?outside:x+y*dst.cols;
            if(!i)result=trial;
            if(dst.fits(trial))return trial;
        }
        return result;
    }
    void changePage(const World& w,bool right,int d){
        int& pageNo=right?storagePage:packPage;
        pageNo=std::clamp(pageNo+d,0,layout(w,right).pages()-1);
    }
    void scroll(World& w,V2 pos,float delta){
        if(!delta)return;
        int d=delta>0?-1:1;
        if(pos.x<477||(storing()&&pos.x>800)){
            if(!mockups())changePage(w,pos.x>800,d);
        }else if(catalog)bench.browse(d);
        else if(working()&&viewRect(bench).contains(pos)){
            bench.zoom=std::clamp(bench.zoom*expf(.02f*delta),.35f,6.f);bench.refresh(w);
        }else if(!storing())rotate(delta*.031f);
    }
    void assign(World& w,int index,const Drag& held){
        if(held.right)return;
        if(bench.assign(w,index,find(w,held.id),held.model))selectedModel=Item::Count;
        bench.refresh(w);
    }
    void release(World& w,Eye eye,V2 p,bool twice=false,bool all=false){
        pointer=p;
        auto held=drag;
        bool item=gesture==Gesture::Item;
        cancel();
        if(!item||!open)return;
        auto obj=find(w,held.id,held.right);
        if(!held.moving&&simd_distance(p,held.start)<5){
            if(validItem(held.model)){
                chooseModel(held.model);return;
            }
            if(!obj)return;
            select(w,held.id,held.right);
            if(!held.right&&!bench.open&&!storing()&&obj->item==Item::Arrow&&w.actions.held!=Item::Arrow)
                w.survival.inv.prefer(obj->id);
            if(twice&&!bench.open)primary(w,all);
            return;
        }
        if(int index=socketAt(p);index>=0){assign(w,index,held);return;}
        if(!obj)return;
        if(working()&&previewWork.contains(p)&&!bench.grouped()&&!bench.showResult&&!usingTool){
            assign(w,bench.cursor.needsTool()&&bench.a&&bench.a!=held.id?1:0,held);return;
        }
        if(!held.right&&workTab.contains(p)){newWork(w,obj);return;}
        bool right=storing()&&p.x>800;
        if(!bench.open){
            int at=packAt(w,p,right);
            if(at!=outside){
                auto& pack=(right?w.storage.baskets[basket].pockets:w.survival.inv.pockets).packing;
                auto other=find(w,pack.top(at),right);
                auto dest=landing(w,held,at,right);
                select(w,held.id,held.right);
                if(!storing()&&!layering&&!all&&other&&other!=obj&&pairing(obj->item,other->item)!=work::Op::Guide)
                    combine(w,obj,other);
                else if(held.right!=right){
                    if(dest.at>=0)transfer(w,false,dest.at,dest.turn);
                    else w.actions.flash("Choose a space on the grid");
                }else if(auto e=pack.find(held.id);!e||!pack.move(obj,dest.at,dest.turn))
                    w.actions.flash("No room there. Try rotating the piece.");
                return;
            }
        }
        int to=bench.open?indexAt(p,right):-1;
        if(to>=0&&!mockups()){
            if(held.right==right){
                auto& grid=right?w.storage.baskets[basket].pockets:w.survival.inv.pockets;
                grid.move(held.id,to);sync(w);select(w,held.id,right,true);
            }else{
                select(w,held.id,held.right);transfer(w,false,to);
            }
            return;
        }
        if(working())return;
        if(storing()){
            if(storeButton.contains(p)){select(w,held.id,held.right);transfer(w);}
            return;
        }
        for(int i=1;i<=4;++i)if(quick(i).contains(p)){
            w.survival.inv.pin(i-1,held.id);return;
        }
        if(catalog)return;
        if(projects){
            if(p.x>478){
                auto& shop=w.industry;
                int op=(wagon?shop.cart.complete():shop.hearth.complete())?(!wagon&&obj->item==Item::Stick?1:2):0;
                w.actions.flash(shop.act(w,eye,wagon,op,obj));sync(w);
            }
            return;
        }
        if(makeButton.contains(p))newWork(w,obj);
        else if(putButton.contains(p)){if(equip(w,obj))close();}
        else if(placeButton.contains(p))place(w,obj);
        else if(dropButton.contains(p)){select(w,held.id);discard(w,eye,false);}
        else if(throwButton.contains(p)&&w.actions.cast(w,eye,obj))close();
    }
    void effort(World& w,V2 p){
        bench.cursor.effort=std::clamp(roundf(50*(p.x-effortBar.x)/effortBar.w),1.f,50.f);
        bench.status.clear();bench.refresh(w);
    }
    void move(World& w,V2 p,V2 delta,bool mark){
        pointer=p;
        if(gesture==Gesture::Effort)effort(w,p);
        else if(gesture==Gesture::Item){
            if(simd_distance(p,drag.start)>=5)drag.moving=true;
        }else if(gesture==Gesture::Inspect)rotate(delta.x*.016f);
        else if(gesture==Gesture::Turn){
            bench.orbit+=V3{delta.y,delta.x,0}*.013f;bench.refresh(w);
        }else if(gesture==Gesture::Aim&&previewWork.contains(p)){
            bench.point(w,p,mark||grip);bench.refresh(w);
        }
    }
    void kitClick(World& w,Eye e,V2 p,bool all){
        if(storing()){
            if(storeButton.contains(p)||storeAllButton.contains(p))transfer(w,all||storeAllButton.contains(p));
            else if(dismantleButton.contains(p)&&w.storage.target(w,e)==basket){
                if(w.storage.dismantle(w,e,w.survival.inv)){w.actions.sound(Cue::Knock);close();}
                w.actions.flash(w.storage.feedback);
            }
            return;
        }
        for(int i=0;i<5;i++)if(quick(i).contains(p)){
            if(quickUse(w,i))close();
            return;
        }
        auto obj=selected(w);
        if(!obj){
            if(makeButton.contains(p))library(w);
            return;
        }
        if(previousObject.contains(p)||nextObject.contains(p))cycleObject(w,previousObject.contains(p)?-1:1);
        else if(previewBox.contains(p))gesture=Gesture::Inspect;
        else if(turnButton.contains(p))rotate(.72f);
        else if(parentButton.contains(p))back();
        else if(moreButton.contains(p)){
            auto parts=subjectObject(w)->parts.size();
            if(parts>6)page=(page+6)%((parts+5)/6*6);
        }else if(unlashButton.contains(p))unlash(w);
        else if(pairButton.contains(p)&&lineage.empty())pairBranch(w);
        else if(lineage.empty()&&makeButton.contains(p))newWork(w,obj);
        else if(lineage.empty()&&putButton.contains(p)){if(equip(w,obj))close();}
        else if(lineage.empty()&&placeButton.contains(p))place(w,obj);
        else if(dropButton.contains(p))discard(w,e,all);
        else if(lineage.empty()&&throwButton.contains(p)){if(w.actions.cast(w,e,obj))close();}
        else for(int i=0;i<6;i++)if(partCell(i).contains(p)&&i+page<subjectObject(w)->parts.size()){
            lineage.push_back(i+page);page=0;break;
        }
    }
    std::string suggestion()const{
        if(!bench.showResult||!bench.book)return {};
        if(axePractice){
            if(bench.cursor.op==work::Op::Strike)return "field.Cord@1";
            if(bench.cursor.op==work::Op::Twist)return "field.hatchet@1";
        }
        switch(bench.cursor.op){
            case work::Op::Strike:return "field.stake@1";
            case work::Op::Twist:return "field.hatchet@1";
            default:return {};
        }
    }
    PanelAction workClick(World& w,Eye e,V2 p,bool mark){
        using enum PanelAction;
        auto& b=bench;
        auto& s=b.cursor;
        if(int index=socketAt(p);index>=0){
            if(mockups()){
                if(validItem(selectedModel))assign(w,index,{0,selectedModel});
                else b.status="Choose a model on the left first";
            }else if(auto obj=selected(w))assign(w,index,{obj->id});
            return None;
        }
        if(b.following&&p.x<477&&p.y>500)return None;
        if(b.showResult&&workMore.contains(p)){newWork(w,w.survival.inv.find(b.a));return None;}
        if(b.showResult&&nextRecipe.contains(p)){
            if(!suggestion().empty()){
                b.filter.clear();b.key=suggestion();b.list();follow(w,true);
            }
            return None;
        }
        if(addButton.contains(p)&&!b.following&&!b.showResult)b.append(false);
        else if(undoButton.contains(p)&&!b.showResult)undo(w);
        else if(learnButton.contains(p)){
            b.learn(w,e);usingTool=false;
        }else if(saveButton.contains(p)){
            if(b.showResult){
                b.learn(w,e);
                if(b.showResult)return None;
                b.refresh(w);
            }
            return Save;
        }else if(modelButton.contains(p)&&!b.following&&!b.showResult&&!b.grouped())models=true;
        else if(realButton.contains(p))models=false;
        else if(resetButton.contains(p)){b.zoom=1;b.orbit={};}
        else if(aimButton.contains(p)){orbiting=grip=false;}
        else if(orbitButton.contains(p)){orbiting=true;grip=false;}
        else if(zoomIn.contains(p)||zoomOut.contains(p))b.zoom=std::clamp(b.zoom*(zoomIn.contains(p)?1.25f:.8f),.35f,6.f);
        else if(viewRect(b).contains(p)){
            gesture=orbiting||(b.showResult&&!grip&&!mark)||(!b.showResult&&b.grouped())?Gesture::Turn:Gesture::Aim;
            if(gesture==Gesture::Aim)b.point(w,p,grip||mark);
        }else if(b.showResult||usingTool){
            if(motionButton.contains(p))b.motion=b.motion%5+1;
            else if(equipButton.contains(p)){
                auto obj=w.survival.inv.find(b.a);
                if(obj&&w.actions.useObject(w,obj,Motion(b.motion),work::nearest(*obj,s.grip)))close();
                else b.status="Choose an object you can use";
            }else if(useButton.contains(p)){grip=!grip;orbiting=false;}
            else if(returnButton.contains(p)){if(b.showResult)inventory(w);else usingTool=false;}
            else if(anotherButton.contains(p)){
                if(!b.key.empty()&&b.showResult)library(w);
                else newWork(w,w.survival.inv.find(b.a));
            }else for(int i=0;i<5;i++)if(motionChoice(i).contains(p))b.motion=i+1;
        }else if(applyButton.contains(p))apply(w,e,b.multiPass()&&repeatButton.contains(p));
        else if(!b.following&&tryButton.contains(p)&&!b.grouped()&&b.a)usingTool=true;
        else if(b.following&&!adjusting&&leaveButton.contains(p)){library(w);return None;}
        else if(adjustButton.contains(p)&&!b.grouped())adjusting=!adjusting;
        else if(adjusting&&!b.grouped()){
            if(gripButton.contains(p)){grip=!grip;orbiting=false;}
            else if(flipButton.contains(p))s.side=1-s.side;
            else if(sizeButton.contains(p))return Size;
            else if(toolSizeButton.contains(p)&&s.needsTool())return ToolSize;
            else if(linkButton.contains(p))link(false);
            else if(linkToolButton.contains(p))link(true);
            else for(int i=0;i<5;i++)if(minus(i).contains(p)||plus(i).contains(p))adjust(i,plus(i).contains(p)?1:-1);
        }
        b.refresh(w);
        return None;
    }
    static Rect motionChoice(int i){return {896,175+i*58.f,256,50};}
    PanelAction press(World& w,Eye e,V2 p,bool twice=false,bool alt=false,bool all=false,bool mark=false){
        using enum PanelAction;
        cancel();pointer=p;
        auto& b=bench;
        if(closeButton.contains(p)){close();return None;}
        if(!open)return None;
        if(alt){
            if(working()&&viewRect(b).contains(p))gesture=Gesture::Turn;
            else if(!working()&&!storing()){
                for(int i=1;i<=4;i++)if(quick(i).contains(p))w.survival.inv.pin(i-1,0);
                auto id=idAt(w,p);
                if(id&&!b.open){select(w,id);discard(w,e,all);}
            }
            return None;
        }
        if(kitTab.contains(p)){basket=-1;inventory(w);return None;}
        if(storageTab.contains(p)){inventory(w);projects=basket<0;return None;}
        if(bookTab.contains(p)){library(w);return None;}
        if(workTab.contains(p)){workView(w);return None;}
        if(!b.open&&basket<0&&combineToggle.contains(p)){layering=!layering;return None;}
        if(newButton.contains(p)){newWork(w);return None;}
        if(shareButton.contains(p)){if(!b.open)library(w);return Share;}
        for(int i=0;i<=int(storing());i++){
            bool right=i==1;
            if(!bench.open){
                auto& pack=(right?w.storage.baskets[basket].pockets:w.survival.inv.pockets).packing;
                auto obj=selected(w);
                for(int k=0;k<3;k++)if(packOption(k,right).contains(p)){
                    if(!obj||right==carried)return None;
                    if(k==0&&!pack.rotate(obj))w.actions.flash("Make space for the rotated piece");
                    if(k==1){
                        auto e=pack.find(focus);
                        if(!e)return None;
                        int at=pack.first(*e);
                        auto& list=pack.entries;
                        auto i=std::find_if(list.begin(),list.end(),[&](auto& row){return pack.covers(row,at);});
                        std::rotate(i,i+1,list.end());select(w,pack.top(at),right);
                    }
                    if(k==2&&!right&&obj!=w.survival.inv.hauled())return Rename;
                    return None;
                }
                if(packAt(w,p,right)==outside)continue;
                if(auto id=idAt(w,p,right)){gesture=Gesture::Item;drag={id,Item::Count,right,false,p};}
                return None;
            }
            if(pager(true,right).contains(p)||pager(false,right).contains(p)){
                if(!working())changePage(w,right,pager(true,right).contains(p)?1:-1);
                if(!working())return None;
            }
            int index=indexAt(p,right);
            if(index<0)continue;
            if(mockups()){
                int k=tileAt(p,false);
                if(k<itemCount){gesture=Gesture::Item;drag={0,Item(k),false,false,p};}
                return None;
            }
            auto id=layout(w,right).at(index);
            if(!id)return None;
            gesture=Gesture::Item;drag={id,Item::Count,right,false,p};
            return None;
        }
        if(catalog){
            for(int i=0;i<5;i++)if(quick(i).contains(p)){kitClick(w,e,p,all);return None;}
            if(searchButton.contains(p))return Search;
            if(previousList.contains(p)||nextList.contains(p)){
                int n=int(b.visible.size());
                if(n)b.key=b.visible[std::clamp(b.first()+(previousList.contains(p)?-b.rows:b.rows),0,((n-1)/b.rows)*b.rows)];
            }else if(followButton.contains(p))follow(w,true);
            else if(editButton.contains(p))follow(w,false);
            else if(includeButton.contains(p)&&!b.key.empty()&&!b.following){
                b.append(true);workView(w);
            }else for(int i=0;i<b.rows&&i+b.first()<int(b.visible.size());i++)if(recipeCell(i).contains(p)){
                b.key=b.visible[i+b.first()];b.status.clear();
                if(twice)follow(w,true);
                break;
            }
            return None;
        }
        if(working()){
            if(!mockups()&&layout(w).pages()>1&&(workPager(false).contains(p)||workPager(true).contains(p))){
                changePage(w,false,workPager(true).contains(p)?1:-1);return None;
            }
            if(!b.showResult&&!usingTool&&!b.following&&!adjusting)for(int i=0;i<int(work::Op::Guide);i++){
                if(!operationCell(i).contains(p))continue;
                b.operation(w,work::Op(i));b.refresh(w);return None;
            }
            bool shaping=!b.showResult&&!usingTool&&b.cursor.op<=work::Op::Grind;
            if(shaping&&!b.following&&!adjusting&&effortBar.contains(p)){
                gesture=Gesture::Effort;effort(w,p);return None;
            }
            auto response=workClick(w,e,p,mark);
            if(twice&&shaping&&!mockups()&&!grip&&!mark&&gesture==Gesture::Aim&&b.status.empty()){
                cancel();apply(w,e,false);
            }
            return response;
        }
        if(projects&&p.x>478){
            for(bool mode:{false,true})if(siteTab(mode).contains(p)){wagon=mode;return None;}
            for(int i=0;i<7;i++)if(siteAction(i).contains(p)){
                auto& shop=w.industry;
                bool ready=wagon?shop.cart.complete():shop.hearth.complete();
                if((!ready&&i!=0&&i!=5)||(ready&&i==0)||(wagon&&(i==6||i==4)))break;
                auto msg=shop.act(w,e,wagon,i,selected(w));
                w.actions.flash(msg);sync(w);
                if(!wagon&&i==4&&shop.hearth.charge.empty())if(auto a=w.survival.inv.find(Item::Stone))select(w,a->id);
                return None;
            }
            return None;
        }
        kitClick(w,e,p,all);
        return None;
    }
};
}
