#include "Archive.hpp"
#include "FieldRun.hpp"
#include <cassert>
#include <cstdio>
using namespace sw;

static std::unique_ptr<World> landscape(int scene){
    auto w=std::make_unique<World>();w->scene=scene;w->build();
    return w;
}
static void gather(World& w,int id){
    assert(id>=0);
    auto e=w.survival.approach(w,id);
    auto clear=[&](){
        return !w.housing.doorNear(e)&&!w.home.aimed(w,e)&&w.storage.target(w,e)<0&&w.actions.downed(w,e).body<0&&
               w.actions.resource(w,e)==id&&simd_distance(w.constrain(e.p.xz,e.p.xz),e.p.xz)<.02f;
    };
    for(int k=0;k<48&&!clear();k++){
        V2 p=w.survival.focus(id).xz+radial(k*tau/16).xz*(1.38f-.52f*(k/16));
        e={up(p,w.floor(p)+1.58f)};
        e.lookAt(w.survival.focus(id));
    }
    if(!clear()){
        auto& node=w.survival.nodes[id];
        fprintf(stderr,"Scene %d %s %d at %.2f %.2f, gate %d, timber %d, selected %d, stage %s\n",
            w.scene,itemName(node.item()),id,node.p.x,node.p.z,w.housing.doorNear(e),
            w.actions.downed(w,e).body,w.actions.resource(w,e),houseName(w.home.next(w.housing).part));
    }
    assert(clear());
    int old=w.survival.nodes[id].count();
    assert(w.actions.interact(w,e));
    assert(w.survival.nodes[id].count()<old);
}
static int64_t mass(World& w){
    auto& inv=w.survival.inv;auto& home=w.home;
    auto n=stockMilligrams(inv.stock())+stockMilligrams(home.spindle)
         +stockMilligrams(home.supplies)+stockMilligrams(home.feed);
    if(inv.hauled())n+=inv.hauled()->milligrams();
    for(auto& node:w.survival.nodes)n+=stockMilligrams(node.objects);
    for(auto& h:w.housing.houses)for(auto& s:h.plan.stock)n+=stockMilligrams(s);
    return n;
}
static void roundTrip(std::unique_ptr<World>& w,Eye eye){
    auto data=archive::capture(*w,eye,3);
    auto restored=landscape(w->scene);
    float t=0;
    archive::resume(*restored,eye,t,data);
    assert(archive::capture(*restored,eye,t)==data);
    w=std::move(restored);
}
// Take cord for another project before fitting the first part. A partial
// delivery and unfinished work on the spindle must both survive loading.
static void interrupt(World& original,Eye builder){
    auto saved=archive::capture(original,builder,3);
    auto trial=landscape(original.scene);
    float t=0;
    archive::resume(*trial,builder,t,saved);
    gather(*trial,1);
    assert(trial->home.work(*trial,builder));
    assert(stockCount(trial->home.supplies,Item::Stone)==3);
    assert(trial->housing.houses.empty());
    roundTrip(trial,builder);
    auto& w=*trial;
    assert(w.home.turns==original.home.turns&&stockCount(w.home.supplies,Item::Stone)==3);
    w.home.advance(w,builder,100);
    assert(stockCount(w.home.supplies,Item::Cord)==2);
    assert(w.actions.interact(w,builder));
    assert(w.survival.inv.count(Item::Cord)==2&&!stockCount(w.home.supplies,Item::Cord));
    assert(w.home.packUp(w,builder)&&mass(w)==mass(original));
}
static void play(int scene){
    auto ptr=landscape(scene);auto& first=*ptr;
    auto at=first.camera(0);
    auto total=mass(first);
    assert(!first.home.work(first,at)&&!first.housing.active&&!first.home.marked());
    for(int k=0;k<2;k++){
        int id=first.home.guide(first,at).node;
        assert(id==0||id==2);
        at.lookAt(first.survival.focus(id));
        assert(first.actions.use(first,at));
    }
    assert(first.home.work(first,at)&&first.housing.valid);
    assert(first.actions.buildMode(first)&&!first.home.marked()&&mass(first)==total);
    assert(first.home.work(first,at)&&first.housing.valid);
    assert(first.actions.use(first,at)&&first.home.marked()&&!first.housing.active);
    assert(first.home.spindle.size()==7&&first.home.feed.size()==4&&mass(first)==total);
    auto spindle=first.home.position();
    V2 q=first.home.site.world(0,3.45f,first.home.front);
    Eye builder{up(q,first.floor(q)+1.58f)};
    builder.lookAt(first.home.base(first)+Y*.48f);
    assert(first.home.near(first,builder));
    auto stem=first.home.feed[0]->id;
    auto other=first.home.feed[1]->id;
    auto far=builder;far.p.x+=10;
    assert(!first.home.work(first,far));
    first.step(far,.25);
    assert(first.home.turns>0&&first.home.feed.size()==4);
    auto progress=first.home.turns;
    first.step(builder,0);
    assert(first.home.turns==progress);
    if(scene==0)interrupt(first,builder);
    roundTrip(ptr,builder);
    auto& w=*ptr;
    auto& h=w.home;
    assert(simd_equal(h.position(),spindle)&&h.turns==progress);
    int stops=0,trips=0;
    bool sawCord=false,sawRoof=false;
    for(int k=0;k<150;++k){
        auto guide=h.guide(w,builder);
        if(guide.stage.finished())break;
        if(guide.node>=0){
            gather(w,guide.node);stops++;
        }else if(!guide.waiting){
            if(!h.work(w,builder)){
                fprintf(stderr,"scene %d part %s missing %s, %s\n",scene,houseName(guide.stage.part),
                        itemName(guide.want),w.actions.message.c_str());
                assert(false);
            }
            ++trips;
        }
        // Skip the walks but let gusts and the loaded spindle keep working.
        h.advance(w,far,2);
        w.meadow.clock+=2;
        if(!sawCord&&stockCount(h.supplies,Item::Cord)){
            auto cord=workshop::of(h.supplies,Item::Cord).front();
            assert(cord->parts.size()==2&&cord->parts[0]->id==stem&&cord->parts[1]->id==other);
            sawCord=true;
        }
        assert(total==mass(w)&&w.survival.inv.capacity()==Inventory::handCapacity);
        if(!w.housing.houses.empty()){
            auto& p=w.housing.houses.front().plan;
            if(p.roof&&p.panelCount()==2)sawRoof=true;
        }
    }
    assert(sawCord&&sawRoof&&h.next(w.housing).finished());
    assert(w.housing.houses.size()==1&&w.housing.sheltered(h.site.center));
    builder.lookAt(w.housing.gateTarget(0,h.front));
    assert(w.actions.interact(w,builder)&&!w.housing.sheltered(h.site.center));
    V2 step=h.site.world(0,2.05f,h.front);
    for(int i=0;i<50;i++)step=w.constrain(step-h.site.front(h.front)*.041f,step);
    assert(simd_distance(step,h.site.center)<.01f);
    Eye inside{up(step,w.floor(step)+1.58f)};
    inside.lookAt(w.housing.gateTarget(0,h.front));
    assert(w.actions.interact(w,inside)&&w.housing.sheltered(step));
    assert(h.feed.empty()&&h.supplies.empty());
    gather(w,w.survival.nearest(builder.p,Item::Fibre));
    builder.lookAt(h.base(w)+Y*.48f);
    assert(w.actions.interact(w,builder)&&h.feed.size()>=2);
    auto n=h.feed.size()/2;
    h.advance(w,far,100);
    assert(h.feed.empty()&&h.supplies.size()==n);
    assert(h.work(w,builder)&&w.survival.inv.count(Item::Cord)==int(n)&&h.supplies.empty());
    assert(total==mass(w));
    roundTrip(ptr,builder);
    auto& end=*ptr;
    builder.lookAt(end.home.base(end)+Y*.48f);
    assert(end.home.packUp(end,builder)&&!end.home.marked()&&mass(end)==total);
    assert(end.housing.houses.front().plan.complete());
    printf("Scene %d   %d gathers, %d deliveries, home and spindle, %.2f kg conserved\n",
            scene,stops+2,trips,double(total)/1.e6);
}
int main(){for(int scene=0;scene<3;scene++)play(scene);}
