#pragma once
#include "TreeParts.hpp"
#include "WorkRanges.hpp"

namespace sw::kerf {

using Choice=treeparts::Cut;
using Chunks=std::vector<std::vector<int>>;
struct BondFace {float area=0;V3 center{};};

inline float atomVolume(const Mesh& m,int limb,const WoodGrid& grid,int id);
inline float volume(const Mesh& chip);
inline V3 center(const Mesh& chip);
inline bool bite(Mesh& source,int limb,const WoodGrid& grid,const std::vector<int>& removed,
                 std::vector<Mesh>& chips,Chunks* chipCells=nullptr,
                 const WoodField* priorBonds=nullptr,const std::vector<V3>* contacts=nullptr);
inline bool separate(Mesh& source,Choice where,Mesh& high,const WoodSplit* split=nullptr);

namespace detail {

using treeparts::point;

inline V3 direction(int i){return i==0?X:i==1?Y:Z;}
inline V3 unitCell(const WoodGrid& g,int id){
    return V3{float(g.ix(id)),float(g.iy(id)),float(g.iz(id))};
}
inline V3 normal(const WoodGrid& g,int i){return i==0?g.x:i==1?g.y:g.z;}

// Clip in material coordinates. Snapping only at cell boundaries avoids
// classifying the two ends of a shared edge in opposite neighbouring cells.
inline V3 local(const WoodGrid& g,V3 p){
    V3 q=g.local(p)/g.pitch;
    float a=roundf(q.y);
    if(fabsf(q.y-a)<std::max(.00024f,3.2e-6f/g.pitch))q.y=a;
    return q;
}

template<int capacity> struct PolygonBuffer {
    V3 p[capacity];
    int count=0;
    void push(V3 v){
        if(!count||simd_distance_squared(v,p[count-1])>1.e-12f)p[count++]=v;
    }
    void finish(){
        if(count>1&&simd_distance_squared(p[0],p[count-1])<1.e-12f)--count;
    }
    static V3 crossing(V3 a,V3 b,float da,float db){
        if(da>0)return crossing(b,a,db,da);
        return blend(a,b,da/(da-db));
    }
    // Keep n.p <= limit. The clipping planes describe the actual polygon
    // of the limb, including its taper and either previously cut end.
    void trim(V3 n,float limit){
        if(count<3){count=0;return;}
        PolygonBuffer q;
        V3 a=p[count-1];
        float da=simd_dot(n,a)-limit;
        for(int i=0;i<count;++i){
            V3 b=p[i];
            float db=simd_dot(n,b)-limit;
            if(da*db<0)q.push(crossing(a,b,da,db));
            if(db<=0)q.push(b);
            a=b;da=db;
        }
        q.finish();
        count=q.count;
        std::copy_n(q.p,count,p);
    }
    void divide(int axis,float value,PolygonBuffer& low,PolygonBuffer& high)const{
        V3 a=p[count-1];
        float da=a[axis]-value;
        for(int i=0;i<count;i++){
            V3 b=p[i];
            float db=b[axis]-value;
            if(da*db<0){
                V3 at=crossing(a,b,da,db);
                at[axis]=value;
                low.push(at);high.push(at);
            }
            if(db<=0)low.push(b);
            if(db>=0)high.push(b);
            a=b;da=db;
        }
        low.finish();high.finish();
    }
};
using Polygon=PolygonBuffer<24>;

// The same transverse Voronoi polygon supplies the bond section,
// exposed fracture surfaces, fragment volume and chip contact skin.
struct Solid {
    const WoodGrid& grid;
    V3 a,b;
    float r0,r1;
    int sides;
    struct Plane { V3 n;float d; } wall[16];
    Solid(const TreeLimb& l,const WoodGrid& g):grid(g),a(local(g,l.a)),b(local(g,l.b)),
        r0(l.r0/g.pitch),r1(l.r1/g.pitch),sides(int(l.sides)){
        // After a tear the beam endpoints are reference points. A tooth
        // can extend beyond either one. Clip it to the original taper.
        if(g.state.first||g.state.last<g.ny){
            const auto& source=*g.state.base;
            a={g.nx*.5f,0,g.nz*.5f};
            b=a+Y*(source.length/g.pitch);
            r0=source.r0/g.pitch;r1=source.r1/g.pitch;
        }
        float inscribed=cosf(pi/sides);
        for(int i=0;i<sides;i++){
            V3 n=radial((i+.5f)*tau/sides);
            n.y=-(simd_dot(n,b-a)+(r1-r0)*inscribed)/(b.y-a.y);
            wall[i]={n,simd_dot(n,a)+r0*inscribed};
        }
    }
    // Only walls crossing the source square can change its polygon.
    // Keep the same clipping order for those walls, including tangencies.
    void clipWalls(Polygon& p,V3 mid,V3 half)const{
        for(int i=0;i<sides&&p.count>=3;i++){
            auto f=wall[i];
            float h=simd_dot(f.n,mid)-f.d;
            float r=simd_dot(simd_abs(f.n),half)+.0002f;
            if(h>r){p.count=0;return;}
            if(h>=-r)p.trim(f.n,f.d);
        }
    }
    Polygon face(V3 base,int axis,int sign)const{
        Polygon p;
        voronoi::Footprint f(int(base.z));
        f.panel(p,base,axis,sign);
        if(axis!=1){
            if(base.y<a.y)p.trim(-Y,-a.y);
            if(base.y+1>b.y)p.trim(Y,b.y);
        }else if(p.p[0].y<a.y-.0001f||p.p[0].y>b.y+.0001f)return {};
        clipWalls(p,base+.5f,voronoi::margin+.5f);
        return p;
    }
    BondFace bond(int lowerId,std::vector<V2>* outline=nullptr)const{
        if(!grid.solid(lowerId)||!grid.solid(lowerId+grid.layer()))return {};
        auto ring=face(unitCell(grid,lowerId),1,1);
        if(ring.count<3)return {};
        float twice=0;
        V3 moment{},origin=ring.p[0];
        for(int i=2;i<ring.count;i++){
            V3 p=ring.p[i-1]-origin,q=ring.p[i]-origin;
            float w=fabsf(p.x*q.z-p.z*q.x);
            twice+=w;
            moment+=(p+q)*w;
        }
        if(!(twice>0))return {};
        V3 centroid=origin+moment/(3*twice);
        // The bending solve needs the same cut polygon again once it
        // knows the section centroid. Keep just its transverse coordinates.
        if(outline)for(int i=0;i<ring.count;i++)outline->push_back(ring.p[i].xz);
        return {.5f*twice*grid.pitch*grid.pitch,grid.world(centroid*grid.pitch)};
    }
    double area(V3 lower,float y)const{
        lower.y=y;
        Polygon ring;
        voronoi::Footprint(int(lower.z)).panel(ring,lower,1,-1);
        clipWalls(ring,lower+V3{.5f,0,.5f},V3{.735f,0,.626f});
        double area=0;
        for(int i=2;i<ring.count;i++){
            V3 a=ring.p[i-1]-ring.p[0],b=ring.p[i]-ring.p[0];
            area+=fabs(double(a.x)*b.z-double(a.z)*b.x);
        }
        return .5*area;
    }
    float volume(int id)const{
        V3 base=unitCell(grid,id);
        float lo=std::max(base.y,a.y),hi=std::min(base.y+1,b.y);
        if(!(lo<hi))return 0;
        V3 mid=base+.5f;
        mid.y=(lo+hi)*.5f;
        V3 ext{.735f,(hi-lo)*.5f,.626f};
        bool inside=true;
        for(int i=0;i<sides;i++){
            auto f=wall[i];
            float h=simd_dot(f.n,mid)-f.d;
            float radius=simd_dot(simd_abs(f.n),ext);
            if(h>=radius)return 0;
            if(h>-radius)inside=false;
        }
        float scale=grid.pitch*grid.pitch*grid.pitch;
        voronoi::Footprint foot(int(base.z));
        float extra=grid.grain?grid.endOffset(base+Y,foot)-grid.endOffset(base,foot):0;
        if(inside)return (hi-lo+extra)*scale;
        // Between edge/corner events, every vertex of the clipped section
        // moves linearly. Its area is quadratic, integrated exactly by
        // Simpson's rule on each such interval.
        float event[2+12*16]={lo,hi};
        int count=2;
        auto mark=[&](float v){if(v>lo&&v<hi)event[count++]=v;};
        for(int i=0;i<sides;i++){
            auto f=wall[i];
            if(fabsf(f.n.y)>1.e-8f)for(auto delta:foot.rim){
                V2 pt=base.xz+delta;
                mark((f.d-f.n.x*pt.x-f.n.z*pt.y)/f.n.y);
            }
            V3 v=radial(i*tau/sides);
            V3 start=a+v*r0,delta=(b+v*r1-start)/(b.y-a.y);
            for(int k=0;k<6;k++){
                auto d=foot.rim[(k+1)%6]-foot.rim[k];
                V2 n{-d.y,d.x};
                float change=simd_dot(delta.xz,n);
                if(fabsf(change)>1.e-8f)
                    mark(a.y+simd_dot(base.xz+foot.rim[k]-start.xz,n)/change);
            }
        }
        std::sort(event,event+count);
        double integral=0,first=area(base,lo);
        for(int i=1;i<count;i++){
            if(event[i]==event[i-1])continue;
            float left=event[i-1],right=event[i];
            double last=area(base,right);
            integral+=(right-left)*(first+4*area(base,(left+right)*.5f)+last)/6.;
            first=last;
        }
        return float((integral+extra)*scale);
    }
    void expose(Mesh& m,const Polygon& p,int axis,int sign,bool reverse=false,Mesh* other=nullptr)const{
        if(p.count<3)return;
        auto world=[&](V3 v){return grid.world(v*grid.pitch);};
        V3 normal=grid.y*float(sign);
        if(axis!=1){
            // A clipped corner may be collinear with the next one.
            // Sum the fan before normalising it.
            V3 n{};
            for(int i=2;i<p.count;i++)n+=cross(p.p[i-1]-p.p[0],p.p[i]-p.p[0]);
            n=unit(n);
            normal=grid.x*n.x+grid.y*n.y+grid.z*n.z;
        }
        // Evaluate the new surface at its true material coordinates.
        // Pale sapwood, amber latewood and a narrow cambium layer remain
        // aligned on both sides of every fracture as a chip tumbles.
        auto tint=[&](V3 v){
            float t=saturate((v.y-a.y)/(b.y-a.y));
            V2 offset=v.xz-blend(a,b,t).xz;
            float radius=simd_length(offset)*grid.pitch;
            float below=blend(r0,r1,t)*grid.pitch-radius;
            float phase=radius*345.f+.38f*sinf(v.y*.067f+offset.x*.55f+offset.y*.33f);
            float pale=.5f+.5f*sinf(phase);
            C grain=mixColor(0xb86534,0xf7c67e,.16f+.84f*pale);
            grain=mixColor(grain,0xffe3a8,.41f*(1.f-smooth(.0015f,.032f,below)));
            grain=mixColor(grain,0x8e482b,.8f*(1.f-smooth(.001f,.007f,below)));
            return axis==1?shade(grain,.87f):grain;
        };
        // Both windings must use the same diagonals on a nonplanar end.
        // The negative panel enumerates its corners in reverse order.
        auto corner=[&](int i){
            V3 q=p.p[axis==1&&sign<0?(i+p.count-1)%p.count:i];
            q.y+=grid.offset(q);
            return q;
        };
        // A crack creates two surfaces from one fan. Transform and tint
        // each corner once. Only the packed normal and winding differ.
        auto vertex=[&](V3 q){return Vertex(world(q),normal,tint(q),Handle);};
        V3 a=corner(0),b=corner(1);
        auto first=vertex(a),prev=vertex(b);
        for(int i=2;i<p.count;i++){
            V3 c=corner(i);
            auto next=vertex(c);
            if(axis==1){
                V3 n=unit(cross(b-a,c-a));
                normal=grid.x*n.x+grid.y*n.y+grid.z*n.z;
            }
            if(simd_length_squared(cross(point(prev)-point(first),point(next)-point(first)))>=1.e-25f){
                auto emit=[&](Mesh& out,bool back){
                    first.normal=prev.normal=next.normal=Vertex::encode(back?-normal:normal);
                    out.v.push_back(first);
                    out.v.push_back(back?next:prev);
                    out.v.push_back(back?prev:next);
                };
                emit(m,reverse);
                if(other)emit(*other,!reverse);
            }
            b=c;prev=next;
        }
    }
};

inline double sixVolume(const std::vector<Vertex>& v,size_t first,V3 origin){
    double sum=0;
    for(size_t i=first;i+2<v.size();i+=3){
        V3 a=point(v[i])-origin,b=point(v[i+1])-origin,c=point(v[i+2])-origin;
        sum+=simd_dot(a,cross(b,c));
    }
    return sum;
}

inline bool gridMatches(const Mesh& m,int limb,const WoodGrid& g){
    if(limb<0||size_t(limb)>=m.limbs.size()||g.nx<=0||g.ny<=0||g.nz<=0||!(g.pitch>0))return false;
    auto& l=m.limbs[limb];
    return l.uid==g.uid&&l.sides>=3&&l.sides<=16&&l.role!=TreeRole::Foliage&&
           simd_dot(l.b-l.a,g.y)>1.e-7f;
}
}

using Section=detail::Solid;
inline BondFace bond(const Mesh& m,int limb,const WoodGrid& g,int lowerId){
    if(!detail::gridMatches(m,limb,g))return {};
    return Section(m.limbs[limb],g).bond(lowerId);
}
inline float atomVolume(const Mesh& m,int limb,const WoodGrid& g,int id){
    if(!detail::gridMatches(m,limb,g)||id<0||id>=g.layer()*g.ny)return 0;
    return detail::Solid(m.limbs[limb],g).volume(id);
}
inline float volume(const Mesh& chip){
    if(chip.v.empty())return 0;
    return float(fabs(detail::sixVolume(chip.v,0,treeparts::point(chip.v.front())))/6.);
}
inline V3 center(const Mesh& chip){
    if(chip.v.empty())return {};
    V3 origin=treeparts::point(chip.v.front()),moment{};
    double sum=0;
    for(size_t i=0;i+2<chip.v.size();i+=3){
        V3 a=treeparts::point(chip.v[i])-origin,b=treeparts::point(chip.v[i+1])-origin,
            c=treeparts::point(chip.v[i+2])-origin;
        float w=simd_dot(a,cross(b,c));
        moment+=(a+b+c)*w;
        sum+=w;
    }
    return fabs(sum)>1.e-21?origin+moment*float(.25/sum):origin;
}
}

