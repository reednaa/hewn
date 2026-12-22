#include "FoliageContact.hpp"
#include "Plants.hpp"
#include <cassert>
#include <cstdio>
#include <cstring>

using namespace sw;

struct Slope {
    StoneContact stoneContact;
    float ground(float x,float z)const{return .12f*x+.04f*z;}
};

static float energy(const TimberDynamics& b,const shaping::Frame& f){
    return .5f*(b.mass*simd_length_squared(b.velocity)+simd_dot(b.omega,b.inertia(f,b.omega)));
}

static Mesh shoot(float radius){
    Mesh shape;
    treeparts::record(shape,991);
    V3 root{0,.49f,0},butt{-.6f,.49f,0};
    int woody=treeparts::rod(shape,-1,TreeRole::Branch,butt,root,.034f,radius,6,0x664422);
    auto first=shape.v.size();
    uint32_t attrs=wind(Leaf,.55f);
    V3 left{.33f,.22f,-.14f},right{.33f,.22f,.14f},tip{.69f,.021f,.01f};
    shape.tri(root,left,right,0x678e22,attrs);
    shape.tri(right,left,tip,0x788f24,attrs);
    treeparts::foliage(shape,woody,root,first);
    assert(treeparts::valid(shape));
    return shape;
}

static void impulse(){
    Slope w;
    shaping::Frame frame{};
    for(float speed:{.02f,10.f}){
        for(float radius:{.0018f,.023f}){
            Mesh m=shoot(radius);
            auto rest=m.v;
            FoliageContact leaves;
            TimberDynamics body;
            assert(leaves.fit(m)&&body.fit(m));
            assert(leaves.points.size()==4);
            body.velocity=-Y*speed;
            float before=energy(body,frame);
            leaves.step(w,m,frame,body,1.f/120);
            assert(energy(body,frame)<=before+.000001f);
            bool broken=radius<.002f&&speed>1;
            printf("  speed %.2f neck %.4f load %.4f\n",speed,radius,leaves.overload);
            if(broken)assert(leaves.torn==1&&leaves.overload>1&&simd_length(leaves.tearImpulse)>0);
            else assert(leaves.torn<0&&leaves.overload<1);
            Mesh visible;
            leaves.submit(visible,m,frame);
            const auto& l=m.limbs.back();
            assert(visible.v.size()==m.v.size()&&l.grams>0);
            assert(simd_distance(shaping::xyz(visible.v[l.first]),l.a)<.00001f);
            assert(simd_all(shaping::xyz(visible.v[l.first+1])==shaping::xyz(visible.v[l.first+4])));
            assert(simd_all(shaping::xyz(visible.v[l.first+2])==shaping::xyz(visible.v[l.first+3])));
            auto cut=leaves.portion(m,1);
            assert(cut.v.size()==l.count&&cut.limbs.empty()&&cut.treeId==0);
            for(uint32_t j=0;j<l.count;j++){
                auto& v=visible.v[l.first+j];
                assert(v.y>=woodSupport(w,v.x,v.z)-.00001f);
                assert(simd_all(shaping::xyz(v)==shaping::xyz(cut.v[j])));
                assert(v.albedo==m.v[l.first+j].albedo&&v.attrs==Leaf);
                assert(cut.v[j].attrs==m.v[l.first+j].attrs);
            }
            assert(!std::memcmp(rest.data(),m.v.data(),rest.size()*sizeof(Vertex)));
        }
    }
}

static void airborne(){
    Slope w;
    Mesh m=shoot(.015f);
    FoliageContact solver;
    TimberDynamics body;
    shaping::Frame pose{Y*6,Z,Y,-X};
    assert(body.fit(m)&&solver.fit(m));
    body.velocity=V3{1,-7,2};
    float initial=energy(body,pose);
    for(int i=0;i<10;i++)solver.step(w,m,pose,body,1.f/120);
    assert(energy(body,pose)<initial&&solver.torn<0);
    float bend=simd_length(solver.points.back().shift);
    assert(bend>.001f);
    FoliageContact restored;
    assert(restored.fit(m)&&restored.points.size()==solver.points.size());
    restored.points=solver.points;
    body.velocity=body.omega={};
    auto second=body;
    for(int i=0;i<120;i++){
        solver.step(w,m,pose,body,1.f/120);
        restored.step(w,m,pose,second,1.f/120);
    }
    assert(simd_length(solver.points.back().shift)<bend*.01f);
    Mesh a,b;
    solver.submit(a,m,pose);
    restored.submit(b,m,pose);
    assert(a.v.size()==b.v.size()&&!std::memcmp(a.v.data(),b.v.data(),a.v.size()*sizeof(Vertex)));
}

