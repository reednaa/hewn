#include "Walker.hpp"
#include <cassert>
#include <chrono>
#include <cstdio>
#include <memory>

using namespace sw;

int main(int argc,char** argv){
    int count=argc>1?std::stoi(argv[1]):100;
    puts("seed,family,x,y,z,distance,steps_m,trees,stems,sites,source,wet_m3,build_ms");
    for(int i=0;i<count;i++){
        auto w=std::make_unique<World>();
        auto start=std::chrono::steady_clock::now();
        w->generate(i);
        w->build();
        auto elapsed=std::chrono::steady_clock::now()-start;
        auto e=w->camera(0);
        auto p=e.p.xz;
        assert(w->waterDepth(p)<.02f&&WorldSpec::inside(p,2));
        assert(!w->tool.equipped&&w->survival.inv.stock().empty());
        Walker walker;
        for(int k=0;k<70;k++){
            walker.advance(*w,e,{0,1},false,false,1./60);
            w->step(e,1./60.);
        }
        float travel=simd_distance(e.p.xz,p);
        printf("%d,%d,%.3f,%.3f,%.3f,%.2f,%.2f,%zu,%zu,%zu,%d,%.3f,%.1f\n",i,w->terrain->region,p.x,w->spawn.p.y,p.y,simd_length(p),travel,
               w->forest.trees.size(),w->meadow.stems.size(),w->survival.nodes.size(),w->water.spring,w->water.initial,
               std::chrono::duration<double,std::milli>(elapsed).count());
        fflush(stdout);
        assert(travel>2.45f&&!walker.swimming&&w->water.conserved());
    }
}
