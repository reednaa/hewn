#include "Archive.hpp"
#include "Walker.hpp"
#include <cassert>
#include <cstdio>

using namespace sw;

// A level test patch well outside the original garden. Root positions
// and blade widths are fixed so that grazes and misses are unambiguous.
static constexpr V2 site{-11.f,8.f};
static int shoot(World& w,float x,float z,float width=.016f){
    auto& m=w.meadow;
    int id=int(m.stems.size());
    assert(m.plant(w.bed,site+V2{x,z},{0,0},{width,0},.314f,0x9fbe51));
    m.stems.back().bend=0;
    return id;
}
static void length(const World& w,int id){
    const auto& m=w.meadow;
    GrassRibbon ribbon=m.ribbon(w.bed,id);
    for(int k=0;k<3;k++){
        float before=simd_length(m.stems[id].segment(k));
        assert(fabsf(before-simd_distance(ribbon.p[k],ribbon.p[k+1]))<.000003f);
    }
}
static void reload(World& w){
    archive::Archive<false> before;before.meadow(w);
    auto& m=w.meadow;
    auto mass=m.total();
    m.flex.records.clear();
    m.contact={};m.cuts=0;
    m.airborne.clear();m.settled.clear();m.outside.clear();
    std::fill(m.retained.begin(),m.retained.end(),1.f);
    archive::Archive<true> restore{before.out};
    restore.meadow(w);
    assert(m.conserved()&&m.total()==mass);
    archive::Archive<false> after;after.meadow(w);
    assert(before.out==after.out);
}

static void footsteps(World& w){
    auto& m=w.meadow;
    int heel=shoot(w,0,-.038f),toe=shoot(w,0,.11f);
    int clear=shoot(w,.092f,.01f);
    auto mass=m.total();
    m.footprint(w.bed,site,{0,1},.7f,0);
    assert(m.pose(heel).bent()&&m.pose(toe).bent()&&!m.pose(clear).bent());
    assert(m.ribbon(w.bed,toe).p[3].y<.012f);
    length(w,toe);
    m.advance(w.bed,{},.6);
    reload(w);
    m.advance(w.bed,{},6.);
    assert(!m.pose(toe).bent()&&!m.pose(heel).bent()&&m.flex.records.empty());
    m.footprint(w.bed,site,{0,1},4.1f,3.1f);
    m.advance(w.bed,{},8.);
    auto& pressed=m.flex.records[m.flex.slot[heel]];
    assert(pressed.quiet&&simd_length(pressed.set[0])>.01f);
    float height=m.ribbon(w.bed,heel).p[3].y;
    assert(height>.012f&&height<.305f);
    length(w,heel);
    reload(w);
    assert(m.cuts==0&&m.total()==mass&&m.conserved());
    printf("  Footprints recover after a light step, hard landing leaves %.1f mm of set\n",
           (.306f-height)*1000.f);
}

