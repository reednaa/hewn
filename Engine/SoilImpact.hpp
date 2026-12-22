#pragma once
#include "Bed.hpp"
#include "TimberDynamics.hpp"

namespace sw {

// Work against a yielding bed moves grains, preserving both mass and the
// addresses of the original layers. The bed support used by the next
// collision substep already sees the dent and its displaced rim.
inline Units pressSoil(Bed& bed,const TimberStrike& hit,float area=0,V2 edge={}){
    if(hit.joules<.08f||hit.impulse<=0||!Bed::inside(hit.point.xz))return 0;
    int at=bed.at(hit.point.xz);
    if(at<0||bed.cells[at].fixed)return 0;
    V2 site=hit.point.xz;
    float spread=std::min(.205f,.042f+.018f*cbrtf(hit.joules));
    // A cutting edge concentrates the impulse before friction spreads
    // work into the surrounding bed. A boot or a trunk loads a broad area.
    float half=simd_length(edge)*.5f;
    if(area>0)spread=std::max(.89f*Bed::pitch,sqrtf(area/pi)+.009f*cbrtf(hit.joules));
    float peak=hit.impulse/(.013f*(area>0?area:pi*sq(spread)));
    auto distance2=[&](V2 d){
        float along=simd_dot(d,edge)/std::max(1.e-10f,simd_length_squared(edge));
        return simd_length_squared(d-edge*std::clamp(along,-.5f,.5f));
    };
    // Approximate dry bearing pressure in Pa. Wet loam and recently
    // disturbed grains yield more readily than intact gravel.
    constexpr float bearing[]{41000,54000,82500,193000};
    Units total=0;
    float work=hit.joules*.45f;
    std::vector<int> patch;
    bed.nearby(site,spread+half,[&](int id,Column& col){
        if(distance2(col.site-site)<sq(spread))patch.push_back(id);
    });
    // Spend work closest to the impact first. Cells buried beneath a
    // footing cannot take displaced soil. Flow sideways along that edge.
    std::sort(patch.begin(),patch.end(),[&](int a,int b){
        float p=simd_distance_squared(bed.cells[a].site,site);
        float q=simd_distance_squared(bed.cells[b].site,site);
        return p==q?a<b:p<q;
    });
    auto push=[&](int id){
        auto& col=bed.cells[id];
        V2 d=col.site-site;
        float q=distance2(d)/sq(spread);
        if(q>=1||work<=0)return;
        float strength=bearing[col.cover()]*(1.f-.41f*col.moisture)*(col.loose.volume()?.43f:1.f);
        float excess=saturate(1-strength/std::max(.01f,peak*2*(1-q)));
        if(excess<=0)return;
        float energy=std::min(work,hit.joules*.45f*excess*2*(1-q)*col.area/(pi*sq(spread)));
        float volume=std::min(energy/strength,col.area*.074f);
        Units amount=std::min(col.volume(),Units(volume*cubicMetre));
        if(amount<=0)return;
        V2 outward=simd_length_squared(d)>1.e-9f?simd_normalize(d):radial(tau*random2(id,17,32)).xz;
        int rim=-1;
        for(int delta:{0,1,-1,2,-2,3,-3,4}){
            V2 n=outward;
            if(delta){
                V2 r=radial(delta*(pi/4.f)).xz;
                n=outward*r.x+V2{-outward.y,outward.x}*r.y;
            }
            int candidate=bed.at(site+n*(spread+half+1.01f*Bed::pitch));
            if(candidate<0||bed.cells[candidate].fixed||
               distance2(bed.cells[candidate].site-site)<=sq(spread))continue;
            rim=candidate;break;
        }
        if(rim<0)return;
        auto material=col.extract(amount);
        work-=float(material.volume()/cubicMetre)*strength;
        total+=material.volume();
        bed.touch(id);
        bed.deposit(rim,material);
    };
    for(int id:patch)push(id);
    return total;
}
}
