#pragma once
#include "Mesh.hpp"
#include <dispatch/dispatch.h>
#include <array>
#include <cstring>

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
    // One side plane per NEON lane. The same four tests cover both the
    // perspective camera and the orthographic, camera-independent sun map.
    V4 x,y,z,absX,absY,absZ;
    float offset;
    Frustum(V3 center,V3 forward,V3 right,V3 top,float extent=0.f,
            V4 clip=V4{1.02f,1.02f,1.02f,1.02f}):eye(center),offset(extent){
        // Include the largest possible temporal jitter, even at 64 px.
        auto planes=[&](float f,float r,float t){return f*clip+V4{r,-r,t,-t};};
        x=planes(forward.x,right.x,top.x);
        y=planes(forward.y,right.y,top.y);
        z=planes(forward.z,right.z,top.z);
        absX=simd_abs(x);absY=simd_abs(y);absZ=simd_abs(z);
    }
    static Frustum sunlight(V3 center,V3 right,V3 top){
        // bedPos in World.metal uses the same two projection axes. Never
        // reject casters along the light direction, even behind the camera.
        return Frustum(center,V3{},right,top,1.f);
    }
    bool sees(const Bounds& b)const{
        V3 mid=(b.lo+b.hi)*.5f-eye;
        V3 width=(b.hi-b.lo)*.5f+.082f;
        V4 distance=x*mid.x+y*mid.y+z*mid.z;
        V4 radius=absX*width.x+absY*width.y+absZ*width.z;
        return !simd_any(distance+radius < -offset);
    }
};
struct Cluster {
    Bounds bounds{};
    int start=0,count=0;
};
struct Batches {
    std::vector<Cluster> groups;
    template<class F>static void parallel(size_t jobs,F task){
        if(jobs==1){task(0);return;}
        if(jobs)dispatch_apply_f(jobs,DISPATCH_APPLY_AUTO,&task,[](void* context,size_t i){
            (*static_cast<const F*>(context))(i);
        });
    }
    void bound(const Vertex* vertices,bool supports){
        parallel(groups.size(),[&](size_t i){
            auto& range=groups[i];
            Bounds box;
            for(int j=range.start;j<range.start+range.count;j++)box.include(vertices[j]);
            if(supports)box.lo.y-=1.2f;
            range.bounds=box;
        });
    }

    // Stable counting sort directly into the fixed and anchored GPU buffers.
    // A rock edit can republish every prop at once. Classify each triangle
    // once and prefix the per-worker counts in source order, so workers
    // write nonoverlapping ranges with the same tie order as a serial sort.
    static void group(const Mesh& mesh,Batches& fixed,Batches* anchors,
                      const auto& classify,const auto& allocate){
        static constexpr int bins=64*64;
        using Counts=std::array<int,2*bins>;
        size_t triangles=mesh.v.size()/3;
        size_t jobs=std::min<size_t>(8,(triangles+4095)/4096);
        std::vector<Counts> offsets(jobs);
        std::vector<uint16_t> keys(triangles);
        parallel(jobs,[&](size_t job){
            auto& counts=offsets[job];
            for(size_t i=triangles*job/jobs;i<triangles*(job+1)/jobs;i++){
                const auto* v=mesh.v.data()+3*i;
                int kind=classify(*v);
                if(kind<0){keys[i]=UINT16_MAX;continue;}
                int x=std::clamp(int(floorf((v[0].x+v[1].x+v[2].x)/12.f))+32,0,63);
                int z=std::clamp(int(floorf((v[0].z+v[1].z+v[2].z)/12.f))+32,0,63);
                int bucket=x+64*z+kind*bins;
                keys[i]=bucket;
                counts[bucket]+=3;
            }
        });
        Vertex* out[2]{};
        for(int kind=0;kind<(anchors?2:1);kind++){
            auto& groups=(kind?anchors:&fixed)->groups;
            groups.clear();
            int count=0;
            for(int k=kind*bins;k<(kind+1)*bins;k++){
                int start=count;
                for(size_t j=0;j<jobs;j++){
                    int n=offsets[j][k];
                    offsets[j][k]=count;
                    count+=n;
                }
                if(count>start)groups.push_back({{},start,count-start});
            }
            out[kind]=allocate(kind,count);
        }
        parallel(jobs,[&](size_t job){
            auto& at=offsets[job];
            for(size_t i=triangles*job/jobs;i<triangles*(job+1)/jobs;i++){
                int key=keys[i];
                if(key==UINT16_MAX)continue;
                auto dst=out[key>=bins]+at[key];
                std::memcpy(dst,mesh.v.data()+3*i,3*sizeof(Vertex));
                at[key]+=3;
            }
        });
        fixed.bound(out[0],false);
        if(anchors)anchors->bound(out[1],true);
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
