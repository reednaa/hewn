#pragma once
#include "WoodDebris.hpp"
#include "MaterialWork.hpp"
#include <algorithm>
#include <array>
#include <cmath>
#include <limits>
#include <unordered_map>
#include <unordered_set>

namespace sw {

enum class StoneDriver : uint8_t { Pick, Axe, Timber };

struct StoneStrike {
    int face=-1;                  // first vertex of the actual struck triangle
    V3 point{},motion{};          // world coordinates, motion into the surface
    float energy=0,area=0;        // joules and contact patch in square metres
    StoneDriver driver=StoneDriver::Pick;
};

struct StoneEffect {
    int atoms=0,fragments=0,milligrams=0;
    float work=0,depth=0,hardness=0;
    V3 normal{};
    uint64_t source=0;
    V2 low{INFINITY,INFINITY},high{-INFINITY,-INFINITY};
    bool changed()const{return atoms>0;}
};

struct StoneWear { int atom=0;float work=0; };

namespace mineral {

using shaping::xyz;
inline constexpr float pitch=.004f;

inline V3 closestPoint(V3 p,V3 a,V3 b,V3 c){
    V3 u=b-a,v=c-a,n=cross(u,v);
    V3 flat=p-n*(simd_dot(n,p-a)/std::max(1.e-30f,simd_length_squared(n)));
    if(simd_dot(cross(u,flat-a),n)>=0&&simd_dot(cross(c-b,flat-b),n)>=0&&
       simd_dot(cross(a-c,flat-c),n)>=0)return flat;
    auto onEdge=[&](V3 x,V3 y){
        V3 d=y-x;
        return x+d*saturate(simd_dot(d,p-x)/std::max(1.e-30f,simd_length_squared(d)));
    };
    V3 best=onEdge(a,b);
    for(V3 q:{onEdge(a,c),onEdge(b,c)})
        if(simd_distance_squared(p,q)<simd_distance_squared(p,best))best=q;
    return best;
}

inline bool usable(const Mesh& m,int k,bool stock=false){
    if(k<0||k%3!=0||size_t(k)+2>=m.v.size())return false;
    auto attr=m.v[k].attrs&255;
    if(attr!=Stone&&!(stock&&attr==Steel))return false;
    V3 a=xyz(m.v[k]);
    return simd_length_squared(cross(xyz(m.v[k+1])-a,xyz(m.v[k+2])-a))>1.e-22f;
}

struct Surface {
    int face=0;
    V3 a{},b{},c{};              // local mineral coordinates, in cell units
    V3 lo{},hi{};
    bool reverse=false;
};
struct Edge { V2 a,b; };

// A sea cliff can span billions of potential addresses at the same
// pitch as a hand flake. Map touched 16³ tiles only on those outcrops.
// A tile ordinal never changes. Its archived coordinate and a chip's
// low 12 bits identify the original cell after the surface is recut.
struct Grid : WoodGrid {
    static constexpr int maxPages=1<<19;
    mutable std::vector<uint64_t> pages;
    mutable std::unordered_map<uint64_t,int> lookup;
    int64_t sites()const{return int64_t(nx)*ny*nz;}
    bool paged()const{return sites()>INT32_MAX;}
    static uint64_t tile(int i,int j,int k){
        return uint64_t(i>>4)|(uint64_t(k>>4)<<21)|(uint64_t(j>>4)<<42);
    }
    int cell(int i,int j,int k)const{
        if(!paged())return WoodGrid::cell(i,j,k);
        if(unsigned(i)>=unsigned(nx)||unsigned(j)>=unsigned(ny)||unsigned(k)>=unsigned(nz))return -1;
        uint64_t key=tile(i,j,k);
        auto [at,fresh]=lookup.try_emplace(key,int(pages.size()));
        if(fresh){
            if(pages.size()==maxPages){lookup.erase(at);return -1;}
            pages.push_back(key);
        }
        return (at->second<<12)|((j&15)<<8)|((k&15)<<4)|(i&15);
    }
    static int base(uint64_t key,int shift){return int((key>>shift)&0x1fffff)*16;}
    int ix(int id)const{return paged()?base(pages[id>>12],0)+(id&15):WoodGrid::ix(id);}
    int iz(int id)const{return paged()?base(pages[id>>12],21)+((id>>4)&15):WoodGrid::iz(id);}
    int iy(int id)const{return paged()?base(pages[id>>12],42)+((id>>8)&15):WoodGrid::iy(id);}
    bool valid(int id)const{
        if(!paged())return id>=0&&id<sites();
        return id>=0&&size_t(id>>12)<pages.size()&&ix(id)<nx&&iy(id)<ny&&iz(id)<nz;
    }
    bool restore(std::vector<uint64_t> input){
        if(!pages.empty()||!lookup.empty())return false;
        if(!paged())return input.empty();
        if(input.size()>maxPages)return false;
        for(uint64_t key:input){
            if(key>>63||base(key,0)>=nx||base(key,21)>=nz||base(key,42)>=ny||
               !lookup.try_emplace(key,int(pages.size())).second)return false;
            pages.push_back(key);
        }
        return true;
    }
    // Older saves describe aligned prisms. Keep their addresses and
    // volumes intact, including when they acquire further damage.
    bool legacy=false;
    cells::Structure structure;
    int axes()const{return legacy?4:cells::Lattice::axes;}
    V3 margin()const{return legacy?voronoi::margin:V3{.38f,.38f,.38f};}
    V3 adjacent(V3 base,int axis,int sign)const{
        return legacy?voronoi::adjacent(base,axis,sign):base+cells::Lattice::steps[axis]*float(sign);
    }
    V3 site(V3 base)const{return legacy?voronoi::site(base):structure.field.site(base);}
    V3 normal(V3 base,int axis,int sign)const{
        return unit(site(adjacent(base,axis,sign))-site(base));
    }
    V3 center(int id)const{return world(site({float(ix(id)),float(iy(id)),float(iz(id))})*pitch);}
    int at(V3 p)const{
        auto q=legacy?voronoi::address(local(p)/pitch):structure.field.address(local(p)/pitch);
        return cell(int(q.x),int(q.y),int(q.z));
    }
    // Material properties depend on physical coordinates, never on the
    // order in which different tiles first came into contact with tools.
    int texture(int id)const{
        if(!paged()||id<0)return id;
        return int(hash32(uint32_t(ix(id))^hash32(uint32_t(iy(id))^hash32(uint32_t(iz(id))))));
    }
};
inline V3 unitCell(const Grid& g,int id){
    return {float(g.ix(id)),float(g.iy(id)),float(g.iz(id))};
}
inline int neighbor(const Grid& g,int id,int axis,int sign){
    auto p=g.adjacent(unitCell(g,id),axis,sign);
    return g.cell(int(p.x),int(p.y),int(p.z));
}

} // namespace mineral

struct StoneRock {
    // The source face, excised cell addresses and residual fracture work
    // are the entire persistent state. Everything below is reconstructible.
    int face=-1;
    int64_t milligrams=0;
    std::vector<int> removed;
    std::vector<StoneWear> wear;

