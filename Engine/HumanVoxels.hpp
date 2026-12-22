#pragma once
#include "HumanArt.hpp"

namespace sw::anatomy {

// One local-space page table per section. A nonzero entry is an offset
// into the same array, addressing an 8 x 8 x 8 block of two-mm cells.
// Empty blocks consume one word. Interior tissue is queried procedurally
// by the collision solver and does not require a dense render volume.
struct HumanVoxels {
    static constexpr float pitch=Human::pitch;
    static constexpr int tile=8;
    enum Layer {Clothes,Anatomy,BloodView};
    V3 lower{},size{};
    std::vector<uint32_t> data;
    int occupied=0;
    void start(int part,const Mesh& source){
        V3 lo=-sections()[part].bounds,hi=-lo;
        for(auto& v:source.v){
            auto p=shaping::xyz(v);
            lo=simd_min(lo,p);hi=simd_max(hi,p);
        }
        float page=pitch*tile;
        for(int i=0;i<3;i++){
            lower[i]=floorf((lo[i]-pitch)/page)*page;
            size[i]=ceilf((hi[i]+pitch-lower[i])/page);
        }
        data.assign(int(size.x*size.y*size.z),0);
        occupied=0;
    }
    void write(int x,int y,int z,uint32_t value){
        if(unsigned(x)>=unsigned(size.x)*8||unsigned(y)>=unsigned(size.y)*8||unsigned(z)>=unsigned(size.z)*8)return;
        int index=(x>>3)+int(size.x)*((y>>3)+int(size.y)*(z>>3));
        unsigned offset=data[index];
        if(!offset){
            data[index]=offset=unsigned(data.size());
            data.resize(offset+512);
        }
        auto& cell=data[offset+(x&7)+8*(y&7)+64*(z&7)];
        if(!cell)++occupied;
        cell=value;
    }
    // Preserve the source normal for lighting on small or distant cells.
    // The high byte stores a quantized octahedral normal or a vessel tag.
    static uint32_t normal(V3 n){
        V3 a=simd_abs(n);
        V2 p=n.xy/std::max(.00001f,a.x+a.y+a.z);
        if(n.z<0)p=(1-simd_abs(p.yx))*V2{p.x<0?-1.f:1.f,p.y<0?-1.f:1.f};
        return uint32_t(roundf(p.x*7)+7)+15*uint32_t(roundf(p.y*7)+7);
    }
    void rasterize(const Mesh& source){
        for(size_t i=0;i<source.v.size();i+=3){
            auto* t=&source.v[i];
            V3 a=(shaping::xyz(t[0])-lower)/pitch;
            V3 b=(shaping::xyz(t[1])-lower)/pitch;
            V3 c=(shaping::xyz(t[2])-lower)/pitch;
            V3 n=cross(b-a,c-a),m=simd_abs(n);
            int z=m.x>m.y?0:1;if(m.z>m[z])z=2;
            if(m[z]<1.e-6f)continue;
            int x=(z+1)%3,y=(z+2)%3;
            V3 lo=simd_min(a,simd_min(b,c)),hi=simd_max(a,simd_max(b,c));
            uint32_t value=(t->albedo&0xffffffu)|(normal(shaping::normal(*t))<<24);
            // Project on the widest plane. Half-cell edge tests include
            // cells touched by seams between differently oriented faces.
            auto edge=[&](V3 p,V3 q){
                float u=(p[y]-q[y])/n[z],v=(q[x]-p[x])/n[z];
                return V3{u,v,-p[x]*u-p[y]*v+.501f*(fabsf(u)+fabsf(v))};
            };
            auto ab=edge(a,b),bc=edge(b,c),ca=edge(c,a);
            for(int j=int(lo[y]);j<=int(hi[y]);j++)for(int k=int(lo[x]);k<=int(hi[x]);k++){
                V3 uv={k+.5f,j+.5f,1.f};
                if(simd_dot(ab,uv)<0||simd_dot(bc,uv)<0||simd_dot(ca,uv)<0)continue;
                float h=a[z]-((uv.x-a[x])*n[x]+(uv.y-a[y])*n[y])/n[z];
                int p[3];p[x]=k;p[y]=j;
                float dz=.5f*(m[x]+m[y])/m[z];
                for(p[z]=int(h-dz);p[z]<=int(h+dz);++p[z])write(p[0],p[1],p[2],value);
            }
        }
    }
    enum VesselLayer {Supply,Return,Bed,LeftPump,RightPump,Pulmonary};
    void vessel(V3 a,V3 b,float r,VesselLayer lane,float along=0){
        V3 d=b-a;
        float length=simd_length(d);
        if(length<.00001f)return;
        V3 axis=d/length;
        int count=int(ceilf(length/.008f));
        for(int i=0;i<count;i++){
            V3 l=a+d*(float(i)/count),h=a+d*(float(i+1)/count);
            V3 low=(simd_min(l,h)-r-lower)/pitch,high=(simd_max(l,h)+r-lower)/pitch;
            for(int z=int(low.z);z<=int(high.z);z++)for(int y=int(low.y);y<=int(high.y);y++)
                for(int x=int(low.x);x<=int(high.x);x++){
                    V3 p=lower+V3{x+.5f,y+.5f,z+.5f}*pitch-a;
                    float u=std::clamp(simd_dot(p,axis),0.f,length);
                    float depth=simd_length_squared(p-u*axis)/sq(r);
                    if(depth>1)continue;
                    // Axial distance in mm and normalized radial area.
                    write(x,y,z,(uint32_t(240+lane)<<24)|(uint32_t(depth*255)<<16)|uint32_t((along+u)*1000));
                }
        }
    }
    void vessels(int part,bool detail){
        auto& shape=sections()[part];
        auto& rings=shape.rings;
        if(detail){
            // Small branching vessels follow the taper. Alternate outward
            // and return branches, with short transverse capillary beds.
            int count=part<=Hips?14:part>=LThigh&&part<=RCalf?10:6;
            float top=rings.back().y-.006f,base=rings.front().y+.006f;
            int steps=std::max(3,int((top-base)/.035f));
            for(int i=0;i<count;i++){
                float angle=tau*i/count;
                V3 last{};float distance=0;
                for(int j=0;j<=steps;j++){
                    float t=float(j)/steps;
                    auto r=shape.slice(blend(top,base,i%2?1-t:t));
                    float a=angle+.09f*sinf(9*t+2*i),depth=.70f+.10f*sinf(5*t+i);
                    V3 p={r.x*depth*cosf(a),r.y,r.back+r.z*depth*sinf(a)};
                    if(j){
                        vessel(last,p,.002f,i%2?Return:Supply,distance);
                        distance+=simd_distance(last,p);
                    }
                    if((j+i)%3==0){
                        V3 at={p.x*.33f,r.y,r.back+(p.z-r.back)*.33f};
                        vessel(i%2?p:at,i%2?at:p,.00155f,Bed);
                    }
                    last=p;
                }
            }
            for(auto& t:shape.paths)if(t.type==Skin)vessel(t.a,t.b,.002f,Bed);
            if(part>=LFoot)for(int j=-2;j<=2;j++)
                vessel(V3{j*.008f,.034f,.074f},V3{j*.019f,-.014f,-.108f},.0022f,Bed);
        }
        for(auto& t:shape.paths)if(t.type==Vessel){
            bool forward=part==Neck||part==Hips;
            vessel(forward?t.a:t.b,forward?t.b:t.a,t.radius,Supply);
        }
        for(auto& t:shape.veins)vessel(t.a,t.b,t.radius,Return);
        if(part==Chest){
            for(float side:{-1.f,1.f}){
                vessel(V3{-.016f,.089f,.034f},V3{side*.164f,.090f,-.008f},.0055f,Supply);
                vessel(V3{-.008f,-.006f,-.041f},V3{side*.091f,.001f,.002f},.008f,Pulmonary);
                vessel(V3{side*.091f,.001f,.002f},V3{-.050f,-.029f,-.040f},.006f,Supply);
            }
            vessel(V3{-.044f,-.032f,-.044f},V3{-.016f,.09f,.034f},.009f,Supply);
            vessel(V3{.018f,.069f,.022f},V3{-.014f,-.025f,-.045f},.008f,Return);
            if(detail){
                vessel(V3{-.025f,-.013f,-.048f},V3{-.050f,-.064f,-.050f},.028f,LeftPump);
                vessel(V3{-.007f,-.012f,-.043f},V3{-.019f,-.054f,-.057f},.024f,RightPump);
            }
        }
    }
    void bake(const Human& body,int part,Layer layer,bool grasp,Mesh& source){
        Figure figure{source,body,{}};
        if(layer==Clothes)figure.exterior(part,grasp);
        if(layer==Anatomy)figure.anatomyView(part,sections()[part]);
        start(part,source);
        rasterize(source);
        if(layer!=Clothes)vessels(part,layer==BloodView);
    }
};
}
