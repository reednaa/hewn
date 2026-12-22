#pragma once
#include "Workbench.hpp"

namespace sw {
struct Rect {
    float x,y,w,h;
    float cx()const{return x+w*.5f;}
    float cy()const{return y+h*.5f;}
    bool contains(V2 p)const{return p.x>=x&&p.y>=y&&p.x<x+w&&p.y<y+h;}
    Rect inset(float n)const{return {x+n,y+n,w-2*n,h-2*n};}
};
struct Interface {
    work::Bench bench;
    bool open=false,notes=false,carried=false,hidden=false,locked=false;
    int recipe=0,slot=0,basket=-1;
    V2 pointer{-1,-1};
    float rotation=-.72f;
    uint64_t pinned=0;
    std::vector<size_t> lineage;
    size_t page=0;
    static constexpr Rect previousObject{586,205,45,40},nextObject{1090,205,45,40};
    static constexpr Rect turnButton{586,574,114,55},parentButton{708,574,112,55};
    static constexpr Rect makeButton{828,574,147,55},moreButton{982,574,154,55};
    static Rect partCell(int k){return {float(586+111*k),473,105,79};}
    static Rect needCell(int k){return {float(586+185*k),469,176,65};}
    static std::string tag(uint64_t id){
        char code[16];snprintf(code,sizeof(code),"%06X",unsigned(id&0xffffff));
        return code;
    }
    void resetInspection(){lineage.clear();page=0;}
    void chooseSlot(int i,bool left=true){
        resetInspection();
        slot=i;carried=left;
    }
    Stock choices(const World& w)const{
        Item item=Item(slot);
        if(carried)return w.survival.inv.of(item);
        if(w.storage.valid(basket))return workshop::of(w.storage.baskets[basket].contents,item);
        return {};
    }
    bool pairing(const Stock& list)const{
        return basket<0&&carried&&slot==int(Item::Stick)&&list.size()>=2&&list[0]->id==pinned;
    }
    ArtifactRef selected(const World& w)const{
        auto list=choices(w);
        if(list.empty())return {};
        return list[pairing(list)?1:0];
    }
    ArtifactRef subjectObject(const World& w)const{
        auto object=selected(w);
        for(auto k:lineage){
            if(!object||k>=object->parts.size())break;
            object=object->parts[k];
        }
        return object;
    }
    void cycleObject(World& w,int delta){
        Stock options=choices(w);
        if(options.size()<2)return;
        auto& inv=w.survival.inv;
        if(carried&&Item(slot)==Item::Log&&inv.hauled()){
            w.actions.flash("Release the hauled timber first");return;
        }
        if(carried&&Item(slot)==w.actions.held&&(w.tool.busy()||w.tool.load.volume()||w.actions.swing>0)){
            w.actions.flash("Finish using the tool first");return;
        }
        bool pair=pairing(options);
        if(pair)options.erase(options.begin());
        auto current=options[0];
        std::sort(options.begin(),options.end(),[](auto& l,auto& r){return l->id<r->id;});
        int index=int(std::find(options.begin(),options.end(),current)-options.begin());
        auto next=options[(index+delta+int(options.size()))%int(options.size())];
        if(carried){
            inv.prefer(next->id);
            if(pair)inv.prefer(pinned);
        }else w.storage.prefer(basket,next->id);
        resetInspection();
    }
    static bool canUnlash(Item item){
        return item==Item::Assembly||item==Item::Bow||item==Item::Axe||item==Item::Pick||item==Item::Spade||item==Item::Pack;
    }
    bool unlash(World& w){
        if(basket>=0||!carried||!lineage.empty())return false;
        auto joint=selected(w);
        if(!w.actions.unlash(w,joint))return false;
        pinned=0;
        chooseSlot(int(joint->parts[0]->item));
        return true;
    }
    void pairBranch(World& w){
        auto objects=choices(w);
        if(objects.size()<2||slot!=int(Item::Stick)||!carried)return;
        pinned=pairing(objects)?0:objects[0]->id;
        resetInspection();
    }
    void toggleSide(){carried=!carried;resetInspection();}
    void back(){if(!lineage.empty())lineage.pop_back();page=0;}
    void rotate(float amount){rotation=fmodf(rotation+amount,tau);}

