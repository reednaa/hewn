#include "Expedition.hpp"
#include <memory>
int main(int argc,char** argv){
    int first=argc>1?atoi(argv[1]):7;
    for(int seed=first;seed<first+10;seed++){
        auto w=std::make_unique<sw::World>();
        w->generate(seed);w->build();
        sw::trial::Expedition run(*w);
        bool ok=run.axe([](sw::Eye,int){});
        fprintf(stderr,"Seed %d, %.1f m in %.1f s, %zu sites, %s\n",seed,run.metres,run.frames/30.,run.visited.size(),ok?"axe ready":w->actions.message.c_str());
        if(ok)return 0;
    }
    return 1;
}
