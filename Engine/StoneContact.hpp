#pragma once
#include "Mesh.hpp"

namespace sw {

// The packed vertex replaces a full column address by an index into a
// table of anchored objects. A soil column id can span the whole valley.
template<class W>
inline float stoneOffset(const W& w,uint32_t anchor) {
    if(!anchor)return 0;
    if constexpr(requires{w.anchorSupport(anchor);})return w.anchorSupport(anchor).x;
    if constexpr(requires{w.bed.supports.size();}){
        size_t id=anchor-1;
        if constexpr(requires{w.anchorCells.size();}){
            if(id>=w.anchorCells.size())return -INFINITY;
            id=w.anchorCells[id];
        }
        if(id<w.bed.supports.size()){
            V2 shift=w.bed.supports[id];
            if constexpr(requires{w.supportMask.size();})
                if(id<w.supportMask.size())shift=w.supportMask[id];
            return shift.y>.048f?-INFINITY:shift.x;
        }
    }
    return 0;
}

// Project the rendered stone faces into a compact horizontal search grid.
// Per-face gradients preserve the actual planes including sloping edges.
// Support displacement is read at contact time, so excavation doesn't
// require rebuilding the index or baking the current bed into the mesh.
class StoneContact {
    static constexpr int width=744;
    static constexpr float scale=3.f;
    struct Cell {
        float high=-INFINITY;
        uint32_t first=0,end=0,sub=0;
    };
    struct Face {
        V2 start,u,v;
        float y,dy,dz;
        uint32_t anchor;
        float high;
        V2 lo,hi;
        V3 normal;
    };
    // A single tool scar can expose hundreds of millimetre-scale faces
    // inside one broad cell. Refine only dense bins and preserve face order.
    static constexpr int cuts=16;
    // A bark triangle commonly straddles one or two fine cell boundaries.
    // The second table holds the ordered union of a 2x2 window at each
    // origin. It avoids both a per-query merge and duplicate contacts.
    struct Detail {
        std::array<std::vector<uint32_t>,cuts*cuts> lists,windows;
    };
    std::vector<Detail> detail;
    static int part(float x,int i){
        return std::clamp(int((x*scale-(i-width/2))*cuts),0,cuts-1);
    }
    std::vector<Face> faces;
    std::vector<uint32_t> slots;
    std::vector<Cell> cells;
    float lift=0;
    static int cell(float x){return int(floorf(x*scale))+width/2;}
public:
    void maxLift(float amount){lift=std::max(0.f,amount);}
    void build(const Mesh& mesh) {
        faces.clear();detail.clear();
        cells.assign(width*width,Cell{});
        struct Span {int x0,x1,z0,z1;};
        std::vector<Span> spans;
        for (size_t k=0;k+2<mesh.v.size();k+=3) {
            auto& a=mesh.v[k];
            if ((a.attrs&255)!=Stone) continue;
            auto& b=mesh.v[k+1];
            auto& c=mesh.v[k+2];
            int x0=std::max(0,cell(std::min({a.x,b.x,c.x})));
            int x1=std::min(width-1,cell(std::max({a.x,b.x,c.x})));
            int z0=std::max(0,cell(std::min({a.z,b.z,c.z})));
            int z1=std::min(width-1,cell(std::max({a.z,b.z,c.z})));
            if (x1<x0||z1<z0) continue;
            V2 v{b.x-a.x,b.z-a.z},w{c.x-a.x,c.z-a.z};
            float determinant=v.x*w.y-v.y*w.x;
            if (fabsf(determinant)<1.e-10f) continue;
            float high=std::max({a.y,b.y,c.y});
            V2 p{a.x,a.z},du=V2{w.y,-w.x}/determinant,dv=V2{-v.y,v.x}/determinant;
            V2 slope=du*(b.y-a.y)+dv*(c.y-a.y);
            faces.push_back({p,du,dv,a.y,b.y-a.y,c.y-a.y,a.attrs>>16,high,
                             simd_min(p,simd_min(p+v,p+w)),simd_max(p,simd_max(p+v,p+w)),
                             unit(V3{-slope.x,1,-slope.y})});
            spans.push_back({x0,x1,z0,z1});
            for (int j=z0;j<=z1;j++) for (int i=x0;i<=x1;i++) {
                auto& bin=cells[j*width+i];
                bin.high=std::max(bin.high,high);
                ++bin.end;
            }
        }
        uint32_t count=0;
        for (auto& bin:cells) {
            bin.first=count;
            count+=bin.end;
            bin.end=bin.first;
        }
        slots.resize(count);
        for (uint32_t k=0;k<spans.size();k++) {
            auto s=spans[k];
            for (int j=s.z0;j<=s.z1;j++) for (int i=s.x0;i<=s.x1;i++)
                slots[cells[j*width+i].end++]=k;
        }
        for(int j=0;j<width;j++)for(int i=0;i<width;i++){
            auto& bin=cells[j*width+i];
            if(bin.end-bin.first<110)continue;
            int small=0;
            for(uint32_t k=bin.first;k<bin.end&&small<48;k++){
                auto& f=faces[slots[k]];
                if(simd_all(f.hi-f.lo<.013f))++small;
            }
            if(small<48)continue;
            auto& fine=detail.emplace_back();
            bin.sub=uint32_t(detail.size());
            for(uint32_t k=bin.first;k<bin.end;k++){
                uint32_t face=slots[k];
                auto& f=faces[face];
                V2 pad=(f.hi-f.lo)*.000005f+.00001f;
                int x0=part(f.lo.x-pad.x,i),x1=part(f.hi.x+pad.x,i);
                int z0=part(f.lo.y-pad.y,j),z1=part(f.hi.y+pad.y,j);
                for(int z=z0;z<=z1;z++)for(int x=x0;x<=x1;x++)
                    fine.lists[z*cuts+x].push_back(face);
                for(int z=std::max(0,z0-1);z<=z1;z++)for(int x=std::max(0,x0-1);x<=x1;x++)
                    fine.windows[z*cuts+x].push_back(face);
            }
        }
    }
    bool mayTouch(V3 p,float r) const {
        if (cells.empty()) return false;
        int x0=std::max(0,cell(p.x-r)),x1=std::min(width-1,cell(p.x+r));
        int z0=std::max(0,cell(p.z-r)),z1=std::min(width-1,cell(p.z+r));
        for (int j=z0;j<=z1;j++) for (int i=x0;i<=x1;i++)
            if (cells[j*width+i].high+lift>=p.y-r) return true;
        return false;
    }
    template<class W>
    float height(const W& w,V2 p,float floor,V3* normal=nullptr) const {
        if (cells.empty()) return floor;
        int i=cell(p.x),j=cell(p.y);
        if (unsigned(i)>=width||unsigned(j)>=width) return floor;
        auto& bin=cells[j*width+i];
        if (bin.high+lift<=floor) return floor;
        const Face* hit=nullptr;
        auto* ids=slots.data()+bin.first;
        size_t count=bin.end-bin.first;
        if(bin.sub){
            auto& local=detail[bin.sub-1].lists[part(p.y,j)*cuts+part(p.x,i)];
            ids=local.data();count=local.size();
        }
        for(size_t k=0;k<count;k++){
            auto& f=faces[ids[k]];
            if (f.high+(f.anchor?lift:0)<=floor) continue;
            V2 q=p-f.start;
            float u=simd_dot(q,f.u),v=simd_dot(q,f.v);
            if (u<-.000002f||v<-.000002f||u+v>1.000002f) continue;
            float h=f.y+f.dy*u+f.dz*v+stoneOffset(w,f.anchor);
            if (h<=floor) continue;
            floor=h;
            hit=&f;
        }
        if (hit&&normal) *normal=hit->normal;
        return floor;
    }
    struct Overlap {
        V3 point{},normal{};
        float gap=.0015f;
    };
    // Clip a bark triangle to a stone face's projected footprint. Over this
    // convex polygon their separation is affine. Its minimum is at either
    // a corner or an edge crossing, including a rock tip inside a wood face.
    template<class W>
    void intersect(const W& world,V3 a,V3 b,V3 c,Overlap& result) const {
        if (cells.empty()) return;
        V3 low=simd_min(a,simd_min(b,c)),high=simd_max(a,simd_max(b,c));
        int x0=std::max(0,cell(low.x)),x1=std::min(width-1,cell(high.x));
        int z0=std::max(0,cell(low.z)),z1=std::min(width-1,cell(high.z));
        float minimum=low.y-.0015f;
        for (int j=z0;j<=z1;j++) for (int i=x0;i<=x1;i++) {
            auto& bin=cells[j*width+i];
            if (bin.high+lift<minimum) continue;
            auto* ids=slots.data()+bin.first;
            size_t count=bin.end-bin.first;
            if(bin.sub){
                const auto& fine=detail[bin.sub-1];
                int x=part(low.x,i),z=part(low.z,j);
                int dx=part(high.x,i)-x,dz=part(high.z,j)-z;
                if(dx<=1&&dz<=1){
                    const auto& list=(dx||dz?fine.windows:fine.lists)[z*cuts+x];
                    ids=list.data();
                    count=list.size();
                }
            }
            for (size_t k=0;k<count;k++) {
                const auto& f=faces[ids[k]];
                if (f.high+(f.anchor?lift:0)<minimum||simd_any(f.lo>high.xz)||simd_any(f.hi<low.xz)) continue;
                // Visit a face once if it spans several adjacent bins.
                if ((i>x0&&i>cell(f.lo.x))||(j>z0&&j>cell(f.lo.y))) continue;
                float offsetY=stoneOffset(world,f.anchor);
                if (f.high+offsetY<minimum) continue;
                V3 origin=up(f.start,f.y+offsetY);
                if (simd_dot(f.normal,a-origin)>=result.gap&&simd_dot(f.normal,b-origin)>=result.gap&&
                    simd_dot(f.normal,c-origin)>=result.gap) continue;
                V3 p[8]{a,b,c},q[8];
                int n=3;
                auto clip=[&](V3* from,V3* into,V2 axis,float bias) {
                    int size=0;
                    V3 prev=from[n-1];
                    float left=simd_dot(prev.xz-f.start,axis)+bias;
                    for (int h=0;h<n;h++) {
                        V3 point=from[h];
                        float right=simd_dot(point.xz-f.start,axis)+bias;
                        if ((left<0)!=(right<0))
                            into[size++]=blend(prev,point,left/(left-right));
                        if (right>=0) into[size++]=point;
                        prev=point;left=right;
                    }
                    n=size;
                    return size>0;
                };
                if (!clip(p,q,f.u,0)||!clip(q,p,f.v,0)||!clip(p,q,-f.u-f.v,1)) continue;
                for (int h=0;h<n;h++) {
                    float gap=simd_dot(f.normal,q[h]-origin);
                    if (gap>=result.gap) continue;
                    float y=origin.y-simd_dot(f.normal.xz,q[h].xz-origin.xz)/f.normal.y;
                    if (y<=world.ground(q[h].x,q[h].z)) continue;
                    result={q[h],f.normal,gap};
                }
            }
        }
    }
};

template<class W>
inline bool nearStone(const W& w,V3 point,float radius) {
    if constexpr (requires{w.stoneContact.mayTouch(point,radius);})
        return w.stoneContact.mayTouch(point,radius);
    return false;
}

// Pass the ground normal to override it with the actual supporting facet.
template<class W>
inline float woodSupport(const W& w,float x,float z,V3* normal=nullptr) {
    float floor=w.ground(x,z);
    if constexpr (requires{w.stoneContact.height(w,V2{x,z},floor,normal);})
        return w.stoneContact.height(w,V2{x,z},floor,normal);
    return floor;
}

}
