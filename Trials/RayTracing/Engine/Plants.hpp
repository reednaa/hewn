#pragma once
#include "Mesh.hpp"
namespace sw {
// Low branches have darker cores. Outer leaf sprays catch the sky.
inline void crown(Mesh& g,RNG& r,V3 p,V3 rad,C color,int sprays,int detail=6){
    g.stone(r,p,rad*.86f,shade(color,.89f),detail,.1f,wind(Leaf,.36f));
    for(int i=0;i<sprays;i++){
        float a=r.f()*tau;
        V3 n=radial(a);
        float h=r.range(-.55f,1.f);
        V3 dir=n*sqrtf(1.f-h*h)+Y*h;
        V3 b=p+dir*rad*r.range(.69f,1.1f);
        float s=r.range(.14f,.33f);
        V3 u=cross(n,Y)*s*rad;
        V3 v=(Y*r.range(.36f,1.04f)+n*r.range(-1,1))*s*rad;
        V3 normal=unit(dir+Y*r.range(.15f,.7f));
        C tint=shade(color,r.range(.76f,1.18f)+h*.22f);
        g.sprig(b,u,v,normal,tint,wind(Leaf,r.range(.38f,.96f)));
    }
}
inline void pine(Mesh& g,RNG& r,V3 base,float h,C c,int quality=1){
    V3 dir=radial(r.range(0,1.45));
    C bark=shade(0x76503c,r.range(.72f,1.1f));
    float width=h*r.range(.025f,.039f);
    V3 elbow=base+Y*h*.48f+dir*(.05f*h);
    V3 peak=base+Y*h+dir*(.18f*h);
    g.rod(base-Y*width*1.8f,elbow,width*1.32f,width*.81f,7,bark,Timber);
    g.rod(elbow,peak,width*.88f,width*.05f,6,bark,Timber);
    if(quality>1){
        for(int i=0;i<6;i++){
            V3 n=radial(i*1.05f+r.range(-.25f,.25f));
            g.rod(base+Y*width*1.3f,base+(n*r.range(2,4)-Y*.8f)*width,width*.84f,.01f,5,bark,Timber);
        }
    }
    float angle=r.f()*tau;
    int count=quality==0?6:quality==1?10:16;
    for(int i=0;i<count;i++){
        float f=i/float(count);
        V3 n=radial(angle+i*2.4f);
        V3 a=blend(elbow,peak,f*.9f-.12f);
        float len=h*(1.f-.46f*f)*r.range(.15f,.29f);
        V3 b=a+n*len+Y*(h*r.range(.02f,.076f));
        V3 sprout=blend(a,b,.66f);
        V3 bud=b+Y*h*.037f;
        if(quality){
            g.rod(a,sprout,width*(.42f-.19f*f),width*.207f,5,bark,Timber);
            g.rod(sprout,bud,width*.223f,width*.04f,4,bark,Timber);
        }
        float size=r.range(.095f,.164f)*h*(1.f-.29f*f);
        C leaf=shade(c,r.range(.82f,1.06f)*(.78f+f*.41f));
        crown(g,r,bud,V3{size,size*r.range(.46f,.81f),size},leaf,quality==2?36:quality==1?12:1);
        if(quality>1){
            for(int j=0;j<3;j++){
                V3 pos=sprout+radial(angle+2*j+f)*size*.68f+Y*.032f*h;
                V3 scale=V3{.78f,.43f,.75f}*size;
                crown(g,r,pos,scale,shade(leaf,r.range(.87f,1.11f)),12,5);
            }
        }
    }
    crown(g,r,peak,V3{.138f,.102f,.142f}*h,shade(c,1.19f),quality?32:4);
}
}
