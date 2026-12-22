#pragma once
#include "Plants.hpp"
#include "StoneContact.hpp"

namespace sw {
template<class W>
inline void tuft(W& world,RNG& r,V3 p,float size,C hue,int count){
    for(int j=0;j<count;j++){
        V3 n=radial(tau*r.f());
        float h=size*r.range(.5f,1.35f);
        V3 base=p+n*h*.17f-Y*.033f;
        V3 top=base+(Y+n*r.range(.13f,.78f))*h;
        V3 w=cross(Y,n)*h*r.range(.047f,.155f);
        C bottom=shade(hue,r.range(.56f,.86f)), tip=shade(hue,r.range(.93f,1.31f));
        world.meadow.plant(world.bed,base.xz,top.xz-base.xz,w.xz*.566f,h,mixColor(bottom,tip,.69f));
    }
}
// The broad grass around stones has the same root, bend and cut history
// as the rest of the meadow. Avoid creating stems inside buried boulders.
template<class W>
inline void rosette(W& w,RNG& r,V3 p,float size,C hue,int count=10,bool grow=true){
    float a=r.f()*tau;
    for(int j=0;j<count;j++){
        V3 n=radial(a+2.4f*j);
        float h=size*r.range(.57f,1.16f);
        float lift=h*r.range(.25f,1.32f);
        V3 width=cross(Y,n)*h*r.range(.136f,.276f);
        C c=shade(hue,r.range(.79f,1.21f));
        if(grow)w.meadow.plant(w.bed,(p+n*h*.065f).xz,n.xz*h,width.xz*.67f,lift,c);
    }
}
inline void wildflower(Mesh& g,RNG& r,V3 p,float h,C hue,int form){
    V3 n=radial(r.f()*tau);
    V3 end=p+(Y+n*.258f)*h;
    V3 side=cross(n,Y);
    auto w=wind(Petal,h*1.35f);
    g.v.emplace_back(p-Y*.034f+side*.01f,Y,0x425338,Grass);
    g.v.emplace_back(p-Y*.034f-side*.01f,Y,0x425338,Grass);
    g.v.emplace_back(end,Y,0xaab532,wind(Grass,h*1.35f));
    g.v.emplace_back(p-Y*.034f+n*.011f,Y,0x425338,Grass);
    g.v.emplace_back(p-Y*.034f-n*.011f,Y,0x425338,Grass);
    g.v.emplace_back(end,Y,0xaab532,wind(Grass,h*1.35f));
    if(form==1){
        for(int i=0;i<7;i++){
            float f=i/7.f;
            V3 b=blend(p,end,.63f+.37f*f);
            V3 q=radial(i*2.4f);
            float size=h*(.114f-.057f*f);
            C c=mixColor(hue,0xffecd0,f*.55f);
            g.sprig(b+q*size*.23f,q*size,Y*size*1.126f,unit(q+Y),c,w);
        }
    }else{
        V3 up=unit(Y+n*.72f);
        float s=h*(form==2?.26f:.23f);
        V3 b=cross(side,up);
        C mid=form==2?0x532630:0xffb71f;
        g.sprig(end+up*.12f*s,side*s*.43f,b*s*.43f,up,mid,w);
        int k=form==2?5:7;
        for(int i=0;i<k;i++){
            float t=tau*i/k;
            V3 v=(cosf(t)*b+sinf(t)*side)*s;
            V3 dx=cross(v,up)*(form==2?.67f:.42f);
            V3 peak=end+v+up*s*r.range(.04f,.47f);
            g.tri(end,peak+dx,peak-dx,shade(hue,r.range(.88f,1.12f)),w,unit(up-v*2.f));
        }
    }
}
// Reserve the old generator's draws so removing the understory does
// not rearrange subsequent rock outcrops, tree roots or landmarks.
inline void skipUnderstory(RNG& r,bool near=false){
    r.skip(near?7*(41+9*22):3*(41+9*4));
}
template<class W>
void garden(W& w){
    Mesh& g=w.props;
    RNG r{0x73c65f};
    int scene=w.scene;
    struct Plant { size_t first,end; };
    std::vector<Plant> plants;
    auto remember=[&](size_t first){
        if(first<g.v.size())plants.push_back({first,g.v.size()});
    };
    // Keep flowers and loose rock clear of the rooted stem.
    auto clearance=[&](V3 p,float height){
        float free=3.f;
        for(auto& tree:w.forest.trees){
            if(simd_distance_squared(tree.base.xz,p.xz)>sq(3.5f))continue;
            auto& l=tree.shape.limbs.front();
            float range=l.b.y-l.a.y;
            float lo=saturate((p.y-l.a.y)/range),hi=saturate((p.y+height-l.a.y)/range);
            V2 a=blend(l.a,l.b,lo).xz,b=blend(l.a,l.b,hi).xz;
            V2 end=b-a;
            float t=saturate(simd_dot(p.xz-a,end)/std::max(.00001f,simd_length_squared(end)));
            float radius=std::max(blend(l.r0,l.r1,lo),blend(l.r0,l.r1,hi));
            free=std::min(free,simd_distance(p.xz,a+end*t)-radius-.05f);
        }
        return std::max(0.f,free);
    };
    // Failed placements consume the same local random sequence. The
    // positions of every other plant and stone remain deterministic.
    Mesh rejected;
    constexpr C wild[3][5]={{0xffeaab,0xfdb123,0xf55937,0xab85f5,0xfff2cc},
                            {0xffaa29,0xffca38,0xcd5125,0xf78c1c,0xffe0b1},
                            {0xd5a2f4,0xffcc43,0xf16375,0x9292ff,0xf8eee7}};
    for(int i=0;i<43200;i++){
        float x=r.range(-11,11),z=r.range(-1,22);
        float edge=fabsf(x-w.path(z));
        float growth=smooth(.65f,1.42f,edge+.72f*(noise(x*1.7f,z*1.8f)-.5f));
        if(!r.chance(growth))continue;
        float h=w.height(x,z);
        if(h<.37f)continue;
        float field=fbm(.4f*x,.57f*z);
        float patch=noise(1.45f*x,1.53f*z);
        float scale=smooth(.37f,1.12f,h+patch*.4f)*growth;
        float amount=scale*(field*.67f+patch*.5f);
        V3 p{x,h-.019f,z};
        C cool=scene==0?0x397453:scene==1?0x6f6326:0x216959;
        C warm=scene==0?0xd4db52:scene==1?0xe6ae3f:0xbfd560;
        C hue=mixColor(cool,warm,field*.52f+patch*.4f+r.range(-.24f,.24f));
        if(amount>.27f&&r.chance(.82f)){
            float length=r.range(.094f,.364f)*amount+.07f;
            tuft(w,r,p,length,hue,r.pick(3)+3);
            if(r.chance(.034f))rosette(w,r,p,r.range(.118f,.28f),mixColor(0x296645,hue,.57f),7);
        }
    }
    if(!w.study){
        RNG seeds{8243};
        for(int k=0;k<2180;k++){
            float x=seeds.range(-3.66f,-.71f),z=seeds.range(4.18f,10.75f);
            float border=smooth(1.58f,.49f,fabsf(x+2.14f)+.32f*sinf(z*2.16f))*smooth(3.76f,2.26f,fabsf(z-7.5f));
            if(!seeds.chance(border))continue;
            float h=w.ground(x,z);
            float field=fbm(x*.71f,z*.66f);
            C c=mixColor(0x2a844c,0xc0d64f,field+seeds.range(-.186f,.225f));
            if(scene==1)c=mixColor(0x987324,0xf0ab3f,field);
            tuft(w,seeds,V3{x,h,z},seeds.range(.183f,.324f)*(.82f+.47f*field),c,5);
        }
    }
    for(int i=0;i<195;i++){
        float z=r.range(2.4f,20),x=w.path(z)+(r.chance(.5)?-1:1)*r.range(1.16f,5.62f);
        float width=r.range(.28f,1.22f);
        int type=r.pick(5);
        for(int j=r.pick(16)+5;j>0;j--){
            V2 q=V2{x,z}+r.disk()*width;
            if(fabsf(q.x-w.path(q.y))<.83f||w.clearing(q))continue;
            float h=w.height(q.x,q.y);
            if(h<.51f)continue;
            V3 p=up(q,h-.015f);
            float s=r.range(.19f,.48f)*(type==3?1.42f:1.f);
            size_t start=g.v.size();
            s=std::min(s,1.55f*clearance(p,s*1.48f));
            rejected.v.clear();
            wildflower(s>.109f?g:rejected,r,p,std::max(s,.1f),wild[scene][type],type==3?1:type==2?2:0);
            w.anchor(start,p.xz);
            remember(start);
        }
    }
    for(int i=0;i<322;i++){
        float x=r.range(-17,17),z=r.range(.2f,27);
        float edge=fabsf(x-w.path(z));
        if(edge<2.13f||w.clearing(V2{x,z}))continue;
        float h=w.height(x,z);
        if(h<.42f)continue;
        V3 p{x,h,z};
        if(r.chance(.54f)){
            r.skip(2);
            skipUnderstory(r,edge<6&&z<17);
        }else{
            float s=r.range(.24f,1.11f);
            C c=scene==0?mixColor(0xb5a589,0xf9e7c2,r.f()):mixColor(0x65575a,0xc8b696,r.f());
            s=std::min(s,.63f*clearance(p,s*1.45f));
            if(s>.11f){
                w.solid(p.xz,s*.72f,s>.5f?s*.72f:0.f);
                if constexpr(requires{w.trunks.back().tree;})if(s>.5f)w.trunks.back().tree=-2;
            }
            rejected.v.clear();
            Mesh& rock=s>.11f?g:rejected;
            s=std::max(.1f,s);
            rock.stone(r,p-Y*.23f*s,V3{1.f,r.range(.61f,1.4f),.91f}*s,c);
            if(r.chance(.68f))rosette(w,r,p+X*s*.9f,s*.48f,0x80a13f,10,s>.11f);
        }
    }
    // Rocks grow later in the same random stream. Test complete seeds
    // against their actual faces before compacting any vertex ranges.
    // A blocked stalk takes its connected flowers and leaves with it.
    auto& stone=w.stoneContact;
    stone.build(g);
    auto clipped=[&](Plant plant){
        for(size_t k=plant.first;k<plant.end;k+=3){
            auto p=[&](int j,float wind){
                auto& v=g.v[k+j];
                return treeparts::point(v)+V3{.037f,0,.019f}*(wind*((v.attrs>>8)&255)/255.f);
            };
            V3 a=p(0,0),b=p(1,0),c=p(2,0);
            V3 lo=simd_min(a,simd_min(b,c)),hi=simd_max(a,simd_max(b,c));
            if(!stone.mayTouch((lo+hi)*.5f,.065f+.5f*simd_reduce_max(hi-lo)))continue;
            StoneContact::Overlap hit;
            stone.intersect(w,a,b,c,hit);
            if(hit.gap<.0015f)return true;
            if((g.v[k].attrs|g.v[k+1].attrs|g.v[k+2].attrs)&0xff00u)
                for(float wind:{-1.48f,1.48f}){
                    stone.intersect(w,p(0,wind),p(1,wind),p(2,wind),hit);
                    if(hit.gap<.0015f)return true;
                }
        }
        return false;
    };
    auto out=g.v.begin(),read=out;
    for(auto plant:plants)if(clipped(plant)){
        auto stop=g.v.begin()+plant.first;
        out=out==read?stop:std::move(read,stop,out);
        read=g.v.begin()+plant.end;
    }
    if(out!=read)g.v.erase(std::move(read,g.v.end(),out),g.v.end());
}
// Pick additional plant centres from the same cells that support feet
// and tools. Use a separate seed stream to keep adjacent growth stable.
template<class W>
void grassland(W& w){
    if(w.study)return;
    RNG r{0x53c5397u+uint32_t(w.scene)*97u};
    auto& m=w.meadow;
    for(int i=0;i<51500;i++){
        V2 q{r.range(-18.35f,18.35f),r.range(-1.97f,22.27f)};
        float border=std::max(fabsf(q.x)-10.5f,-.61f-q.y);
        int cell=w.bed.at(q);
        if(cell<0)continue;
        V2 p=w.bed.cells[cell].site;
        float h=w.bed.sample(cell,p);
        if(h<.42f)continue;
        float drift=noise(p.x*.97f,p.y*1.39f);
        float lane=fabsf(p.x-w.path(p.y))+.53f*(drift-.5f);
        if(lane<.72f)continue;
        float patch=fbm(.43f*p.x,.49f*p.y);
        float exposure=saturate(1.7f*patch+.44f*drift-.51f);
        float edge=smooth(-.48f,.63f,border);
        // Low, silver-green clumps in the thinner parts of the central
        // sward. Keep the footpath bare and let the rocky coast show.
        float inner=.115f*(1.22f-smooth(.4f,.68f,patch));
        if(!r.chance(blend(inner,.28f+.57f*exposure,edge)*smooth(.72f,1.28f,lane)))continue;
        float size=r.range(.073f,.193f)*(.68f+.62f*exposure+.48f*edge);
        C cool=w.scene==0?0x447454:w.scene==1?0x72722e:0x296954;
        C warm=w.scene==0?0xc5d966:w.scene==1?0xeaaa4f:0xabca68;
        C c=mixColor(cool,warm,saturate(.67f*drift+.33f*patch));
        tuft(w,r,up(p,h),size,c,3+r.pick(3));
    }
    // Do this once, before identities enter the simulation or archives.
    // A root cannot germinate inside a boulder, even a small anchored one.
    m.germinate([&](const auto& s){
        V3 p=s.base.xyz+Y*.024f;
        if(w.stoneContact.height(w,p.xz,p.y)>p.y)return false;
        for(const auto& t:w.forest.trees)
            if(simd_distance_squared(p.xz,t.base.xz)<sq(.91f*t.radius)
                &&fabsf(t.base.y-p.y)<t.radius*1.5f+.09f)return false;
        return true;
    });
}
template<class W>
void stones(W& w) {
    RNG r{391};
    Mesh& g=w.props;
    for(int i=0;i<2700;i++){
        float z=r.range(-2,17),x=w.path(z)+r.range(-3.8f,3.8f);
        float h=w.height(x,z);
        float q=fabsf(x-w.path(z));
        float coverage=noise(x*1.1f,z*2.21f);
        if(h>1.25f&&q<.8f&&!r.chance(.186f))continue;
        if(coverage<.47f)continue;
        float s=r.range(.024f,.105f)*smooth(.35f,.65f,coverage);
        if(h<.625f||q>1.35f)s*=r.range(1.05f,2.17f);
        if(s<.025f||w.clearing(V2{x,z}))continue;
        V3 p{x,h-.009f,z};
        C c=mixColor(0x725346,0xe9cc9c,r.f());
        if(r.chance(.19f))c=0xffebcd;
        size_t start=g.v.size();
        g.stone(r,p,V3{1,.64f,.84f}*s,c,5);
        w.anchor(start,p.xz);
    }
}
}
