#include "World.hpp"
#include <cassert>
#include <cstdio>

using namespace sw;

struct Rig {
    Forest forest;
    StoneContact stoneContact;
    struct {int revision=0;} bed,housing;
    float ground(float,float)const{return 0;}
    float roof=0,impact=0;
    int breaks=0;
    template<class Add>void timberSolids(V3 p,float radius,Add&& add)const{
        if(roof&&p.y>roof&&p.y-roof<radius)
            add(V3{p.x,roof,p.z},Y,p.y-roof-radius,17);
    }
    void timberHouse(const TimberStrike& hit,int face){
        assert(face==17&&fabsf(hit.point.y-roof)<1.e-4f);
        impact=std::max(impact,hit.joules);
    }
    void branchBreak(const Downwood&,V3 point){
        assert(std::isfinite(simd_length(point)));++breaks;
    }
    int settle(){
        int n=0;
        for(;n<1800&&(forest.active||forest.debris.active());n++)forest.tick(*this,1.f/120);
        assert(!forest.active&&!forest.debris.active());
        return n;
    }
};
static Mesh forked(float radius){
    Mesh m;
    treeparts::record(m,0x855315);
    treeparts::rod(m,-1,TreeRole::Trunk,-Z*.68f,Z*.68f,.12f,.12f,10,0x725031);
    treeparts::rod(m,0,TreeRole::Branch,{},X*.85f-Y*.48f,radius,radius,8,0x78502e);
    return m;
}
static void refitLimits(){
    auto m=forked(.022f);
    auto& grid=wood::activate(m,1);
    BranchStrain modes;
    auto inspect=[&](BranchStrain& strain){
        assert(strain.fit(m));
        auto& b=strain.bends.front();
        b.peak=Z*.11f;
        b.capacity=.93f;
        wood::bending::Site worst(b);
        float peak=0;
        wood::bending::inspect(m,b,worst,peak);
        return worst;
    };
    inspect(modes);
    int row=grid.ny/2;
    auto& limits=modes.bends.front().limits;
    assert(limits[row-5].bending>0&&limits[row].bending>0);
    float intact=limits[row-5].bending;
    assert(grid.erase(grid.cell(grid.nx/2,row,grid.nz/2)));
    assert(modes.fit(m));
    auto& next=modes.bends.front().limits;
    assert(next[row-5].bending==intact&&!next[row].bending&&!next[row+1].bending);
    BranchStrain cold;
    auto reused=inspect(modes),fresh=inspect(cold);
    assert(reused.limb==fresh.limb&&reused.row==fresh.row&&reused.demand==fresh.demand);
    grid.mask(0,row);
    assert(modes.fit(m)&&modes.bends.front().limits.empty());
}
static void dropped(float radius,float height,bool rock,bool breaks){
    Rig rig;
    if(rock){
        Mesh rock;
        rock.block(V3{0,.2f,7},V3{3,.2f,3},0x776655,Stone);
        rig.stoneContact.build(rock);
    }
    auto& f=rig.forest;
    auto& p=f.wood.emplace_back();
    p.id=0x855315;p.shape=forked(radius);
    p.pose.origin=V3{0,1,7};
    auto g=wood::lattice(p.shape,1);
    assert(p.wake());
    p.pose.origin.y+=height-p.motion.clearance(rig,p.pose);
    int mass=p.grams;
    f.rebuild();
    int ticks=rig.settle();
    auto& result=f.landing;
    printf("  %.0f mm branch, %.3f m onto %s, peak %.4f rad, %d bonds, %d breaks in %.3f s\n",
        2000*radius,height,rock?"stone":"soil",result.peakBend,result.branchBonds,result.branchBreaks,ticks/120.);
    assert(result.peakBend>0&&result.peakStrain>0);
    assert((result.branchBreaks>0)==breaks&&result.branchBreaks==rig.breaks);
    assert(!breaks||result.branchBonds>0);
    int mg=0;
    std::vector<int> assigned(g.state.size());
    for(auto& piece:f.wood){
        mg+=piece.grams*1000;
        assert(piece.resting&&treeparts::valid(piece.shape));
        assert(piece.shape.treeId==0x855315&&piece.motion.clearance(rig,piece.pose)>-.001f);
        for(auto& grid:piece.shape.grids)if(grid.uid==g.uid)
            for(int id=0;id<int(grid.state.size());id++)if(grid.solid(id)){
                assert(g.solid(id));++assigned[id];
            }
    }
    for(auto& c:f.debris.chips){
        assert(c.origin==0x855315);mg+=c.milligrams;
        if(c.uid==g.uid)for(int id:c.atoms){assert(g.solid(id));++assigned[id];}
    }
    if(breaks)for(int id=0;id<int(g.state.size());id++)assert(assigned[id]==int(g.solid(id)));
    assert(mg==mass*1000);
}
static void throughFork(){
    auto m=forked(.019f);
    auto root=m.limbs[1].b,tip=root+X*.28f+Z*.24f;
    treeparts::rod(m,1,TreeRole::Extension,root,tip,.013f,.01f,7,0x78502e);
    BranchStrain modes;
    assert(modes.fit(m));
    assert(modes.bends.size()==2&&modes.bends[1].parent==0);
    modes.advance(1.f/240);
    modes.impulse(2,tip,Y*.025f);
    modes.finish(1.f/240);
    auto& a=modes.bends[0];auto& b=modes.bends[1];
    assert(simd_length(a.angle)>0&&simd_length(b.angle)>0);
    assert(simd_distance(modes.frame({},1).point(root),modes.frame({},2).point(root))<1.e-6f);
    float initial=simd_length(modes.frame({},2).point(tip)-tip);
    for(int i=0;i<240;i++){modes.advance(1.f/240);modes.finish(1.f/240);}
    assert(initial>0&&simd_length(modes.frame({},2).point(tip)-tip)<initial*.001f);
}
static void tearAndRollback(){
    auto m=forked(.022f);
    auto& grid=wood::activate(m,1);
    auto before=grid;
    BranchStrain modes;
    assert(modes.fit(m));
    modes.bends.front().peak=Z*.35f;
    float strain=0,bend=0;
    auto failure=wood::bending::solve(m,modes,strain,bend);
    auto& cut=failure.cut;
    assert(cut.separated&&cut.split.last>cut.split.first);
    int axial=0,side=0;
    grid.changes([&](int,uint8_t bits){
        axial+=bool(bits&2);
        side+=std::popcount(unsigned(bits&13));
    });
    assert(axial>0&&side>0&&cut.failed==axial+side);
    failure.rollback(m);
    assert(grid.state==before.state&&grid.bonds==before.bonds);

    // An impact that exhausts its work leaves a partial crack.
    WoodImpact hit;
    hit.stone=true;hit.motion=X;hit.momentum=100;hit.energy=.012f;
    wood::Result partial;
    partial.low=grid.ny/2;partial.high=partial.low-1;
    assert(!wood::solve(m,1,grid,partial,-Y*9.81f,hit,false));
    assert(partial.failed>0&&partial.energy>0&&partial.energy<=hit.energy);
    assert(grid.state==before.state&&grid.bonds!=before.bonds);
}
static Downwood& log(Rig& w,int id,V3 axis,float radius,float h){
    auto& body=w.forest.wood.emplace_back();
    body.id=id;body.pose.origin=Y*h;
    treeparts::record(body.shape,id);
    treeparts::rod(body.shape,-1,TreeRole::Trunk,-axis,axis,radius,radius,12,0x725031);
    assert(body.wake());return body;
}
static void crossedLogs(){
    Rig w;
    auto& f=w.forest;
    auto& base=log(w,72,Z,.14f,.15f);
    base.pose.origin.y-=base.motion.clearance(w,base.pose);
    base.resting=true;
    log(w,73,X,.10f,1.85f);
    f.rebuild();
    float energy=0,velocity=0;
    for(int n=0;n<900&&f.active;n++){
        f.tick(w,1.f/120);
        energy=std::max(energy,f.wood[1].motion.timberHit.joules);
        velocity=std::max(velocity,simd_length(f.wood[0].motion.velocity));
    }
    auto& a=f.wood[0];auto& b=f.wood[1];
    printf("  Crossed logs, %.2f J peak, %.3f m/s transfer, %.4f m spacing, %d active\n",
        energy,velocity,b.pose.origin.y-a.pose.origin.y,f.active);
    assert(energy>1&&velocity>.1f&&!f.active);
    assert(fabsf(b.pose.origin.y-a.pose.origin.y-.24f)<.002f);
    f.wood.erase(f.wood.begin());
    f.rebuild();
    f.tick(w,1.f/120);
    assert(f.active&&f.wood.front().motion.velocity.y<0);
    w.settle();
    assert(fabsf(f.wood.front().pose.origin.y-.10f)<.004f);
}
static void roof(){
    Rig w;w.roof=1.25f;
    auto& p=log(w,22,X,.025f,1.72f);
    p.motion.velocity=-Y*20.f;
    w.forest.rebuild();
    w.settle();
    assert(w.impact>10);
    assert(fabsf(p.pose.origin.y-w.roof-.025f)<.002f);
    printf("  Swept roof contact, %.2f J peak, %.2f mm centre height above roof\n",w.impact,1000*(p.pose.origin.y-w.roof));
    ++w.bed.revision;
    w.forest.tick(w,1.f/120);
    assert(!w.forest.active);
    w.roof=0;
    ++w.housing.revision;
    w.forest.tick(w,1.f/120);
    assert(w.forest.active&&p.motion.velocity.y<0);
    w.settle();
    assert(p.pose.origin.y<.03f);
}
// A thin roof twig cannot keep accelerating after it outruns its
// striker. Include the spin speed at the actual point of contact.
static void strikeLimit(){
    Rig w;
    auto& d=log(w,92,X*.081f,.003f,1);
    auto& m=d.motion;
    V3 point=m.center(d.pose)+Z*.003f;
    V3 first=m.receiveStrike(d.pose,point,Y*1.3f,.82f,2.f);
    assert(first.y>0);
    float speed=m.velocityAt(d.pose,point).y;
    assert(speed>=2&&speed<=2.211f);
    assert(simd_length(m.receiveStrike(d.pose,point,Y*1.3f,.82f,2.f))==0.f);
}
static void rooted(){
    Rig w;
    auto& tree=w.forest.trees.emplace_back();
    tree.base={};tree.height=3;tree.radius=.17f;
    treeparts::record(tree.shape,104);
    treeparts::rod(tree.shape,-1,TreeRole::Trunk,{},Y*3.f,.17f,.13f,9,0x735334);
    auto& moving=log(w,105,Z*.42f,.03f,1.4f);
    moving.pose.origin.x=-1.f;
    moving.motion.velocity=X*5.f;
    w.forest.rebuild();
    float impact=0;
    for(int i=0;i<150&&w.forest.active;i++){
        w.forest.tick(w,1.f/120);
        impact=std::max(impact,moving.motion.timberHit.joules);
        assert(moving.pose.origin.x<-.15f);
    }
    assert(impact>1);
    w.settle();
}
int main(){
    setbuf(stdout,nullptr);
    refitLimits();
    tearAndRollback();
    strikeLimit();
    rooted();
    throughFork();
    for(bool rock:{false,true}){
        dropped(.010f,1.35f,rock,true);
        dropped(.030f,1.35f,rock,false);
        dropped(.010f,.001f,rock,false);
    }
    crossedLogs();
    roof();
}
