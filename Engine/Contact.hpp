#pragma once
#include "Mesh.hpp"

namespace sw {

// A conservative bin of triangle indices per square metre. Only static
// solids and trunk wood enter the index. Every hit is tested against the
// same triangles the player sees, including empty space between branches.
struct ContactIndex {
    static constexpr int n=44;
    std::vector<std::vector<int>> bins=std::vector<std::vector<int>>(n*n);
    static int cell(float x){return std::clamp(int(floorf(x))+n/2,0,n-1);}
    static V3 point(const Vertex& v){return {v.x,v.y,v.z};}
    // Packed anchor ids are stable while soil moves vertically. Updating
    // offsets never changes a triangle's XZ bin.
    std::vector<float> shifts;
    float offset(const Vertex& a)const{
        unsigned id=a.attrs>>16;
        return id&&id<=shifts.size()?shifts[id-1]:0.f;
    }
    void build(const Mesh& m,int first=0,bool includeAnchoredStone=false){
        // Vertex runs are appended in increasing order. Replacing only
        // the suffix leaves every untouched triangle in its original bin.
        for(auto& b:bins){
            if(!first)b.clear();
            else if(!b.empty()&&b.back()>=first)b.erase(std::lower_bound(b.begin(),b.end(),first),b.end());
        }
        for(int k=first;k<int(m.v.size());k+=3){
            auto material=m.v[k].attrs&255;
            if(material!=Timber&&material!=Stone&&material!=Handle&&material!=Plaster)continue;
            if((m.v[k].attrs>>16)&&!(includeAnchoredStone&&material==Stone))continue;
            auto a=point(m.v[k]),b=point(m.v[k+1]),c=point(m.v[k+2]);
            V3 lo=simd_min(a,simd_min(b,c)),hi=simd_max(a,simd_max(b,c));
            if(lo.x>20||hi.x< -20||lo.z>24||hi.z< -4)continue;
            for(int i=cell(lo.z);i<=cell(hi.z);i++)for(int j=cell(lo.x);j<=cell(hi.x);j++)
                bins[i*n+j].push_back(k);
        }
    }
    struct Triangle {
        V3 p,v,w,normal;
        int face;
        bool trace(V3 a,V3 ray,float& limit)const{
            float det=simd_dot(normal,ray);
            if(fabsf(det)<1.e-10f)return false;
            float t=simd_dot(normal,p-a)/det;
            if(t<0||t>limit)return false;
            V3 v0=cross(ray,a-p);
            float u=simd_dot(w,v0)/det;
            float f=-simd_dot(v,v0)/det;
            if(u<0||f<0||u+f>1.f)return false;
            limit=t;
            return true;
        }
    };
    template<class Visit>void nearby(V3 lo,V3 hi,Visit&& test)const{
        if(lo.x>20||hi.x< -20||lo.z>24||hi.z< -4)return;
        for(int i=cell(lo.z);i<=cell(hi.z);i++)for(int j=cell(lo.x);j<=cell(hi.x);j++)
            for(int k:bins[i*n+j])test(k);
    }
    bool trace(const Mesh& m,V3 a,V3 b,V3& hit,int* face=nullptr)const{
        V3 ray=b-a;
        float limit=1.00001f;
        nearby(simd_min(a,b),simd_max(a,b),[&](int k){
            V3 p=point(m.v[k]),v=point(m.v[k+1])-p,w=point(m.v[k+2])-p;
            p.y+=offset(m.v[k]);
            Triangle t{p,v,w,cross(v,w),k};
            if(t.trace(a,ray,limit)&&face)*face=k;
        });
        if(limit>1.f)return false;
        hit=a+ray*limit;
        return true;
    }
    // Every edge sample in a fixed step shares one conservative sweep.
    // Reject untouched triangles once and reuse the survivors' planes.
    std::vector<Triangle> sweep(const Mesh& m,V3 lo,V3 hi)const{
        std::vector<Triangle> hits;
        nearby(lo,hi,[&](int k){
            V3 a=point(m.v[k]),b=point(m.v[k+1]),c=point(m.v[k+2]);
            float dy=offset(m.v[k]);
            a.y+=dy;b.y+=dy;c.y+=dy;
            if(simd_any(simd_min(a,simd_min(b,c))>hi)||simd_any(simd_max(a,simd_max(b,c))<lo))return;
            hits.push_back({a,b-a,c-a,cross(b-a,c-a),k});
        });
        return hits;
    }
};

enum class Impact : uint8_t { Flight,Soil,Rock,Tree,House,Source,Basket };
template<class WorldType>
inline Impact sweepContact(const WorldType& w,V3 from,V3 to,V3& hit){
    Impact kind=Impact::Flight;
    float limit=INFINITY;
    auto found=[&](V3 q,Impact material){
        float d=simd_length_squared(q-from);
        if(d<limit){limit=d;kind=material;hit=q;}
    };
    V3 q;
    if(w.housing.trace(from,to,q))found(q,Impact::House);
    if(w.survival.trace(from,to,q))found(q,Impact::Source);
    if(w.rockIndex.trace(w.props,from,to,q))found(q,Impact::Rock);
    if(w.forest.index.trace(w.forest.standing,from,to,q))found(q,Impact::Tree);
    if constexpr(requires{w.storage.trace(from,to,q);})
        if(w.storage.trace(from,to,q))found(q,Impact::Basket);
    // Short swept steps also catch steep cap edges. Refine first contact
    // against the rendered surface after bracketing a sign change.
    int n=std::max(1,int(ceilf(simd_distance(from.xz,to.xz)*48.f)));
    auto solid=[&](V3 p){return p.y<=w.ground(p.x,p.z);};
    for(int i=1;i<=n;i++){
        V3 p=blend(from,to,i/float(n));
        if(!solid(p))continue;
        V3 prev=blend(from,to,(i-1)/float(n));
        for(int j=0;j<8;j++){
            V3 mid=.5f*(p+prev);
            if(solid(mid))p=mid;else prev=mid;
        }
        found(p,Impact::Soil);
        break;
    }
    return kind;
}
}
