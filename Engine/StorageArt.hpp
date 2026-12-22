#pragma once
#include "Assembly.hpp"
#include "Pockets.hpp"

namespace sw {

// Both the structure and cargo are material stock. A pack stowed here is a
// physical object and confers no extra carrying capacity on the player.
struct Basket {
    static constexpr int capacity=40000;
    static constexpr float radius=.38f;
    V3 p{};
    float yaw=0;
    Stock frame,contents;
    Pockets pockets;

    const Stock& stock() const {return contents;}
    int count(Item item) const {return stockCount(contents,item);}
    int grams() const {return stockGrams(contents);}
    bool empty() const {return contents.empty();}
    Stock of(Item item) const {return workshop::of(contents,item);}
    ArtifactRef find(Item item) const {
        for (auto& a:contents) if (a->item==item) return a;
        return {};
    }
    static bool accepts(const Artifact& a) {
        // Short wood can stand upright like a shaft. A whole trunk cannot
        // disappear into a small woven container.
        return a.item!=Item::Log||(a.length<=.72f&&a.diameter<=.176f);
    }
};

namespace basketArt {

struct Bend {
    float radius,turn,flat,arc,top;
    bool fits() const {return turn<radius&&top>.097f;}
};
inline Bend dimensions(const Stock& frame) {
    float total=0,shortest=INFINITY,widest=0;
    for (auto& p:frame) if (p->item==Item::Stick) {
        total+=p->length;
        shortest=std::min(shortest,p->length);
        widest=std::max(widest,p->diameter);
    }
    float radius=std::clamp(.062f*total,.098f,.185f);
    float turn=std::max(.32f*radius,.54f*widest);
    float flat=radius-turn,arc=.5f*pi*turn;
    float top=std::min(.39f,shortest*.5f-flat-arc+turn+.046f);
    return {radius,turn,flat,arc,top};
}

inline int limit(const Basket& b){
    auto fit=dimensions(b.frame);
    float section=0;
    for(auto& p:b.frame)if(p->item==Item::Stick)section+=sq(p->diameter);
    float volume=pi*sq(fit.radius)*fit.top;
    return int(std::clamp(std::min(section*2.e7f,volume*2.65e6f),0.f,float(Basket::capacity)));
}

// Conservative vertical contacts in the basket's own coordinates. Each
// rigid shape rests on the ribs and cargo below it. The temporary columns
// approximate contact only and never replace the mesh or its ownership.
class Pile {
    static constexpr int r=12,side=2*r+1;
    struct Column {float low=INFINITY,high=-INFINITY;};
    struct Contact {int i,j;Column height;};
    float pitch;
    std::array<float,side*side> bed;
    std::vector<Contact> footprint;
    static int index(int i,int j) {return i+r+(j+r)*side;}
    static bool inside(int i,int j) {return std::abs(i)<=r&&std::abs(j)<=r;}

