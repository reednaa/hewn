#include "Kerf.hpp"
#include "GrassPose.hpp"
#include <cassert>
#include <cstdio>

using namespace sw;
using namespace sw::voronoi;
using Polygon=kerf::detail::Polygon;

static float area(const Polygon& q){
    V3 vector{};
    for(int i=2;i<q.count;i++)vector+=cross(q.p[i-1]-q.p[0],q.p[i]-q.p[0]);
    return simd_length(vector)*.5f;
}

int main(){
    RNG r{97344};
    int checked=0;
    for(int z=-360;z<=360;z++){
        V3 a{float(z%33),-3,float(z)};
        Footprint footprint(z);
        Polygon cap;
        footprint.panel(cap,a,1,1);
        assert(cap.count==6&&area(cap)==1.f);
        for(int axis=0;axis<4;axis++)for(int sign:{1,-1}){
            V3 b=adjacent(a,axis,sign);
            assert(simd_all(adjacent(b,axis,-sign)==a));
            Polygon left,right;
            footprint.panel(left,a,axis,sign);
            Footprint(int(b.z)).panel(right,b,axis,-sign);
            assert(left.count==right.count);
            V3 n=normal(a,axis,sign);
            assert(simd_dot(face(left.p[0],left.p[1],left.p[2]),n)>.99999f);
            for(int j=0;j<left.count;j++){
                V3 point=left.p[j];
                assert(std::abs(simd_distance(point,site(a))-simd_distance(point,site(b)))<1.e-6f);
                int matches=0;
                for(int i=0;i<right.count;i++)matches+=simd_all(point==right.p[i]);
                assert(matches==1);
            }
            checked++;
        }
    }
    for(int j=0;j<20000;j++){
        V3 q{r.range(-46.f,46.f),r.range(-9.f,3.f),r.range(-54.f,33.f)};
        V3 base=address(q);
        assert(outside(base,q)<.00001f);
        assert(simd_all(address(site(base))==base));
        float d=simd_distance_squared(q,site(base));
        for(int z=-2;z<=2;z++)for(int x=-2;x<=2;x++)
            assert(d<=simd_distance_squared(q,site(base+X*float(x)+Z*float(z)))+.00001f);
    }
    // Partition sloping skin in one search bin, including negative rows.
    for(int z=-34;z<=34;z++){
        Polygon quad;
        V3 origin{3,1,float(z)};
        V3 x=X+.21f*Y,v=Z+.64f*Y;
        for(auto p:{origin,origin+x,origin+x+v,origin+v})quad.push(p);
        float total=0;
        partition(quad,3,1,z,unit(cross(x,v)),[&](int i,int j,int k,const Polygon& piece){
            total+=area(piece);
            for(int h=0;h<piece.count;h++)
                assert(outside(V3{float(i),float(j),float(k)},piece.p[h])<.00002f);
        });
        assert(std::abs(total-area(quad))<.00002f);
    }
    for(int id=0;id<200;id++){
        Stem blade{{2,0,-1,r.range(.03f,.72f)},{.24f,-.18f,.008f,.004f},0,id};
        int n=blade.cells();
        float last=0;
        for(int k=0;k<n;k++){
            float a=blade.site(k,n);
            float mid=blade.interfaceAt(a);
            assert(mid>a&&a>last);
            if(k+1<n)assert(mid==.5f*(a+blade.site(k+1,n)));
            assert(blade.interfaceAt(mid)==mid);
            last=mid;
        }
        assert(last==1.f&&blade.interfaceAt(.5f)==.5f);
    }
    printf("  %d reciprocal faces, 20000 nearest-site queries, sloped skin and grass partitions verified.\n",checked);
}
