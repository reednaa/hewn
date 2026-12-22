#pragma once
#include "Forest.hpp"

namespace sw {

// A whole article dislodged from the frame remains available to collect.
// Use the debris solver for its flight and contact, then move the same
// record to the ground inventory. A wrapped cord starts in its fitted pose.
struct HouseRelease {
    WoodDebris falling;
    Stock loose;

    void toss(ArtifactRef a,shaping::Frame pose,V3 velocity,V3 omega,Mesh fitted={}){
        if(!a)return;
        WoodChip body;
        body.pose=pose;
        body.origin=a->id;
        body.milligrams=int(std::min<int64_t>(INT32_MAX,a->milligrams()));
        body.foliage=a->item==Item::Fibre||a->item==Item::Cord;
        body.mineral=a->item==Item::Stone;
        body.velocity=velocity;body.omega=omega;
        body.uid=!fitted.v.empty();
        body.shape=body.uid?std::move(fitted):a->shape;
        loose.push_back(std::move(a));
        falling.launch(std::move(body));
    }
    template<class W>
    void advance(W& w,float dt){
        if(loose.empty())return;
        // A coil is compliant. Where its skin touches the ground it
        // dissipates rolling energy in the fibres, unlike a hard rim.
        for(auto& c:falling.chips)if(c.uid&&c.foliage){
            auto& f=c.pose;
            float height=w.ground(f.origin.x,f.origin.z);
            if(f.origin.y>height+.91f)continue;
            bool bears=false;
            for(auto& v:c.shape.v){
                V3 q=f.point(shaping::xyz(v));
                if(q.y<=woodSupport(w,q.x,q.z)+.0025f){bears=true;break;}
            }
            if(!bears)continue;
            float damping=expf(-16.f*std::max(0.f,dt));
            c.omega*=damping;
            c.velocity.xz*=damping;
        }
        falling.tick(w,dt);
        auto& bodies=falling.chips;
        if(falling.active()==bodies.size())return;
        size_t kept=0;
        for(size_t k=0;k<bodies.size();k++){
            auto& body=bodies[k];
            if(body.settled){
                V3 p=body.pose.origin;
                float ground=w.ground(p.x,p.z);
                p.y=w.housing.floor(p.xz,ground);
                V2 d=body.pose.y.xz;
                if(simd_length_squared(d)>.00001f)d=simd_normalize(d);
                if constexpr(requires{w.terrain;w.survival.landed(p,loose[k],body.pose,d);}){
                    if(w.terrain&&!body.uid){
                        if(w.survival.landed(p,loose[k],body.pose,d)>=0)continue;
                        body.settled=false;
                    }else if(w.survival.drop(p,loose[k],d)>=0)continue;
                }else if(w.survival.drop(p,loose[k],d)>=0)continue;
                body.settled=false;
            }
            if(k!=kept){
                bodies[kept]=std::move(body);
                loose[kept]=std::move(loose[k]);
            }
            ++kept;
        }
        bodies.resize(kept);loose.resize(kept);
        falling.rebuild();
    }
    template<class Archive>
    bool archive(Archive& a,bool reading){
        a.stock(loose,8192);
        if(reading)falling.chips.resize(loose.size());
        if(loose.size()!=falling.chips.size())return false;
        for(size_t k=0;k<loose.size();k++){
            const auto& item=loose[k];
            auto& c=falling.chips[k];
            a.pose(c.pose);
            a(c.velocity,c.omega,c.age,c.uid);
            if(c.uid>1||c.age<0||simd_length(c.velocity)>500||simd_length(c.omega)>10000)return false;
            if(c.uid)a.geometry(c.shape);
            else if(reading)c.shape=item->shape;
            if(reading){
                c.origin=item->id;
                c.milligrams=int(std::min<int64_t>(INT32_MAX,item->milligrams()));
                c.foliage=item->item==Item::Fibre||item->item==Item::Cord;
                c.mineral=item->item==Item::Stone;
                c.settled=false;
            }
        }
        if(reading)falling.rebuild();
        return true;
    }
};
}
