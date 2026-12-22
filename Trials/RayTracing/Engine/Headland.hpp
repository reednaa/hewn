#pragma once
#include "Mill.hpp"
namespace sw {
inline void crag(Mesh& g,RNG& r,V3 p,V3 scale,C under){
    g.stone(r,p,scale,under,7,.19f);
    V3 top=p+Y*scale.y*.89f;
    g.stone(r,top,scale*V3{.678f,.136f,.72f},mixColor(0x416e41,0xabc943,r.f()),7,.12f,Leaf);
    if(r.chance(.61f))scrub(g,r,top+Y*scale.y*.06f,scale.x*.452f,0x6b993e,0);
}
inline void seaArch(Mesh& g){
    RNG r{1740};
    V3 center{-6.8f,0,-27.f};
    constexpr int n=18;
    std::array<V3,8> last;
    for(int i=0;i<=n;i++){
        float t=pi*(i/float(n)*1.06f-.03f);
        float s=sinf(t),c=cosf(t);
        float height=6.09f-.32f*cosf(2.f*t)-1.64f*c;
        V3 inside=center+V3{4.26f*c+r.range(-.41f,.31f)+s*1.13f,height*s+r.range(-.31f,.26f),1.92f*c};
        V3 outside=center+V3{c*(9.12f-1.368f*c)+r.range(-.44f,.36f),s*(height+3.17f-2.48f*c)+r.range(-.54f,.52f),c*1.94f};
        V3 bulge=blend(inside,outside,r.range(.26f,.5f));
        std::array<V3,8> next={inside+Z*r.range(.79f,1.83f),bulge+Z*r.range(1.61f,2.54f),
            outside+Z*r.range(.85f,1.85f),outside+Y*.19f-Z*.78f,outside-Z*r.range(1.06f,1.85f),
            bulge-Z*r.range(1.47f,2.79f),inside-Z*1.45f,inside-Y*.28f};
        if(i){
            for(int k=0;k<8;k++){
                bool top=k==2||k==3;
                int j=(k+1)%8;
                C color=top?mixColor(0x608e38,0xb8ca4d,r.f()):mixColor(0xa79788,0xffefd2,r.range(.21f,.92f));
                g.quad(last[k],last[j],next[j],next[k],color,top?Leaf:Stone);
            }
        }
        if(s>.28f){
            V3 root=outside+Y*.168f;
            g.stone(r,root,V3{1.68f,.423f,1.524f},mixColor(0x548a3f,0xbdcc53,r.f()),7,.1f,Leaf);
            if(r.chance(.891f)){
                float size=r.range(.44f,1.184f);
                scrub(g,r,root+Z*.749f,size,0x628d3c,0);
            }
            if(i==4||i==6||i==7||i==12||i==13||i==14){
                float h=i==12?5.365f:r.range(2.64f,4.18f);
                pine(g,r,root,h,0x38664a,1);
            }
            for(int k=0;k<7;k++){
                V3 tip=next[2]+X*r.range(-.61f,.61f)+Z*.025f;
                V3 bottom=tip-Y*r.range(.37f,1.38f)+Z*.31f;
                g.tri(tip-X*.091f,tip+X*.091f,bottom,0x779747,Leaf,Z);
            }
        }
        last=next;
    }
    for(int i=0;i<32;i++){
        float dx=r.range(-8.74f,-5.38f);
        V3 q=center+V3{dx,r.range(1.6f,3.49f),r.range(-2.17f,1.1f)};
        float h=smooth(-11.f,-5.f,dx)*r.range(4.2f,8.73f);
        crag(g,r,q,V3{r.range(1.37f,2.91f),h,r.range(1.62f,2.54f)},mixColor(0xc4b09b,0xeee5ce,r.f()));
    }
    for(int i=0;i<42;i++){
        float side=i%2?-1.f:1.f;
        float dx=r.range(5.74f,11.48f);
        float size=r.range(.41f,2.48f);
        float h=smooth(12.f,5.f,dx)*r.range(1.9f,6.42f);
        V3 q=center+V3{side*dx,.164f,r.range(-2.51f,2.43f)};
        crag(g,r,q,V3{size,h+.42f,size*.913f},mixColor(0xb2a391,0xf7e5c5,r.f()));
    }
}
inline void windTree(Mesh& g,V3 ground){
    RNG r{9375};
    for(int k=0;k<11;k++){
        V2 q=r.disk()*3.57f;
        V3 p=ground+up(q,-.54f);
        float h=3.24f*(1.f-.24f*simd_length(q))+.74f;
        crag(g,r,p,V3{1.66f,h,1.81f},mixColor(0x9e8d77,0xf3dab1,r.f()));
    }
    maple(g,r,ground+Y*2.54f,8.51f,0xf49929,2);
    maple(g,r,ground+Y*1.75f+X*1.83f,6.13f,0xed6329,2);
}
template<class W>
void littoral(W& w){
    auto& g=w.props;
    RNG r{20771};
    for(int i=0;i<37;i++){
        float z=r.range(-12.5f,-4.32f);
        float x=r.range(6.75f,7.96f)+.025f*sq(z+6.f);
        float h=r.range(.24f,1.62f);
        g.stone(r,V3{x,-.208f,z},V3{r.range(.55f,1.32f),h,.874f},mixColor(0x9e8a72,0xdbcdb1,r.f()));
    }
    for(int i=0;i<182;i++){
        float z=r.range(-17,-1.94f),x=7.14f+.012f*sq(z+5)+r.range(-.872f,1.144f);
        float y=w.height(x,z);
        float scale=r.range(.147f,1.225f);
        C c=mixColor(0x99887b,0xffefcf,r.f());
        g.stone(r,V3{x,y+.126f,z},V3{1,.927f,1.215f}*scale,c);
    }
    for(int i=0;i<49;i++){
        float z=r.range(-17,-2.f),x=8.85f+.016f*sq(z+5)+r.range(-.47f,.9f);
        float y=w.height(x,z);
        if(y<-.7f)continue;
        float scale=r.range(.55f,1.52f);
        V3 q{x,y+.48f,z};
        crag(g,r,q,V3{1.08f,1.54f,1.11f}*scale,mixColor(0xc8ae8d,0xf7e7bd,r.f()));
        if(r.chance(.24f))pine(g,r,q+Y*(1.43f*scale),r.range(1.9f,3.64f),0x678438,1);
    }
}
}
