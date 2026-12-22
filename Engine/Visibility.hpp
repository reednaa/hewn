#pragma once
#include "Mesh.hpp"

namespace sw {
struct Bounds {
    V3 lo{INFINITY,INFINITY,INFINITY},hi{-INFINITY,-INFINITY,-INFINITY};
    void include(V3 v){lo=simd_min(lo,v);hi=simd_max(hi,v);}
    void include(const Vertex& v){
        V3 p{v.x,v.y,v.z};
        include(p);
        if((v.attrs&255)==Wheel){
            // The study's wheel rotates about the axle, independent of wind.
            include(V3{1.35f-2.f,1.64f-2.f,v.z});
            include(V3{1.35f+2.f,1.64f+2.f,v.z});
        }
    }
};
struct Frustum {
    V3 eye;
    V3 plane[4],absolute[4];
    Frustum(V3 p,V3 f,V3 right,V3 top):eye(p){
        // Include the largest possible temporal jitter, even at 64 px.
        f*=1.02f;
        plane[0]=f+right; plane[1]=f-right;
        plane[2]=f+top;   plane[3]=f-top;
        for(int i=0;i<4;i++)absolute[i]=simd_abs(plane[i]);
    }
    bool sees(const Bounds& b)const{
        V3 mid=(b.lo+b.hi)*.5f-eye;
        V3 width=(b.hi-b.lo)*.5f+.082f;
        for(int i=0;i<4;i++)
            if(simd_dot(plane[i],mid)+simd_dot(absolute[i],width)<0)return false;
        return true;
    }
};
struct Cluster {
    Bounds bounds{};
    int start=0,count=0;
};
struct Batches {
    std::vector<Cluster> groups;
    // A stable counting sort by triangle centroid. The same buffer can be
    // submitted wholesale for a shadow, or in visible runs for a camera.
    void group(const Mesh& mesh, Vertex* result, bool supports){
        groups.clear();
        std::array<int,324> counts{},at{},map{};
        auto groupOf=[](const Vertex* v){
            int x=std::clamp(int(floorf((v[0].x+v[1].x+v[2].x)/12.f))+9,0,17);
            int z=std::clamp(int(floorf((v[0].z+v[1].z+v[2].z)/12.f))+11,0,17);
            return x+18*z;
        };
        for(size_t i=0;i<mesh.v.size();i+=3)counts[groupOf(&mesh.v[i])]+=3;
        int start=0;
        for(int k=0;k<int(counts.size());k++)if(counts[k]){
            at[k]=start;
            map[k]=int(groups.size());
            groups.push_back({{},start,counts[k]});
            start+=counts[k];
        }
        for(size_t i=0;i<mesh.v.size();i+=3){
            const auto *v=&mesh.v[i];
            int key=groupOf(v);
            auto& b=groups[map[key]].bounds;
            for(int j=0;j<3;j++){
                b.include(v[j]);
                result[at[key]++]=v[j];
            }
        }
        if(supports)for(auto& range:groups)range.bounds.lo.y-=1.2f;
    }
    template<class F>void visit(const Frustum& view,F submit)const{
        int first=0,n=0;
        for(auto& range:groups){
            if(!view.sees(range.bounds)){
                if(n)submit(first,n);
                n=0;
            }else{
                if(!n)first=range.start;
                n+=range.count;
            }
        }
        if(n)submit(first,n);
    }
};
}
