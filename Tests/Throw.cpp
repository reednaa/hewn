#include "FieldRun.hpp"
#include "Archive.hpp"
#include <cstdio>
#include <cassert>
using namespace sw;
static int64_t total(const World& w,uint64_t id,int& appearances){
    int64_t mass=0;
    auto count=[&](const ArtifactRef& a){if(a->id==id){mass+=a->milligrams();++appearances;}};
    for(auto& a:w.survival.inv.stock())count(a);
    for(auto& a:w.actions.airborne.moving)count(a.object);
    for(auto& a:w.housing.loose)count(a);
    for(auto& b:w.forest.wood)if(b.id==id){++appearances;mass+=int64_t(b.grams)*1000;}
    for(auto& n:w.survival.nodes)for(auto& a:n.objects)count(a);
    for(auto& d:w.forest.debris.chips)if(d.origin==id)mass+=d.milligrams;
    return mass;
}
int main(){
    auto world=std::make_unique<World>();
    auto& w=*world;
    w.style=BedStyle::Joined;w.build();
    FieldRun f(w);
    f.firstTools();
    f.collect(Item::Stone,2);
    f.equip(Item::Count);
    auto a=w.survival.inv.find(Item::Stone);
    auto e=f.quarry();e.p-=e.forward()*.5f;
    f.eye=e;
    assert(w.actions.cast(w,e,a));
    assert(!w.survival.inv.find(a->id)&&!w.actions.cast(w,e,a));
    assert(w.actions.airborne.moving.size()==1);
    w.step(e,1./120);
    auto save=archive::capture(w,e,1.f);
    auto restored=std::make_unique<World>();
    restored->style=w.style;restored->build();
    float t=0;
    archive::resume(*restored,e,t,save);
    assert(save==archive::capture(*restored,e,t));
    for(int i=0;i<360;i++){
        for(auto p:{&w,restored.get()}){
            p->step(e,1./120);
            int appearances=0;
            assert(total(*p,a->id,appearances)==a->milligrams()&&appearances==1);
        }
    }
    assert(w.actions.airborne.moving.empty()&&w.housing.loose.empty());
    assert(!w.stoneDamage.rocks.empty());
    int64_t boulder=w.stoneDamage.rocks.front().milligrams;
    int64_t stone=0;
    for(auto& d:w.forest.debris.chips)if(d.origin==a->id)stone+=d.milligrams;
    printf("Thrown mineral strike. Boulder released %lld mg and projectile released %lld mg.\n",boulder,stone);
    assert(boulder>0&&stone>0);
    assert(boulder==restored->stoneDamage.rocks.front().milligrams);
    assert(w.stoneDamage.rocks.front().removed==restored->stoneDamage.rocks.front().removed);
    assert(w.bed.conserved({})&&restored->bed.conserved({}));
    assert(archive::capture(w,e,4.f)==archive::capture(*restored,e,4.f));
    auto id=f.faceTree();
    auto before=w.forest.trees[id].cut.removed;
    auto b=w.survival.inv.find(Item::Stone);
    assert(b&&b!=a);
    f.equip(Item::Count);
    auto site=f.cutSite(w.forest.trees[id]);
    auto aim=f.eye;aim.p-=aim.forward()*.8f;aim.lookAt(site-aim.right()*.034f);
    assert(w.actions.cast(w,aim,b));
    f.wait(2);
    printf("The second stone knocked out %d wood cells.\n",w.forest.trees[id].cut.removed-before);
    assert(w.forest.trees[id].cut.removed>before);
}
