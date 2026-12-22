#pragma once
#include "Mesh.hpp"
namespace sw {
// Several overlapping ridgelines. The gaps on the seaward side are intentional.
inline void skyline(Mesh& g,int scene){
    for(int ridge=0;ridge<3;ridge++){
        float distance=161-47*ridge;
        int steps=384;
        RNG r{uint32_t(301+ridge*104)};
        std::array<V3,6> last{},first{};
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
            // Broad summits determine the composition. Finer ridges add
            // ravines, secondary peaks and a dark tree line near the coast.
            float folds=noise(x*22.f+ridge*11.f,z*22.f,383);
            float rim=noise(x*74.f,z*74.f,ridge+319);
            float crags=.82f+.27f*folds+.12f*rim;
            h*=scene==0?crags:blend(1.f,crags,.6f);
            if(scene==0&&ridge==0)h+=distance*.057f*gauss(x+.615f,z+.791f,.158f,.164f);
            if(scene==0&&ridge==1)h*=1.16f;
            h-=2;
            std::array<V3,6> next;
            float d=distance*(.85f+.25f*noise(x*10,z*10,ridge));
            float shoulder=(folds-.5f)*distance*.052f;
            for(int j=0;j<=5;j++){
                float b=j*.2f;
                V3 p=v*(d*(.72f+.28f*b)+r.range(-1.2,1.2))+Y*(-4.f+(h+4.f)*b);
                p+=V3{v.z,0,-v.x}*shoulder*(1.f-b);
                if(!i)first[j]=p;
                if(i==steps)p=first[j];
                next[j]=p;
                if(!i||!j)continue;
                C c=ridge==0?0x65789a:ridge==1?0x426e80:0x386968;
                if(scene==2&&p.y>distance*.29f)c=mixColor(c,0xf8f2ed,smooth(distance*.29f,distance*.35f,p.y));
                if(scene==0){
                    C stone=ridge==0?0x93a6c0:ridge==1?0x586d8c:0x265069;
                    float exposed=smooth(.29f,.99f,b+.116f*(rim-.5f));
                    c=mixColor(c,stone,exposed);
                    c=shade(c,.91f+.17f*folds);
                }
                g.quad(last[j-1],next[j-1],next[j],last[j],c,Highland);
            }
            last=next;
        }
    }
}
}
