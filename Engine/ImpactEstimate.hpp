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
    float validThrough=0;
    // Project ink back onto the contacted mesh. Stop at the edge of the
    // part instead of letting an ellipse bridge a gap or float off a trunk.
    std::array<V3,96> ink{};
    std::array<bool,96> present{};
    template<class W>void project(const W& w){
        auto p=contact.point,n=contact.normal;
        auto extent=major+spread+.035f;
        StrikeZone zone{{},p-extent,p+extent};
        auto surface=contact.surface;
        if(surface==Impact::Tree)zone.add(w.forest.standing,w.forest.index,surface);
        if(surface==Impact::Rock)zone.add(w.props,w.rockIndex,surface);
        if(surface==Impact::House)w.structureIndex().visit(zone.lo,zone.hi,[&](int start,int end){
            zone.add(w.housing.solids,start,end,surface,-1);
        });
        auto parts=[&](auto& stock){
            stock.inReach(zone.lo,zone.hi,[&](int id,int start,int end){
                if(contact.source==id)zone.add(stock.mesh,start,end,surface,id);
            });
        };
        if(surface==Impact::Basket)parts(w.storage);
        if(surface==Impact::Source)parts(w.survival);
        // The 96 rays are parallel and many thousands of neighbouring
        // triangles can belong to a single deep notch. Reject a whole
        // run only when it is clear of that ray, preserving hit order.
        constexpr size_t run=12;
        std::vector<shaping::Extents> boxes;
        if(zone.near.size()>=96){
            boxes.resize((zone.near.size()+run-1)/run);
            for(size_t i=0;i<zone.near.size();i++){
                auto& tri=zone.near[i].triangle;
                auto& box=boxes[i/run];
                box.add(tri.p);box.add(tri.p+tri.v);box.add(tri.p+tri.w);
            }
        }
        for(int ring=0;ring<2;++ring){
            if(ring&&spread<.002f)continue;
            for(int i=0;i<48;i++){
                float t=i*tau/48;
                V3 q=p+along*(cosf(t)*(major+ring*spread))+across*(sinf(t)*(minor+ring*spread));
                int index=i+ring*48;
                if(surface==Impact::Soil)q.y=w.ground(q.x,q.z);
                else{
                    float reach=std::min(.055f,extent);
                    auto surfaceAt=[&](V3 probe){
                        float limit=1.001f;
                        auto start=probe+n*reach,ray=-n*(2*reach);
                        if(boxes.empty()){
                            for(auto& face:zone.near)face.triangle.trace(start,ray,limit);
                        }else{
                            auto end=start+ray*limit;
                            V3 lo=simd_min(start,end)-.0005f,hi=simd_max(start,end)+.0005f;
                            for(size_t k=0;k<boxes.size();k++){
                                auto& box=boxes[k];
                                if(simd_any(box.lo>hi)||simd_any(box.hi<lo))continue;
                                for(size_t j=k*run;j<std::min(zone.near.size(),(k+1)*run);j++)
                                    zone.near[j].triangle.trace(start,ray,limit);
                            }
                        }
                        if(limit>1)return false;
                        q=start+ray*limit;
                        return true;
                    };
                    if(!surfaceAt(q)){
                        // A small chip can fit entirely inside the tool face.
                        // Clip the contact rim to its edge, leaving gaps in
                        // the damage estimate where there is no material.
                        if(ring)continue;
                        V3 edge=q;
                        q=p;
                        float lo=0,hi=1;
                        for(int j=0;j<6&&major*(hi-lo)>.001f;j++){
                            float mid=(lo+hi)*.5f;
                            if(surfaceAt(blend(p,edge,mid)))lo=mid;
                            else hi=mid;
                        }
                    }
                }
                ink[index]=q+n*.0018f;present[index]=true;
            }
        }
    }
    template<class W> static ImpactEstimate predict(const W& w,Eye eye,bool drawInk=true){
        ImpactEstimate estimate;
        auto& a=w.actions;
        if(w.tool.equipped&&!w.tool.busy()&&!w.tool.load.volume()){
            V3 p,block;
            if(!w.bed.hit(eye.p,eye.forward(),p)||w.housing.trace(eye.p,p,block))return {};
            auto& h=estimate.contact;
            h.point=p;h.normal=Y;h.face=w.bed.at(p.xz);h.surface=Impact::Soil;h.energy=1;
            estimate.along=eye.right();estimate.across=cross(Y,eye.right());
            estimate.major=w.tool.width*.48f;estimate.minor=.03f;estimate.spread=.08f;
            estimate.project(w);return estimate;
        }
        if(!a.striking()||a.edge.samples.empty()||(a.hit&&a.swing>0))return {};
        constexpr float tick=1.f/120.f;
        for(float t=a.swing>0?a.swing:.0001f;t/a.period<=.55f;t+=tick){
            if((t+tick)/a.period<.28f)continue;
            auto hit=a.contactAt(w,eye,t/a.period,(t+tick)/a.period);
            if(!hit.valid())continue;
            estimate.validThrough=t;
            if(!drawInk){estimate.contact=std::move(hit);return estimate;}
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
            estimate.project(w);return estimate;
        }
        return {};
    }
    void draw(Mesh& dst)const{
        if(!contact.valid())return;
        for(int ring=0;ring<2;++ring){
            if(ring&&spread<.002f)continue;
            float r=ring?.0011f:.0016f;
            for(int i=0;i<48;++i)if(!ring||i%4<2){
                int a=ring*48+i,b=ring*48+(i+1)%48;
                if(present[a]&&present[b]&&simd_distance_squared(ink[a],ink[b])>1.e-12f&&simd_distance(ink[a],ink[b])<.035f)
                    dst.rod(ink[a],ink[b],r,r,4,0xffffff,ring?DamageLine:ContactLine);
            }
        }
    }
};
struct AimCache {
    Eye eye{};
    V3 grip{};
    uint64_t tool=0;
    std::array<int,9> key{};
    float phase=-1;
    ImpactEstimate estimate;
    // A visible estimate already sampled the same 120 Hz sweep. The
    // solver never trusts that prediction at contact. A turn, different
    // grip or intervening object still uses the real sweep and cold path.
    template<class W>void prepare(W& w,Eye now){
        auto& a=w.actions;
        auto& f=w.forest;
        if(!a.swing||a.hit||a.motion!=Motion::Standard||!a.striking()||w.housing.active){
            f.windup.reset();return;
        }
        if(a.swing>=.28f*a.period)return;
        if(!a.estimates&&f.windup){f.windup->advance();return;}
        auto hit=a.estimates?estimate.contact:ImpactEstimate::predict(w,now,false).contact;
        if(hit.surface!=Impact::Tree||hit.tree<0||hit.material==Stone){
            f.windup.reset();return;
        }
        if(w.body.active){
            hit.energy*=sq(w.body.grip(1));
            hit.momentum*=w.body.grip(1);
        }
        hit.energy*=a.edge.cutting;
        f.prepare(hit);
    }
    template<class W>void draw(W& w,Eye now){
        auto& a=w.actions;
        if(!a.estimates||w.housing.active||(!a.striking()&&!w.tool.equipped))return;
        std::array<int,9> state={w.bed.revision,w.forest.revision,w.housing.revision,
            w.storage.revision,w.survival.revision,w.rockRevision,a.quarter,a.edge.loss,int(a.motion)};
        // During a stationary wind-up every remaining substep before
        // the first possible contact has the identical sweep ahead.
        bool sameSweep=phase>0&&phase<=a.swing&&a.swing<=estimate.validThrough&&!a.hit;
        if(key!=state||simd_any(grip!=a.grip)||tool!=a.edge.tool||(!sameSweep&&phase!=a.swing)||simd_any(eye.p!=now.p)||
           eye.pitch!=now.pitch||eye.yaw!=now.yaw||w.tool.equipped||std::any_of(w.forest.wood.begin(),w.forest.wood.end(),[](auto& part){return !part.resting;})){
            key=state;grip=a.grip;tool=a.edge.tool;phase=a.swing;eye=now;estimate=ImpactEstimate::predict(w,eye);
        }
        estimate.draw(w.moving);
    }
};
}
