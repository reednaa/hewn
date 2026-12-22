#pragma once
#include "WorldGenerator.hpp"

namespace sw {
struct SpawnResolver {
    // The tests are read-only. Spawn choice cannot create a clearing or
    // change any plant, deposit or neighbouring specimen.
    template<class W> static Eye find(const W& w){
        auto safe=[&](V2 p){
            if(!WorldSpec::inside(p,2))return false;
            float h=w.ground(p.x,p.y);
            if(h<w.terrain->level(p)+.16f||w.waterDepth(p)>.02f)return false;
            for(auto d:{V2{.31f,0},V2{-.31f,0},V2{0,.31f},V2{0,-.31f}}){
                V2 q=p+d;
                if(fabsf(w.ground(q.x,q.y)-h)>.155f)return false;
            }
            if(simd_distance(w.constrain(p,p),p)>.01f)return false;
            for(auto& t:w.trunks)if(simd_distance_squared(t.p,p)<sq(.63f+t.radius))return false;
            if(w.stoneContact.height(w,p,h)>h+.04f)return false;
            return true;
        };
        for(int ring=0;ring<115;ring++){
            float best=-1;
            Eye eye;
            auto consider=[&](int x,int z){
                V2 p={float(x),float(z)};
                if(!safe(p))return;
                V3 feet=up(p,w.ground(p.x,p.y));
                V3 hit;
                if(w.rockIndex.trace(w.props,feet,feet+Y*1.95f,hit)||
                   w.forest.index.trace(w.forest.standing,feet,feet+Y*1.95f,hit))return;
                for(int k=0;k<12;k++){
                    Eye e{feet+Y*1.58f,k*tau/12,-.125f};
                    bool walk=true;
                    auto pos=p;
                    for(int j=1;j<=12;j++){
                        V2 q=p+e.forward().xz*(j*.25f);
                        if(!safe(q)||simd_distance(w.constrain(q,pos),q)>.01f){walk=false;break;}
                        pos=q;
                    }
                    if(!walk)continue;
                    float score=0;
                    for(int j=-1;j<=1;j++){
                        auto a=e;a.yaw+=j*.46f;a.pitch=-.035f;
                        V3 tip=a.p+a.forward()*57;
                        for(auto t:{0,1}){
                            auto& index=t?w.forest.index:w.rockIndex;
                            if(index.trace(t?w.forest.standing:w.props,a.p,tip,hit))tip=hit;
                        }
                        float range=simd_distance(tip,a.p);
                        for(float d=3;d<range;d+=2){
                            auto q=a.p+a.forward()*d;
                            if(w.ground(q.x,q.z)>q.y){range=d;break;}
                        }
                        score+=sqrtf(range)*(j?1:1.5f);
                    }
                    if(score>best){best=score;eye=e;}
                }
            };
            for(int i=-ring;i<=ring;i++){
                consider(i,ring);
                if(ring)consider(i,-ring);
                if(i>-ring&&i<ring){consider(ring,i);consider(-ring,i);}
            }
            if(best>=0)return eye;
        }
        throw std::runtime_error("No walkable land found for this seed");
    }
};

template<class W>void valley(W& w){
    auto& g=*w.terrain;
    w.bed.open(w.terrain);w.meadow.expand();
    w.housing.expanded=w.storage.expanded=true;
    w.sun=unit(V3{-.61f,.49f+.41f*g.rain,.42f-.26f*g.warmth});
    // Extend the same field beyond the study area, so a ridge has the same
    // profile from both directions. This outer band is visual scenery.
    for(int z=-360;z<360;z+=4)for(int x=-360;x<360;x+=4){
        if(x>=-120&&z>=-120&&x<120&&z<120)continue;
        auto point=[&](float i,float j){return V3{i,g.height({i,j}),j};};
        auto a=point(x,z);
        w.land.quad(a,point(x,z+4),point(x+4,z+4),point(x+4,z),g.tint(a.xz,a.y),Highland);
    }
    // Independent per-site streams make a plant's shape independent of
    // streaming order and of the number of other plants that succeeded.
    auto scatter=[&](int n,int kind,auto visit){
        for(int z=0;z<n;z++)for(int x=0;x<n;x++){
            int key=z*n+x;
            RNG r{hash32(g.stream(kind)^uint32_t(key))};
            V2 p=(V2{float(x),float(z)}+V2{r.range(.12f,.88f),r.range(.12f,.88f)})*(238.f/n)-119.f;
            float h=g.height(p);
            visit(r,p,h,h-g.level(p),key);
        }
    };
    scatter(48,2,[&](RNG& r,V2 p,float h,float dry,int key){
        float f=g.forest(p);
        if(dry<.31f||h>32||!r.chance(.013f+smooth(.51f,.87f,f)*.47f))return;
        float tall=r.range(3.1f,8.6f),radius=tall*.036f;
        V3 base=up(p,w.ground(p.x,p.y)-.034f);
        int k=int(w.forest.trees.size());
        w.trunks.push_back({p,radius,k});
        w.forest.trees.push_back(Tree{base,tall,radius});
        auto& m=w.forest.trees.back().shape;
        treeparts::record(m,specimenId(g.seed^0x9252be40a672b020ULL,key));
        bool broad=r.f()<.16f+.6f*g.warmth&&h<15;
        float grove=g.field(p*.038f,83);
        int detail=(grove>.74f&&f>.72f)?2:1;
        if(broad){
            C c=g.warmth>.57f?mixColor(0xb6401d,0xffce40,r.f()):mixColor(0x50873b,0xe1cf50,r.f());
            maple(m,r,base,tall,mixColor(c,0xfad779,.28f*grove),detail);
        }else pine(m,r,base,tall,mixColor(0x194844,0x87a349,.33f*r.f()+.67f*grove),detail);
    });
    auto clear=[&](V2 p,float margin){
        for(auto& t:w.trunks)if(simd_distance_squared(p,t.p)<sq(margin+t.radius))return false;
        return true;
    };
    scatter(65,3,[&](RNG& r,V2 p,float h,float,int){
        float band=g.stratum(p,h);
        if(!r.chance(.12f+.5f*smooth(.53f,1,band)))return;
        float size=r.range(.18f,.8f)*(h>10?2.9f:1.f);
        if(!clear(p,size))return;
        V3 base=up(p,h-.28f*size);
        C c=mixColor(0x6d7173,0xf2d8ad,r.f());
        int count=1+r.pick(4);
        for(int i=0;i<count;i++){
            float a=size*r.range(.54f,1.09f);
            V3 q=base+up(r.disk()*size*.68f,0);
            int first=int(w.props.v.size());
            w.props.stone(r,q,V3{a,a*r.range(.55f,1.59f),a*.84f},shade(c,r.range(.83f,1.08f)));
            w.anchor(first,q.xz);
        }
    });
    w.forest.rebuild();w.indexRocks();
    scatter(59,4,[&](RNG& r,V2 p,float h,float dry,int key){
        if(dry<.045f||!clear(p,.41f)||w.stoneContact.height(w,p,h)>h+.01f)return;
        float wet=g.moisture(p,h),f=g.forest(p);
        bool mineral=g.stratum(p,h)>.65f;
        Item item;
        float q=r.f();
        if(q<.29f&&f>.50f)item=Item::Stick;
        else if(q<.58f&&wet>.16f&&f<.79f)item=Item::Fibre;
        else if(q>.79f&&(mineral||dry<1.5f||h>8.f))item=Item::Stone;
        else return;
        Resource node;node.p=up(p,h);node.seed=r.seed;
        if(item==Item::Stone&&mineral&&r.chance(.32f))node.tool=Item::Pick;
        uint64_t source=specimenId(g.seed^0xb385b1263000ULL^(uint64_t(item)<<48),key);
        int n=item==Item::Fibre?4+r.pick(5):1+r.pick(3);
        for(int i=0;i<n;i++){
            auto a=forage::grow(item,specimenId(source,i),i,node.tool==Item::Pick);
            if(node.tool==Item::Pick&&g.stratum(p,h)>.87f){
                auto rich=std::make_shared<Artifact>(*a);
                rich->matter.ore=llround(rich->milligrams()*(.45+.28*r.f()));
                for(auto& v:rich->shape.v)v.albedo=mixColor(v.albedo,0xb1562b,.59f);
                a=rich;
            }
            node.objects.push_back(a);
        }
        w.survival.nodes.push_back(std::move(node));
    });
    // Scattered windfall, grown once with its own fork, taper and grain.
    // It can be hauled intact, buoyed, cut or fastened like a felled section.
    scatter(23,8,[&](RNG& r,V2 p,float h,float dry,int key){
        if(dry<.15f||h>22||g.forest(p)<.58f||!r.chance(.35f)||!clear(p,1.85f))return;
        uint64_t source=specimenId(g.seed^0xda2a6721d857ULL,key);
        auto a=forage::grow(Item::Log,source,0,false);
        V2 dir=r.disk();
        if(simd_length_squared(dir)<.01f)return;
        dir=simd_normalize(dir);
        float top=-INFINITY;
        for(int j=-8;j<=8;j++){
            auto q=p+dir*(a->length*.0625f*j);
            if(!WorldSpec::inside(q))return;
            float floor=w.ground(q.x,q.y);
            top=std::max(top,floor);
            if(fabsf(floor-h)>.14f||w.stoneContact.height(w,q,floor)>floor+.015f)return;
        }
        auto& b=w.forest.wood.emplace_back();
        b.shape=a->shape;b.record=a;b.id=a->id;
        b.grams=Downwood::weigh(b.shape);
        b.pose=shaping::along(up(p,top+a->diameter*.5f),up(dir,0),Y);
        b.resting=true;
    });
    if(!w.forest.wood.empty())w.forest.rebuild();
    w.survival.remember();
    w.survival.restore(w);
    scatter(415,6,[&](RNG& r,V2 p,float h,float dry,int){
        if(dry<.125f||h>23)return;
        float patch=g.field(p*.32f,42),green=g.field(p*.052f,7);
        if(!r.chance(.24f+.74f*patch)||w.stoneContact.height(w,p,h)>h+.01f)return;
        C c=mixColor(g.region==WorldGenerator::Heath?0x997535:0x478348,0xdedd64,.37f*green+.46f*patch);
        float size=r.range(.092f,.33f)*(.56f+patch);
        tuft(w,r,up(p,h),size,c,3+r.pick(4));
    });
    scatter(102,7,[&](RNG& r,V2 p,float h,float dry,int){
        if(dry<.22f||h>17||g.field(p*.14f,19)<.70f||w.stoneContact.height(w,p,h)>h)return;
        C petals[]={0xffa02b,0xfff8ca,0xd88ce7,0xe55334};
        int kind=r.pick(4);
        for(int k=0;k<3;k++){
            auto q=p+r.disk()*.26f;
            auto first=w.props.v.size();
            wildflower(w.props,r,up(q,g.height(q)),r.range(.19f,.42f),petals[kind],kind%3);
            w.anchor(first,q);
        }
    });
    w.meadow.flowers.grow(w);
    w.updateCover();
    w.water.create(g);
    w.water.barriers(w);
    w.spawn=SpawnResolver::find(w);
}
}
