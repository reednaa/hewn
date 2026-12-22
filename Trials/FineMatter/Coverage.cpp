// Count representable material addresses on the actual three landscapes.
// Only measure the frame of each limb, never allocate a dense volume.
#include "World.hpp"
#include <cassert>
#include <cstdio>

using namespace sw;
struct Stats {
    int parts=0;
    int64_t sites=0,largest=0;
    int paged=0;
    void count(int nx,int ny,int nz){
        int64_t n=int64_t(nx)*ny*nz;
        if(n>INT32_MAX)++paged;
        largest=std::max(largest,n);
        sites+=n;
        ++parts;
    }
};

static void check(int scene){
    auto w=std::make_unique<World>();
    w->scene=scene;w->style=BedStyle::Joined;w->build();
    Stats wood,stone;
    auto limb=[&](const TreeLimb& l){
        if(l.role==TreeRole::Foliage)return;
        float p=WoodGrid{}.pitch;
        int x=2*std::max(1,int(ceilf(std::max(l.r0,l.r1)/p)))+1;
        int y=std::max(1,int(ceilf(simd_distance(l.b,l.a)/p)));
        assert(y<65536);
        wood.count(x,y,x);
    };
    for(auto& tree:w->forest.trees)for(auto& l:tree.shape.limbs)limb(l);
    for(auto& body:w->forest.wood)for(auto& l:body.shape.limbs)limb(l);
    auto& mesh=w->props;
    std::vector<bool> visited(mesh.v.size()/3);
    int open=0,covered=0;
    for(int i=0;i+2<int(mesh.v.size());i+=3){
        if(visited[i/3]||!mineral::usable(mesh,i))continue;
        auto p=shaping::xyz(mesh.v[i]);
        if(fabsf(p.x)>18.5f||p.z< -2.5f||p.z>23.f)continue;
        if(!std::isfinite(stoneOffset(*w,mesh.v[i].attrs>>16)))continue;
        StoneRock rock;
        bool ok=mineral::source(rock,mesh,int(mesh.v.size()),i,scene);
        if(!ok&&!rock.grid.nx){++open;continue;}
        for(auto& f:rock.faces)visited[f.face/3]=true;
        covered+=int(rock.faces.size());
        auto& g=rock.grid;
        stone.count(g.nx,g.ny,g.nz);
        assert(ok);
    }
    printf("%d wood %d limbs, %lld sites, largest %lld, %d paged\n",
        scene,wood.parts,(long long)wood.sites,(long long)wood.largest,wood.paged);
    printf("%d stone %d bodies, %lld sites, largest %lld, %d paged, %d covered faces and %d unassigned\n",
        scene,stone.parts,(long long)stone.sites,(long long)stone.largest,stone.paged,covered,open);
    assert(!wood.paged);
}
int main(){
    std::setbuf(stdout,nullptr);
    for(int scene=0;scene<3;scene++)check(scene);
}
