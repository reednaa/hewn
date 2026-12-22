#pragma once
#include "Plants.hpp"

namespace sw {
template<class W>
inline void tuft(W& world,RNG& r,V3 p,float size,C hue,int count){
    Mesh& g=world.props;
    for(int j=0;j<count;j++){
        V3 n=radial(tau*r.f());
        float h=size*r.range(.5f,1.35f);
        V3 base=p+n*h*.17f-Y*.033f;
        V3 top=base+(Y+n*r.range(.13f,.78f))*h;
        V3 w=cross(Y,n)*h*r.range(.047f,.155f);
        V3 normal=unit(n*.5f+Y);
        C bottom=shade(hue,r.range(.56f,.86f)), tip=shade(hue,r.range(.93f,1.31f));
        if(world.meadow.plant(world.bed,base.xz,top.xz-base.xz,w.xz*.566f,h,mixColor(bottom,tip,.69f)))continue;
        g.v.emplace_back(base+w,normal,bottom,Grass);
        g.v.emplace_back(base-w,normal,bottom,Grass);
        g.v.emplace_back(top,normal,tip,wind(Grass,h*2));
    }
}
inline void rosette(Mesh& g,RNG& r,V3 p,float size,C hue,int count=10){
    float a=r.f()*tau;
    for(int j=0;j<count;j++){
        V3 n=radial(a+2.4f*j);
        float h=size*r.range(.57f,1.16f);
        V3 base=p-Y*.032f;
        V3 tip=base+Y*h*r.range(.25f,1.32f)+n*h;
        V3 w=cross(Y,n)*h*r.range(.136f,.276f);
        V3 ridge=blend(base,tip,.55f)+Y*h*.22f;
        V3 l=ridge+w-Y*h*.07f,b=ridge-w-Y*h*.07f;
        C c=shade(hue,r.range(.79f,1.21f));
        V3 normal=unit(Y-n*.3f);
        g.tri(base,b,ridge,c,Grass,normal);
        g.tri(ridge,b,tip,c,Grass,normal);
        g.tri(base,ridge,l,shade(c,.79f),Grass,normal);
        g.tri(l,ridge,tip,shade(c,.88f),Grass,normal);
    }
}
inline void wildflower(Mesh& g,RNG& r,V3 p,float h,C hue,int form){
    V3 n=radial(r.f()*tau);
    V3 end=p+(Y+n*.258f)*h;
    V3 side=cross(n,Y);
    auto w=wind(Petal,h*1.35f);
    g.v.emplace_back(p-Y*.034f+side*.01f,Y,0x425338,Grass);
    g.v.emplace_back(p-Y*.034f-side*.01f,Y,0x425338,Grass);
    g.v.emplace_back(end,Y,0xaab532,wind(Grass,h*1.35f));
    g.v.emplace_back(p-Y*.034f+n*.011f,Y,0x425338,Grass);
    g.v.emplace_back(p-Y*.034f-n*.011f,Y,0x425338,Grass);
    g.v.emplace_back(end,Y,0xaab532,wind(Grass,h*1.35f));
    if(form==1){
        for(int i=0;i<7;i++){
            float f=i/7.f;
            V3 b=blend(p,end,.63f+.37f*f);
            V3 q=radial(i*2.4f);
            float size=h*(.114f-.057f*f);
            C c=mixColor(hue,0xffecd0,f*.55f);
            g.sprig(b+q*size*.23f,q*size,Y*size*1.126f,unit(q+Y),c,w);
        }
    }else{
        V3 up=unit(Y+n*.72f);
        float s=h*(form==2?.26f:.23f);
        V3 b=cross(side,up);
        C mid=form==2?0x532630:0xffb71f;
        g.sprig(end+up*.12f*s,side*s*.43f,b*s*.43f,up,mid,w);
        int k=form==2?5:7;
        for(int i=0;i<k;i++){
            float t=tau*i/k;
            V3 v=(cosf(t)*b+sinf(t)*side)*s;
            V3 dx=cross(v,up)*(form==2?.67f:.42f);
            V3 peak=end+v+up*s*r.range(.04f,.47f);
            g.tri(end,peak+dx,peak-dx,shade(hue,r.range(.88f,1.12f)),w,unit(up-v*2.f));
        }
    }
}
inline void scrub(Mesh& g,RNG& r,V3 p,float size,C hue,int quality){
    for(int i=0;i<(quality?7:3);i++){
        V3 dir=radial(i*2.4f);
        V3 b=p+dir*size*r.range(.2f,.82f)+Y*size*r.range(.17f,.63f);
        float s=r.range(.42f,.87f)*size;
        crown(g,r,b,V3{s,.85f*s,s},shade(hue,r.range(.82f,1.23f)),quality?22:4,5);
    }
}
template<class W>
void garden(W& w){
    Mesh& g=w.props;
    RNG r{0x73c65f};
    int scene=w.scene;
    constexpr C wild[3][5]={{0xffeaab,0xfdb123,0xf55937,0xab85f5,0xfff2cc},
                            {0xffaa29,0xffca38,0xcd5125,0xf78c1c,0xffe0b1},
                            {0xd5a2f4,0xffcc43,0xf16375,0x9292ff,0xf8eee7}};
    for(int i=0;i<43200;i++){
        float x=r.range(-11,11),z=r.range(-1,22);
        float edge=fabsf(x-w.path(z));
        float growth=smooth(.65f,1.42f,edge+.72f*(noise(x*1.7f,z*1.8f)-.5f));
        if(!r.chance(growth))continue;
        float h=w.height(x,z);
        if(h<.37f)continue;
        float field=fbm(.4f*x,.57f*z);
        float patch=noise(1.45f*x,1.53f*z);
        float scale=smooth(.37f,1.12f,h+patch*.4f)*growth;
        float amount=scale*(field*.67f+patch*.5f);
        V3 p{x,h-.019f,z};
        C cool=scene==0?0x397453:scene==1?0x6f6326:0x216959;
        C warm=scene==0?0xd4db52:scene==1?0xe6ae3f:0xbfd560;
        C hue=mixColor(cool,warm,field*.52f+patch*.4f+r.range(-.24f,.24f));
        if(amount>.27f&&r.chance(.82f)){
            float length=r.range(.094f,.364f)*amount+.07f;
            size_t start=g.v.size();
            tuft(w,r,p,length,hue,r.pick(3)+3);
            if(r.chance(.034f))rosette(g,r,p,r.range(.118f,.28f),mixColor(0x296645,hue,.57f),7);
            w.anchor(start,p.xz);
        }
    }
    if(!w.study){
        RNG seeds{8243};
        for(int k=0;k<2180;k++){
            float x=seeds.range(-3.66f,-.71f),z=seeds.range(4.18f,10.75f);
            float border=smooth(1.58f,.49f,fabsf(x+2.14f)+.32f*sinf(z*2.16f))*smooth(3.76f,2.26f,fabsf(z-7.5f));
            if(!seeds.chance(border))continue;
            float h=w.ground(x,z);
            float field=fbm(x*.71f,z*.66f);
            C c=mixColor(0x2a844c,0xc0d64f,field+seeds.range(-.186f,.225f));
            if(scene==1)c=mixColor(0x987324,0xf0ab3f,field);
            tuft(w,seeds,V3{x,h,z},seeds.range(.183f,.324f)*(.82f+.47f*field),c,5);
        }
    }
    for(int i=0;i<195;i++){
        float z=r.range(2.4f,20),x=w.path(z)+(r.chance(.5)?-1:1)*r.range(1.16f,5.62f);
        float width=r.range(.28f,1.22f);
        int type=r.pick(5);
        for(int j=r.pick(16)+5;j>0;j--){
            V2 q=V2{x,z}+r.disk()*width;
            if(fabsf(q.x-w.path(q.y))<.83f||w.clearing(q))continue;
            float h=w.height(q.x,q.y);
            if(h<.51f)continue;
            V3 p=up(q,h-.015f);
            float s=r.range(.19f,.48f)*(type==3?1.42f:1.f);
            size_t start=g.v.size();
            wildflower(g,r,p,s,wild[scene][type],type==3?1:type==2?2:0);
            w.anchor(start,p.xz);
        }
    }
    for(int i=0;i<322;i++){
        float x=r.range(-17,17),z=r.range(.2f,27);
        float edge=fabsf(x-w.path(z));
        if(edge<2.13f||w.clearing(V2{x,z}))continue;
        float h=w.height(x,z);
        if(h<.42f)continue;
        V3 p{x,h,z};
        if(r.chance(.54f)){
            C c=scene==1?mixColor(0x7b3d2c,0xe99527,r.f()):mixColor(0x246654,0xb5bf3a,r.f()*.93f);
            w.solid(p.xz,.25f,0.f);
            scrub(g,r,p,r.range(.33f,1.05f),c,edge<6&&z<17);
        }else{
            float s=r.range(.24f,1.11f);
            C c=scene==0?mixColor(0xb5a589,0xf9e7c2,r.f()):mixColor(0x65575a,0xc8b696,r.f());
            w.solid(p.xz,s*.72f,s>.5f?s*.72f:0.f);
            g.stone(r,p-Y*.23f*s,V3{1.f,r.range(.61f,1.4f),.91f}*s,c);
            if(r.chance(.68f))rosette(g,r,p+X*s*.9f,s*.48f,0x80a13f);
        }
    }
}
template<class W>
void stones(W& w) {
    RNG r{391};
    Mesh& g=w.props;
    for(int i=0;i<2700;i++){
        float z=r.range(-2,17),x=w.path(z)+r.range(-3.8f,3.8f);
        float h=w.height(x,z);
        float q=fabsf(x-w.path(z));
        float coverage=noise(x*1.1f,z*2.21f);
        if(h>1.25f&&q<.8f&&!r.chance(.186f))continue;
        if(coverage<.47f)continue;
        float s=r.range(.024f,.105f)*smooth(.35f,.65f,coverage);
        if(h<.625f||q>1.35f)s*=r.range(1.05f,2.17f);
        if(s<.025f||w.clearing(V2{x,z}))continue;
        V3 p{x,h-.009f,z};
        C c=mixColor(0x725346,0xe9cc9c,r.f());
        if(r.chance(.19f))c=0xffebcd;
        size_t start=g.v.size();
        g.stone(r,p,V3{1,.64f,.84f}*s,c,5);
        w.anchor(start,p.xz);
    }
}
}
