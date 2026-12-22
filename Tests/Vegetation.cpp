#include "Practice.hpp"
#include "Walker.hpp"
#include <cassert>
#include <set>
#include <cstdio>
using namespace sw;

static double area(const Mesh& m){
    double a=0;
    for(size_t i=0;i<m.v.size();i+=3){
        auto q=shaping::xyz(m.v[i]);
        a+=.5*simd_length(cross(shaping::xyz(m.v[i+1])-q,shaping::xyz(m.v[i+2])-q));
    }
    return a;
}

static PlantSweep sweep(V3 p,V3 dir,float speed,bool sharp,float radius=0){
    PlantSweep s;
    s.radius=radius;s.sharp=sharp;s.energy=sq(speed)*.18f;
    s.add(p-dir*.035f,p+dir*.035f,dir*speed);
    return s;
}

static void incision(){
    Forest f;
    f.trees.push_back(Tree{{},1,.06f});
    auto& tree=f.trees[0];auto& m=tree.shape;
    treeparts::record(m,987654321);
    treeparts::rod(m,-1,TreeRole::Trunk,{},Y,.07f,.04f,6,0x875432);
    // The blade below sits before another physical face in the same
    // mesh. A clipping must preserve the identity of that later face.
    botany::leaf(m,0,Y,Y+Z*.035f,Y+Z*.29f,X*.06f,.012f,0x629b43,82,false);
    treeparts::rod(m,0,TreeRole::Branch,Y*.83f,Y*.91f+X*.48f,.032f,.015f,5,0x774031);
    f.rebuild();
    assert(treeparts::valid(m));
    auto original=m.limbs[1];
    auto total=treeparts::milligrams(m);
    auto base=area(m);
    WoodImpact hard;hard.face=m.limbs[2].first;hard.energy=1;hard.tree=0;
    auto count=botany::LeafShear::sites(original);
    auto strike=[&](float z){
        FoliageContact active;
        active.open(m,{},{},0);
        auto leaf=(tree.stir?tree.leaves:active).portion(m,1);
        V3 center=Y+Z*z;
        // Aim within the folded plate, off the shared edge.
        auto stroke=sweep(center+X*.008f,Y,10,true);
        f.brush(stroke,0,&hard);
        assert(stroke.torn==1&&tree.stir>0);
        assert(m.limbs.size()==3&&treeparts::valid(m));
        assert(hard.face==int(m.limbs[2].first));
        assert(m.limbs[1].uid==original.uid);
        auto& chip=f.debris.chips.back();
        assert(chip.foliage&&chip.origin==m.treeId&&chip.uid==original.uid);
        assert(chip.milligrams>0&&chip.milligrams<original.milligrams());
        assert(!chip.atoms.empty()&&chip.atoms.back()==count-1);
        assert(chip.atoms.front()==botany::LeafShear::end(m.limbs[1]));
        count=chip.atoms.front();
        auto after=tree.leaves.portion(m,1);
        assert(area(after)>0&&area(chip.shape)>0);
        auto newArea=area(after)+area(chip.shape);
        assert(std::abs(newArea-area(leaf))<area(leaf)*.0001);
    };
    strike(.213f);
    auto missed=sweep(Y+Z*.246f,Y,10,true);
    f.brush(missed,0);
    assert(missed.torn==0&&!missed.bent);
    strike(.116f);
    int64_t mg=treeparts::milligrams(m);
    for(auto& c:f.debris.chips)mg+=c.milligrams;
    assert(mg==total&&area(m)<base);
    auto artifact=treeparts::toArtifact(m,99881);
    assert(artifact&&artifact->milligrams()==treeparts::milligrams(m));
    auto touch=sweep(Y+Z*.08f,Y,.49f,false,.041f);
    f.brush(touch,0);
    assert(touch.bent==1&&!touch.torn);
    bool moved=false;
    for(auto& pt:tree.leaves.points)moved|=simd_length(pt.shift)>.003f;
    assert(moved);
    printf("  Two incisions left %d of %d tissue cells attached. Total %lld mg, including both original tips.\n",
           count,botany::LeafShear::sites(original),(long long)mg);
}

static void looseGrass(const Bed& bed){
    Meadow m;
    assert(m.plant(bed,{0,8},{.068f,.049f},{.016f,0},.41f,0x83bc26));
    int64_t mass=m.total();
    const auto& s=m.stems[0];
    auto live=m.ribbon(bed,0);
    float start=s.interfaceAt(.16f);
    m.sever(0,start,live.at(start),live.at(1),X);
    m.settled.push_back(m.airborne.front());
    m.airborne.clear();
    Cutting flat=m.settled[0],slim=flat;
    flat.axis=slim.axis=X;
    flat.transverse=Z;slim.transverse=Y;
    flat.velocity=slim.velocity=-Y*3.f;
    m.drift(flat,{},1.f/120);m.drift(slim,{},1.f/120);
    assert(flat.velocity.y>slim.velocity.y&&flat.velocity.y<0&&slim.velocity.y> -3.f);
    m.drift(flat,Z,1.f/120);
    assert(flat.velocity.z>0&&flat.velocity.z<1);
    m.settled[0].velocity={};
    // Give the initial cutting a different orientation from its root.
    m.settled[0].axis=unit(V3{.63f,.16f,.87f});
    m.settled[0].transverse=grassAcross(m.settled[0].axis,Y);
    ClippedRibbon before(s,m.settled[0]);
    auto strike=[&](const ClippedRibbon& r,int k,float speed){
        V3 a=r.p[k]-r.edge[k],b=r.p[k]+r.edge[k],c=r.p[k+1]-r.edge[k+1];
        auto cut=sweep((a+b+c)/3.f,face(a,b,c),speed,true);
        m.kick(cut);
        assert(cut.torn==1&&cut.spent>0&&cut.spent<=cut.energy);
        assert(m.total()==mass&&m.conserved()&&m.retained[0]==start);
    };
    strike(before,1,9);
    assert(m.airborne.size()==2&&m.settled.empty());
    ClippedRibbon base(s,m.airborne[0]),top(s,m.airborne[1]);
    assert(m.airborne[0].hi==m.airborne[1].lo);
    assert(simd_distance(base.p[0],before.p[0])<.00001f);
    assert(simd_distance(top.p[top.count-1],before.p[before.count-1])<.00001f);
    assert(simd_distance(top.p[0],base.p[base.count-1])<.00001f);
    assert(simd_distance(top.edge[0],base.edge[base.count-1])<.00001f);
    m.airborne[1].age=.01f;
    strike(top,top.count-2,14);
    assert(m.airborne.size()==3&&m.cuts==3);
    printf("  One loose strip cut at rest and again in flight, %lld micrograms accounted for.\n",(long long)mass);
}

