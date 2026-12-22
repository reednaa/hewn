#include "Archive.hpp"
#include "Walker.hpp"
#include "PageManager.hpp"
#include <cassert>
#include <cstdio>

using namespace sw;

static void joins(){
    using S=WorldSpec;
    auto gen=std::make_shared<WorldGenerator>(17);
    gen->generate();
    Bed b;b.open(gen);
    for(int x:{-1600,-161,-1,0,159,1918})for(int z:{-1602,-161,-1,0,159,1918}){
        int site=S::key(x,z);
        V2 p=S::centre(site);
        float h=b.ground(p);
        int k=b.at(p);
        assert(b.cells[k].source==uint32_t(site)&&fabsf(b.sample(k,p)-h)<1.e-5f);
        b.connect(k);
        auto& c=b.cells[k];
        for(int i=0;i<6;i++){
            auto& a=b.rims[c.start+i];
            auto& d=b.rims[c.start+(i+1)%6];
            int other=Bed::adjacent(site,i);
            assert(b.cells[d.other].source==uint32_t(other));
            auto q=(a.p+d.p)*.5f;
            assert(S::siteAt(blend(q,p,.05f))==site);
            assert(S::siteAt(blend(q,S::centre(other),.05f))==other);
        }
    }
}
static void cut(Bed& b,V2 p,V2 q){
    int id=b.at(p);
    auto& c=b.cells[id];
    auto soil=c.extract(c.units(.11f));b.touch(id);
    assert(b.deposit(b.at(q),soil));b.updateMeshes();
    assert(b.conserved({}));
}
static void diversion(){
    // A pond against a dry, level bank. Lower the saddle across x=0 by
    // moving those exact columns into a berm, then watch the empty side fill.
    using F=WaterSystem;
    auto g=std::make_shared<WorldGenerator>(29);
    g->generate();
    std::fill(g->elevation.begin(),g->elevation.end(),2.f);
    Bed b;b.open(g);
    F f;f.create(*g);
    std::fill(f.boundary.begin(),f.boundary.end(),0);
    f.spring=-1;
    for(auto& c:f.cells)c={0,2};
    int i=F::id({-.25f,.25f});
    f.cells[i]={.34,1.56f};f.cells[i+2]={0,1.54f};
    f.initial=f.volume();f.refresh();
    for(int j=0;j<30;++j)f.solve(.016f);
    assert(f.cells[i+2].depth==0);
    for(int z=0;z<8;z++)for(int x=0;x<8;x++){
        int a=b.activate(WorldSpec::key(x,z)),d=b.activate(WorldSpec::key(x,z-8));
        auto& c=b.cells[a];auto soil=c.extract(c.units(.37f));
        b.touch(a);assert(b.deposit(d,soil));
    }
    f.banks(b);
    for(int j=0;j<60;++j)f.solve(.016f);
    assert(b.conserved({})&&f.conserved()&&f.cells[i+2].depth>.015);
    printf("Edited channel delivered %.3f m downstream. ",f.cells[i+2].depth);
}
static void physicalWater(World& w){
    using F=WaterSystem;
    F f;f.create(*w.terrain);
    f.spring=-1;f.incoming=f.outgoing=0;
    for(auto& c:f.cells)c={0,3};
    std::fill(f.boundary.begin(),f.boundary.end(),0);
    // Four cells on each side of a watertight spillway.
    for(int j=0;j<8;j++){
        auto& c=f.cells[F::id({j*.5f-1.75f,.25f})];
        c.bed=0;c.depth=j<4?.9:0;
    }
    f.initial=f.volume();f.refresh();
    auto wall=[&](float z0,float z1,int index){
        V3 a={0,-.02f,z0},b={0,1,z0},c={0,1,z1},d={0,-.02f,z1};
        F::slice(f.gates,a,b,c,index);
        F::slice(f.gates,c,d,a,index);
        for(auto& [k,face]:f.gates)f.blocked[k]=1;
    };
    int left=F::id({-.25f,.25f}),right=left+1;
    wall(0,.5f,0);
    assert(f.opening(left*2,0,.8f)==0);
    for(int i=0;i<40;i++)f.solve(.016f);
    assert(f.cells[right].depth<1.e-6&&f.conserved());
    f.gates.clear();wall(0,.125f,0);wall(.25f,.5f,1);
    assert(fabsf(f.opening(left*2,0,.8f)-.25f)<1.e-5f);
    for(int i=0;i<25;i++)f.solve(.016f);
    assert(f.cells[right].depth>.01&&f.conserved());
    printf("Gap depth %.3f m. ",f.cells[right].depth);
    // Load a real post with a head difference across its submerged faces.
    auto& h=w.housing;
    work::Joint j;
    j.member=forage::grow(Item::Stick,2392842,0);j.capacity=1.e6f;
    auto p=w.spawn.p.xz;
    j.pin=up(p,w.ground(p.x,p.y));
    j.pose.origin=j.pin+.2f*Y;
    h.structure.nodes.push_back(j);h.restoreFrame();
    f.loads(w);
    auto& node=h.structure.nodes.front();
    assert(node.hydraulic>0);
    printf("Hydraulic demand %.1f N. ",node.hydraulic);
    node.capacity=10;f.loads(w);
    assert(h.structure.nodes.empty()&&w.forest.wood.back().record==j.member);
    // A limited donor stays nonnegative under sustained high discharge.
    f.gates.clear();std::fill(f.blocked.begin(),f.blocked.end(),0);
    for(int i=0;i<160;i++)f.solve(.016f);
    assert(f.conserved()&&f.cells[right+3].depth>.1);
    for(auto& c:f.cells)assert(c.depth>=0);
    // Real loose wood takes an impulse at its submerged limbs.
    auto& b=w.forest.wood.back();
    b.pose.origin={-.25f,.3f,.25f};
    f.cells[left-1].qx=f.cells[left].qx=.15f;
    fprintf(stderr,"timber initial fluid %.4f m, velocity %.3f, fitted %d, limbs %zu, resting %d\n",f.cells[left].depth,f.current(b.pose.origin.xz).x,b.motion.fitted(),b.shape.limbs.size(),b.resting);
    auto before=b.motion.velocity;
    f.floatWood(w,.01f);
    fprintf(stderr,"after %.5f %.5f\n",b.motion.velocity.x,b.motion.velocity.y);
    assert(b.motion.velocity.y>before.y&&b.motion.velocity.x>before.x);
    Walker person;
    Eye eye=w.spawn;
    int i=F::id(p);
    auto& c=w.water.cells[i];
    c.depth=2.3;c.bed=w.floor(p);c.qx=1.4f;
    person.advance(w,eye,{},false,false,1./60);
    assert(person.swimming&&person.velocity.x>.01f);
    puts("Failure, wood and swimming passed.");
}

