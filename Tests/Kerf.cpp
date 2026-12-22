#include "WoodAtoms.hpp"
#include "ForageShapes.hpp"
#include "Contact.hpp"
#include "Inventory.hpp"
#include "Plants.hpp"
#include <cassert>
#include <cstdio>
#include <cstring>

using namespace sw;
namespace tp=treeparts;

static void checkChips(const Mesh& m,const WoodGrid& grid,const std::vector<int>& removed,
                       const std::vector<Mesh>& chips,const kerf::Chunks& addresses){
    assert(!removed.empty()&&chips.size()==addresses.size());
    kerf::Section section(m.limbs.front(),grid);
    std::vector<int> all;
    for(size_t i=0;i<chips.size();i++){
        auto& chip=chips[i];
        auto& atoms=addresses[i];
        assert(!chip.v.empty()&&!atoms.empty());
        // Each fragment grows along shared faces. Its dimensions are
        // determined by the original grain and the actual cut.
        for(size_t k=1;k<atoms.size();k++){
            int next=atoms[k];
            bool attached=false;
            for(size_t j=0;j<k;j++){
                int earlier=atoms[j];
                for(int axis=0;axis<4;axis++)for(int sign:{-1,1})
                    if(grid.adjacent(earlier,axis,sign)==next)attached=true;
            }
            assert(attached);
        }
        double expected=0;
        for(int id:atoms){
            assert(grid.removed(id));
            all.push_back(id);
            expected+=section.volume(id);
        }
        assert(tp::finite(kerf::center(chip)));
        // A sliver at the bark can be orders of magnitude smaller than
        // one complete cell. Allow a few micrometres of position error.
        assert(fabs(kerf::volume(chip)-expected)<3.e-9+expected*.001);
        V3 balance{};
        float total=0;
        for(size_t k=0;k<chip.v.size();k+=3){
            V3 p=tp::point(chip.v[k]),q=tp::point(chip.v[k+1]),r=tp::point(chip.v[k+2]);
            auto area=cross(q-p,r-p);
            total+=simd_length(area);
            balance+=area;
        }
        assert(total>0&&simd_length(balance)<.001f*total+.0000003f);
    }
    auto original=removed;
    std::sort(original.begin(),original.end());
    std::sort(all.begin(),all.end());
    assert(original==all&&std::adjacent_find(all.begin(),all.end())==all.end());
}

static void notch(Mesh& m,int row,int side,int depth){
    auto& g=m.grids.front();
    auto& l=m.limbs.front();
    kerf::Section s(l,g);
    float u=(row-s.a.y)/(s.b.y-s.a.y);
    float radius=blend(s.r0,s.r1,u);
    // The negative side of an odd-sided trunk is a flat face. Measure
    // depth from that face so a fine pitch still reaches real wood.
    if(side<0&&(l.sides&1))radius*=cosf(pi/l.sides);
    std::vector<int> removed;
    for(int j=row-4;j<row+4;j++)for(int k=0;k<g.nz;k++)for(int i=0;i<g.nx;i++){
        int id=g.cell(i,j,k);
        if(!g.solid(id))continue;
        float d=radius-side*(i-g.nx/2);
        if(d+fabsf(j+.5f-row)*1.7f<depth&&s.volume(id)>1.e-11f)removed.push_back(id);
    }
    for(int id:removed)assert(g.erase(id));
    kerf::releaseUnsupported(g,removed);
    std::vector<Mesh> chips;
    kerf::Chunks addresses;
    float before=tp::volume(l);
    assert(kerf::bite(m,0,g,removed,chips,&addresses));
    assert(tp::valid(m)&&l.netVolume>0);
    checkChips(m,g,removed,chips,addresses);
    double lost=0;
    for(int id:removed)lost+=s.volume(id);
    assert(fabs(before-tp::volume(l)-lost)<1.e-7);
}

