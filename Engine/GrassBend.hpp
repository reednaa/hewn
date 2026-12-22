#pragma once
#include "GrassPose.hpp"
#include "Bed.hpp"

namespace sw {

// Polar angle about the root, represented as a vector in the horizontal
// plane. A blade can pass through vertical without a discontinuous azimuth.
inline V2 grassTilt(V3 v){
    float r=simd_length(v.xz);
    return r<1.e-8f?V2{}:v.xz*(atan2f(r,v.y)/r);
}
inline V3 grassDirection(V2 tilt){
    float a=simd_length(tilt);
    return a<1.e-7f?Y:up(tilt*(sinf(a)/a),cosf(a));
}
inline V2 grassUnit(V2 p,V2 fallback={1,0}){
    return simd_length_squared(p)<1.e-10f?fallback:simd_normalize(p);
}

struct GrassBend {
    int id=-1;
    GrassPose pose;
    V2 angle[3]{},velocity[3]{},set[3]{};
    // Positive while a passing foot or a moving branch is bearing down.
    // A sustained load records the exact body keeping the blade pinned.
    float hold=0,load=0,gap=0;
    uint64_t pin=0;
    bool quiet=false;
};
struct GrassBends {
    std::vector<GrassBend> records;
    std::vector<int> slot;
    int revision=0;

    GrassPose pose(int id,float fraction)const{
        int i=slot[id];
        if(i<0)return {fraction};
        auto p=records[i].pose;
        p.retained=fraction;
        return p;
    }
    void erase(int id){
        int i=slot[id];
        if(i<0)return;
        slot[records.back().id]=i;
        records[i]=records.back();
        records.pop_back();
        slot[id]=-1;
        ++revision;
    }
    GrassBend& touch(int id){
        if(slot[id]<0){
            slot[id]=int(records.size());
            records.emplace_back().id=id;
        }
        return records[slot[id]];
    }

    template<class Archive>
    bool archive(Archive& a,bool reading){
        bool valid=true;
        if(reading)std::fill(slot.begin(),slot.end(),-1);
        int index=0;
        a.list(records,slot.size(),[&](GrassBend& b){
            a(b.id,b.hold,b.load,b.gap,b.pin,b.quiet);
            valid&=b.id>=0&&size_t(b.id)<slot.size()&&b.hold>=0&&b.hold<=2&&b.load>=0&&b.load<=2&&b.gap>=0;
            if(valid&&reading){
                valid=slot[b.id]==-1;
                slot[b.id]=index;
            }
            for(int k=0;k<3;k++){
                a(b.pose.joints[k],b.angle[k],b.velocity[k],b.set[k]);
                valid&=b.pose.joints[k]!=0&&simd_length_squared(b.angle[k])<36.f&&
                       simd_length_squared(b.velocity[k])<1.e4f&&simd_length_squared(b.set[k])<36.f;
            }
            ++index;
        });
        if(reading)++revision;
        return valid;
    }

