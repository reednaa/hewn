#pragma once
#include "Mesh.hpp"

namespace sw {
inline void lighthouse(Mesh& g,V3 ground){
    constexpr C red=0xd34632, cap=0x953734, ivory=0xffefd0, iron=0x263746, light=0xffd56c;
    auto shaft=[&](float h,float to,float a,float b,C color,uint32_t m=Plaster){
        g.rod(ground+Y*h,ground+Y*to,a,b,16,color,m);
    };
    shaft(-1.2,.35,1.9,1.64,0x766351,Stone);
    shaft(.35,.64,1.6,1.53,ivory);
    shaft(.64,2.34,1.53,1.395,red);
    shaft(2.34,4.52,1.395,1.23,ivory);
    shaft(4.52,5.82,1.23,1.126,red);
    shaft(5.82,7.43,1.126,1.0,ivory);
    shaft(7.43,7.74,1.05,1.44,ivory);
    shaft(7.74,7.93,1.45,1.45,iron,Metal);
    shaft(7.93,8.22,.89,.89,red);
    shaft(8.22,9.41,.8,.8,light,Lamp);
    shaft(9.41,9.55,1.04,1.04,iron,Metal);
    shaft(9.55,10.23,1.17,.21,cap,Metal);
    shaft(10.23,10.54,.18,.12,iron,Metal);
    shaft(10.54,11.28,.04,.02,iron,Metal);
    for(int i=0;i<16;i++){
        V3 n=radial(tau*i/16),a=ground+n*1.41f,b=ground+radial(tau*(i+1)/16)*1.41f;
        g.rod(a+Y*7.91f,a+Y*8.64f,.034,.034,4,iron,Metal);
        g.rod(a+Y*8.64f,b+Y*8.64f,.035,.035,4,iron,Metal);
        if(i%2==0)g.rod(ground+n*.807f+Y*8.2f,ground+n*.807f+Y*9.53f,.045,.045,5,iron,Metal);
    }
    for(int i=0;i<4;i++){
        V3 n=radial(.8f+pi*.5f*i);
        for(float h:{3.37f,6.63f}){
            V3 a=ground+n*(1.596f-.078f*h)+Y*h;
            g.box(a,cross(Y,n)*.17f,Y*.352f,n*.079f,iron,Metal);
            g.box(a-Y*.39f,cross(Y,n)*.23f,Y*.059f,n*.139f,ivory,Plaster);
        }
    }
    g.block(ground+Y*1.23f+Z*1.46f,{.405f,.854f,.12f},iron,Timber);
}
inline void cottage(Mesh& g,V3 ground,float angle,float scale,C roof=0xb64632,C wall=0xffdaa5){
    V3 x=radial(angle)*scale,y=Y*scale,z=radial(angle+pi*.5f)*scale;
    auto p=[&](float a,float b,float c){return ground+x*a+y*b+z*c;};
    constexpr C shadow=0x413837, beam=0x674432, glass=0x405261, cream=0xf8e5c1;
    g.box(p(0,.05,0),x*2.f,y*.58f,z*1.42f,0x77675a,Stone);
    g.box(p(0,1.23,0),x*1.93f,y*1.05f,z*1.35f,wall,Plaster);
    for(int s:{-1,1}){
        V3 r=(z*float(s)*1.7f-y*1.34f)*.5f;
        V3 n=unit(cross(r,x*float(s)))*scale;
        g.box(p(0,2.79,.85f*s),x*2.19f,n*.11f,r*float(s),roof,Plaster);
        g.box(p(0,2.06,1.59f*s),x*2.13f,y*.097f,z*.082f,beam,Timber);
        V3 a=p(1.93f*s,2.25,0);
        g.tri(a+z*1.35f,a-z*1.35f,a+y*1.2f,wall,Plaster,x*float(s)/scale);
        for(int k:{-1,1}){
            V3 b=p(1.25f*k,1.32f,1.357f*s);
            g.box(b,x*.37f,y*.45f,z*.033f,shadow,Timber);
            g.box(b+z*(s*.04f),x*.31f,y*.38f,z*.036f,glass,Plaster);
            g.box(b+z*(s*.08f),x*.035f,y*.45f,z*.04f,cream,Timber);
            g.box(b+z*(s*.08f),x*.32f,y*.03f,z*.04f,cream,Timber);
            g.box(b-y*.46f,x*.46f,y*.06f,z*.15f,beam,Timber);
            g.box(p(1.93f*k,1.25f,1.35f*s),x*.06f,y*.99f,z*.07f,beam,Timber);
        }
    }
    g.box(p(.07,1,1.36),x*.39f,y*.78f,z*.06f,0x396966,Timber);
    g.box(p(-1.19,3.26,-.54),x*.22f,y*.85f,z*.246f,0xad6752,Stone);
    g.box(p(-1.19,4.11,-.54),x*.27f,y*.097f,z*.288f,shadow,Stone);
    g.rod(p(-2.24,3.5,0),p(2.24,3.5,0),.14*scale,.14*scale,6,shade(roof,.8),Plaster);
}
}
