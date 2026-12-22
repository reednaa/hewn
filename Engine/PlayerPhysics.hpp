#pragma once
#include "Anatomy.hpp"
#include "TimberDynamics.hpp"
#include <stdexcept>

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
    bool falling=false;
    static shaping::Frame relative(const shaping::Frame& base,const shaping::Frame& f){
        auto local=[&](V3 v){return V3{simd_dot(base.x,v),simd_dot(base.y,v),simd_dot(base.z,v)};};
        return {local(f.origin-base.origin),local(f.x),local(f.y),local(f.z)};
    }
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
    // A joint is specified in child coordinates. On loss of muscle
    // control, record the same point and rest orientation in its parent.
    static V3 attachment(int part){
        if(part>=LFoot)return {0,.040f,.065f};
        if(part>=LThigh)return Y*.195f;
        if(part>=LHand)return Y*.046f;
        if(part>=LArm)return Y*.141f;
        return -Y*(part==Head?.078f:part==Neck?.051f:part==Chest?.124f:.093f);
    }
    using Frames=std::array<shaping::Frame,Parts>;
    static float response(const TimberDynamics& m,const shaping::Frame& f,V3 at,V3 axis){
        V3 moment=cross(at-m.center(f),axis);
        return 1.f/m.mass+simd_dot(moment,m.inverseInertia(f,moment));
    }
    // Use short chains of spheres inscribed in the moving sections for
    // self contact. Neighbouring sections overlap by design at the joint.
    struct Pair {int i,j;V3 point,normal;float depth;};
    using Contacts=std::array<Pair,Parts*(Parts-1)/2>;
    static int contacts(const Frames& pose,Contacts& result){
        static constexpr float radius[Parts]={.083f,.047f,.112f,.092f,.091f,.049f,.049f,
            .040f,.040f,.034f,.034f,.069f,.069f,.053f,.053f,.044f,.044f};
        int count=0;
        for(int i=1;i<Parts;i++)for(int j=0;j<i;j++){
            if(parent[i]==j||parent[j]==i)continue;
            auto& f=pose[i];auto& g=pose[j];
            if(simd_distance_squared(f.origin,g.origin)>sq(.52f))continue;
            auto step=[](int k,const shaping::Frame& a){
                if(k>=LFoot)return a.z*.072f;
                if(k>=LThigh)return a.y*.135f;
                if(k>=LHand)return a.y*.027f;
                if(k>=LArm)return a.y*.095f;
                if(k>=Chest)return a.x*.052f;
                return V3{};
            };
            V3 x=step(i,f),y=step(j,g);
            float best=sq(radius[i]+radius[j]);
            V3 a{},b{};
            for(int u=-1;u<=1;u++)for(int v=-1;v<=1;v++){
                V3 p=f.origin+u*x,q=g.origin+v*y;
                float d=simd_distance_squared(p,q);
                if(d<best){best=d;a=p;b=q;}
            }
            if(best<sq(radius[i]+radius[j])&&best>1.e-10f)
                result[count++]={i,j,blend(a,b,radius[i]/(radius[i]+radius[j])),
                                 unit(a-b),radius[i]+radius[j]-sqrtf(best)};
        }
        return count;
    }
    template<class W>
    void fall(const W& w,Frames& pose,float dt){
        if(!falling){
            for(int i=0;i<Parts;i++)if(parent[i]>=0)
                segments[i].offset=relative(pose[parent[i]],pose[i]);
            falling=true;
        }
        Contacts pairs;
        int count=contacts(pose,pairs);
        // Angular stops, expressed as maximum swing from the joint's
        // last driven orientation. Prevent inversion under compression.
        static constexpr float limits[Parts]={.55f,.47f,.34f,.38f,0,1.7f,1.7f,1.6f,1.6f,
                                              .92f,.92f,1.1f,1.1f,1.35f,1.35f,.66f,.66f};
        struct Stop {V3 n,ra,rb;float rate;};
        Stop stop[Parts]{};
        // Passive joint resistance. Equal and opposite angular impulses
        // let the whole figure turn freely while limiting relative spin.
        for(int i=0;i<Parts;i++){
            int j=parent[i];if(j<0)continue;
            auto& a=segments[i].motion;auto& b=segments[j].motion;
            auto& f=pose[i];auto& g=pose[j];
            auto rest=shaping::combined(g,segments[i].offset);
            V3 bend=(cross(f.x,rest.x)+cross(f.y,rest.y)+cross(f.z,rest.z))*.5f;
            float sine=simd_length(bend);
            if(sine>1.e-5f){
                float cosine=.5f*(simd_dot(f.x,rest.x)+simd_dot(f.y,rest.y)+simd_dot(f.z,rest.z)-1);
                float gap=atan2f(sine,cosine)-limits[i];
                V3 n=bend/sine;
                stop[i]={n,a.inverseInertia(f,n),b.inverseInertia(g,n),gap*(gap>0?.32f:1.f)/dt};
            }
            V3 delta=bend*(i<=Belly?290.f:78.f)+(b.omega-a.omega)*14.f;
            for(V3 axis:{X,Y,Z}){
                V3 ra=a.inverseInertia(f,axis),rb=b.inverseInertia(g,axis);
                float impulse=dt*simd_dot(delta,axis)/simd_dot(ra+rb,axis);
                a.omega+=ra*impulse;b.omega-=rb*impulse;
            }
        }
        // Sequential impulses at the two joint sockets. World contact
        // from the preceding substep propagates up the chain.
        for(int pass=0;pass<9;pass++){
            for(int k=0;k<count;k++){
                auto [i,j,p,n,depth]=pairs[k];
                auto& a=segments[i].motion;auto& b=segments[j].motion;
                float speed=simd_dot(n,a.velocityAt(pose[i],p)-b.velocityAt(pose[j],p));
                float change=std::min(1.6f,depth*.22f/dt)-speed;
                if(change<=0)continue;
                V3 impulse=n*(change/(response(a,pose[i],p,n)+response(b,pose[j],p,n)));
                a.impulse(pose[i],p,impulse);b.impulse(pose[j],p,-impulse);
            }
            for(int k=0;k<Parts;k++){
                int i=pass%2?k:Parts-1-k,j=parent[i];if(j<0)continue;
                auto& a=segments[i].motion;auto& b=segments[j].motion;
                auto& f=pose[i];auto& g=pose[j];
                V3 p=f.point(attachment(i)),q=g.point(segments[i].offset.point(attachment(i)));
                // Keep the two knee axes aligned. The calf can swing
                // around the thigh's local X axis until the leg straightens.
                if(i==LCalf||i==RCalf){
                    auto constrain=[&](V3 axis,float speed){
                        V3 ra=a.inverseInertia(f,axis),rb=b.inverseInertia(g,axis);
                        float change=speed-simd_dot(a.omega-b.omega,axis);
                        float torque=change/simd_dot(axis,ra+rb);
                        a.omega+=ra*torque;b.omega-=rb*torque;
                    };
                    V3 error=cross(f.x,g.x);
                    for(V3 axis:{g.y,g.z})constrain(axis,simd_dot(error,axis)*(.27f/dt));
                    float angle=atan2f(simd_dot(f.y,g.z),simd_dot(f.y,g.y));
                    float rate=simd_dot(a.omega-b.omega,g.x);
                    float lo=-2.15f-angle,hi=.025f-angle;
                    float allowed=std::clamp(rate,lo*(lo>0?.28f:1.f)/dt,hi*(hi<0?.28f:1.f)/dt);
                    if(allowed!=rate)constrain(g.x,allowed);
                }
                auto& limit=stop[i];
                float rate=limit.rate-simd_dot(limit.n,a.omega-b.omega);
                if(rate>0){
                    float strength=rate/simd_dot(limit.n,limit.ra+limit.rb);
                    a.omega+=limit.ra*strength;b.omega-=limit.rb*strength;
                }
                V3 bias=(q-p)*(.26f/dt);
                for(V3 axis:{X,Y,Z}){
                    V3 change=bias+b.velocityAt(g,q)-a.velocityAt(f,p);
                    V3 impulse=axis*(simd_dot(change,axis)/(response(a,f,p,axis)+response(b,g,q,axis)));
                    a.impulse(f,p,impulse);b.impulse(g,q,-impulse);
                }
            }
        }
        for(int i=0;i<Parts;i++)segments[i].motion.step(w,pose[i],dt);
        // An abrupt stop at the ground can separate sockets after the
        // velocity solve. Close excess stretch around the common centre
        // of mass without adding momentum or stiffening small motions.
        for(int pass=0;pass<4;pass++)for(int k=0;k<Parts;k++){
            int i=pass%2?k:Parts-1-k,j=parent[i];if(j<0)continue;
            V3 p=pose[i].point(attachment(i));
            V3 q=pose[j].point(segments[i].offset.point(attachment(i)));
            float d=simd_distance(p,q);
            if(d<=.006f)continue;
            V3 correction=(q-p)*(1-.006f/d);
            float share=float(grams[i])/(grams[i]+grams[j]);
            pose[i].origin+=correction*(1-share);
            pose[j].origin-=correction*share;
        }
    }
    template<class W>
    void step(const W& w,Frames& pose,float dt,bool limp){
        if(segments.empty()||dt<=0)return;
        if(limp||falling){
            // Resolve the joints after each 240 Hz world contact step.
            for(int i=0;i<2;i++)fall(w,pose,dt*.5f);
            return;
        }
        auto goal=pose;
        for(int i=0;i<Parts;i++)pose[i]=shaping::combined(goal[i],segments[i].offset);
        // Drive the two copies of each joint toward the same displacement.
        // Use the reduced mass at the attachment to avoid kicking a light
        // hand or foot when its much heavier neighbour changes direction.
        for(int i=0;i<Parts;i++){
            int j=parent[i];if(j<0)continue;
            auto& a=segments[i].motion;auto& b=segments[j].motion;
            V3 joint=goal[i].point(attachment(i));
            V3 p=pose[i].point(shaping::inversePoint(goal[i],joint));
            V3 q=pose[j].point(shaping::inversePoint(goal[j],joint));
            V3 force=(q-p)*6400.f+(b.velocityAt(pose[j],q)-a.velocityAt(pose[i],p))*85.f;
            if(simd_length_squared(force)<1.e-8f)continue;
            V3 axis=unit(force);
            V3 impulse=force*(dt/(response(a,pose[i],p,axis)+response(b,pose[j],q,axis)));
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
            // Split the support impulse around the solver's ballistic
            // drift, so a stationary section gains no vertical velocity.
            V3 support=Y*(.5f*9.81f*dt);
            m.velocity+=support+dt*(delta*1010.f-m.velocity*25.f);
            m.omega+=dt*(torque*790.f-m.omega*21.f);
            m.step(w,f,dt);
            m.velocity+=support;
            V3 slide=f.origin-g.origin;
            f.origin=g.origin+slide*std::min(1.f,.050f/std::max(.001f,simd_length(slide)));
            s.offset=relative(g,f);
        }
    }
};
}
