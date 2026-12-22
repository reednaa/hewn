#pragma once
#include "Forearm.hpp"

namespace sw::gear {
inline void forearm(Mesh& mesh,const Forearm& arm){
    const auto& pose=arm.pose;
    auto segment=[&](V3 a,V3 b,float ra,float rb,C color){
        mesh.rod(pose.point(a),pose.point(b),ra,rb,10,color,Loose,.16f);
    };
    constexpr C skin=0xc27a54,warm=0xdb946c;
    auto joint=[&](V3 at,float r,C color){
        segment(at-Y*r,at-Y*(.55f*r),r*.2f,r*.86f,color);
        segment(at-Y*(.55f*r),at+Y*(.55f*r),r*.86f,r,color);
        segment(at+Y*(.55f*r),at+Y*r,r,r*.25f,color);
    };
    // Project the same tapered envelope used by the tissue sites.
    constexpr float half=Forearm::length*.5f;
    segment(V3{0,-half,0},V3{0,half,0},arm.radius(-half),arm.radius(half),skin);
    V3 elbow=pose.origin-pose.y*half;
    mesh.rod(elbow-pose.y*.026f-pose.x*.008f,elbow+.17f*arm.view.right()-.31f*arm.view.top()-.21f*arm.view.forward(),
             .063f,.085f,12,0x43524c,Loose);
    segment(V3{0,-.178f,0},V3{0,-.134f,0},.068f,.062f,0x594438);
    for(float y:{-.171f,-.142f})
        segment(V3{0,y,0},V3{0,y+.005f,0},.068f,.067f,0xb28c54);
    // Flattened palm. Spread the digits at rest, curling the last two
    // joints around the string as the hand comes up.
    segment(V3{0,half-.003f,0},V3{0,.18f,0},.040f,.032f,skin);
    for(int i=0;i<4;i++){
        float z=(i-1.5f)*.021f;
        float length=.037f-.005f*fabsf(i-1.f);
        float curl=arm.reach*arm.limit()+.13f*i;
        V3 base={.002f,.17f,z*.74f},knuckle={0,.225f-.003f*sq(i-1.f),z};
        V3 middle=knuckle+V3{-.012f-.012f*curl,length*(1-.45f*curl),z*.13f};
        V3 end=middle+V3{-.013f-.011f*curl,.023f-.031f*curl,0};
        V3 tip=end+V3{-.011f+.014f*curl,.014f-.031f*curl,0};
        segment(base,knuckle,.024f,.015f,skin);
        segment(knuckle,middle,.013f,.011f,warm);
        segment(middle,end,.011f,.009f,skin);
        segment(end,tip,.0094f,.007f,warm);
        joint(knuckle,.014f,skin);
        joint(middle,.011f,warm);
        joint(end,.0095f,skin);
        mesh.box(pose.point(blend(end,tip,.62f))+pose.x*.008f,pose.x*.001f,
                 pose.direction(tip-end)*.29f,pose.z*.0048f,0xeab592,Loose);
    }
    segment(V3{-.006f,.166f,-.016f},V3{-.021f,.187f,-.050f},.028f,.018f,skin);
    segment(V3{-.021f,.187f,-.050f},V3{-.038f,.213f,-.058f},.018f,.013f,warm);
    segment(V3{-.038f,.213f,-.058f},V3{-.049f,.234f,-.043f+arm.reach*.017f},.013f,.010f,skin);
    joint(V3{-.021f,.187f,-.050f},.018f,skin);
    joint(V3{-.038f,.213f,-.058f},.013f,warm);

    // Only openings at the skin mark the exterior. Neighbouring torn
    // cells merge as the blood wets the surface.
    for(auto [id,damage]:arm.cuts){
        V3 p=Forearm::site(id);
        if(Forearm::tissue(p)!=Forearm::Skin)continue;
        V3 n=unit(V3{p.x,0,p.z});
        V3 q=n*arm.radius(p.y)+Y*p.y;
        float stain=.0021f+.0015f*damage+.002f*saturate(30*(1-arm.blood));
        segment(q-n*.004f,q+n*.0015f,stain,stain*.8f,0x862e27);
    }
}
}
