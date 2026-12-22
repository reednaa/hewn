#include "Archive.hpp"
#include "Exhibit.hpp"
#include <cassert>
#include <cstdio>
#include <memory>
using namespace sw;

static void oldGrain(){
    Mesh m;
    treeparts::record(m,934);
    treeparts::rod(m,-1,TreeRole::Trunk,{},Y,.065f,.05f,8,0x895331);
    auto& original=wood::activate(m,0);
    original.grain=0;
    int id=original.cell(original.nx/2,11,original.nz/2);
    assert(original.sever(id,1)&&original.erase(id+2));
    archive::Archive<false> old;
    old.version=12;
    old.geometry(m);
    Mesh loaded;
    archive::Archive<true> reader{old.out};
    reader.version=12;
    reader.geometry(loaded);
    auto& restored=loaded.grids.front();
    assert(reader.cursor==old.out.size()&&!restored.grain);
    assert(restored.state==original.state&&restored.bonds==original.bonds);
}

static void oldMineral(){
    auto stock=std::make_shared<Artifact>();
    stock->id=474;stock->seed=472;stock->item=Item::Stone;
    stock->setMass(125000);
    stock->shape.block({},V3{.018f,.018f,.018f},0x78716e,Stone);
    auto state=std::make_shared<MineralState>();
    state->legacy=true;state->original=stock->shape;state->initialMg=int(stock->milligrams());
    StoneRock rock;
    assert(mineral::source(rock,stock->shape,int(stock->shape.v.size()),0,int(stock->seed),true));
    int atom=rock.grid.at({});
    state->cracks.push_back({atom,.0002f});
    stock->mineralState=state;
    ArtifactRef current=stock;
    for(int version:{13,16,archive::Archive<false>{}.version}){
        archive::Archive<false> writer;
        writer.version=version;writer.specimen(current);
        archive::Archive<true> reader{writer.out};
        reader.version=version;
        ArtifactRef loaded;
        reader.specimen(loaded);
        assert(reader.cursor==writer.out.size()&&loaded->mineralState->legacy);
        assert(loaded->mineralState->cracks[0].atom==atom);
        current=loaded;
    }
}

static void verify(World& scene,Eye eye,float time,const char* label){
    auto data=archive::capture(scene,eye,time);
    auto restored=std::make_unique<World>();
    restored->scene=scene.scene;
    restored->style=scene.style;
    restored->build();
    float t=0;
    Eye e{};
    archive::resume(*restored,e,t,data);
    assert(simd_equal(e.p,eye.p)&&e.fov==eye.fov&&e.pitch==eye.pitch&&e.yaw==eye.yaw&&time==t);
    assert(restored->bed.inventory()==scene.bed.inventory());
    assert(restored->bed.active==scene.bed.active);
    assert(restored->meadow.total()==scene.meadow.total());
    assert(restored->survival.inv==scene.survival.inv);
    assert(restored->storage.baskets.size()==scene.storage.baskets.size());
    assert(restored->housing.plans().size()==scene.housing.plans().size());
    auto roundTrip=archive::capture(*restored,e,t);
    if(roundTrip!=data){
        size_t j=0;
        while(j<std::min(data.size(),roundTrip.size())&&data[j]==roundTrip[j])j++;
        fprintf(stderr,"Round trip changed %s at %zu of %zu\n",label,j,data.size());
        assert(false);
    }
    auto rejected=[&](const auto& file){
        try{
            archive::resume(*restored,e,t,file);
            return false;
        }catch(const std::runtime_error&){return true;}
    };
    data[data.size()/2]^=1;
    assert(rejected(data));
    data.resize(data.size()/2);
    assert(rejected(data));
    assert(archive::capture(*restored,e,t)==roundTrip);
    printf("  %-16s %zu bytes, exact round trip, damaged and truncated records rejected\n",label,roundTrip.size());
}

int main(){
    oldGrain();oldMineral();
    for(int scene=0;scene<3;scene++){
        auto w=std::make_unique<World>();
        w->scene=scene;
        w->style=BedStyle::Joined;
        w->build();
        Exhibit route;
        auto e=route.animate(*w,"store",0,1./60.);
        assert(w->storage.baskets.size()==1&&w->storage.baskets[0].count(Item::Arrow)==2);
        verify(*w,e,1.83f,"furnished home");
    }
    auto w=std::make_unique<World>();
    w->style=BedStyle::Joined;w->build();
    FieldRun route{*w};
    route.firstTools();
    int id=route.faceTree();
    auto& tree=w->forest.trees[id];
    assert(w->actions.use(*w,route.eye));
    w->actions.releaseUse(*w,route.eye);
    route.wait(.29f);
    assert(tree.cut.removed>0&&w->forest.debris.active());
    verify(*w,route.eye,.29f,"notch & chips");
    route.wait(.37f);
    route.weaken(id);
    assert(tree.falling());
    verify(*w,route.eye,3.4f,"falling tree");
    route.settle(id);
    verify(*w,route.eye,6.1f,"settled timber");
    route.equip(Item::Bow);
    assert(w->actions.use(*w,route.eye));
    route.wait(.89f);
    w->actions.releaseUse(*w,route.eye);
    verify(*w,route.eye,6.9f,"launched arrow");
    route.equip(Item::Count);
    w->meadow.mower.equipped=w->meadow.mower.powered=true;
    for(int i=0;i<120;i++)w->step(w->grassCamera(i/300.f),1./60.);
    w->meadow.mower.powered=w->meadow.mower.equipped=false;
    assert(w->meadow.cuts>100);
    verify(*w,w->grassCamera(.40f),8.9f,"mown meadow");
    auto& tool=w->tool;
    float z=3.45f,x=w->path(z);
    route.eye={{x,w->height(x,z)+1.58f,z},0,-1.02f};
    assert(tool.start(w->bed,route.eye));
    route.wait(.5f);
    verify(*w,route.eye,9.4f,"cut in progress");
    route.wait(.72f);
    route.eye.yaw=.54f;
    tool.tipping=true;
    route.wait(.31f);
    assert(!tool.parcels.empty());
    verify(*w,route.eye,10.31f,"airborne soil");
}
