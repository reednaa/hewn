#pragma once
#include "Archery.hpp"
#include "Cue.hpp"
#include "EdgeWear.hpp"
#include "SoilImpact.hpp"

namespace sw {

// Loose objects and arrows deliver their measured kinetic energy to a
// contacted face. The object and its target share one energy budget.
// Target-specific solvers determine what, if anything, comes loose.
struct FreeImpact {
    template<class W>
    static float transfer(W& w,WoodImpact hit,float area,bool hard){
        if(!hit.valid()||hit.energy<.002f)return 0;
        float normal=hit.energy*sq(saturate(-simd_dot(unit(hit.motion),hit.normal)));
        if(normal<=.001f)return 0;
        if(hit.surface==Impact::Rock&&hit.material==Stone){
            auto effect=w.strikeStone({hit.face,hit.point,hit.motion,hit.energy,area,
                hard?StoneDriver::Axe:StoneDriver::Timber});
            return effect.work;
        }
        if(hit.surface==Impact::Soil){
            auto n=pressSoil(w.bed,{hit.point,hit.normal,{},normal,hit.momentum},area);
            if(n)w.bed.updateMeshes();
            return n?normal*.45f:0;
        }
        hit.energy=(hard?.27f:.086f)*normal;
        hit.stone=true;
        if(hit.surface==Impact::House){
            if(!w.housing.impact(w,hit))return 0;
            w.updateCover();
        }else if(hit.surface==Impact::Tree){
            if(!w.forest.impact(hit))return 0;
        }else if(hit.surface==Impact::Source){
            auto source=w.survival.contact(hit.source,hit.face);
            if(!source.object)return 0;
            auto obj=source.object;
            if(hit.material==Stone||hit.material==Steel){
                MineralFracture changes;
                if(changes.cut(obj,source.pose,shaping::inversePoint(source.pose,hit.point),
                               hit.normal,hit.motion,hit.energy*.17f,StoneDriver::Axe)){
                    if(!w.survival.replace(source,changes.remnant))return 0;
                    changes.emit(w.forest.debris);
                    obj=changes.remnant;source.object=obj;
                }
            }
            float resistance=obj->milligrams()*1.e-6f*(source.embedded?3.8f:.15f);
            if(hit.energy>resistance&&w.survival.replace(source))
                w.actions.loosen(w,obj,source.pose,hit,(hit.energy-resistance)*.24f);
        }else if(hit.surface==Impact::Basket){
            if(!w.storage.impact(w,hit,[&](auto obj,auto pose,float joules){
                w.actions.loosen(w,obj,pose,hit,joules);
            }))return 0;
        }else return 0;
        return hit.energy;
    }

