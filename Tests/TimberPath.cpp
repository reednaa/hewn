#include "Archive.hpp"
#include "FieldRun.hpp"
#include <cassert>
#include <cstdio>
using namespace sw;

// Every occupied cell of the original trunk must have one custodian.
// No extra addresses may appear, even in a chip or during a frame change.
static void account(const Forest& f,int tree,const WoodGrid& input,int64_t inputMg){
    std::vector<uint8_t> found(input.state.size());
    auto id=f.trees[tree].shape.treeId;
    int64_t mg=0;
    auto put=[&](int i){assert(input.solid(i));assert(!found[i]);found[i]=1;};
    auto part=[&](const Mesh& m){
        if(m.treeId!=id)return;
        mg+=treeparts::milligrams(m);
        for(const auto& g:m.grids)if(g.uid==input.uid){
            assert(g.state.size()==found.size());
            for(size_t i=0;i<found.size();i++)if(g.solid(i))put(int(i));
        }
    };
    part(f.trees[tree].shape);
    for(auto& b:f.wood)part(b.shape);
    for(auto& chip:f.debris.chips)if(chip.origin==id){
        mg+=chip.milligrams;
        if(chip.uid==input.uid)for(int i:chip.atoms)put(i);
    }
    assert(found==input.state);
    assert(inputMg==mg);
}

static void test(int scene){
    auto world=std::make_unique<World>();
    auto& w=*world;
    w.scene=scene;w.style=BedStyle::Joined;w.build();
    auto& f=w.forest;
    auto& a=w.actions;
    auto& bag=w.survival.inv;
    auto& h=w.housing;
    FieldRun route(w);
    route.firstTools();route.backpack();route.stone();
    route.eye=w.camera(0);
    int tree=route.faceTree(true);
    const auto& root=f.trees[tree].shape;
    WoodGrid initial=wood::lattice(root,0);
    auto original=treeparts::milligrams(root);
    route.weaken(tree);
    account(f,tree,initial,original);
    route.settle(tree);
    int index=route.section(tree);
    account(f,tree,initial,original);
    auto id=f.wood[index].id;
    auto shape=f.wood[index].shape;
    int mass=f.wood[index].grams;
    auto part=route.takeWood(index);
    assert(fitsLog(HousePart::Deck,*part));
    assert(part->id==id&&part->grams==mass);
    assert(part->shape.treeId==root.treeId);
    assert(part->shape.limbs.size()==shape.limbs.size());
    assert(part->shape.v.size()==shape.v.size());
    assert(bag.hauled()==part);
    assert(a.setDown(w,route.eye));
    account(f,tree,initial,original);
    assert(f.wood.back().record==part);
    assert(route.takeWood(int(f.wood.size()-1))==part);
    route.house(1);
    auto& deck=h.houses[0].plan.stock[0];
    assert(std::find(deck.begin(),deck.end(),part)!=deck.end());
    assert(!bag.find(id)&&!bag.hauled());
    auto saved=archive::capture(w,route.eye,12.f);
    auto replay=std::make_unique<World>();
    replay->scene=scene;replay->style=w.style;replay->build();
    Eye eye;float time;
    archive::resume(*replay,eye,time,saved);
    assert(archive::capture(*replay,eye,time)==saved);
    auto& restored=replay->housing.houses[0].plan.stock[0];
    auto i=std::find_if(restored.begin(),restored.end(),[&](auto& a){return a->id==id;});
    assert(i!=restored.end());
    const auto& retained=(*i)->shape;
    assert(retained.treeId==root.treeId&&!retained.grids.empty());
    assert(retained.grids.size()==shape.grids.size());
    for(size_t j=0;j<shape.grids.size();j++){
        assert(retained.grids[j].uid==shape.grids[j].uid);
        assert(retained.grids[j].state==shape.grids[j].state);
        assert(retained.grids[j].bonds==shape.grids[j].bonds);
    }
    assert(retained.v.size()==part->shape.v.size());
    assert(!memcmp(retained.v.data(),part->shape.v.data(),retained.v.size()*sizeof(Vertex)));
    route.eye=route.buildingView();
    if(!h.active)assert(a.buildMode(w));
    assert(a.build(w,route.eye,true)&&bag.find(id)==part);
    printf("Scene %d    tree %d, %d g with %zu limbs retained through two cuts, release, foundation, save and dismantling\n",
           scene,tree,mass,shape.limbs.size());
}
int main(){for(int scene=0;scene<3;scene++)test(scene);}

