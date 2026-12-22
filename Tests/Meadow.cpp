#include "Meadow.hpp"
#include <cassert>
#include <cstdio>
using namespace sw;
int main(){
    Bed bed;
    bed.create(Landscape{},BedStyle::Joined);
    for(auto& c:bed.cells)c.base=0;
    for(auto& r:bed.rims)r.y=0;
    Meadow m;
    // A level calibration strip. The camera advances in fixed distance steps.
    for(int i=-24;i<=24;i++)for(int j=0;j<127;j++){
        bool ok=m.plant(bed,V2{.025f*i,1.6f+j*.025f},V2{0,0},V2{.012f,0},.32f,0x87b52f);
        assert(ok);
        m.stems.back().bend=0;
    }
    int64_t all=m.total();
    m.mower.equipped=true;
    auto pass=[&](float height,bool powered){
        m.mower.primed=false;
        m.mower.powered=powered;
        m.mower.clearance=height;
        int before=m.cuts;
        Eye eye{{0,1.58f,6.38f},0,-1.02f};
        for(int j=0;j<=400;j++){
            eye.p.z=6.38f-.01f*j;
            m.advance(bed,eye,1./120.);
            if(j%30==0)assert(m.total()==all);
        }
        m.mower.powered=false;
        m.advance(bed,eye,.95);
        assert(m.airborne.empty());
        assert(m.outside.empty()&&m.conserved());
        assert(m.total()==all);
        printf("  %.1f cm, power %d: %d more cuts, %.1f g rooted, %.1f g settled\n",
               height*100, powered,m.cuts-before,m.standing()*1.e-6,(all-m.standing())*1.e-6);
        return m.cuts-before;
    };
    assert(pass(.125f,false)==0);
    int first=pass(.125f,true);
    assert(first>3500);
    int missed=0;
    for(int i=0;i<int(m.stems.size());i++){
        auto& b=m.stems[i];
        float h=b.base.y+b.base.w*m.retained[i];
        if(fabsf(b.base.x)<.355f){
            // Sever the junction nearest the cutting plane. The two
            // jittered sites place it within one cell of that plane.
            float expected=b.interfaceAt((.125f-b.base.y)/b.base.w);
            if(m.retained[i]!=expected||fabsf(h-.125f)>b.base.w/b.cells())missed++;
        }
        if(fabsf(b.base.x)>.397f)assert(m.retained[i]==1.f);
    }
    assert(missed==0);
    assert(pass(.125f,true)==0);
    assert(pass(.2f,true)==0);
    assert(pass(.062f,true)==first);
    auto clip=m.settled[0];
    m.settled[0].source=m.settled[1].source;
    assert(!m.conserved());
    m.settled[0]=clip;
    m.outside.push_back(clip);
    m.settled.erase(m.settled.begin());
    assert(m.total()==all&&m.conserved());
    printf("  %zu blades, %zu landed clippings, mass conserved to the microgram\n",m.stems.size(),m.settled.size());
}
