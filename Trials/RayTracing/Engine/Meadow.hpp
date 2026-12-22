#pragma once
#include "Bed.hpp"
#include <utility>

namespace sw {

// Three line segments per blade. The GPU synthesizes the tapered ribbon
// directly from these parameters. A cut only changes the retained fraction.
struct Stem {
    V4 base; // root.xyz, vertical reach
    V4 shape; // tip displacement.xz, base half-width vector.xz
    C color;
    int cell;
    float bend,phase;
    V3 knot(int j,float time,float offset)const{
        float t=j/3.f;
        float sway=sinf(phase+1.42f*time)+.44f*sinf(.67f*phase+2.31f*time);
        V2 delta=shape.xy*(.21f*t+.79f*t*t)+V2{1.f,.43f}*(t*t*bend*sway);
        return base.xyz+up(delta,t*base.w+offset);
    }
    // The taper is linear, so the integral of its remaining width is
    // proportional to 2t - t^2. Differences of rounded cumulative masses
    // telescope exactly under repeated cuts.
    int64_t micrograms(float t)const{
        float area=simd_length(shape.zw)*sqrtf(sq(base.w)+simd_length_squared(shape.xy));
        return llround(3.6e7*area*(2.*t-double(t)*t));
    }
};
static_assert(sizeof(Stem)==48);
struct Cutting {
    int source;
    float lo,hi;
    V3 p,velocity,axis;
    float spin,age;
};
struct MowerPose {
    V3 center,right,front;
    float angle=0;
    V3 rotor()const{return right*cosf(angle)+front*sinf(angle);}
};
struct Mower {
    bool equipped=false,powered=false,primed=false;
    float clearance=.096f;
    static constexpr float radius=.382f;
    static constexpr float speed=tau*8.f;
    MowerPose pose{};
    static float floor(const Bed& bed,V2 p,float fallback){
        int id=bed.at(p);
        if(id<0)return fallback;
        return bed.sample(id,p);
    }
    MowerPose locate(const Bed& bed,Eye eye,float angle)const{
        V3 side=eye.right(),ahead=cross(Y,side);
        V2 p=eye.p.xz+ahead.xz*1.21f;
        float mid=floor(bed,p,eye.p.y-1.58f);
        float h[4];
        for(int j=0;j<4;j++){
            V2 q=p+side.xz*(j&1?.398f:-.398f)+ahead.xz*(j&2?.296f:-.296f);
            h[j]=floor(bed,q,mid);
        }
        // Estimate the cutting plane from the four wheel contacts.
        float dx=(h[1]-h[0]+h[3]-h[2])/(4*.398f);
        float dz=(h[2]+h[3]-h[0]-h[1])/(4*.296f);
        float y=.25f*(h[0]+h[1]+h[2]+h[3])+clearance;
        side=unit(side+Y*std::clamp(dx,-.51f,.51f));
        V3 normal=unit(cross(side,ahead+Y*std::clamp(dz,-.51f,.51f)));
        return {up(p,y),side,cross(normal,side),angle};
    }
};
struct SweepFace {
    V3 p,a,b,n;
    float inverse;
    SweepFace(V3 p,V3 q,V3 r):p(p),a(q-p),b(r-p),n(cross(a,b)){
        inverse=1.f/std::max(1.e-16f,simd_length_squared(n));
    }
    float intersect(V3 v0,V3 v1)const{
        V3 delta=v1-v0;
        float denom=simd_dot(delta,n);
        if(fabsf(denom)<1.e-11f)return 2.f;
        float t=simd_dot(p-v0,n)/denom;
        if(t<0||t>1)return 2.f;
        V3 q=v0-p+delta*t;
        float u=simd_dot(cross(q,b),n)*inverse;
        float v=simd_dot(cross(a,q),n)*inverse;
        if(u<-.00001f||v<-.00001f||u+v>1.00001f)return 2.f;
        return t;
    }
};
struct Meadow {
    std::vector<Stem> stems;
    std::vector<float> retained;
    std::array<std::vector<int>,Layout::across*Layout::down> bins;
    std::vector<Cutting> airborne,settled;
    int64_t outside=0;
    int cuts=0,revision=0,bedRevision=0;
    float clock=0;
    double remainder=0;
    Mower mower;
    RNG random{31973};
    bool plant(const Bed& bed,V2 p,V2 tip,V2 normal,float height,C color){
        int k=bed.at(p);
        if(k<0)return false;
        int bin=Layout::block(k%Layout::cols,k/Layout::cols);
        bins[bin].push_back(int(stems.size()));
        float y=bed.sample(k,p)-.008f;
        stems.push_back({V4{p.x,y,p.y,height},V4{tip.x,tip.y,normal.x,normal.y},
                         color,k,height*.169f,p.x*1.53f+p.y*.841f});
        retained.push_back(1.f);
        return true;
    }
    int64_t weight(const Cutting& c)const{
        const auto& stem=stems[c.source];
        return stem.micrograms(c.hi)-stem.micrograms(c.lo);
    }
    int64_t standing()const{
        int64_t n=0;
        for(size_t i=0;i<stems.size();i++)n+=stems[i].micrograms(retained[i]);
        return n;
    }
    int64_t total()const{
        int64_t n=standing()+outside;
        for(auto& c:airborne)n+=weight(c);
        for(auto& c:settled)n+=weight(c);
        return n;
    }
    void sever(int id,float fraction,V3 base,V3 tip,V3 impulse){
        float old=retained[id];
        if(old<=fraction)return;
        retained[id]=fraction;
        V3 p=blend(base,tip,.5f);
        airborne.push_back({id,fraction,old,p,impulse,unit(tip-base),random.range(-13.f,13.f),0.f});
        ++cuts;
        ++revision;
    }
    void sweep(const Bed& bed,const MowerPose& prev,const MowerPose& next){
        V3 a=prev.center,b=next.center;
        V3 s=prev.rotor()*Mower::radius,t=next.rotor()*Mower::radius;
        SweepFace faces[4]={{a,a+s,b+t},{a,b+t,b},{a,a-s,b-t},{a,b-t,b}};
        V3 plane=unit(cross(next.right,next.front));
        const V2 near=b.xz;
        // The canopy extends beyond the root. Test only bins within reach.
        float radius=.96f+simd_distance(a,b);
        int x=int((near.x-bed.x0)*bed.perMetre),z=int((near.y-bed.z0)*bed.perMetre);
        int span=int(radius*bed.perMetre)+2;
        for(int j=std::max(0,(z-span)/bed.tile);j<=std::min(bed.down-1,(z+span)/bed.tile);j++)
        for(int i=std::max(0,(x-span)/bed.tile);i<=std::min(bed.across-1,(x+span)/bed.tile);i++)
        for(int id:bins[i+bed.across*j]){
            const Stem& stem=stems[id];
            if(retained[id]<=0||simd_length_squared(stem.base.xz-near)>radius*radius)continue;
            float offset=bed.supports[stem.cell].x;
            if(stem.base.y+offset>b.y+.35f||stem.base.y+offset+stem.base.w*retained[id]<b.y-.35f)continue;
            float hit=retained[id];
            V3 last=stem.knot(0,clock,offset);
            V3 contact{},tip{};
            for(int k=0;k<3;k++){
                V3 end=stem.knot(k+1,clock,offset);
                float local=2.f;
                for(auto& face:faces)local=std::min(local,face.intersect(last,end));
                if(local<=1&&float(k)+local<hit*3.f){hit=(k+local)/3.f;contact=blend(last,end,local);}
                tip=blend(last,end,saturate(3.f*retained[id]-k));
                if(3.f*retained[id]<=k+1)break;
                last=end;
            }
            if((retained[id]-hit)*stem.base.w<.005f)continue;
            V3 tangent=cross(plane,contact-b);
            V3 impulse=tangent*(Mower::speed*.062f)+plane*random.range(.39f,1.27f);
            impulse+=next.right*random.range(.19f,.73f);
            sever(id,hit,contact,tip,impulse);
        }
    }
    void fall(const Bed& bed,float dt){
        for(size_t j=0;j<airborne.size();){
            auto& c=airborne[j];
            c.age+=dt;
            c.velocity.y-=9.81f*dt;
            c.velocity*=1.f-dt*1.92f;
            c.p+=c.velocity*dt;
            V3 speed=unit(c.velocity);
            c.axis=unit(c.axis+cross(speed,c.axis)*c.spin*dt);
            int id=bed.at(c.p.xz);
            if(id<0){
                outside+=weight(c);
            }else{
                float h=bed.sample(id,c.p.xz);
                if(c.p.y>h+.009f){++j;continue;}
                c.p.y=h+.009f;
                c.axis=unit(V3{c.axis.x+.013f,0,c.axis.z});
                c.velocity=V3{0,0,0};
                settled.push_back(c);
            }
            airborne[j]=airborne.back();
            airborne.pop_back();
        }
    }
    void disturbed(const Bed& bed){
        if(bedRevision==bed.revision)return;
        bedRevision=bed.revision;
        for(int id=0;id<int(stems.size());id++){
            const Stem& stem=stems[id];
            V2 support=bed.supports[stem.cell];
            if(retained[id]<=0||support.y<=.025f)continue;
            V3 base=stem.base.xyz+Y*support.x,tip=base+Y*stem.base.w*retained[id];
            sever(id,0,base,tip,V3{random.range(-.41f,.41f),.62f,random.range(-.44f,.44f)});
        }
        for(auto& c:settled){
            int id=bed.at(c.p.xz);
            if(id>=0)c.p.y=std::min(c.p.y,bed.sample(id,c.p.xz)+.009f);
        }
    }
    void advance(const Bed& bed,Eye eye,double dt){
        disturbed(bed);
        constexpr double tick=1./120.;
        remainder+=dt;
        while(remainder>=tick-1.e-9){
            clock+=float(tick);
            remainder-=tick;
            if(mower.equipped){
                float angle=mower.pose.angle+(mower.powered?Mower::speed*tick:0.f);
                auto next=mower.locate(bed,eye,fmodf(angle,tau));
                if(mower.primed&&mower.powered&&simd_distance(mower.pose.center,next.center)<.57f){
                    // Bound the chord error at the tip. Without this step a
                    // change in rotor phase misses blades near the outer rim.
                    MowerPose previous=mower.pose;
                    constexpr int steps=3;
                    for(int sub=1;sub<=steps;sub++){
                        float q=float(sub)/steps;
                        MowerPose sample{blend(mower.pose.center,next.center,q),
                            unit(blend(mower.pose.right,next.right,q)),unit(blend(mower.pose.front,next.front,q)),
                            blend(mower.pose.angle,angle,q)};
                        sweep(bed,previous,sample);
                        previous=sample;
                    }
                }
                mower.primed=true;
                mower.pose=next;
            }else mower.primed=false;
            if(!airborne.empty())fall(bed,tick);
        }
        if(mower.equipped&&!mower.primed)mower.pose=mower.locate(bed,eye,0);
    }
};
}