static void separate(Mesh& m,int row,Mesh& high){
    auto& l=m.limbs.front();
    auto old=m.grids.front();
    float height=row*old.pitch-old.local(l.a).y;
    auto cut=tp::cutAt(m,0,height/simd_distance(l.a,l.b));
    auto before=tp::frame(m);
    assert(kerf::separate(m,cut,high));
    auto a=tp::frame(m),b=tp::frame(high);
    assert(before.grams==a.grams+b.grams);
    assert(fabsf(before.size.volume-a.size.volume-b.size.volume)<.000001f);
    assert(m.grids.size()==1&&high.grids.size()==1);
    auto& low=m.grids.front();
    auto& top=high.grids.front();
    for(int id=0;id<int(old.state.size());id++){
        assert(low.state[id]==(old.iy(id)<row?old.state[id]:0));
        assert(top.state[id]==(old.iy(id)>=row?old.state[id]:0));
        if(old.iy(id)==row-1)assert(!low.linked(id,1)&&!top.linked(id,1));
    }
}

static void taper(){
    Mesh m;
    tp::record(m,1001);
    V3 p{11.47f,1.3f,16.28f},q=p+V3{.04f,1.45f,-.076f};
    tp::rod(m,-1,TreeRole::Trunk,p,q,.156f,.114f,7,0x84633e);
    tp::rod(m,0,TreeRole::Branch,blend(p,q,.88f),q+Z*.52f,.028f,.013f,5,0x735231);
    auto branch=m.limbs.back();
    std::vector<Vertex> untouched(m.v.begin()+branch.first,m.v.end());
    auto& g=wood::activate(m,0);
    kerf::Section s(m.limbs.front(),g);
    double sum=0,area=0;
    V3 center{};
    for(int id=0;id<int(g.state.size());id++)if(g.solid(id)){
        sum+=s.volume(id);
        if(g.iy(id)!=23)continue;
        auto patch=s.bond(id);
        center+=(patch.center-p)*patch.area;area+=patch.area;
    }
    float u=24*g.pitch/simd_distance(p,q);
    float radius=blend(.156f,.114f,u);
    assert(fabs(sum-tp::volume(m.limbs.front()))<.0000005);
    assert(fabs(area-3.5*sinf(tau/7)*sq(radius))<.000001);
    assert(simd_distance(p+center/float(area),blend(p,q,u))<.00003f);
    notch(m,24,1,5);
    notch(m,24,1,9);
    notch(m,61,-1,6);
    Mesh top;
    separate(m,24,top);
    assert(top.limbs.size()==2);
    assert(!std::memcmp(top.v.data()+top.limbs[1].first,untouched.data(),untouched.size()*sizeof(Vertex)));
    auto f=tp::frame(top);
    auto held=tp::toArtifact(top,1002);
    assert(held&&held->shape.grids.size()==1);
    auto& local=held->shape.grids.front();
    assert(simd_distance(f.world(local.center(237)),top.grids.front().center(237))<.00001f);
    Mesh resumed=held->shape,end;
    notch(resumed,61,-1,9);
    separate(resumed,61,end);
}

static void splinter(){
    Mesh m;
    tp::record(m,1010);
    tp::rod(m,-1,TreeRole::Branch,{},Y*.71f,.073f,.064f,5,0x734532);
    auto& g=wood::activate(m,0);
    int center=g.cell(g.nx/2,16,g.nz/2);
    std::vector<int> removed;
    for(int i=0;i<4;i++)for(int sign:{-1,1}){
        int id=g.adjacent(center,i,sign);
        assert(g.erase(id));removed.push_back(id);
    }
    assert(g.solid(center)&&kerf::releaseUnsupported(g,removed)==1);
    assert(g.removed(center)&&removed.back()==center);
    assert(kerf::releaseUnsupported(g,removed)==0);
}

