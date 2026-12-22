#include "Tool.hpp"
#include <cstdio>
#include <cassert>
using namespace sw;
static void checkMix(){
    Mix m{{100001,122823,5454613,17}},initial=m,removed;
    RNG r{32};
    while(m.volume()){
        Units n=std::min<Units>(r.pick(3000)+1,m.volume());
        Mix sample=m.take(n);
        assert(sample.volume()==n);
        removed+=sample;
        assert(m+removed==initial);
    }
}
static void checkGeometry(Bed& bed){
    double area=0;
    int nonQuad=0;
    for(int id=0;id<bed.count;id++){
        auto& c=bed.cells[id];
        area+=c.area;
        if(c.count!=4)nonQuad++;
        assert(bed.at(c.site)==id);
        V2 a=bed.rims[c.start+c.count-1].p;
        for(int j=c.start;j<c.start+c.count;j++){
            auto& b=bed.rims[j];
            V2 centroid=(c.site+a+b.p)/3.f;
            assert(bed.at(centroid)==id);
            float measured=bed.sample(id,centroid);
            const auto& left=bed.rims[j==c.start?c.start+c.count-1:j-1];
            float expected=(c.elevation()+bed.rimHeight(c,left)+bed.rimHeight(c,b))/3.f;
            if(simd_distance(a,b.p)>.00008f)assert(fabsf(measured-expected)<.0003f);
            if(b.other>=0&&simd_distance(a,b.p)>.00002f){
                Column& other=bed.cells[b.other];
                bool shared=false;
                for(int k=other.start;k<other.start+other.count;k++){
                    auto& q=bed.rims[k];
                    if(q.other==id&&simd_distance(q.p,a)<.00005f)shared=true;
                }
                assert(shared);
            }
            a=b.p;
        }
    }
    assert(fabs(area-double(bed.x1-bed.x0)*(bed.z1-bed.z0))<.0005);
    if(bed.style==BedStyle::Voronoi)assert(nonQuad>bed.count*.74f);
    printf("footprint %.6f m2, %d irregular, ",area,nonQuad);
}
static void checkStroke(BedStyle method){
    Landscape landscape;
    Bed bed;
    bed.create(landscape,method);
    printf("Style %d: ",int(method));
    checkGeometry(bed);
    Mix total=bed.inventory();
    Shovel tool;
    float z=3.45f,x=landscape.path(z);
    Eye eye{{x,landscape.height(x,z)+1.58f,z},0,-1.02f};
    auto run=[&](int frames){
        for(int i=0;i<frames;i++){
            tool.advance(bed,eye,1./60.);
            if(i%24==0)assert(total==bed.inventory()+tool.inventory());
        }
        assert(total==bed.inventory()+tool.inventory());
    };
    assert(tool.start(bed,eye));
    V2 cut=tool.target.xz;
    int id=bed.at(cut);
    float old=bed.sample(id,cut);
    run(95);
    float hole=old-bed.sample(id,cut);
    assert(hole>.025f);
    assert(tool.load.volume()>litre&&tool.load.volume()<=tool.capacity);
    printf("%.3f L, %.3f kg, cut %.1f cm, ",double(tool.load.volume())/litre,tool.load.kg(),hole*100);
    eye.yaw=.57f;
    tool.tipping=true;
    run(24);
    assert(tool.parcels.size()>0);
    assert(tool.load.volume()>0);
    run(136);
    assert(tool.load.volume()==0&&tool.parcels.empty()&&!tool.escaped.volume());
    float rise=0;
    int top=0;
    for(int j=0;j<bed.count;j++){
        auto& c=bed.cells[j];
        if(c.offset()>rise){rise=c.offset();top=j;}
    }
    assert(rise>.025f);
    printf("pile %.1f cm, %zu active",rise*100,bed.active.size());
    auto& pile=bed.cells[top];
    eye.lookAt(up(pile.site,pile.elevation()));
    tool.tipping=false;
    run(25);
    assert(tool.start(bed,eye));
    run(117);
    assert(tool.load.volume()>0);
    assert(pile.offset()<rise);
    assert(total==bed.inventory()+tool.inventory());
    puts(", balanced");
}
// Compare the integrated rendered height change with the amount transferred.
static double renderedVolume(const Bed& bed){
    double total=0;
    for(const auto& patch:bed.patches){
        const auto& v=patch.mesh.v;
        for(size_t i=0;i<v.size();i+=3){
            const Vertex& a=v[i];const Vertex& b=v[i+1];const Vertex& c=v[i+2];
            double area=.5*std::abs((b.x-a.x)*(c.z-a.z)-(c.x-a.x)*(b.z-a.z));
            total+=area*(double(a.y)+b.y+c.y)/3.;
        }
    }
    return total;
}
static void checkTransfer(BedStyle method){
    Bed bed;
    bed.create(Landscape{},method);
    double start=renderedVolume(bed);
    Mix total=bed.inventory(),tray;
    V2 site{.0f,3.04f}; // straddles four mesh patches
    bed.nearby(site,.34f,[&](int id,Column& c){
        float d=simd_distance(site,c.site);
        if(d<.27f){
            tray+=c.extract(c.units(.22f*(1-sq(d/.27f))));
            bed.touch(id);
        }
    });
    for(int t=0;t<160;t++)bed.settle();
    bed.updateMeshes();
    double deficit=start-renderedVolume(bed);
    assert(fabs(deficit-tray.volume()/cubicMetre)<1.1e-6);
    assert(bed.inventory()+tray==total);
    assert(bed.conserved(tray));
    Mix edited=tray;
    assert(!edited.portions.empty());
    ++edited.portions.front().start;
    assert(edited==tray&&!bed.conserved(edited));
    RNG r{124};
    int narrow=-1;
    bed.nearby(V2{1.4f,4.5f},.36f,[&](int id,Column& c){
        if(narrow<0||c.area<bed.cells[narrow].area)narrow=id;
    });
    V2 landing=bed.cells[narrow].site;
    float worst=0;
    for(int t=0;t<1024;t++){
        if(tray.volume())for(int i=0;i<3;i++)
            bed.impact(landing+r.disk()*.039f,.026f,tray.take(78500));
        bed.settle();
        bed.nearby(landing,.42f,[&](int,Column& c){
            for(int k=c.start;k<c.start+c.count;k++)
                worst=std::max(worst,c.offset()-bed.cells[bed.rims[k].other].offset());
        });
        if(tray.volume()==0&&bed.active.empty())break;
    }
    bed.updateMeshes();
    assert(!tray.volume());
    assert(bed.active.empty());
    assert(bed.inventory()==total&&bed.conserved(tray));
    double err=fabs(start-renderedVolume(bed))*1000.;
    printf("  %d: peak neighbour jump %.2f cm, residual %.5f L\n",int(method),worst*100,err);
    assert(worst<.16f);
    assert(err<.0011);
}
static void repeated(){
    Bed bed;
    Landscape world;
    bed.create(world,BedStyle::Joined);
    Shovel tool;
    RNG r{831};
    Mix baseline=bed.inventory();
    for(int repeat=0;repeat<18;repeat++){
        Eye e{{.31f,world.height(.31f,3.5f)+1.58f,3.5f},r.range(-.31f,.31f),r.range(-1.36f,-.93f)};
        tool.tipping=false;
        tool.advance(bed,e,.38);
        assert(tool.start(bed,e));
        tool.advance(bed,e,1.26);
        assert(tool.load.volume()>0);
        e.yaw=r.range(-1.33f,1.33f);
        tool.fling=repeat%3==0;
        tool.tipping=true;
        tool.advance(bed,e,1.91);
        assert(tool.load.volume()==0);
        assert(baseline==bed.inventory()+tool.inventory()&&bed.conserved(tool.inventory()));
    }
    assert(tool.escaped.volume()==0);
    // Cross the boundary deliberately. The transfer must stay in the ledger.
    const float edge=bed.x1-.86f;
    Eye e{{edge,world.height(edge,3.1f)+1.58f,3.1f},0,-1.15f};
    tool.tipping=false;
    tool.advance(bed,e,.38);
    assert(tool.start(bed,e));
    tool.advance(bed,e,1.27);
    e.yaw=1.57f;
    tool.fling=true;
    tool.tipping=true;
    tool.advance(bed,e,2.6);
    assert(tool.escaped.volume()>0);
    assert(baseline==bed.inventory()+tool.inventory()&&bed.conserved(tool.inventory()));
    printf("19 strokes including a boundary throw, %.3f kg crossed edge, balanced\n",tool.escaped.kg());
}
int main(){
    checkMix();
    for(auto style:{BedStyle::Shared,BedStyle::Steps,BedStyle::Voronoi,BedStyle::Joined}){
        checkStroke(style);
        checkTransfer(style);
    }
    repeated();
}
