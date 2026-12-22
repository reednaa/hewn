#pragma once
#include "HousingDamage.hpp"
#include "HousingArt.hpp"

namespace sw {

// Damage travels through the actual fitted members. Once released, a post
// or bough enters the same strained timber solver as a felled branch.
struct HouseFailure {
    using Member=houseArt::Member;
    HouseRelease& drops;
    Forest& forest;
    HousePlan& plan;
    const Mesh& solids;
    const std::vector<Member>& members;
    const Member& target;
    const WoodImpact& hit;
    std::string& feedback;
    int released=0;
    bool movedWood=false,roofFell=false,frameFell=false;
    Mesh root;

    const Member& placement(uint64_t id)const{
        return *std::find_if(members.begin(),members.end(),[&](const auto& m){return m.id==id;});
    }
    void timber(Mesh shape,const Member& member,float share,ArtifactRef record={}){
        Downwood body;
        body.id=record?record->id:specimenId(shape.treeId,0x220000u+forest.cuts++);
        body.record=std::move(record);
        body.shape=std::move(shape);
        body.pose=member.pose;
        if(body.wake()){
            if(share>0){
                float incoming=2.f*hit.energy/std::max(1.e-6f,hit.momentum);
                body.motion.receiveStrike(body.pose,hit.point,unit(hit.motion)*(hit.momentum*share),
                                          hit.energy*.22f*share,incoming);
            }
        }else body.resting=true;
        forest.wood.push_back(std::move(body));
        movedWood=true;
        ++released;
    }
    void letGo(const ArtifactRef& a){
        const auto& seat=placement(a->id);
        bool direct=seat.id==target.id;
        if(direct&&!root.v.empty()){
            timber(std::move(root),seat,.23f);
            return;
        }
        if(a->shape.treeId){
            timber(a->shape,seat,direct?.36f:0.f,a);
            return;
        }
        V3 speed{},spin{};
        if(direct){
            float kg=a->milligrams()*1.e-6f;
            float limit=std::min(6.3f,sqrtf(.27f*hit.energy/kg));
            speed=unit(hit.motion)*std::min(limit,.34f*hit.momentum/kg);
            spin=cross(hit.point-seat.pose.origin,speed)/std::max(.005f,.22f*sq(a->length));
            if(simd_length_squared(spin)>sq(46.f))spin=unit(spin)*46.f;
        }
        Mesh wound;
        if(a->item==Item::Cord){
            // The binding is a bent article. Start from its actual wound
            // triangles, including the original colour and cross section.
            const auto& f=seat.pose;
            for(int j=seat.first;j<seat.end;j++){
                const auto& v=solids.v[j];
                V3 n=shaping::normal(v);
                V3 normal{simd_dot(n,f.x),simd_dot(n,f.y),simd_dot(n,f.z)};
                wound.v.emplace_back(shaping::inversePoint(f,shaping::xyz(v)),normal,v.albedo,v.attrs);
            }
        }
        drops.toss(a,seat.pose,speed,spin,std::move(wound));
        ++released;
    }
    // A course weaves into the courses below it, and the two opposing
    // bearing frames carry the roof. Side panels remain independent.
    void peel(int slot,int first){
        auto& stock=plan.stock[slot];
        while(int(stock.size())>first){
            letGo(stock.back());
            stock.pop_back();
        }
    }
    void unseat(int slot,int index){
        auto& stock=plan.stock[slot];
        int ordinal=plan.ordinal(slot,index);
        letGo(stock[index]);
        stock.erase(stock.begin()+index);
        plan.lost[slot]|=1u<<ordinal;
    }
    void releaseFrame(int slot){
        if(slot==5){
            if(!plan.roof)return;
            roofFell=true;
            plan.roof=false;
        }else{
            int side=slot-1;
            if(plan.panels[side]==HousePart::Empty)return;
            if(plan.bearsRoof(side))releaseFrame(5);
            plan.panels[side]=HousePart::Empty;plan.open[side]=false;
            frameFell=true;
        }
        peel(slot,0);
        plan.lost[slot]=0;
    }
    void supportLoss(int slot,int index,Item material){
        auto kind=plan.partAt(slot);
        int base=plan.baseCount(slot);
        if(index>=base){
            peel(slot,base+3*((index-base)/3));
            feedback="Boughs unlashed";
            return;
        }
        if(!slot){
            int ordinal=plan.ordinal(0,index);
            unseat(0,index);
            if(material==Item::Stone){
                // Each corner stone beds one end of two adjoining frames.
                int corner=ordinal-2;
                releaseFrame(1+corner);
                releaseFrame(1+((corner+1)&3));
            }else{
                // A sill runs across one side. The other sill and both
                // end frames still stand on their own stones.
                releaseFrame(ordinal?2:4);
            }
            if(plan.stock[0].empty())for(int i=1;i<=5;i++)releaseFrame(i);
            feedback="Footing dislodged";
        }else if(material==Item::Log){
            releaseFrame(slot);
            feedback="Frame failed";
        }else{
            uint64_t knot=kind==HousePart::Door&&plan.gate(slot-1)?plan.fitted(slot,Item::Cord)->id:0;
            unseat(slot,index);
            if(kind==HousePart::Door){
                bool bars=false;
                for(int i=0;i<3;i++)bars|=bool(plan.fitted(slot,Item::Stick,i));
                if(knot==target.id||!bars){
                    for(int k=plan.baseCount(slot)-1;k>=3;k--)unseat(slot,k);
                    plan.open[slot-1]=false;
                    feedback="Gate came off its hinge";
                }else if(material==Item::Cord){
                    // The loose end of the spars no longer traps the stems.
                    for(int k=plan.baseCount(slot)-1;k>=3;k--)
                        if(plan.stock[slot][k]->item==Item::Fibre)unseat(slot,k);
                    feedback="Gate binding torn loose";
                }
            }
            if(kind==HousePart::Wall&&material==Item::Cord&&
               !plan.fitted(slot,Item::Cord)&&!plan.fitted(slot,Item::Cord,1)){
                releaseFrame(slot);
                feedback="Both rail bindings lost";
            }
            if(kind==HousePart::Roof&&material==Item::Cord&&
               !plan.fitted(5,Item::Cord)&&!plan.fitted(5,Item::Cord,1)&&!plan.fitted(5,Item::Cord,2))
                releaseFrame(5);
            if(feedback.empty())feedback=std::string(itemName(material))+" knocked loose";
        }
        if(roofFell)feedback=frameFell?"Bearing failed   Roof falling":"Roof falling";
    }

