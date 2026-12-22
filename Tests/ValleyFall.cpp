#include "Archive.hpp"
#include "FieldRun.hpp"
#include "../Trials/Landscape/Expedition.hpp"
#include <cassert>
#include <cstdio>

using namespace sw;

int main(){
    // Travel is exercised by Expedition. Stage the cut separately next
    // to a distant page edge so this test isolates contact and replay.
    auto w=std::make_unique<World>();
    w->generate(7);w->build();
    trial::Expedition trip(*w);
    assert(trip.axe([](Eye,int){}));
    FieldRun route(*w);
    route.equip(Item::Axe);
    int id=-1;
    for(int i=0;i<int(w->forest.trees.size());i++){
        auto& t=w->forest.trees[i];
        auto p=t.base;
        float r=t.shape.limbs.front().r0;
        if(simd_length(p.xz)<38||r>.145f||p.y>24||std::min(fabsf(remainderf(p.x,10)),fabsf(remainderf(p.z,10)))>.8f)continue;
        if(!route.aimBlow(i,0))continue;
        id=i;break;
    }
    assert(id>=0);
    auto& t=w->forest.trees[id];
    fprintf(stderr,"Tree %d at %.2f %.2f, radius %.3f\n",id,t.base.x,t.base.z,t.shape.limbs.front().r0);
    route.weaken(id);
    assert(t.falling());
    auto bytes=archive::capture(*w,route.eye,33.f);
    auto copy=std::make_unique<World>();
    copy->generate(7);copy->build();
    auto e=route.eye;float time=0;
    archive::resume(*copy,e,time,bytes);
    assert(archive::capture(*copy,e,time)==bytes);
    auto uuid=t.cut.moving;
    auto center=[&](World& x){
        for(auto& body:x.forest.wood)if(body.id==uuid)return body.pose.origin;
        throw std::runtime_error("Missing released timber");
    };
    for(int i=0;i<40;i++){
        w->step(route.eye,1./60);copy->step(e,1./60);
        assert(simd_distance(center(*w),center(*copy))<.0002f);
    }
    assert(w->water.conserved()&&copy->water.conserved());
    puts("A natural axe, distant tree, saved hinge, resumed motion and water passed.");
}