// A strip of wood with a pre-existing break and a line of direct edge
// contacts. The old break cannot weld itself back into a flying chip.
static void grain(){
    Mesh m;
    tp::record(m,1124);
    tp::rod(m,-1,TreeRole::Trunk,{},Y*.72f,.118f,.106f,7,0x723f25);
    auto& g=wood::activate(m,0);
    std::vector<int> removed;
    std::vector<V3> contacts;
    for(int k=-3;k<=3;k++)for(int i=0;i<3;i++)for(int j=12;j<24;j++){
        int id=g.cell(g.nx/2+i,j,g.nz/2+k);
        assert(g.solid(id));
        if(j==17)assert(g.sever(id,1));
        if(j==14&&i==0)contacts.push_back(g.center(id));
        removed.push_back(id);
    }
    auto prior=g.bonds;
    for(int id:removed)assert(g.erase(id));
    Mesh replay=m;
    std::vector<Mesh> chips;
    kerf::Chunks addresses;
    assert(kerf::bite(m,0,g,removed,chips,&addresses,&prior,&contacts));
    checkChips(m,g,removed,chips,addresses);
    size_t dust=0,along=0,lateral=0,acrossPairs=0,alongPairs=0;
    for(auto& part:addresses){
        for(int id:part){
            assert((g.iy(id)<18)==(g.iy(part.front())<18));
            for(V3 point:contacts)if(g.at(point)==id){
                assert(part.size()==1);
                dust++;
            }
            for(int axis=0;axis<3;axis++){
                if(!(prior[id]&(1u<<axis))||!g.removed(id+g.step(axis)))continue;
                ++(axis==1?alongPairs:acrossPairs);
                auto end=part.end();
                if(std::find(part.begin(),end,id+g.step(axis))!=end)
                    ++(axis==1?along:lateral);
            }
        }
    }
    assert(dust==contacts.size()&&along>removed.size()/2);
    assert(along*acrossPairs>2*lateral*alongPairs);
    kerf::Chunks other;
    assert(kerf::bite(replay,0,replay.grids.front(),removed,chips,&other,&prior,&contacts));
    assert(addresses==other);
}

// Load a single reference section without an axe notch. All relief on
// the two new surfaces must come from the material and the advancing tear.
static std::vector<int> tear(uint64_t seed){
    Mesh m,top;
    tp::record(m,seed);
    tp::rod(m,-1,TreeRole::Trunk,{},Y*.8f,.08f,.066f,9,0x885322);
    auto& g=wood::activate(m,0);
    auto original=g;
    auto mass=tp::milligrams(m);
    auto volume=tp::volume(m.limbs[0]);
    int row=g.ny/2;
    WoodImpact hit;
    hit.motion=X;hit.momentum=100;
    wood::Result result;
    result.limb=0;result.low=row;result.high=row-1;
    result.separated=wood::solve(m,0,g,result,-Y*9.81f,hit,true);
    const auto& path=result.split;
    assert(result.separated&&path.row==row&&path.first<row&&path.last>row);
    assert((path.last-path.first)*g.pitch>.012f);
    int side=0,ends=0;
    for(int id=0;id<int(g.state.size());id++)if(g.solid(id)){
        auto below=[&](int i){return g.iy(i)<path.height[i%g.layer()];};
        for(int axis=0;axis<4;axis++)if(original.linked(id,axis)){
            bool crosses=below(id)!=below(g.adjacent(id,axis,1));
            assert(g.linked(id,axis)!=crosses);
            if(crosses)++(axis==1?ends:side);
        }
    }
    assert(side>0&&ends>0&&side+ends==result.failed);
    assert(wood::detach(m,result,top));
    assert(tp::valid(m)&&tp::valid(top)&&tp::milligrams(m)+tp::milligrams(top)==mass);
    auto& low=m.grids.front();
    auto& high=top.grids.front();
    kerf::Section solid(m.limbs.front(),low);
    double measured=0;
    for(int i=0;i<int(original.state.size());i++){
        assert(int(low.solid(i))+int(high.solid(i))==int(original.solid(i)));
        if(low.solid(i))measured+=solid.volume(i);
    }
    assert(fabs(measured-tp::volume(m.limbs.front()))<1.e-7);
    assert(fabs(volume-measured-tp::volume(top.limbs.front()))<1.e-7);
    // A fresh tear has two copies of each triangle with opposite winding.
    size_t a=0,b=0;
    int uneven=0;
    auto next=[](const Mesh& mesh,size_t& i){
        while(i<mesh.v.size()&&(mesh.v[i].attrs&255)!=Handle)i+=3;
        return i<mesh.v.size();
    };
    while(next(m,a)){
        assert(next(top,b));
        for(int j=0;j<3;j++){
            V3 p=tp::point(m.v[a+j]);
            assert(simd_equal(p,tp::point(top.v[b+(3-j)%3])));
            float y=low.local(p).y/low.pitch;
            uneven+=fabsf(y-roundf(y))>.01f;
        }
        a+=3;b+=3;
    }
    assert(!next(top,b)&&uneven>0);
    // Recut the actual protruding fibres after changing material frames.
    auto held=tp::toArtifact(top,seed+100);
    assert(held);
    Mesh recut=held->shape;
    notch(recut,row,1,6);
    return path.height;
}