    template<class W>
    static void arrow(W& w,Shaft& shaft,V3 start,V3 end){
        float kg=shaft.object->milligrams()*1.e-6f;
        V3 d=unit(shaft.velocity);
        float energy=.5f*kg*simd_length_squared(shaft.velocity);
        if(energy<.01f)return;
        // Sweep the same tip against the exact triangle set to recover
        // the normal and the source-local index, including a gate or bough.
        StoneEdge tip;
        tip.samples.push_back({});tip.flakes.push_back(-1);tip.kg=kg;
        StrikePose from{},to{};
        from.frame.origin=start;to.frame.origin=end;
        float dt=simd_distance(start,end)/simd_length(shaft.velocity);
        auto hit=sweepEdge(w,tip,from,to,dt,false);
        if(!hit.valid()||hit.surface!=shaft.impact)return;
        hit.motion=shaft.velocity;hit.momentum=kg*simd_length(shaft.velocity);
        hit.energy=energy;
        const bool rock=hit.material==Stone;
        // A dart can tear thin tissue and continue. Losing the struck
        // surface must not pin the arrow to empty air for the next tick.
        bool sheet=hit.material==Leaf||hit.material==Grass||hit.material==Foliage||
                   hit.material==Petal;
        bool tipped=shaft.object->item==Item::Arrow;
        float area=tipped?.000018f:std::max(.000003f,pi*sq(work::measure(*shaft.object).tip));
        float spent=transfer(w,hit,area,tipped);
        if(sheet&&spent>0&&energy>spent){
            shaft.velocity*=sqrtf((energy-spent)/energy);
            shaft.point+=d*.0006f;
            shaft.impact=Impact::Flight;
            return;
        }
        if(!rock||!tipped||shaft.object->parts.size()!=3)return;
        auto parts=shaft.object->parts;
        auto& point=parts[1];
        auto pose=shaping::along(shaft.point-d*(point->length*.5f),d);
        // A real flake can taper off-centre. Crack its leading vertex.
        V3 local{};
        for(auto& v:point->shape.v)if(v.y>local.y)local=shaping::xyz(v);
        MineralFracture change;
        float work=std::max(0.f,energy-spent)*sq(simd_dot(d,hit.normal))*.025f;
        if(!change.cut(point,pose,local,-hit.normal,-d,work,StoneDriver::Pick))return;
        point=change.remnant;
        shaft.object=workshop::arrow(parts[0],parts[1],parts[2]);
        change.emit(w.forest.debris);
    }
};

// A throw moves the selected record itself. A swept set of its unique
// corners and long edge samples follows the rigid material frame through
// the air, keeping each sample's original material and flake attachment.
struct Thrown {
    ArtifactRef object;
    shaping::Frame pose{};
    V3 velocity{},omega{},center{};
    float age=0;
    int rebounds=0;
    StoneEdge skin;
    std::vector<uint32_t> materials;
    void fit(){
        skin={};materials.clear();
        skin.kg=object->milligrams()*1.e-6f;
        center=shaping::bounds(object->shape).mid();
        std::unordered_set<mineral::Position,mineral::Position::Hash> points;
        size_t first=0;
        std::vector<size_t> ends;
        if(object->item==Item::Axe||object->item==Item::Pick||object->item==Item::Spade){
            for(auto& a:object->parts)if(a->item==Item::Stick)first+=a->shape.v.size();
            size_t last=first;
            for(auto& a:object->parts)if(a->item==Item::Stone){
                last+=a->shape.v.size();
                ends.push_back(last);
            }
        }
        auto& v=object->shape.v;
        for(size_t i=0;i<v.size();i+=3){
            int flake=-1;
            if(!ends.empty()&&i>=first&&i<ends.back())
                flake=int(std::upper_bound(ends.begin(),ends.end(),i)-ends.begin());
            for(int j=0;j<3;j++){
                auto a=shaping::xyz(v[i+j]),b=shaping::xyz(v[i+(j+1)%3]);
                int n=std::max(1,int(ceilf(simd_distance(a,b)/.027f)));
                for(int k=0;k<n;k++){
                    V3 p=blend(a,b,float(k)/n);
                    if(!points.emplace(p).second)continue;
                    skin.samples.push_back(p);skin.flakes.push_back(flake);
                    materials.push_back(v[i+j].attrs&255);
                }
            }
        }
    }
    template<class W>
    static bool launch(W& w,Eye eye,ArtifactRef chosen,std::vector<Thrown>& out){
        if(!chosen||w.survival.inv.hauled()==chosen)return false;
        auto& inv=w.survival.inv;
        if(inv.find(chosen->id)!=chosen)return false;
        Thrown body;
        body.object=chosen;body.fit();
        V3 aim=eye.forward();
        auto hand=eye.p+aim*.32f+eye.right()*.12f-eye.top()*.094f;
        body.pose=shaping::along({},eye.top(),aim);
        body.pose.origin=hand-body.pose.direction(body.center);
        V3 block;
        if(sweepContact(w,eye.p,hand,block)!=Impact::Flight)return false;
        // Refuse to spawn a long or forked object across a solid.
        for(auto p:body.skin.samples){
            auto v=body.pose.point(p);
            if(v.y<w.ground(v.x,v.z)||w.housing.trace(hand,v,block)||
               w.rockIndex.trace(w.props,hand,v,block)||w.forest.index.trace(w.forest.standing,hand,v,block))return false;
        }
        if(!inv.takeId(chosen->id,body.object))return false;
        float kg=body.skin.kg;
        float speed=std::min(14.5f,sqrtf(74.f/(kg+.25f)));
        body.velocity=unit(aim+eye.top()*.073f-eye.right()*.053f)*speed;
        body.omega=eye.right()*std::min(9.f,speed*.49f)+aim*1.22f;
        out.push_back(std::move(body));
        return true;
    }
    template<class W>
    void chip(W& w,const WoodImpact& hit,float budget){
        if(budget<=.0001f)return;
        ArtifactRef flake=object;
        auto mounted=hit.toolPose;
        auto point=hit.toolPoint;
        if(hit.flake>=0){
            auto pieces=workshop::of(object->parts,Item::Stone);
            if(hit.flake>=int(pieces.size()))return;
            flake=pieces[hit.flake];
            float length=object->length;
            if(object->item==Item::Spade){
                length=-.13f;
                for(auto& p:object->parts)if(p->item==Item::Stick)length+=p->length;
            }
            auto frame=workshop::stoneMount(object->item,length,hit.flake,int(pieces.size()),*flake);
            mounted=shaping::combined(mounted,frame);
            point=shaping::inversePoint(frame,point);
        }
        MineralFracture fracture;
        if(!fracture.cut(flake,mounted,point,-hit.normal,-hit.motion,budget,StoneDriver::Axe))return;
        if(hit.flake>=0){
            Stock parts=object->parts;
            for(auto& p:parts)if(p==flake)p=fracture.remnant;
            object=workshop::handled(object->item,parts);
        }else object=fracture.remnant;
        fracture.emit(w.forest.debris);
        fit();
    }
    template<class W>
    bool step(W& w,float dt){
        age+=dt;
        float speed=simd_length(velocity);
        float air=std::clamp(.00016f/std::max(.001f,skin.kg),.0005f,.067f);
        velocity*=1.f/(1+speed*air*dt);
        V3 mid=pose.point(center)+(velocity-Y*(4.905f*dt))*dt;
        velocity.y-=9.81f*dt;
        auto next=pose;
        float angle=dt*simd_length(omega);
        if(angle>1.e-6f){
            V3 axis=unit(omega);
            auto turn=[&](V3 v){return v*cosf(angle)+cross(axis,v)*sinf(angle)+axis*simd_dot(axis,v)*(1-cosf(angle));};
            next.x=unit(turn(pose.x));next.z=unit(cross(next.x,turn(pose.y)));next.y=cross(next.z,next.x);
        }
        next.origin=mid-next.direction(center);
        auto hit=sweepEdge(w,skin,{pose},{next},dt,false);
        if constexpr(requires{w.sweepPlants(skin,pose,next,dt,hit,false);})
            velocity*=w.sweepPlants(skin,pose,next,dt,hit,false);
        if(!hit.valid()){
            pose=next;
            if(age<5.f&&w.bed.contains(mid.xz)&&mid.y>w.ground(mid.x,mid.z)-.08f)return true;
        }else{
            pose=hit.toolPose;
            V3 n=hit.normal;
            float approach=std::max(0.f,-simd_dot(velocity,n));
            auto sample=std::find_if(skin.samples.begin(),skin.samples.end(),[&](auto p){return simd_equal(p,hit.toolPoint);});
            auto mat=sample==skin.samples.end()?0:materials[sample-skin.samples.begin()];
            bool stone=mat==Stone||mat==Steel;
            float normalEnergy=.5f*skin.kg*sq(approach);
            hit.energy=.5f*skin.kg*simd_length_squared(velocity);
            hit.momentum=skin.kg*approach;
            float area=stone?.000045f:std::clamp(sq(object->diameter)*.26f,.00008f,.0019f);
            float spent=FreeImpact::transfer(w,hit,area,stone);
            if(stone&&hit.material==Stone)chip(w,hit,.095f*std::max(0.f,normalEnergy-spent));
            // Rebound is limited by the remaining normal energy.
            V3 tangent=velocity-n*simd_dot(n,velocity);
            float rebound=std::min(approach*.31f,sqrtf(2*std::max(0.f,normalEnergy-spent)/skin.kg));
            velocity=tangent*.63f+n*rebound;
            omega*=.57f;
            pose.origin+=n*.0025f;
            ++rebounds;
            w.actions.sound(stone?Cue::Stone:Cue::Knock);
            if(rebounds<4&&age<5.f&&simd_length_squared(velocity)>.64f)return true;
        }
        if(object->shape.treeId){
            auto& piece=w.forest.wood.emplace_back();
            piece.shape=object->shape;piece.record=object;piece.id=object->id;
            piece.grams=object->grams;piece.pose=pose;
            if(piece.wake()){piece.motion.velocity=velocity;piece.motion.omega=omega;}
            else piece.resting=true;
            w.forest.rebuild();
        }else w.housing.toss(object,pose,velocity,omega);
        return false;
    }
};

struct Airborne {
    std::vector<Thrown> moving;
    template<class W>
    void step(W& w,float dt){
        std::erase_if(moving,[&](Thrown& body){return !body.step(w,dt);});
    }
    void draw(Mesh& out)const{
        for(auto& body:moving)shaping::rigid(out,body.object->shape,body.pose);
    }
    template<class A>
    void archive(A& a,bool reading){
        a.list(moving,4096,[&](Thrown& b){
            a.specimen(b.object);
            a.pose(b.pose);a(b.velocity,b.omega,b.age,b.rebounds);
            if(b.age<0||b.age>5.1f||b.rebounds<0||b.rebounds>4||simd_length(b.velocity)>500||simd_length(b.omega)>10000)
                throw std::runtime_error("Invalid airborne object");
            if(reading)b.fit();
        });
    }
};
}
