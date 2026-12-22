#pragma once
#include "Blood.hpp"

namespace sw::bloodArt {

// Subtract an eight-sided channel from just the struck section, including
// clothes on that section. Clip straddling faces and retain their original
// normal and material. The bore walls run back into the severed tissue.
inline void puncture(Mesh& mesh,size_t first,const shaping::Frame& frame,const Blood::Opening& hole){
    V3 p=frame.point(hole.p),n=frame.direction(hole.n);
    V3 u=unit(cross(n,fabsf(n.y)<.9f?Y:X)),v=cross(n,u);
    float radius=std::clamp(.0028f+.0017f*sqrtf(hole.area),.004f,.013f);
    V3 plane[10]={n,-n};
    float limit[10]={.048f,.011f};
    for(int i=0;i<8;i++){
        float t=tau*i/8;
        plane[i+2]=u*cosf(t)+v*sinf(t);
        limit[i+2]=radius*(.88f+.20f*Blood::random(i+51));
    }
    Mesh out;
    float front=0;
    for(size_t i=first;i+2<mesh.v.size();){
        auto* src=mesh.v.data()+i;
        i+=3;
        V3 a[16],b[16],c[16];
        for(int j=0;j<3;j++)a[j]=shaping::xyz(src[j]);
        V3 lo=simd_min(a[0],simd_min(a[1],a[2])),hi=simd_max(a[0],simd_max(a[1],a[2]));
        if(simd_distance_squared(p,simd_clamp(p,lo,hi))>sq(.053f))continue;
        bool outside=false;
        for(int j=0;j<10;j++)if(simd_dot(a[0]-p,plane[j])>limit[j]&&
             simd_dot(a[1]-p,plane[j])>limit[j]&&simd_dot(a[2]-p,plane[j])>limit[j]){outside=true;break;}
        if(outside)continue;
        int count=3;
        size_t prior=out.v.size();
        for(int j=0;j<10&&count>=3;j++){
            int in=0,keep=0;
            for(int e=0;e<count;e++){
                V3 x=a[e],y=a[(e+1)%count];
                float d=simd_dot(x-p,plane[j])-limit[j],g=simd_dot(y-p,plane[j])-limit[j];
                if(d>0)b[keep++]=x;else c[in++]=x;
                if((d>0)!=(g>0)){
                    auto hit=blend(x,y,d/(d-g));
                    b[keep++]=hit;c[in++]=hit;
                }
            }
            for(int k=1;k+1<keep;k++)
                out.tri(b[0],b[k],b[k+1],src->albedo,src->attrs,shaping::normal(*src));
            count=in;std::copy_n(c,count,a);
        }
        if(count<3){out.v.resize(prior);continue;}
        for(int j=0;j<count;j++)front=std::max(front,simd_dot(a[j]-p,n));
        for(int k=0;k<3;k++)src[k]=mesh.v[mesh.v.size()-3+k];
        mesh.v.resize(mesh.v.size()-3);i-=3;
    }
    mesh.v.insert(mesh.v.end(),out.v.begin(),out.v.end());
    // A ragged lip around a recessed cavity, open to the blood channel.
    auto edge=[&](int i){
        float a=tau*(i%8+.5f)/8;
        return u*cosf(a)+v*sinf(a);
    };
    V3 top=p+n*(front+.001f),base=p-n*.009f;
    for(int j=0;j<8;j++){
        V3 a=edge(j)*radius,b=edge(j+1)*radius;
        mesh.quad(top+a*.82f,top+b*.82f,top+b*1.42f-n*.002f,top+a*1.42f-n*.002f,0xb21722,Loose);
        mesh.quad(base+a*.64f,base+b*.64f,top+b*.85f,top+a*.85f,0x6b0815,Loose);
        mesh.tri(base,base+a*.64f,base+b*.64f,0x390812,Loose);
    }
}

template<class FrameAt>
inline void inside(Mesh& mesh,const Blood& flow,const BloodGrid& grid,FrameAt frame,bool all){
    for(size_t i=0;i<grid.cells.size();i++){
        auto& c=grid.cells[i];
        auto state=flow.state.empty()?uint8_t(Blood::Wet):flow.state[i];
        if(state==Blood::Released||(!all&&!c.trunk&&state!=Blood::Trapped))continue;
        auto& f=frame(c.part);
        float phase=flow.beat-.44f*(.5f-c.p.y)-.03f*c.part;
        float pulse=sq(saturate(1-fabsf(phase-roundf(phase))*5));
        C color=state==Blood::Trapped?0x680d26:
            mixColor(c.trunk?0xed1d2d:0xa60f24,c.trunk?0xff7441:0xf03939,.82f*pulse+.14f*Blood::random(i));
        float r=grid.pitch*(c.trunk?.50f:.41f)*(1+.12f*pulse);
        mesh.box(f.point(c.p),f.x*r,f.y*r,f.z*r,color,Loose);
    }
}

template<class FrameAt>
inline void outside(Mesh& mesh,const Blood& flow,FrameAt frame,bool cutaway){
    for(auto& d:flow.drops){
        if(d.travel>0){
            if(cutaway){
                auto& f=frame(d.part);
                mesh.box(f.point(d.p),f.x*.0055f,f.y*.0055f,f.z*.0055f,0xff3428,Loose);
            }
            continue;
        }
        // Elongate the voxel along its velocity, keeping the cross section
        // narrower in the faster part of the jet.
        float speed=simd_length(d.v);
        auto f=shaping::along(d.p,speed>.001f?d.v:Y);
        float size=d.film?.0074f:.0049f+.0029f*Blood::random(d.seed);
        float stretch=1+std::min(1.65f,speed*.44f);
        float r=size/sqrtf(stretch);
        C tint=mixColor(0x940920,0xff2424,Blood::random(d.seed+632));
        mesh.box(d.p,f.x*r,f.y*(size*stretch),f.z*r,tint,Loose);
    }
    for(auto& s:flow.spots){
        float area=.0105f+.0038f*sqrtf(float(std::min(s.units,12)));
        float depth=.0013f+.00045f*std::min(7,s.units);
        V3 axis=radial(16.f*s.p.x+11.f*s.p.z);
        C tint=mixColor(0xd0111c,0x610819,saturate(.17f*s.units));
        mesh.box(s.p+Y*depth,axis*area,Y*(depth+.0015f),cross(axis,Y)*(area*.89f),tint,Loose);
    }
}
}