// A real bound stone edge must intersect the same surfaces that are drawn.
static void actualStroke(){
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
    auto stone=get(Item::Stone),hammer=get(Item::Stone);
    auto flint=work::knap(stone,hammer);
    auto cord=fabricate(Item::Cord,{get(Item::Fibre),get(Item::Fibre)});
    auto axe=fabricate(Item::Axe,{get(Item::Stick),flint[0],flint[1],cord[0]}).front();
    StoneEdge edge;
    edge.mount(*axe);
    Eye e{{0,1.58f,.83f}};e.lookAt(Y*1.09f);
    int atoms=0;
    for(int swing=0;swing<3;swing++){
        w.forest.index.build(m);
        w.forest.spans={{0,int(m.v.size()),0,-1}};
        for(int j=18;j<=41;j++){
            auto hit=sweepEdge(w,edge,strokePose(e,edge,(j-1)/64.f,0),strokePose(e,edge,j/64.f,0),1.f/120);
            if(!hit.valid())continue;
            int before=tp::frame(m).grams;
            auto result=wood::fracture(m,hit,-Y*9.81f,true);
            assert(result.limb==0&&before==tp::frame(m).grams+result.grams);
            checkChips(m,m.grids.front(),result.removed,result.fragments,result.addresses);
            atoms+=int(result.removed.size());
            assert(!result.separated);
            break;
        }
    }
    assert(atoms>0);
    std::printf("Kerf checks passed with %d atoms released by a crafted stone edge.\n",atoms);
}

// Compare the page and support fast paths against individual material
// addresses. Odd depths exercise the stagger across successive layers.
static void splitLayers(){
    RNG random{92841};
    for(int trial=0;trial<16;trial++){
        WoodGrid g;
        g.nx=27;g.nz=29;g.ny=15;
        g.initialize(g.ny*g.pitch,trial&1?.051f:.031f,trial&1?.031f:.051f,9);
        g.mask(1,14);
        std::vector<int> removed;
        for(int j=2;j<=12;j++)for(int c=0;c<g.layer();c++){
            int id=j*g.layer()+c;
            if(!g.solid(id))continue;
            if((trial&2)&&abs(c%g.nx-g.nx/2)>6)continue;
            if(c==g.layer()/2||random.chance(.24f)){g.erase(id);removed.push_back(id);}
            else for(int axis=0;axis<4;axis++)if(random.chance(.37f))g.sever(id,axis);
        }
        WoodSplit cut;
        cut.row=8;cut.first=5;cut.last=11;
        for(int c=0;c<g.layer();c++)cut.height.push_back(5+random.pick(7));
        for(bool top:{true,false}){
            auto a=g,b=g;
            cut.retain(a,top);
            b.mask(top?cut.first:0,top?g.ny:cut.last);
            for(int c=0;c<g.layer();c++)
                for(int j=top?cut.first:cut.height[c];j<(top?cut.height[c]:cut.last);j++)
                    b.erase(j*g.layer()+c,false);
            assert(a.state==b.state&&a.bonds==b.bonds&&a.shaft()==b.shaft());
        }
        std::vector<uint8_t> seen(g.state.size());
        std::vector<int> pending;
        auto visit=[&](int id){
            if(g.solid(id)&&!seen[id]){seen[id]=1;pending.push_back(id);}
        };
        for(int j:{1,13})for(int c=0;c<g.layer();c++)visit(j*g.layer()+c);
        for(size_t i=0;i<pending.size();i++){
            int id=pending[i];
            for(int d=0;d<4;d++){
                int prior=g.adjacent(id,d,-1);
                if(g.linked(id,d))visit(g.adjacent(id,d,1));
                if(g.linked(prior,d))visit(prior);
            }
        }
        auto expected=removed;
        for(int i=0;i<int(seen.size());i++)if(g.solid(i)&&!seen[i])expected.push_back(i);
        kerf::releaseUnsupported(g,removed);
        assert(removed==expected);
    }
}

int main(){
    splitLayers();
    auto heights=tear(1123);
    assert(heights==tear(1123)&&heights!=tear(1124));
    taper();
    splinter();
    grain();
    actualStroke();
}
