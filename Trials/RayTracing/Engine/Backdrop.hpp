#pragma once
#include "Mesh.hpp"
namespace sw {
// Several overlapping ridgelines. The gaps on the seaward side are intentional.
inline void skyline(Mesh& g,int scene){
    for(int ridge=0;ridge<3;ridge++){
        float distance=161-47*ridge;
        int steps=256;
        RNG r{uint32_t(301+ridge*104)};
        std::array<V3,6> last;
        for(int i=0;i<=steps;i++){
            float a=i*tau/steps;
            V3 v=radial(a);
            float x=v.x,z=v.z;
            float scale=(scene==0?.28f:scene==1?.43f:.68f);
            float h=distance*scale*(.16f+1.41f*fbm(x*5+26*ridge,z*6.3f+7));
            float notch=gauss(x+.09f,z+1,.33f,.49f);
            if(scene==0)h*=(1.-notch*.85f)*(.6f+.5f*smooth(-.8f,.9f,z))*smooth(-.08f,.86f,fabsf(x)+.6f*z+.55f-.18f*ridge);
            if(scene==1)h*=1.f-notch*.56f;
            if(scene==2)h*=.68f-.576f*gauss(x-.26f,z+1,.228f,.45f);
            if(ridge==1)h*=.8f;
            if(ridge==2)h*=.47f;
            h-=2;
            std::array<V3,6> next;
            float d=distance*(.85f+.25f*noise(x*10,z*10,ridge));
            for(int j=0;j<=5;j++){
                float b=j*.2f;
                V3 p=v*(d*(.72f+.28f*b)+r.range(-1.2,1.2))+Y*(-4.f+(h+4.f)*b);
                if(i==steps)p=V3{d*(.72f+.28f*b),-4.f+(h+4.f)*b,0};
                next[j]=p;
                if(!i||!j)continue;
                C c=ridge==0?0x65789a:ridge==1?0x426e80:0x386968;
                if(scene==2&&p.y>distance*.29f)c=mixColor(c,0xf8f2ed,smooth(distance*.29f,distance*.35f,p.y));
                g.quad(last[j-1],next[j-1],next[j],last[j],c,Highland);
            }
            last=next;
        }
    }
}
}
