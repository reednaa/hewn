#include "FieldRun.hpp"
#include <chrono>
#include <cassert>
#include <cstdio>
using namespace sw;
int main(){
    for(int scene=0;scene<3;scene++){
        World w;
        w.scene=scene;w.style=BedStyle::Joined;w.build();
        auto& f=w.forest;
        const size_t roots=f.trees.size();
        size_t initial=f.standing.v.size();
        auto source=f.wood.back();
        int trials=90;
        double worst=0,elapsed=0;
        for(int j=0;j<trials;j++){
            auto t=std::chrono::steady_clock::now();
            if(j%2)f.wood.push_back(source);
            else f.wood.pop_back();
            f.rebuild();
            auto micro=std::chrono::duration<double,std::micro>(std::chrono::steady_clock::now()-t).count();
            elapsed+=micro;
            worst=std::max(worst,micro);
            assert(f.spans.size()==roots+f.wood.size());
            assert(f.standing.v.size()==initial-(j%2?0:source.shape.v.size()));
        }
        ContactIndex full;
        full.build(f.standing);
        assert(full.bins==f.index.bins);
        printf("Scene %d   %zu trees   %zu vertices   %d removals/replacements   mean %.2f us   max %.2f us\n",
            scene,roots,initial,trials,elapsed/trials,worst);
    }
}
