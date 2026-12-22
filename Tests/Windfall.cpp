#include "Archive.hpp"
#include <cassert>
#include <cstdio>
#include <set>

using namespace sw;

static Eye approach(const World& w,int i){
    auto& body=w.forest.wood[i];
    auto& stem=body.shape.limbs.front();
    V3 grip=body.pose.point(blend(stem.a,stem.b,.38f));
    for(int j=0;j<24;j++){
        V2 p=grip.xz+radial(j*tau/24).xz*1.06f;
        if(simd_distance(w.constrain(p,p),p)>.015f)continue;
        Eye eye{up(p,w.floor(p)+1.58f)};
        eye.lookAt(grip);
        if(w.actions.downed(w,eye).body==i)return eye;
    }
    assert(false&&"Fallen bough has no clear approach");
    return {};
}

static void roundTrip(World& w,Eye eye,uint64_t id){
    auto data=archive::capture(w,eye,.13f);
    auto restored=std::make_unique<World>();
    restored->scene=w.scene;
    restored->style=w.style;
    restored->build();
    Eye loaded{};
    float time=0;
    archive::resume(*restored,loaded,time,data);
    assert(restored->forest.wood.size()==w.forest.wood.size());
    auto held=restored->survival.inv.find(id);
    assert(held&&fitsBrush(*held)&&treeparts::valid(held->shape));
    assert(archive::capture(*restored,loaded,time)==data);
}

static void survey(int scene){
    auto w=std::make_unique<World>();
    w->scene=scene;
    w->style=BedStyle::Joined;
    w->build();
    auto& wood=w->forest.wood;
    auto& inv=w->survival.inv;
    assert(wood.size()>=30&&wood.size()<=34&&inv.grams()==0);
    std::set<uint64_t> ids;
    for(int i=0;i<int(wood.size());i++){
        auto& body=wood[i];
        assert(body.resting&&body.hinge<0&&ids.insert(body.id).second);
        assert(body.grams<=inv.capacity()&&treeparts::valid(body.shape));
        assert(fabsf(body.clearance(*w,body.pose))<.0001f);
        float height=INFINITY;
        for(auto& v:body.shape.v){
            V3 p=body.pose.point(treeparts::point(v));
            assert(!w->clearing(p.xz)&&fabsf(p.x-w->path(p.z))>3.25f);
            if((v.attrs&255)==Leaf)height=std::min(height,p.y-w->ground(p.x,p.z));
        }
        assert(height>=-.10f&&height<=.045f);
        approach(*w,i);
    }
    Stock gathered;
    while(!wood.empty()){
        Eye eye=approach(*w,int(wood.size())-1);
        auto& body=wood.back();
        auto id=body.id;
        auto shape=body.shape;
        auto f=treeparts::frame(shape);
        assert(w->actions.held==Item::Count&&w->actions.interact(*w,eye));
        auto held=inv.find(id);
        assert(held&&held->grams==f.grams&&fitsBrush(*held));
        assert(held->shape.treeId==shape.treeId&&held->shape.v.size()==shape.v.size());
        for(size_t k=0;k<shape.v.size();k++){
            auto& a=shape.v[k];
            auto& b=held->shape.v[k];
            assert(a.albedo==b.albedo&&a.attrs==b.attrs);
            assert(simd_distance(treeparts::point(a),f.world(treeparts::point(b)))<.00001f);
        }
        if(gathered.empty())roundTrip(*w,eye,id);
        ArtifactRef taken;
        assert(inv.takeId(id,taken)&&taken==held);
        gathered.push_back(taken);
    }
    assert(gathered.size()==ids.size());
    std::printf("Scene %d passed %zu empty-handed pickups and a full windfall save round trip.\n",scene,gathered.size());
}

int main(){
    for(int i=0;i<3;i++)survey(i);
}
