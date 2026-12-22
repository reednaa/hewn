// Replay exactly the simulation frames selected in Film.sh. Camera-only
// edits and the hold at the end of the mowing pass use the source frame.
#include "Exhibit.hpp"
#include <cassert>
#include <cstdio>
#include <memory>
using namespace sw;

static int output=0;
static void sample(const char* shot,int frames,int rate,int scene=0){
    auto owner=std::make_unique<World>();
    auto& w=*owner;
    w.scene=scene;w.build();
    Exhibit exhibit;
    auto& m=w.meadow;
    auto& d=w.forest.debris;
    std::vector<V3> initial;
    for(auto& c:d.chips)initial.push_back(c.pose.origin);
    int64_t total=m.total();
    std::string name=shot;
    std::vector<bool> touched(m.stems.size());
    int visited=0;
    for(int i=0;i<frames;i++){
        float t=i/float(frames-1),dt=1.f/rate;
        if(name=="mow"){
            auto& mower=m.mower;
            mower.equipped=t<.761f;
            mower.powered=t>=.063f&&t<.735f;
            w.step(w.grassCamera(smooth(.085f,.708f,t)),dt);
        }else if(Exhibit::has(name))exhibit.animate(w,name,t,dt);
        else w.step(w.camera(name=="coast"?blend(0.f,.56f,t):blend(.26f,.87f,t)),dt);
        if(name=="mow"&&i>=124&&i<164)continue;
        int leaves=0,aloft=0,moved=0;
        int64_t mg=0;
        for(size_t k=0;k<d.chips.size();k++){
            auto& c=d.chips[k];
            if(!c.foliage)continue;
            if(k<initial.size()){
                if(simd_distance(c.pose.origin,initial[k])>.01f)moved++;
            }else{leaves++;mg+=c.milligrams;}
            if(!c.settled)aloft++;
        }
        for(auto& r:m.flex.records)if(!touched[r.id]){touched[r.id]=true;visited++;}
        int64_t detached=0;
        for(auto pile:{&m.settled,&m.airborne,&m.outside})for(auto& strip:*pile)detached+=m.weight(strip);
        for(int j=0;j<((name=="mow"&&i==frames-1)?45:1);j++){
            printf("%d,%s,%d,%zu,%zu,%d,%d,%zu,%zu,%lld,%d,%d,%lld,%zu,%d\n",
                   output++,shot,i,m.stems.size(),m.flex.records.size(),visited,m.cuts,m.airborne.size(),
                   m.settled.size(),(long long)detached,leaves,aloft,(long long)mg,d.natural,moved);
        }
    }
    assert(m.total()==total&&m.conserved());
}
int main(){
    puts("frame,chapter,source,stems,bends,loaded,cuts,airborne,settled,loose_ug,leaves,free,loose_mg,litter,moved");
    sample("coast",92,30);
    sample("bough",126,60);
    sample("meadowwalk",100,30);
    sample("grasscut",96,60);
    sample("mow",168,30);
    sample("leafwalk",126,45,1);
    sample("sunset",86,30,2);
    assert(output==798);
}
