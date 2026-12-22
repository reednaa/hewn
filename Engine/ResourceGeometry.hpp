#pragma once
#include "Mesh.hpp"

namespace sw {

// Draw everything in one buffer. A change regenerates just its own geometry.
// A spent source keeps an empty span, preserving all other source IDs.
class ResourceGeometry {
    struct Span {
        size_t first;
        bool solid;
        V3 lo{},hi{};
    };
    std::vector<Span> spans;
    std::vector<size_t> solids;
    Mesh scratch;

    size_t end(const Mesh& mesh,size_t id) const {
        return id+1<spans.size()?spans[id+1].first:mesh.v.size();
    }
    static V3 point(const Vertex& v) {return {v.x,v.y,v.z};}
    void bounds(const Mesh& mesh,size_t id) {
        auto& s=spans[id];
        size_t last=end(mesh,id);
        if (s.first==last) return;
        s.lo=s.hi=point(mesh.v[s.first]);
        for (size_t i=s.first+1;i<last;i++) {
            V3 p=point(mesh.v[i]);
            s.lo=simd_min(s.lo,p);
            s.hi=simd_max(s.hi,p);
        }
    }

public:
    template<class Visit>
    void overlaps(const Mesh& mesh,V3 lo,V3 hi,Visit visit)const{
        for(size_t i=0;i<spans.size();i++){
            const auto& s=spans[i];
            if(simd_any(lo>s.hi)||simd_any(hi<s.lo))continue;
            if(s.first<end(mesh,i))visit(int(i),int(s.first),int(end(mesh,i)));
        }
    }
    int first(int id)const{return int(spans.at(id).first);}
    size_t size() const {return spans.size();}
    void clear(Mesh& mesh) {
        mesh.v.clear();
        spans.clear();
        solids.clear();
    }
    template<class Emit>
    void append(Mesh& mesh,bool solid,Emit emit) {
        size_t id=spans.size();
        spans.push_back({mesh.v.size(),solid});
        emit(mesh);
        if (solid) solids.push_back(id);
        bounds(mesh,id);
    }
    template<class Emit>
    void replace(Mesh& mesh,size_t id,Emit emit) {
        size_t first=spans[id].first,last=end(mesh,id),old=last-first;
        scratch.v.clear();
        emit(scratch);
        auto& src=scratch.v;
        auto& dst=mesh.v;
        size_t next=src.size();
        std::copy_n(src.begin(),std::min(old,next),dst.begin()+first);
        if (next!=old) {
            if (next<old) dst.erase(dst.begin()+first+next,dst.begin()+last);
            else dst.insert(dst.begin()+last,src.begin()+old,src.end());
            for (size_t i=id+1;i<spans.size();i++) spans[i].first=spans[i].first-old+next;
        }
        bounds(mesh,id);
    }

    // Coarse rejection on the updated bounds, then exact segment contact
    // with the same triangles sent to the renderer.
    bool trace(const Mesh& mesh,V3 from,V3 to,V3& hit) const {
        V3 lo=simd_min(from,to),hi=simd_max(from,to),ray=to-from;
        float nearest=1.f;
        bool found=false;
        for (size_t id:solids) {
            const auto& s=spans[id];
            if (simd_any(lo>s.hi)||simd_any(hi<s.lo)) continue;
            size_t last=end(mesh,id);
            for (size_t k=s.first;k<last;k+=3) {
                V3 a=point(mesh.v[k]),v=point(mesh.v[k+1])-a,w=point(mesh.v[k+2])-a;
                V3 h=cross(ray,w);
                float det=simd_dot(v,h);
                if (fabsf(det)<1.e-10f) continue;
                V3 ap=from-a;
                float u=simd_dot(ap,h)/det;
                if (u<0.f||u>1.f) continue;
                V3 q=cross(ap,v);
                float t=simd_dot(ray,q)/det;
                if (t<0.f||u+t>1.f) continue;
                float d=simd_dot(w,q)/det;
                if (d>=0.f&&d<=nearest) {nearest=d;found=true;}
            }
        }
        if (found) hit=from+nearest*ray;
        return found;
    }
};
}
