#pragma once
#include "Meadow.hpp"
namespace sw {
inline void mowerMesh(Mesh& g,const Mower& mower){
    if(!mower.equipped)return;
    const auto& pose=mower.pose;
    V3 x=pose.right,z=-pose.front,y=cross(z,x);
    auto p=[&](float a,float b,float c){return pose.center+a*x+b*y+c*z;};
    auto box=[&](float a,float b,float c,float w,float h,float d,C color,Material mat=Metal){
        g.box(p(a,b,c),x*w,y*h,z*d,color,mat);
    };
    constexpr C tyre=0x292a32,iron=0x435059,red=0xd44c25,cream=0xf4db96,brass=0xdd9a3f;
    V3 r=pose.rotor(),q=cross(r,y);
    g.box(p(0,0,0),r*mower.radius,y*.008f,q*.037f,0x76838c,Steel);
    g.rod(p(0,-.018,0),p(0,.126,0),.028f,.028f,8,iron,Metal);
    g.rod(p(0,.041f,0),p(0,.085f,0),.397f,.392f,24,0x662719,Metal);
    g.rod(p(0,.084,0),p(0,.145,0),.393f,.332f,24,red,Metal);
    box(0,.135,0,.325,.041,.254,red);
    box(0,.209,-.015,.216,.052,.157,iron);
    for(int k=0;k<5;k++)
        box(0,.184f+.018f*k,-.015,.232,.006,.174,k==4?cream:tyre);
    g.rod(p(0,.266,-.024),p(0,.334,-.024),.159,.145,14,tyre,Metal);
    g.rod(p(0,.332,-.024),p(0,.34,-.024),.079,.073,12,brass,Metal);
    for(int k=0;k<13;k++){
        float a=tau*k/13;
        V3 d=x*cosf(a)+z*sinf(a);
        g.box(p(0,.337,-.024)+d*.113f,d*.023f,y*.005f,cross(d,y)*.009f,iron,Metal);
    }
    box(0,.177,.226,.178,.024,.052,red);
    box(0,.202,.222,.117,.006,.032,mower.powered?0x71ff94:0x484a40,mower.powered?Lamp:Metal);
    V3 back=unit(V3{z.x,0,z.z}),side=cross(Y,back);
    V3 grip=pose.center+back*1.17f+Y*.717f;
    for(int k:{-1,1}){
        for(int l:{-1,1}){
            float y0=.119f-mower.clearance;
            V3 a=p(0,y0,l*.296f);
            V3 b=a+x*(k*.397f);
            g.rod(a,b,.021,.021,6,tyre,Metal);
            g.rod(b-x*.052f,b+x*.052f,.127,.127,14,tyre,Metal);
            g.rod(b-x*.061f,b+x*.061f,.081,.081,12,cream,Metal);
            g.rod(b-x*.069f,b+x*.069f,.037,.037,8,iron,Metal);
            for(int i=0;i<13;i++){
                float angle=tau*i/13;
                V3 u=y*cosf(angle)+z*sinf(angle);
                g.box(b+u*.125f,x*.053f,u*.005f,cross(x,u)*.016f,0x393842,Metal);
            }
            g.rod(p(k*.29f,.126f,l*.148f),b,.034,.03,6,red,Metal);
        }
        V3 a=p(k*.24f,.128,.207),c=grip+side*(k*.295f),b=blend(a,c,.81f);
        g.rod(a,b,.022,.022,7,0xabb7b6,Steel);
        g.rod(b,c,.026,.027,7,tyre,Metal);
        g.rod(a,blend(a,c,.24f),.033,.026,7,iron,Metal);
    }
    g.rod(grip-side*.292f,grip+side*.292f,.031,.031,9,tyre,Metal);
    g.box(grip+Y*.011f,side*.096f,Y*.036f,back*.055f,red,Metal);
}
inline void clippingsMesh(Mesh& g,const Meadow& meadow){
    auto strip=[&](const Cutting& cutting,bool landed){
        auto& stem=meadow.stems[cutting.source];
        V3 axis=cutting.axis;
        float len=(cutting.hi-cutting.lo)*sqrtf(sq(stem.base.w)+simd_length_squared(stem.shape.xy));
        V3 transverse=unit(cross(axis,landed?Y:Z))*simd_length(stem.shape.zw);
        V3 a=cutting.p-axis*(len*.5f),b=cutting.p+axis*(len*.5f);
        V3 w=transverse*(1.f-cutting.lo),v=transverse*(1.f-cutting.hi);
        C color=mixColor(stem.color,0xc7c94e,landed?.28f:.14f);
        g.tri(a-w,b+v,a+w,color,Grass,Y);
        if(cutting.hi<1.f)g.tri(a-w,b-v,b+v,color,Grass,Y);
    };
    for(auto& c:meadow.airborne)strip(c,false);
    for(auto& c:meadow.settled)strip(c,true);
}
}
