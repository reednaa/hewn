#pragma once
#include "Buildings.hpp"
#include "Plants.hpp"
#include "Backdrop.hpp"
#include "Understory.hpp"
#include "Landscape.hpp"
#include "Mill.hpp"
#include "Tarn.hpp"
#include "ToolMesh.hpp"
#include "MowerMesh.hpp"
#include "Headland.hpp"

namespace sw {
struct World : Landscape {
    Mesh land,props;
    Bed bed;
    Shovel tool;
    Meadow meadow;
    bool clearing(V2 p)const{
        return !study&&fabsf(p.x+2.14f)<1.39f&&fabsf(p.y-7.45f)<3.574f;
    }
    struct Support {V2 p; float radius;};
    std::vector<Support> trunks;
    void solid(V2 p,float radius,float collision){
        if(collision>0)trunks.push_back({p,collision});
        if(p.x<bed.x0-radius||p.y<bed.z0-radius||p.x>bed.x1+radius||p.y>bed.z1+radius)return;
        bed.nearby(p,radius,[&](int,Column& c){
            if(simd_distance(c.site,p)<radius)c.fixed=true;
        });
    }
    void anchor(size_t start,V2 p){
        int id=bed.at(p);
        if(id<0)return;
        static_assert(Bed::count<65536);
        float dy=bed.sample(id,p)-height(p.x,p.y);
        for(size_t k=start;k<props.v.size();k++){
            props.v[k].attrs|=uint32_t(id+1)<<16;
            props.v[k].y+=dy;
        }
    }
    V2 constrain(V2 p,V2 previous)const{
        for(const auto& obj:trunks){
            V2 d=p-obj.p;
            float radius=.206f+obj.radius;
            if(simd_length_squared(d)<radius*radius)
                p=obj.p+(simd_length_squared(d)<1.e-8f?V2{1,0}:simd_normalize(d))*radius;
        }
        p.x=std::clamp(p.x,-18.f,18.f);
        p.y=std::clamp(p.y,-1.7f,22.f);
        if(ground(p.x,p.y)>ground(previous.x,previous.y)+.435f)return previous;
        return p;
    }
    Mesh moving;
    void step(Eye eye,double dt){
        tool.advance(bed,eye,dt);
        meadow.advance(bed,eye,dt);
        moving.v.clear();
        toolMesh(moving,tool);
        mowerMesh(moving,meadow.mower);
        clippingsMesh(moving,meadow);
    }
    BedStyle style=BedStyle::Voronoi;
    float ground(float x,float z)const{
        V2 p{x,z};
        int k=bed.at(p);
        return k<0?height(x,z):bed.sample(k,p);
    }
    std::array<V3,6> lights{};
    V3 sun=unit(V3{-.65f,.89f,-.49f});
    Eye grassCamera(float f)const{
        float z=11.14f-5.47f*f,x=-2.12f;
        return Eye{{x,height(x,z)+1.58f,z},0,-.842f};
    }
    Eye camera(float t)const{
        float z=14.f-t*12;
        float x=path(z);
        Eye e{{x,height(x,z)+1.58f,z}};
        if(scene==1)e.lookAt({.16f,2.14f,-5.4f});
        else if(scene==2)e.lookAt({.3f,4.1f,-18});
        else e.lookAt({-.6f,2.15f,-15});
        return e;
    }
    void build(){
        float s=.25f;
        for(int j=-200;j<120;j++)for(int i=-160;i<160;i++){
            float x=i*s,z=j*s;
            if(Layout::inside(V2{x,z}))continue;
            V3 a{x,height(x,z),z},b{x,height(x,z+s),z+s},c{x+s,height(x+s,z+s),z+s},d{x+s,height(x+s,z),z};
            land.quad(a,b,c,d,tint(x,z,(a.y+b.y+c.y+d.y)*.25f),Earth);
        }
        bed.create(*this,style);
        skyline(props,scene);
        if(scene==1){
            sun=unit(V3{-.344f,.85f,.37f});
            millGlen(*this);
        }else if(scene==2){
            sun=unit(V3{.74f,.539f,-.431f});
            tarn(*this);
        }else coast();
        garden(*this);
        stones(*this);
    }
    void coast(){
        RNG r{8743};
        V3 p{-7,height(-7,-28)-.12f,-28};
        if(study){
        lighthouse(props,p);
        cottage(props,p+V3{3.05f,-.72f,.41f},.19f,.872f);
        cottage(props,p+V3{5.42f,-1.79f,1.28f},-.24f,.62f,0xce5b2f);
        }
        if(!study){
            if(island==1)seaArch(props);
            else if(island==2)windTree(props,p);
            littoral(*this);
        }
        C chalk=0xe6d5af;
        for(int i=0;i<126;i++){
            float a=r.f()*tau;
            float d=r.range(.79f,1.27f);
            float x=-7+cosf(a)*10*d,z=-28+sinf(a)*6*d;
            float h=height(x,z);
            float s=r.range(.56f,2.55f);
            V3 b={x,h-.6f*s,z};
            props.stone(r,b,V3{s,1.08f*s,.92f*s},shade(chalk,r.range(.72f,1.09f)));
            if(h>.22f&&r.chance(.46))crown(props,r,b+Y*(s*1.075f),V3{1,.44f,1}*s*.74f,0x688e3f,4);
        }
        for(int i=0;i<15;i++){
            float x=r.range(-15,-9),z=r.range(-31,-26);
            if(height(x,z)>.51f)pine(props,r,V3{x,height(x,z),z},r.range(1.77,4.28),0x366747,0);
        }
        r.seed=109383;
        for(int i=0;i<100;i++){
            float x=r.range(8,19),z=r.range(-14,1);
            float h=height(x,z);
            if(h<-.64f)continue;
            float s=r.range(.39f,2.9f);
            props.stone(r,{x,h-s*.21f,z},V3{s,s*1.81f,.92f*s},shade(chalk,r.range(.73f,1.08f)));
            if(h>1.2f&&r.chance(.58f))pine(props,r,V3{x,h+s*1.09f,z},r.range(2.3f,4.8f),0x42754d,0);
        }
        r.seed=932175;
        for(int i=0;i<152;i++){
            float z=r.range(1.8,27),x=r.range(-25,25);
            float off=fabsf(x-path(z));
            if(off<5.7f||height(x,z)<1.f)continue;
            float h=r.range(3.3f,8.5f);
            V3 p{x,height(x,z)-.1f,z};
            int detail=off<9&&z<18?1:0;
            solid(p.xz,h*.063f,h*.038f);
            pine(props,r,p,h,mixColor(0x24634e,0x8ea33f,r.f()*.74f),detail);
        }
        for(V2 q: {V2{-5.14f,10.04f}, V2{1.17f,11.22f},V2{4.79f,5.21f},
                   V2{-8.54f,4.58f},V2{-3.6f,17.33f},V2{2.7f,16.65f}}){
            solid(q,.41f,.254f);
            pine(props,r,up(q,height(q.x,q.y)),r.range(5.44f,7.83f),0x36774a,2);
        }
    }
};
}
