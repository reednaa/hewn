#include "World.hpp"
#include <cmath>
#include <chrono>
#include <numeric>
#include <cstdio>
#include <string>
#include <cassert>

using namespace sw;
using Clock=std::chrono::steady_clock;
static void report(const std::string& label,std::vector<double> samples){
    std::sort(samples.begin(),samples.end());
    auto n=samples.size();
    double mean=std::accumulate(samples.begin(),samples.end(),0.)/n;
    printf("%-21s %6.3f  %6.3f  %6.3f  %6.3f  %6.3f\n",
           label.c_str(),mean,samples[n/2],samples[n*95/100],samples[n*99/100],samples.back());
}
int main(){
    puts("60 Hz input, 120 Hz physics. CPU milliseconds including mesh generation.");
    puts("case                   mean   median  p95     p99     max");
    auto clock=[](){return Clock::now();};
    auto ms=[](auto a,auto b){return std::chrono::duration<double,std::milli>(b-a).count();};
    std::vector<double> dig,grass,harvest,idle,flight,clip;
    for(int iteration=0;iteration<4;iteration++){
        World w;
        w.build();
        const Mix original=w.bed.inventory();
        const auto blades=w.meadow.total();
        for(int frame=0;frame<120;frame++){
            auto a=clock();
            w.step(w.camera(float(frame)/120),1./60.);
            idle.push_back(ms(a,clock()));
        }
        for(int frame=0;frame<360;frame++){
            float z=3.45f,x=w.path(z);
            Eye e{{x,w.height(x,z)+1.58f,z},frame>=148?.54f:0.f,-1.02f};
            if(frame==15){bool started=w.tool.start(w.bed,e);assert(started);}
            w.tool.tipping=frame>=168&&frame<258;
            auto a=clock();
            w.step(e,1./60.);
            if(frame>=27&&frame<87)dig.push_back(ms(a,clock()));
            if(frame>=169&&frame<270)flight.push_back(ms(a,clock()));
        }
        assert(original==w.bed.inventory()+w.tool.inventory());
        w.tool.equipped=false;
        auto& m=w.meadow;
        m.mower.equipped=m.mower.powered=true;
        for(int frame=0;frame<300;frame++){
            Eye e=w.grassCamera(float(frame)/300.f);
            auto start=clock();
            m.advance(w.bed,e,1./60.);
            auto mid=clock();
            w.moving.v.clear();mowerMesh(w.moving,m.mower);w.litter.update(w.moving,m);
            auto end=clock();
            grass.push_back(ms(start,end));
            harvest.push_back(ms(start,mid));
            clip.push_back(ms(mid,end));
        }
        assert(blades==m.total());
        if(!iteration)printf("Trace %d blades, %d cuts, %zu clippings on ground, %.4f g harvested\n",
            int(m.stems.size()),m.cuts,m.settled.size(),(m.total()-m.standing())*1e-6);
    }
    report("idle walk",idle); report("shovel",dig); report("pour and settle",flight);
    report("mower total",grass);report("  cutter + flight",harvest);report("  geometry",clip);
}