    uint64_t source=0;
    uint32_t anchor=0;
    float density=0,hardness=0,fractureEnergy=1260;
    int64_t originalMilligrams=0,releasedNanograms=0;
    mineral::Grid grid;
    std::vector<mineral::Surface> faces;
    Mesh original,skin;
    // Derived ranges in the previous skin, ordered by removed cell.
    // Original mesh slots, atom identity and save data are unaffected.
    struct Cavity {int id;uint32_t exposed;size_t first,end;};
    std::vector<Cavity> cavity;
    int firstExtra=0;
    int64_t remaining()const{return originalMilligrams-milligrams;}
    int64_t count()const{return grid.sites();}
    bool contains(int atom)const{
        return grid.valid(atom)&&
            !std::binary_search(removed.begin(),removed.end(),atom);
    }
    bool owns(int k)const{
        if(k>=firstExtra&&k<firstExtra+int(skin.v.size())-int(original.v.size()))return true;
        auto p=std::lower_bound(faces.begin(),faces.end(),k,[](auto& f,int n){return f.face<n;});
        return p!=faces.end()&&p->face==k;
    }
};

struct StoneDamage {
    std::vector<StoneRock> rocks;
    int revision=0;
    template<class W> int closest(const W& w,V3 point,float maxDistance=.12f)const{
        if(!treeparts::finite(point)||!(maxDistance>=0))return -1;
        int best=-1;
        float r2=sq(maxDistance);
        const auto& v=w.props.v;
        for(int k=0;k+2<int(v.size());k+=3){
            if((v[k].attrs&255)!=Stone)continue;
            V3 a=mineral::xyz(v[k]),b=mineral::xyz(v[k+1]),c=mineral::xyz(v[k+2]);
            V2 lo=simd_min(a.xz,simd_min(b.xz,c.xz)),hi=simd_max(a.xz,simd_max(b.xz,c.xz));
            if(simd_distance_squared(point.xz,simd_clamp(point.xz,lo,hi))>r2)continue;
            float dy=stoneOffset(w,v[k].attrs>>16);
            if(!std::isfinite(dy)||!mineral::usable(w.props,k))continue;
            V3 p=point-Y*dy;
            float d=simd_distance_squared(p,mineral::closestPoint(p,a,b,c));
            if(d<r2||(best<0&&d<=r2)){r2=d;best=k;}
        }
        return best;
    }
    template<class W> StoneEffect strike(W& w,const StoneStrike& hit);
    template<class W> bool restore(W& w);
private:
    int baseSize=0;
    void publish(Mesh& m);
};

namespace mineral {

// Recover a closed component from shared edges once, before its first
// impact. Spatially overlapping rocks remain independent bodies.
struct Position {
    int x,y,z;
    explicit Position(V3 p):x(int(lroundf(p.x*100000.f))),
        y(int(lroundf(p.y*100000.f))),z(int(lroundf(p.z*100000.f))){}
    bool operator==(const Position&)const=default;
    struct Hash {
        size_t operator()(const Position& p)const{
            return hash32(uint32_t(p.x)*0x9e3779b9u+uint32_t(p.y)*0x52dce729u+uint32_t(p.z));
        }
    };
};

inline bool source(StoneRock& r,const Mesh& m,int limit,int face,int scene,bool legacy=false,const Artifact* stock=nullptr){
    if(face<0||face>=limit||!usable(m,face,stock!=nullptr))return false;
    uint32_t attr=m.v[face].attrs;
    int start=face,end=face+3;
    while(start>=3&&m.v[start-3].attrs==attr)start-=3;
    while(end+2<limit&&m.v[end].attrs==attr)end+=3;
    struct Incidence { int face,corner;bool direct; };
    struct Link { int other=-1;bool reverse=false; };
    std::unordered_map<Position,uint32_t,Position::Hash> points;
    std::unordered_map<uint64_t,Incidence> edges;
    std::vector<V3> welded;
    std::vector<std::array<Link,3>> adjacency((end-start)/3);
    for(int k=start;k<end;k+=3){
        int i=(k-start)/3;
        uint32_t ids[3];
        for(int j=0;j<3;j++){
            V3 position=xyz(m.v[k+j]);
            if(end-start<1536){
                size_t index=0;
                while(index<welded.size()&&simd_distance_squared(welded[index],position)>1.e-14f)++index;
                if(index==welded.size())welded.push_back(position);
                ids[j]=uint32_t(index);
            }else{
                auto p=points.try_emplace(Position(position),uint32_t(points.size()));
                ids[j]=p.first->second;
            }
        }
        for(int j=0;j<3;j++){
            uint32_t a=ids[j],b=ids[(j+1)%3];
            if(a==b)continue;
            bool forward=a<b;
            uint64_t key=uint64_t(std::min(a,b))<<32|std::max(a,b);
            auto [at,added]=edges.try_emplace(key,Incidence{i,j,forward});
            if(added)continue;
            auto t=at->second;
            bool reverse=forward==t.direct;
            adjacency[i][j]={t.face,reverse};
            adjacency[t.face][t.corner]={i,reverse};
            edges.erase(at);
        }
    }
    std::vector<int8_t> orientation(adjacency.size());
    std::vector<int> component{(face-start)/3};
    orientation[component[0]]=1;
    for(size_t i=0;i<component.size();i++){
        int a=component[i];
        for(auto link:adjacency[a]){
            if(link.other<0)return false;
            int next=link.reverse?-orientation[a]:orientation[a];
            int8_t& sign=orientation[link.other];
            if(sign&&sign!=next)return false;
            if(!sign){sign=int8_t(next);component.push_back(link.other);}
        }
    }
    if(component.size()<4)return false;
    std::sort(component.begin(),component.end());
    r.face=start+component.front()*3;
    r.source=specimenId(0x53544f4e45000000ULL+uint32_t(scene),uint32_t(r.face));
    r.anchor=attr>>16;
    auto datum=xyz(m.v[r.face]);
    double volume=0;
    for(int n:component){
        int k=start+n*3;
        auto& f=r.faces.emplace_back();
        f.face=k;
        f.reverse=orientation[n]<0;
        auto a=xyz(m.v[k])-datum,b=xyz(m.v[k+1])-datum,c=xyz(m.v[k+2])-datum;
        volume+=orientation[n]*double(simd_dot(a,cross(b,c)))/6.;
        r.original.v.insert(r.original.v.end(),m.v.begin()+k,m.v.begin()+k+3);
    }
    if(fabs(volume)<1.e-10)return false;
    if(volume<0)for(auto& f:r.faces)f.reverse=!f.reverse;
    uint32_t seed=hash32(uint32_t(r.source)^uint32_t(r.source>>32));
    float quartz=float(seed&1023)/1023.f;
    r.density=2360.f+quartz*430.f;
    r.hardness=3.1e7f+quartz*3.9e7f;
    if(stock&&!legacy){
        auto mat=work::material(*stock);
        r.density=mat.density;r.hardness=mat.hardness;r.fractureEnergy=mat.fractureEnergy;
    }
    r.originalMilligrams=llround(fabs(volume)*r.density*1.e6);
    if(!r.originalMilligrams)return false;

    // The same crystal lattice stays fixed to this rock for its entire
    // lifetime. A rigid, slightly sloped bedding plane gives each boulder
    // its own lines of cleavage, independent of the incoming tool.
    auto& g=r.grid;
    g.pitch=pitch;
    g.legacy=legacy;g.structure.field.seed=seed;
    float angle=tau*float(seed>>10)/4194304.f;
    g.y=unit(Y+radial(angle)*(.16f+.33f*quartz));
    g.z=unit(cross(radial(angle+.623f),g.y));
    g.x=unit(cross(g.y,g.z));
    g.structure.bedding=.48f-.31f*quartz;
    g.origin=datum;
    if(stock&&!legacy){
        // Flakes are cropped out of the parent material. Mounting and
        // recentering them must not choose a new orientation or phase.
        g.structure=cells::Structure(*stock);
        g.pitch=g.structure.scale.x;
        g.x=X;g.y=Y;g.z=Z;g.origin=-g.structure.origin;
    }
    V3 low=g.local(datum)/g.pitch,high=low;
    for(auto& v:r.original.v){
        V3 q=g.local(xyz(v))/g.pitch;
        low=simd_min(low,q);high=simd_max(high,q);
    }
    low-=legacy?V3{.2711f,.5637f,.7139f}:V3{.4711f,.5637f,.7139f};
    high+=g.margin();
    if(stock&&!legacy){
        low=V3{floorf(low.x),floorf(low.y),floorf(low.z)};
        g.structure.field.origin=low;
    }
    g.origin=g.world(low*g.pitch);
    g.nx=int(ceilf(high.x-low.x));g.ny=int(ceilf(high.y-low.y));g.nz=int(ceilf(high.z-low.z));
    if(g.nx<1||g.ny<1||g.nz<1||std::max({g.nx,g.ny,g.nz})>=(1<<21))return false;
    for(size_t i=0;i<r.faces.size();i++){
        auto& f=r.faces[i];
        auto local=[&](int j){return g.local(xyz(r.original.v[3*i+j]))/g.pitch;};
        f.a=local(0);f.b=local(1);f.c=local(2);
        f.lo=simd_min(f.a,simd_min(f.b,f.c));f.hi=simd_max(f.a,simd_max(f.b,f.c));
    }
    r.skin=r.original;
    return true;
}

using kerf::detail::direction;
using Polygon=kerf::detail::PolygonBuffer<40>;

// Use the lower site's frame on both sides of each bond. The visible
// chip and the cavity therefore receive the same facets in reverse order.
// A mineral can have several disjoint contours on an oblique bisector.
template<class Visit>
inline float panel(const StoneRock& r,V3 base,int axis,int sign,Visit visit){
    auto& g=r.grid;
    if(sign<0)base=g.adjacent(base,axis,-1);
    Polygon rim;
    V3 u,v;
    if(g.legacy){
        voronoi::Footprint(int(base.z)).panel(rim,base,axis,1);
        u=axis==1?X:unit(rim.p[1]-rim.p[0]);v=axis==1?-Z:Y;
    }else{
        cells::Lattice::Cell(g.structure.field,base).panel(rim,axis,u,v);
        if(rim.count<3)return 0;
    }
    V3 origin=rim.p[0];
    V3 n=cross(u,v);
    auto flatten=[&](V3 q){
        return V2{simd_dot(q-origin,u),simd_dot(q-origin,v)};
    };
    auto restore=[&](V2 q){return origin+u*q.x+v*q.y;};
    std::array<Edge,40> boundary;
    int sides=0;
    float x0=INFINITY,x1=-INFINITY;
    for(int i=0;i<rim.count;i++){
        V2 a=flatten(rim.p[i]),b=flatten(rim.p[(i+1)%rim.count]);
        if(a.x>b.x)std::swap(a,b);
        if(b.x<=a.x)continue;
        boundary[sides++]={a,b};
        x0=std::min(x0,a.x);x1=std::max(x1,b.x);
    }
    if(sides<2)return 0;
    std::vector<Edge> shell;
    std::vector<float> stops;
    stops.reserve(12);
    for(int k=0;k<sides;k++){
        stops.push_back(boundary[k].a.x);stops.push_back(boundary[k].b.x);
    }
    for(auto& f:r.faces){
        float da=simd_dot(f.a-origin,n),db=simd_dot(f.b-origin,n),dc=simd_dot(f.c-origin,n);
        if((da<=0)==(db<=0)&&(db<=0)==(dc<=0))continue;
        V2 points[2];
        int count=0;
        auto intersect=[&](V3 a,V3 b,float h,float j){
            if((h<=0)!=(j<=0))points[count++]=flatten(Polygon::crossing(a,b,h,j));
        };
        intersect(f.a,f.b,da,db);intersect(f.b,f.c,db,dc);intersect(f.c,f.a,dc,da);
        if(count!=2)continue;
        V2 a=points[0],b=points[1];
        if(a.x>b.x)std::swap(a,b);
        if(a.x>=x1||b.x<=x0||b.x<=a.x)continue;
        shell.push_back({a,b});
        if(a.x>x0)stops.push_back(a.x);
        if(b.x<x1)stops.push_back(b.x);
        // The order of shell and panel lines can change only at a
        // corner or where the two segments cross.
        for(int k=0;k<sides;k++){
            auto e=boundary[k];
            float low=std::max(a.x,e.a.x),high=std::min(b.x,e.b.x);
            if(low>=high)continue;
            auto cross2=[](V2 p,V2 q){return double(p.x)*q.y-double(p.y)*q.x;};
            double det=cross2(b-a,e.b-e.a);
            if(det==0)continue;
            float x=float(a.x+double(b.x-a.x)*cross2(e.a-a,e.b-e.a)/det);
            if(x>low&&x<high)stops.push_back(x);
        }
    }
    if(shell.empty())return 0;
    auto at=[](const Edge& e,double x){
        return double(e.a.y)+(x-e.a.x)*(double(e.b.y)-e.a.y)/(double(e.b.x)-e.a.x);
    };
    std::sort(stops.begin(),stops.end());
    std::vector<std::pair<double,const Edge*>> crossing;
    float area=0;
    auto emit=[&](V2 p,V2 q,V2 s){
        auto a=restore(p),b=restore(q),c=restore(s);
        visit(a,sign>0?b:c,sign>0?c:b);
    };
    for(size_t i=1;i<stops.size();i++){
        float left=stops[i-1],right=stops[i];
        if(right<=left)continue;
        double x=.5*(double(left)+right);
        const Edge* low=nullptr;
        const Edge* high=nullptr;
        for(int k=0;k<sides;k++){
            auto& e=boundary[k];
            if(e.a.x>x||e.b.x<=x)continue;
            if(!low)low=&e;else high=&e;
        }
        if(!high)continue;
        if(at(*low,x)>at(*high,x))std::swap(low,high);
        crossing.clear();
        for(auto& e:shell)if(e.a.x<=x&&e.b.x>x)crossing.emplace_back(at(e,x),&e);
        std::sort(crossing.begin(),crossing.end(),[](auto& a,auto& b){return a.first<b.first;});
        for(size_t j=1;j<crossing.size();j+=2){
            auto [bottomValue,bottom]=crossing[j-1];
            auto [topValue,top]=crossing[j];
            if(topValue<=at(*low,x)||bottomValue>=at(*high,x))continue;
            if(bottomValue<at(*low,x))bottom=low;
            if(topValue>at(*high,x))top=high;
            float a=float(at(*bottom,left)),b=float(at(*bottom,right));
            float c=std::max(b,float(at(*top,right))),d=std::max(a,float(at(*top,left)));
            if(c>b)emit(V2{left,a},V2{right,b},V2{right,c});
            if(d>a)emit(V2{left,a},V2{right,c},V2{left,d});
            area+=.5f*(right-left)*((c-b)+(d-a));
        }
    }
    return area;
}

template<class Visit> inline void exterior(const StoneRock& r,V3 base,Visit visit){
    auto& g=r.grid;
    cells::Lattice::Cell grain(g.structure.field,base);
    for(size_t i=0;i<r.faces.size();i++){
        auto& f=r.faces[i];
        if(simd_any(f.hi<base-g.margin())||simd_any(f.lo>base+1+g.margin()))continue;
        Polygon p;
        p.push(f.a);p.push(f.b);p.push(f.c);
        if(g.legacy){
            if(f.lo.y<base.y)p.trim(-Y,-base.y);
            if(f.hi.y>base.y+1)p.trim(Y,base.y+1);
            voronoi::Footprint(int(base.z)).clip(p,base);
        }else grain.exterior(p);
        for(int j=2;j<p.count;j++)
            visit(i,p.p[0],p.p[f.reverse?j:j-1],p.p[f.reverse?j-1:j]);
    }
}

struct Atom {
    float fill=0;                  // occupied volume in cubic pitches
    float links[2*cells::Lattice::axes]{};              // area touching each neighbouring atom
    float shell=0;
};

// The volume integral has already clipped all 26 bisectors. Keep the
// resulting triangles for the duration of this strike so the flying
// fragment and the cavity can emit the very same corners.
struct Facets {
    std::vector<std::array<V3,3>> triangles;
    uint32_t end[2*cells::Lattice::axes+1]{};
};
using FaceMap=std::unordered_map<int,Facets>;
inline Atom measure(StoneRock& r,int id,Facets* out=nullptr){
    Atom cell;
    if(!r.grid.valid(id))return cell;
    V3 base=unitCell(r.grid,id),center=r.grid.site(base);
    double sixVolume=0;
    exterior(r,base,[&](size_t,V3 a,V3 b,V3 c){
        V3 twice=cross(b-a,c-a);
        sixVolume+=simd_dot(a-center,twice);
        cell.shell+=.5f*simd_length(twice);
    });
    for(int axis=0;axis<r.grid.axes();axis++)for(int sign:{-1,1}){
        int k=2*axis+(sign>0);
        float area=panel(r,base,axis,sign,[&](V3 a,V3 b,V3 c){
            if(out)out->triangles.push_back({a,b,c});
        });
        if(out)out->end[k+1]=uint32_t(out->triangles.size());
        cell.links[k]=area;
        // The height of the tetrahedra is half the site separation.
        sixVolume+=area*simd_distance(center,r.grid.site(r.grid.adjacent(base,axis,sign)));
    }
    cell.fill=std::max(0.f,float(sixVolume/6.));
    if(r.grid.legacy)cell.fill=saturate(cell.fill);
    return cell;
}

inline int64_t nanograms(const StoneRock& r,const Atom& atom){
    double pitch=r.grid.pitch;
    return llround(pitch*pitch*pitch*atom.fill*r.density*1.e12);
}

inline Vertex surfaceVertex(const StoneRock& r,size_t i,V3 q,bool loose){
    auto& f=r.faces[i];
    int j=simd_equal(q,f.b)?1:simd_equal(q,f.c)?2:0;
    auto v=r.original.v[3*i+j];
    if(!j&&!simd_equal(q,f.a)){
        V3 p=r.grid.world(q*r.grid.pitch);
        v.x=p.x;v.y=p.y;v.z=p.z;
    }
    if(loose)v.attrs&=255;
    return v;
}

// Iron-bearing bands cross exposed rock in world space. The same folds
// colour the skin and determine grade for individual detached cells.
inline float grade(V3 p){
    float seam=p.y+.27f*p.x+.19f*p.z+.062f*sinf(4*p.x-2*p.z);
    return .76f*saturate((.088f-fabsf(remainderf(seam,.53f)))*38);
}
inline void fractureFace(StoneRock& r,Mesh& dst,int id,int axis,int sign,bool loose,const Facets* cache=nullptr){
    int face=2*axis+(sign>0);
    if(cache&&cache->end[face]==cache->end[face+1])return;
    auto& g=r.grid;
    auto base=unitCell(g,id);
    V3 n=g.normal(base,axis,sign);
    V3 normal=(g.x*n.x+g.y*n.y+g.z*n.z)*(loose?1.f:-1.f);
    int lower=g.texture(sign<0?neighbor(g,id,axis,-1):id);
    uint32_t salt=uint32_t(r.source)^uint32_t(r.source>>32);
    float layer=random2(g.iy(id),axis,salt);
    float grain=random2(lower,axis,salt);
    C rock=mixColor(r.original.v.front().albedo,0xc8c9ce,.41f);
    C color=shade(rock,.79f+.16f*layer+.19f*grain);
    if(grain>.962f)color=mixColor(color,0xffefd0,.37f);
    uint32_t attr=(r.original.v.front().attrs&255)|(loose?0:r.anchor<<16);
    auto emit=[&](V3 a,V3 b,V3 c){
        auto world=[&](V3 p){return g.world(p*g.pitch);};
        V3 p=world(a),q=world(b),s=world(c);
        if(simd_length_squared(cross(q-p,s-p))<1.e-25f)return;
        C tint=r.anchor?mixColor(color,0xc25529,grade((p+q+s)/3.f)):color;
        dst.tri(p,loose?q:s,loose?s:q,tint,attr,normal);
    };
    if(!cache)panel(r,base,axis,sign,emit);
    else for(uint32_t i=cache->end[face];i<cache->end[face+1];i++){
        auto& t=cache->triangles[i];
        emit(t[0],t[1],t[2]);
    }
}

// Each chip receives its own original exterior and each face where one of
// its bonds broke. A neighbouring atom in the same chip hides the seam.
inline const Facets* lookup(const FaceMap* cache,int id){
    if(!cache)return nullptr;
    auto it=cache->find(id);
    return it==cache->end()?nullptr:&it->second;
}
inline Mesh chip(StoneRock& r,const std::vector<int>& ids,const FaceMap* cache=nullptr){
    Mesh result;
    std::unordered_set<int> members(ids.begin(),ids.end());
    if(members.size()!=ids.size())return {};
    for(int id:ids){
        if(!r.grid.valid(id))return {};
        exterior(r,unitCell(r.grid,id),[&](size_t i,V3 a,V3 b,V3 c){
            auto& dst=result.v;
            dst.push_back(surfaceVertex(r,i,a,true));
            dst.push_back(surfaceVertex(r,i,b,true));
            dst.push_back(surfaceVertex(r,i,c,true));
        });
        const auto* faces=lookup(cache,id);
        for(int axis=0;axis<r.grid.axes();axis++)for(int sign:{-1,1}){
            int next=neighbor(r.grid,id,axis,sign);
            if(!members.contains(next))fractureFace(r,result,id,axis,sign,true,faces);
        }
    }
    return result;
}

using Cursor=std::vector<int>::iterator;

// Bisect a surface only where it intersects a missing atom. Partition
// their sparse addresses at the same plane to avoid walking an entire
// rock-sized grid. No resampling of previously chipped triangles occurs.
inline bool trim(const StoneRock& r,size_t i,const Polygon& p,Cursor first,Cursor end,Mesh& dst){
    if(p.count<3)return false;
    auto keep=[&](){
        auto v=surfaceVertex(r,i,p.p[0],false);
        for(int j=2;j<p.count;j++){
            dst.v.push_back(v);
            dst.v.push_back(surfaceVertex(r,i,p.p[j-1],false));
            dst.v.push_back(surfaceVertex(r,i,p.p[j],false));
        }
        return false;
    };
    if(first==end)return keep();
    V3 lo=p.p[0],hi=p.p[0];
    for(int j=1;j<p.count;j++){lo=simd_min(lo,p.p[j]);hi=simd_max(hi,p.p[j]);}
    auto& g=r.grid;
    end=std::partition(first,end,[&](int id){
        V3 q=unitCell(g,id);
        return !simd_any(q-g.margin()>=hi)&&!simd_any(q+1+g.margin()<=lo);
    });
    if(first==end)return keep();
    V3 near=unitCell(g,*first),far=near;
    for(auto it=first+1;it!=end;++it){
        V3 q=unitCell(g,*it);
        near=simd_min(near,q);far=simd_max(far,q);
    }
    int axis=-1;
    float extent=0,split=0;
    for(int k=0;k<3;k++){
        float pad=g.legacy&&k==1?0.f:1.f;
        float a=near[k]-pad,b=far[k]+1+pad,h=hi[k]-lo[k];
        if(h<=extent)continue;
        float cut=lo[k]<a?a:hi[k]>b?b:floorf(.5f*(lo[k]+hi[k])+.5f);
        if(cut<=lo[k]||cut>=hi[k])continue;
        extent=h;split=cut;axis=k;
    }
    if(axis<0){
        V3 bin=(lo+hi)*.5f;
        bool removed=false;
        auto& f=r.faces[i];
        V3 n=cross(f.b-f.a,f.c-f.a);
        auto keepPiece=[&](int x,int y,int z,const Polygon& piece){
            for(auto it=first;it!=end;it++)if(g.ix(*it)==x&&g.iy(*it)==y&&g.iz(*it)==z){
                removed=true;
                return;
            }
            for(int k=2;k<piece.count;k++)for(int j:{0,k-1,k})
                dst.v.push_back(surfaceVertex(r,i,piece.p[j],false));
        };
        if(g.legacy)voronoi::partition(p,int(bin.x),int(bin.y),int(bin.z),f.reverse?-n:n,keepPiece);
        else{
            auto partition=[&](V3 base){
                if(simd_any(base-g.margin()>=hi)||simd_any(base+1+g.margin()<=lo))return;
                Polygon piece=p;
                cells::Lattice::Cell(g.structure.field,base).exterior(piece);
                if(piece.count>=3)keepPiece(int(base.x),int(base.y),int(base.z),piece);
            };
            bin=V3{floorf(bin.x),floorf(bin.y),floorf(bin.z)};
            partition(bin);
            for(auto step:cells::Lattice::steps)for(int sign:{-1,1})partition(bin+step*float(sign));
        }
        return removed;
    }
    Polygon low,high;
    p.divide(axis,split,low,high);
    // A transverse cell may overlap both search bins.
    bool a=trim(r,i,low,first,end,dst);
    bool b=trim(r,i,high,first,end,dst);
    return a||b;
}

inline bool rebuild(StoneRock& r,const FaceMap* fresh=nullptr){
    auto& ids=r.removed;
    if(!std::is_sorted(ids.begin(),ids.end())||std::adjacent_find(ids.begin(),ids.end())!=ids.end()||
       std::any_of(ids.begin(),ids.end(),[&](int id){return !r.grid.valid(id);}))return false;
    auto prior=std::move(r.skin);
    auto old=std::move(r.cavity);
    if(!fresh)old.clear();
    r.skin=r.original;
    r.cavity.clear();
    if(ids.empty())return true;
    auto& dst=r.skin.v;
    dst.reserve(std::max(prior.v.size(),r.original.v.size()+ids.size()*48));
    std::vector<int> holes;
    struct Patch {Mesh mesh;bool changed=false;};
    std::vector<Patch> patches(r.faces.size());
    int jobs=ids.size()<64?1:std::min<int>(12,r.faces.size());
    workRanges(jobs,[&](int lane){
        std::vector<int> cells;
        for(size_t i=lane;i<r.faces.size();i+=jobs){
            auto& f=r.faces[i];
            cells.clear();
            for(int id:ids){
                V3 p=unitCell(r.grid,id);
                if(!simd_any(p-r.grid.margin()>=f.hi)&&!simd_any(p+1+r.grid.margin()<=f.lo))cells.push_back(id);
            }
            if(cells.empty())continue;
            Polygon p;
            p.push(f.a);p.push(f.b);p.push(f.c);
            patches[i].changed=trim(r,i,p,cells.begin(),cells.end(),patches[i].mesh);
        }
    });
    for(size_t i=0;i<patches.size();i++)if(patches[i].changed){
        auto& v=patches[i].mesh.v;
        if(v.empty()){holes.push_back(int(i*3));continue;}
        std::copy_n(v.begin(),3,dst.begin()+i*3);
        dst.insert(dst.end(),v.begin()+3,v.end());
    }

    // Excavation only removes cells. An existing panel set is still
    // current if none of its former neighbours disappeared. The final
    // triangles may have filled original holes, so rebuild any range
    // no longer contiguous in the old vertex array.
    r.cavity.resize(ids.size());
    std::vector<Mesh> changes(ids.size());
    constexpr uint32_t missing=UINT32_MAX;
    size_t cursor=0;
    for(size_t k=0;k<ids.size();k++){
        int id=ids[k];
        while(cursor<old.size()&&old[cursor].id<id)++cursor;
        if(cursor<old.size()&&old[cursor].id==id&&old[cursor].end<=prior.v.size())
            r.cavity[k]=old[cursor];
        else r.cavity[k]={id,missing,0,0};
    }
    jobs=r.grid.paged()||ids.size()<48?1:12;
    workRanges(jobs,[&](int lane){
        for(size_t k=lane;k<ids.size();k+=jobs){
            auto& range=r.cavity[k];
            uint32_t mask=0;
            for(int axis=0;axis<r.grid.axes();axis++)for(int sign:{-1,1}){
                uint32_t bit=1u<<(2*axis+(sign>0));
                if((range.exposed&bit)&&r.contains(neighbor(r.grid,range.id,axis,sign)))mask|=bit;
            }
            if(mask==range.exposed)continue;
            range.exposed=mask;
            range.first=range.end=0;
            const auto* faces=lookup(fresh,range.id);
            for(int axis=0;axis<r.grid.axes();axis++)for(int sign:{-1,1})
                if(mask&(1u<<(2*axis+(sign>0))))
                    fractureFace(r,changes[k],range.id,axis,sign,false,faces);
        }
    });
    for(size_t k=0;k<ids.size();k++){
        auto& range=r.cavity[k];
        size_t first=dst.size();
        if(range.first<range.end)
            dst.insert(dst.end(),prior.v.begin()+range.first,prior.v.begin()+range.end);
        else dst.insert(dst.end(),changes[k].v.begin(),changes[k].v.end());
        range.first=first;range.end=dst.size();
    }
    // Original slots remain stable. A completely consumed face can
    // receive an exposed inner face. If the whole rock is gone its
    // reserved slots become zero-area triangles with no contact.
    for(int k:holes){
        if(dst.size()>r.original.v.size()){
            std::copy_n(dst.end()-3,3,dst.begin()+k);
            dst.erase(dst.end()-3,dst.end());
        }else dst[k+2]=dst[k+1]=dst[k];
    }
    return true;
}

// The pressure front walks existing mineral bonds. Every visited node
// has a concrete occupied volume, and every link has a measured face area.
struct Fracture {
    StoneRock& r;
    const Grid& g;
    V3 point,normal,incoming;
    StoneDriver driver;
    std::unordered_map<int,Atom> measured;
    FaceMap facets;
    std::unordered_set<int> gone;
    std::vector<int> freed;
    std::vector<StoneWear> wear;
    int64_t lost=0;

