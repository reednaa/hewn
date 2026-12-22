#pragma once
#include "TreeParts.hpp"

namespace sw::botany {

// The high byte is unused by RGB. Give a material point coordinates
// along and across the vein so it keeps its pigment when it bends,
// tears free, or moves into a player-built wall.
inline C surface(C tint,float along,float side){
    uint32_t s=uint32_t(std::clamp(int(lroundf(side*6.f))+8,1,15));
    uint32_t t=uint32_t(lroundf(saturate(along)*15.f));
    return (tint&0xffffffu)|(s<<24)|(t<<28);
}
inline V2 tissue(C tint){
    return {float(tint>>28)/15.f,(float((tint>>24)&15)-8.f)/6.f};
}

// Grow a thin plate in material coordinates. The two long sides of its
// Voronoi cell fold about the vein. The outer four corners and the two ends
// stay shared by all incident triangles as the lamina twists. Each stalk
// has its own junction, dry mass, tint and lineage in the growing tree.
inline void leaf(Mesh& m,int parent,V3 joint,V3 base,V3 tip,V3 across,
                 float fold,C tint,uint32_t seed,bool needle){
    size_t start=m.v.size();
    V3 run=tip-base;
    V3 n=unit(cross(across,run));
    if(n.y<0)n=-n;
    V3 lift=n*fold;
    voronoi::Footprint cell(int(seed&0x7fffffffu));
    float at=cell.rim[5].y,length=cell.rim[2].y-at;
    V3 v[6];
    V2 uv[6];
    for(int k=0;k<6;k++){
        auto q=cell.rim[k];
        float t=(q.y-at)/length;
        // Fold a thin cell along the rib. Slightly narrower shoulders
        // leave space between adjacent sprays of the same shoot.
        float side=(q.x-blend(cell.rim[5].x,cell.rim[2].x,t))*2;
        if(needle&&t>.5f)side*=.57f;
        uv[k]={t,side};
        v[k]=base+run*t+across*side-lift*(fabsf(side)+.36f*side*t);
    }
    v[5]=base;v[2]=tip;
    uv[5]={0,0};uv[2]={1,0};
    float flex=.61f+.36f*float(seed&255)/255.f;
    auto emit=[&](V3 a,V3 b,V3 c,float light){
        V3 normal=face(a,b,c);
        if(simd_dot(normal,n)<0)normal=-normal;
        normal=unit(normal+n*.44f+Y*.25f);
        C color=shade(tint,light);
        for(auto p:{a,b,c}){
            float t=saturate(simd_length(p-joint)/std::max(.00001f,simd_distance(joint,tip)));
            V2 coord{};
            for(int i=0;i<6;i++)if(simd_all(p==v[i])){coord=uv[i];break;}
            C pigment=surface(shade(color,.76f+.42f*t),coord.x,coord.y);
            m.v.emplace_back(p,normal,pigment,wind(Leaf,t*flex));
        }
    };
    if(simd_distance_squared(base,joint)>.00001f){
        V3 edge=base+across*.056f;
        emit(joint,edge,base,.64f);
        // Carry the root of the plate and the stalk on a shared edge.
        emit(edge,v[4],base,.79f);
    }
    emit(base,v[0],tip,.97f);
    emit(v[0],v[1],tip,.91f);
    emit(base,tip,v[4],1.09f);
    emit(v[4],tip,v[3],1.035f);
    treeparts::foliage(m,parent,joint,start);
    if(m.treeId){
        auto& l=m.limbs.back();
        // This engine currently weighs structural members in grams.
        // Every independent blade must own a positive share.
        l.grams=std::max(1u,l.grams);
        l.b=tip;
    }
}
}
