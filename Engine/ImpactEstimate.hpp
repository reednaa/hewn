#pragma once
#include "EdgeWear.hpp"

namespace sw {
// The predictor sweeps an uncommitted stroke at the simulation's tick rate.
// Only the first contact is definite. The second contour expresses the spread
// of work, without allocating mineral pages or mutating a target.
struct ImpactEstimate {
    WoodImpact contact;
    V3 along{},across{};
    float major=0,minor=0,spread=0;
    template<class W> static ImpactEstimate predict(const W& w,Eye eye){
        ImpactEstimate estimate;
        auto& a=w.actions;
        if(w.tool.equipped&&!w.tool.busy()&&!w.tool.load.volume()){
            V3 p,block;
            if(!w.bed.hit(eye.p,eye.forward(),p)||w.housing.trace(eye.p,p,block))return {};
            auto& h=estimate.contact;
            h.point=p;h.normal=Y;h.face=w.bed.at(p.xz);h.surface=Impact::Soil;h.energy=1;
            estimate.along=eye.right();estimate.across=cross(Y,eye.right());
            estimate.major=w.tool.width*.48f;estimate.minor=.03f;estimate.spread=.08f;
            return estimate;
        }
        if(!a.striking()||a.edge.samples.empty()||(a.hit&&a.swing>0))return {};
        constexpr float tick=1.f/120.f;
        for(float t=a.swing>0?a.swing:.0001f;t/a.period<=.55f;t+=tick){
            if((t+tick)/a.period<.28f)continue;
            auto from=strokePose(eye,a.edge,t/a.period,0);
            auto to=strokePose(eye,a.edge,(t+tick)/a.period,0);
            auto hit=sweepEdge(w,a.edge,from,to,tick);
            if(!hit.valid())continue;
            EdgeContact load(a.edge,hit,a.held);
            auto dir=cross(hit.normal,hit.edge);
            if(simd_length_squared(dir)<1.e-7f)dir=cross(hit.normal,fabsf(hit.normal.y)<.8f?Y:X);
            estimate.across=unit(dir);
            estimate.along=unit(cross(estimate.across,hit.normal));
            auto& profile=a.edge.profile;
            estimate.major=std::clamp(.5f*(profile.span?profile.span:hit.span),.009f,.18f);
            estimate.minor=std::clamp(.5f*load.area/estimate.major,.0045f,estimate.major);
            float resistance=hit.material==Stone?1.395e7f:1.e6f;
            estimate.spread=.024f*sqrtf(std::min(8.f,load.normal/10.f))*
                saturate(1-resistance/std::max(1.f,load.pressure));
            estimate.contact=std::move(hit);
            return estimate;
        }
        return {};
    }
    void draw(Mesh& dst)const{
        if(!contact.valid())return;
        for(int ring=0;ring<2;++ring){
            if(ring&&spread<.002f)continue;
            auto point=[&](int i){
                float theta=i*tau/48;
                return contact.point+contact.normal*.002f+along*(cosf(theta)*(major+ring*spread))+
                       across*(sinf(theta)*(minor+ring*spread));
            };
            float r=ring?.00092f:.00145f;
            for(int i=0;i<48;++i)if(!ring||i%4<2)
                dst.rod(point(i),point(i+1),r,r,4,0xffffff,ring?DamageLine:ContactLine);
        }
    }
};
struct AimCache {
    Eye eye{};
    uint64_t tool=0;
    std::array<int,9> key{};
    float phase=-1;
    ImpactEstimate estimate;
    template<class W>void draw(W& w,Eye now){
        auto& a=w.actions;
        if(!a.estimates||w.housing.active||(!a.striking()&&!w.tool.equipped))return;
        std::array<int,9> state={w.bed.revision,w.forest.revision,w.housing.revision,
            w.storage.revision,w.survival.revision,w.rockRevision,a.quarter,a.edge.loss,int(a.motion)};
        if(key!=state||tool!=a.edge.tool||phase!=a.swing||simd_any(eye.p!=now.p)||
           eye.pitch!=now.pitch||eye.yaw!=now.yaw||w.tool.equipped||!w.forest.wood.empty()){
            key=state;tool=a.edge.tool;phase=a.swing;eye=now;estimate=ImpactEstimate::predict(w,eye);
        }
        estimate.draw(w.moving);
    }
};
}
