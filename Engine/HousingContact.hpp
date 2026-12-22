#pragma once
#include "HousingParts.hpp"

namespace sw {

// A panel, floor or roof is already emitted as a contiguous range. Keep
// bounds for short runs of adjacent triangles within each range. A passing
// arrow can skip whole walls and most of the branches and lashings inside
// a wall's bounds, without rebuilding a spatial tree when a gate swings.
class HouseContact {
    struct Bounds {
        V3 lo,hi;
        bool overlaps(V3 a,V3 b) const {return !simd_any(hi<a)&&!simd_any(lo>b);}
    };
    struct Part {
        int house;
        HousePart type;
        int side;
        size_t first,end,offset;
        Bounds bounds;
    };
    static constexpr size_t batch=24*3;
    std::vector<Part> parts;
    std::vector<Bounds> groups;
    static V3 point(const Vertex& v){return {v.x,v.y,v.z};}
    static float cross2d(V2 a,V2 b){return a.x*b.y-a.y*b.x;}
    static bool hard(const Vertex& v){
        uint32_t m=v.attrs&255;
        return m==Timber||m==Handle||m==Stone||m==Fallen;
    }
    // Test the player's circular cross section against the projection of
    // the actual triangle clipped to ankle and shoulder height.
    static bool touches(V3 a,V3 b,V3 c,V2 p,float low,float high,float radius){
        V3 poly[8]={a,b,c},out[8];
        int count=3;
        for(float plane:{low,high}){
            int n=0;
            for(int k=0;k<count;k++){
                V3 u=poly[k],v=poly[(k+1)%count];
                bool first=plane==low?u.y>=plane:u.y<=plane;
                bool next=plane==low?v.y>=plane:v.y<=plane;
                if(first)out[n++]=u;
                if(first!=next)out[n++]=blend(u,v,(plane-u.y)/(v.y-u.y));
            }
            if(!n)return false;
            count=n;
            std::copy_n(out,n,poly);
        }
        bool pos=false,neg=false;
        float area=0;
        for(int i=0;i<count;i++){
            V2 u=poly[i].xz-p,v=poly[(i+1)%count].xz-p,d=v-u;
            float t=saturate(-simd_dot(u,d)/std::max(1.e-14f,simd_length_squared(d)));
            if(simd_length_squared(u+d*t)<sq(radius))return true;
            float side=cross2d(u,v);
            area+=side;pos|=side>0;neg|=side<0;
        }
        return fabsf(area)>1.e-9f&&!(pos&&neg);
    }
    void measure(const Mesh& mesh,Part& part) {
        V3 p=point(mesh.v[part.first]);
        part.bounds={p,p};
        size_t i=part.offset;
        for(size_t a=part.first;a<part.end;a+=batch){
            size_t b=std::min(a+batch,part.end);
            V3 low=point(mesh.v[a]), high=low;
            for(size_t k=a+1;k<b;k++) {
                V3 v=point(mesh.v[k]);
                low=simd_min(low,v); high=simd_max(high,v);
            }
            groups[i++]={low,high};
            part.bounds.lo=simd_min(part.bounds.lo,low);
            part.bounds.hi=simd_max(part.bounds.hi,high);
        }
    }
public:
    void clear(){parts.clear();groups.clear();}
    void add(const Mesh& mesh,size_t first,int house,HousePart type,int side) {
        size_t end=mesh.v.size();
        if(first==end)return;
        parts.push_back({house,type,side,first,end,groups.size(),{}});
        groups.resize(groups.size()+(end-first+batch-1)/batch);
        measure(mesh,parts.back());
    }
    bool refit(Mesh& mesh,int house,int side,const Mesh& replacement) {
        for(auto& p:parts) {
            if(p.house!=house||p.side!=side||p.type!=HousePart::Door)continue;
            if(p.end-p.first!=replacement.v.size())return false;
            std::copy(replacement.v.begin(),replacement.v.end(),mesh.v.begin()+p.first);
            measure(mesh,p);
            return true;
        }
        return false;
    }
    float top(const Mesh& mesh,V2 p,HousePart kind,float lower,float upper)const {
        V3 low=up(p,lower),high=up(p,upper);
        float best=lower;
        for(const auto& part:parts){
            if(part.type!=kind||!part.bounds.overlaps(low,high))continue;
            size_t j=part.offset;
            for(size_t k=part.first;k<part.end;k+=batch){
                if(!groups[j++].overlaps(low,high))continue;
                for(size_t i=k;i<std::min(part.end,k+batch);i+=3){
                    if(kind==HousePart::Deck&&!hard(mesh.v[i]))continue;
                    V3 a=point(mesh.v[i]);
                    V3 b=point(mesh.v[i+1])-a,c=point(mesh.v[i+2])-a;
                    V2 d=p-a.xz;
                    float det=cross2d(b.xz,c.xz);
                    if(fabsf(det)<1.e-11f)continue;
                    float x=cross2d(d,c.xz)/det,y=cross2d(b.xz,d)/det;
                    if(x<0||y<0||x+y>1)continue;
                    float alt=a.y+b.y*x+c.y*y;
                    if(alt>best&&alt<upper)best=alt;
                }
            }
        }
        return best;
    }
    bool blocked(const Mesh& mesh,int house,V2 q,float base,float radius=HousePlan::bodyRadius)const {
        V3 low=up(q-radius,base+.284f),high=up(q+radius,base+1.73f);
        for(const auto& part:parts){
            if(part.house!=house||!part.bounds.overlaps(low,high))continue;
            size_t j=part.offset;
            for(size_t k=part.first;k<part.end;k+=batch){
                if(!groups[j++].overlaps(low,high))continue;
                for(size_t i=k;i<std::min(part.end,k+batch);i+=3){
                    if(!hard(mesh.v[i]))continue;
                    V3 a=point(mesh.v[i]),b=point(mesh.v[i+1]),c=point(mesh.v[i+2]);
                    if(simd_any(simd_max(a,simd_max(b,c))<low)
                        ||simd_any(simd_min(a,simd_min(b,c))>high))continue;
                    if(touches(a,b,c,q,low.y,high.y,radius))return true;
                }
            }
        }
        return false;
    }
    bool trace(const Mesh& mesh,V3 from,V3 to,V3& hit) const {
        // The triangle edge tolerance also applies to its enclosing bounds.
        constexpr V3 margin{.0001f,.0001f,.0001f};
        V3 d=to-from, low=simd_min(from,to)-margin, high=simd_max(from,to)+margin;
        float best=INFINITY;
        for(const Part& part:parts) {
            if(!part.bounds.overlaps(low,high))continue;
            size_t j=part.offset;
            for(size_t k=part.first;k<part.end;k+=batch) {
                if(!groups[j++].overlaps(low,high))continue;
                size_t end=std::min(part.end,k+batch);
                for(size_t i=k;i<end;i+=3) {
                    V3 a=point(mesh.v[i]);
                    V3 u=point(mesh.v[i+1])-a,v=point(mesh.v[i+2])-a;
                    V3 p=cross(d,v),s=from-a;
                    float det=simd_dot(p,u);
                    if(fabsf(det)<1.e-10f)continue;
                    float x=simd_dot(s,p)/det;
                    if(x<-.00001f||x>1.00001f)continue;
                    V3 q=cross(s,u);
                    float y=simd_dot(d,q)/det;
                    if(y<-.00001f||x+y>1.00001f)continue;
                    float t=simd_dot(v,q)/det;
                    if(t>=0&&t<=1&&t<best)best=t;
                }
            }
        }
        if(best>1)return false;
        hit=from+d*best;
        return true;
    }
};

} // namespace sw
