#include <metal_stdlib>
using namespace metal;
#pragma clang fp contract(off)

struct Cap {
    float2 p[12];
    int other[12];
    uint count;
};
struct Line {float2 p;int other;};
inline float dot2(float2 a,float2 b){
    float2 q=a*b;
    return q.x+q.y;
}
kernel void bedCaps(device const float2 *sites [[buffer(0)]],
                    device Cap *caps [[buffer(1)]],
                    constant float4& limits [[buffer(2)]],
                    constant int2& size [[buffer(3)]],
                    constant float& span [[buffer(4)]],
                    uint id [[thread_position_in_grid]]){
    int i=int(id)%size.x,j=int(id)/size.x;
    float2 site=sites[id];
    float2 lo=max(limits.xy-site,-span),hi=min(limits.zw-site,span);
    thread Line poly[12],next[12];
    poly[0]={lo,-1};
    poly[1]={float2(lo.x,hi.y),-1};
    poly[2]={hi,-1};
    poly[3]={float2(hi.x,lo.y),-1};
    int count=4;
    caps[id].count=0;
    // Nearest ring first, in the order of Layout::make. The order decides the
    // rounding of a corner, so both sides must visit the sites alike.
    for(int ring=1;ring<=3;ring++)for(int y=max(0,j-ring);y<=min(j+ring,size.y-1);y++){
        for(int x=i-ring;x<=i+ring;x+=abs(y-j)==ring?1:2*ring){
            if(x<0||x>=size.x)continue;
            int neighbor=x+y*size.x;
            float2 v=sites[neighbor]-site;
            float limit=.5f*dot2(v,v);
            // Most planes do not reach a polygon after the first cuts.
            bool inside=true;
            for(int k=0;k<count;k++){
                if(dot2(poly[k].p,v)>limit){inside=false;break;}
            }
            if(inside)continue;
            float2 a=poly[count-1].p;
            float da=dot2(a,v)-limit;
            int n=0;
            for(int k=0;k<count;k++){
                Line b=poly[k];
                float db=dot2(b.p,v)-limit;
                if((da<=0)!=(db<=0)){
                    if(n==12)return;
                    float d=da-db;
                    // Refine the Metal quotient with its fused residual.
                    // The CPU clipper rounds the division once, then uses
                    // a fused interpolation. Keep dot products unfused.
                    float q=da/d;
                    q=fma(fma(-q,d,da),1.f/d,q);
                    next[n++]={fma(b.p-a,float2(q),a),da<=0?b.other:neighbor};
                }
                if(db<=0){
                    if(n==12)return;
                    next[n++]=b;
                }
                da=db;
                a=b.p;
            }
            if(n<3)return;
            count=n;
            for(int k=0;k<count;k++)poly[k]=next[k];
        }
    }
    for(int k=0;k<count;k++){
        caps[id].p[k]=poly[k].p+site;
        caps[id].other[k]=poly[k].other;
    }
    caps[id].count=count;
}
