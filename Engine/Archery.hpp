#pragma once
#include "Gear.hpp"
#include "Contact.hpp"
#include "Survival.hpp"

namespace sw {
struct Shaft {
    V3 point,velocity;
    Impact impact=Impact::Flight; // A resting shaft keeps its incoming vector.
    float time=0;
    ArtifactRef object;
    float drag=.0038f;
};
struct Archery {
    std::vector<Shaft> shafts;
    Stock outside;
    int shots=0;
    int bed=-1,structure=-1,trees=-1,nodes=-1,baskets=-1;
    bool drawing=false;
    float draw=0,recoil=0;

    static bool canShoot(const Artifact& a){
        if(a.item==Item::Arrow)return true;
        return (a.item==Item::Stick||a.item==Item::Assembly)&&a.length>.32f&&
               a.diameter<.04f&&a.grams>2&&a.grams<200&&work::measure(a).tip<.009f;
    }
    static ArtifactRef projectile(const Inventory& inv){
        if(auto arrow=inv.find(Item::Arrow))return arrow;
        for(auto& a:inv.stock())if(canShoot(*a))return a;
        return {};
    }
    bool start(const Inventory& inv,Item held=Item::Bow){
        auto weapon=inv.find(held);
        if(!weapon||workshop::profile(weapon->parts).span<=0||!projectile(inv)||recoil>.44f)return false;
        drawing=true;
        return true;
    }
    void cancel(){drawing=false;draw=0;}
    template<class W>
    bool fire(W& w,Eye eye,Item held=Item::Bow){
        Inventory& inv=w.survival.inv;
        auto bow=inv.find(held),arrow=projectile(inv);
        if(!drawing||!bow||!arrow){cancel();return false;}
        auto profile=workshop::profile(bow->parts);
        float speed=profile.speed(*arrow,draw);
        if(speed<=0){cancel();return false;}
        float offset=profile.drift+std::clamp(arrow->curve*.23f,-.012f,.012f);
        V3 dir=unit(eye.forward()+eye.right()*offset);
        Shaft shaft{eye.p+dir*.64f,dir*speed};
        shaft.drag=std::clamp(.0038f*sq(arrow->diameter/.020f)*110.f/arrow->grams,.0006f,.026f);
        if(!inv.takeId(arrow->id,shaft.object)){cancel();return false;}
        V3 hit;
        shaft.impact=sweepContact(w,eye.p,shaft.point,hit);
        if constexpr(requires{w.shaftPlants(shaft,eye.p,hit);})
            w.shaftPlants(shaft,eye.p,shaft.impact==Impact::Flight?shaft.point:hit);
        if(shaft.impact!=Impact::Flight){
            auto end=shaft.point;
            shaft.point=hit;
            if constexpr(requires{w.arrowImpact(shaft,eye.p,end);})w.arrowImpact(shaft,eye.p,end);
        }
        shafts.push_back(shaft);
        cancel();
        recoil=1;
        shots++;
        return true;
    }
    int target(Eye eye)const{
        float best=.24f;
        int found=-1;
        for(int i=0;i<int(shafts.size());i++){
            auto& s=shafts[i];
            if(s.impact==Impact::Flight)continue;
            V3 offset=s.point-unit(s.velocity)*(.47f*s.object->length)-eye.p;
            float d=simd_length(offset);
            if(d>2.43f)continue;
            float score=1-simd_dot(eye.forward(),offset)/std::max(.001f,d)+d*.013f;
            if(score<best){best=score;found=i;}
        }
        return found;
    }
    bool recover(int id,Inventory& inv){
        if(id<0||id>=int(shafts.size())||shafts[id].impact==Impact::Flight||!inv.put(shafts[id].object))return false;
        shafts.erase(shafts.begin()+id);
        return true;
    }
    template<class W>
    void recheck(W& w){
        int stores=0;
        if constexpr(requires{w.storage.revision;})stores=w.storage.revision;
        if(w.bed.revision==bed&&w.housing.revision==structure&&w.forest.revision==trees&&
           w.survival.revision==nodes&&stores==baskets)return;
        for(auto& s:shafts){
            if(s.impact==Impact::Flight)continue;
            V3 near=s.point-unit(s.velocity)*.088f;
            V3 far=s.point+unit(s.velocity)*.088f;
            V3 hit;
            auto impact=sweepContact(w,near,far,hit);
            if(impact==Impact::Flight&&s.impact!=Impact::Soil){
                // A fresh hole may clear the centreline and still catch
                // the shoulders of this exact point. Probe its leading
                // skin in the same frame used to draw the shaft.
                V3 axis=unit(s.velocity);
                auto frame=shaping::along(s.point-axis*(.5f*s.object->length),axis);
                float best=.088f;
                for(auto& vertex:s.object->shape.v){
                    if(vertex.y<s.object->length*.5f-.054f)continue;
                    V3 q=frame.point(shaping::xyz(vertex)),contact;
                    auto kind=sweepContact(w,q-axis*.005f,q+axis*best,contact);
                    if(kind!=s.impact)continue;
                    best=std::max(0.f,simd_dot(contact-q,axis));
                    hit=s.point+axis*best;
                    impact=kind;
                }
            }
            if(impact==Impact::Flight){
                // Removing a wall or a log releases embedded arrows.
                s.impact=impact;
                s.velocity=-unit(s.velocity)*.27f-Y*.24f;
                s.time=0;
            }else{s.impact=impact;s.point=hit;}
        }
        bed=w.bed.revision;structure=w.housing.revision;
        trees=w.forest.revision;nodes=w.survival.revision;baskets=stores;
    }
    template<class W>
    void step(W& w,float dt){
        if(drawing)draw=saturate(draw+dt*1.37f);
        recoil=std::max(0.f,recoil-4.f*dt);
        for(size_t i=0;i<shafts.size();){
            auto& s=shafts[i];
            if(s.impact!=Impact::Flight){++i;continue;}
            s.velocity.y-=9.81f*dt;
            s.velocity*=1.f-s.drag*simd_length(s.velocity)*dt;
            V3 next=s.point+s.velocity*dt;
            s.time+=dt;
            V3 hit;
            auto hitKind=sweepContact(w,s.point,next,hit);
            if constexpr(requires{w.shaftPlants(s,s.point,hit);})
                w.shaftPlants(s,s.point,hitKind==Impact::Flight?next:hit);
            if(hitKind!=Impact::Flight){
                auto start=s.point;
                s.point=hit;
                s.impact=hitKind;
                if constexpr(requires{w.arrowImpact(s,start,next);})w.arrowImpact(s,start,next);
            }else s.point=next;
            if(s.time>8.f||fabsf(s.point.x)>20.f||s.point.z< -3.4f||s.point.z>24.f||s.point.y<-.6f){
                outside.push_back(std::move(s.object));
                shafts[i]=shafts.back();shafts.pop_back();
            }else ++i;
        }
    }
    void render(Mesh& mesh)const{
        for(auto& s:shafts)gear::arrow(mesh,*s.object,s.point,unit(s.velocity));
    }
};
}
