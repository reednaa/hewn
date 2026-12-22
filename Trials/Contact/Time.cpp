#include "Exhibit.hpp"
#include <chrono>
#include <cstdio>
#include <memory>
using namespace sw;

// The same action trace as Measure.cpp. Keep the initial world generation
// and staging outside the ordinary continuous-frame timing distribution.
int main(){
    auto w=std::make_unique<World>();
    w->style=BedStyle::Joined;
    w->build();
    Exhibit exhibit;
    using Clock=std::chrono::steady_clock;
    puts("frame,cpu_ms,branches,wood_lost,rock_mg,soil_mm3,flying,timber");
    for(int i=0;i<430;i++){
        auto before=Clock::now();
        exhibit.animate(*w,"cutaway",i/429.f,1.f/60);
        auto duration=std::chrono::duration<double,std::milli>(Clock::now()-before).count();
        auto& forest=w->forest;
        long long lost=0;
        for(auto& stone:w->stoneDamage.rocks)lost+=stone.milligrams;
        printf("%d,%.5f,%d,%d,%lld,%lld,%zu,%d\n",i,duration,forest.landing.branchBreaks,
            forest.landing.stoneAtoms,lost,static_cast<long long>(forest.landing.displaced),
            forest.debris.active(),forest.active);
    }
}