    static constexpr float width=1280.f,height=720.f;
    static constexpr Rect panel{106,58,1068,604};
    static constexpr Rect craftButton{954,574,182,55};
    static constexpr Rect putButton{143,574,181,55};
    static constexpr Rect dropButton{332,574,191,55};
    static constexpr Rect closeButton{1088,78,56,44};
    static Rect cell(int index,bool right=false){
        return {float((right?653:143)+(index%4)*(right?122:96)),
                float(203+94*(index/4)),right?115.f:90.f,88.f};
    }
    static Rect recipeCell(int index){
        return {float(586+278*(index%2)),float(202+53*(index/2)),272.f,47.f};
    }
    static V2 logical(V2 mouse,V2 view){
        float scale=std::min(view.x/width,view.y/height);
        return (mouse-view*.5f)/scale+V2{width,height}*.5f;
    }
    Item subject()const{return recipes[recipe].item;}
    void show(World& w,int storage=-1){
        if(w.housing.active)w.housing.toggle();
        w.actions.release();
        w.tool.tipping=false;
        w.meadow.mower.powered=false;
        open=true;notes=false;resetInspection();pinned=0;rotation=-.72f;
        pointer={-1,-1};basket=storage;carried=storage>=0;
    }
    void close(){bench.open=false;open=notes=false;basket=-1;}
    void navigate(int x,int y){
        if(!open)return;
        if(carried||basket>=0)chooseSlot((slot+x+4*y+itemCount)%itemCount,carried);
        else recipe=(recipe+x+2*y+int(recipes.size()))%int(recipes.size());
    }
    template<class W>
    void transfer(W& w,bool deposit,bool all){
        if constexpr(requires{w.storage.baskets;}){
            auto& st=w.storage;
            auto& inv=w.survival.inv;
            if(!st.valid(basket))return;
            Item item=Item(slot);
            if(deposit&&w.actions.held==item&&(w.tool.busy()||w.tool.load.volume())){
                w.actions.flash("Empty the spade first");return;
            }
            int qty=1;
            if(all)qty=st.transferLimit(basket,inv,item,deposit);
            if(st.move(basket,inv,item,deposit?qty:-qty)){
                if(item==w.actions.held&&!inv.has(item))w.actions.equip(w,Item::Count);
                w.actions.sound(Cue::Pickup);
            }
            w.actions.flash(st.feedback);
        }
    }
    void primary(World& w,bool all=false){
        if(!open)return;
        if(basket>=0){transfer(w,carried,all);return;}
        if(carried){
            Item item=Item(slot);
            if(slotFor(item)>0&&w.actions.equip(w,item))close();
            else if(item==Item::Stick&&w.survival.inv.has(item,2))pairBranch(w);
            else if(slotFor(item)<0)w.actions.flash(w.survival.guidance(item));
        }else bench.guide(w,itemName(subject()));
    }
    void discard(World& w,Eye e,bool all){
        if(!open||!carried||basket>=0)return;
        Item item=Item(slot);
        int n=all?w.survival.inv.count(item):1;
        if(!w.survival.inv.has(item)||n<=0){w.actions.flash("Nothing in this slot");return;}
        if(pinned&&item==Item::Stick){
            if(auto second=selected(w))w.survival.inv.prefer(second->id);
            pinned=0;
        }
        resetInspection();
        w.actions.discard(w,e,{item,n});
    }
    void click(World& w,Eye e,V2 p,bool twice,bool alternate,bool all){
        pointer=p;
        if(notes||closeButton.contains(p)){close();return;}
        if(!open)return;
        for(int i=0;i<itemCount;i++){
            bool here=cell(i).contains(p);
            if(here||(basket>=0&&cell(i,true).contains(p))){
                chooseSlot(i,here);
                if(alternate&&basket<0)discard(w,e,all);
                else if(twice)primary(w,all);
                return;
            }
        }
        if(basket>=0){
            if(putButton.contains(p))transfer(w,true,all);
            if(craftButton.contains(p))transfer(w,false,all);
            return;
        }
        if(putButton.contains(p)&&carried){primary(w);return;}
        if(dropButton.contains(p)){discard(w,e,all);return;}
        if(carried&&selected(w)){
            if(previousObject.contains(p))cycleObject(w,-1);
            else if(nextObject.contains(p))cycleObject(w,1);
            else if(turnButton.contains(p))rotate(.72f);
            else if(parentButton.contains(p))back();
            else if(makeButton.contains(p))bench.show(w,selected(w));
            else if(moreButton.contains(p)){
                auto count=subjectObject(w)->parts.size();
                if(count>5)page=(page+5)%((count+4)/5*5);
                else unlash(w);
            }else for(int i=0;i<5;i++)if(partCell(i).contains(p)){
                size_t j=page+i;
                if(j<subjectObject(w)->parts.size()){
                    lineage.push_back(j);page=0;
                }
            }
            return;
        }
        for(int i=0;i<int(recipes.size());i++)
            if(recipeCell(i).contains(p)){
                recipe=i;carried=false;
                if(twice)primary(w);
                return;
            }
        auto& cost=recipes[recipe].inputs;
        for(int k=0;k<int(cost.size());k++)if(needCell(k).contains(p)){chooseSlot(int(cost[k].item));return;}
        if(craftButton.contains(p)){carried=false;primary(w);}
    }
};
}
