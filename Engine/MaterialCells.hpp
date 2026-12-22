#pragma once
#include "Artifact.hpp"

namespace sw::cells {

// A jittered 3D Voronoi diagram. One site per unit box, with reciprocal
// links to the six face, twelve edge and eight corner neighbours. A link
// exists only where the sites share a positive area of bisector.
struct Lattice {
    uint32_t seed;
    V3 origin{};  // integer address of a cropped grid in the parent
    static constexpr int axes=13;
    static constexpr V3 steps[axes]={
        X,Y,Z,{1,1,0},{1,-1,0},{1,0,1},{1,0,-1},{0,1,1},{0,1,-1},
        {1,1,1},{1,1,-1},{1,-1,1},{1,-1,-1}
    };
    uint32_t key(V3 base,uint32_t salt)const{
        base+=origin;
        return hash32(uint32_t(int(base.x))*0x9e3779b9u ^ uint32_t(int(base.y))*0x52dce729u ^
                      uint32_t(int(base.z))*0x85ebca6bu ^ salt);
    }
    V3 site(V3 base)const{
        auto h=key(base,seed);
        // With displacement <= .12, even the worst site in the next
        // box beats a site two boxes away. At an axial distance .88
        // its squared advantage is .52, versus <= .48 across both
        // transverse axes (compare with the nearest transverse box).
        return base+.5f+(V3{float(h&1023),float((h>>10)&1023),float(h>>20&1023)}-511.5f)*(.12f/512);
    }
    V3 address(V3 p)const{
        V3 base=V3{floorf(p.x),floorf(p.y),floorf(p.z)},best=base;
        float distance=simd_distance_squared(site(base),p);
        for(auto step:steps)for(int sign:{-1,1}){
            V3 q=base+step*float(sign);
            float d=simd_distance_squared(site(q),p);
            if(d<distance){distance=d;best=q;}
        }
        return best;
    }
    // Work relative to the site to keep the clipping tolerances
    // independent of distance from the origin on kilometre-scale grids.
    struct Cell {
        V3 center,d[2*axes];
        Cell(const Lattice& grid,V3 base):center(grid.site(base)){
            int k=0;
            for(auto step:steps)for(int sign:{-1,1})
                d[k++]=grid.site(base+step*float(sign))-center;
        }
        float outside(V3 p)const{
            float gap=-INFINITY;
            for(auto v:d)gap=std::max(gap,simd_dot(p-center-v*.5f,unit(v)));
            return gap;
        }
        template<class P>void clip(P& polygon,int skip=-1)const{
            for(int i=0;i<2*axes&&polygon.count>=3;i++)
                if(i!=skip)polygon.trim(d[i],.5f*simd_length_squared(d[i]));
        }
        template<class P>void exterior(P& polygon)const{
            for(int k=0;k<polygon.count;k++)polygon.p[k]-=center;
            clip(polygon);
            for(int k=0;k<polygon.count;k++)polygon.p[k]+=center;
        }
        // Always emitted by the lower site, including for the other
        // side of a bond. The same corners serve both fracture faces.
        template<class P>void panel(P& p,int axis,V3& u,V3& v)const{
            int i=axis*2+1;
            V3 n=unit(d[i]),o=d[i]*.5f;
            u=unit(cross(fabsf(n.y)<.9f?Y:X,n));
            v=cross(n,u);
            p.push(o-2*u-2*v);p.push(o+2*u-2*v);
            p.push(o+2*u+2*v);p.push(o-2*u+2*v);
            clip(p,i);
            for(int k=0;k<p.count;k++)p.p[k]+=center;
        }
    };
};

// A shared weakness belongs to the pair, regardless of which grain is
// loaded first. Veins persist over several grains along the bedding.
inline float mineralBond(const Lattice& field,V3 a,V3 b,float bedding){
    float alignment=fabsf(unit(field.site(a)-field.site(b)).y);
    V3 mid=(a+b)*.5f+field.origin;
    float vein=noise(mid.x*.19f+mid.y*3,mid.z*.21f,field.seed);
    auto h=hash32(field.key(a,field.seed)^field.key(b,field.seed));
    return (.71f+.34f*vein+.3f*float(h>>8)/16777216.f)*(1-bedding*sq(alignment));
}

enum class Kind {Rock,Ore,Wood,Plant,Cord,Charcoal,Slag,Iron,Mixed};
inline Kind kind(const Artifact& a){
    auto& m=a.matter;
    if(m.iron)return Kind::Iron;
    if(m.ore)return Kind::Ore;
    if(m.carbon)return Kind::Charcoal;
    if(m.slag)return Kind::Slag;
    switch(a.item){
        case Item::Stone:return Kind::Rock;
        case Item::Log:case Item::Stick:return Kind::Wood;
        case Item::Fibre:return Kind::Plant;
        case Item::Cord:return Kind::Cord;
        default:return Kind::Mixed;
    }
}
inline uint32_t seed(const Artifact& a){
    return a.cellSeed?a.cellSeed:hash32(a.seed^uint32_t(a.id)^uint32_t(a.id>>32))|1u;
}

// The coordinates here are in the parent stock, before a piece was
// recentered. Lengths are effective bundle/grain scales in metres.
struct Structure {
    Kind type=Kind::Rock;
    Lattice field{};
    V3 origin{},scale{.004f,.004f,.004f};
    float split=1,roughness=1,twist=0,bedding=0,pores=0;
    Structure()=default;
    explicit Structure(const Artifact& a):type(kind(a)),field{seed(a)},origin(a.cellOrigin){
        float mass=float(std::max<int64_t>(1,a.milligrams()));
        switch(type){
            case Kind::Wood:scale={.0038f,.011f,.0038f};split=.36f;break;
            case Kind::Plant:scale={.0011f,.009f,.0011f};split=.17f;break;
            case Kind::Cord:scale={.0016f,.014f,.0016f};split=.34f;twist=tau/.046f;break;
            case Kind::Charcoal:scale={.003f,.003f,.003f};split=.55f;pores=.48f;break;
            case Kind::Ore:scale={.004f,.004f,.004f};bedding=.42f;pores=.25f*a.matter.ore/mass;break;
            case Kind::Slag:scale={.0026f,.0026f,.0026f};pores=.36f;break;
            case Kind::Iron:
                scale={.002f,.002f,.002f};
                roughness=.42f-.22f*smooth(500,1100,a.matter.temperature);
                pores=saturate(a.matter.slag/mass);
                break;
            default:scale={.004f,.004f,.004f};bedding=.33f;break;
        }
    }
    V3 local(V3 p)const{
        p+=origin;
        if(twist){
            float angle=-twist*p.y;
            p.xz=p.xz*cosf(angle)+V2{-p.z,p.x}*sinf(angle);
        }
        return p/scale;
    }
    float bond(V3 a,V3 b)const{
        V3 n=unit(field.site(b)-field.site(a));
        float strength;
        if(bedding)strength=mineralBond(field,a,b,bedding);
        else{
            auto h=hash32(field.key(a,field.seed)^field.key(b,field.seed));
            strength=(.68f+.64f*(float(h>>8)/16777216.f))*blend(split,1.f,fabsf(n.y));
        }
        auto pore=[&](V3 q){return (field.key(q,field.seed^713u)>>8)*(1.f/16777216.f)<pores;};
        if(pores&&(pore(a)||pore(b)))strength*=.38f;
        return strength;
    }
    struct Crossing {float height=0,resistance=1;};
    // Trace the guide normal through the containing cell. Take its two
    // exit faces as possible paths. A cheap bond can divert the crack,
    // while distance and a grazing angle penalise a long detour.
    Crossing crossing(V3 p,V3 n)const{
        V3 q=local(p),base=field.address(q),center=field.site(base);
        V3 ray=twist?(local(p+n*.00005f)-local(p-n*.00005f))/.0001f:n/scale;
        float reach=1/simd_length(ray);
        ray*=reach;
        float distance[2]={INFINITY,INFINITY};
        V3 other[2]{};
        for(auto step:field.steps)for(int sign:{-1,1}){
            V3 next=base+step*float(sign),delta=field.site(next)-center;
            float slope=simd_dot(ray,delta);
            if(fabsf(slope)<1.e-7f)continue;
            float t=simd_dot(center-q+.5f*delta,delta)/fabsf(slope);
            int j=slope>0;
            if(t<distance[j]){distance[j]=std::max(0.f,t);other[j]=next;}
        }
        Crossing best;
        float score=INFINITY;
        for(int j=0;j<2;j++){
            V3 d=field.site(other[j])-center;
            float cost=bond(base,other[j]);
            float alignment=fabsf(simd_dot(unit(d),ray));
            float value=cost+.6f*distance[j]+.45f*(1-alignment);
            if(value<score){
                score=value;
                best={distance[j]*reach*(j?1.f:-1.f)*roughness,cost};
            }
        }
        return best;
    }
};
}
