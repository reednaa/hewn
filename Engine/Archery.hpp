#pragma once
#include "Gear.hpp"
#include "Contact.hpp"
#include "Survival.hpp"
#include "Forearm.hpp"

namespace sw {
struct Shaft {
    V3 point,velocity;
    Impact impact=Impact::Flight; // A resting shaft keeps its incoming vector.
    float time=0;
    ArtifactRef object;
    float drag=.0038f;
    V3 anchor{},axis{}; // Arm-local tip and orientation while lodged.
    void follow(const shaping::Frame& pose){
        point=pose.point(anchor);
        velocity=pose.direction(axis);
    }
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
    // Run both release clearance and ordinary flight through the same
    // segment. A nearer solid clips the path before any tissue can change.
    template<class W>
    void trace(W& w,Shaft& s,V3 end,const shaping::Frame& previous){
        V3 start=s.point,hit;
        auto impact=sweepContact(w,start,end,hit);
        V3 stop=impact==Impact::Flight?end:hit;
        auto plants=[&](V3 from,V3 to){
            if constexpr(requires{w.shaftPlants(s,from,to);})w.shaftPlants(s,from,to);
        };
        V3 brushed=start;
        auto& arm=w.arm;
        if(arm.active){
            V3 a=shaping::inversePoint(previous,start);
            V3 b=shaping::inversePoint(arm.pose,end);
            float fraction=simd_length(stop-start)/std::max(.000001f,simd_length(end-start));
            float edge=std::clamp(s.object->diameter*.14f,.001f,.003f);
            auto pass=arm.sweep(a,blend(a,b,fraction),edge,[&](float t){
                // No foliage beyond a lodged arrow may be disturbed.
                brushed=blend(start,stop,t);
                plants(start,brushed);
                return .5f*s.object->milligrams()*1.e-6f*simd_length_squared(s.velocity);
            });
            if(pass.stopped){
                s.impact=Impact::Arm;
                s.anchor=pass.anchor;
                s.axis=unit(V3{simd_dot(arm.pose.x,s.velocity),simd_dot(arm.pose.y,s.velocity),
                               simd_dot(arm.pose.z,s.velocity)});
                s.follow(arm.pose);
                return;
            }
            if(pass.initial>0)s.velocity*=sqrtf(pass.energy/pass.initial);
        }
        plants(brushed,stop);
        s.impact=impact;s.point=stop;
        if(impact!=Impact::Flight){
            if constexpr(requires{w.arrowImpact(s,start,end);})w.arrowImpact(s,start,end);
        }
    }
    // Fire one of the player's actual arrows from a practice rest in
    // front of the arm. Nothing constrains it to hit once it is in flight.
    template<class W>
    bool incoming(W& w){
        auto& arm=w.arm;
        auto& inv=w.survival.inv;
        auto weapon=inv.find(Item::Bow),arrow=inv.find(Item::Arrow);
        if(!arm.active||!weapon||!arrow||drawing||arm.reach>0||arm.turn>0||arm.inspecting)return false;
        float speed=workshop::profile(weapon->parts).speed(*arrow,.65f);
        if(speed<1)return false;
        V3 target=arm.pose.point({0,0,Forearm::lanes[arm.lane].z});
        float distance=1.35f,time=distance/speed;
        Shaft shaft{target-arm.pose.x*distance,arm.pose.x*speed+Y*(4.905f*(time+1.f/120.f))};
        if(!inv.takeId(arrow->id,shaft.object))return false;
        shafts.push_back(shaft);
        shots++;
        return true;
    }
    template<class W>
    bool fire(W& w,Eye eye,Item held=Item::Bow){
        Inventory& inv=w.survival.inv;
        auto bow=inv.find(held),arrow=projectile(inv);
        if(!drawing||!bow||!arrow){cancel();return false;}
        auto profile=workshop::profile(bow->parts);
        if(w.arm.active){
            float limit=w.arm.limit();
            if(limit<=0){cancel();return false;}
            draw=std::min(draw,limit);
        }
        float speed=profile.speed(*arrow,draw);
        if(speed<=0){cancel();return false;}
        float offset=profile.drift+std::clamp(arrow->curve*.23f,-.012f,.012f);
        V3 dir=unit(eye.forward()+eye.right()*offset);
        V3 start=eye.p,end=eye.p+dir*.64f;
        if(w.arm.active){
            auto hold=gear::bowHold(eye,*bow,draw,recoil,w.meadow.clock,arrow,true);
            start=hold.nock;
            end=start+hold.aim*arrow->length;
        }
        Shaft shaft{start,dir*speed};
        shaft.drag=std::clamp(.0038f*sq(arrow->diameter/.020f)*110.f/arrow->grams,.0006f,.026f);
        if(!inv.takeId(arrow->id,shaft.object)){cancel();return false;}
        trace(w,shaft,end,w.arm.pose);
        shafts.push_back(shaft);
        cancel();
        recoil=1;
        shots++;
        return true;
    }
    int target(Eye eye,bool inspecting=false)const{
        float best=.24f;
        int found=-1;
        for(int i=0;i<int(shafts.size());i++){
            auto& s=shafts[i];
            if(s.impact==Impact::Flight)continue;
            if(inspecting&&s.impact==Impact::Arm)return i;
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
            if(s.impact==Impact::Flight||s.impact==Impact::Arm)continue;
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
    void step(W& w,float dt,Eye eye){
        if(drawing)draw=saturate(draw+dt*1.37f);
        recoil=std::max(0.f,recoil-4.f*dt);
        auto& arm=w.arm;
        auto previous=arm.pose;
        if(arm.active){
            arm.advance(dt);
            arm.view=eye;
            draw=std::min(draw,arm.limit());
            V3 nock{};
            auto weapon=w.survival.inv.find(w.actions.held);
            arm.reach=std::clamp(arm.reach+(drawing&&weapon?8.f:-6.f)*dt,0.f,1.f);
            bool holding=weapon&&w.actions.drawingTool();
            if(arm.reach>0&&holding){
                auto arrow=projectile(w.survival.inv);
                nock=gear::bowHold(eye,*weapon,draw,recoil,w.meadow.clock,arrow,true).nock;
            }
            if(drawing||w.actions.striking())arm.inspecting=false;
            arm.turn=saturate(arm.turn+(arm.inspecting?3.f:-4.f)*dt);
            arm.pose=Forearm::position(eye,nock,holding?arm.reach:0.f,smooth(0,1,arm.turn));
        }
        for(size_t i=0;i<shafts.size();){
            auto& s=shafts[i];
            if(s.impact==Impact::Arm)s.follow(arm.pose);
            if(s.impact!=Impact::Flight){++i;continue;}
            s.velocity.y-=9.81f*dt;
            s.velocity*=1.f-s.drag*simd_length(s.velocity)*dt;
            V3 next=s.point+s.velocity*dt;
            s.time+=dt;
            trace(w,s,next,previous);
            if(s.impact!=Impact::Arm&&(s.time>8.f||fabsf(s.point.x)>20.f||s.point.z< -3.4f||s.point.z>24.f||s.point.y<-.6f)){
                outside.push_back(std::move(s.object));
                shafts[i]=shafts.back();shafts.pop_back();
            }else ++i;
        }
        if(arm.active&&drawing){
            draw=std::min(draw,arm.limit());
            if(arm.limit()<=0)cancel();
        }
    }
    void render(Mesh& mesh)const{
        for(auto& s:shafts)gear::arrow(mesh,*s.object,s.point,unit(s.velocity));
    }
};
}
