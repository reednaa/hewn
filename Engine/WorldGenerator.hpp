#pragma once
#include "Math.hpp"
#include "Voronoi.hpp"
#include <memory>

namespace sw {
struct WorldSpec {
    uint64_t seed=0;
    static constexpr int revision=1;
    static constexpr int extent=240,half=extent/2,page=10,side=extent/page;
    static constexpr int columns=extent*16,sites=columns*columns;
    static bool inside(V2 p,float margin=0){
        return simd_all(p>=float(-half)+margin)&&simd_all(p<float(half)-margin);
    }
    static int key(int x,int z){return (z+columns/2)*columns+x+columns/2;}
    static int x(int key){return key%columns-columns/2;}
    static int z(int key){return key/columns-columns/2;}
    static int pageAt(V2 p){
        int x=std::clamp(int((p.x+half)/page),0,side-1);
        int z=std::clamp(int((p.y+half)/page),0,side-1);
        return z*side+x;
    }
    static V2 corner(int id){return V2{float(id%side*page-half),float(id/side*page-half)};}
    static int siteAt(V2 p){
        V3 address=voronoi::address(up(p*16,0));
        return key(std::clamp(int(address.x),-columns/2,columns/2-1),
                   std::clamp(int(address.z),-columns/2,columns/2-1));
    }
    static V2 centre(int id){
        return (V2{float(x(id)),float(z(id))}+V2{.5f+voronoi::stagger(z(id)),.5f})/16;
    }
    uint32_t stream(uint32_t channel)const{
        return hash32(hash32(uint32_t(seed))+hash32(uint32_t(seed>>32)^0xdcb5u)+channel);
    }
};

// The global fields and the river profile can be sampled without allocating
// any editable soil. Heights used by both contact and drawing are interpolated
// from a common lattice. Neighbouring pages never seed their own noise.
struct WorldGenerator : WorldSpec {
    enum Region {Estuary, Highlands, Reach, Islands, Heath, Overlook};
    Region region;
    uint32_t keySeed;
    float phase,bend,rain,warmth,flow,shore;
    V2 east,north;
    static constexpr int N=extent*2+1;
    std::vector<float> elevation;
    explicit WorldGenerator(uint64_t s):WorldSpec{s},keySeed(stream(37)){
        RNG r{stream(1)};
        region=Region(r.pick(6));
        phase=r.range(-pi,pi);
        bend=r.range(5,25);
        rain=r.range(.3f,1);
        warmth=r.f();
        flow=region==Heath||region==Islands?0.f:r.range(.09f,.33f);
        shore=r.range(-55,40);
        float a=r.range(-.62f,.62f);
        east={cosf(a),sinf(a)};north={-east.y,east.x};
    }
    float field(V2 p,int kind=0)const{return noise(p.x,p.y,keySeed+kind*7937u);}
    float channel(float v)const{
        return bend*sinf(v*.041f+phase)+4.4f*sinf(.097f*v-phase)+6.f*cosf(phase);
    }
    float stage(float u)const{
        if(region==Islands)return 0;
        if(region==Heath)return -15;
        return std::max(0.f,(u+(region==Highlands?151.f:region==Reach?95.f:64.f))
                          *(region==Highlands?.042f:region==Reach?.008f:.018f));
    }
    V2 basin(V2 p)const{
        float v=simd_dot(p,north);
        return {simd_dot(p,east)-channel(v),v};
    }
    float breadth(float v)const{
        return (region==Reach?5.6f:2.65f)+1.07f*cosf(v*.116f+phase)+
            (region==Overlook?15.f*expf(-sq((v-40.f)/17.f)):0.f);
    }
    float relief(V2 p)const{
        auto q=basin(p);
        float d=fabsf(q.x),v=q.y;
        float folds=field(p*.019f,1)*.66f+field(p*.047f,2)*.24f+field(p*.13f,3)*.10f;
        float fine=(field(p*.28f,5)-.5f)*.23f+(field(p*.81f,9)-.5f)*.088f;
        float mass=sq(field(p*.009f,4))*(region==Highlands?63.f:region==Reach?17.f:34.f);
        float base=mass+15*(folds-.40f)+fine;
        float band=field(p*.058f,17)-.5f;
        float h;
        if(region==Islands)
            h=base*.47f-2.4f+5*band+2.5f*gauss(p.x,p.y,29,26);
        else if(region==Heath)
            h=base*.86f+1.9f+1.4f*band;
        else{
            float bank=d-breadth(v)+band*1.2f;
            float lift=smooth(1,region==Highlands?21:44,bank);
            float slope=std::clamp(bank*.26f,-.78f,1.15f);
            h=stage(v)+slope+fine+lift*(std::max(.5f,base)+3*band);
            if(region==Estuary||region==Overlook){
                float coast=v+59.f+.46f*shore+13*band+8*sinf(.075f*q.x);
                h-=smooth(8,-18,coast)*(4.8f+lift*4.6f);
            }
        }
        // Higher breaks on the outer flanks continue into the distant ridges.
        float outer=smooth(57,140,fabsf(q.x));
        return std::max(-5.f,h+outer*(5+55*sq(folds))*(region==Islands?.28f:1.f));
    }
    void generate(){
        elevation.resize(N*N);
        for(int j=0;j<N;j++)for(int i=0;i<N;i++)
            elevation[j*N+i]=relief({i*.5f-half,j*.5f-half});
    }
    float height(V2 p)const{
        V2 q=(p+half)*2;
        if(elevation.empty()||simd_any(q<0)||simd_any(q>=float(N-1)))return relief(p);
        int i=int(q.x),j=int(q.y);
        const float* h=elevation.data()+j*N+i;
        return blend(blend(h[0],h[1],q.x-i),blend(h[N],h[N+1],q.x-i),q.y-j);
    }
    float level(V2 p)const{
        auto q=basin(p);
        return fabsf(q.x)<breadth(q.y)+2.f?stage(q.y):0.f;
    }
    float moisture(V2 p,float h)const{
        return saturate(.48f*rain+.29f*(field(p*.086f,8)-.5f)+.71f*smooth(1.5f,0,h-level(p))-.013f*h);
    }
    float forest(V2 p)const{
        return field(p*.035f,11)*.67f+field(p*.095f,15)*.33f+rain*.19f;
    }
    float stratum(V2 p,float h)const{
        return sinf(.95f*h+.18f*simd_dot(p,east)+2.6f*field(p*.024f,6)+phase);
    }
    C tint(V2 p,float h)const{
        float r=field(p*.31f,21),f=field(p*.058f,22);
        float y=h-level(p);
        float shadeForest=smooth(.49f,.82f,forest(p));
        C turf=mixColor(region==Heath?0xa98040:0x699442,region==Highlands?0x95ba62:0xccce58,.47f*r+.48f*f);
        turf=mixColor(turf,mixColor(0x3d653c,0x86663a,f),shadeForest*.83f);
        C pale=mixColor(0xc99564,0xffedb2,.43f*r+.55f*f);
        C earth=mixColor(pale,turf,smooth(.13f,.73f,y+.45f*(r-.5f)));
        float ledge=smooth(13,28,h+9*(f-.5f));
        return mixColor(earth,mixColor(0x786b5d,0xccbea1,r),ledge);
    }
};
}