    bool foliage(ArtifactRef& article,int face){
        const auto& shape=article->shape;
        auto it=std::find_if(shape.limbs.begin(),shape.limbs.end(),[&](auto& l){
            return l.role==TreeRole::Foliage&&face>=int(l.first)&&face<int(l.first+l.count);
        });
        if(it==shape.limbs.end()||!it->milligrams()||hit.energy<it->milligrams()*.0000038f)return false;
        Downwood body;
        body.pose=target.pose;body.shape=shape;body.id=article->id;
        if(!body.wake())return false;
        body.leaves.torn=int(it-shape.limbs.begin());
        body.leaves.tearImpulse=unit(hit.motion)*(hit.momentum*.01f);
        FoliageContact::Touch contact{body.leaves.torn,body.pose};
        contact.hit.point=hit.point;
        WoodChip leaf;
        FoliageContact::Seam seam;
        if(botany::LeafShear::divide(body.shape,contact.limb,body.leaves,contact,leaf,seam)){
            leaf.velocity=unit(hit.motion)*std::min(3.f,.29f*simd_length(hit.motion));
            leaf.omega=cross(hit.point-body.pose.point(it->a),leaf.velocity)*4.f;
            forest.debris.launch(std::move(leaf));
        }else if(!forest.releaseLeaves(body))return false;
        auto after=std::make_shared<Artifact>(*article);
        after->shape=std::move(body.shape);
        after->setMass(treeparts::milligrams(after->shape));
        article=after;
        feedback="Leaf torn loose";
        return true;
    }
    // A side shoot can be removed without severing the shaft underneath.
    // A plain stick's load-bearing path starts at its first branch and
    // continues through its extensions. Sibling forks have their own path.
    static bool shaft(const Mesh& shape,int limb){
        if(shape.limbs[limb].role==TreeRole::Trunk)return true;
        while(limb>0&&shape.limbs[limb].role==TreeRole::Extension)
            limb=shape.limbs[limb].parent;
        return limb==0;
    }
    bool woodHit(ArtifactRef& article,int slot,int index){
        auto local=hit.local(target.pose);
        local.face=hit.face-target.first;
        int limb=wood::selectedLimb(article->shape,local.face);
        if(limb<0)return foliage(article,local.face);
        auto after=std::make_shared<Artifact>(*article);
        auto& shape=after->shape;
        auto f=target.pose;
        V3 gravity=V3{f.x.y,f.y.y,f.z.y}*(-9.81f);
        // The edge still does work at the point it touches. Only a share
        // of the transverse shock flexes this member. The other fitted
        // members react at their seats. Opposing frames share the roof.
        if(article->item==Item::Log&&shaft(shape,limb)){
            float attached=stockMilligrams(plan.stock[slot])*1.e-6f;
            if(slot>0&&slot<5&&plan.bearsRoof(slot-1))
                attached+=.5f*stockMilligrams(plan.stock[5])*1.e-6f;
            float kg=article->milligrams()*1.e-6f;
            local.momentum*=kg/std::max(kg,attached);
        }
        auto result=wood::fracture(shape,local,gravity,false);
        if(result.limb<0||(!result.separated&&result.removed.empty()))return false;
        bool primary=shaft(shape,limb);
        uint32_t uid=shape.limbs[limb].uid;
        Mesh distal;
        bool free=result.separated&&wood::detach(shape,result,distal);
        if(!free&&result.removed.empty())return false;
        // Do not modify any owner until both the remaining skin and all
        // liberated material have passed the mass and topology checks.
        int remaining=Downwood::weigh(shape);
        if(!treeparts::valid(shape)||remaining<=0||
            (free&&(!treeparts::valid(distal)||Downwood::weigh(distal)<=0))||
            article->milligrams()!=treeparts::milligrams(shape)+treeparts::milligrams(distal)+int64_t(result.grams)*1000)return false;
        forest.eject(result,hit,f,shape.treeId,uid);
        if(free){
            timber(std::move(distal),target,.45f);
            if(primary){
                root=std::move(shape);
                supportLoss(slot,index,article->item);
                return true;
            }
        }
        after->setMass(treeparts::milligrams(shape));
        article=std::move(after);
        feedback=free?"Side branch separated":"Timber cut   "+std::to_string(result.grams)+" g loose";
        return true;
    }
    bool run(){
        auto& group=plan.stock[target.slot];
        auto it=std::find_if(group.begin(),group.end(),[&](const auto& a){return a->id==target.id;});
        if(it==group.end())return false;
        int index=int(it-group.begin());
        auto& a=*it;
        if(a->shape.treeId){
            if(!woodHit(a,target.slot,index))return false;
        }else{
            float incidence=simd_length_squared(hit.normal)>.5f?
                std::abs(simd_dot(unit(hit.motion),hit.normal)):1.f;
            float work=hit.energy*sq(incidence);
            float resistance=a->item==Item::Stone?
                a->milligrams()*1.e-6f*9.81f*(.051f+.86f*a->diameter):
                sq(a->diameter)*(.12f+.88f*a->flex)*(a->item==Item::Cord?2730.f:355.f);
            if(work<resistance)return false;
            supportLoss(target.slot,index,a->item);
        }
        if(movedWood)forest.rebuild();
        return true;
    }
};
}
