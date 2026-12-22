#pragma once
#include "Anatomy.hpp"

namespace sw::anatomy {

// Keep the original packet IDs for saves and the initial regional volumes.
// HumanVoxels renders at the tissue pitch. After initialization, the circuit
// tracks each packet's current location independently of this seed layout.
inline const BloodGrid& circulation(){
    static const BloodGrid layout=[]{
        BloodGrid g(.011f);
        BloodGrid::Builder make{g};
        for(int k=0;k<Parts;k++){
            auto& s=sections()[k];
            auto inside=[&](V3 p){
                auto t=s.at(p);
                return t!=Air&&t!=Skin&&t!=Bone&&t!=Spinal;
            };
            for(auto& t:s.paths)if(t.type==Vessel){
                make.branch(k,t.a,t.b,true,inside);
                for(float side:{-1.f,1.f})make.branch(k,t.a+X*(side*.009f),t.b+X*(side*.009f),false,inside);
            }
            for(auto& o:s.organs)if(o.type==Heart||o.type==Liver||o.type==LeftLung||o.type==RightLung){
                int n=int(ceilf(o.radii.y/g.pitch));
                for(int j=-n;j<=n;j++){
                    float y=j*g.pitch;
                    for(int i=-7;i<=7;i++)for(int l=-7;l<=7;l++){
                        V3 d={i*g.pitch,y,l*g.pitch};
                        if(simd_length_squared(d/o.radii)>.90f)continue;
                        if(o.type!=Heart&&hash32((j+13)*900+(i+7)*21+(l+7))%10)continue;
                        make.add(k,o.center+d,o.type==Heart,inside);
                    }
                }
            }
            // Split into longitudinal branches with smaller transverse
            // connections. Sample the actual tapered cross section.
            int count=k<=Hips?14:k>=LThigh&&k<=RCalf?10:6;
            int layers=int((s.rings.back().y-s.rings.front().y)/g.pitch);
            for(int i=0;i<count;i++){
                V3 last{};
                for(int j=1;j<=layers;j++){
                    auto r=s.slice(s.rings.front().y+j*g.pitch);
                    float t=tau*i/count+.13f*sinf(j*.23f+i*2);
                    float width=(i%3==0?.51f:.77f);
                    V3 p={r.x*width*cosf(t),r.y,r.back+r.z*width*sinf(t)};
                    if(j>1)make.branch(k,last,p,false,inside);
                    if((j+3*i)%7==0)make.branch(k,p,V3{p.x*.18f,r.y-g.pitch,r.back},false,inside);
                    last=p;
                }
            }
            if(k==LHand||k==RHand)for(auto& t:s.paths)if(t.type==Skin)
                make.branch(k,t.a,t.b,false,[&](V3 p){return s.at(p)!=Air;});
            if(k==Chest)for(float x:{-1.f,1.f})
                make.branch(k,V3{-.016f,.098f,.032f},V3{x*.170f,.094f,0},true,inside);
            if(k==LFoot||k==RFoot)for(int i=-2;i<=2;i++)
                make.branch(k,V3{i*.008f,.034f,.074f},V3{i*.019f,-.014f,-.115f},false,inside);
        }
        return g;
    }();
    return layout;
}

// Outward normal to the moving elliptical envelope, including end caps.
inline V3 skinNormal(int part,V3 p){
    auto& s=sections()[part];
    if(fabsf(p.y-s.rings.front().y)<.003f)return -Y;
    if(fabsf(p.y-s.rings.back().y)<.003f)return Y;
    auto r=s.slice(p.y);
    V3 normal={p.x/sq(r.x),0,(p.z-r.back)/sq(r.z)};
    return simd_length_squared(normal)>1.e-7f?unit(normal):-Z;
}
}
