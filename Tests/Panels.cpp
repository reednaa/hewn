#include "Interface.hpp"
#include "Archive.hpp"
#include "Exhibit.hpp"
#include <cassert>
using namespace sw;

static std::unique_ptr<World> start(){
    auto world=std::make_unique<World>();
    world->style=BedStyle::Joined;world->build();
    return world;
}
static V2 middle(Rect r){return {r.cx(),r.cy()};}
struct Pointer {
    World& w;
    Eye e;
    work::Book guides=work::starters();
    Interface ui;
    Pointer(World& w,Eye eye,int storage=-1):w(w),e(eye){
        ui.bench.book=&guides;ui.show(w,storage);
    }
    Rect room(ArtifactRef a,bool right=false,int turn=0){
        auto& pack=ui.layout(w,right).packing;
        PackingLayout::Entry e{a->id,0,turn,PackingLayout::project(*a,turn),a->item};
        for(int rotation=0;rotation<4;rotation++){
        e.turn=(turn+rotation)%4;e.shape=PackingLayout::project(*a,e.turn);
        for(int i=pack.cols*pack.rows-1;i>=0;i--){
            e.at=i;
            if(pack.fits(e)&&!pack.top(pack.first(e)))return ui.packCell(pack,pack.first(e),right);
        }
        }
        fprintf(stderr,"No space for %s turn %d %dx%d in %dx%d, %zu entries\n",itemName(a->item),turn,e.shape.w,e.shape.h,pack.cols,pack.rows,pack.entries.size());
        assert(false);return {};
    }
    Rect find(uint64_t id,bool right=false){
        if(!ui.bench.open){
            auto& pack=ui.layout(w,right).packing;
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
        int slot=ui.layout(w,right).locate(id);
        assert(slot>=0);
        (right?ui.storagePage:ui.packPage)=slot/Pockets::pageSize;
        return ui.cell(slot%Pockets::pageSize,right);
    }
    PanelAction click(Rect rect,bool twice=false){
        auto p=middle(rect);
        auto response=ui.press(w,e,p,twice);
        ui.release(w,e,p,twice);
        return response;
    }
    void drag(Rect from,Rect to){
        auto p=middle(from),q=middle(to);
        ui.press(w,e,p);
        ui.move(w,q,q-p,false);
        assert(ui.drag.moving);
        ui.release(w,e,q);
        assert(ui.gesture==Interface::Gesture::None);
    }
    void recipe(std::string key){
        click(ui.bookTab);
        auto& b=ui.bench;
        auto it=std::find(b.visible.begin(),b.visible.end(),"field."+key+"@1");
        assert(it!=b.visible.end());
        int pos=int(it-b.visible.begin());
        while(pos<b.first())click(ui.previousList);
        while(pos>=b.first()+b.rows)click(ui.nextList);
        click(ui.recipeCell(pos-b.first()));
        click(ui.followButton);
        assert(ui.working()&&b.following&&b.key==*it);
    }
};
static void pack(){
    auto scene=start();
    auto& w=*scene;FieldRun field(w);field.start();
    auto& inv=w.survival.inv;auto before=inv;
    Pointer pointer(w,field.buildingView());
    auto& ui=pointer.ui;
    auto first=inv.of(Item::Stone).front();
    auto end=pointer.room(first);
    pointer.drag(pointer.find(first->id),end);
    assert(ui.idAt(w,middle(end))==first->id);
    pointer.click(ui.packOption(0));
    assert(inv.pockets.packing.find(first->id)->turn==1);
    pointer.drag(pointer.find(first->id),{0,0,5,5});
    assert(inv==before);
    ui.press(w,pointer.e,middle(pointer.find(first->id)));
    ui.cancel();ui.release(w,pointer.e,middle(ui.dropButton));
    assert(inv==before);
    auto stone=inv.of(Item::Stone).back();
    pointer.drag(pointer.find(stone->id),ui.quick(3));
    assert(ui.shortcut(inv,3)==stone&&inv==before);
    pointer.click(ui.quick(3));
    assert(!ui.open&&w.actions.held==Item::Stone&&inv.find(Item::Stone)==stone);
    ui.show(w);
    auto sticks=inv.of(Item::Stick);
    pointer.drag(pointer.find(sticks.back()->id),ui.placeButton);
    assert(!ui.open&&w.housing.freeBuild);
    w.housing.freePreview(w,pointer.e,inv);
    assert(w.housing.candidate.member==sticks.back());
    ui.show(w);
    auto target=sticks[1];
    pointer.drag(pointer.find(target->id),ui.dropButton);
    assert(!inv.find(target->id)&&inv.find(sticks.front()->id)&&!w.housing.active);
    bool found=false;
    for(auto& node:w.survival.nodes)for(auto& obj:node.objects)found|=obj==target;
    assert(found);
}
static void workbench(){
    auto scene=start();
    auto& w=*scene;FieldRun field(w);field.start();
    auto& inv=w.survival.inv;auto before=inv;
    Pointer p(w,field.buildingView());auto& ui=p.ui;auto& b=ui.bench;
    p.click(ui.newButton);
    auto rock=b.a,hammer=b.b;
    assert(rock&&hammer&&rock!=hammer);
    auto wood=inv.of(Item::Stick);
    auto stick=wood.back();
    p.drag(p.find(stick->id),ui.roleCell(0));
    assert(b.a==stick->id&&b.b==hammer);
    p.click(p.find(wood.front()->id));
    p.click(ui.roleCell(0));
    assert(b.a==wood.front()->id);
    p.drag(p.find(hammer),ui.roleCell(0));
    assert(b.a==wood.front()->id&&inv==before);
    p.click(ui.adjustButton);
    p.click(ui.plus(0));assert(b.cursor.effort==25);
    p.click(ui.adjustButton);
    p.click(ui.modelButton);
    p.drag(ui.cell(int(Item::Stone)),ui.roleCell(0));
    assert(!b.a);
    p.click(ui.applyButton);assert(inv==before);
    p.click(ui.addButton);assert(b.draft.steps.size()==1&&b.proposal().steps.size()==1);
    p.click(ui.operationCell(int(work::Op::Bind)));
    p.drag(ui.cell(int(Item::Stick)),ui.roleCell(0));
    p.click(ui.adjustButton);p.click(ui.linkToolButton);
    assert(b.cursor.tool.from==0&&b.cursor.target.kind==Item::Stick&&b.proposal().steps.size()==2);
    assert(p.click(ui.saveButton)==PanelAction::Save);
    p.click(ui.undoButton);assert(b.draft.steps.empty());
    p.recipe("Stone");
    auto base=b.a;
    p.drag(p.find(stick->id),ui.roleCell(0));
    assert(b.a==base&&b.cursor.target.kind==Item::Stone);
    p.click(ui.applyButton);
    assert(b.showResult&&!inv.find(base)&&work::measure(*inv.find(b.a)).sharp());
    p.click(ui.nextRecipe);
    assert(b.following&&b.cursor.op==work::Op::Scrape);
    auto blank=inv.find(b.a);
    p.click(ui.repeatButton);
    assert(b.showResult&&work::measure(*inv.find(b.a)).tip<work::measure(*blank).tip);
    assert(p.click(ui.saveButton)==PanelAction::Save);
    assert(b.draft.steps.size()==12&&inv.pockets.pages()>1);
    assert(stockMilligrams(inv.stock())==stockMilligrams(before.stock()));
    ui.packPage=0;p.click(ui.workPager(true));assert(ui.packPage==1);
}
static void group(){
    auto scene=start();
    auto& w=*scene;FieldRun f(w);f.start();f.craft(Item::Stone);f.craft(Item::Cord);
    Pointer p(w,f.eye);auto& ui=p.ui;auto& b=ui.bench;
    auto& inv=w.survival.inv;
    p.recipe("hatchet");
    auto branch=inv.of(Item::Stick).back();
    auto stone=inv.of(Item::Stone).back();
    p.drag(p.find(branch->id),ui.roleCell(0));
    p.drag(p.find(stone->id),ui.roleCell(1));
    Stock selected{branch,stone,inv.find(Item::Cord)};
    assert(b.a==branch->id&&b.b==stone->id);
    p.click(ui.applyButton);
    assert(b.showResult&&inv.find(b.a)->item==Item::Assembly&&inv.find(b.a)->parts==selected);
    p.click(ui.returnButton);
    assert(ui.selected(w)==inv.find(Item::Assembly)&&!ui.bench.open);
    p.click(ui.unlashButton);
    assert(!inv.has(Item::Assembly)&&inv.find(branch->id)==branch);
}
static void basket(){
    auto scene=start();auto& w=*scene;
    Exhibit route;
    auto eye=route.animate(w,"store",0,1./60.);
    Pointer p(w,eye,0);auto& ui=p.ui;
    auto& inv=w.survival.inv;auto& b=w.storage.baskets[0];
    auto total=stockMilligrams(inv.stock())+stockMilligrams(b.contents);
    auto stone=b.of(Item::Stone).back();
    auto stick=inv.of(Item::Stick).back();
    auto old=b.contents;
    p.drag(p.find(stick->id),p.find(stone->id,true));
    assert(old==b.contents&&inv.find(stick->id)==stick);
    auto into=p.room(stick,true,inv.pockets.packing.find(stick->id)->turn);
    p.drag(p.find(stick->id),into);
    if(inv.find(stick->id))fprintf(stderr,"transfer failed %s\n",w.actions.message.c_str());
    assert(ui.idAt(w,middle(into),true)==stick->id&&!inv.find(stick->id));
    auto back=p.room(stone);
    p.drag(p.find(stone->id,true),back);
    assert(ui.idAt(w,middle(back))==stone->id&&inv.find(stone->id)==stone&&b.count(Item::Stone)==1);
    auto move=p.room(stick,true,b.pockets.packing.find(stick->id)->turn);
    p.drag(p.find(stick->id,true),move);
    assert(ui.idAt(w,middle(move),true)==stick->id&&total==stockMilligrams(inv.stock())+stockMilligrams(b.contents));
    inv.pin(2,stone->id);
    auto bytes=archive::capture(w,eye,1);
    auto restored=start();float clock=0;
    archive::resume(*restored,eye,clock,bytes);
    auto& cargo=restored->survival.inv;
    assert(cargo.pockets.slots==inv.pockets.slots&&cargo.shortcuts==inv.shortcuts);
    assert(restored->storage.baskets[0].pockets.slots==b.pockets.slots);
    assert(archive::capture(*restored,eye,clock)==bytes);
    // Earlier v12 archives ended directly with the end marker and checksum.
    archive::Archive<false> legacy;
    legacy.version=13;legacy.scene(w,eye,clock);
    bytes=std::move(legacy.out);bytes.resize(bytes.size()+4);
    auto extra=4+4+8*inv.pockets.slots.size()+4*8+4+8*b.pockets.slots.size();
    bytes.erase(bytes.end()-8-extra,bytes.end()-8);
    auto sum=archive::checksum(std::span(bytes).first(bytes.size()-4));
    memcpy(bytes.data()+bytes.size()-4,&sum,4);
    restored=start();
    archive::resume(*restored,eye,clock,bytes);
    ui.show(*restored);
    assert(restored->survival.inv==inv&&restored->survival.inv.pockets.locate(stone->id)>=0);
}
int main(){
    pack();workbench();group();basket();
    puts("Pack, belt, workshop, guided work, storage, placement and v12 layouts passed.");
}
