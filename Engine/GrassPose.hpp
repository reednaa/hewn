#pragma once
#include "Math.hpp"

namespace sw {

// A blade retains all three material segments. Contact changes their
// directions, never the rest lengths, root identity or surviving fraction.
// The same packed directions feed the CPU cutter and both Metal passes.
struct GrassPose {
    float retained=1;
    uint32_t joints[3]{};
    bool bent()const{return joints[0]!=0;}
    static uint32_t encode(V3 n){
        float denom=fabsf(n.x)+fabsf(n.y)+fabsf(n.z);
        if(denom<1.e-9f)return 0x80008000u;
        V2 p=n.xz/denom;
        if(n.y<0)p=V2{copysignf(1-fabsf(p.y),p.x),copysignf(1-fabsf(p.x),p.y)};
        auto pack=[](float v){
            return uint32_t(std::clamp(int(32768.5f+32767.f*v),1,65535));
        };
        return pack(p.x)|(pack(p.y)<<16);
    }
    static V3 decode(uint32_t q){
        V2 p=(V2{float(q&65535u),float(q>>16)}-32768.f)/32767.f;
        float y=1.f-fabsf(p.x)-fabsf(p.y);
        if(y<0)p=V2{copysignf(1.f-fabsf(p.y),p.x),copysignf(1.f-fabsf(p.x),p.y)};
        return unit(up(p,y));
    }
};
static_assert(sizeof(GrassPose)==16);

// Dimensions and wind are growth data. Positions along the geometry are
// parameterized by the amount of the original blade, including cut edges.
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
    V3 segment(int k)const{
        return up(shape.xy*(.21f+.79f*(2*k+1)/3.f),base.w)/3.f;
    }
    // The material line is a 1D Voronoi diagram. Sites vary within
    // their stratum and reflect across the centre of the blade. Generate
    // just the two sites bounding a cut, even for a long undisturbed stem.
    int cells()const{
        float arc=simd_length(segment(0))+simd_length(segment(1))+simd_length(segment(2));
        return 2*std::max(1,int(ceilf(arc/.005f)));
    }
    uint32_t seed()const{
        return uint32_t(cell)^uint32_t(int(base.x*4096.f))*0xc57d667bu
                     ^uint32_t(int(base.z*4096.f))*0x5716b453u;
    }
    float site(int i,int n)const{
        int j=std::min(i,n-1-i);
        float delta=((hash32(seed()+uint32_t(j)*0x496f5477u)>>16)*(1.f/65536)-.5f)*.48f;
        float t=(j+.5f+delta)/n;
        return i==j?t:1.f-t;
    }
    float interfaceAt(float depth)const{
        int n=cells(),k=std::clamp(int(depth*n),0,n-1);
        int i=depth<site(k,n)?k:k+1;
        if(!i||i==n)return float(i>0);
        return .5f*(site(i-1,n)+site(i,n));
    }
    // The same interface keeps its strength on a loose cutting.
    float shearWork(float at)const{
        int i=int(lroundf(at*cells()));
        float strength=.75f+.5f*random2(i,19,seed());
        return .086f*simd_length(shape.zw)*(1-at)*strength;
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

struct GrassRibbon {
    V3 p[4],edge[4];
    GrassRibbon(const Stem& s,GrassPose pose,float clock,float offset=0){
        p[0]=s.base.xyz+Y*offset;
        V2 side=s.shape.zw;
        edge[0]=up(side,0);
        if(!pose.bent()){
            V2 breeze=V2{1.f,.43f}*(s.bend*(sinf(s.phase+1.42f*clock)+.44f*sinf(.67f*s.phase+2.31f*clock)));
            for(int k=1;k<=3;k++){
                float t=k/3.f;
                p[k]=p[0]+up(s.shape.xy*(.21f*t+.79f*t*t)+breeze*(t*t),t*s.base.w);
                edge[k]=edge[0]*(1.f-t);
            }
        }else{
            float width=simd_length(side);
            for(int k=0;k<3;k++){
                V3 axis=GrassPose::decode(pose.joints[k]);
                p[k+1]=p[k]+axis*simd_length(s.segment(k));
                V2 next{axis.z,-axis.x};
                if(simd_length_squared(next)>.00001f){
                    float span=simd_dot(side,next)<0?-width:width;
                    side=simd_normalize(next)*span;
                }
                edge[k+1]=up(side*(1.f-(k+1)/3.f),0);
            }
        }
    }
    V3 at(float t)const{
        int i=std::min(2,int(t*3));
        return blend(p[i],p[i+1],t*3-i);
    }
    V3 width(float t)const{
        int i=std::min(2,int(t*3));
        return blend(edge[i],edge[i+1],t*3-i);
    }
};

// A break keeps the source curve at the instant of severance. Motion then
// changes only the frame of that interval. A later gust at the rooted stump
// cannot move the severed tip or straighten its creases.
struct Cutting {
    int source;
    float lo,hi;
    V3 p,velocity,axis;
    float spin,age;
    GrassPose pose{};
    float time=0;
    V3 transverse=X;
    template<class Archive>
    bool archive(Archive& a){
        a(pose.joints[0],pose.joints[1],pose.joints[2],time,transverse);
        pose.retained=hi;
        return time>=0&&simd_length_squared(transverse)<1.01f&&
               (pose.bent()==bool(pose.joints[1])&&pose.bent()==bool(pose.joints[2]));
    }
};

}

namespace sw {

inline V3 grassAcross(V3 axis,V3 candidate){
    V3 transverse=candidate-axis*simd_dot(axis,candidate);
    if(simd_length_squared(transverse)<1.e-12f)
        transverse=cross(axis,fabsf(axis.y)<.91f?Y:Z);
    return unit(transverse);
}

struct ClippedRibbon {
    V3 p[4],edge[4];
    float t[4];
    int count=0;
    ClippedRibbon(const Stem& s,const Cutting& cut){
        GrassRibbon original(s,cut.pose,cut.time);
        V3 a=original.at(cut.lo),b=original.at(cut.hi);
        V3 y=unit(b-a),x=grassAcross(y,original.width(cut.lo)),z=cross(x,y);
        V3 side=grassAcross(cut.axis,cut.transverse),normal=cross(side,cut.axis);
        auto spin=[&](V3 v){return side*simd_dot(v,x)+cut.axis*simd_dot(v,y)+normal*simd_dot(v,z);};
        auto append=[&](float u){
            p[count]=cut.p+spin(original.at(u)-.5f*(a+b));
            edge[count]=spin(original.width(u));t[count++]=u;
        };
        append(cut.lo);
        for(float k:{1.f/3,2.f/3})if(k>cut.lo&&k<cut.hi)append(k);
        append(cut.hi);
    }
    // A second cut changes the chord used as the local frame. Rebuild it
    // from the current world-space endpoints and the original transverse
    // direction so that both sides meet at the same bent seam.
    Cutting interval(Cutting c,float lo,float hi)const{
        auto sample=[&](const V3* q,float u){
            int k=1;
            while(k+1<count&&t[k]<u)++k;
            return blend(q[k-1],q[k],saturate((u-t[k-1])/(t[k]-t[k-1])));
        };
        V3 a=sample(p,lo),b=sample(p,hi);
        c.lo=lo;c.hi=c.pose.retained=hi;
        c.p=.5f*(a+b);
        c.axis=unit(b-a);
        c.transverse=grassAcross(c.axis,sample(edge,lo));
        return c;
    }
};

}
