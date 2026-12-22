#pragma once
#include "Forest.hpp"

namespace sw {

// Hauling is a change of custody. Only the transform is mutable while a
// section is being pulled. The immutable local mesh is also what a builder
// receives and what a later release places back in the scene.
struct Hauling {
    uint64_t id=0;
    shaping::Frame pose{};
    V2 last{};
    float grip=0;
    void attach(ArtifactRef object,const shaping::Frame& frame,V3 hand){
        pose=frame;
        last=hand.xz;
        id=object->id;
        grip=std::clamp(simd_dot(hand-pose.origin,pose.y),-.48f*object->length,.48f*object->length);
    }
    template<class W>static float base(const W& w,const Artifact& object,shaping::Frame pose){
        float rise=-INFINITY;
        pose.origin.y=0;
        auto contact=[&](V3 local,float r){
            V3 p=pose.point(local);
            rise=std::max(rise,woodSupport(w,p.x,p.z)+r-p.y);
        };
        if(!object.shape.limbs.empty()){
            for(const auto& limb:object.shape.limbs){
                if(limb.role==TreeRole::Root||limb.role==TreeRole::Foliage)continue;
                int n=std::clamp(int(simd_distance(limb.a,limb.b)/.32f),1,36);
                for(int j=0;j<=n;j++){
                    float t=j/float(n);
                    contact(blend(limb.a,limb.b,t),.91f*blend(limb.r0,limb.r1,t));
                }
            }
        }else for(int k=-7;k<=7;k++)contact(Y*(object.length*k/14.f),.51f*object.diameter);
        return std::isfinite(rise)?rise:w.ground(pose.origin.x,pose.origin.z);
    }
    template<class W>void follow(const W& w,Eye eye){
        auto object=w.survival.inv.hauled();
        if(!object){id=0;return;}
        if(id!=object->id){
            // A dismantled beam leaves the frame beside the player.
            V3 f=cross(Y,eye.right());
            auto next=shaping::along(eye.p+f*(.75f+.5f*object->length)+eye.right()*.39f,f,eye.right());
            next.origin.y=base(w,*object,next);
            attach(object,next,eye.p);
            return;
        }
        V2 travel=eye.p.xz-last;
        if(simd_length_squared(travel)<1.e-10f)return;
        last=eye.p.xz;
        auto q=pose;
        // The near end moves first. The rest trails behind, with a yaw
        // torque proportional to the lever arm of the point of purchase.
        V3 held=q.point(Y*grip);
        float r2=std::max(.009f,sq(object->length)/12.f+sq(grip));
        float turn=std::clamp(grip*(travel.x*q.y.z-travel.y*q.y.x)/r2,-.15f,.15f);
        auto yaw=[&](V3 a){return V3{cosf(turn)*a.x+sinf(turn)*a.z,a.y,cosf(turn)*a.z-sinf(turn)*a.x};};
        q.y=unit(yaw(q.y));
        q.z=unit(cross(yaw(q.x),q.y));
        q.x=unit(cross(q.y,q.z));
        q.origin=held+up(travel,0)-q.y*grip;
        q.origin.y=base(w,*object,q);
        pose=q;
    }
    template<class W>bool release(W& w){
        auto& inv=w.survival.inv;
        auto object=inv.hauled();
        if(!object||object->id!=id)return false;
        if(!object->shape.treeId){
            V2 dir=pose.y.xz;
            if(simd_length_squared(dir)<1.e-6f)dir={1,0};
            V3 p=up(pose.origin.xz,w.floor(pose.origin.xz));
            if(!w.survival.discardId(p,id,simd_normalize(dir)))return false;
        }else{
            Downwood body;
            body.pose=pose;
            body.record=object;
            body.shape=object->shape;
            body.grams=object->grams;
            body.id=object->id;
            body.resting=true;
            Stock released;
            if(!inv.releaseHaul(released))return false;
            w.forest.wood.push_back(std::move(body));
            w.forest.rebuild();
        }
        id=0;
        return true;
    }
    void draw(Mesh& mesh,const Inventory& inv)const{
        if(auto object=inv.hauled();object&&object->id==id)
            shaping::rigid(mesh,object->shape,pose);
    }
};
}