// The narrow ledge of this single spray and the main shaft have different
// stiffnesses. The space between them must remain entirely untouched.
static void timber(World& w){
    auto& m=w.meadow;
    m={};
    auto& f=w.forest;
    auto& body=f.wood.emplace_back();
    body.id=75301;
    body.pose.origin=up(site,.097f);
    auto& mesh=body.shape;
    treeparts::record(mesh,body.id);
    treeparts::rod(mesh,-1,TreeRole::Trunk,{-.53f,0,0},{.53f,0,0},.096f,.096f,8,0x87462d);
    int first=int(mesh.v.size());
    mesh.tri(V3{-.4f,0,0},V3{-.17f,0,.44f},V3{-.39f,0,.43f},0xcc883b,Leaf);
    treeparts::foliage(mesh,0,{-.4f,0,0},first);
    body.grams=Downwood::weigh(mesh);
    body.resting=true;
    f.rebuild();
    int trunk=shoot(w,.061f,0,.007f),gap=shoot(w,.053f,.284f);
    int spray=shoot(w,-.31f,.33f),near=shoot(w,.061f,.124f);
    int second=shoot(w,.061f,1.f,.007f);
    auto mass=m.total();
    m.advance(w,{},1./60.);
    assert(m.pose(trunk).bent()&&m.pose(spray).bent());
    assert(!m.pose(near).bent()&&!m.pose(gap).bent()&&!m.pose(second).bent());
    assert(m.ribbon(w.bed,trunk).p[3].y<.015f);
    assert(m.ribbon(w.bed,spray).p[3].y>m.ribbon(w.bed,trunk).p[3].y);
    length(w,trunk);
    reload(w);
    m.advance(w,{},3.);
    assert(m.flex.records[m.flex.slot[trunk]].pin==body.id);
    body.pose.origin.z+=1.f;
    f.rebuild();
    m.advance(w,{},1./60.);
    assert(m.pose(second).bent()&&!m.flex.records[m.flex.slot[trunk]].pin);
    m.advance(w,{},6.);
    assert(!m.pose(trunk).bent()&&!m.pose(spray).bent());
    assert(m.flex.records[m.flex.slot[second]].pin==body.id);
    // Remove the lower of two overlapping constraints. The blade can
    // rise only until it reaches the upper pole, even across a reload.
    auto& upper=f.wood.emplace_back();
    upper.id=75302;upper.pose.origin=up(site+V2{0,1},.288f);
    treeparts::record(upper.shape,upper.id);
    treeparts::rod(upper.shape,-1,TreeRole::Trunk,{-.44f,0,0},{.44f,0,0},.095f,.095f,8,0x643121);
    upper.grams=Downwood::weigh(upper.shape);
    upper.resting=true;f.rebuild();
    m.advance(w,{},1./60.);
    assert(m.flex.records[m.flex.slot[second]].pin==75301);
    f.wood.erase(f.wood.begin());f.rebuild();
    m.advance(w,{},1./60.);
    reload(w);
    m.advance(w,{},1./60.);
    assert(m.flex.records[m.flex.slot[second]].pin==75302);
    auto tip=m.ribbon(w.bed,second).p[3].y;
    assert(tip>.09f&&tip<.2f);
    f.wood.clear();f.rebuild();
    m.advance(w,{},7.);
    assert(m.flex.records.empty()&&m.total()==mass&&m.cuts==0);
    printf("  Trunk, air gap and leaf contacts persist across reload and release on lifting\n");
}
static void sever(World& w){
    auto& m=w.meadow;
    m={};
    int down=shoot(w,-.117f,.03f),upward=shoot(w,.11f,.03f);
    int64_t all=m.total();
    m.footprint(w.bed,site+V2{-.117f,.03f},{0,1},.4f,0);
    m.mower.equipped=m.mower.powered=true;
    Eye e{up(site+V2{0,1.21f},1.58f)};
    m.advance(w.bed,e,.13);
    assert(m.cuts==1&&m.retained[down]==1&&m.retained[upward]<.5f);
    m.mower.equipped=m.mower.powered=false;
    auto original=m.ribbon(w.bed,down);
    m.sever(down,.21f,original.at(.21f),original.p[3],V3{.117f,.532f,.198f});
    auto& clipping=m.airborne.back();
    ClippedRibbon piece(m.stems[down],clipping);
    assert(piece.count==4&&clipping.source==down&&clipping.pose.bent());
    for(int k=0;k<piece.count;k++){
        assert(simd_distance(piece.p[k],original.at(piece.t[k]))<.000005f);
        assert(simd_distance(piece.edge[k],original.width(piece.t[k]))<.000005f);
    }
    reload(w);
    m.advance(w.bed,{},1.);
    assert(m.airborne.empty()&&m.settled.size()==2&&m.total()==all&&m.conserved());
    auto c=std::find_if(m.settled.begin(),m.settled.end(),[=](auto& c){return c.source==down;});
    assert(c!=m.settled.end());
    ClippedRibbon landed(m.stems[down],*c);
    for(int i=1;i<landed.count;i++)
        assert(fabsf(simd_distance(landed.p[i],landed.p[i-1])-simd_distance(piece.p[i],piece.p[i-1]))<.00001f);
    reload(w);
    printf("  Physical mower clears a flattened blade, detachment retains the original three spans\n");
}
static void walker(World& w){
    auto& m=w.meadow;
    m={};
    for(int x=-5;x<=5;x++)for(int z=-26;z<=4;z++)shoot(w,x*.035f,z*.044f);
    auto mass=m.total();
    Walker walker;
    Eye e{up(site,1.58f)};
    walker.jump(w);
    walker.advance(w,e,{},false,false,.32f);
    assert(walker.airborne&&m.flex.records.empty());
    walker.advance(w,e,{},false,false,.38f);
    assert(!walker.airborne&&!m.flex.records.empty());
    int count=int(m.flex.records.size());
    walker.advance(w,e,{0,1},false,false,.44f);
    assert(!walker.rightFoot&&int(m.flex.records.size())>count);
    assert(m.conserved()&&m.total()==mass);
    printf("  Jump and alternating footfall load %zu actual blades\n",m.flex.records.size());
}
static void tool(World& w){
    auto& m=w.meadow;
    m={};
    int first=shoot(w,0,-.035f),second=shoot(w,0,.035f);
    int miss=shoot(w,.042f,-.035f);
    int64_t mass=m.total();
    StoneEdge edge;
    edge.samples.push_back({});
    float middle=m.ribbon(w.bed,first).at(.5f).y;
    shaping::Frame from{up(site-V2{0,.080f},middle),Z,Y,-X},to=from;
    to.origin+=Z*.16f;
    m.slice(w.bed,edge,from,to,.5f,1.f);
    assert(!m.cuts);
    m.slice(w.bed,edge,from,to,.01f,.5f);
    assert(m.cuts==1&&m.retained[second]==1&&m.retained[miss]==1);
    assert(fabsf(m.retained[first]-.5f)<.00005f);
    m.slice(w.bed,edge,from,to,.01f,1.f);
    assert(m.cuts==2&&m.retained[miss]==1);
    assert(m.conserved()&&m.total()==mass);
    reload(w);
    printf("  Edge sample stops against an obstruction and leaves the farther shoot intact\n");
}
int main(){
    auto w=std::make_unique<World>();
    w->bed.create(Landscape{},BedStyle::Joined);
    for(auto& c:w->bed.cells)c.base=0;
    for(auto& r:w->bed.rims)r.y=0;
    footsteps(*w);
    timber(*w);
    sever(*w);
    walker(*w);
    tool(*w);
}