// The rock lies strictly inside a face. Its peak reaches above the sheet,
// while all three leaf corners clear it on their original courses.
static void interior(){
    Slope w;
    Mesh m=shoot(.019f);
    V3 center{.49f,.26f,0};
    Mesh rock;
    rock.block(center,V3{.026f,.055f,.028f},0x8899aa,Stone);
    w.stoneContact.build(rock);
    FoliageContact solver;
    TimberDynamics body;
    assert(body.fit(m)&&solver.fit(m));
    shaping::Frame pose{Y*.075f};
    auto gap=[&](const Mesh& display){
        StoneContact::Overlap h;
        auto* a=&display.v[display.v.size()-3];
        w.stoneContact.intersect(w,shaping::xyz(a[0]),shaping::xyz(a[1]),shaping::xyz(a[2]),h);
        return h.gap;
    };
    Mesh start,end;
    solver.submit(start,m,pose);
    for(auto& v:start.v)assert(v.y>woodSupport(w,v.x,v.z));
    assert(gap(start)<-.03f);
    solver.step(w,m,pose,body,1.f/120,true);
    solver.submit(end,m,pose);
    assert(gap(end)>=-.0001f&&solver.torn<0);
}

static void crown(){
    RNG rng{93782};
    Mesh tree;
    treeparts::record(tree,551);
    pine(tree,rng,{},4.65f,0x779944,2);
    Mesh section;
    assert(treeparts::split(tree,treeparts::cutAt(tree,0,.56f),section));
    Slope w;
    FoliageContact leaves;
    TimberDynamics motion;
    assert(motion.fit(section)&&leaves.fit(section));
    shaping::Frame pose{Y*2.12f,X,Z,-Y};
    auto saved=section.v;
    bool settled=false;
    for(int k=0;k<1200&&!settled;k++){
        settled=motion.step(w,pose,1.f/120);
        leaves.step(w,section,pose,motion,1.f/120,settled);
    }
    assert(settled);
    Mesh draw;
    leaves.submit(draw,section,pose);
    assert(draw.v.size()==section.v.size()&&treeparts::valid(section));
    assert(!std::memcmp(section.v.data(),saved.data(),saved.size()*sizeof(Vertex)));
    int bent=0;
    for(const auto& l:section.limbs){
        for(unsigned k=l.first;k<l.first+l.count;k++){
            V3 now=shaping::xyz(draw.v[k]);
            V3 previous=pose.point(shaping::xyz(section.v[k]));
            if(l.role!=TreeRole::Foliage)assert(simd_distance(now,previous)<.00001f);
            else{
                assert(treeparts::finite(now)&&now.y>=woodSupport(w,now.x,now.z)-.0001f);
                assert(draw.v[k].attrs==Leaf&&draw.v[k].albedo==section.v[k].albedo);
                bent+=simd_distance(now,previous)>.01f;
            }
        }
    }
    assert(bent>0);
    // Another real cut shifts every downstream vertex range. Its previous
    // deformation must follow each surviving shoot through the refit.
    Mesh offcut;
    assert(treeparts::split(section,treeparts::cutAt(section,0,.25f),offcut));
    assert(leaves.fit(offcut));
    Mesh result;
    leaves.submit(result,offcut,pose);
    assert(!leaves.points.empty());
    for(auto& l:offcut.limbs)if(l.role==TreeRole::Foliage){
        assert(!std::memcmp(&result.v[l.first],&draw.v[draw.v.size()-offcut.v.size()+l.first],
                            l.count*sizeof(Vertex)));
    }
}

int main(){
    impulse();
    airborne();
    interior();
    crown();
}
