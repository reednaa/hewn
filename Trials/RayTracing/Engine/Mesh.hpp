#pragma once
#include "Math.hpp"
namespace sw {
enum Material : uint8_t {Earth, Stone, Timber, Leaf, Grass, Petal, Plaster, Metal, Water, Snow, Lamp, Highland, Bloom, Foliage, Wheel, Fallen, Falls, Steel, Handle, Loose};
struct Vertex {
    float x,y,z;
    uint32_t albedo, normal, attrs;
    Vertex(V3 p,V3 n,C c,uint32_t mat):
        x(p.x),y(p.y),z(p.z),albedo(c),
        normal(pack(n.x) | (pack(n.y)<<8) | (pack(n.z)<<16)),attrs(mat){}
    static uint32_t pack(float n){return uint32_t(127.5f+127.f*n);}
};
static_assert(sizeof(Vertex)==24);
inline V3 radial(float angle){return {cosf(angle),0,sinf(angle)};}
inline uint32_t wind(Material m,float weight){return uint32_t(m)|(uint32_t(255.f*saturate(weight))<<8);}
struct Mesh {
    std::vector<Vertex> v;
    void tri(V3 a,V3 b,V3 c,C tint,uint32_t m, V3 n){
        v.emplace_back(a,n,tint,m);v.emplace_back(b,n,tint,m);v.emplace_back(c,n,tint,m);
    }
    void tri(V3 a,V3 b,V3 c,C tint,uint32_t m){
        tri(a,b,c,tint,m,face(a,b,c));
    }
    void quad(V3 a,V3 b,V3 c,V3 d,C tint,uint32_t m){
        tri(a,b,c,tint,m); tri(a,c,d,tint,m);
    }
    void rod(V3 a,V3 b,float r1,float r2,int sides,C color,uint32_t m,float angle=0) {
        V3 axis=unit(b-a);
        V3 x=unit(cross(axis,fabsf(axis.y)<.93f?Y:Z));
        V3 z=cross(x,axis);
        auto dir=[&](int i){float t=angle+tau*i/sides;return x*cosf(t)+z*sinf(t);};
        V3 l=dir(0);
        for(int i=1;i<=sides;i++){
            V3 r=dir(i);
            tri(a+r1*l,b+r2*l,a+r1*r,color,m);
            if(r2>0){
                tri(a+r1*r,b+r2*l,b+r2*r,color,m);
                tri(b,b+r2*r,b+r2*l,color,m);
            }
            l=r;
        }
    }
    void box(V3 center,V3 x,V3 y,V3 z,C color,uint32_t m){
        for(int s:{-1,1}){
            V3 a=x*float(s),b=y*float(s),c=z*float(s);
            quad(center+a-b-c,center+a+b-c,center+a+b+c,center+a-b+c,color,m);
            quad(center+b-c-a,center+b+c-a,center+b+c+a,center+b-c+a,color,m);
            quad(center+c-a-b,center+c+a-b,center+c+a+b,center+c-a+b,color,m);
        }
    }
    void block(V3 center,V3 r,C tint,uint32_t m){
        box(center,X*r.x,Y*r.y,Z*r.z,tint,m);
    }
    void stone(RNG& r,V3 base,V3 radius,C color, int sides=7,float skew=.12f,uint32_t mat=Stone) {
        V3 mid[16],cap[16],foot[16];
        float angle=r.f()*tau;
        V3 shift=radial(r.f()*tau)*skew;
        for(int i=0;i<sides;i++){
            V3 v=radial(angle+(i+r.range(-.19f,.19f))*tau/sides)*r.range(.85f,1.15f);
            foot[i]=base+(v*r.range(.72f,.97f)-Y*.91f-shift)*radius;
            mid[i]=base+(v+Y*r.range(-.1f,.46f))*radius;
            cap[i]=base+(v*r.range(.42f,.8f)+Y*r.range(.65f,.98f)+shift)*radius;
        }
        V3 peak=base+(Y+shift)*radius;
        for(int i=0;i<sides;i++){
            int j=(i+1)%sides;
            C c=shade(color,r.range(.94f,1.04f));
            tri(peak,cap[j],cap[i],color,mat);
            quad(mid[i],cap[i],cap[j],mid[j],c,mat);
            quad(foot[i],mid[i],mid[j],foot[j],c,mat);
            tri(base-Y*radius.y,foot[i],foot[j],c,mat);
        }
    }
    // A sparse outer layer of irregular leaves breaks the edges of a denser crown.
    void sprig(V3 p,V3 dx,V3 dz,V3 n,C color,uint32_t m){
        tri(p-dx,p+dz,p+dx,color,m,n);
        tri(p+dx,p-dz,p-dx,color,m,n);
    }
};
}
