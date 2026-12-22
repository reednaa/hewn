#pragma once
#include "WorldGenerator.hpp"
namespace sw {
struct Landscape {
    int scene=0;
    int island=1;
    bool study=false;
    std::shared_ptr<const WorldGenerator> terrain;
    void generate(uint64_t seed){
        auto g=std::make_shared<WorldGenerator>(seed);
        g->generate();terrain=std::move(g);
    }
    float path(float z) const{
        if(scene==1)return sinf(z*.41f-.91f)*1.41f-.54f;
        if(scene==2)return sinf(.37f*z-1.22f)*1.68f+.36f;
        return sinf(z*.32f)*1.45f-.4f;
    }
    float coveHeight(float x,float z) const {
        float edge=z+.8f*sinf(.6f*x)+1.7f*sinf(.16f*x);
        float h=.20f*edge+.76f*smooth(3,10,edge);
        h+=smooth(2,11,fabsf(x-path(z)))*smooth(-5,7,z)*(3.f*fbm(x*.18f,z*.2f)+.35f);
        h+=smooth(-1,6,z)*.75f*(fbm(.38f*x,.38f*z)-.5f);
        h+=.065f*(noise(2.5f*x,2.5f*z)-.5f);
        h=std::max(h,-3.5f);
        float inlet=-2.f+6.8f*gauss(x+7,z+28,11,7)+2.6f*(fbm(x*.2f,z*.2f)-.5f);
        if(island==1&&!study)inlet-=7.f*smooth(6.71f,3.23f,fabsf(x+6.8f));
        h=std::max(h,inlet);
        h=std::max(h,-3.f+11.f*gauss(x-18,z+7,8,13)+3.3f*(fbm(x*.21f,z*.18f)-.4f));
        return h;
    }
    float brook(float x)const{return -2.43f+1.68f*sinf(x*.27f+.4f);}
    float millHeight(float x,float z)const{
        float river=brook(x);
        float distance=fabsf(z-river)-2.97f-.41f*sinf(x*.81f);
        float bed=.387f*std::min(2.75f,distance)+.278f*(noise(x,z)-.48f);
        float rise=smooth(1.3f,14.f,distance);
        float edge=smooth(1,8,std::min(12.f,fabsf(x-path(z))));
        float h=bed+rise*(1.18f+edge*(1.1f+1.25f*fbm(x*.38f,z*.39f)));
        h+=smooth(2.f,14.f,-z-8.f)*(6.f+12.f*fbm(x*.12f,z*.12f));
        h+=smooth(11,24,fabsf(x))*(2.f+5.2f*noise(x*.09f,z*.1f));
        if(z<0)h=blend(h,.7f+.06f*noise(x,z),smooth(4.7f,2.9f,fabsf(x-3.64f))*smooth(3.83f,1.93f,fabsf(z+5.83f)));
        return h;
    }
    float tarnHeight(float x,float z)const{
        float shore=z+1.1f*sinf(x*.49f)+.9f*cosf(x*.68f);
        float bank=.214f*shore+smooth(2.f,11.f,shore)*1.02f;
        float detail=fbm(.26f*x,.27f*z)-.5f;
        float h=std::max(-2.1f,bank+.58f*detail);
        h+=smooth(2,12,fabsf(x-path(z)))*smooth(-4,8,z)*(1.6f+detail*3.7f);
        float fall=12.5f*gauss(x+10,z+23,8,5.7f);
        float ridge=18.f*gauss(x+21,z+24,7.9f,11.f)+10.f*gauss(x-18,z+15,6.2f,11.f);
        h=std::max(h,std::max(fall,ridge)-2.78f+detail*3.4f);
        float chute=smooth(4.3f,2.8f,fabsf(x+8.17f))*smooth(-20.55f,-19.33f,z)*smooth(-9.f,-14.f,z);
        h=blend(h,-1.4f+.44f*detail,chute);
        return h;
    }
    float height(float x,float z) const{
        if(terrain)return terrain->height({x,z});
        if(scene==2)return tarnHeight(x,z);
        if(scene==1)return millHeight(x,z);
        return coveHeight(x,z);
    }
    C tint(float x,float z,float y) const {
        if(terrain)return terrain->tint({x,z},y);
        float r=fbm(.85f*x,.85f*z);
        float sand=smooth(1.23f,.51f,y+(r-.5f)*1.5f);
        if(z>0){
            float offset=fabsf(x-path(z))+(r-.5f)*(study?1.2f:2.f);
            float opening=study?1.f:.44f+.55f*noise(.5f*x,.63f*z);
            sand=std::max(sand,opening*smooth(1.48f,.27f,offset));
        }
        C green=mixColor(0x5a8c49,0xc6cc55,r*1.2f);
        C pale=mixColor(0xc98954,0xffe9aa,r);
        if(scene==2){
            green=mixColor(0x105653,0x67cb8d,r);
            pale=mixColor(0x83575b,0xffcda2,r);
        }
        if(scene==1){
            green=mixColor(0x61432e,0xd6a437,r);
            pale=mixColor(0x6f4333,0xe4ad61,r);
            if(y<.33f)pale=mixColor(0x80624c,0xdca669,r);
        }
        return shade(mixColor(green,pale,sand),.95f+.09f*noise(7*x,7*z));
    }
};
}
