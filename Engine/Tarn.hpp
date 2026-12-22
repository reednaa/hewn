#pragma once
#include "Understory.hpp"
namespace sw {
inline void fir(Mesh& g,RNG& r,V3 base,float h,C tint,int quality){
    int trunk=treeparts::rod(g,-1,TreeRole::Trunk,base-Y*.24f,base+Y*h,.038f*h,.007f*h,5,0x543937);
    int layers=quality?11:6;
    float spread=r.range(.144f,.227f)*h;
    for(int j=0;j<layers;j++){
        float f=float(j)/layers;
        float angle=r.f()*tau;
        float radius=(1.-f*.84f)*spread*r.range(.82f,1.09f);
        int n=quality?14:8;
        V3 stem=base+Y*(.24f+.715f*f)*h;
        C color=shade(tint,.72f+.58f*f);
        for(int k=0;k<n;k++){
            V3 b=radial(angle+tau*(k+.5f)/n);
            V3 tip=stem+(b-Y*.36f)*radius*r.range(.82f,1.1f);
            // Within reach each spray grows on a tapered wooden bough.
            int bough=-1;
            if(g.treeId)bough=treeparts::rod(g,trunk,TreeRole::Branch,stem,tip,.036f*radius,.006f*radius,4,0x543937);
            // Stacked, drooping pinnae grow directly from the woody axis.
            V3 side=cross(Y,b);
            int pairs=quality?3:2;
            for(int v=0;v<pairs;v++)for(int sign:{-1,1}){
                float t=(v+.39f)/pairs;
                V3 base=blend(stem,tip,t);
                V3 end=base+radius*(b*(.44f-.081f*t)+side*(sign*(.216f-.084f*t))-Y*(.076f+.094f*t));
                V3 across=(side*.118f-b*(sign*.041f))*radius;
                botany::leaf(g,bough,base,base,end,across,radius*.028f,
                             shade(color,.73f+.39f*t+.065f*sign),hash32(r.seed+v*2+sign),true);
            }
        }
    }
}
inline void cascade(Mesh& g,RNG& r,V3 ledge,float width){
    for(int i=0;i<36;i++){
        float f=(i-17.5f)/36.f;
        float w=width*r.range(.013f,.037f);
        float d=r.range(.19f,.71f);
        if(fabsf(f-.24f)<.032f)continue;
        C color=mixColor(0x83dcee,0xeefaff,r.f());
        V3 top=ledge+X*f*width+Z*d+Y*r.range(-.15f,.21f);
        V3 last=top;
        g.quad(top-X*w,top+X*w,top+X*w-Z*1.81f,top-X*w-Z*1.81f,color,Falls);
        for(int j=1;j<=10;j++){
            float t=j*.1f;
            V3 next=top+Z*(d+1.37f)*t-Y*(ledge.y+.08f)*t*t;
            g.quad(last-X*w,last+X*w,next+X*w,next-X*w,color,Falls);
            last=next;
        }
    }
    for(int j=0;j<96;j++){
        V2 q=r.disk()*width*.57f;
        V3 center=up(q,.08f)+V3{ledge.x,0,ledge.z+2.13f};
        float rad=r.range(.18,.73);
        g.stone(r,center,V3{1,.59f,.82f}*rad,0xd6edf8,6,.1f,Falls);
    }
}
inline void lantern(Mesh& g,V3 p){
    C metal=0x44353b;
    g.rod(p-Y*.19f,p+Y*.16f,.236f,.224f,7,0x88736a,Stone);
    g.rod(p+Y*.15f,p+Y*.87f,.106f,.079f,7,0x633c32,Timber);
    g.block(p+Y*.87f,{.211f,.065f,.211f},metal,Metal);
    g.block(p+Y*1.079f,{.155f,.176f,.155f},0xffab37,Lamp);
    g.rod(p+Y*1.244f,p+Y*1.492f,.383f,.061f,4,metal,Metal,pi*.25f);
    for(int i=0;i<4;i++)
        g.block(p+Y*1.08f+radial(pi*.25f+i*pi*.5f)*.219f,{.026f,.183f,.026f},metal,Metal);
}
template<class W>
void tarn(W& w){
    Mesh& g=w.props;
    RNG r{0xa246ebf};
    for(int i=0;i<219;i++){
        float z=r.range(-47,-3),x=r.range(-27,27);
        float h=w.height(x,z);
        if(h<.12f)continue;
        if(x>-13.74f&&x<-3.1f&&z<-11&&z>-26)continue;
        float radius=r.range(.93f,3.6f);
        V3 p{x,h-.59f*radius,z};
        C c=mixColor(0x414062,0xb28386,r.f()*.83f);
        g.stone(r,p,V3{radius,radius*r.range(1.28f,2.23f),.92f*radius},c,7);
        if(r.chance(.77f))fir(g,r,p+Y*radius*1.0f,r.range(1.84f,5.82f),0x27524e,0);
    }
    for(int i=0;i<22;i++){
        float x=-15+i*.671f;
        float y=9.25f-.32f*fabsf(x+8.73f)+r.range(-1.2f,.38f);
        float z=-21.f-.49f*fabsf(x+8.f);
        V3 p{x,3.4f,z};
        g.stone(r,p,V3{1.66f,y-3.38f,1.9f},mixColor(0x514769,0x786479,r.f()),7);
        fir(g,r,V3{x,y-.55f,z},r.range(1.61f,4.25f),0x365655,0);
    }
    cascade(g,r,V3{-8.17f,8.61f,-19.83f},4.83f);
    for(int i=0;i<160;i++){
        float x=r.range(-25.f,25.f),z=r.range(0,27);
        if(fabsf(x-w.path(z))<5.4f)continue;
        V3 p{x,w.height(x,z),z};
        if(p.y<.27f)continue;
        float h=r.range(3.43f,9.37f);
        fir(w.tree(p,h,.42f,.247f),r,p,h,mixColor(0x244854,0x259084,r.f()),fabsf(x)<10);
    }
    for(V2 q:{V2{4.18f,10.76f},V2{-5.37f,11.24f},V2{9.35f,4.31f},V2{-7.f,5.81f}}){
        auto base=up(q,w.height(q.x,q.y));
        float h=r.range(5.71f,7.94f);
        maple(w.tree(base,h,.412f,.3f),r,base,h,0xff87a2,2);
    }
    for(int i=0;i<140;i++){
        V2 q=r.disk()*3.f+V2{-3.46f,-2.28f};
        if(w.height(q.x,q.y)>-.05f)continue;
        V3 p=up(q,.021f+r.f()*.02f);
        float rad=r.range(.08f,.27f);
        C c=mixColor(0x107064,0x67903f,r.f());
        g.rod(p,p+Y*.01f,rad,rad,9,c,Leaf);
        if(r.chance(.197f))for(int j=0;j<10;j++){
            V3 n=radial(j*2.4f);
            g.sprig(p+n*.058f+Y*.062f,cross(Y,n)*.032f,(n+Y)*.071f,unit(Y-n),0xffcce7,Bloom);
        }
    }
    if(w.study)for(int i=0;i<6;i++){
        float z=3.f+1.83f*i;
        float x=w.path(z)+(i%2?1.72f:-1.74f);
        V3 p{x,w.height(x,z),z};
        w.solid(p.xz,.223f,.097f);
        lantern(g,p);
        w.lights[i]=p+Y*1.09f;
    }
}
}