static void interaction(){
    auto world=std::make_unique<World>();auto& w=*world;
    assert(w.style==BedStyle::Voronoi);
    w.build();
    looseGrass(w.bed);
    auto& m=w.meadow;
    auto& f=w.forest;
    int border=0;
    for(auto& stem:m.stems){
        if(fabsf(stem.base.x)>12.f)border++;
        assert(w.bed.at(stem.base.xz)==stem.cell);
    }
    assert(border>10000&&m.flowers.heads.size()>500);
    auto grams=m.total();
    int id=m.flowers.first;
    auto lit=m.ribbon(w.bed,id);
    auto h=m.flowers.find(id);
    auto shape=Blossoms::frame(lit);
    auto& v=m.flowers.points;
    auto tri=v.data()+h->first;
    V3 a=shape.point(tri[0].p),b=shape.point(tri[1].p),c=shape.point(tri[2].p);
    auto stroke=sweep((a+b+c)/3.f,face(a,b,c),9.f,true);
    m.brush(w.bed,stroke,true);
    assert(m.retained[id]<1&&m.conserved()&&m.total()==grams);
    auto clip=std::find_if(m.airborne.begin(),m.airborne.end(),[&](const auto& c){return c.source==id;});
    assert(clip!=m.airborne.end()&&clip->hi==1&&m.weight(*clip)>=h->micrograms);
    Mesh projection;
    clippingStrip(projection,m,*clip,false);
    assert(projection.v.size()>=size_t(h->end-h->first)&&simd_distance(shaping::xyz(projection.v[0]),a)<.0001f);
    FieldRun run(w);run.firstTools();run.equip(Item::Axe);
    V2 p{-5.392250f,11.228230f};
    run.eye=Eye{up(p,w.floor(p)+1.58f),-.097360f,.393724f};
    auto mass=[&]{
        int64_t mg=0;
        for(auto& t:f.trees)mg+=treeparts::milligrams(t.shape);
        for(auto& t:f.wood)mg+=treeparts::milligrams(t.shape);
        for(auto& c:f.debris.chips)mg+=c.milligrams;
        return mg;
    };
    auto before=mass();
    run.chop();
    assert(f.debris.chips.size()>0&&mass()==before);
    auto touched=std::count_if(f.trees.begin(),f.trees.end(),[](auto& t){return t.stir>0;});
    assert(touched>0);
    for(auto& t:f.trees)assert(treeparts::valid(t.shape));
    auto data=archive::capture(w,run.eye,1);
    auto fresh=std::make_unique<World>();fresh->build();
    Eye eye;float time=0;
    archive::resume(*fresh,eye,time,data);
    assert(archive::capture(*fresh,eye,time)==data);
    for(int step=0;step<120;step++){
        w.step(eye,1./60.);
        fresh->step(eye,1./60.);
    }
    assert(archive::capture(*fresh,eye,time)==archive::capture(w,eye,time));
    assert(mass()==before&&m.total()==grams&&m.conserved());
    for(auto& t:f.trees)assert(!t.stir&&t.leaves.points.empty());
    printf("  %zu stems, %zu flowers, %d margin blades. Crown and clippings replayed identically.\n",
           m.stems.size(),m.flowers.heads.size(),border);
}

static void litter(){
    auto world=std::make_unique<World>();auto& w=*world;
    w.scene=1;w.build();
    auto& d=w.forest.debris;
    assert(d.natural>2000&&d.natural==d.chips.size());
    auto& leaf=d.chips[d.natural/2];
    assert(leaf.settled&&leaf.foliage);
    auto before=leaf.pose;
    auto uid=leaf.uid;
    V3 p=before.point(shaping::bounds(leaf.shape).mid());
    auto foot=sweep(p,X,2.8f,false,.065f);
    d.brush(foot);
    assert(!leaf.settled&&d.active()&&foot.spent>0);
    for(int k=0;k<600&&d.active();k++)d.tick(w,1.f/120.f);
    assert(leaf.uid==uid&&leaf.settled&&simd_distance(leaf.pose.origin,before.origin)>.005f);
    printf("  %zu distinct autumn leaves. Kicked leaf %u travelled %.2f m.\n",
           d.natural,uid,simd_distance(leaf.pose.origin,before.origin));
}
int main(){incision();interaction();litter();}
