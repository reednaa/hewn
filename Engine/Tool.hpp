#pragma once
#include "Bed.hpp"
#include "Shaping.hpp"
namespace sw {

struct Parcel {
    V3 p,v,rotation;
    Mix matter;
    float radius=0,age=0;
    int bounces=0;
    uint32_t seed=0;
};

struct Pose {
    V3 tip,heel,right;
    V3 ahead()const{return unit(tip-heel);}
    V3 normal()const{return unit(cross(right,ahead()));}
};
inline Pose interpolate(Pose a,Pose b,float t){
    return {blend(a.tip,b.tip,t),blend(a.heel,b.heel,t),unit(blend(a.right,b.right,t))};
}
struct Shovel {
    float width=.35f,length=.426f,tipOffset=0;
    Units capacity=12*litre;
    uint64_t implement=0;
    // The working end comes from the actual pair of mounted flakes.
    // The lab shovel is a separate test fixture with a pressed steel blade.
    void fit(ArtifactRef object){
        implement=object?object->id:0;
        primitive=bool(object);
        if(!object){
            width=.35f;length=.426f;tipOffset=0;capacity=12*litre;
            return;
        }
        if(object->item!=Item::Spade){
            auto bounds=shaping::bounds(object->shape);
            V3 size=bounds.size();
            width=std::min(.37f,size.x);length=std::min(.33f,size.y);
            tipOffset=bounds.hi.y;
            capacity=std::max(Units(1),Units(.24f*width*length*std::min(.12f,size.z)*cubicMetre));
            return;
        }
        size_t n=0;
        for(auto& part:object->parts)if(part->item==Item::Stick)n+=part->shape.v.size();
        shaping::Extents head;
        for(auto& part:object->parts)if(part->item==Item::Stone)
            for(size_t k=0;k<part->shape.v.size()&&n<object->shape.v.size();++k)
                head.add(shaping::xyz(object->shape.v[n++]));
        width=std::clamp(head.size().x,.035f,.37f);
        length=std::clamp(head.size().y,.035f,.33f);
        tipOffset=std::isfinite(head.hi.y)?head.hi.y:0.f;
        capacity=std::max(Units(1),Units(.047f*width*length*cubicMetre));
    }
    static constexpr float reachTime=.28f,sweepTime=.43f,liftTime=.41f;
    static constexpr float tick=1.f/120.f;
    Mix load,escaped;
    std::vector<Parcel> parcels;
    V3 target{},direction{};
    Pose pose{};
    RNG random{9139};
    double remainder=0;
    float resistance=0,progress=-1,tilt=0,release=0;
    bool equipped=false,tipping=false,fling=false,primitive=false;
    int ticks=0,strokes=0;
    Mix inventory()const{
        Mix m=load+escaped;
        for(auto& p:parcels)m+=p.matter;
        return m;
    }
    bool busy()const{return progress>=0;}
    bool start(const Bed& bed,Eye eye){
        equipped=true;
        if(busy()||load.volume()>=capacity||tilt>.05f)return false;
        if(!bed.hit(eye.p,eye.forward(),target))return false;
        direction=unit(cross(Y,eye.right()));
        int id=bed.at(target.xz);
        const auto& cell=bed.cells[id];
        resistance=saturate(cell.moisture*.32f+(cell.cover()==Clay?.25f:0.f)+cell.bearing().pressure/410000.f);
        progress=0.f;
        strokes++;
        return true;
    }
    Pose hold(Eye eye)const{
        V3 f=eye.forward(),u=eye.top(),r=eye.right();
        V3 heel=eye.p+f*.735f+r*.353f-u*.307f;
        heel+=unit(cross(Y,r))*(tilt*.298f)+Y*(tilt*.044f)+r*tilt*.086f;
        float angle=.446f-tilt*.206f;
        V3 blade=unit(f*cosf(angle)+u*sinf(angle)-r*.187f);
        V3 right=unit(cross(blade,u));
        float roll=tilt*1.42f;
        right=right*cosf(roll)+cross(right,blade)*sinf(roll);
        return {heel+blade*length,heel,right};
    }
    Pose cut(float f)const{
        float depth=(primitive?std::min(.155f,length*.85f)*(1.f-.41f*resistance):.155f-.064f*resistance)*powf(std::max(0.f,sinf(pi*f)),.8f);
        V3 tip=target+direction*((f-.49f)*.436f)-Y*depth;
        V3 side=cross(direction,Y);
        V3 slope=unit(direction+Y*blend(-.87f,-.54f,f)-side*.27f);
        return {tip,tip-slope*length,unit(cross(slope,Y))};
    }
    Pose locate(Eye eye)const{
        if(!busy())return hold(eye);
        float f=(progress-reachTime)/sweepTime;
        if(f<0)return interpolate(hold(eye),cut(0),smooth(0,reachTime,progress));
        if(f<=1)return cut(f);
        float up=smooth(0,liftTime,progress-reachTime-sweepTime);
        Pose p=interpolate(cut(1),hold(eye),up);
        V3 arc=Y*(.16f*sinf(up*pi));
        p.heel+=arc;
        p.tip+=arc;
        return p;
    }
    void excavate(Bed& bed){
        // Intersect the leading edge of the blade with the present surface.
        // A rounded cross section leaves a deeper cut along the centreline.
        bed.nearby(pose.tip.xz,width*.6f+(primitive?.055f:0),[&](int id,Column& c){
            V2 delta=c.site-pose.tip.xz;
            float lateral=simd_dot(delta,pose.right.xz)/(width*.5f);
            float front=simd_dot(delta,unit(pose.ahead()).xz)+sq(lateral)*.048f*std::min(1.f,width/.35f);
            if(fabsf(lateral)>1.f||front>.012f||front<-.048f)return;
            float lip=pose.tip.y+sq(lateral)*(primitive?std::min(.062f,width*.14f):.062f);
            float depth=c.elevation()-lip;
            if(depth<.0002f)return;
            Units amount=std::min(c.units(depth),capacity-load.volume());
            if(amount<1)return;
            load+=c.extract(amount);
            bed.touch(id);
        });
    }
    void emit(float dt,Eye eye){
        if(!load.volume()){release=0;return;}
        // Gravity clears the blade faster as its angle approaches vertical.
        float flow=smooth(.13f,.89f,tilt);
        release+=dt*(fling?670.f:296.f)*flow;
        while(release>=1&&load.volume()){
            release-=1;
            Mix matter=load.take(Units(random.range(29000,96000)));
            float radius=cbrtf(float(matter.volume())/float(cubicMetre)*.2387324f);
            V3 edge=blend(pose.heel,pose.tip,random.range(.41f,.97f))-pose.right*(width*.46f)+pose.normal()*.024f;
            float speed=fling?3.78f:.82f;
            V3 spread=pose.right*random.range(-.37f,.37f)+eye.forward()*random.range(-.31f,.29f);
            V3 motion=spread+unit(cross(Y,eye.right()))*speed+Y*(fling?1.19f:-.24f);
            parcels.push_back({edge+Y*radius,motion,radial(random.f()*tau),matter,radius,0,0,random.seed});
        }
    }
    void integrate(Bed& bed,float dt){
        for(size_t k=0;k<parcels.size();){
            Parcel& p=parcels[k];
            p.v.y-=9.81f*dt;
            p.p+=p.v*dt;
            p.age+=dt;
            int id=bed.at(p.p.xz);
            bool done=false;
            if(id<0){
                escaped+=p.matter;
                done=true;
            }else{
                float surface=bed.sample(id,p.p.xz);
                if(p.p.y<surface+p.radius||p.age>5.f){
                    auto& c=bed.cells[id];
                    if(p.bounces<1&&p.v.y<-1.55f&&c.moisture<.78f){
                        p.p.y=surface+p.radius;
                        p.v.y*=-.13f*(1.f-c.moisture);
                        p.v.xz*=.52f;
                        p.bounces++;
                    }else{
                        if(c.fixed){
                            int receiver=bed.receivingCell(p.p.xz);
                            if(!bed.deposit(receiver,p.matter))escaped+=p.matter;
                        }else bed.impact(p.p.xz,p.radius,p.matter);
                        done=true;
                    }
                }
            }
            if(done){parcels[k]=parcels.back();parcels.pop_back();}
            else ++k;
        }
    }
    void advance(Bed& bed,Eye eye,double dt){
        remainder+=dt;
        while(remainder>=tick-1e-9){
            remainder-=tick;
            ticks++;
            if(busy()){
                progress+=tick;
                if(progress>reachTime+sweepTime+liftTime)progress=-1;
            }
            float requested=tipping&&!busy()&&equipped?1.f:0.f;
            tilt+=std::clamp(requested-tilt,-tick*3.75f,tick*4.12f);
            pose=locate(eye);
            if(progress>=reachTime&&progress<=reachTime+sweepTime)excavate(bed);
            if(requested>0)emit(tick,eye);
            else release=0;
            integrate(bed,tick);
            bed.settle();
        }
        pose=locate(eye);
        bed.updateMeshes();
    }
};
}