namespace sw::kerf::detail {

// A three-corner patch of existing bark or of a previous fracture. Keep
// original corner records, including colour and packed normal, wherever
// the lattice leaves those corners intact.
struct Skin {
    const WoodGrid& g;
    const Vertex* v;
    Polygon triangle;
    V3 outward;
    Skin(const WoodGrid& grid,const Vertex* vertices):g(grid),v(vertices){
        triangle.count=3;
        for(int i=0;i<3;i++)triangle.p[i]=local(g,point(v[i]));
        outward=cross(triangle.p[1]-triangle.p[0],triangle.p[2]-triangle.p[0]);
    }
    int owner()const{
        const auto* p=triangle.p;
        return g.address((p[0]+p[1]+p[2])/3.f-.003f*unit(outward));
    }
    Vertex vertex(V3 q)const{
        for(int i=0;i<3;i++)if(simd_equal(q,triangle.p[i]))return v[i];
        auto dst=*v;
        auto p=g.world(q*g.pitch);
        dst.x=p.x;dst.y=p.y;dst.z=p.z;
        return dst;
    }
    void emit(Mesh& m,const Polygon& p)const{
        if(p.count<3)return;
        if(&p==&triangle){m.v.insert(m.v.end(),v,v+3);return;}
        auto a=vertex(p.p[0]);
        for(int k=2;k<p.count;k++){
            auto b=vertex(p.p[k-1]),c=vertex(p.p[k]);
            if(simd_length_squared(cross(point(b)-point(a),point(c)-point(a)))<1.e-25f)continue;
            m.v.push_back(a);m.v.push_back(b);m.v.push_back(c);
        }
    }
};

inline int neighbor(const WoodGrid& g,int id,int axis,int sign){
    return g.adjacent(id,axis,sign);
}

// Small contiguous groups of severed atoms become independently moving
// chips. Narrow edge fragments and individual fibres can leave as dust.
struct Damage {
    const WoodGrid& grid;
    // A fragment map only spans the material changed by this impact.
    // Out-of-box reads represent uncut tissue or an earlier scar.
    struct Map {
        const WoodGrid& g;
        int x0=0,y0=0,z0=0,nx=0,ny=0,nz=0,absent=-1;
        std::vector<int> data;
        void init(const int* lo,const int* hi){
            x0=lo[0];y0=lo[1];z0=lo[2];
            nx=hi[0]-x0+1;ny=hi[1]-y0+1;nz=hi[2]-z0+1;
            data.assign(size_t(nx)*ny*nz,-1);
        }
        int& operator[](int id){
            int x=g.ix(id)-x0,y=g.iy(id)-y0,z=g.iz(id)-z0;
            if(unsigned(x)>=unsigned(nx)||unsigned(y)>=unsigned(ny)||unsigned(z)>=unsigned(nz))return absent;
            return data[(y*nz+z)*nx+x];
        }
    } owner;
    Chunks chunks;
    std::vector<Mesh> debris;
    int lo[3],hi[3];
    explicit Damage(const WoodGrid& g):grid(g),owner{g},
        lo{g.nx,g.ny,g.nz},hi{-1,-1,-1}{}
    bool build(const Solid& solid,const std::vector<int>& removed,uint64_t tree,
               const WoodField* priorBonds,const std::vector<V3>* contacts){
        if(priorBonds&&priorBonds->size()!=grid.state.size())return false;
        // The cutting edge crushes the atoms it actually touches. Its
        // samples are in the same material coordinates as this limb.
        constexpr int loose=-2,crushed=-3;
        for(int id:removed){
            if(!grid.removed(id))return false;
            V3 p=unitCell(grid,id);
            for(int i=0;i<3;i++){
                lo[i]=std::min(lo[i],int(p[i]));
                hi[i]=std::max(hi[i],int(p[i]));
            }
        }
        owner.init(lo,hi);
        // Transverse Voronoi cells can cross a Cartesian search bin.
        for(int a:{0,2}){--lo[a];++hi[a];}
        for(int id:removed){
            if(owner[id]!=-1)return false;
            owner[id]=loose;
        }
        if(contacts)for(V3 hit:*contacts){
            int id=grid.at(hit);
            if(id>=0&&owner[id]==loose)owner[id]=crushed;
        }
        // A splinter is a connected component of the surviving bonds
        // inside the released material. Longitudinal fibres are stronger
        // than the transverse links between them. Sample bond strength in
        // the original tree frame so repeated impacts and saves agree.
        uint32_t seed=hash32(grid.uid^uint32_t(tree)^uint32_t(tree>>32));
        for(int id:removed)if(owner[id]<0){
            int k=int(chunks.size());
            bool dust=owner[id]==crushed;
            auto& part=chunks.emplace_back();
            part.push_back(id);owner[id]=k;
            if(dust)continue;
            for(size_t j=0;j<part.size();j++){
                for(int axis=0;axis<4;axis++)for(int sign:{-1,1}){
                    int next=neighbor(grid,part[j],axis,sign);
                    if(next<0||owner[next]!=loose)continue;
                    int lower=std::min(part[j],next);
                    if(priorBonds&&!((*priorBonds)[lower]&(1u<<axis)))continue;
                    // Transverse splitting runs more readily across
                    // neighbouring growth rings than along the same ring.
                    float strength=.92f;
                    if(axis!=1){
                        float x=grid.ix(lower)-grid.nx/2+.5f*(axis==0);
                        float z=grid.iz(lower)-grid.nz/2+.5f*(axis==2);
                        float tangential=sq(axis==0?z:x)/std::max(.25f,x*x+z*z);
                        strength=.014f+.051f*tangential;
                    }
                    if(random2(lower,axis,seed)>=strength)continue;
                    owner[next]=k;
                    part.push_back(next);
                }
            }
        }
        // A tapered corner below the solver's direct strike tolerance
        // can still be released by losing its last support. Its width
        // may be below one world-position ULP. Keep its full address and
        // original skin with an adjoining, previously bonded fragment.
        if(priorBonds){
            auto support=[&](int id){
                for(int axis:{1,0,2,3})for(int sign:{-1,1}){
                    int next=neighbor(grid,id,axis,sign);
                    if(next>=0&&owner[next]>=0&&((*priorBonds)[std::min(id,next)]&(1u<<axis)))
                        return owner[next];
                }
                return -1;
            };
            bool merged=false;
            for(int id:removed){
                auto& part=chunks[owner[id]];
                if(part.size()!=1||solid.volume(id)>=sq(grid.pitch)*grid.pitch*1.e-6f)continue;
                int k=support(id);
                if(k<0)continue;
                chunks[k].push_back(id);
                owner[id]=k;
                part.clear();
                merged=true;
            }
            if(merged){
                std::erase_if(chunks,[](auto& part){return part.empty();});
                for(int k=0;k<int(chunks.size());k++)for(int id:chunks[k])owner[id]=k;
            }
        }
        debris.resize(chunks.size());
        return !debris.empty();
    }
    // Bisect only the portions that cross the damaged cells. A face
    // exactly on a grid plane belongs to the cell behind its winding.
    bool route(const Skin& skin,const Polygon& p,Mesh& kept,std::vector<Mesh>& output){
        if(p.count<3)return false;
        V3 lower=p.p[0],upper=p.p[0];
        for(int i=1;i<p.count;i++){
            lower=simd_min(lower,p.p[i]);upper=simd_max(upper,p.p[i]);
        }
        int cell[3],span=0,axis=-1,cut=0;
        for(int k=0;k<3;k++){
            int a=int(floorf(lower[k])),b=int(ceilf(upper[k]))-1;
            if(a>b){if(skin.outward[k]>0)--a;b=a;}
            if(b<lo[k]||a>hi[k]){skin.emit(kept,p);return false;}
            cell[k]=a;
            if(b-a>span){
                span=b-a;axis=k;
                cut=a<lo[k]?lo[k]:b>hi[k]?hi[k]+1:(a+b+1)/2;
            }
        }
        if(axis<0){
            bool touched=false;
            voronoi::partition(p,cell[0],cell[1],cell[2],skin.outward,
                [&](int i,int j,int k,const Polygon& clipped){
                    int id=grid.cell(i,j,k);
                    int target=id<0?-1:owner[id];
                    if(target>=0)touched=true;
                    skin.emit(target<0?kept:output[target],clipped);
                });
            return touched;
        }
        Polygon left,right;
        p.divide(axis,float(cut),left,right);
        bool a=route(skin,left,kept,output),b=route(skin,right,kept,output);
        return a||b;
    }
    void transfer(const Skin& skin,Mesh& kept,std::vector<Mesh>& output){
        // Reject old scars outside the changed atom box before reconstructing
        // their owning Voronoi sites. The transverse bounds already include
        // a full cell of padding. Keep the axial boundary on either side of
        // the inward bias used below so coincident faces still transfer.
        const auto* p=skin.triangle.p;
        V3 lower=simd_min(p[0],simd_min(p[1],p[2]));
        V3 upper=simd_max(p[0],simd_max(p[1],p[2]));
        if(simd_any(upper<V3{float(lo[0]),float(lo[1]),float(lo[2])}-.01f)||
           simd_any(lower>V3{float(hi[0]),float(hi[1]),float(hi[2])}+1.01f)){
            skin.emit(kept,skin.triangle);
            return;
        }
        // A previous fracture triangle already belongs to a single atom.
        // Transfer it whole. Re-clipping it can send a rounded boundary
        // to the empty side and would fragment an old scar on every cut.
        if((skin.v->attrs&255)==Handle){
            int id=skin.owner();
            if(id>=0&&(grid.solid(id)||owner[id]>=0)){
                int k=owner[id];
                skin.emit(k<0?kept:output[k],skin.triangle);
                return;
            }
        }
        size_t before=kept.v.size();
        if(!route(skin,skin.triangle,kept,output)){
            // Entirely unbitten: restore the original, unsplit triangle.
            kept.v.erase(kept.v.begin()+before,kept.v.end());
            skin.emit(kept,skin.triangle);
        }
    }
    void fractures(const Solid& solid,Mesh& retained,bool capped){
        auto emit=[&](size_t begin,size_t end,Mesh& retained){
        for(size_t i=begin;i<end;i++)for(int id:chunks[i]){
            // A growing limb enters its parent without a visible base
            // cap. Cutting through that junction exposes the bottom of
            // each severed atom. Existing cut ends retain their own grain.
            if(!capped&&grid.iy(id)==int(floorf(solid.a.y))){
                V3 p=unitCell(grid,id);
                p.y=solid.a.y;
                solid.expose(debris[i],solid.face(p,1,-1),1,-1);
            }
            for(int axis=0;axis<4;axis++)for(int sign:{-1,1}){
                int next=neighbor(grid,id,axis,sign);
                if(next<0||owner[next]==int(i))continue;
                bool kept=grid.solid(next);
                if(!kept&&owner[next]<0)continue; // Previous scar or outer skin.
                auto p=solid.face(unitCell(grid,id),axis,sign);
                solid.expose(debris[i],p,axis,sign,false,kept?&retained:nullptr);
            }
        }
        };
        if(chunks.size()<12){emit(0,chunks.size(),retained);return;}
        // Each chip has a unique destination. The stump retains faces
        // from every range, appended below in the original chunk order.
        constexpr int jobs=8;
        Mesh patches[jobs];
        workRanges(jobs,[&](int i){
            emit(chunks.size()*i/jobs,chunks.size()*(i+1)/jobs,patches[i]);
        });
        size_t size=retained.v.size();
        for(auto& part:patches)size+=part.v.size();
        retained.v.reserve(size);
        for(auto& part:patches)retained.v.insert(retained.v.end(),part.v.begin(),part.v.end());
    }
};

// Only bark in the narrow band of the tear needs subdivision. Partition
// it into grain columns, then clip each patch at that column's own end.
inline void splitBark(const Skin& skin,const Polygon& p,const WoodSplit& split,Mesh& low,Mesh& high){
    if(p.count<3)return;
    int bin[3]={};
    for(int axis:{0,2}){
        float lo=p.p[0][axis],hi=lo;
        for(int i=1;i<p.count;i++){
            lo=std::min(lo,p.p[i][axis]);hi=std::max(hi,p.p[i][axis]);
        }
        int first=int(floorf(lo)),last=int(ceilf(hi))-1;
        if(first<last){
            Polygon a,b;
            p.divide(axis,float((first+last+1)/2),a,b);
            splitBark(skin,a,split,low,high);
            splitBark(skin,b,split,low,high);
            return;
        }
        bin[axis]=first;
    }
    voronoi::partition(p,bin[0],0,bin[2],skin.outward,[&](int i,int,int k,const Polygon& q){
        int col=skin.g.cell(i,0,k);
        int row=col<0?split.row:split.height[col];
        Polygon a,b;
        q.divide(1,float(row),a,b);
        skin.emit(low,a);skin.emit(high,b);
    });
}

inline bool sever(const Mesh& m,const TreeLimb& l,Choice c,Mesh& low,TreeLimb& a,Mesh& high,TreeLimb& b,
                  const WoodSplit* split){
    auto found=std::find_if(m.grids.begin(),m.grids.end(),[&](auto& g){return g.uid==l.uid;});
    if(found==m.grids.end()){
        return !l.netVolume&&treeparts::detail::Plane(c).timber(m,l,low,a,high,b);
    }
    const WoodGrid& g=*found;
    if(!gridMatches(m,c.limb,g))return false;
    Solid solid(l,g);
    float h=local(g,c.p).y;
    int row=int(lroundf(h));
    if(c.along>0&&fabsf(h-row)>.001f)return false;
    if(split&&(row!=split->row||int(split->height.size())!=g.layer()))return false;
    int first=split?split->first:row,last=split?split->last:row;
    auto bark=[&](uint32_t begin,uint32_t end,Mesh& low,Mesh& high){
    for(uint32_t i=begin;i<end;i+=3){
        const Vertex* v=m.v.data()+i;
        if(!c.along){high.v.insert(high.v.end(),v,v+3);continue;}
        Skin skin(g,v);
        if((v->attrs&255)==Handle){
            int id=skin.owner();
            if(g.solid(id)){
                int end=split?split->height[id%g.layer()]:row;
                skin.emit(g.iy(id)<end?low:high,skin.triangle);
                continue;
            }
        }
        auto& p=skin.triangle;
        float lo=std::min({p.p[0].y,p.p[1].y,p.p[2].y});
        float hi=std::max({p.p[0].y,p.p[1].y,p.p[2].y});
        if(hi<=first||lo>=last){
            bool below=hi==row&&lo==row?skin.outward.y>0:hi<=row;
            skin.emit(below?low:high,p);
        }else if(first<last){
            Polygon bottom,rest,middle,top;
            p.divide(1,float(first),bottom,rest);
            skin.emit(low,bottom);
            if(rest.count<3)continue;
            rest.divide(1,float(last),middle,top);
            skin.emit(high,top);
            splitBark(skin,middle,*split,low,high);
        }else{
            Polygon bottom,top;
            p.divide(1,float(row),bottom,top);
            skin.emit(low,bottom);skin.emit(high,top);
        }
    }
    };
    // A broken bond creates two exposed faces. Previous holes already
    // have a surface on the remaining atom and must never be filled in.
    auto ends=[&](int begin,int end,Mesh& low,Mesh& high){
        for(int col=begin;col<end;col++){
            split->faces(g,col,[&](int id,int axis,int sign,bool below){
                auto p=solid.face(unitCell(g,id),axis,sign);
                solid.expose(low,p,axis,sign,!below,&high);
            });
        }
    };
    if(split&&l.count+size_t(g.layer())*12>=24576){
        // Independent bark and grain panels share the same immutable
        // split. Concatenate in two groups to keep triangle order stable.
        constexpr int jobs=8;
        struct Pair {Mesh bottom,top;};
        Pair part[2*jobs];
        workRanges(2*jobs,[&](int i){
            auto& dst=part[i];
            if(i<jobs){
                auto at=[&](int n){return l.first+3*(l.count/3*n/jobs);};
                dst.bottom.v.reserve(l.count/jobs);
                dst.top.v.reserve(l.count/jobs);
                bark(at(i),at(i+1),dst.bottom,dst.top);
            }else{
                int k=i-jobs;
                dst.bottom.v.reserve(16*g.layer()/jobs);
                dst.top.v.reserve(16*g.layer()/jobs);
                ends(g.layer()*k/jobs,g.layer()*(k+1)/jobs,dst.bottom,dst.top);
            }
        });
        size_t nl=low.v.size(),nh=high.v.size();
        for(auto& p:part){nl+=p.bottom.v.size();nh+=p.top.v.size();}
        low.v.reserve(nl);high.v.reserve(nh);
        for(auto& p:part){
            low.v.insert(low.v.end(),p.bottom.v.begin(),p.bottom.v.end());
            high.v.insert(high.v.end(),p.top.v.begin(),p.top.v.end());
        }
    }else{
        bark(l.first,l.first+l.count,low,high);
        if(split)ends(0,g.layer(),low,high);
    }
    if(!split)for(int k=0;k<g.nz;k++)for(int i=0;i<g.nx;i++){
        if(!g.solid(g.cell(i,row,k)))continue;
        if(c.along>0&&!g.solid(g.cell(i,row-1,k)))continue;
        auto p=solid.face({float(i),float(row),float(k)},1,-1);
        solid.expose(high,p,1,-1,false,c.along>0?&low:nullptr);
    }
    a.faces=a.quads=b.faces=b.quads=0;
    float v=treeparts::volume(l);
    if(c.along>0){
        double va=fabs(sixVolume(low.v,a.first,l.a));
        double vb=fabs(sixVolume(high.v,b.first,c.p));
        if(!(va>0&&vb>0))return false;
        a.netVolume=float(v*va/(va+vb));
        b.netVolume=v-a.netVolume;
        if(!(a.netVolume>0&&b.netVolume>0))return false;
    }else b.netVolume=v;
    return true;
}
}

