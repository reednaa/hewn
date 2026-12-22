#pragma once
#include "PageManager.hpp"

namespace sw {
// Metal storage is immutable once submitted. Replacing a buffer is safe even
// if an earlier drawable still references the previous generation.
struct ValleyDraw {
    using P=PageManager;
    struct Page {
        Geometry coarse,full;
        std::map<int,Geometry> edits;
        Bounds box;
        int revision=0;
        // Keep the existing Voronoi triangles, including their material,
        // order and normals. Only submit visible runs of complete panels.
        void detail(id<MTLDevice> device,const Mesh& mesh){
            full.set(device,mesh);
            auto& panels=full.batches.groups;
            panels.resize(P::panels);
            for(int i=0;i<P::panels;i++){
                int first=i*P::vertices;
                Bounds bounds;
                for(int j=first;j<first+P::vertices;j++)bounds.include(mesh.v[j]);
                panels[i]={bounds,first,P::vertices};
            }
        }
    };
    PageManager manager;
    std::vector<Page> pages;
    V2 eye{};
    int center=0;
    void reset(id<MTLDevice> device,const World& w){
        manager={};pages.clear();
        if(!w.terrain)return;
        manager.generator=w.terrain;
        pages.resize(P::count);
        Bed::parallel(P::count,[&](int,int first,int end){
            for(int i=first;i<end;i++){
                auto& p=pages[i];
                auto m=P::distant(*w.terrain,i);
                for(auto& v:m.v)p.box.include(v);
                p.box.lo-=V3{.08f,1.5f,.08f};p.box.hi+=V3{.08f,1.5f,.08f};
                p.coarse.set(device,m);
            }
        });
        int start=P::index(w.spawn.p.xz);
        std::vector<int> warm;
        for(int i=0;i<P::count;i++)if(P::range(i,start)<=1)warm.push_back(i);
        Bed::parallel(int(warm.size()),[&](int,int first,int end){
            for(int j=first;j<end;j++){
                int i=warm[j];
                pages[i].detail(device,P::fine(*w.terrain,i));manager.queued[i]=true;
            }
        });
    }
    void focus(id<MTLDevice> device,const Bed& b,V2 p){
        eye=p;center=P::index(p);
        manager.prepare(p,[&](int id,const Mesh& m){pages[id].detail(device,m);});
        for(int i=0;i<P::count;i++){
            auto& page=pages[i];
            if(page.revision!=b.revision){
                bool dirty=false;
                for(int k=0;k<P::panels;k++)if(b.stamps[P::patch(i,k)]>page.revision){dirty=true;break;}
                if(dirty)page.coarse.set(device,P::distant(*b.terrain,i,&b));
                page.revision=b.revision;
            }
            if(!page.full.count)continue;
            if(P::distance2(p,i)>sq(17.f)){
                page.full={};page.edits.clear();manager.queued[i]=false;continue;
            }
            if(P::range(i,center)>1)continue;
            for(int k=0;k<P::panels;k++){
                int stamp=b.stamps[P::patch(i,k)];
                if(!stamp)continue;
                auto& geom=page.edits[k];
                if(stamp==geom.revision)continue;
                Mesh m;P::panel(m,*b.terrain,i,k,&b);
                geom.set(device,m);geom.revision=stamp;
                for(auto& v:m.v)page.box.include(v);
            }
        }
    }
    void draw(id<MTLRenderCommandEncoder> encoder,const Frustum* view)const{
        for(int i=0;i<P::count;i++){
            auto& p=pages[i];
            if(view&&!view->sees(p.box))continue;
            if(!p.full.count||P::distance2(eye,i)>sq(7.5f)){p.coarse.draw(encoder);continue;}
            if(p.edits.empty()){p.full.draw(encoder,view);continue;}
            int start=0;
            auto send=[&](int end){
                if(start>=end)return;
                [encoder setVertexBuffer:p.full.vertices offset:0 atIndex:0];
                [encoder drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:start*P::vertices vertexCount:(end-start)*P::vertices];
            };
            for(auto& [k,geom]:p.edits){send(k);geom.draw(encoder);start=k+1;}
            send(P::panels);
        }
    }
};
}
