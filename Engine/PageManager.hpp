#pragma once
#include "Bed.hpp"
#include <future>
#include <map>

namespace sw {
// The same global addresses are used for the rendered cap, its collision
// fan and displaced material. Only the immutable base is built off-thread.
struct PageManager {
    static constexpr int side=WorldSpec::side, count=side*side;
    static constexpr int cells=WorldSpec::page*Layout::perMetre;
    static constexpr int tiles=cells/Layout::tile, panels=tiles*tiles;
    static constexpr int vertices=Layout::tile*Layout::tile*18;
    static int patch(int page,int k){
        return (page/side*tiles+k/tiles)*Bed::wide+page%side*tiles+k%tiles;
    }
    static int index(V2 p){return WorldSpec::pageAt(p);}
    static int range(int a,int b){return std::max(abs(a/side-b/side),abs(a%side-b%side));}
    static float distance2(V2 eye,int page){
        auto q=eye-WorldSpec::corner(page);
        return simd_length_squared(q-simd_clamp(q,V2{0,0},V2{10,10}));
    }
    static V2 at(int i,int j,int k=0){
        return (V2{float(i),float(j)}+voronoi::Footprint(j).rim[k])*Layout::pitch;
    }
    static void panel(Mesh& dst,const WorldGenerator& g,int page,int k,const Bed* change){
        int i0=(page%side-side/2)*cells+k%tiles*Layout::tile;
        int j0=(page/side-side/2)*cells+k/tiles*Layout::tile;
        for(int j=j0;j<j0+Layout::tile;j++){
            voronoi::Footprint f(j);
            for(int i=i0;i<i0+Layout::tile;i++){
                int id=WorldSpec::key(i,j);
                V2 site=WorldSpec::centre(id);
                float h=g.height(site),delta=change?change->offsetAt(id):0;
                C c=g.tint(site,h);
                uint32_t cover=h<g.level(site)+.55f?Sand:Loam;
                if(change){
                    auto a=change->addresses.find(id);
                    if(a!=change->addresses.end()){
                        const auto& col=change->cells[a->second];
                        c=col.albedo();cover=col.cover();
                    }
                }
                V3 center=up(site,h+delta);
                auto point=[&](V2 v){
                    V2 p=(V2{float(i),float(j)}+v)*Layout::pitch;
                    return up(p,g.height(p)+delta);
                };
                V3 left=point(f.rim[5]);
                for(int n=0;n<6;n++){
                    V3 right=point(f.rim[n]);
                    dst.tri(center,left,right,c,Earth|((cover+1)<<8));
                    if(change){
                        float d=delta-change->offsetAt(Bed::adjacent(id,(n+5)%6));
                        if(d>.000001f)dst.quad(left,left-Y*d,right-Y*d,right,shade(c,.8f),Earth);
                    }
                    left=right;
                }
            }
        }
    }
    static Mesh fine(const WorldGenerator& g,int page){
        Mesh m;m.v.reserve(vertices*panels);
        for(int i=0;i<panels;i++)panel(m,g,page,i,nullptr);
        return m;
    }
    // Outer edges follow every Voronoi corner, including the diagonal
    // joining two staggered rows. The interior needs only one fan per metre.
    static Mesh distant(const WorldGenerator& g,int page,const Bed* changed=nullptr){
        Mesh m;
        int x0=(page%side-side/2)*cells,z0=(page/side-side/2)*cells;
        auto point=[&](V2 p){
            return up(p,g.height(p)+(changed?changed->offsetAt(WorldSpec::siteAt(p)):0));
        };
        for(int j=z0;j<z0+cells;j+=16)for(int i=x0;i<x0+cells;i+=16){
            int x=i+16,z=j+16;
            V3 mid=point(at(i+8,j+8));
            C c=g.tint(mid.xz,mid.y);
            if(i>x0&&j>z0&&x<x0+cells&&z<z0+cells){
                m.quad(point(at(i,j)),point(at(i,z)),point(at(x,z)),point(at(x,j)),c,Earth);
                continue;
            }
            V3 last=point(at(i,j));
            auto next=[&](V2 q){
                V3 p=point(q);
                m.tri(mid,last,p,c,Earth);last=p;
            };
            if(i==x0)for(int a=j;a<z;a++){next(at(i,a,1));next(at(i,a+1));}
            else next(at(i,z));
            if(z==z0+cells)for(int a=i;a<x;a++){next(at(a,z,5));next(at(a+1,z));}
            else next(at(x,z));
            if(x==x0+cells)for(int a=z-1;a>=j;a--){next(at(x,a,1));next(at(x,a));}
            else next(at(x,j));
            if(j==z0)for(int a=x-1;a>=i;a--){next(at(a,j,5));next(at(a,j));}
            else next(at(i,j));
        }
        return m;
    }
    struct Work {int id;std::future<Mesh> result;};
    std::vector<Work> running;
    std::shared_ptr<const WorldGenerator> generator;
    std::array<bool,count> queued{};
    int completed=0;
    template<class Accept>void prepare(V2 eye,Accept&& accept){
        int center=index(eye);
        for(size_t i=0;i<running.size();){
            auto& work=running[i];
            if(work.result.wait_for(std::chrono::seconds(0))!=std::future_status::ready){i++;continue;}
            auto m=work.result.get();++completed;
            if(range(center,work.id)<=2)accept(work.id,m);
            else queued[work.id]=false;
            running.erase(running.begin()+i);
        }
        for(int d=0;d<=2&&running.size()<2;d++)for(int i=0;i<count&&running.size()<2;i++)
            if(!queued[i]&&range(i,center)==d&&distance2(eye,i)<sq(14.f)){
                queued[i]=true;
                running.push_back({i,std::async(std::launch::async,[g=generator,i]{return fine(*g,i);})});
            }
    }
};
}
