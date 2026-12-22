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

// Vein intervals are addressed from the stalk, including on a previously
// torn leaf. Each flank branches away from the midrib at its own slope.
struct Veins {
    uint32_t seed;
    int count,end;
    explicit Veins(const TreeLimb& l):seed(l.uid),
        count(std::clamp(int(ceilf(simd_distance(l.a,l.b)/.0025f)),1,65536)),
        end(std::max(1,int(lroundf(l.u1*count)))){}
    float boundary(int i)const{
        if(i==0||i==count)return float(i)/count;
        auto site=[&](int j){return j+.5f+.42f*(random2(j,1,seed)-.5f);};
        return .5f*(site(i-1)+site(i))/count;
    }
    float sideOffset(float side)const{
        return fabsf(side)*(.32f+.43f*random2(side>0,2,seed))/count;
    }
    float coordinate(const TreeLimb& l,const Vertex& v)const{
        return treeparts::projection(l,treeparts::point(v))-sideOffset(tissue(v.albedo).y);
    }
    // Reproject a contact on the moving, folded blade into the original
    // tissue. Loading and geometry must select exactly the same bond.
    template<class Shift>
    int locate(const Mesh& m,const TreeLimb& l,V3 hit,Shift shift)const{
        float best=INFINITY,along=0;
        for(uint32_t j=0;j+2<l.count;j+=3){
            auto v=&m.v[l.first+j];
            V3 a=treeparts::point(v[0])+shift(j);
            V3 b=treeparts::point(v[1])+shift(j+1)-a,c=treeparts::point(v[2])+shift(j+2)-a;
            V3 n=cross(b,c);
            float h=simd_dot(n,n);
            if(h<1.e-18f)continue;
            V3 q=hit-a;
            float x=saturate(simd_dot(cross(q,c),n)/h);
            float y=saturate(simd_dot(cross(b,q),n)/h);
            float sum=std::max(1.f,x+y);
            x/=sum;y/=sum;
            float d=simd_length_squared(q-b*x-c*y);
            if(d>=best)continue;
            best=d;
            along=coordinate(l,v[0])*(1-x-y)+coordinate(l,v[1])*x+coordinate(l,v[2])*y;
        }
        return weakest(along);
    }
    float strength(int i)const{return .68f+.64f*random2(i,3,seed);}
    int weakest(float along)const{
        int k=std::clamp(int(floorf(along*count)),0,end-1),best=k;
        float score=INFINITY;
        for(int i=std::max(0,k-1);i<=std::min(end-1,k+1);i++){
            float cost=sq((boundary(i)-along)*count)+.58f*strength(i);
            if(cost<score){score=cost;best=i;}
        }
        return best;
    }
};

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
