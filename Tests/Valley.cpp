#include "Archive.hpp"
#include "FieldRun.hpp"
#include "DistantGround.hpp"
#include "Walker.hpp"
#include <cassert>
#include <cstdio>
using namespace sw;

static double area(const Mesh& m,int first){
    double total=0;
    for(int k=first;k<int(m.v.size());k+=3){
        V2 a{m.v[k].x,m.v[k].z},b{m.v[k+1].x,m.v[k+1].z},c{m.v[k+2].x,m.v[k+2].z};
        double det=cross2(c-a,b-a);
        assert(det>=-.0000001);
        total+=det*.5;
    }
    return total;
}
static void distant(const Bed& bed){
    DistantGround lod;
    Mesh low;
    int reduced=0;
    for(int i=0;i<int(bed.patches.size());i++){
        low.v.clear();
        if(!lod.patch(low,bed,i))continue;
        assert(bed.patches[i].revision==1);
        assert(fabs(area(low,0)-area(bed.patches[i].mesh,0))<1.e-5);
        ++reduced;
    }
    assert(reduced>int(.98f*bed.patches.size()));
}
static void valley(int scene){
    auto storage=std::make_unique<World>();
    auto& w=*storage;
    w.style=BedStyle::Joined;w.scene=scene;w.build();
    auto& b=w.bed;
    if(!scene)distant(b);
    Mix before=b.inventory();
    Units moved=0;
    std::vector<int> touched;
    for(auto p:{V2{-17.2f,-1.2f},V2{17.6f,-.96f},V2{16.93f,21.54f},V2{-17.47f,21.81f},
                V2{-6.4f,7.53f},V2{8.2f,12.46f},V2{0,20.3f},V2{-.5f,8.3f}}){
        int id=b.receivingCell(p);
        assert(id>=0&&simd_distance(p,b.cells[id].site)<2.4f);
        auto& c=b.cells[id];
        auto was=c.volume();
        V3 site=up(c.site,c.elevation());
        V3 hit;
        assert(b.hit(site+Y*1.12f,-Y,hit)&&simd_distance(site,hit)<.002f);
        auto amount=pressSoil(b,{site,Y,{},64.f,97.f});
        assert(amount>0&&c.volume()<was);
        b.updateMeshes();
        int patch=Bed::block(id%Bed::cols,id/Bed::cols);
        DistantGround lod;
        Mesh proxy;
        assert(!lod.patch(proxy,b,patch));
        touched.push_back(id);
        moved+=amount;
    }
    assert(std::any_of(touched.begin(),touched.end(),[](int i){return i>=65536;}));
    assert(b.inventory()==before&&b.conserved({}));
    if(!scene){
        V2 spot{-.26f,7.8f};
        int was=b.revision;
        w.stepOnSoil(spot,V2{0,-1},2.46f,3.2f);
        assert(b.revision>was&&b.conserved({}));
        FieldRun f(w);
        f.firstTools();f.equip(Item::Axe);
        bool struck=false;
        for(int i=0;i<12&&!struck;i++){
            V2 p{.09f*i,8.07f};
            f.eye=Eye{up(p,w.floor(p)+1.13f),.1f,-1.08f-.032f*i};
            auto h=f.forecast(f.eye);
            if(h.surface!=Impact::Soil||h.energy<4)continue;
            auto total=b.cells[h.face].volume();
            f.chop();
            struck=b.cells[h.face].volume()<total;
        }
        assert(struck&&b.conserved({}));
    }
    auto save=archive::capture(w,w.camera(0),1.f);
    auto restored=std::make_unique<World>();
    restored->scene=scene;restored->style=w.style;restored->build();
    Eye eye;float t=0;
    archive::resume(*restored,eye,t,save);
    for(auto id:touched){
        assert(b.cells[id].volume()==restored->bed.cells[id].volume());
        assert(b.cells[id].source==uint32_t(id));
    }
    assert(save==archive::capture(*restored,eye,t));
    printf("Scene %d, %d soil columns. Moved %.3f L across eight sites including the valley corners. Exact roundtrip.\n",
        scene,Bed::count,double(moved)/litre);
}
int main(){for(int i=0;i<3;i++)valley(i);}
