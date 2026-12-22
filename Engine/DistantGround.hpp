#pragma once
#include "Bed.hpp"

namespace sw {

// Every triangle of a cap is retained by the bed and the contact solver.
// For a remote untouched patch, share groups of interior vertices while
// keeping the *actual* perimeter, including each irregular Voronoi corner.
// A camera or an edit can select the full mesh without a seam or a skirt.
struct DistantGround {
    struct Edge {V3 a,b;int site;};
    std::vector<Edge> loop;
    static float orientation(V3 a,V3 b,V3 c){
        return cross2(c.xz-a.xz,b.xz-a.xz);
    }
    static bool contains(V3 a,V3 b,V3 c,V3 p){
        return orientation(a,b,p)>=0&&orientation(b,c,p)>=0&&orientation(c,a,p)>=0;
    }
    bool panel(Mesh& out,const Bed& bed,int x,int z,int side){
        loop.clear();
        for(int j=z;j<z+side;j++)for(int i=x;i<x+side;i++){
            if(i>x+1&&j>z+1&&i<x+side-2&&j<z+side-2)continue;
            int id=Bed::index(i,j);
            auto& c=bed.cells[id];
            for(int k=0;k<c.count;k++){
                const auto& b=bed.rims[c.start+k];
                int ox=b.other%Bed::cols,oz=b.other/Bed::cols;
                if(b.other>=0&&ox>=x&&oz>=z&&ox<x+side&&oz<z+side)continue;
                const auto& a=bed.rims[c.start+(k+c.count-1)%c.count];
                loop.push_back({up(a.p,a.y),up(b.p,b.y),id});
            }
        }
        if(loop.size()<3)return false;
        // Follow the perimeter using adjacent corners. Tiny differences
        // between two clipping orders stay below floating point tolerance.
        for(size_t k=0;k<loop.size();k++){
            size_t next=(k+1)%loop.size();
            for(size_t i=next+1;i<loop.size()&&next;i++)
                if(simd_distance_squared(loop[next].a.xz,loop[k].b.xz)>simd_distance_squared(loop[i].a.xz,loop[k].b.xz))
                    std::swap(loop[next],loop[i]);
            if(simd_distance_squared(loop[next].a.xz,loop[k].b.xz)>sq(.000015f))return false;
        }
        V2 p=Bed::corner(x+side/2,z+side/2);
        int centerId=bed.at(p);
        V3 mid=up(p,bed.sample(centerId,p));
        auto emit=[&](V3 a,V3 b,V3 c,int id){
            const auto& col=bed.cells[id];
            auto pigment=mixColor(col.albedo(),bed.cells[centerId].albedo(),.49f);
            out.tri(a,b,c,pigment,Earth|((col.cover()+1)<<8));
        };
        // A clipped cell may have a re-entrant edge. Clip its local ear
        // first so the remaining fan has no overlaps or reversed faces.
        for(size_t k=0;k<loop.size();){
            auto next=(k+1)%loop.size();
            if(orientation(mid,loop[k].a,loop[next].a)>=0){++k;continue;}
            bool found=false;
            for(auto i:{k,next}){
                auto prev=(i+loop.size()-1)%loop.size(),after=(i+1)%loop.size();
                auto a=loop[prev].a,b=loop[i].a,c=loop[after].a;
                if(orientation(a,b,c)<0||contains(a,b,c,mid))continue;
                bool clear=true;
                for(size_t j=0;j<loop.size();j++)
                    if(j!=i&&j!=prev&&j!=after&&contains(a,b,c,loop[j].a)){clear=false;break;}
                if(!clear)continue;
                emit(a,b,c,loop[i].site);
                loop.erase(loop.begin()+i);
                found=true;
                break;
            }
            if(!found||loop.size()<3)return false;
            k=0;
        }
        for(size_t i=0;i<loop.size();i++)emit(mid,loop[i].a,loop[(i+1)%loop.size()].a,loop[i].site);
        return true;
    }
    bool patch(Mesh& out,const Bed& bed,int index){
        auto& target=bed.patches[index];
        if(target.revision!=1||bed.style==BedStyle::Steps)return false;
        constexpr int n=Bed::tile/2;
        int x=index%Bed::across*Bed::tile,z=index/Bed::across*Bed::tile;
        size_t old=out.v.size();
        for(int j=0;j<2;j++)for(int i=0;i<2;i++)
            if(!panel(out,bed,x+n*i,z+n*j,n)){
                out.v.erase(out.v.begin()+old,out.v.end());return false;
            }
        return true;
    }
};
}
