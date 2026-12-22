#pragma once
#include "WoodAtoms.hpp"
#if __APPLE__
#include <dispatch/dispatch.h>
#endif

namespace sw::wood {

// Green wood can bend elastically before a crack opens. These material
// coefficients apply to the uncut fibres. Quality and nearby exposed cells
// alter the local demand at the individual bond, even on one cross section.
namespace bending {
constexpr float tension=24.e6f,compression=20.e6f,shear=5.6e6f;
constexpr float fractureWork=880.f; // joules per square metre of exposed grain

struct Load {
    V3 moment{},force{};
    float span=0,energy=0;
    explicit Load(const BranchStrain::Bend& b) {
        moment=b.peak*(b.stiffness*b.capacity);
        span=b.incidentWeight>0?b.incidentSpan/b.incidentWeight:b.length;
        span=std::clamp(span,std::min(b.length,.5f*WoodGrid{}.pitch),b.length);
        force=cross(moment,b.axis)/span;
        energy=.5f*simd_dot(moment,b.peak);
    }
    Slice section(const Mesh& m,int limb,const WoodGrid& g,int row,float x) const {
        return sectionAt(m,limb,g,row,force,moment*(1-x/span),true);
    }
};

// A narrow shoot can occupy less than one cell across. Evaluate strain
// at the outer edges of the actual clipped bond instead of assuming that
// its centre, which can be on the neutral axis, carries all the strain.
inline float demand(const Stress& state,const Slice::Fibre& fibre,const kerf::Section& solid) {
    const auto& g=solid.grid;
    auto ring=solid.face(kerf::detail::unitCell(g,fibre.atom),1,1);
    float low=0,high=0;
    V3 p=g.local(state.centroid)/g.pitch;
    for (int k=0;k<ring.count;k++) {
        V3 d=ring.p[k]-p;
        float pressure=state.normal+g.pitch*(state.dx*d.x+state.dz*d.z);
        low=std::min(low,pressure);high=std::max(high,pressure);
    }
    float axial=std::max(high/tension,-low/compression);
    return (sq(axial)+sq(state.shear/shear))/sq(fibre.limit);
}

// For a tapered cantilever the maximum nominal stress need not be at
// the base. Use its analytic maximum only to cull unloaded forks. When
// the margin is small the solver below checks each original grain row.
inline float nominal(const BranchStrain::Bend& b,const TreeLimb& l,const Load& applied) {
    float taper=(l.r0-l.r1)/(l.r0*b.length);
    float x=0;
    if(taper>0) x=std::clamp((3*applied.span*taper-1)/(2*taper),0.f,
                   std::max(0.f,std::min(applied.span,b.length-.012f)));
    float ratio=std::max(.0001f,1-taper*x);
    return simd_length(applied.moment)*(1-x/applied.span)*l.r0/(b.section*ratio*ratio*ratio);
}
struct Site {
    int limb=-1,row=0;
    float x=0,demand=1;
    Load applied;
    explicit Site(const BranchStrain::Bend& b):applied(b){}
};

// A cross section bears repeated loads while its material geometry
// stays identical. Bound its maximum pressure by the largest eigenvalue
// of the inverse area tensor, the most distant corner and the weakest
// bond. Only a section which can exceed the current maximum needs to
// clip and inspect the individual grain faces again.
inline BranchStrain::Bend::Limit limitOf(const Slice& s,const WoodGrid& g) {
    float xx=0,zz=0,xz=0,weak=INFINITY;
    for(auto& fibre:s.fibres){
        V3 d=fibre.q-s.center;
        float x=simd_dot(g.x,d),z=simd_dot(g.z,d);
        xx+=fibre.area*(x*x+fibre.area/12);
        zz+=fibre.area*(z*z+fibre.area/12);
        xz+=fibre.area*x*z;
        weak=std::min(weak,fibre.limit);
    }
    float det=std::max(1.e-25f,xx*zz-xz*xz);
    float inverse=.5f*(xx+zz+sqrtf(sq(xx-zz)+4*xz*xz))/det;
    float eccentricity=simd_distance(s.center,s.p)+.00002f;
    float radial=s.radius+eccentricity+.00002f;
    float weight=1.001f/weak;
    return {eccentricity,weight/(s.area*compression),weight/(s.area*shear),
            weight*radial*inverse/compression};
}

inline void inspect(Mesh& m,const BranchStrain::Bend& b,Site& worst,float& peakStrain) {
    const auto& l=m.limbs[b.limb];
    if (l.grams<2||b.length<.024f||simd_length_squared(b.peak)<1.e-17f) return;
    Load applied(b);
    float estimate=nominal(b,l,applied);
    peakStrain=std::max(peakStrain,estimate/BranchStrain::modulus);
    bool damaged=l.netVolume>0||b.capacity<1.f;
    if (!damaged&&estimate<compression*.5f) return;
    if (applied.energy<1.e-9f) return;
    auto& grid=activate(m,b.limb);
    float low=grid.local(l.a).y;
    int first=std::max(1,int(ceilf((low+.012f)/grid.pitch)));
    float limit=low+std::min(applied.span,b.length-.012f);
    int last=std::min(grid.ny-1,int(floorf(limit/grid.pitch)));
    kerf::Section solid(l,grid);
    if(b.limits.empty())b.limits.resize(grid.ny);
    float force=simd_length(applied.force),moment=simd_length(applied.moment);
    float axial=fabsf(simd_dot(applied.force,grid.y));
    // Distinct rows read the same material and write disjoint bounds.
    // Combine maxima in grain order to preserve the serial tie break.
    auto range=[&](int begin,int end,Site& worst){
        for(int row=begin;row<end;row++){
            float x=row*grid.pitch-low;
            if(x<.012f||x>b.length-.012f||x>applied.span)continue;
            auto& limit=b.limits[row];
            if(limit.bending>0){
                float bending=moment*(1-x/applied.span)+force*limit.eccentricity;
                float high=sq(axial*limit.axial+bending*limit.bending)+sq(force*limit.shear);
                if(high<worst.demand)continue;
            }
            auto slice=applied.section(m,b.limb,grid,row,x);
            if(slice.fibres.empty())continue;
            if(!limit.bending)limit=limitOf(slice,grid);
            auto state=stress(slice,grid);
            for(auto& fibre:slice.fibres) {
                float u=demand(state,fibre,solid);
                if (u>worst.demand) {
                    worst.limb=b.limb;worst.row=row;worst.x=x;
                    worst.demand=u;worst.applied=applied;
                }
            }
        }
    };
#if __APPLE__
    int rows=last-first+1;
    if(rows>=24&&rows*grid.layer()>=6000){
        constexpr int jobs=6;
        std::vector<Site> local(jobs,worst);
        auto run=[&](size_t job){
            int k=int(job);
            range(first+rows*k/jobs,first+rows*(k+1)/jobs,local[k]);
        };
        dispatch_apply_f(jobs,DISPATCH_APPLY_AUTO,&run,[](void* f,size_t i){
            (*static_cast<decltype(run)*>(f))(i);
        });
        for(auto& site:local)if(site.demand>worst.demand)worst=site;
        return;
    }
#endif
    range(first,last+1,worst);
}

struct Fracture {
    Result cut;
    std::vector<int> severed;
    void rollback(Mesh& m) const {
        auto& grid=activate(m,cut.limb);
        for (int id:severed) grid.bonds[id]|=2;
    }
};

// Re-equilibrate after a break. Cracks remove longitudinal links, leaving
// every solid cell attached to its own side. No new mass or chip is emitted
// when a bent branch opens cleanly along a surviving material boundary.
inline Fracture solve(Mesh& m,BranchStrain& modes,float& peakStrain,float& peakBend) {
    Fracture result;
    if(modes.bends.empty())return result;
    Site worst(modes.bends.front());
    for(auto& b:modes.bends){
        peakBend=std::max(peakBend,simd_length(b.peak));
        inspect(m,b,worst,peakStrain);
    }
    if(worst.limb<0)return result;
    auto& cut=result.cut;
    cut.limb=worst.limb;
    auto& g=activate(m,cut.limb);
    kerf::Section solid(m.limbs[cut.limb],g);
    auto& b=modes.bends[modes.index(cut.limb)];
    float budget=worst.applied.energy;
    while (true) {
        auto slice=worst.applied.section(m,cut.limb,g,worst.row,worst.x);
        if(slice.fibres.empty()){
            cut.separated=!result.severed.empty();
            break;
        }
        auto field=stress(slice,g);
        bool snapped=false;
        for(auto& fibre:slice.fibres) {
            float cost=fractureWork*fibre.area*quality(m.treeId,g.uid,fibre.atom);
            if(cost>budget||demand(field,fibre,solid)<=1)continue;
            if(g.sever(fibre.atom,1)){
                snapped=true;
                result.severed.push_back(fibre.atom);
                budget-=cost;
            }
        }
        if(!snapped)break;
        cut.hinge=std::move(slice);
    }
    cut.failed=int(result.severed.size());
    cut.energy=worst.applied.energy-budget;
    if(cut.failed&&!cut.separated) {
        b.limits.clear();
        b.angle*=sqrtf(std::max(0.f,budget/worst.applied.energy));
        modes.refresh();
    }
    return result;
}

}
}