namespace sw::kerf {
inline bool bite(Mesh& source,int limb,const WoodGrid& g,const std::vector<int>& removed,
                 std::vector<Mesh>& chips,Chunks* chipCells,
                 const WoodField* priorBonds,const std::vector<V3>* contacts){
    if(removed.empty()||!treeparts::valid(source)||!detail::gridMatches(source,limb,g)||
       g.state.size()!=size_t(g.nx)*g.ny*g.nz||g.bonds.size()!=g.state.size())return false;
    auto& l=source.limbs[limb];
    detail::Solid solid(l,g);
    detail::Damage damage(g);
    if(!damage.build(solid,removed,source.treeId,priorBonds,contacts))return false;
    Mesh kept;
    kept.v.reserve(l.count+removed.size()*6);
    bool capped=false;
    auto transfer=[&](uint32_t start,uint32_t end,Mesh& out,std::vector<Mesh>& chips,bool& cap){
        for(uint32_t i=start;i<end;i+=3){
            detail::Skin skin(g,source.v.data()+i);
            auto& p=skin.triangle.p;
            if(!cap&&p[0].y==solid.a.y&&p[1].y==solid.a.y&&p[2].y==solid.a.y)cap=true;
            damage.transfer(skin,out,chips);
        }
    };
    if(l.count<12288)transfer(l.first,l.first+l.count,kept,damage.debris,capped);
    else{
        constexpr int jobs=8;
        struct Patch {Mesh outer;std::vector<Mesh> chips;bool capped=false;};
        Patch part[jobs];
        workRanges(jobs,[&](int i){
            auto& p=part[i];
            p.chips.resize(damage.debris.size());
            auto at=[&](int n){return l.first+3*(l.count/3*n/jobs);};
            p.outer.v.reserve(at(i+1)-at(i));
            transfer(at(i),at(i+1),p.outer,p.chips,p.capped);
        });
        for(auto& p:part){
            capped|=p.capped;
            kept.v.insert(kept.v.end(),p.outer.v.begin(),p.outer.v.end());
            for(size_t i=0;i<p.chips.size();i++)if(!p.chips[i].v.empty()){
                auto& dst=damage.debris[i].v;
                auto& src=p.chips[i].v;
                if(dst.empty())dst=std::move(src);
                else dst.insert(dst.end(),src.begin(),src.end());
            }
        }
    }
    damage.fractures(solid,kept,capped);
    if(kept.v.empty())return false;
    double lost=0;
    for(auto& chip:damage.debris){
        if(chip.v.empty())return false;
        lost+=volume(chip);
    }
    float remaining=float(treeparts::volume(l)-lost);
    if(!(remaining>0))return false;
    auto start=source.v.begin()+l.first;
    auto at=source.v.erase(start,start+l.count);
    source.v.insert(at,kept.v.begin(),kept.v.end());
    l.netVolume=remaining;l.faces=l.quads=0;
    l.count=uint32_t(kept.v.size());
    for(size_t i=limb+1;i<source.limbs.size();i++){
        auto& last=source.limbs[i-1];
        source.limbs[i].first=last.first+last.count;
    }
    auto found=std::find_if(source.grids.begin(),source.grids.end(),[&](auto& old){return old.uid==g.uid;});
    if(found==source.grids.end())source.grids.push_back(g);
    else if(&*found!=&g)*found=g;
    chips=std::move(damage.debris);
    if(chipCells)*chipCells=std::move(damage.chunks);
    return true;
}

inline bool separate(Mesh& source,Choice where,Mesh& high,const WoodSplit* split){
    return treeparts::splitWith(source,where,high,[&](const Mesh& m,const TreeLimb& l,Choice c,
                                    Mesh& low,TreeLimb& a,Mesh& top,TreeLimb& b){
        return detail::sever(m,l,c,low,a,top,b,split);
    },split);
}
}