    // Drive a contact to the available gap between a moving face and
    // the soil. Work from the root out so each link keeps its own length.
    // Only motion past the elastic limit contributes a permanent crease.
    void press(const Bed& bed,const Stem& s,int id,V2 direction,float gap,
               float strength,float severity,float duration,uint64_t owner=0){
        if(strength<=.001f)return;
        GrassBend& b=touch(id);
        if(deform(b,bed,s,direction,gap,strength,severity,duration,owner))++revision;
    }
    static bool deform(GrassBend& b,const Bed& bed,const Stem& s,V2 direction,float gap,
                       float strength,float severity,float duration,uint64_t owner){
        if(!owner&&(b.pin||(b.hold>0&&b.load>strength)))return false;
        if(b.pin&&b.load>strength)return false;
        if(b.pin&&b.load>=strength-.001f&&b.gap<=gap+.0001f)return false;
        V2 az=grassUnit(direction,grassUnit(s.shape.xy));
        V3 root=s.base.xyz+Y*bed.supports[s.cell].x,prev=root;
        float width=simd_length(s.shape.zw);
        float thickness=std::clamp(width*.027f,.000105f,.00049f);
        float flexible=.004f+.033f*s.base.w;
        float bendLimit=.014f;
        float demand=saturate(strength);
        float reach=0;
        for(int k=0;k<3;k++)reach+=simd_length(s.segment(k));
        float ceiling=std::clamp(gap/std::max(.001f,reach),-.55f,.95f);
        bool altered=false;
        for(int k=0;k<3;k++){
            V3 stem=s.segment(k);
            float length=simd_length(stem);
            V2 rest=grassTilt(stem);
            V2 push=grassUnit(az+grassUnit(stem.xz,az)*(.17f+.055f*k),az);
            V2 next=prev.xz+push*length;
            int cell=bed.at(next);
            float soil=cell<0?root.y+.008f:bed.sample(cell,next);
            // Where terrain rises, the available bending plane climbs
            // with it. At the first link clear the buried root collar.
            float floor=std::clamp((soil+.004f-prev.y)/std::max(.001f,length),-.65f,.88f);
            float rise=std::max(ceiling,floor);
            V2 forced=push*acosf(rise)-rest;
            V2 target=blend(b.set[k],forced,demand);
            float change=simd_length(target-b.angle[k]);
            float strain=.5f*thickness*simd_length(target-b.set[k])/flexible;
            float flow=saturate((strain-bendLimit)/.023f)*saturate(severity);
            if(change>.00004f&&flow>0){
                // The basal crease bears the largest moment. A subsequent
                // footfall works against the set left by earlier impacts.
                float plastic=(.91f-.114f*k)*flow*saturate(change);
                b.set[k]=blend(b.set[k],target,plastic);
            }
            b.angle[k]=target;
            b.velocity[k]={};
            V3 axis=grassDirection(rest+target);
            uint32_t code=GrassPose::encode(axis);
            altered|=code!=b.pose.joints[k];
            b.pose.joints[k]=code;
            prev+=axis*length;
        }
        b.hold=duration;
        b.gap=gap;
        b.pin=owner;
        b.load=demand;
        b.quiet=false;
        return altered;
    }
    template<class Present>
    void release(Present stillHere){
        for(auto& b:records)if(b.pin&&!stillHere(b.pin)){
            b.pin=0;
            b.hold=0;
            b.load=0;
            b.quiet=false;
        }
    }
    void relax(const std::vector<Stem>& stems,float clock,float dt){
        for(size_t index=0;index<records.size();){
            GrassBend& b=records[index];
            if(b.pin||b.quiet){++index;continue;}
            if(b.hold>0){
                b.hold=std::max(0.f,b.hold-dt);
                ++index;
                continue;
            }
            b.load=0;
            const auto& s=stems[b.id];
            float span=std::max(.035f,s.base.w);
            float freq=std::clamp((.51f+17.f*simd_length(s.shape.zw))/span,1.2f,9.8f);
            bool still=true,permanent=false,changed=false;
            for(int k=0;k<3;k++){
                V2 delta=b.angle[k]-b.set[k];
                float w=freq*(1.f+.106f*k);
                b.velocity[k]=(b.velocity[k]-delta*(dt*w*w))/(1.f+dt*1.68f*w+sq(dt*w));
                b.angle[k]+=b.velocity[k]*dt;
                still&=simd_length_squared(delta)<1.e-6f&&simd_length_squared(b.velocity[k])<.00005f;
                permanent|=simd_length_squared(b.set[k])>1.e-5f;
                V2 rest=grassTilt(s.segment(k));
                float free=saturate(1.f-1.28f*simd_length(b.angle[k]));
                if(free>0&&simd_length_squared(b.set[k])<1.e-5f){
                    V3 wind=s.knot(k+1,clock,0)-s.knot(k,clock,0);
                    rest=blend(rest,grassTilt(wind),free);
                }
                uint32_t code=GrassPose::encode(grassDirection(rest+b.angle[k]));
                changed|=code!=b.pose.joints[k];
                b.pose.joints[k]=code;
            }
            if(still&&!permanent){erase(b.id);continue;}
            b.quiet=still;
            if(changed)++revision;
            ++index;
        }
    }
};

}
