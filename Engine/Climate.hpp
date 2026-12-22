#pragma once
#include "Housing.hpp"

namespace sw {
// Clear periods are long enough to take in the view. The passage of a
// weather front is continuous. Fixed weather is useful for repeatable shots.
struct Climate {
    enum Mode { Passing, Clear, Rain };
    int mode=Passing;
    float overcast=0,water=0,damp=0;
    bool covered=false;
    double seconds=0;
    Mesh streaks;
    float intensity() const {return smooth(.32f,.97f,overcast);}
    void force(int m){
        mode=m;
        if(m==Clear)overcast=water=0;
        if(m==Rain)overcast=1.f;
    }
    static float roof(const HousePlan& h,V2 p){
        if(!h.roof)return -INFINITY;
        V2 q=simd_abs(h.local(p,h.gable));
        constexpr float reach=houseArt::reach;
        if(std::max(q.x,q.y)>reach+.06f)return -INFINITY;
        return h.level+blend(houseArt::ridge,houseArt::skirt,q.x/reach)+.164f;
    }
    static float cover(const Housing& houses,V2 p){
        float level=-INFINITY;
        for(const auto& h:houses.houses)level=std::max(level,roof(h.plan,p));
        return level;
    }
    static bool sheltered(const Housing& h,V3 p){return cover(h,p.xz)>p.y;}
    void advance(const Housing& h,Eye eye,double dt){
        seconds+=dt;
        if(mode==Passing){
            float t=float(fmod(seconds,342.));
            overcast=smooth(111.f,148.f,t)*(1-smooth(185.f,226.f,t));
        }
        float rain=intensity();
        covered=sheltered(h,eye.p);
        // Two moisture reservoirs, both normalized. The player dries in
        // shelter while the exposed surface retains rain for longer.
        water=saturate(water+dt*(rain*(1.f-water)*.173f-(1.f-rain)*water*.024f));
        float exposed=covered?0.f:rain;
        damp=saturate(damp+dt*(exposed*.062f-(1.f-exposed)*(covered?.064f:.026f)));
    }
    void streak(V3 a,V3 b,V3 side,float alpha,C color){
        if(alpha<.012f)return;
        streaks.tri(a-side,a+side,b,color,uint32_t(alpha*255.f),Y);
    }
    template<class W>
    void draw(const W& w,Eye eye){
        streaks.v.clear();
        float rain=intensity();
        if(rain<.014f)return;
        V3 forward=eye.forward(),right=eye.right();
        int centerX=int(floorf(eye.p.x)),centerZ=int(floorf(eye.p.z));
        float t=float(fmod(seconds,1024.));
        if(w.scene==2)rain*=.72f;
        // Coordinates are seeded per world column. Camera motion does not
        // drag the drops. A column produces a short splash as it lands.
        C color=w.scene==2?0xd9b7fa:0xd5edfc;
        V3 tilt=V3{.102f,-1.f,.031f};
        for(int z=centerZ-10;z<=centerZ+10;z++)for(int x=centerX-10;x<=centerX+10;x++){
            V2 p=V2{float(x)+.5f,float(z)+.5f}-eye.p.xz;
            if(simd_length_squared(p)>101.f)continue;
            if(simd_dot(p,forward.xz)<-1.6f&&fabsf(forward.y)<.38f)continue;
            RNG random{hash32(uint32_t(z)*9417231u+uint32_t(x)*91739u)};
            for(int k=0;k<15;k++){
                V2 column=V2{float(x)+random.f(),float(z)+random.f()};
                float speed=random.range(5.5f,8.8f),phase=t*speed+random.f()*10.f;
                float size=random.range(.098f,.237f);
                float alpha=rain*random.range(.22f,.63f);
                float fall=phase-10.f*floorf(phase*.1f);
                float y=eye.p.y+6.2f-fall;
                // Use a fixed upper plane in world space to avoid bob.
                y=12.f-fall;
                if(y>eye.p.y+6.2f)y-=10.f;
                V2 q=column-tilt.xz*(y-2.f);
                V3 d=up(q,y)-eye.p;
                float depth=simd_dot(d,forward);
                if(depth<.39f||fabsf(simd_dot(d,right))>1.75f*depth||fabsf(simd_dot(d,eye.top()))>.95f*depth)continue;
                float dist=simd_length(d);
                alpha*=smooth(.41f,1.36f,dist)*smooth(10.f,5.1f,dist);
                if(alpha<.013f)continue;
                float base=cover(w.housing,q);
                if(base<0)base=std::max(0.f,w.floor(q));
                float h=y-base;
                float width=std::max(.00255f,depth*.00076f);
                if(h>=0){
                    V3 head=up(q,y);
                    streak(head,head-tilt*size,right*width,alpha,color);
                }else if(h>-.51f){
                    float f=-h/.51f;
                    V3 hit=up(q-tilt.xz*(-h),base+.008f);
                    for(float side:{-1.f,1.f}){
                        V3 v=right*(side*.051f)+Y*(.112f*(1-f));
                        streak(hit+v*f,hit+v*(f+.41f),right*width,alpha*(1-f),color);
                    }
                }
            }
        }
        // Water draining past the thatch edge remains visible through an
        // opening, even though a standing player is dry under the ridge.
        for(auto& building:w.housing.houses)if(building.plan.roof){
            auto& h=building.plan;
            for(float side:{-1.f,1.f})for(int i=0;i<28;i++){
                float across=blend(-houseArt::reach,houseArt::reach,random2(i,int(side),182));
                V2 p=h.world(side*(houseArt::reach+.07f),across,h.gable);
                float top=h.level+houseArt::skirt+.071f;
                float phase=fmodf(t*1.3f+random2(i,87,int(side)+412),1.f);
                float y=top-4.3f*sq(phase);
                if(y<w.floor(p)||simd_distance(eye.p.xz,p)>8)continue;
                streak(up(p,y),up(p,y+.147f*phase),right*.0035f,rain*.64f,color);
            }
        }
    }
};
}
