#pragma once
#include "GrassPose.hpp"
#include "PlantSweep.hpp"
#include "VertexRuns.hpp"

namespace sw {

// The head belongs to the distal interval of one stem. Store the local
// geometry only once, and use its frame for drawing, collision and landing.
struct Blossoms {
    struct Head {
        int first,end;
        int64_t micrograms;
        float radius;
    };
    struct Point {V3 p,n;C tint;};
    std::vector<Point> points;
    std::vector<Head> heads;
    std::vector<int> stemsByAnchor;
    int first=-1;
    const Head* find(int id)const{
        return first>=0&&id>=first&&id<first+int(heads.size())?&heads[id-first]:nullptr;
    }
    int stem(uint32_t anchor)const{
        return anchor<stemsByAnchor.size()?stemsByAnchor[anchor]:-1;
    }
    static shaping::Frame frame(const GrassRibbon& r){
        return shaping::along(r.p[3],r.p[3]-r.p[2],unit(r.edge[2]));
    }
    static shaping::Frame frame(const ClippedRibbon& r){
        int i=r.count-1;
        return shaping::along(r.p[i],r.p[i]-r.p[i-1],unit(r.edge[i-1]));
    }
    template<class W>void grow(W& w){
        if(w.study)return;
        auto& m=w.meadow;
        auto& v=w.props.v;
        first=int(m.stems.size());
        stemsByAnchor.assign(w.anchorCells.size()+1,-1);
        for(size_t i=0;i+8<v.size();i+=3){
            uint32_t anchor=v[i].attrs>>16;
            if(!anchor||(v[i].attrs&255)!=Grass||(v[i+6].attrs&255)!=Petal||
                    (v[i+6].attrs>>16)!=anchor)continue;
            size_t end=i+6;
            while(end<v.size()&&(v[end].attrs>>16)==anchor&&(v[end].attrs&255)==Petal)end+=3;
            V3 a=shaping::xyz(v[i]),b=shaping::xyz(v[i+1]),p=(a+b)*.5f;
            V3 tip=shaping::xyz(v[i+2]);
            float height=tip.y-w.ground(p.x,p.z)+.008f;
            if(!(height>.06f&&height<1.1f))continue;
            auto side=unit(a-b);
            float width=std::clamp(.016f*height,.0038f,.009f);
            int id=int(m.stems.size());
            if(!m.plant(w.bed,p.xz,tip.xz-p.xz,side.xz*width,height,0x869936))continue;
            m.stems[id].bend*=.57f;
            stemsByAnchor[anchor]=id;
            auto local=shaping::along(tip,tip-p,side);
            int start=int(points.size());
            float area=0,r=0;
            for(size_t j=i+6;j<end;j++){
                auto& vertex=v[j];
                V3 d=shaping::inversePoint(local,shaping::xyz(vertex));
                V3 n=localDirection(local,shaping::normal(vertex));
                points.push_back({d,n,vertex.albedo});
                r=std::max(r,simd_length(d));
                if((j-i)%3==2){
                    auto t=points.size();
                    area+=.5f*simd_length(cross(points[t-2].p-d,points[t-3].p-d));
                }
            }
            heads.push_back({start,int(points.size()),llround(2.8e7*area),r});
            int cell=m.stems[id].cell;
            auto& root=m.bins[m.expanded?Bed::patchOf(w.bed.cells[cell].source):Layout::block(cell%Layout::cols,cell/Layout::cols)].back();
            root.bound+=r;
            m.maxLean=std::max(m.maxLean,root.bound);
            i=end-3;
        }
    }
    static V3 localDirection(const shaping::Frame& f,V3 n){
        return {simd_dot(f.x,n),simd_dot(f.y,n),simd_dot(f.z,n)};
    }
    void draw(Mesh& out,const Head& h,const shaping::Frame& f)const{
        for(int j=h.first;j<h.end;j++){
            auto& p=points[j];
            out.v.emplace_back(f.point(p.p),f.direction(p.n),p.tint,Petal);
        }
    }
    template<class W>void living(Mesh& out,const W& w)const{
        auto& m=w.meadow;
        appendRuns(out,heads.size(),[&](size_t i){
            int id=first+int(i);
            if(m.retained[id]!=1)return 0;
            auto cell=m.stems[id].cell;
            if(!w.supportMask.empty()&&w.supportMask[cell].y>1.99f)return 0;
            return heads[i].end-heads[i].first;
        },[&](size_t i,Vertex* dst){
            auto f=frame(m.ribbon(w.bed,first+int(i)));
            const auto& h=heads[i];
            for(int j=h.first;j<h.end;j++){
                const auto& p=points[j];
                *dst++=Vertex(f.point(p.p),f.direction(p.n),p.tint,Petal);
            }
        });
    }
    void test(const Head& h,const shaping::Frame& f,const PlantSweep& sweep,PlantSweep::Hit& hit)const{
        if(!sweep.near(f.origin-h.radius,f.origin+h.radius))return;
        for(int j=h.first;j<h.end;j+=3)
            sweep.triangle(f.point(points[j].p),f.point(points[j+1].p),f.point(points[j+2].p),hit);
    }
};
}
