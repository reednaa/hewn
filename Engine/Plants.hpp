#pragma once
#include "LeafGeometry.hpp"
namespace sw {
// Each canopy consists of separate leaves, with air between them. A
// branch carries its actual attachments when it breaks or enters a roof.
// The crown has a private stream so changing leaf density cannot move the
// next tree or alter this tree's woody growth.
inline void crown(Mesh& g,RNG& growth,V3 p,V3 rad,C color,int sprays,int detail,
                  V3 out,int parent,V3 joint){
    RNG r{hash32(growth.seed^0x28647a6u)};
    growth.skip(2+7*detail+9*sprays);
    bool pine=simd_length_squared(out)>.01f;
    int count=sprays<=4?11:sprays<=13?18:sprays<=27?24:32;
    float turn=r.f()*tau;
    for(int i=0;i<count;i++){
        float angle=turn+2.3999632f*i+r.range(-.24f,.24f);
        V3 n=radial(angle);
        float h=blend(pine?-.66f:-.74f,pine?.64f:1.f,(i+r.f())/count);
        V3 dir=n*sqrtf(1-h*h)+Y*h;
        if(pine)dir+=out*.235f-Y*.12f;
        float scale=r.range(.78f,1.22f);
        V3 end=p+dir*rad*scale;
        float size=simd_length(rad)*.57735f;
        V3 side=unit(cross(n,Y)+Y*r.range(-.64f,.64f));
        float width=size*r.range(pine?.064f:.132f,pine?.145f:.247f);
        float span=r.range(pine?.59f:.43f,pine?.89f:.71f);
        if(sprays<=4){width*=1.42f;span*=1.17f;}
        V3 attach=joint;
        if(pine&&g.treeId&&parent>=0){
            const auto& limb=g.limbs[parent];
            if(limb.role==TreeRole::Branch||limb.role==TreeRole::Extension){
                float reach=std::min(.49f,.64f*size/std::max(.04f,simd_distance(limb.a,limb.b)));
                attach=blend(joint,limb.a,reach*random2(i,73,r.seed));
            }
        }
        V3 start=blend(attach,end,1-std::min(.96f,span))+Y*(size*r.range(.032f,.16f));
        V3 across=side*width;
        float brightness=r.range(.82f,1.18f)+.206f*h;
        C tint=shade(color,brightness);
        float curl=width*r.range(.21f,.57f);
        botany::leaf(g,parent,attach,start,end,across,curl,tint,r.seed,pine);
    }
}
inline void pine(Mesh& g,RNG& r,V3 base,float h,C c,int quality=1){
    V3 dir=radial(r.range(0,1.45));
    C bark=shade(0x76503c,r.range(.72f,1.1f));
    float width=h*r.range(.025f,.039f);
    V3 elbow=base+Y*h*.48f+dir*(.035f*h);
    V3 peak=base+Y*h+dir*(.121f*h);
    int lower=treeparts::rod(g,-1,TreeRole::Trunk,base-Y*width*2.7f,elbow,width*1.32f,width*.81f,7,bark);
    int upper=treeparts::rod(g,lower,TreeRole::Trunk,elbow,peak,width*.88f,width*.05f,6,bark);
    if(quality>1){
        // Even the lowest reachable felling cut must leave all roots
        // attached to the stump. Establish that junction while growing.
        V3 collar=base+Y*std::min(.30f,width*1.3f);
        for(int i=0;i<6;i++){
            V3 n=radial(i*1.05f+r.range(-.25f,.25f));
            treeparts::rod(g,lower,TreeRole::Root,collar,base+(n*r.range(2,4)-Y*.8f)*width,width*.84f,.01f,5,bark);
        }
    }
    float angle=r.f()*tau;
    int count=quality==0?6:quality==1?10:16;
    for(int i=0;i<count;i++){
        float f=i/float(count);
        V3 n=radial(angle+i*2.4f);
        V3 a=blend(elbow,peak,f*.9f-.12f);
        float len=h*(1.f-.51f*f)*r.range(.151f,.257f);
        V3 b=a+n*len+Y*(h*r.range(.015f,.061f));
        V3 sprout=blend(a,b,.53f);
        V3 bud=blend(a,b,.89f)+Y*h*.028f;
        int trunk=a.y<elbow.y?lower:upper;
        int limb,end;
        if(quality){
            limb=treeparts::rod(g,trunk,TreeRole::Branch,a,sprout,width*(.42f-.19f*f),width*.207f,5,bark);
            end=treeparts::rod(g,limb,TreeRole::Extension,sprout,bud,width*.223f,width*.04f,4,bark);
        }else limb=end=treeparts::rod(g,trunk,TreeRole::Branch,a,bud,width*.51f,0,3,bark);
        float size=r.range(.09f,.151f)*h*(1.f-.31f*f);
        C leaf=shade(c,r.range(.82f,1.06f)*(.78f+f*.41f));
        crown(g,r,bud,V3{size,size*r.range(.54f,.92f),size},leaf,quality==2?36:quality==1?12:1,6,n,end,bud);
        if(quality>1){
            for(int j=0;j<3;j++){
                V3 pos=sprout+radial(angle+2*j+f)*size*.57f+Y*.024f*h;
                V3 scale=V3{.745f,.48f,.73f}*size;
                crown(g,r,pos,scale,shade(leaf,r.range(.87f,1.11f)),12,5,n,limb,sprout);
            }
        }
    }
    crown(g,r,peak,V3{.114f,.123f,.114f}*h,shade(c,1.19f),quality?32:4,6,dir,upper,peak);
}
}
