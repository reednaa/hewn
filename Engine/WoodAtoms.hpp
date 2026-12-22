#pragma once
#include "Kerf.hpp"
#include <unordered_set>
#include "Stroke.hpp"
#include "TimberDynamics.hpp"

namespace sw::wood {

// Cells are implicit in an undisturbed taper. Resolve a limb to the same
// fixed grain coordinates on first contact. An outer cell only contains
// the actual part of the cell inside the original polygonal bark.
inline WoodGrid lattice(const Mesh& m,int limb){
    const auto& l=m.limbs[limb];
    WoodGrid grid;
    grid.uid=l.uid;
    grid.grain=hash32(l.uid^uint32_t(m.treeId)^hash32(uint32_t(m.treeId>>32)))|1u;
    float length=simd_distance(l.a,l.b);
    grid.y=unit(l.b-l.a);
    V3 radial=treeparts::point(m.v[l.first])-l.a;
    radial-=grid.y*simd_dot(grid.y,radial);
    grid.z=unit(cross(radial,grid.y));
    grid.x=unit(cross(grid.y,grid.z));
    int rings=std::max(1,int(ceilf(std::max(l.r0,l.r1)/grid.pitch)));
    grid.nx=grid.nz=2*rings+1;
    grid.ny=std::max(1,int(ceilf(length/grid.pitch)));
    grid.origin=l.a-(grid.x+grid.z)*((rings+.5f)*grid.pitch);
    grid.initialize(length,l.r0,l.r1,l.sides);
    return grid;
}
inline WoodGrid& activate(Mesh& m,int limb){
    auto uid=m.limbs[limb].uid;
    for(auto& grid:m.grids)if(grid.uid==uid)return grid;
    return m.grids.emplace_back(lattice(m,limb));
}
inline float quality(uint64_t tree,uint32_t limb,int atom){
    uint32_t seed=uint32_t(tree)^uint32_t(tree>>32);
    float grain=.83f+.34f*(hash32(seed)&1023)/1023.f;
    return grain*(.76f+.48f*(hash32(hash32(limb^seed)^uint32_t(atom))&1023)/1023.f);
}
inline int selectedLimb(const Mesh& m,int face){
    auto it=std::lower_bound(m.limbs.begin(),m.limbs.end(),face,[](auto& l,int offset){
        return int(l.first+l.count)<=offset;
    });
    if(it==m.limbs.end()||face<int(it->first)||it->role==TreeRole::Foliage)return -1;
    return int(it-m.limbs.begin());
}
struct Slice {
    int row=0;
    V3 p{};
    float radius=0;
    float area=0,utilization=0;
    V3 load{},moment{},center{};
    struct Fibre {
        int atom;
        uint32_t first,end;
        V3 q;
        float area,limit;
    };
    std::vector<Fibre> fibres;
    std::vector<V2> outline;
};
struct Result {
    int limb=-1;
    int low=0,high=0;
    float energy=0,penetration=0;
    std::vector<int> removed;
    std::vector<Mesh> fragments;
    kerf::Chunks addresses;
    int grams=0;
    int failed=0;
    bool separated=false;
    Slice hinge{};
    WoodSplit split;
};

// The beam calculation finds an initiation site. Resolve the actual
// failure surface only in its neighbourhood, in original grain coordinates.
struct CrackFront {
    WoodSplit split;
    struct Fibre {
        V3 offset{};
        float strength=0,sideWork=0;
        bool live=false;
    };
    std::vector<Fibre> fibres;
};

// The edge deforms a local wedge. Propagation starts at the stone's
// sampled surface, spends kinetic energy breaking bonds in order of
// penetration and stops at the first section the edge cannot displace.
// A thin glancing impact can spend its energy without releasing an atom.
inline std::vector<int> penetrate(const Mesh& m,int limb,const WoodGrid& grid,
                                  const WoodImpact& hit,Result& result){
    const auto& branch=m.limbs[limb];
    V3 axis=grid.y;
    V3 direction=unit(hit.motion);
    float axial=simd_dot(direction,axis);
    float across=sqrtf(std::max(0.f,1.f-axial*axial));
    if(across<.055f)return {};
    V3 forward=unit(direction-axis*axial);
    V3 tangent=unit(cross(axis,forward));
    V3 closest=blend(branch.a,branch.b,saturate(treeparts::projection(branch,hit.point)));
    float incidence=std::clamp(-simd_dot(unit(hit.point-closest),forward),.11f,1.f);
    float budget=hit.energy*(.47f+.53f*across)*(.66f+.34f*incidence);
    result.energy=budget;
    if(budget<.006f)return {};
    float reach=std::clamp(.052f+.0028f*budget,.024f,.172f);
    // The direction along the cutting edge, including its actual tilt.
    float u0=0,u1=0,v0=0,v1=0;
    for(V3 p:hit.contacts){
        V3 d=p-hit.point;
        float u=simd_dot(d,tangent),v=simd_dot(d,axis);
        u0=std::min(u0,u);u1=std::max(u1,u);
        v0=std::min(v0,v);v1=std::max(v1,v);
    }
    float center=(v0+v1)*.5f;
    float tipWidth=std::max(.006f,.37f*(v1-v0));
    float bevel=std::clamp(.23f+1.75f*hit.thickness,.25f,.54f);
    float tilt=std::clamp(axial/std::max(.1f,across),-1.f,1.f);
    V3 where=grid.local(hit.point);
    float padding=reach*(fabsf(tilt)+bevel)+.04f;
    int lo=std::clamp(int(floorf((where.y+v0-padding)/grid.pitch)),0,grid.ny-1);
    int hi=std::clamp(int(ceilf((where.y+v1+padding)/grid.pitch)),0,grid.ny-1);
    struct StrikeCell {float travel,forward;int id;};
    std::vector<StrikeCell> wave;
    float pitch=grid.pitch;
    V3 step=grid.x*pitch;
    // Project the bevel onto the cross section once. Each column only
    // needs a short axial interval where the actual edge might reach it.
    // Retest the exact travel for every candidate in the same arithmetic
    // order as a full scan, including the surface skin of tilted stems.
    float tolerance=.0001f;
    wave.reserve(size_t(.35f*reach*reach*reach/(pitch*pitch*pitch)));
    for(int k=0;k<grid.nz;k++){
        V3 base=grid.center(grid.cell(0,lo,k))-hit.point;
        for(int i=0;i<grid.nx;i++){
            V3 q=base+step*float(i);
            float f=simd_dot(q,forward);
            if(f<-.037f-tolerance||f>reach+tolerance)continue;
            float edge=simd_dot(q,tangent);
            float sides=std::max({0.f,u0-edge,edge-u1});
            float left=reach-std::max(f,0.f)-1.4f*sides;
            if(left< -tolerance)continue;
            float band=tipWidth+left*bevel+2*tolerance;
            float mid=center+tilt*f*.56f-simd_dot(q,axis);
            int j0=std::max(lo,lo+int(floorf((mid-band)/pitch)));
            int j1=std::min(hi,lo+int(ceilf((mid+band)/pitch)));
            for(int j=j0;j<=j1;j++){
                int id=grid.cell(i,j,k);
                if(grid.state.at(j,k*grid.nx+i)!=1)continue;
                V3 delta=grid.center(grid.cell(0,j,k))-hit.point;
                V3 d=delta+step*float(i);
                float along=simd_dot(d,forward);
                if(along<-.037f||along>reach)continue;
                float acrossEdge=simd_dot(d,tangent);
                float side=std::max({0.f,u0-acrossEdge,acrossEdge-u1});
                // Splitting along the grain opens both cheeks of the cut.
                // The blade thickness expands that opening toward the exit.
                float rise=simd_dot(d,axis)-center-tilt*along*.56f;
                float span=std::max(0.f,fabsf(rise)-tipWidth);
                float travel=std::max(0.f,along)+side*1.4f+span/bevel;
                if(travel>reach)continue;
                wave.push_back({travel+pitch*.27f*quality(m.treeId,branch.uid,id),along,id});
            }
        }
    }
    auto earlier=[](const auto& a,const auto& b){
        return a.travel==b.travel?a.id<b.id:a.travel<b.travel;
    };
    // Usually only the first few percent of this wave consume the
    // available work. Partition and sort further bands only as needed.
    size_t bound=0;
    size_t batch=std::max(size_t(32),size_t(1.6f*budget/(pitch*pitch*800.f)));
    std::vector<int> cells;
    result.low=grid.ny;
    float intactVolume=treeparts::volume(branch);
    float unitVolume=pitch*pitch*pitch;
    float lost=0;
    kerf::Section profile(branch,grid);
    for(size_t index=0;index<wave.size();index++){
        if(index==bound){
            bound=std::min(index+batch,wave.size());
            if(bound<wave.size())std::nth_element(wave.begin()+index,wave.begin()+bound,wave.end(),earlier);
            std::sort(wave.begin()+index,wave.begin()+bound,earlier);
        }
        auto& atom=wave[index];
        const int id=atom.id;
        float volume=profile.volume(id);
        if(volume<unitVolume*.000001f)continue;
        auto n=[&](int axis){
            return int(grid.linked(id,axis))+int(grid.linked(grid.adjacent(id,axis,-1),axis));
        };
        // End-grain bonds consume more fracture work than lateral ones.
        float energy=quality(m.treeId,branch.uid,id)*powf(volume/unitVolume,2.f/3.f)*
            sq(pitch)*(.5f*(n(0)+n(2)+n(3))*55.33f+.5f*n(1)*618.f+61.f);
        if(energy>budget)break;
        if(lost+volume>intactVolume*.986f)break;
        cells.push_back(id);
        budget-=energy;
        lost+=volume;
        result.penetration=std::max(result.penetration,atom.forward);
        result.low=std::min(result.low,grid.iy(id));
        result.high=std::max(result.high,grid.iy(id));
    }
    result.energy-=budget;
    return cells;
}

// A convex stone loads a patch of wood in compression. The contact point
// and normal come from the collision of an actual vertex with a rock face.
// Only connected atoms reached from the impacted surface can be crushed.
// Compressive work grows with volume. Splitting carries the cost of the
// bonds at the sides, with grain resisting cross-cutting more strongly.
inline std::vector<int> crush(const Mesh& m,int limb,const WoodGrid& grid,
                              const WoodImpact& hit,Result& result){
    const auto& l=m.limbs[limb];
    const float pitch=grid.pitch;
    const V3 inward=unit(hit.motion);
    const float budget=hit.energy;
    // Blunt contact loads a finite area even on a finer lattice. Yield
    // requires enough work to crush a 2 mm bark layer and start a split
    // across the loaded patch. Each released atom pays its actual cost.
    float footprint=std::max(.0001f,pitch*pitch);
    if(budget<footprint*(.002f*1.03e5f+319.f))return {};
    float pressure=hit.momentum/(.006f*footprint);
    if(pressure<1.6e6f)return {};
    auto local=grid.local(hit.point)/pitch;
    kerf::Section profile(l,grid);
    int seed=-1;
    float distance=INFINITY;
    for(int j=-1;j<=1;j++)for(int i=-1;i<=1;i++)for(int k=-1;k<=1;k++){
        int id=grid.cell(int(floorf(local.x))+i,int(floorf(local.y))+j,int(floorf(local.z))+k);
        if(!grid.solid(id))continue;
        V3 d=grid.center(id)-hit.point;
        float err=simd_length_squared(d-inward*(.34f*pitch));
        if(err>=distance||profile.volume(id)<1.e-11f)continue;
        distance=err;seed=id;
    }
    if(seed<0)return {};
    struct Candidate {float cost;int id;};
    auto later=[](Candidate a,Candidate b){return a.cost==b.cost?a.id>b.id:a.cost>b.cost;};
    std::vector<Candidate> fringe;
    std::unordered_set<int> visited;
    auto offer=[&](int id){
        if(!visited.insert(id).second)return;
        V3 d=grid.center(id)-hit.point;
        float depth=std::max(0.f,simd_dot(d,inward));
        V3 tangent=d-inward*depth;
        float along=simd_dot(tangent,grid.y);
        float priority=simd_length_squared(tangent)-.47f*along*along+4.2f*depth*depth;
        fringe.push_back({priority*quality(m.treeId,l.uid,id),id});
        std::push_heap(fringe.begin(),fringe.end(),later);
    };
    offer(seed);
    std::vector<int> cells;
    result.low=grid.ny;
    float volume=0;
    while(!fringe.empty()){
        std::pop_heap(fringe.begin(),fringe.end(),later);
        int id=fringe.back().id;fringe.pop_back();
        float v=profile.volume(id);
        if(v<1.e-11f)continue;
        float resistance=quality(m.treeId,l.uid,id);
        float work=resistance*(v*1.03e5f+powf(v,2.f/3.f)*319.f);
        if(volume+v>treeparts::volume(l)*.95f||result.energy+work>budget)break;
        volume+=v;
        result.energy+=work;
        cells.push_back(id);
        result.low=std::min(result.low,grid.iy(id));
        result.high=std::max(result.high,grid.iy(id));
        for(int axis=0;axis<4;axis++){
            int before=grid.adjacent(id,axis,-1);
            if(grid.linked(id,axis))offer(grid.adjacent(id,axis,1));
            if(grid.linked(before,axis))offer(before);
        }
    }
    return cells;
}

struct Supported {
    float mass=0;
    V3 center{};
    void add(float kg,V3 p){center+=p*kg;mass+=kg;}
};
// Only material on the far side of this cross section loads its bonds.
// A heavy off-axis branch can reverse the bending moment.
inline Supported load(const Mesh& m,int limb,V3 at){
    const auto& base=m.limbs[limb];
    float t=saturate(treeparts::projection(base,at));
    Supported s;
    std::vector<bool> arm(m.limbs.size());
    for(int i=limb;i<int(m.limbs.size());i++){
        const auto& l=m.limbs[i];
        if(i!=limb){
            if(l.parent<limb)continue;
            arm[i]=l.parent==limb?l.attach>=t:arm[l.parent];
            if(!arm[i])continue;
        }
        float u=i==limb?t:0;
        float a=blend(l.r0,l.r1,u),b=l.r1;
        float sum=a*a+a*b+b*b;
        float f=sum>0?(a*a+2*a*b+3*b*b)/(4*sum):.5f;
        float weight=i==limb?(1-u)*sum/std::max(1.e-9f,sq(l.r0)+l.r0*l.r1+sq(l.r1)):1.f;
        if(l.role==TreeRole::Foliage&&l.u1<1.f)f*=l.u1;
        s.add(l.kilograms()*weight,blend(l.a,l.b,blend(u,1.f,f)));
    }
    if(s.mass)s.center/=s.mass;
    return s;
}
// Build the surviving atom cross section for a specified internal load.
// An axe supplies an edge force. During a fall the elastic solver supplies
// the transmitted sectional force and moment directly.
inline Slice sectionAt(const Mesh& m,int limb,const WoodGrid& g,int row,V3 force,V3 moment,
                       bool clipped=false,CrackFront* front=nullptr){
    auto& l=m.limbs[limb];
    Slice slice;
    slice.row=row;
    slice.p=l.a+g.y*(row*g.pitch-g.local(l.a).y);
    float t=treeparts::projection(l,slice.p);
    if(t<=0||t>=1)return slice;
    slice.radius=blend(l.r0,l.r1,t);
    slice.load=force;
    slice.moment=moment;
    V3 offset{};
    float area=sq(g.pitch);
    auto [cx,cz]=std::pair{g.nx/2,g.nz/2};
    kerf::Section profile(l,g);
    int first=(row-1)*g.layer();
    std::vector<uint8_t> links(g.layer()+2*g.nx);
    auto section=links.data()+g.nx;
    if(front){
        for(int c=0;c<g.layer();c++)section[c]=front->fibres[c].live?2:0;
    }else g.bonds.layer(row-1,section);
    slice.fibres.reserve(g.layer());
    if(clipped)slice.outline.reserve(6*size_t(g.layer()));
    float inradius=slice.radius*cosf(pi/l.sides);
    for(int k=0;k<g.nz;k++){
      V2 delta=voronoi::Footprint(k).centroid()-.5f;
      for(int i=0;i<g.nx;i++){
        int col=k*g.nx+i;
        if(!(section[col]&2))continue;
        int end=front?front->split.height[col]:row;
        int id=(end-1)*g.layer()+col;
        float x=g.pitch*(i-cx+delta.x),z=g.pitch*(k-cz+delta.y);
        float r2=x*x+z*z;
        V3 d=g.x*x+g.z*z+g.y*((end-row)*g.pitch);
        float a=area;
        auto start=uint32_t(slice.outline.size());
        if(clipped||end!=row||r2>sq(std::max(0.f,inradius-g.pitch))){
            auto face=profile.bond(id,clipped?&slice.outline:nullptr);
            if(!(face.area>0))continue;
            a=std::min(area,face.area);
            d=face.center-slice.p;
        }
        // Local tensile stress rises at a crack tip. Only a missing
        // neighbour inside the original limb is a crack, not free bark.
        float exposure=0;
        for(int shift:{1,-1,g.nx,-g.nx}){
            int n=first+col+shift;
            if(section[n-first]&2)continue;
            int steps=0;
            while(steps<26&&n>=first&&n<first+g.layer()&&
                  (g.removed(n)||g.removed(n+g.layer())||(g.solid(n)&&g.solid(n+g.layer())&&!(section[n-first]&2)))){
                ++steps;n+=shift;
            }
            exposure=std::max(exposure,float(steps));
        }
        float intensity=1.f+1.75f*sqrtf(exposure);
        if(front)front->fibres[col].offset=d;
        float strength=front?front->fibres[col].strength:quality(m.treeId,g.uid,id);
        slice.fibres.push_back({id,start,uint32_t(slice.outline.size()),slice.p+d,a,strength/intensity});
        offset+=d*a;slice.area+=a;
      }
    }
    if(slice.area>0)offset/=slice.area;
    slice.center=slice.p+offset;
    slice.moment-=cross(offset,slice.load);
    return slice;
}


inline Slice section(const Mesh& m,int limb,const WoodGrid& g,int row,V3 gravity,const WoodImpact& hit,bool rooted){
    auto& l=m.limbs[limb];
    Slice slice;
    slice.row=row;
    slice.p=l.a+g.y*(row*g.pitch-g.local(l.a).y);
    float t=treeparts::projection(l,slice.p);
    if(t<=0||t>=1)return slice;
    slice.radius=blend(l.r0,l.r1,t);
    auto supported=load(m,limb,slice.p);
    slice.load=gravity*supported.mass;
    if(!rooted)slice.load*=.33f;
    // A supported horizontal section also sees the transverse shock as
    // bending between its two supports. The contact lasts a few ms.
    float shock=hit.momentum/(hit.stone?.018f:.005f);
    V3 force=unit(hit.motion)*shock;
    if(!rooted)force*=1.32f;
    V3 arm=supported.center-slice.p;
    float link=rooted?.19f:std::min(.61f,simd_length(arm));
    slice.moment=cross(arm,slice.load)+cross(g.y*link,force);
    slice.load+=force;
    return sectionAt(m,limb,g,row,slice.load,slice.moment);
}

// Equilibrate the exact remaining longitudinal links. In the frame of the
// grain the linear strain field has three unknowns (shortening and two
// bending curvatures). The area-weighted second moment matrix includes
// off-diagonal terms because a chipped section is rarely symmetric.
struct Stress {
    float normal=0,dx=0,dz=0,shear=0;
    V3 centroid{},x{},z{};
    float demand(const Slice::Fibre& f)const{
        V3 d=f.q-centroid;
        float pressure=normal+dx*simd_dot(d,x)+dz*simd_dot(d,z);
        float strength=(pressure>0?2.87e6f:2.24e6f)*f.limit;
        return sq(pressure/strength)+sq(shear/(.94e6f*f.limit));
    }
};
inline Stress stress(const Slice& s,const WoodGrid& grid){
    Stress out;
    out.centroid=s.center;out.x=grid.x;out.z=grid.z;
    float xx=0,xz=0,zz=0;
    for(auto& fibre:s.fibres){
        auto d=fibre.q-s.center;
        float a=simd_dot(grid.x,d),b=simd_dot(grid.z,d);
        xx+=fibre.area*(a*a+fibre.area/12);
        zz+=fibre.area*(b*b+fibre.area/12);
        xz+=fibre.area*a*b;
    }
    float determinant=std::max(1.e-25f,xx*zz-xz*xz);
    float load=simd_dot(s.load,grid.y);
    out.normal=load/std::max(1.e-12f,s.area);
    out.shear=simd_length(s.load-grid.y*load)/std::max(1.e-12f,s.area);
    float ux=simd_dot(s.moment,grid.z),uz=-simd_dot(s.moment,grid.x);
    out.dx=(zz*ux-xz*uz)/determinant;
    out.dz=(xx*uz-xz*ux)/determinant;
    return out;
}
// A weak region spans several neighbouring fibres. Its position is a
// material property, independent of the strike, pose and order of visits.
inline float toughness(uint64_t tree,const WoodGrid& g,int id){
    uint32_t seed=hash32(uint32_t(g.iy(id))^g.grain);
    float patch=noise(g.ix(id)*.19f,g.iz(id)*.19f,seed);
    return quality(tree,g.uid,id)*(.52f+.96f*patch);
}

inline int bondOrigin(const WoodGrid& g,int id,int axis,int sign){
    return sign>0?id:g.adjacent(id,axis,-1);
}

// Advance from the most overloaded fibre through its six neighbours.
// At each step compare cutting across the grain with peeling the cheap
// side bonds to reach a weaker end above or below the advancing crack.
// Stop at a void or an earlier break. Never jump across a missing fibre.
template<class Demand>
inline CrackFront traceCrack(const Mesh& m,const WoodGrid& g,const Slice& start,Demand demand){
    const int stride=g.layer(),row=start.row;
    CrackFront front;
    auto& path=front.split;
    path.row=path.first=path.last=row;
    path.height.assign(stride,row);
    front.fibres.resize(stride);
    auto field=stress(start,g);
    V2 center=g.local(field.centroid).xz/g.pitch;
    enum State {Missing,Intact,Pending,Reached};
    struct Site {float load=0;State state=Missing;int index=0;};
    std::vector<Site> sites(stride);
    int seed=-1,ordinal=0;
    for(auto& f:start.fibres){
        int c=f.atom%stride;
        sites[c]={demand(field,f,start,center),Intact,ordinal++};
        if(seed<0||sites[c].load>sites[seed].load)seed=c;
    }
    // Bound the search by the local radius and by the ends of this piece.
    int reach=std::clamp(int(ceilf(.65f*start.radius/g.pitch)),3,16);
    auto [begin,end]=g.shaft();
    int lo=std::max(begin+1,row-reach),hi=std::min(end-1,row+reach);
    // The fracture order depends on previously chosen neighbours. Only
    // the material tests are independent. Precompute the viable height
    // interval for large sections, stopping at the first break as before.
    struct Sample {float strength=0;bool intact=false;};
    auto probe=[&](int c,int h){
        int id=(h-1)*stride+c;
        if(!g.solid(id)||!g.solid(id+stride))return Sample{};
        return Sample{toughness(m.treeId,g,id),g.linked(id,1)};
    };
    int levels=hi-lo+1;
    std::vector<Sample> resistance;
    if(ordinal>=256&&levels>0){
        resistance.resize(size_t(levels)*ordinal);
        int jobs=std::min(12,ordinal/96);
        workRanges(jobs,[&](int job){
            for(int i=ordinal*job/jobs;i<ordinal*(job+1)/jobs;i++){
                int c=start.fibres[i].atom%stride;
                auto record=[&](int h){
                    auto& sample=resistance[i*levels+(h-lo)];
                    sample=probe(c,h);
                    return sample.intact;
                };
                record(row);
                for(int h=row+1;h<=hi;h++)if(!record(h))break;
                for(int h=row-1;h>=lo;h--)if(!record(h))break;
            }
        });
    }
    constexpr float peel=.044f;
    auto weaker=[&](int a,int b){
        return sites[a].load==sites[b].load?a>b:sites[a].load<sites[b].load;
    };
    std::vector<int> pending;
    auto push=[&](int c){
        sites[c].state=Pending;
        pending.push_back(c);
        std::push_heap(pending.begin(),pending.end(),weaker);
    };
    if(seed>=0)push(seed);
    int next=0;
    for(;;){
        if(pending.empty()){
            // A deep notch may leave several unconnected ligaments.
            while(next<stride&&sites[next].state!=Intact)++next;
            if(next==stride)break;
            push(next);
        }
        std::pop_heap(pending.begin(),pending.end(),weaker);
        int c=pending.back();pending.pop_back();
        int neighbours[6],count=0;
        for(int axis:{0,2,3})for(int sign:{-1,1}){
            int n=g.adjacent(c,axis,sign);
            if(n<0)continue;
            if(sites[n].state==Intact)push(n);
            if(sites[n].state==Reached)neighbours[count++]=path.height[n];
        }
        float best=INFINITY;
        auto consider=[&](int h){
            auto [strength,intact]=resistance.empty()?probe(c,h):resistance[sites[c].index*levels+(h-lo)];
            if(!strength)return false;
            float cost=intact?strength:0;
            // A longer detour unloads the tip. Each already opened
            // neighbour also contributes the length of the new side seam.
            cost+=.012f*std::abs(h-row);
            for(int i=0;i<count;i++)cost+=peel*std::abs(h-neighbours[i]);
            if(cost<best){
                best=cost;path.height[c]=h;
                front.fibres[c].strength=strength;
            }
            return intact;
        };
        consider(row);
        if(count){
            for(int h=row+1;h<=hi;h++)if(!consider(h))break;
            for(int h=row-1;h>=lo;h--)if(!consider(h))break;
        }
        sites[c].state=Reached;
        path.first=std::min(path.first,path.height[c]);
        path.last=std::max(path.last,path.height[c]);
    }
    // Price only intact links, once, now that both sides of every step
    // are known. A previously opened seam costs no additional work.
    for(auto& f:start.fibres){
        int c=f.atom%stride;
        auto& fibre=front.fibres[c];
        path.faces(g,c,[&](int id,int axis,int sign,bool){
            int lower=bondOrigin(g,id,axis,sign);
            if(!g.linked(lower,axis))return;
            fibre.live=true;
            if(axis!=1)fibre.sideWork+=peel*sq(g.pitch)*quality(m.treeId,g.uid,lower);
        });
    }
    return front;
}

// Once a path is chosen, peeling only removes fibres. Their clipped
// polygons, areas and lever arms in the original beam never move. Compact
// in the same order and recompute the crack-tip exposure and the neutral
// axis after each round. A dry bark edge contributes no exposure.
inline void redistribute(const WoodGrid& g,const CrackFront& front,const Slice& prior,
                         V3 moment,Slice& next,std::vector<uint8_t>& gaps){
    const int stride=g.layer(),nx=g.nx;
    if(gaps.empty()){
        gaps.resize(stride+2*nx);
        std::vector<uint8_t> layers(2*stride);
        g.state.layer(prior.row-1,layers.data());
        g.state.layer(prior.row,layers.data()+stride);
        for(int i=0;i<stride;i++){
            auto a=layers[i],b=layers[i+stride];
            gaps[nx+i]=!front.fibres[i].live&&(a==2||b==2||(a==1&&b==1));
        }
    }
    next.row=prior.row;next.p=prior.p;next.radius=prior.radius;
    next.load=prior.load;next.area=0;
    next.fibres.clear();next.outline.clear();
    next.fibres.reserve(prior.fibres.size());
    auto gap=gaps.data()+nx;
    V3 offset{};
    for(auto f:prior.fibres){
        int col=f.atom%stride;
        auto& cell=front.fibres[col];
        if(!cell.live)continue;
        int exposure=0;
        for(int shift:{1,-1,nx,-nx}){
            int n=col+shift,steps=0;
            while(steps<26&&gap[n]){++steps;n+=shift;}
            exposure=std::max(exposure,steps);
        }
        f.limit=cell.strength/(1.f+1.75f*sqrtf(float(exposure)));
        if(f.end!=f.first){
            uint32_t first=uint32_t(next.outline.size());
            next.outline.insert(next.outline.end(),prior.outline.begin()+f.first,prior.outline.begin()+f.end);
            f.first=first;f.end=uint32_t(next.outline.size());
        }
        next.fibres.push_back(f);
        offset+=cell.offset*f.area;next.area+=f.area;
    }
    if(next.area>0)offset/=next.area;
    next.center=next.p+offset;
    next.moment=moment-cross(offset,next.load);
}

// Project the uneven front onto the beam for each redistribution of
// load. Opening a fibre requires both its end and every intervening side
// bond. The exact failed links persist even if the crack arrests.
template<class Demand>
inline bool tear(const Mesh& m,int limb,WoodGrid& g,Result& result,Slice start,
                 float work,float& budget,bool clipped,Demand demand){
    auto front=traceCrack(m,g,start,demand);
    V3 moment=start.moment+cross(start.center-start.p,start.load);
    result.hinge=std::move(start);
    auto slice=sectionAt(m,limb,g,front.split.row,result.hinge.load,moment,clipped,&front);
    std::vector<uint8_t> gaps;
    for(;;){
        if(slice.fibres.empty()){
            // Roundoff can leave a topological edge with zero clipped
            // area at a bark tangent. Never hand a live bridge to detach.
            for(int c=0;c<g.layer();c++){
                int id=(front.split.height[c]-1)*g.layer()+c;
                if(front.fibres[c].live&&front.fibres[c].sideWork>0)return false;
                if(!g.linked(id,1))continue;
                if(kerf::bond(m,limb,g,id).area>0)return false;
                result.failed+=g.sever(id,1);
            }
            result.split=std::move(front.split);
            return true;
        }
        auto field=stress(slice,g);
        V2 center=g.local(field.centroid).xz/g.pitch;
        bool advanced=false;
        for(auto& f:slice.fibres){
            if(demand(field,f,slice,center)<=1)continue;
            int c=f.atom%g.layer();
            auto& fibre=front.fibres[c];
            float end=g.linked(f.atom,1)?f.area*fibre.strength:0;
            float cost=work*(end+fibre.sideWork);
            if(cost>budget)continue;
            front.split.faces(g,c,[&](int id,int axis,int sign,bool){
                result.failed+=g.sever(bondOrigin(g,id,axis,sign),axis);
            });
            fibre.live=false;
            if(!gaps.empty())gaps[c+g.nx]=1;
            advanced=true;
            budget-=cost;
        }
        if(!advanced)return false;
        std::swap(result.hinge,slice);
        redistribute(g,front,result.hinge,moment,slice,gaps);
    }
}

inline bool solve(const Mesh& m,int limb,WoodGrid& grid,Result& result,V3 gravity,
                  const WoodImpact& hit,bool rooted){
    auto& l=m.limbs[limb];
    auto [begin,end]=grid.shaft();
    int minRow=std::max(begin+1,result.low),maxRow=std::min(end-1,result.high+1);
    struct Candidate {Slice slice;float score=-1;};
    Candidate choice[6];
    int rows=std::max(0,maxRow-minRow+1);
    int jobs=rows*grid.layer()>=18000?std::min(rows,6):1;
    workRanges(jobs,[&](int job){
        auto& best=choice[job];
        for(int row=minRow+rows*job/jobs;row<minRow+rows*(job+1)/jobs;row++){
            float elevation=row*grid.pitch;
            if(elevation-grid.local(l.a).y<.012f||grid.local(l.b).y-elevation<.012f)continue;
            auto s=section(m,limb,grid,row,gravity,hit,rooted);
            auto solution=stress(s,grid);
            float demand=s.fibres.empty()?INFINITY:0.f;
            for(auto& f:s.fibres)demand=std::max(demand,solution.demand(f));
            if(demand<=best.score)continue;
            best.score=demand;best.slice=std::move(s);
        }
    });
    int best=0;
    for(int i=1;i<jobs;i++)if(choice[i].score>choice[best].score)best=i;
    auto& weakest=choice[best].slice;
    float greatest=choice[best].score;
    if(!weakest.row||greatest<1){result.hinge=std::move(weakest);return false;}
    // Contact work spent crushing the notch cannot be spent again to
    // break every remaining longitudinal bond in the same section. A
    // detached limb also carries elastic strain, resolved independently.
    float remaining=hit.stone?std::max(0.f,hit.energy-result.energy):INFINITY;
    float before=remaining;
    bool free=tear(m,limb,grid,result,std::move(weakest),618.f,remaining,false,
        [](const Stress& s,const Slice::Fibre& f,const Slice&,V2){return s.demand(f);});
    if(hit.stone)result.energy+=before-remaining;
    return free;
}

// Pull-out of the last yielding fibres. Each still resists at its actual
// lateral lever arm until extension pulls it out of the opposite surface.
struct Bridge {
    struct Tie {
        int atom;
        float lever,failure,force;
    };
    std::vector<Tie> ties;
    V3 local{},anchor{},axis{};
    float angle=0;
    float capacity()const{
        float total=0;
        for(auto& t:ties)total+=t.lever*t.force;
        return total;
    }
    void setup(const Slice& s,const WoodGrid& g,const shaping::Frame& pose,
               const TimberDynamics& motion,V3 impulse){
        local=s.center;
        anchor=pose.point(local);
        auto arm=motion.center(pose)-anchor;
        V3 torque=cross(arm,-Y*(9.81f*motion.mass));
        if(simd_length_squared(torque)<.04f)torque=cross(pose.direction(g.y),impulse);
        if(simd_length_squared(torque)<.00001f)torque=cross(pose.direction(g.y),X);
        axis=unit(torque);
        for(auto& f:s.fibres){
            float lever=simd_length(cross(axis,pose.direction(f.q-s.center)));
            lever=sqrtf(sq(lever)+sq(g.pitch)*.21f);
            float pullout=std::abs(g.iy(f.atom)+1-s.row)*g.pitch;
            float extension=g.pitch*(.13f+.44f*f.limit)+.12f*pullout;
            ties.push_back({f.atom,lever,extension,f.area*1.06e5f*f.limit});
        }
    }
    TimberTether tether(float dt,float inertia)const{
        float loss=0,k=0,d=0;
        for(auto& t:ties){
            float damage=saturate(fabsf(angle)*t.lever/t.failure);
            float limit=t.force*t.lever*(1-damage);
            loss+=limit;
            k+=limit*t.lever/t.failure*4.f;
        }
        k=std::min(k,.42f*inertia/(dt*dt));
        d=.18f*sqrtf(k*inertia);
        return {local,anchor,axis,k,d,loss,angle};
    }
    void advance(float delta){
        angle+=delta;
        std::erase_if(ties,[&](auto& t){return fabsf(angle)*t.lever>=t.failure;});
    }
};

// A stroke can do this work in separate fixed-order passes during its
// wind-up. Direct contacts use the very same passes synchronously.
struct FractureWork {
    Result result;
    std::vector<int> removed;
    WoodField oldBonds,oldState;
    void sweep(Mesh& m,const WoodImpact& hit){
        int limb=selectedLimb(m,hit.face);
        if(limb<0||hit.energy<=0)return;
        auto& l=m.limbs[limb];
        result.limb=limb;
        // Terminal twigs can shear at the joint without creating a chip.
        if(l.grams<3||simd_distance(l.a,l.b)<.034f){
            if(l.parent>=0&&hit.energy>pi*sq(l.r0)*680.f){
                result.separated=true;
                result.hinge.p=result.hinge.center=l.a;
            }
            return;
        }
        auto& grid=activate(m,limb);
        removed=hit.stone?crush(m,limb,grid,hit,result):penetrate(m,limb,grid,hit,result);
        if(removed.empty())return;
        oldBonds=grid.bonds;oldState=grid.state;
        for(int id:removed)grid.erase(id);
        kerf::releaseUnsupported(grid,removed);
    }
    void resolve(Mesh& m,const WoodImpact& hit,V3 gravity,bool rooted){
        if(removed.empty())return;
        auto& grid=activate(m,result.limb);
        result.separated=solve(m,result.limb,grid,result,gravity,hit,rooted);
        if(result.failed)kerf::releaseUnsupported(grid,removed);
    }
    void skin(Mesh& m,const WoodImpact& hit){
        if(removed.empty())return;
        auto& l=m.limbs[result.limb];
        auto& grid=activate(m,result.limb);
        float before=treeparts::volume(l);
        if(!kerf::bite(m,result.limb,grid,removed,result.fragments,&result.addresses,&oldBonds,&hit.contacts)){
            result.separated=false;
            grid.state=std::move(oldState);
            grid.bonds=std::move(oldBonds);
            return;
        }
        result.removed=std::move(removed);
        float loss=std::max(0.f,before-treeparts::volume(l));
        result.grams=std::clamp(int(lroundf(loss/before*l.grams)),1,std::max(1,int(l.grams)-2));
        l.grams-=result.grams;
    }
};

inline Result fracture(Mesh& m,const WoodImpact& hit,V3 gravity,bool rooted){
    FractureWork work;
    work.sweep(m,hit);
    work.resolve(m,hit,gravity,rooted);
    work.skin(m,hit);
    return std::move(work.result);
}
inline bool detach(Mesh& source,const Result& result,Mesh& high){
    if(!result.separated)return false;
    auto& l=source.limbs[result.limb];
    auto cut=treeparts::cutAt(source,result.limb,treeparts::projection(l,result.hinge.p));
    return cut.valid()&&kerf::separate(source,cut,high,result.split.row?&result.split:nullptr);
}
}