static void saved(){
    auto world=std::make_unique<World>();auto& w=*world;
    w.generate(7);w.build();
    auto eye=w.spawn;
    V3 hit;
    bool distant=false;
    for(auto& t:w.forest.trees){
        if(simd_length(t.base.xz)<80)continue;
        auto at=t.base+Y*.41f;
        if(w.forest.index.trace(w.forest.standing,at-X*1.5f,at+X*1.5f,hit)){distant=true;break;}
    }
    assert(distant);
    auto& h=w.housing;
    auto& bag=w.survival.inv;
    assert(bag.stock().empty()&&!bag.hauled());
    assert(!w.waterDepth(eye.p.xz));
    // A placement test fixture uses an actual specimen from this world.
    auto& site=w.survival.nodes[w.survival.nearest(eye.p,Item::Stick)];
    auto piece=site.objects.back();
    assert(bag.put(piece));site.objects.pop_back();
    h.toggle();h.freeBuild=true;h.fit=Housing::Embed;
    eye.pitch=-.78f;
    h.update(w,eye,bag);
    if(!h.valid)fprintf(stderr,"Preview failed: %s\n",h.hint.c_str());
    assert(h.valid&&h.candidate.member==piece);
    assert(h.install(w,eye,h.candidate,bag));
    assert(!bag.find(piece->id)&&h.structure.nodes[0].member==piece);
    w.bed.updateMeshes();
    assert(!w.bed.modified.empty()&&w.bed.conserved({}));
    // A cross-page excavation well past the old playable rectangle.
    cut(w.bed,V2{-70.02f,-60.03f},V2{-69.96f,-59.98f});
    w.water.banks(w.bed);
    float clock=0;
    auto bytes=archive::capture(w,eye,clock);
    uint64_t seed=0;
    assert(archive::worldSeed(bytes,seed)&&seed==7);
    auto restored=std::make_unique<World>();
    restored->generate(seed);restored->build();
    // Reverse activation order before applying the same global addresses.
    restored->bed.at({-69.96f,-59.98f});restored->bed.at({-70.02f,-60.03f});
    archive::resume(*restored,eye,clock,bytes);
    assert(restored->housing.structure.nodes[0].member->id==piece->id);
    auto replay=archive::capture(*restored,eye,clock);
    if(replay!=bytes)fprintf(stderr,"changed offset %td of %zu vs %zu\n",std::mismatch(bytes.begin(),bytes.end(),replay.begin(),replay.end()).first-bytes.begin(),bytes.size(),replay.size());
    assert(bytes==replay);
    printf("Save %zu bytes. ",bytes.size());
    auto& joint=h.structure.nodes.front();
    eye.lookAt(joint.pose.origin);
    assert(h.salvage(w,eye,bag)&&bag.find(piece->id)==piece);
    h.fit=Housing::Rest;h.assist=false;eye.pitch=-.24f;
    h.update(w,eye,bag);
    assert(h.valid&&h.install(w,eye,h.candidate,bag));
    assert(w.forest.wood.back().record==piece);
    physicalWater(w);
}
int main(){
    joins();diversion();saved();
    puts("Generated valley checks passed");
}
