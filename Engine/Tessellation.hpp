#pragma once
#include "Math.hpp"
#include <cassert>

namespace sw {
// Each polygon edge carries the cell on the other side. The index stored with
// a corner belongs to the edge arriving at it. The rim winds upward in XZ.
struct EdgePoint {V2 p;int other;};
struct Polygon {
    static constexpr int capacity=32;
    std::array<EdgePoint,capacity> points{};
    int count=0;
    void add(V2 p,int other){
        assert(count<int(points.size()));
        points[count++]={p,other};
    }
    // Clip against the perpendicular bisector of two sites. All calculations
    // use coordinates relative to the site to retain precision along the rim.
    void trim(V2 towards,int neighbor){
        float half=.5f*simd_length_squared(towards);
        // Most bisectors miss the current cap. Avoid clearing a 32-point
        // scratch polygon and copying it back on each of those visits.
        int first=0;
        while(first<count&&simd_dot(points[first].p,towards)<=half)++first;
        if(first==count)return;
        EdgePoint next[capacity];
        int size=0;
        V2 a=points[count-1].p;
        float da=simd_dot(a,towards)-half;
        for(int k=0;k<count;k++){
            V2 b=points[k].p;
            int other=points[k].other;
            float db=simd_dot(b,towards)-half;
            if((da<=0)!=(db<=0)){
                V2 cut=blend(a,b,da/(da-db));
                assert(size<capacity);
                next[size++]={cut,da<=0?other:neighbor};
            }
            if(db<=0){
                assert(size<capacity);
                next[size++]={b,other};
            }
            a=b;da=db;
        }
        count=size;
        std::copy_n(next,size,points.data());
    }
};
inline float cross2(V2 a,V2 b){return a.x*b.y-a.y*b.x;}
enum class BedStyle { Shared, Steps, Voronoi, Joined };
struct Rim {V2 p; float y; int other; int joint=-1;};

// Shared-memory output of Bed.metal. A zero count requests the CPU
// clipper for that site, including when an intermediate polygon overflows.
struct TerrainCap {
    V2 p[12];
    int32_t other[12];
    uint32_t count;
};
static_assert(sizeof(TerrainCap)==152);
struct TerrainCaps {
    virtual const V2* centres()const=0;
    virtual const TerrainCap* finish()=0;
    virtual void discard()=0;
    virtual ~TerrainCaps()=default;
};

struct Layout {
    static constexpr int perMetre=16;
    static constexpr float pitch=1.f/perMetre;
    // The border is beyond the player's reach, with an apron for thrown
    // soil and the crowns of trees rooted near the edge of the valley.
    static constexpr float x0=-25,z0=-9.5f,x1=25,z1=30.5f;
    static constexpr int seedX=int((-5.f-x0)*perMetre),seedZ=int((-2.f-z0)*perMetre);
    static constexpr int cols=int(x1-x0)*perMetre,rows=int(z1-z0)*perMetre;
    static constexpr int count=cols*rows;
    static constexpr int tile=20, across=cols/tile, down=rows/tile;
    static_assert(cols%tile==0&&rows%tile==0);
    BedStyle style=BedStyle::Voronoi;
    static int index(int i,int j){return i>=0&&i<cols&&j>=0&&j<rows?i+j*cols:-1;}
    static bool inside(V2 p){return p.x>=x0&&p.x<x1&&p.y>=z0&&p.y<z1;}
    static int block(int i,int j){return (i/tile)+(j/tile)*across;}
    static V2 corner(int i,int j){return {x0+i*pitch,z0+j*pitch};}
    V2 centre(int i,int j)const{
        V2 mid=corner(i,j)+.5f*pitch;
        if(style>=BedStyle::Voronoi)
            mid+=V2{random2(i-seedX,j-seedZ,846)-.5f,random2(i-seedX,j-seedZ,39)-.5f}*(pitch*.82f);
        return mid;
    }
    Polygon make(int i,int j,const V2* sites=nullptr)const{
        Polygon poly;
        if(style<BedStyle::Voronoi){
            poly.add(corner(i,j),index(i,j-1));
            poly.add(corner(i,j+1),index(i-1,j));
            poly.add(corner(i+1,j+1),index(i,j+1));
            poly.add(corner(i+1,j),index(i+1,j));
            return poly;
        }
        auto at=[&](int x,int z){return sites?sites[index(x,z)]:centre(x,z);};
        V2 site=at(i,j);
        float a=std::max(-2*pitch,x0-site.x),b=std::min(2*pitch,x1-site.x);
        float c=std::max(-2*pitch,z0-site.y),d=std::min(2*pitch,z1-site.y);
        poly.add(V2{a,c},-1);
        poly.add(V2{a,d},-1);
        poly.add(V2{b,d},-1);
        poly.add(V2{b,c},-1);
        for(int v=std::max(0,j-3);v<=std::min(rows-1,j+3);v++)
            for(int u=std::max(0,i-3);u<=std::min(cols-1,i+3);u++){
                if(u==i&&v==j)continue;
                poly.trim(at(u,v)-site,index(u,v));
            }
        for(int k=0;k<poly.count;k++)poly.points[k].p+=site;
        return poly;
    }
};
}
