#pragma once
#include "StoneDamage.hpp"
#include "Stroke.hpp"

namespace sw {

// The flake and the target use the same fracture solver. Work on the
// flake is in the opposite direction to work on the struck surface.
// Keep all results until ownership has been changed successfully.
struct MineralFracture {
    ArtifactRef remnant;
    std::vector<WoodChip> chips;
    int milligrams=0;
    float spent=0;

    void emit(WoodDebris& debris){
        for(auto& item:chips)debris.launch(std::move(item));
        chips.clear();
    }

    bool cut(const ArtifactRef& part,const shaping::Frame& pose,V3 localPoint,
             V3 out,V3 motion,float joules,StoneDriver driver){
        if(!part||joules<=.00001f||part->item!=Item::Stone)return false;
        // In the forging range the bloom flows under the hammer.
        if(part->matter.iron&&part->matter.temperature>=640)return false;
        StoneRock r;
        auto& original=part->original();
        if(!mineral::source(r,original,int(original.v.size()),0,int(part->seed),part->mineralState&&part->mineralState->legacy,part.get())||
            r.original.v.size()!=original.v.size()||r.count()>2000000)return false;
        auto h=part->mineralState?std::make_shared<MineralState>(*part->mineralState):std::make_shared<MineralState>();
        if(!part->mineralState){
            h->original=original;
            h->initialMg=int(part->milligrams());
        }
        r.removed=h->removed;
        for(auto& c:h->cracks)r.wear.push_back({c.atom,c.joules});
        auto local=[&](V3 direction){
            return V3{simd_dot(pose.x,direction),simd_dot(pose.y,direction),simd_dot(pose.z,direction)};
        };
        mineral::Fracture cut(r,localPoint,local(out),local(unit(motion)),driver);
        spent=cut.propagate(joules);
        if(spent<=0)return false;
        auto after=std::make_shared<Artifact>(*part);
        if(!cut.freed.empty()){
            cut.unsupported();
            auto groups=cut.pieces();
            // Calibrate the original source volume to its weighed mass.
            // Re-integrate the lost cells to avoid rounding drift on
            // successive blows, including chips below a milligram.
            int64_t removed=cut.lost;
            for(int id:r.removed)removed+=mineral::nanograms(r,cut.cell(id));
            auto fromSource=[&](int64_t nano){
                return llround(double(nano)*1.e-6*h->initialMg/double(r.originalMilligrams));
            };
            int64_t next=h->initialMg-fromSource(removed);
            int64_t loss=part->milligrams()-next;
            if(next<1000||loss<int64_t(groups.size()))return false;
            r.removed.insert(r.removed.end(),cut.freed.begin(),cut.freed.end());
            std::sort(r.removed.begin(),r.removed.end());
            if(!mineral::rebuild(r))return false;
            int mg=int(loss);
            int64_t nano=cut.lost;
            auto speed=std::min(5.f,sqrtf(.034f*spent/(loss*1.e-6f)));
            for(auto& group:groups){
                auto& chip=chips.emplace_back();
                chip.origin=part->id;
                chip.mineral=true;
                chip.atoms=std::move(group);
                chip.shape=mineral::chip(r,chip.atoms);
                if(chip.shape.v.empty())return false;
                chip.pose=pose;
                int64_t share=0;
                for(int id:chip.atoms)share+=mineral::nanograms(r,cut.cell(id));
                if(share<=0||nano<share)return false;
                int later=int(groups.size()-chips.size());
                chip.milligrams=later?std::clamp(int(llround(double(mg)*share/nano)),1,mg-later):mg;
                chip.matter=partition(after->matter,next+mg,chip.milligrams);
                chip.cellSeed=cells::seed(*part);chip.cellOrigin=part->cellOrigin;
                nano-=share;mg-=chip.milligrams;
                RNG scatter{hash32(uint32_t(part->id)^uint32_t(chip.atoms.front()))};
                V3 d=radial(scatter.f()*tau)+Y*scatter.range(-1,1);
                V3 along=d-out*simd_dot(d,out);
                chip.velocity=unit(out*.84f+along*1.19f)*speed*scatter.range(.46f,.95f);
                chip.omega=cross(out,d)*std::min(105.f,28.f*speed);
            }
            h->removed=std::move(r.removed);
            after->shape=std::move(r.skin);
            after->setMass(next);
            milligrams=int(loss);
        }
        h->cracks.clear();
        for(auto& c:cut.wear)h->cracks.push_back({c.atom,c.work});
        after->mineralState=h;
        remnant=std::move(after);
        return true;
    }
};

struct EdgeContact {
    float normal=0,area=0,pressure=0;
    StoneDriver driver=StoneDriver::Axe;
    bool freeGrip=false;
    EdgeContact(const StoneEdge& blade,const WoodImpact& hit,Item held){
        freeGrip=blade.mode!=Motion::Standard;
        driver=(freeGrip?blade.profile.point>.34f:held==Item::Pick)?StoneDriver::Pick:StoneDriver::Axe;
        normal=hit.energy*sq(saturate(-simd_dot(unit(hit.motion),hit.normal)));
        // Width at first contact grows as facets are knocked off.
        float width=std::clamp(blade.width,.012f,.091f);
        area=driver==StoneDriver::Pick?.000023f+.008f*blade.flat:.000054f+width*(.00075f+blade.flat*.46f);
        if(freeGrip&&blade.profile.area>0)area=blade.profile.area;
        pressure=normal/(area*.0038f);
    }
    // Bind appends the two original triangle ranges, then its lashings.
    // Follow a surface sample into that tree and replace just the struck
    // range as the remnant propagates back up to the hand.
    ArtifactRef chip(const ArtifactRef& a,size_t vertex,const shaping::Frame& pose,
                     const WoodImpact& hit,float budget,MineralFracture& cut)const{
        if(vertex>=a->shape.v.size())return {};
        if(a->item==Item::Stone){
            V3 contact=shaping::xyz(a->shape.v[vertex]);
            if(!cut.cut(a,pose,contact,-hit.normal,-hit.motion,budget,driver))return {};
            return cut.remnant;
        }
        if(a->item!=Item::Assembly||a->parts.size()!=3)return {};
        size_t start=0;
        for(int i=0;i<2;i++){
            auto& part=a->parts[i];
            size_t end=start+part->shape.v.size();
            if(end>a->shape.v.size())return {};
            if(vertex>=end){start=end;continue;}
            auto frame=i?work::rotation(a->angles,a->offset):shaping::Frame{};
            auto worn=chip(part,vertex-start,shaping::combined(pose,frame),hit,budget,cut);
            if(!worn)return {};
            auto changed=std::make_shared<Artifact>(*a);
            changed->parts[i]=worn;
            changed->setMass(stockMilligrams(changed->parts));
            auto& skin=changed->shape;
            skin.v.erase(skin.v.begin()+start,skin.v.end());
            shaping::rigid(skin,worn->shape,frame);
            skin.v.insert(skin.v.end(),a->shape.v.begin()+end,a->shape.v.end());
            return changed;
        }
        return {};
    }
    template<class W>
    int abrade(W& w,const WoodImpact& contact,Item held,float resistance,float available)const{
        auto& inv=w.survival.inv;
        auto before=inv.find(held);
        if(!before||contact.flake<0||normal<=0||resistance<=0)return 0;
        float yield=saturate(1.f-1.45e7f/std::max(1.f,pressure));
        float budget=std::min(available,normal*yield*.044f*saturate(resistance/6.e7f));
        if(budget<=0)return 0;
        if(freeGrip){
            MineralFracture cut;
            auto after=chip(before,contact.flake,contact.toolPose,contact,budget,cut);
            if(!after||!inv.updateTool(before,after))return 0;
            cut.emit(w.forest.debris);
            return cut.milligrams;
        }
        Stock parts=before->parts;
        int count=stockCount(parts,Item::Stone),index=0;
        for(auto& p:parts){
            if(p->item!=Item::Stone||index++!=contact.flake)continue;
            auto mount=workshop::stoneMount(held,before->length,contact.flake,count,*p);
            auto pose=shaping::combined(contact.toolPose,mount);
            V3 local=shaping::inversePoint(mount,contact.toolPoint);
            MineralFracture response;
            if(!response.cut(p,pose,local,-contact.normal,-contact.motion,budget,driver))return 0;
            p=response.remnant;
            auto refit=workshop::handled(held,parts);
            if(!inv.updateTool(before,refit))return 0;
            response.emit(w.forest.debris);
            return response.milligrams;
        }
        return 0;
    }
};
}