    template<class Map,class Record>
    void project(const Mesh& mesh,size_t first,Map map,Record record) const {
        auto cell=[&](float u){return std::clamp(int(lroundf(u/pitch)),-2*r,2*r);};
        for (size_t k=first;k<mesh.v.size();k+=3) {
            V3 a=map(shaping::xyz(mesh.v[k])),b=map(shaping::xyz(mesh.v[k+1]));
            V3 c=map(shaping::xyz(mesh.v[k+2]));
            V3 lo=simd_min(a,simd_min(b,c)),hi=simd_max(a,simd_max(b,c));
            int start=cell(lo.x),end=cell(hi.x),back=cell(hi.z);
            for (int j=cell(lo.z);j<=back;j++) for (int i=start;i<=end;i++)
                record(i,j,lo.y,hi.y);
        }
    }
public:
    Pile(const Mesh& ribs,size_t first,const shaping::Frame& basis,float radius):pitch(radius/r) {
        bed.fill(.021f);
        project(ribs,first,[&](V3 p){
            V3 q=p-basis.origin;
            return V3{simd_dot(q,basis.x),simd_dot(q,basis.y),simd_dot(q,basis.z)};
        },[&](int i,int j,float,float high){
            if (inside(i,j)) bed[index(i,j)]=std::max(bed[index(i,j)],high);
        });
    }
    shaping::Frame seat(const Artifact& a,const shaping::Frame& basis) {
        bool upright=a.length>.262f;
        V3 out=radial(tau*(hash32(a.seed)&65535u)/65536.f);
        V3 axis=unit(Y+out*(upright?.116f:.285f));
        auto f=shaping::along({},axis,cross(Y,out));
        // Lean long objects away from the opening, keeping their foot inside.
        if (upright) f.origin=up(axis.xz*(.5f*a.length),0);
        constexpr int extent=4*r+1;
        std::array<Column,extent*extent> columns{};
        float width=.5f*a.diameter,low=INFINITY;
        project(a.shape,0,[&](V3 p){
            V3 q=f.point(p);
            low=std::min(low,q.y);
            if (!upright) width=std::max(width,simd_length(q.xz));
            return q;
        },[&](int i,int j,float lo,float hi){
            auto& c=columns[i+2*r+(j+2*r)*extent];
            c.low=std::min(c.low,lo);
            c.high=std::max(c.high,hi);
        });
        footprint.clear();
        for (int k=0;k<extent*extent;k++) if (columns[k].low<=columns[k].high)
            footprint.push_back({k%extent-2*r,k/extent-2*r,columns[k]});

        int range=std::clamp(int(floorf(r-width/pitch-1.f)),0,r);
        int x=0,z=0;
        float best=INFINITY,y=0;
        for (int j=-range;j<=range;j++) for (int i=-range;i<=range;i++) {
            if (i*i+j*j>range*range) continue;
            float h=.021f-low;
            for (auto& c:footprint) {
                int u=i+c.i,v=j+c.j;
                if (!inside(u,v)) continue;
                h=std::max(h,bed[index(u,v)]-c.height.low);
            }
            float penalty=upright?-.001f*(i*out.x+j*out.z):.00004f*(i*i+j*j);
            if (h+penalty<best) {best=h+penalty;x=i;z=j;y=h;}
        }
        for (auto& c:footprint) if (inside(x+c.i,z+c.j)) {
            auto& surface=bed[index(x+c.i,z+c.j)];
            surface=std::max(surface,y+c.height.high);
        }
        V3 origin=basis.point(f.origin+V3{x*pitch,y,z*pitch});
        return {origin,basis.direction(f.x),basis.direction(f.y),basis.direction(f.z)};
    }
};

// Bend the actual four branches around the bottom and up the sides. The
// neutral axis follows two quarter circles joined by a straight run. The
// forks, bark and individual overhanging ends stay attached to their ribs.
struct Placement {
    ArtifactRef object;
    shaping::Frame pose;
    int first,end;
    bool bound;
};
inline void emit(Mesh& g,const Basket& b,V2 slope,std::vector<Placement>* parts=nullptr) {
    auto ribs=workshop::of(b.frame,Item::Stick);
    auto fibres=workshop::of(b.frame,Item::Fibre);
    auto ties=workshop::of(b.frame,Item::Cord);
    if (ribs.size()!=4||fibres.size()!=8||ties.size()!=2) return;

    V3 n=unit(V3{-slope.x,1.f,-slope.y});
    V3 x=radial(b.yaw);
    x=unit(x+Y*simd_dot(slope,x.xz));
    V3 z=cross(x,n);
    auto across=[&](float a) {return x*cosf(a)+z*sinf(a);};
    auto [radius,turn,flat,arc,top]=dimensions(b.frame);
    size_t first=g.v.size();

    for (size_t k=0;k<ribs.size();k++) {
        const auto& branch=*ribs[k];
        V3 outward=across(k*pi/4);
        V3 side=cross(outward,n);
        int start=int(g.v.size());
        workshop::flexMesh(g,branch.shape,.026f,[&](V3 p) {
            float s=fabsf(p.y),sign=p.y<0.f?-1.f:1.f;
            float t=std::clamp((s-flat)/turn,0.f,.5f*pi);
            float d=std::min(s,flat)+turn*sinf(t);
            float h=turn*(1.f-cosf(t))+std::max(0.f,s-flat-arc);
            V3 tangent=outward*cosf(t)+n*(sign*sinf(t));
            V3 q=b.p+outward*(sign*d)+n*(.028f+.011f*k+h);
            return q+side*p.x+cross(side,tangent)*p.z;
        });
        if(parts)parts->push_back({ribs[k],shaping::along(b.p+n*(.028f+.011f*k),outward,side),start,int(g.v.size()),true});
    }

    shaping::Frame basis{b.p,x,n,z};
    Pile pile(g,first,basis,radius);

    // Each stalk starts where its predecessor ends. Longer stalks make
    // more turns. The alternating offset weaves in and out of the ribs.
    float length=0,used=0;
    for (auto& a:fibres) length+=a->length;
    for (auto& a:fibres) {
        int start=int(g.v.size());
        workshop::flexMesh(g,a->shape,.041f,[&](V3 p) {
            float s=used+p.y+.5f*a->length;
            float angle=s/radius;
            float d=radius+.016f*cosf(angle*4)+p.x;
            float h=blend(.054f,top,s/length)+p.z;
            return b.p+across(angle)*d+n*h;
        });
        if(parts){
            float s=used+.5f*a->length;
            V3 mid=b.p+across(s/radius)*radius+n*blend(.054f,top,s/length);
            parts->push_back({a,shaping::along(mid,across(s/radius+.5f*pi),n),start,int(g.v.size()),true});
        }
        used+=a->length;
    }
    for (int i=0;i<2;i++){
        int start=int(g.v.size());
        auto pose=shaping::along(b.p+n*(i?top:.053f),n,x);
        workshop::binding(g,*ties[i],pose,radius+.015f,.031f);
        if(parts)parts->push_back({ties[i],pose,start,int(g.v.size()),true});
    }

    // Preferences alter withdrawal order only. Stable placement by identity
    // means choosing a different item in the UI never shuffles the pile.
    if (b.contents.empty()) return;
    auto cargo=b.contents;
    std::sort(cargo.begin(),cargo.end(),[](auto& a,auto& b){
        if ((a->length>.262f)!=(b->length>.262f)) return a->length<=.262f;
        if (a->diameter!=b->diameter) return a->diameter>b->diameter;
        return a->id<b->id;
    });
    for (auto& a:cargo){
        int start=int(g.v.size());
        auto pose=pile.seat(*a,basis);
        shaping::rigid(g,a->shape,pose);
        if(parts)parts->push_back({a,pose,start,int(g.v.size()),false});
    }
}
}
}
