#pragma once
#include "Anatomy.hpp"
#include "TimberDynamics.hpp"

namespace sw::anatomy {

// A driven rigid body for each anatomical section. Walking and aiming
// supply the unloaded frames. Dynamics produces the displacement from them.
struct PlayerPhysics {
    struct Segment {
        TimberDynamics motion;
        shaping::Frame offset;
    };
    static constexpr int grams[Parts]={4600,1100,17400,9500,9700,1880,1880,1220,1220,
                                       490,490,7600,7600,3600,3600,1040,1040};
    static constexpr int parent[Parts]={Neck,Chest,Belly,Hips,-1,Chest,Chest,LArm,RArm,
                                        LFore,RFore,Hips,Hips,LThigh,RThigh,LCalf,RCalf};
    std::vector<Segment> segments;
    static Mesh envelope(const Section& section){
        Mesh shape;
        auto point=[](Ring r,int i){
            float t=tau*(i%12)/12;
            return V3{r.x*cosf(t),r.y,r.back+r.z*sinf(t)};
        };
        auto& rings=section.rings;
        for(int i=0;i<12;i++){
            for(size_t j=1;j<rings.size();j++){
                auto a=rings[j-1],b=rings[j];
                shape.quad(point(a,i),point(b,i),point(b,i+1),point(a,i+1),0,Loose);
            }
            auto a=rings.front(),b=rings.back();
            shape.tri(V3{0,a.y,a.back},point(a,i),point(a,i+1),0,Loose);
            shape.tri(V3{0,b.y,b.back},point(b,i+1),point(b,i),0,Loose);
        }
        return shape;
    }
    void fit(){
        if(!segments.empty())return;
        segments.resize(Parts);
        for(int i=0;i<Parts;i++)
            if(!segments[i].motion.fit(envelope(sections()[i]),grams[i]))
                throw std::runtime_error("Cannot fit player section");
    }
    void impact(int part,const shaping::Frame& pose,V3 local,V3 impulse,float work,float speed){
        fit();
        segments[part].motion.receiveStrike(pose,pose.point(local),impulse,work,speed);
    }
    template<class W>
    void step(const W& w,std::array<shaping::Frame,Parts>& pose,float dt){
        if(segments.empty())return;
        auto goal=pose;
        for(int i=0;i<Parts;i++)pose[i]=shaping::combined(goal[i],segments[i].offset);
        // Drive the two copies of each joint toward the same displacement.
        // Use the reduced mass at the attachment to avoid kicking a light
        // hand or foot when its much heavier neighbour changes direction.
        for(int i=0;i<Parts;i++){
            int j=parent[i];if(j<0)continue;
            auto& a=segments[i].motion;auto& b=segments[j].motion;
            V3 joint=(goal[i].origin+goal[j].origin)*.5f;
            V3 p=pose[i].point(shaping::inversePoint(goal[i],joint));
            V3 q=pose[j].point(shaping::inversePoint(goal[j],joint));
            V3 force=(q-p)*6400.f+(b.velocityAt(pose[j],q)-a.velocityAt(pose[i],p))*85.f;
            if(simd_length_squared(force)<1.e-8f)continue;
            V3 axis=unit(force);
            auto response=[&](const auto& m,auto f,V3 at){
                V3 moment=cross(at-m.center(f),axis);
                return 1.f/m.mass+simd_dot(moment,m.inverseInertia(f,moment));
            };
            V3 impulse=force*(dt/(response(a,pose[i],p)+response(b,pose[j],q)));
            a.impulse(pose[i],p,impulse);b.impulse(pose[j],q,-impulse);
        }
        for(int i=0;i<Parts;i++){
            auto& s=segments[i];
            auto& m=s.motion;auto& f=pose[i];auto& g=goal[i];
            V3 torque=(cross(f.x,g.x)+cross(f.y,g.y)+cross(f.z,g.z))*.5f;
            V3 delta=m.center(g)-m.center(f);
            if(simd_length_squared(delta)+simd_length_squared(torque)<1.e-11f&&
               simd_length_squared(m.velocity)+simd_length_squared(m.omega)<1.e-8f){
                f=g;s.offset={};m.velocity=m.omega={};continue;
            }
            // The pose controller supports the weight. The shared solver
            // integrates free spin, gravity, world contact and friction.
            m.velocity+=dt*(Y*9.81f+delta*1010.f-m.velocity*25.f);
            m.omega+=dt*(torque*790.f-m.omega*21.f);
            m.step(w,f,dt);
            V3 slide=f.origin-g.origin;
            f.origin=g.origin+slide*std::min(1.f,.050f/std::max(.001f,simd_length(slide)));
            auto local=[&](V3 v){return V3{simd_dot(g.x,v),simd_dot(g.y,v),simd_dot(g.z,v)};};
            s.offset={local(f.origin-g.origin),local(f.x),local(f.y),local(f.z)};
        }
    }
};
}