namespace sw::kerf {
// A loose edge flake can survive the initial sweep while all its bonds
// are lost. Find components attached to either side of the damaged band.
// The main fracture solver decides if those two sides still hold together.
inline size_t releaseUnsupported(WoodGrid& g,std::vector<int>& removed){
    if(removed.empty())return 0;
    auto [lo,hi]=std::minmax_element(removed.begin(),removed.end());
    if(*lo<0||size_t(*hi)>=g.state.size())return 0;
    int first=g.iy(*lo),last=g.iy(*hi);
    while(first>g.state.first){--first;if(!g.state.rows[first])break;}
    while(last+1<g.state.last){++last;if(!g.state.rows[last])break;}

    // Every unchanged column runs continuously from the thick end of
    // the taper. It therefore reaches an anchor at one end of this band.
    // Flood only the rectangle containing the changed sites and links,
    // adding a one-cell collar of those proven-supported columns. Never
    // anchor at the outside of the trunk if damage reaches that edge.
    int x0=g.nx,x1=-1,z0=g.nz,z1=-1;
    for(int j=first;j<=last;j++)for(auto* field:{&g.state,&g.bonds})if(auto& r=field->rows[j]){
        x0=std::min(x0,r->x0);x1=std::max(x1,r->x1);
        z0=std::min(z0,r->z0);z1=std::max(z1,r->z1);
    }
    if(x1<x0||z1<z0)return 0;
    bool west=x0>0,east=x1+1<g.nx,south=z0>0,north=z1+1<g.nz;
    x0-=west;x1+=east;z0-=south;z1+=north;
    // A zero border on all six sides lets the sparse search walk either
    // direction of a staggered link without divisions or boundary tests.
    constexpr uint8_t live=16,anchored=32,queued=64,loose=128;
    int width=x1-x0+1,depth=z1-z0+1,pitch=width+2,plane=pitch*(depth+2);
    int height=last-first+1;
    std::vector<uint8_t> links((height+2)*plane);
    std::vector<uint8_t> layer(2*g.layer());
    auto state=layer.data(),bond=state+g.layer();
    auto index=[&](int j,int k){return (j-first+1)*plane+(k-z0+1)*pitch+1;};
    uint8_t seeds=0;
    for(int j=first;j<=last;j++){
        g.state.layer(j,state);g.bonds.layer(j,bond);
        for(int k=z0;k<=z1;k++){
            int offset=k*g.nx+x0;
            auto row=links.data()+index(j,k);
            uint8_t mark=(j==first||j==last||(south&&k==z0)||(north&&k==z1))?live|anchored:live;
            for(int x=0;x<width;x++)
                row[x]=state[offset+x]==1?uint8_t(bond[offset+x]|mark):0;
            if(west&&row[0])row[0]|=anchored;
            if(east&&row[width-1])row[width-1]|=anchored;
            if(mark&anchored)for(int x=0;x<width;x++)seeds|=row[x];
            else seeds|=row[0]|row[width-1];
        }
    }
    if(!(seeds&anchored))return 0;
    // Prove support along the grain in two contiguous SIMD passes.
    // Keep both endpoints live even if a masked split ends on this layer.
    for(int j=2;j<=height;j++){
        auto row=links.data()+j*plane,prev=row-plane;
        for(int i=0;i<plane;i++)
            row[i]|=prev[i]&(prev[i]<<4)&(row[i]<<1)&anchored;
    }
    for(int j=height-1;j>0;j--){
        auto row=links.data()+j*plane,next=row+plane;
        for(int i=0;i<plane;i++)
            row[i]|=next[i]&(row[i]<<4)&anchored;
    }
    // Only isolated spans between cuts remain. An attached component
    // can stop at its first known path to a support, including any sites
    // already queued from this same component.
    std::vector<int> component;
    bool detached=false;
    for(int j=first;j<=last;j++)for(int k=z0;k<=z1;k++){
        int begin=index(j,k);
        for(int x=0;x<width;x++){
            int start=begin+x;
            if((links[start]&(live|anchored|loose))!=live)continue;
            component.clear();
            component.push_back(start);
            links[start]|=queued;
            bool held=false;
            auto visit=[&](int id){
                uint8_t v=links[id];
                if(v&anchored)held=true;
                else if((v&(live|queued|loose))==live){
                    links[id]|=queued;
                    component.push_back(id);
                }
            };
            for(size_t n=0;n<component.size()&&!held;n++){
                int i=component[n];
                uint8_t b=links[i];
                if(b&1)visit(i+1);
                if(links[i-1]&1)visit(i-1);
                if(b&2)visit(i+plane);
                if(links[i-plane]&2)visit(i-plane);
                if(b&4)visit(i+pitch);
                if(links[i-pitch]&4)visit(i-pitch);
                int diagonal=((z0+(i%plane)/pitch-1)&1)?1:-1;
                if(b&8)visit(i+pitch+diagonal);
                if(links[i-pitch+diagonal]&8)visit(i-pitch+diagonal);
            }
            for(int i:component)links[i]|=held?anchored:loose;
            detached|=!held;
        }
    }
    if(!detached)return 0;
    size_t before=removed.size();
    // Preserve the original layer order for chip formation and mass.
    for(int j=first;j<=last;j++)for(int k=z0;k<=z1;k++){
        auto row=links.data()+index(j,k);
        for(int x=0;x<width;x++)if(row[x]&loose){
            int id=g.cell(x0+x,j,k);
            if(g.erase(id))removed.push_back(id);
        }
    }
    return removed.size()-before;
}
}
