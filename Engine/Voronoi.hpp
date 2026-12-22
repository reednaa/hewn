#pragma once
#include "Math.hpp"

namespace sw::voronoi {

// The product of a planar site set and a line of sites is a 3D Voronoi
// diagram. Its axial faces follow the grain of a branch or a mineral seam.
// The hash varies the stagger between rows. Binary fractions make common
// corners identical even if built from the opposite side of a tile.
inline float stagger(int row){
    float d=(7+int(hash32(uint32_t(row)^0x33494dfu)%9))*(1.f/64);
    return (row&1)?d:-d;
}
inline int stepX(int row,int axis,int sign){
    return axis==0?sign:axis==3?((row&1)?1:-1):0;
}
inline int stepZ(int axis,int sign){return axis>=2?sign:0;}
inline V3 site(V3 base){
    return base+V3{.5f+stagger(int(base.z)),.5f,.5f};
}
inline V3 adjacent(V3 base,int axis,int sign){
    return base+V3{float(stepX(int(base.z),axis,sign)),float(axis==1?sign:0),float(stepZ(axis,sign))};
}
// Each row has unit horizontal spacing. The nearest site in a row is
// analytic and a row two or more steps away can never be closer.
inline V3 address(V3 p){
    int k=int(floorf(p.z));
    int bestX=0,bestZ=0;
    float best=INFINITY;
    for(int j=k-1;j<=k+1;++j){
        float x=p.x-stagger(j);
        int i=int(floorf(x));
        float d=sq(p.z-(j+.5f))+sq(x-(i+.5f));
        if(d<best){best=d;bestX=i;bestZ=j;}
    }
    return V3{float(bestX),floorf(p.y),float(bestZ)};
}

// Each transverse polygon has six edges. The next row offers two
// neighbours. Their bisectors meet at the displaced corner between them.
// All offsets below are relative to the integer address, in pitch units.
struct Footprint {
    V2 rim[6];                 // clockwise in XZ, upward in 3D
    V2 center;
    int side;
    explicit Footprint(int k){
        float d=stagger(k);
        side=d>0?1:-1;
        center={.5f+d,.5f};
        for(int s:{-1,1}){
            float delta=d-stagger(k+s);
            float h=.5f*fabsf(delta)*(1-fabsf(delta));
            float z=s>0?1-h:h;
            rim[s>0?1:0]={d,z};
            rim[s>0?3:4]={1+d,z};
            rim[s>0?2:5]={center.x+side*.5f-delta,s>0?1+h:-h};
        }
    }
    int edge(int axis,int sign)const{
        if(axis==0)return sign<0?0:3;
        bool left=(side>0)==(axis==2);
        return sign>0?(left?1:2):(left?5:4);
    }
    // The cross section has unit area. For a varying stagger its first
    // moment can differ slightly from the site itself.
    V2 centroid()const{
        V2 sum{};
        for(int i=0;i<6;i++){
            V2 a=rim[i],b=rim[(i+1)%6];
            sum+=(a+b)*(a.y*b.x-a.x*b.y);
        }
        return sum/6.f;
    }
    template<class P>
    void panel(P& out,V3 base,int axis,int sign)const{
        if(axis==1){
            if(sign>0)base.y+=1;
            for(int j=0;j<6;j++)out.push(base+up(rim[sign>0?j:5-j],0));
        }else{
            int i=edge(axis,sign);
            auto a=base+up(rim[i],0),b=base+up(rim[(i+1)%6],0);
            out.push(a);out.push(b);out.push(b+Y);out.push(a+Y);
        }
    }
    template<class P>void clip(P& p,V3 base)const{
        for(int k=0;k<6&&p.count>=3;k++){
            V2 a=rim[k],b=rim[(k+1)%6],d=b-a;
            V3 n{-d.y,0,d.x};
            p.trim(n,simd_dot(n,base+up(a,0)));
        }
    }
};

inline V3 normal(V3 base,int axis,int sign){
    return unit(site(adjacent(base,axis,sign))-site(base));
}
// Signed perpendicular clearance to the most violated bisector.
inline float outside(V3 base,V3 q){
    V3 d=q-site(base);
    float worst=fabsf(d.y)-.5f;
    for(int axis:{0,2,3})for(int sign:{-1,1}){
        V3 v=site(adjacent(base,axis,sign))-site(base);
        worst=std::max(worst,simd_dot(d-v*.5f,unit(v)));
    }
    return worst;
}
inline constexpr V3 margin{.235f,0,.126f};

// Partition a convex patch lying inside one Cartesian search bin by actual
// bisector faces. A patch on a pre-existing fracture belongs to the material
// behind its winding. This makes subsequent cuts preserve the original skin.
template<class P,class Visit>
inline void partition(const P& p,int x,int y,int z,V3 outward,Visit&& visit){
    V3 lo=p.p[0],hi=lo;
    for(int j=1;j<p.count;j++){lo=simd_min(lo,p.p[j]);hi=simd_max(hi,p.p[j]);}
    for(int k=z-1;k<=z+1;k++){
        if(hi.z<k-margin.z||lo.z>k+1+margin.z)continue;
        Footprint f(k);
        float shift=f.rim[0].x;
        int left=x-(shift>0),right=left+1;
        for(int i=left;i<=right;i++){
            if(hi.x<i+shift-.001f||lo.x>i+1+shift+.001f)continue;
            V3 base{float(i),float(y),float(k)};
            P q=p;
            for(int e=0;e<6&&q.count>=3;e++){
                V2 a=f.rim[e],b=f.rim[(e+1)%6],d=b-a;
                V3 n{-d.y,0,d.x},anchor=base+up(a,0);
                float land=simd_dot(n,anchor);
                float low=INFINITY,high=-INFINITY;
                for(int v=0;v<q.count;v++){
                    float delta=simd_dot(q.p[v]-anchor,n);
                    low=std::min(low,delta);high=std::max(high,delta);
                }
                // Reconstruct the side of a previous face after converting
                // through a world transform and packed float coordinates.
                float eps=.00058f*simd_length(n);
                if(low>=-eps&&high<=eps){
                    if(simd_dot(outward,n)<0)q.count=0;
                }else if(high>0)q.trim(n,land);
            }
            if(q.count>=3)visit(i,y,k,q);
        }
    }
}
}
