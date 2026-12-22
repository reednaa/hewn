#include "FieldRun.hpp"
#include "Archive.hpp"
#include <cassert>
#include <cstdio>
#include <set>

using namespace sw;

static void impact(bool rock,bool hard){
    // A single metered drop isolates compression from a preceding axe cut.
    auto study=std::make_unique<World>();
    auto& w=*study;
    w.style=BedStyle::Joined;w.bed.create(w,w.style);
    auto& bed=w.bed;
    auto& f=w.forest;
    V3 center{.32f,0,7.f};
    center.y=w.ground(center.x,center.z);
    float top=center.y;
    if(rock){
        w.props.block(center,X*.46f+Y*.40f+Z*.57f,0x6b6460,Stone);
        w.indexRocks();
        top+=.40f;
        assert(fabsf(woodSupport(w,center.x,center.z)-top)<.00001f);
    }
    auto& body=f.wood.emplace_back();
    body.id=0xa313;
    treeparts::record(body.shape,0x855315);
    treeparts::rod(body.shape,-1,TreeRole::Trunk,-X*.62f,X*.62f,.139f,.118f,10,0x725031);
    body.pose.origin=up(center.xz,top+.139f+(hard?1.35f:.0001f));
    assert(body.wake());
    if(!hard)body.pose.origin.y+=.0001f-body.motion.clearance(w,body.pose);
    int initial=body.grams;
    int occupied=0;
    auto lattice=wood::lattice(body.shape,0);
    for(auto state:lattice.state)occupied+=state==1;
    f.rebuild();
    Mix before=bed.inventory();
    bool touched=false;
    float maximum=0;
    int steps=0;
    for(;steps<1300&&(f.active||f.debris.active());++steps){
        f.tick(w,1.f/120);
        bed.settle();
        bed.updateMeshes();
        float peak=rock?f.landing.peakStone:f.landing.peakEarth;
        if(peak>0)touched=true;
        if(!touched)assert(f.debris.chips.empty()&&!f.landing.displaced);
        maximum=std::max(maximum,peak);
    }
    assert(touched&&bed.inventory()==before&&bed.conserved({}));
    assert(!f.active);
    int mg=0;
    std::set<int> atoms;
    for(auto& b:f.wood){
        mg+=b.grams*1000;
        assert(b.resting&&treeparts::valid(b.shape));
        if(rock)assert(b.motion.clearance(w,b.pose)>-.0025f);
        for(auto& g:b.shape.grids)for(int k=0;k<int(g.state.size());k++)if(g.solid(k))
            assert(lattice.solid(k)&&atoms.insert(k).second);
    }
    int64_t mineralMg=0;
    for(auto& c:f.debris.chips){
        if(c.mineral){
            assert(rock&&hard&&c.origin==w.stoneDamage.rocks.front().source);
            mineralMg+=c.milligrams;
            continue;
        }
        assert(c.origin==0x855315&&c.uid==0&&c.crushed&&!c.foliage);
        for(int id:c.atoms)assert(lattice.solid(id)&&atoms.insert(id).second);
        mg+=c.milligrams;
    }
    assert(initial*1000==mg);
    if(rock&&hard)assert(mineralMg>0&&mineralMg==w.stoneDamage.rocks.front().milligrams);
    else assert(!mineralMg);
    fprintf(stderr,"  drop diagnostics rock %d hard %d peak %.3f damage %d displaced %lld active %d\n",
            rock,hard,maximum,f.landing.stoneAtoms,f.landing.displaced,f.active);
    if(rock&&hard){
        assert(f.landing.stoneAtoms>0&&!f.debris.chips.empty());
        assert(int(atoms.size())==occupied);
    }else assert(f.landing.stoneAtoms==0);
    if(!rock&&hard)assert(f.landing.displaced>0);
    printf("  %s on %s, %.3f J peak, %d atoms fractured, %.5f L moved, slept in %.3f s\n",
        hard?"Drop":"Lower",rock?"stone":"soil",maximum,f.landing.stoneAtoms,f.landing.displaced/double(litre),steps/120.);
}

static void replay(){
    auto world=std::make_unique<World>();
    World& w=*world;w.style=BedStyle::Joined;w.build();
    auto& f=w.forest;
    FieldRun run(w);
    run.firstTools();
    // The pine at the foot of this rock outcrop reaches both exposed
    // stone and soil during its fall. Select by position so unrelated
    // changes to the order of generated trees do not move the fixture.
    run.equip(Item::Axe);
    int id=-1;
    for(int k=0;k<int(f.trees.size());k++)
        if(simd_distance(f.trees[k].base.xz,V2{-13.39f,5.24f})<.12f)id=k;
    assert(id>=0);
    auto source=f.trees[id].shape.treeId;
    int weight=Downwood::weigh(f.trees[id].shape);
    // Start square to the trunk so the tearing hinge directs the crown
    // toward the outcrop. Both rock and soil must still take an impact.
    run.weaken(id,2);
    auto data=archive::capture(w,run.eye,0);
    auto other=std::make_unique<World>();
    other->style=w.style;other->build();
    Eye view;
    float time;
    archive::resume(*other,view,time,data);
    int n=0;
    for(;n<1500&&(f.active||f.debris.active());n++){
        f.tick(w,1.f/120.);
        // A branch separated by stone impact first appears in this tick.
        // Its foliage must already be constrained before it gets drawn.
        for(auto& d:f.wood)if(d.shape.treeId==source){
            Mesh visible;
            d.submit(visible);
            for(auto& v:visible.v)if((v.attrs&255)==Leaf)
                assert(v.y>=woodSupport(w,v.x,v.z)-.001f);
        }
        other->forest.tick(*other,1.f/120.);
        w.bed.settle();other->bed.settle();
        w.bed.updateMeshes();other->bed.updateMeshes();
    }
    assert(!f.active&&f.trees[id].cut.felled);
    int mg=Downwood::weigh(f.trees[id].shape)*1000;
    int branches=0,leaves=0;
    for(auto& d:f.wood)if(d.shape.treeId==source){
        mg+=d.grams*1000;
        ++branches;
        assert(treeparts::valid(d.shape));
        assert(d.motion.clearance(w,d.pose)>-.003f);
    }
    for(auto& chip:f.debris.chips)if(chip.origin==source){
        mg+=chip.milligrams;
        if(chip.foliage)leaves++;
    }
    assert(mg==weight*1000&&f.landing.stoneAtoms>0&&f.landing.displaced>0);
    assert(w.bed.conserved({})&&other->bed.conserved({}));
    assert(archive::capture(w,run.eye,0)==archive::capture(*other,view,0));
    printf("  Two runs from the same moving crown agree. %d pieces, %d detached sprays, %d stone-damaged atoms, %.4f L soil moved.\n",
           branches,leaves,f.landing.stoneAtoms,f.landing.displaced/double(litre));
}
int main(){
    impact(true,false);impact(true,true);impact(false,true);replay();
}
