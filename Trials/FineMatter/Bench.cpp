float finePitch=.010f;
#define SW_WOOD_PITCH finePitch
#include "WoodAtoms.hpp"
#include "ForageShapes.hpp"
#include "Contact.hpp"
#include "Inventory.hpp"
#include "Plants.hpp"
#include "StoneDamage.hpp"
#include <cassert>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <set>

using namespace sw;
namespace tp=treeparts;

template<class Grid>size_t payload(const Grid& grid){
    if constexpr(requires{grid.storage();})return grid.storage();
    else return grid.state.capacity()+grid.bonds.capacity();
}

struct Quarry {
    int scene=0;
    Mesh props;
    StoneDamage damage;
    struct {WoodDebris debris;} forest;
    ContactIndex index;
    StoneContact stoneContact;
    float ground(float,float)const{return -.4f;}
    void rebuild(){
        index.build(props,0,true);
        stoneContact.build(props);
    }
};

double millis(){return std::chrono::duration<double,std::milli>(std::chrono::steady_clock::now().time_since_epoch()).count();}
static void rock(int hits){
    Quarry w;
    RNG rng{10942};
    w.props.stone(rng,{},V3{.56f,.72f,.64f},0x88725f,7);
    w.rebuild();
    double initial=kerf::volume(w.props);
    int total=0;
    std::set<int> emitted;
    for(int i=0;i<hits;i++){
        int face=-1;V3 point{};
        assert(w.index.trace(w.props,Y*2+X*.039f,-Y+X*.039f,point,&face));
        auto start=millis();
        auto out=w.damage.strike(w,{face,point,-Y,32.f,0,StoneDriver::Pick});
        double ms=millis()-start;
        if(out.changed())w.rebuild();
        double volume=0;int mg=0;
        emitted.clear();
        for(auto& c:w.forest.debris.chips){
            volume+=kerf::volume(c.shape);mg+=c.milligrams;
            for(int id:c.atoms)assert(emitted.insert(id).second);
        }
        assert(out.changed()&&emitted.size()==w.damage.rocks.front().removed.size());
        total+=out.milligrams;
        assert(total==mg);
        double err=kerf::volume(w.props)+volume-initial;
        assert(std::abs(err)<5.e-7);
        printf("stone,%.4g,%d,%d,%d,%d,%.6f,0,0,0,%.6f,%.3g\n",
            1e3*mineral::pitch,i,out.atoms,out.fragments,out.milligrams,out.depth*1000,ms,err);
    }
}
// A real bound stone edge must intersect the same surfaces that are drawn.
static void actualStroke(int hits){
    struct Probe {
        struct {
            Mesh standing;
            ContactIndex index;
            struct Span{int first,end,tree,body;};
            std::vector<Span> spans;
        } forest;
        struct {bool trace(V3,V3,V3&)const{return false;}} housing,storage;
        ContactIndex rockIndex;
        Mesh props;
    } w;
    RNG rng{42};
    auto& m=w.forest.standing;
    tp::record(m,224);
    pine(m,rng,{},5.9f,0x217654,2);
    auto get=[&](Item i){return forage::grow(i,rng.seed++,0,false,true);};
    auto core=get(Item::Stone),hammer=get(Item::Stone);
    auto flint=work::knap(core,hammer);
    auto cord=fabricate(Item::Cord,{get(Item::Fibre),get(Item::Fibre)});
    auto axe=fabricate(Item::Axe,{get(Item::Stick),flint[0],flint[1],cord[0]}).front();
    StoneEdge edge;
    edge.mount(*axe);
    Eye e{{0,1.58f,.83f}};e.lookAt(Y*1.09f);

    auto t0=millis();
    auto& grid=wood::activate(m,0);
    double init=millis()-t0;
    int num=grid.nx*grid.ny*grid.nz;
    std::set<int> emitted;
    for(int swing=0;swing<hits;swing++){
        bool madeContact=false;
        w.forest.index.build(m);
        w.forest.spans={{0,int(m.v.size()),0,-1}};
        for(int j=18;j<=41;j++){
            auto hit=sweepEdge(w,edge,strokePose(e,edge,(j-1)/64.f,0),strokePose(e,edge,j/64.f,0),1.f/120);
            if(!hit.valid())continue;
            int before=tp::frame(m).grams;
            auto start=millis();
            auto result=wood::fracture(m,hit,-Y*9.81f,true);
            auto ms=millis()-start;
            assert(result.limb==0&&before==tp::frame(m).grams+result.grams);
            madeContact=true;
            assert(!result.removed.empty()&&!result.fragments.empty());
            auto previous=emitted.size();
            uint64_t digest=0;
            for(auto& part:result.addresses){
                for(auto id:part){
                    digest=(digest^uint32_t(id))*1099511628211ull;
                    assert(grid.removed(id)&&emitted.insert(id).second);
                }
                digest*=1099511628211ull;
            }
            assert(emitted.size()==previous+result.removed.size());
            printf("wood,%.4g,%d,%zu,%zu,%d,%.6f,%d,%zu,%.6f,%.6f,%llx\n",
                1e3*grid.pitch,swing,result.removed.size(),result.addresses.size(),result.grams*1000,
                result.penetration*1000,num,payload(grid),init,ms,(unsigned long long)digest);
            init=0;
            if(result.separated)return;
            break;
        }
        assert(madeContact);
    }
}
int main(int argc,char** argv){
    std::setbuf(stdout,nullptr);
    int repetitions=argc>1?atoi(argv[1]):5;
    puts("material,pitch_mm,hit,atoms,fragments,mass_mg,depth_mm,sites,grid_bytes,activation_ms,impact_ms,wood_digest_or_rock_residual_m3");
    std::vector<float> pitches{10.f,5.f,4.f,2.5f};
    if(argc>2&&std::string(argv[2])=="extra")pitches={2.f,1.5f,1.25f};
    for(int n=0;n<repetitions;n++)for(float mm:pitches){
        finePitch=mm/1000.f;
        mineral::pitch=mm==10?.008f:finePitch;
        rock(3);
        actualStroke(3);
    }
}
