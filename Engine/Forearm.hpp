#pragma once
#include "Blood.hpp"
#include "Voronoi.hpp"
#include <map>

namespace sw {

// The local Y axis runs from elbow to wrist. Only sites with broken
// bonds need records. Other sites are reconstructed in the rest frame.
struct Forearm {
    enum Tissue { Air, Skin, Fat, Muscle, Flexor, Tendon, Vessel, Radius, Ulna, Nerve, Count };
    static constexpr C colors[]={0,0xe9ab83,0xf4ce86,0xa55245,0xcf7060,0x98dfca,
                                  0xfe4362,0xffe8bb,0xffe8bb,0xf7db57};
    // Game tuning. Work to open a single 2 mm cell, in joules.
    static constexpr float work[]={0,.27f,.055f,.12f,.14f,.22f,.055f,1.6f,1.6f,.11f};
    static constexpr float pitch=.002f,length=.30f;
    static constexpr int width=64,rows=150;
    struct Lane { const char* title; float z; };
    static constexpr Lane lanes[]={{"Graze",-.048f},{"Muscle",-.034f},{"Tendon",-.021f},
                                   {"Vessel",-.008f},{"Bone",.009f},{"Nerve",.031f}};
    static constexpr int laneCount=sizeof(lanes)/sizeof(Lane);
    int lane=2;
    bool active=false,inspecting=false;
    Eye view{};
    shaping::Frame pose;
    std::map<int,float> cuts;
    // A cut across a fibre reduces its pull along its entire length.
    // Repeating the cut farther along it cannot charge the same loss twice.
    std::map<int,float> fibres;
    std::array<double,Count> lost{};
    float blood=1,reach=0,turn=0;
    Blood fluid;
    static const BloodGrid& grid(){
        static const auto layout=[]{
            BloodGrid g(.006f);
            BloodGrid::Builder builder{g};
            for(int i=-10;i<=10;i++)for(int j=-24;j<=24;j++)for(int k=-10;k<=10;k++){
                auto p=V3{float(i),float(j),float(k)}*g.pitch;
                auto t=tissue(p);
                if(t==Vessel||((t==Muscle||t==Flexor)&&hash32((i+10)*1040+(j+24)*21+k+10)%4==0))
                    builder.add(0,p,t==Vessel,[](V3){return true;});
            }
            return g;
        }();
        return layout;
    }
    static float radius(float y){return .050f-y*.072f;}
    static Tissue tissue(V3 p){
        float r=radius(p.y),d=simd_length(p.xz);
        if(fabsf(p.y)>.5f*length||d>r)return Air;
        if(d>r-.003f)return Skin;
        if(d>r-.007f)return Fat;
        auto inside=[&](float x,float z,float a,float b){
            return sq((p.x-x)/a)+sq((p.z-z)/b)<=1;
        };
        if(inside(-.020f,.009f,.010f,.011f))return Radius;
        if(inside(.021f,.010f,.010f,.010f))return Ulna;
        if(inside(-.016f,-.021f,.005f,.005f)||inside(-.002f,-.021f,.005f,.005f))return Tendon;
        if(inside(-.029f,-.008f,.004f,.004f))return Vessel;
        if(inside(.002f,.031f,.005f,.004f))return Nerve;
        if(inside(.001f,-.032f,.023f,.008f))return Flexor;
        return Muscle;
    }
    static int address(V3 p){
        V3 b=voronoi::address(p/pitch);
        int i=int(b.x)+width/2,j=int(b.y)+rows/2,k=int(b.z)+width/2;
        if(i<0||i>=width||j<0||j>=rows||k<0||k>=width)return -1;
        return (j*width+k)*width+i;
    }
    static V3 site(int id){
        return pitch*voronoi::site(V3{float(id%width-width/2),float(id/(width*width)-rows/2),
                                      float(id/width%width-width/2)});
    }
    void damage(int id,Tissue t,float fraction){
        fluid.dirty=true;
        cuts[id]=fraction;
        float& broken=fibres[int(t)*width*width+id%(width*width)];
        if(fraction>broken){
            lost[t]+=fraction-broken;
            broken=fraction;
        }
    }
    float limit()const{
        float pull=1-saturate(.0009f*lost[Muscle]+.006f*lost[Flexor]);
        float tendon=1-saturate(lost[Tendon]/22.f),control=1-saturate(lost[Nerve]/9.f);
        float support=1-saturate(std::max(lost[Radius],lost[Ulna])/18.f);
        return saturate((pull*tendon*control*support*blood-.20f)/.67f);
    }
    float leak()const{
        return .00014f*lost[Skin]+.000048f*(lost[Muscle]+lost[Flexor])+.0026f*lost[Vessel];
    }
    void openings(){
        fluid.holes.clear();
        for(auto [id,loss]:cuts){
            auto p=site(id);
            if(tissue(p)==Skin)fluid.open(0,p,unit(V3{p.x,0,p.z}),loss);
        }
        for(auto [id,loss]:cuts)if(tissue(site(id))==Vessel)fluid.connect(0,site(id),loss*5);
        fluid.dirty=false;
    }
    void advance(float tick){
        if(cuts.empty())return;
        fluid.init(grid(),blood,0);
        if(fluid.dirty)openings();
        fluid.advance(grid(),tick,1,leak(),0,0,{},blood);
    }
    const char* condition()const{
        if(lost[Nerve]>0)return "Nerve damage";
        if(lost[Tendon]>0)return "Tendon damage";
        if(lost[Radius]+lost[Ulna]>0)return "Bone damage";
        if(lost[Vessel]>0)return "Vessel leaking";
        if(lost[Flexor]+lost[Muscle]>0)return "Muscle wound";
        return cuts.empty()?"Intact":"Grazed";
    }
    static shaping::Frame position(Eye e,V3 nock,float reach,float turn=0){
        V3 f=e.forward(),r=e.right(),u=e.top();
        V3 wrist=blend(e.p+f*.435f+r*.045f-u*.142f,nock+r*.115f-u*.018f,reach);
        wrist+=turn*(u*.084f-r*.024f+f*.044f);
        V3 axis=unit(-r+u*(.30f-.18f*reach)+f*(.19f+.12f*reach));
        auto basis=shaping::along(wrist-axis*(length*.5f),axis,-f-u*.60f);
        float angle=turn*1.63f,c=cosf(angle),s=sinf(angle);
        return {basis.origin,basis.x*c+basis.z*s,axis,basis.z*c-basis.x*s};
    }
    // Trace in moving material space. A narrow band across the point
    // samples neighbouring fibres. The first unpaid cell arrests the tip.
    struct Passage {
        float initial=0,energy=0;
        bool stopped=false;
        V3 anchor{};
    };
    template<class OnEntry>
    Passage sweep(V3 from,V3 to,float halfEdge,OnEntry enter){
        Passage out;
        V3 d=to-from;
        V3 extent={.066f,.155f,.066f};
        if(simd_any(simd_min(from,to)>extent)||simd_any(simd_max(from,to)<-extent))return out;
        float len=simd_length(d);
        if(len<1.e-7f)return out;
        V3 across=unit(cross(d,fabsf(d.y)<.98f*len?Y:X))*halfEdge;
        int steps=int(ceilf(len/(pitch*.42f)));
        for(int i=0;i<steps;i++){
            float t=(i+.5f)/steps;
            V3 p=from+d*t;
            for(float side:{0.f,-1.f,1.f}){
                int id=address(p+side*across);
                if(id<0)continue;
                auto kind=tissue(site(id));
                if(kind==Air)continue;
                auto old=cuts.find(id);
                float paid=old==cuts.end()?0:old->second;
                if(paid>=1)continue;
                if(!out.initial){
                    out.initial=out.energy=enter(t);
                    if(out.energy<=0)return out;
                }
                if(kind==Skin)fluid.outDue+=.86f*(1-paid);
                float cost=work[kind]*(1-paid);
                if(cost>=out.energy){
                    damage(id,kind,std::min(1.f,paid+out.energy/work[kind]));
                    out.energy=0;out.stopped=true;out.anchor=p;
                    return out;
                }
                damage(id,kind,1);
                out.energy-=cost;
            }
        }
        return out;
    }
};
}
