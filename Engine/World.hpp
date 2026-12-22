#pragma once
#include <stdexcept>
#include "Buildings.hpp"
#include "Plants.hpp"
#include "Backdrop.hpp"
#include "Understory.hpp"
#include "Landscape.hpp"
#include "Mill.hpp"
#include "Tarn.hpp"
#include "ToolMesh.hpp"
#include "MowerMesh.hpp"
#include "Headland.hpp"
#include "StoneContact.hpp"
#include "StoneDamage.hpp"
#include "Forest.hpp"
#include "Windfall.hpp"
#include "Wildlife.hpp"
#include "Survival.hpp"
#include "Housing.hpp"
#include "Storage.hpp"
#include "Actions.hpp"
#include "Home.hpp"
#include "ImpactEstimate.hpp"
#include "Industry.hpp"
#include "SurfaceIndex.hpp"
#include "Valley.hpp"
#include "Water.hpp"

namespace sw {
struct World : Landscape {
    Eye spawn;
    WaterSystem water;
    float waterDepth(V2 p)const{return std::max(0.f,(terrain?water.height(p):0.f)-ground(p.x,p.y));}
    Mesh land,props;
    Bed bed;
    Shovel tool;
    Meadow meadow;
    Litter litter;
    Forest forest;
    Wildlife wildlife;
    ContactIndex rockIndex;
    StoneContact stoneContact;
    StoneDamage stoneDamage;
    Survival survival;
    Housing housing;
    Home home;
    Industry industry;
    Storage storage;
    Forearm arm;
    anatomy::Human body;
    std::vector<anatomy::Human> figures; // Additional poses in the crowd trial.
    Actions actions;
    work::Notebook notebook;
    int structureRevision=0;
    mutable SurfaceIndex built;
    const SurfaceIndex& structureIndex()const{
        built.fit(housing.solids,housing.revision);
        return built;
    }
    template<class Add>
    void timberSolids(V3 p,float radius,Add&& add)const{
        if(housing.solids.v.empty())return;
        float limit=radius+.0015f,best=sq(limit);
        int face=-1;
        V3 at{};
        const auto& skin=housing.solids.v;
        structureIndex().visit(p-limit,p+limit,[&](int start,int end){
            for(int k=start;k<end;k+=3){
                auto mat=skin[k].attrs&255;
                if(mat!=Stone&&mat!=Handle&&mat!=Timber&&mat!=Fallen)continue;
                V3 a=shaping::xyz(skin[k]),b=shaping::xyz(skin[k+1]),c=shaping::xyz(skin[k+2]);
                if(simd_any(simd_min(a,simd_min(b,c))>p+limit)||simd_any(simd_max(a,simd_max(b,c))<p-limit))continue;
                V3 q=mineral::closestPoint(p,a,b,c);
                float d=simd_distance_squared(p,q);
                if(d<best){best=d;face=k;at=q;}
            }
        });
        if(face>=0)add(at,best>1.e-12f?unit(p-at):Y,sqrtf(best)-radius,face);
    }
    // Defer structural edits until the solver has released its references
    // to the moving timber array. A collapsing post may add new bodies.
    WoodImpact frameHit;
    void timberHouse(const TimberStrike& hit,int face){
        if(face<0||size_t(face)>=housing.solids.v.size()||hit.joules<=.1f||
           hit.joules*.29f<=frameHit.energy)return;
        frameHit.surface=Impact::House;frameHit.stone=true;
        frameHit.point=hit.point;frameHit.normal=hit.normal;frameHit.face=face;
        frameHit.material=housing.solids.v[face].attrs&255;
        frameHit.energy=hit.joules*.29f;frameHit.momentum=hit.impulse;
        frameHit.motion=-hit.normal;frameHit.contacts={hit.point};
    }
    template<class H>void finishTimber(H& h){
        if(!frameHit.valid())return;
        if constexpr(requires{h.impact(*this,frameHit);}){
            if(h.impact(*this,frameHit)){
                actions.sound(Cue::Knock);
                updateCover();
            }
        }
        frameHit={};
    }
    std::vector<V2> supportMask;
    std::vector<int> anchorCells;
    std::vector<bool> anchorStone;
    V2 anchorSupport(uint32_t anchor)const{
        size_t k=anchor-1;
        if(k>=anchorCells.size())return {};
        int id=anchorCells[k];
        // A small stone loses support as the material beneath it is
        // excavated. It can sink into the cavity or be buried by deposits.
        // The same shift is used for the tool sweep, falling wood and GPU.
        if(anchorStone[k])return V2{bed.cells[id].offset(),0};
        return size_t(id)>=supportMask.size()?bed.supports[id]:supportMask[id];
    }
    void syncAnchors(){
        rockIndex.shifts.resize(anchorCells.size());
        float lift=0;
        for(size_t k=0;k<anchorCells.size();k++)if(anchorStone[k]){
            float shift=anchorSupport(uint32_t(k+1)).x;
            if(terrain&&shift!=rockIndex.shifts[k])++rockRevision;
            rockIndex.shifts[k]=shift;
            lift=std::max(lift,rockIndex.shifts[k]);
        }
        stoneContact.maxLift(lift);
    }
    void indexRocks(){
        ++rockRevision;
        rockIndex.build(props,0,true);
        stoneContact.build(props);
        syncAnchors();
    }
    StoneEffect strikeStone(const StoneStrike& hit){
        auto effect=stoneDamage.strike(*this,hit);
        if(effect.changed()){
            indexRocks();
            forest.debris.rockChanged(*this,effect.low,effect.high);
            meadow.rockChanged(*this,effect.low,effect.high);
            forest.supportRevision=-1;
            actions.bow.bed=-1;
        }
        return effect;
    }
    void arrowImpact(Shaft& s,V3 start,V3 end){
        FreeImpact::arrow(*this,s,start,end);
    }
    void timberContact(const Downwood&,const TimberStrike& hit,bool rock){
        if(!rock||hit.joules<1.f)return;
        int face=-1;
        float best=sq(.025f);
        rockIndex.nearby(hit.point-.026f,hit.point+.026f,[&](int i){
            if(!mineral::usable(props,i))return;
            V3 q=hit.point-Y*stoneOffset(*this,props.v[i].attrs>>16);
            auto v=&props.v[i];
            float d=simd_distance_squared(q,mineral::closestPoint(q,shaping::xyz(v[0]),shaping::xyz(v[1]),shaping::xyz(v[2])));
            if(d<best){best=d;face=i;}
        });
        if(face>=0)strikeStone({face,hit.point,-hit.normal,hit.joules,0,StoneDriver::Timber});
    }
    bool available(V2 p)const{
        return !study&&fabsf(p.x)<2.05f&&p.y>5.7f&&p.y<11.f;
    }
    bool clearing(V2 p)const{
        return available(p)||(!study&&fabsf(p.x+2.14f)<1.39f&&fabsf(p.y-7.45f)<3.574f);
    }
    struct Support {V2 p; float radius;int tree=-1;};
    std::vector<Support> trunks;
    void solid(V2 p,float radius,float collision){
        if(collision>0)trunks.push_back({p,collision});
        if(!terrain&&(p.x<bed.x0-radius||p.y<bed.z0-radius||p.x>bed.x1+radius||p.y>bed.z1+radius))return;
        bed.nearby(p,radius,[&](int,Column& c){
            if(simd_distance(c.site,p)<radius)c.fixed=true;
        });
    }
    Mesh& tree(V3 p,float h,float lock,float radius){
        solid(p.xz,lock,radius);
        if(study||p.z< -1.7f||p.z>22.f||fabsf(p.x)>18.f)return props;
        trunks.back().tree=int(forest.trees.size());
        forest.trees.push_back(Tree{p,h,radius});
        treeparts::record(forest.trees.back().shape,specimenId(0x360000u+scene,uint32_t(trunks.back().tree)));
        return forest.trees.back().shape;
    }
    // Rendering mask is kept apart from the physics supports. Covering
    // plants with a floor cannot create loose fibre or destroy soil.
    int supportRevision=-1;
    std::vector<int> covered;
    void updateCover(){
        bool structure=structureRevision!=housing.footprintRevision;
        if(structure){
            structureRevision=housing.footprintRevision;
            covered.clear();
            if(!housing.houses.empty())for(int i=0;i<int(bed.cells.size());i++)
                if(housing.occupied(bed.cells[i].site))covered.push_back(i);
            survival.restore(*this);
        }
        if(structure||supportRevision!=bed.revision){
            supportRevision=bed.revision;
            syncAnchors();
            if(covered.empty())supportMask.clear();
            else{
                supportMask=bed.supports;
                for(int i:covered) supportMask[i].y=2.f;
            }
        }
    }
    void anchor(size_t start,V2 p){
        int id=bed.at(p);
        if(id<0||start==props.v.size())return;
        if(anchorCells.size()>=65535)throw std::runtime_error("Too many anchored objects");
        anchorCells.push_back(id);
        anchorStone.push_back((props.v[start].attrs&255)==Stone);
        float dy=bed.sample(id,p)-height(p.x,p.y);
        for(size_t k=start;k<props.v.size();k++){
            props.v[k].attrs|=uint32_t(anchorCells.size())<<16;
            props.v[k].y+=dy;
            auto& v=props.v[k];
            if((v.attrs&255)==Stone&&v.y>=ground(v.x,v.z))
                v.albedo=mixColor(v.albedo,0xc25529,mineral::grade(shaping::xyz(v)));
        }
    }
    // A capsule rolling past rock sees the same anchored and scarred
    // triangle skin as a blade. Clip to the body above the step height
    // before projecting onto the player's plane of motion.
    V2 slideRock(V2 p,V2 previous,float groundHeight)const{
        constexpr float r=.197f;
        float low=groundHeight+.416f,high=groundHeight+1.72f;
        V3 lo=up(p-r,low),hi=up(p+r,high);
        if(!stoneContact.mayTouch(up(p,low+r),r+.001f))return p;
        for(int pass=0;pass<2;pass++){
            V2 correction{};
            float deepest=.00001f;
            rockIndex.nearby(lo,hi,[&](int face){
                auto* v=&props.v[face];
                if((v->attrs&255)!=Stone)return;
                float dy=rockIndex.offset(*v);
                V3 tri[8],out[8];
                for(int k=0;k<3;k++)tri[k]=shaping::xyz(v[k])+Y*dy;
                if(simd_any(simd_max(tri[0],simd_max(tri[1],tri[2]))<lo)||
                   simd_any(simd_min(tri[0],simd_min(tri[1],tri[2]))>hi))return;
                int n=3;
                for(float y:{low,high}){
                    int count=0;
                    for(int i=0;i<n;i++){
                        auto a=tri[i],b=tri[(i+1)%n];
                        bool in=y==low?a.y>=y:a.y<=y;
                        bool next=y==low?b.y>=y:b.y<=y;
                        if(in)out[count++]=a;
                        if(in!=next)out[count++]=blend(a,b,(y-a.y)/(b.y-a.y));
                    }
                    if(!count)return;
                    n=count;
                    std::copy_n(out,n,tri);
                }
                for(int i=0;i<n;i++){
                    V2 a=tri[i].xz,d=tri[(i+1)%n].xz-a;
                    V2 q=a+d*saturate(simd_dot(d,p-a)/std::max(1.e-12f,simd_length_squared(d)));
                    float dist=simd_distance(p,q);
                    if(dist<.00001f||r-dist<deepest)continue;
                    V2 normal=(p-q)/dist;
                    if(simd_dot(p-previous,normal)>=0)continue;
                    correction=normal*(r-dist);
                    deepest=r-dist;
                }
            });
            if(deepest<=.00001f)break;
            // Do not teleport a player who was already standing in a
            // narrow gap when terrain, deposits or a support changed.
            p+=correction*std::min(1.f,simd_distance(p,previous)/deepest);
        }
        return p;
    }
    V2 constrain(V2 p,V2 previous,float lift=0)const{
        for(const auto& obj:trunks){
            if(obj.tree==-2)continue;
            V2 d=p-obj.p;
            float radius=.206f+obj.radius;
            if(simd_length_squared(d)<radius*radius)
                p=obj.p+(simd_length_squared(d)<1.e-8f?V2{1,0}:simd_normalize(d))*radius;
        }
        if(terrain)p=simd_clamp(p,-119.7f,119.7f);
        else{
            p.x=std::clamp(p.x,-18.f,18.f);
            p.y=std::clamp(p.y,-1.7f,22.f);
        }
        float previousHeight=floor(previous)+std::max(0.f,lift);
        p=slideRock(p,previous,previousHeight);
        if(!forest.wood.empty())p=forest.constrain(p,floor(p));
        p=storage.constrain(p,previous);
        if(home.marked()&&simd_distance_squared(p,home.position())<sq(.31f)&&
           simd_distance_squared(previous,home.position())>simd_distance_squared(p,home.position()))return previous;
        p=housing.constrain(p,previous);
        if(floor(p)>previousHeight+.435f)return previous;
        return p;
    }
    float floor(V2 p)const{
        return housing.floor(p,woodSupport(*this,p.x,p.y));
    }
    // Plant contact is evaluated only on committed motion. Forecasts stay
    // read-only and a blocking wall truncates every path on the same tick.
    float sweepPlants(const StoneEdge& edge,const shaping::Frame& a,const shaping::Frame& b,
                      float dt,WoodImpact& solid,bool driven){
        PlantSweep sweep;
        sweep.sweep(edge,a,b,dt,solid.valid()?solid.fraction:1.f,driven);
        if(sweep.path.empty())return 1.f;
        forest.debris.brush(sweep);
        forest.brush(sweep,meadow.clock,&solid);
        meadow.brush(bed,sweep,sweep.sharp);
        if(solid.valid()&&sweep.spent>0){
            float ratio=std::max(0.f,1.f-sweep.spent/solid.energy);
            solid.energy*=ratio;
            solid.momentum*=sqrtf(ratio);
        }
        return sqrtf(1.f-saturate(sweep.spent/std::max(.00001f,sweep.energy)));
    }
    void shaftPlants(Shaft& shaft,V3 from,V3 to){
        PlantSweep sweep;
        sweep.sharp=true;
        sweep.radius=.0015f;
        sweep.energy=.5f*shaft.object->milligrams()*1.e-6f*simd_length_squared(shaft.velocity);
        sweep.add(from,to,shaft.velocity);
        forest.debris.brush(sweep);
        forest.brush(sweep,meadow.clock);
        meadow.brush(bed,sweep);
        shaft.velocity*=sqrtf(1.f-saturate(sweep.spent/std::max(.00001f,sweep.energy)));
    }
    void partLeaves(V3 base,float height,V3 velocity){
        float v2=simd_length_squared(velocity);
        // Keep occupied space clear when a walker stops inside a
        // crown. The solver is still dormant outside the leaf bounds.
        if(v2<.0025f)velocity={};
        PlantSweep sweep;
        sweep.radius=.174f;
        sweep.energy=28.f*v2;
        sweep.add(base+Y*.2f,base+Y*height,velocity);
        forest.brush(sweep,meadow.clock);
    }
    void brushFoot(V3 at,V2 ahead,float pace,float drop){
        PlantSweep sweep;
        sweep.radius=.075f;
        V3 motion=up(ahead*pace,-drop);
        sweep.energy=1.9f*simd_length_squared(motion);
        V3 direction=up(ahead,0);
        sweep.add(at-direction*.076f,at+direction*.088f,motion);
        forest.debris.brush(sweep);
        forest.brush(sweep,meadow.clock);
        meadow.kick(sweep);
    }
    void stepOnSoil(V2 p,V2 ahead,float pace,float landing){
        if(!bed.contains(p))return;
        float y=ground(p.x,p.y);
        if(floor(p)>y+.003f||woodSupport(*this,p.x,p.y)>y+.012f)return;
        auto& inv=survival.inv;
        float carried=inv.grams()*.001f;
        if(auto log=inv.hauled())carried+=.23f*log->grams*.001f;
        float kg=72.f+carried;
        // Two contact patches roll from the heel onto the forefoot.
        // The knees take most of the landing work before the bed yields.
        float speed=.17f+.074f*pace;
        float energy=kg*(.5f*sq(speed)+.046f*sq(landing));
        float impulse=kg*(speed+.24f*landing);
        Units change=0;
        for(float t:{-.066f,.067f}){
            V2 q=p+ahead*t;
            V3 at=up(q,ground(q.x,q.y));
            float share=t<0?.42f:.58f;
            change+=pressSoil(bed,{at,Y,{},energy*share,impulse*share});
        }
        if(change)bed.updateMeshes();
    }
    template<class H>
    void houseStep(H& h,double dt){
        if constexpr(requires{h.advance(*this,dt);})h.advance(*this,dt);
    }
    template<class H>
    void houseDraw(H& h){
        if constexpr(requires{h.falling.draw(moving);})h.falling.draw(moving);
    }
    AimCache aim;
    int rockRevision=0;
    Mesh moving;
    void step(Eye eye,double dt){
        auto spade=tool.primitive?survival.inv.find(actions.held):ArtifactRef{};
        if(spade&&tool.implement!=spade->id)tool.fit(spade);
        tool.advance(bed,eye,dt);
        if(terrain)water.advance(*this,dt);
        moving.v.clear();
        storage.update(*this);
        survival.update(*this);
        actions.update(*this,eye,dt);
        houseStep(housing,dt);
        if(!housing.structure.nodes.empty()&&housing.structure.revision!=bed.revision){
            housing.structure.revision=bed.revision;
            housing.settleFrame(*this);
        }
        home.advance(*this,eye,dt);
        industry.advance(*this,eye,float(dt));
        meadow.advance(*this,eye,dt);
        housing.update(*this,eye,survival.inv);
        updateCover();
        actions.draw(*this,eye);
        aim.draw(*this,eye);
        if(dt>0)aim.prepare(*this,eye);
        forest.draw(moving);
        home.draw(*this);
        houseDraw(housing);
        if(!study)wildlife.step(*this,eye,dt);
        if(housing.active)moving.v.insert(moving.v.end(),housing.preview.v.begin(),housing.preview.v.end());
        toolMesh(moving,tool,spade);
        mowerMesh(moving,meadow.mower);
        meadow.flowers.living(moving,*this);
        litter.update(moving,meadow);
    }
    BedStyle style=BedStyle::Voronoi;
    float ground(float x,float z)const{
        V2 p{x,z};
        if(terrain)return bed.ground(p);
        int k=bed.at(p);
        return k<0?height(x,z):bed.sample(k,p);
    }
    std::array<V3,6> lights{};
    V3 sun=unit(V3{-.65f,.89f,-.49f});
    Eye grassCamera(float f)const{
        float z=11.14f-5.47f*f,x=-2.12f;
        return Eye{{x,height(x,z)+1.58f,z},0,-.842f};
    }
    Eye camera(float t)const{
        if(terrain)return spawn;
        float z=14.f-t*12;
        float x=path(z);
        Eye e{{x,height(x,z)+1.58f,z}};
        if(scene==1)e.lookAt({.16f,2.14f,-5.4f});
        else if(scene==2)e.lookAt({.3f,4.1f,-18});
        else e.lookAt({-.6f,2.15f,-15});
        return e;
    }
    void build(TerrainCaps* caps=nullptr){
        if(terrain){valley(*this);return;}
        float s=.25f;
        for(int j=-200;j<124;j++)for(int i=-160;i<160;i++){
            float x=i*s,z=j*s;
            if(Layout::inside(V2{x,z}))continue;
            V3 a{x,height(x,z),z},b{x,height(x,z+s),z+s},c{x+s,height(x+s,z+s),z+s},d{x+s,height(x+s,z),z};
            land.quad(a,b,c,d,tint(x,z,(a.y+b.y+c.y+d.y)*.25f),Earth);
        }
        bed.create(*this,style,caps);
        skyline(props,scene);
        if(scene==1){
            sun=unit(V3{-.344f,.85f,.37f});
            millGlen(*this);
            if(!study)riverbend(*this);
        }else if(scene==2){
            sun=unit(V3{.74f,.539f,-.431f});
            tarn(*this);
        }else coast();
        garden(*this);
        stones(*this);
        forest.rebuild();
        indexRocks();
        grassland(*this);
        meadow.flowers.grow(*this);
        forest.debris.groundLitter(*this);
        if(!study){
            survival.seed(*this);
            populateWindfall(*this);
            forest.rebuild();
        }
        updateCover();
    }
    void coast(){
        RNG r{8743};
        V3 p{-7,height(-7,-28)-.12f,-28};
        if(study){
        lighthouse(props,p);
        cottage(props,p+V3{3.05f,-.72f,.41f},.19f,.872f);
        cottage(props,p+V3{5.42f,-1.79f,1.28f},-.24f,.62f,0xce5b2f);
        }
        if(!study){
            if(island==1)seaArch(props);
            else if(island==2)windTree(props,p);
            littoral(*this);
        }
        C chalk=0xe6d5af;
        for(int i=0;i<126;i++){
            float a=r.f()*tau;
            float d=r.range(.79f,1.27f);
            float x=-7+cosf(a)*10*d,z=-28+sinf(a)*6*d;
            float h=height(x,z);
            float s=r.range(.56f,2.55f);
            V3 b={x,h-.6f*s,z};
            props.stone(r,b,V3{s,1.08f*s,.92f*s},shade(chalk,r.range(.72f,1.09f)));
            if(h>.22f&&r.chance(.46))r.skip(2+7*6+9*4);
        }
        for(int i=0;i<15;i++){
            float x=r.range(-15,-9),z=r.range(-31,-26);
            if(height(x,z)>.51f)pine(props,r,V3{x,height(x,z),z},r.range(1.77,4.28),0x366747,0);
        }
        r.seed=109383;
        for(int i=0;i<100;i++){
            float x=r.range(8,19),z=r.range(-14,1);
            float h=height(x,z);
            if(h<-.64f)continue;
            float s=r.range(.39f,2.9f);
            props.stone(r,{x,h-s*.21f,z},V3{s,s*1.81f,.92f*s},shade(chalk,r.range(.73f,1.08f)));
            if(h>1.2f&&r.chance(.58f)){
                V3 root{x,h+s*.83f,z};
                float treeHeight=r.range(2.3f,4.8f);
                bool inReach=z>=-1.7f&&fabsf(x)<=18.f;
                auto& source=inReach?tree(root,treeHeight,treeHeight*.063f,treeHeight*.038f):props;
                pine(source,r,root,treeHeight,0x42754d,0);
            }
        }
        r.seed=932175;
        for(int i=0;i<152;i++){
            float z=r.range(1.8,27),x=r.range(-25,25);
            float off=fabsf(x-path(z));
            if(off<5.7f||height(x,z)<1.f)continue;
            float h=r.range(3.3f,8.5f);
            V3 p{x,height(x,z)-.1f,z};
            int detail=off<9&&z<18?1:0;
            pine(tree(p,h,h*.063f,h*.038f),r,p,h,mixColor(0x24634e,0x8ea33f,r.f()*.74f),detail);
        }
        for(V2 q: {V2{-5.14f,10.04f}, V2{2.42f,11.62f},V2{4.79f,5.21f},
                   V2{-8.54f,4.58f},V2{-3.6f,17.33f},V2{2.7f,16.65f}}){
            auto base=up(q,height(q.x,q.y));
            float h=r.range(5.44f,7.83f);
            pine(tree(base,h,.41f,.254f),r,base,h,0x36774a,2);
        }
    }
};
}
