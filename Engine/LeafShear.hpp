#pragma once
#include "LeafGeometry.hpp"
#include "FoliageContact.hpp"
#include "WoodDebris.hpp"

namespace sw::botany {

// The folded blade has a material coordinate along its vein. A uniform
// row of sites gives a Voronoi interface between consecutive fibres.
// A physical cut partitions every intersected facet on that interface.
// Offsets, velocities and pigment are interpolated on the original skin.
struct LeafShear {
    using Point=FoliageContact::Point;
    struct Sample {
        V3 p,n;
        V3 rgb;
        Point state;
        V2 uv;
        float at,flex;
    };
    static int sites(const TreeLimb& l){
        return std::clamp(int(ceilf(simd_distance(l.a,l.b)/.0025f)),1,65536);
    }
    static int end(const TreeLimb& l){
        return std::max(1,int(lroundf(l.u1*sites(l))));
    }
    static void identify(WoodChip& part,int first,int end){
        part.atoms.reserve(end-first);
        for(int id=first;id<end;id++)part.atoms.push_back(id);
    }
    // Reproject the point of impact through the current bend. The same
    // point may lie a long way from the undeformed material in the wind.
    static float locate(const Sample* v,V3 hit,float& best,float prior){
        V3 a=v[0].p+v[0].state.shift;
        V3 b=v[1].p+v[1].state.shift-a,c=v[2].p+v[2].state.shift-a;
        V3 n=cross(b,c);
        float h=simd_dot(n,n);
        if(h<1.e-18f)return prior;
        V3 q=hit-a;
        float x=saturate(simd_dot(cross(q,c),n)/h);
        float y=saturate(simd_dot(cross(b,q),n)/h);
        float sum=std::max(1.f,x+y);
        x/=sum;y/=sum;
        float d=simd_length_squared(q-b*x-c*y);
        if(d>=best)return prior;
        best=d;
        return v[0].at*(1-x-y)+v[1].at*x+v[2].at*y;
    }
    static Sample interpolate(const Sample& a,const Sample& b,float limit){
        // Always traverse a shared edge in the same order so the two
        // incident triangles meet at exactly the same material point.
        if(a.at>b.at)return interpolate(b,a,limit);
        float t=saturate((limit-a.at)/(b.at-a.at));
        if(t==0)return a;
        if(t==1)return b;
        return {blend(a.p,b.p,t),unit(blend(a.n,b.n,t)),blend(a.rgb,b.rgb,t),
                {blend(a.state.shift,b.state.shift,t),blend(a.state.velocity,b.state.velocity,t)},
                blend(a.uv,b.uv,t),limit,blend(a.flex,b.flex,t)};
    }
    struct Half {
        Mesh mesh;
        FoliageContact::Seam state;
        double area=0;
        void clip(const Sample* tri,float limit,bool loose){
            Sample vertices[4];
            int count=0;
            auto inside=[&](const Sample& v){return loose?v.at>limit:v.at<=limit;};
            for(int k=0;k<3;k++){
                auto& a=tri[(k+2)%3];
                auto& b=tri[k];
                if(inside(a)!=inside(b))vertices[count++]=interpolate(a,b,limit);
                if(inside(b))vertices[count++]=b;
            }
            for(int j=2;j<count;j++){
                auto& a=vertices[0];auto& b=vertices[j-1];auto& c=vertices[j];
                float area2=simd_length(cross(b.p-a.p,c.p-a.p));
                if(area2<=1.e-12f)continue;
                area+=.5*area2;
                for(int k:{0,j-1,j}){
                    const auto& v=vertices[k];
                    V3 p=v.p+(loose?v.state.shift:V3{});
                    C color=surface(hex(v.rgb),v.uv.x,v.uv.y);
                    mesh.v.emplace_back(p,v.n,color,loose?uint32_t(Leaf):wind(Leaf,v.flex));
                    if(!loose)state.values.push_back(v.state);
                }
            }
        }
    };
    // A cut at the attachment itself falls back to the normal stalk tear.
    static bool divide(Mesh& m,int k,const FoliageContact& leaves,
                       const FoliageContact::Touch& h,WoodChip& chip,FoliageContact::Seam& seam){
        auto& l=m.limbs[k];
        if(l.role!=TreeRole::Foliage||l.milligrams()<2||end(l)<3||
           (m.v[l.first].albedo>>24)==0)return false;
        auto old=leaves.capture(l.uid);
        if(old.values.size()!=l.count)return false;
        V3 point=shaping::inversePoint(h.pose,h.hit.point);
        float best=INFINITY,along=0;
        std::vector<Sample> strip;
        strip.reserve(l.count);
        for(uint32_t j=0;j<l.count;j++){
            auto& v=m.v[l.first+j];
            auto p=shaping::xyz(v);
            strip.push_back({p,shaping::normal(v),rgb(v.albedo),old.values[j],tissue(v.albedo),
                treeparts::projection(l,p),float((v.attrs>>8)&255)/255.f});
            if(j%3==2)along=locate(strip.data()+j-2,point,best,along);
        }
        int total=sites(l),prior=end(l);
        int index=std::clamp(int(lroundf(along*total)),0,prior-1);
        if(!index)return false;
        float limit=float(index)/total;
        Half base,tip;
        for(uint32_t j=0;j<l.count;j+=3){
            base.clip(strip.data()+j,limit,false);
            tip.clip(strip.data()+j,limit,true);
        }
        if(base.area<1.e-9||tip.area<1.e-9)return false;
        int mg=std::clamp(int(lround(l.milligrams()*tip.area/(base.area+tip.area))),1,int(l.milligrams()-1));
        chip.milligrams=mg;
        chip.origin=m.treeId;chip.uid=l.uid;
        chip.foliage=true;
        chip.pose=h.pose;
        chip.shape=std::move(tip.mesh);
        identify(chip,index,prior);
        int change=int(base.mesh.v.size())-int(l.count);
        auto at=m.v.erase(m.v.begin()+l.first,m.v.begin()+l.first+l.count);
        m.v.insert(at,base.mesh.v.begin(),base.mesh.v.end());
        l.count=uint32_t(base.mesh.v.size());
        l.setMass(l.milligrams()-mg);
        l.u1=limit;
        for(size_t i=k+1;i<m.limbs.size();i++)
            m.limbs[i].first=uint32_t(int(m.limbs[i].first)+change);
        base.state.uid=l.uid;
        seam=std::move(base.state);
        return true;
    }
};
}