    Fracture(StoneRock& stone,V3 p,V3 n,V3 d,StoneDriver tool):
        r(stone),g(r.grid),point(p),normal(n),incoming(d),driver(tool),wear(r.wear){}
    const Atom& cell(int id){
        auto [i,added]=measured.try_emplace(id);
        if(added)i->second=measure(r,id);
        return i->second;
    }
    bool present(int id)const{return r.contains(id)&&!gone.contains(id);}
    float strength(int atom)const{
        uint32_t seed=uint32_t(r.source)^uint32_t(r.source>>32);
        float vein=random2(g.iy(atom),g.iz(atom)/5,seed);
        return .66f+.33f*vein+.35f*random2(g.texture(atom),0,seed);
    }
    float bond(int a,int b,int axis)const{
        if(g.legacy)return axis==1?.67f:1.f;
        float cost=g.structure.bond(unitCell(g,a),unitCell(g,b));
        // Inclusions along the margin of an ore seam interrupt the
        // host rock. The same bands determine grade in detached chips.
        if(r.anchor)cost*=1-.47f*fabsf(grade(g.center(a))-grade(g.center(b)));
        return cost;
    }
    int first(){
        int id=g.at(point-normal*(g.pitch*.001f));
        if(present(id)&&cell(id).fill>1.e-7f)return id;
        // A contact on a lattice corner can belong to any incident
        // cell. Only consider surviving cells touching this point.
        V3 q=g.local(point)/g.pitch;
        int best=-1;
        float gap=1.e-5f;
        for(int i=-1;i<=1;i++)for(int j=-1;j<=1;j++)for(int k=-1;k<=1;k++){
            int a=g.cell(int(floorf(q.x))+i,int(floorf(q.y))+j,int(floorf(q.z))+k);
            if(!present(a))continue;
            V3 base=unitCell(g,a);
            float distance=sq(std::max(0.f,g.legacy?voronoi::outside(base,q):cells::Lattice::Cell(g.structure.field,base).outside(q)));
            if(distance>gap||cell(a).fill<=1.e-7f)continue;
            gap=distance;best=a;
        }
        return best;
    }
    float cost(int id){
        auto& c=cell(id);
        float links=0;
        for(int axis=0;axis<r.grid.axes();axis++)for(int sign:{-1,1}){
            float area=c.links[2*axis+(sign>0)];
            if(!area)continue;
            int next=neighbor(g,id,axis,sign);
            if(present(next))links+=area*bond(id,next,axis);
        }
        // Separation energy is proportional to the faces still bonded.
        // Compressive work scales with the amount of rock inside the cell.
        float tear=links*sq(g.pitch)*r.fractureEnergy;
        float crush=c.fill*sq(g.pitch)*g.pitch*r.hardness*.009f;
        return (tear+crush)*strength(id);
    }
    auto history(int id){
        return std::lower_bound(wear.begin(),wear.end(),id,[](const StoneWear& w,int i){return w.atom<i;});
    }
    void release(int id){
        auto at=history(id);
        if(at!=wear.end()&&at->atom==id)wear.erase(at);
        gone.insert(id);freed.push_back(id);
        lost+=nanograms(r,cell(id));
    }
    float propagate(float joules){
        int start=first();
        if(start<0)return 0;
        struct Node {float distance;int id;};
        std::vector<Node> front;
        std::unordered_set<int> queued;
        auto later=[](Node a,Node b){return a.distance==b.distance?a.id>b.id:a.distance>b.distance;};
        auto offer=[&](int id){
            if(!present(id)||!queued.insert(id).second)return;
            V3 d=(g.center(id)-point)/g.pitch;
            float z=std::max(0.f,-simd_dot(d,normal));
            float depth=driver==StoneDriver::Pick?.81f:driver==StoneDriver::Axe?1.9f:3.25f;
            V3 tangent=d-incoming*std::max(0.f,simd_dot(incoming,d));
            float metric=simd_length_squared(tangent)+sq(z)*depth+.35f*sq(simd_dot(g.y,d));
            front.push_back({metric*strength(id),id});
            std::push_heap(front.begin(),front.end(),later);
        };
        offer(start);
        float budget=joules;
        while(!front.empty()&&budget>0){
            std::pop_heap(front.begin(),front.end(),later);
            int id=front.back().id;
            front.pop_back();
            // The next site still comes from the serial priority queue.
            // Measure immutable geometry for a small batch of candidates
            // ahead of it. No work, wear or page addresses change here.
            if(front.size()>=16&&!measured.contains(id)){
                constexpr int batch=64;
                int ids[batch],n=0;
                ids[n++]=id;
                for(auto& node:front){
                    if(!measured.contains(node.id))ids[n++]=node.id;
                    if(n==batch)break;
                }
                if(n>=8){
                    Atom data[batch];
                    Facets surfaces[batch];
                    int jobs=std::min(8,n/2);
                    workRanges(jobs,[&](int lane){
                        for(int k=lane;k<n;k+=jobs)data[k]=measure(r,ids[k],&surfaces[k]);
                    });
                    for(int k=0;k<n;k++){
                        measured.emplace(ids[k],data[k]);
                        facets.emplace(ids[k],std::move(surfaces[k]));
                    }
                }
            }
            auto& atom=cell(id);
            if(atom.fill<=1.e-7f)continue;
            auto h=history(id);
            bool cracked=h!=wear.end()&&h->atom==id;
            float needed=std::max(0.f,cost(id)-(cracked?h->work:0.f));
            if(needed>budget){
                if(cracked)h->work+=budget;
                else wear.insert(h,StoneWear{id,budget});
                budget=0;
                break;
            }
            budget-=needed;
            release(id);
            for(int axis=0;axis<r.grid.axes();axis++)for(int sign:{-1,1}){
                if(atom.links[2*axis+(sign>0)]<=1.e-7f)continue;
                offer(neighbor(g,id,axis,sign));
            }
        }
        return joules-budget;
    }
    // A fragment can be severed without being crushed. Flood from the
    // broken faces and release small islands which have lost every path
    // to the bulk stone surrounding the excavation.
    void unsupported(){
        V3 low=unitCell(g,freed.front()),high=low;
        for(auto* ids:{&r.removed,&freed})for(int id:*ids){
            auto q=unitCell(g,id);
            low=simd_min(low,q);high=simd_max(high,q);
        }
        std::unordered_set<int> held;
        auto bulk=[&](int id){
            V3 q=unitCell(g,id);
            return simd_any(q<low)||simd_any(q>high)||held.contains(id);
        };
        std::vector<int> seeds;
        for(int id:freed)for(int axis=0;axis<r.grid.axes();axis++)for(int sign:{-1,1}){
            if(cell(id).links[2*axis+(sign>0)]<=1.e-7f)continue;
            int next=neighbor(g,id,axis,sign);
            if(present(next)&&!bulk(next))seeds.push_back(next);
        }
        // A short chain of intact faces to the bulk proves support.
        // Check only the necessary bisectors, avoiding a complete volume
        // solve for every interior cell. Keep the ordered island search
        // below whenever a straight path cannot prove attachment.
        std::vector<int> path;
        auto connected=[&](int id,int axis,int sign){
            auto known=measured.find(id);
            if(known!=measured.end())return known->second.links[2*axis+(sign>0)]>1.e-7f;
            return panel(r,unitCell(g,id),axis,sign,[](V3,V3,V3){})>1.e-7f;
        };
        auto supported=[&](int seed){
            if(g.paged())return false; // Paged addresses must be assigned in traversal order.
            for(int axis=0;axis<g.axes();axis++)for(int sign:{-1,1}){
                int next=neighbor(g,seed,axis,sign);
                if(!g.valid(next)||!bulk(next)||!present(next))continue;
                if(connected(seed,axis,sign)){held.insert(seed);return true;}
            }
            V3 p=unitCell(g,seed);
            struct Direction {float distance;int axis,sign;};
            Direction ways[6];
            for(int i=0;i<3;i++){
                ways[i*2]={p[i]-low[i],i,-1};
                ways[i*2+1]={high[i]-p[i],i,1};
            }
            std::sort(ways,ways+6,[](auto a,auto b){return a.distance<b.distance;});
            for(auto [distance,axis,sign]:ways){
                int id=seed;
                path.clear();
                for(int step=0;step<=std::min(64.f,distance);step++){
                    int next=neighbor(g,id,axis,sign);
                    if(!present(next)||!connected(id,axis,sign))break;
                    path.push_back(id);
                    if(bulk(next)){
                        held.insert(path.begin(),path.end());
                        return true;
                    }
                    id=next;
                }
            }
            return false;
        };
        for(int seed:seeds){
            if(!present(seed)||bulk(seed)||supported(seed))continue;
            bool attached=false;
            std::unordered_set<int> visited{seed};
            std::vector<int> open{seed};
            for(size_t i=0;i<open.size()&&!attached;i++){
                int id=open[i];
                auto& atom=cell(id);
                for(int axis=0;axis<r.grid.axes();axis++)for(int sign:{-1,1}){
                    if(atom.links[2*axis+(sign>0)]<=1.e-7f)continue;
                    int next=neighbor(g,id,axis,sign);
                    if(!present(next))continue;
                    if(bulk(next)){attached=true;break;}
                    if(visited.insert(next).second)open.push_back(next);
                }
            }
            if(attached)held.insert(open.begin(),open.end());
            else for(int id:open)if(cell(id).fill>0)release(id);
        }
    }
    std::vector<std::vector<int>> pieces(){
        std::vector<std::vector<int>> groups;
        std::unordered_set<int> taken;
        for(int start:freed){
            if(!taken.insert(start).second)continue;
            auto& part=groups.emplace_back();
            part.push_back(start);
            for(size_t j=0;j<part.size();j++){
                int id=part[j];
                auto& atom=cell(id);
                for(int axis=0;axis<r.grid.axes();axis++)for(int sign:{-1,1}){
                    float area=atom.links[2*axis+(sign>0)];
                    if(area<=1.e-7f)continue;
                    int next=neighbor(g,id,axis,sign);
                    if(!gone.contains(next)||taken.contains(next))continue;
                    int lower=sign<0?next:id;
                    // Weak bedding planes split most readily. A very
                    // thin edge sliver travels with the bonded neighbour.
                    float cohesion=.43f*sq(bond(id,next,axis))*strength(lower)*sqrtf(area);
                    float load=random2(g.texture(lower),axis,uint32_t(r.source));
                    if(load>cohesion&&std::min(atom.fill,cell(next).fill)>.002f)continue;
                    taken.insert(next);part.push_back(next);
                }
            }
        }
        return groups;
    }
};

} // namespace mineral

// Replace each damaged rock in its existing slots. Additional exposed
// surface triangles form a deterministic suffix in first-impact order.
inline void StoneDamage::publish(Mesh& m){
    auto& v=m.v;
    v.erase(v.begin()+baseSize,v.end());
    for(auto& r:rocks){
        auto& src=r.skin.v;
        for(size_t i=0;i<r.faces.size();i++)
            std::copy_n(src.begin()+3*i,3,v.begin()+r.faces[i].face);
        r.firstExtra=int(v.size());
        v.insert(v.end(),src.begin()+r.original.v.size(),src.end());
    }
    ++revision;
}

template<class W> inline bool StoneDamage::restore(W& w){
    if(rocks.empty())return true;
    baseSize=int(w.props.v.size());
    std::unordered_set<int> used;
    for(auto& saved:rocks){
        StoneRock r;
        if(!mineral::source(r,w.props,baseSize,saved.face,w.scene,saved.grid.legacy)||r.face!=saved.face)return false;
        for(auto& f:r.faces)if(!used.insert(f.face).second)return false;
        if(!r.grid.restore(std::move(saved.grid.pages)))return false;
        r.removed=std::move(saved.removed);r.wear=std::move(saved.wear);
        if(!std::is_sorted(r.removed.begin(),r.removed.end()))return false;
        int previous=-1;
        for(int id:r.removed){
            if(id<=previous||!r.grid.valid(id))return false;
            auto m=mineral::nanograms(r,mineral::measure(r,id));
            if(m<=0)return false;
            r.releasedNanograms+=m;previous=id;
        }
        r.milligrams=(r.releasedNanograms+500000)/1000000;
        if(r.milligrams!=saved.milligrams||r.milligrams>r.originalMilligrams)return false;
        previous=-1;
        for(auto& h:r.wear){
            if(h.atom<=previous||!r.contains(h.atom)||!(h.work>0&&h.work<100.f))return false;
            if(mineral::measure(r,h.atom).fill<=0)return false;
            previous=h.atom;
        }
        size_t pageCount=r.grid.pages.size();
        if(!mineral::rebuild(r)||r.grid.pages.size()!=pageCount)return false;
        saved=std::move(r);
    }
    publish(w.props);
    return true;
}

template<class W> inline StoneEffect StoneDamage::strike(W& w,const StoneStrike& hit){
    StoneEffect out;
    if(!(hit.energy>0&&std::isfinite(hit.energy))||!std::isfinite(hit.area)||hit.area<0||
       !treeparts::finite(hit.motion)||!treeparts::finite(hit.point)||
       simd_length_squared(hit.motion)<1.e-10f)return out;
    auto& mesh=w.props;
    int k=hit.face<0?closest(w,hit.point):hit.face;
    if(!mineral::usable(mesh,k))return out;
    auto* v=mesh.v.data()+k;
    float offset=stoneOffset(w,v->attrs>>16);
    if(!std::isfinite(offset))return out;
    V3 a=mineral::xyz(v[0]),b=mineral::xyz(v[1]),c=mineral::xyz(v[2]);
    V3 p=hit.point-Y*offset;
    V3 point=mineral::closestPoint(p,a,b,c);
    bool timber=hit.driver==StoneDriver::Timber,pick=hit.driver==StoneDriver::Pick;
    if(simd_distance_squared(p,point)>sq(timber?.12f:.003f))return out;
    V3 motion=unit(hit.motion),n=face(a,b,c);
    if(simd_dot(n,motion)>0)n=-n;
    float incidence=-simd_dot(n,motion);
    if(incidence<.055f)return out;
    float area=hit.area>0?hit.area:timber?.00042f:pick?.000023f:.000093f;
    float normalWork=hit.energy*sq(incidence);
    float pressure=normalWork/(area*.0038f);
    if(pressure<1.395e7f)return out;
    if(!baseSize)baseSize=int(mesh.v.size());
    auto known=std::find_if(rocks.begin(),rocks.end(),[&](auto& r){return r.owns(k);});
    StoneRock fresh;
    bool first=known==rocks.end();
    if(first&&!mineral::source(fresh,mesh,baseSize,k,w.scene))return out;
    auto& rock=first?fresh:*known;
    out.normal=n;out.source=rock.source;out.hardness=rock.hardness;
    // Diffuse loading from yielding bark transmits a smaller fraction
    // than an axe edge or a concentrated stone point. Grazing contact
    // loses work to sliding. Below local yield, no fatigue accumulates.
    float yield=saturate(1.f-.45f*rock.hardness/pressure);
    float budget=normalWork*yield*(timber?.049f:pick?.64f:.254f);
    if(!(budget>.00001f))return out;
    mineral::Fracture fracture(rock,point,n,motion,hit.driver);
    out.work=fracture.propagate(budget);
    if(!(out.work>0))return out;
    if(fracture.freed.empty()){
        rock.wear=std::move(fracture.wear);
        if(first)rocks.push_back(std::move(fresh));
        return out;
    }
    fracture.unsupported();
    auto parts=fracture.pieces();
    int64_t mass=(rock.releasedNanograms+fracture.lost+500000)/1000000;
    if(mass>rock.originalMilligrams||mass-rock.milligrams>INT32_MAX||
       mass-rock.milligrams<int64_t(parts.size()))return {};
    int remaining=int(mass-rock.milligrams);
    int64_t material=fracture.lost;
    std::vector<WoodChip> debris;
    debris.reserve(parts.size());
    float speed=std::min(5.4f,sqrtf(.05f*out.work/(remaining*1.e-6f)));
    std::vector<Mesh> shapes(parts.size());
    int lanes=rock.grid.paged()||fracture.freed.size()<24?1:std::min<int>(12,parts.size());
    workRanges(lanes,[&](int lane){
        for(size_t i=lane;i<parts.size();i+=lanes)
            shapes[i]=mineral::chip(rock,parts[i],&fracture.facets);
    });
    for(auto& ids:parts){
        WoodChip item;
        item.shape=std::move(shapes[debris.size()]);
        if(item.shape.v.empty())return {};
        int64_t amount=0;
        for(int id:ids)amount+=mineral::nanograms(rock,fracture.cell(id));
        if(amount<=0||material<amount)return {};
        int later=int(parts.size()-debris.size()-1);
        int mg=later?std::clamp(int(llround(double(remaining)*amount/material)),1,remaining-later):remaining;
        remaining-=mg;material-=amount;
        item.milligrams=mg;
        double ore=0;
        if constexpr(requires{w.ground(0,0);})for(int id:ids){
            auto p=rock.grid.center(id);
            if(p.y+offset>=w.ground(p.x,p.z))ore+=mineral::grade(p)*mineral::nanograms(rock,fracture.cell(id));
        }
        item.matter.ore=llround(mg*ore/amount);
        item.origin=rock.source;
        item.mineral=true;
        item.atoms=std::move(ids);
        item.pose.origin=Y*offset;
        for(auto& q:item.shape.v){
            V3 v=mineral::xyz(q);
            out.depth=std::max(out.depth,simd_dot(point-v,n));
            out.low=simd_min(out.low,v.xz);
            out.high=simd_max(out.high,v.xz);
        }
        // The mesh is born in its exact previous pose. Only the velocity
        // changes. Reserve at most 2.5 percent of spent work for launch.
        RNG spray{hash32(uint32_t(rock.source)^uint32_t(item.atoms.front()))};
        V3 scatter=radial(spray.f()*tau)+Y*spray.range(-1,1);
        V3 sideways=scatter-n*simd_dot(n,scatter);
        V3 tangent=motion+n*incidence;
        item.velocity=unit(n*.85f+sideways*.93f+tangent*.48f)*
            (speed*spray.range(.42f,.9f));
        auto span=shaping::bounds(item.shape).size();
        float radius=std::max(.001f,simd_length(span));
        item.omega=unit(cross(n,scatter))*std::min(107.f,.28f*speed/radius);
        debris.push_back(std::move(item));
    }
    size_t before=rock.removed.size();
    rock.removed.insert(rock.removed.end(),fracture.freed.begin(),fracture.freed.end());
    std::sort(rock.removed.begin()+before,rock.removed.end());
    std::inplace_merge(rock.removed.begin(),rock.removed.begin()+before,rock.removed.end());
    if(!mineral::rebuild(rock,&fracture.facets))return {};
    out.atoms=int(fracture.freed.size());
    out.fragments=int(debris.size());
    out.milligrams=int(mass-rock.milligrams);
    rock.milligrams=mass;
    rock.releasedNanograms+=fracture.lost;
    rock.wear=std::move(fracture.wear);
    if(first)rocks.push_back(std::move(fresh));
    publish(mesh);
    for(auto& fragment:debris)w.forest.debris.launch(std::move(fragment));
    return out;
}

} // namespace sw
