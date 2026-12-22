#pragma once
#include "Tool.hpp"
#include "Gear.hpp"
namespace sw {
inline void toolMesh(Mesh& g,const Shovel& tool,ArtifactRef implement={}){
    if(tool.equipped){
        Pose pose=tool.pose;
        V3 right=pose.right,forward=pose.ahead(),up=pose.normal();
        auto point=[&](float x,float s,float y){
            return blend(pose.heel,pose.tip,s)+right*x+up*y;
        };
        auto blade=[&](float x,float s){
            float w=tool.width*.5f*(.817f+.183f*s);
            float f=s*(1.f-.121f*sq(x))+.066f*sq(x)*(1.f-s);
            float h=.048f*sq(x)*(1.22f-.63f*s)+.023f*sq(1.f-s);
            h+=.016f*sq(1.f-s)*expf(-sq(x*4.f));
            return point(x*w,f,h);
        };
        if(tool.primitive){
            if(implement){
                auto frame=shaping::along(pose.tip-forward*tool.tipOffset,forward,right);
                shaping::rigid(g,implement->shape,frame);
            }
        }else{
        constexpr int slices=14,bands=8;
        C edge=0xe0ede6;
        auto faceMat=Steel;
        for(int i=0;i<slices;i++){
            float l=i*(2.f/slices)-1.f,r=l+2.f/slices;
            for(int j=0;j<bands;j++){
                float s=float(j)/bands,t=float(j+1)/bands;
                V3 a=blade(l,s),b=blade(r,s),c=blade(r,t),d=blade(l,t);
                C tint=mixColor(0x5a6a78,0xabb7b3,s*.47f+.25f*random2(i,j));
                g.quad(a,b,c,d,tint,faceMat);
                g.quad(d-up*.007f,c-up*.007f,b-up*.007f,a-up*.007f,0x52555c,faceMat);
                if(i==0||i==slices-1){
                    V3 e=i==0?a:b,f=i==0?d:c;
                    g.rod(e,f,.006f,.005f,5,edge,faceMat);
                }
                if(j==bands-1){
                    V3 a0=blade(l,.93f),b0=blade(r,.93f);
                    g.quad(a0+up*.001f,b0+up*.001f,c+up*.001f,d+up*.001f,edge,faceMat);
                    g.quad(d,c,c-up*.007f,d-up*.007f,edge,faceMat);
                }
                if(!j)g.quad(b,a,a-up*.007f,b-up*.007f,edge,faceMat);
            }
        }
        // Riveted socket, ferrule and a hardwood shaft.
        V3 mount=point(0,.181f,.025f);
        V3 shaft=unit(-forward+up*.253f+right*.12f);
        auto along=[&](float d){return mount+shaft*d;};

        g.rod(mount,along(.237f),.044f,.029f,12,0x526372,Steel);
        g.rod(along(.192f),along(1.522f),.027f,.023f,12,0xb96529,Handle);
        for(float f:{.191f,.222f,.246f}){
            g.rod(along(f),along(f+.018f),.032f,.032f,12,0xe2ad58,Steel);
        }
        for(float s:{-.071f,.071f}){
            V3 b=point(s,.139f,.024f);
            g.rod(b-up*.012f,b+up*.01f,.011f,.009f,6,0xd4e0dc,Steel);
        }
        for(int j=0;j<13;j++){
            float f=.414f+j*.0127f;
            g.rod(along(f),along(f+.013f),.03f,.0285f,10,j%3?0x673320:0x84472d,Handle);
        }
        }
        if(auto amount=tool.load.volume()){
            // A deterministic packing on the blade shrinks with the remaining load.
            RNG r{28391};
            float filled=float(amount)/tool.capacity;
            C tint=tool.load.tint();
            for(int i=0;i<136;i++){
                V2 q=r.disk();
                float h=std::max(0.f,1.f-simd_length_squared(q));
                float s=(.44f+q.y*.424f)*(1-tool.tilt*.293f)+tool.tilt*.278f;
                float x=q.x*(.85f-.43f*tool.tilt)-tool.tilt*.47f;
                float radius=std::min(1.f,tool.width/.35f)*r.range(.016f,.051f)*sqrtf(std::min(1.f,filled*2.2f));
                V3 base=tool.primitive?point(x*tool.width*.5f,s,.027f+h*.042f*filled):blade(x,s)+up*(h*.088f*filled+.004f);
                if(h<(.62f-filled))continue;
                g.stone(r,base,V3{1.03f,.91f,1.37f}*radius,shade(tint,r.range(.66f,1.23f)),5,.27f,Loose);
            }
        }
    }
    for(auto& p:tool.parcels){
        RNG r{p.seed};
        C color=shade(p.matter.tint(),r.range(.79f,1.23f));
        g.stone(r,p.p,V3{1.21f,.96f,1.17f}*p.radius,color,5,.22f,Loose);
    }
}
}
