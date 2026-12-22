#pragma once
#include "TreeParts.hpp"
#include "Shaping.hpp"
#include "Contact.hpp"
#include "StoneContact.hpp"
#include "Inventory.hpp"
#include "WoodAtoms.hpp"
#include "BranchFailure.hpp"
#include "WoodDebris.hpp"
#include "SoilImpact.hpp"
#include "FoliageContact.hpp"
#include "LeafShear.hpp"
#include <optional>

namespace sw {

struct Tree {
    V3 base;
    float height,radius;
    Mesh shape; // The rooted portion. A cut changes this actual mesh.
    struct Fracture {
        int removed=0;
        V3 direction{},pivot{};
        uint64_t moving=0;
        float radius=0;
        bool felled=false,changed=false;
    } cut;
    FoliageContact leaves;
    float stir=0;
    bool falling()const{return cut.moving!=0;}
    V3 pivot()const{return cut.pivot;}
};

struct Downwood {
    uint64_t id=0;
    Mesh shape;
    shaping::Frame pose;
    int grams=0,hinge=-1;
    TimberDynamics motion;
    wood::Bridge bridge;
    FoliageContact leaves;
    bool resting=false;
    float stir=0;
    // A handled section still owns its exact immutable record. No repeated
    // recentering or rebuilding the grain when it is picked up and set down.
    ArtifactRef record;
    static int weigh(const Mesh& shape){
        return int(treeparts::milligrams(shape)/1000);
    }
    bool moving()const{return !resting||hinge>=0;}
    V3 point(int limb,V3 material)const{
        return motion.branches.frame(pose,limb).point(material);
    }
    V3 velocityAt(int limb,V3 material)const{
        if(resting)return {};
        V3 p=point(limb,material);
        return motion.velocityAt(pose,p)+pose.direction(motion.branches.velocity(limb,local(p)));
    }
    V3 local(V3 p)const{
        auto d=p-pose.origin;
        return {simd_dot(d,pose.x),simd_dot(d,pose.y),simd_dot(d,pose.z)};
    }
    template<class W>
    float clearance(const W& w,const shaping::Frame& frame,bool tipping=false)const{
        if(motion.fitted()&&!tipping)return motion.clearance(w,frame);
        float gap=INFINITY;
        for(auto& v:shape.limbs){
            if(v.role==TreeRole::Foliage||v.role==TreeRole::Root)continue;
            float h=simd_distance(v.a,v.b);
            int n=std::clamp(int(h/.28f),1,44);
            for(int i=0;i<=n;i++){
                if(tipping&&v.parent<0&&i==0)continue;
                float t=i/float(n);
                V3 p=frame.point(blend(v.a,v.b,t));
                float r=blend(v.r0,v.r1,t);
                float y=woodSupport(w,p.x,p.z);
                gap=std::min(gap,p.y-y-.91f*r);
            }
        }
        return std::isfinite(gap)?gap:0.f;
    }
    void submit(Mesh& g)const{leaves.submit(g,shape,pose,&motion.branches);}
    // Sleeping snapshots store geometry and kinematics, not the inertial
    // cache. Restore that cache without changing the archived motion.
    bool prime(){
        if(motion.fitted())return true;
        auto branches=std::move(motion.branches);
        auto v=motion.velocity,omega=motion.omega;
        float quiet=motion.quiet;
        bool ok=motion.fit(shape,grams);
        motion.branches=std::move(branches);
        motion.velocity=v;motion.omega=omega;motion.quiet=quiet;
        return ok;
    }
    bool wake(){
        resting=false;stir=0;
        grams=weigh(shape);
        leaves.fit(shape);
        auto prior=std::move(motion.branches);
        if(!motion.fit(shape,grams))return false;
        motion.branches=std::move(prior);
        return motion.branches.fit(shape);
    }
};

struct Forest {
    struct Span {int first=0,end=0,tree=-1,body=-1;shaping::Extents foliage;};
    struct Hit {
        int body=-1,tree=-1,face=-1;
        V3 location{};
        treeparts::Cut plane{};
    };
    std::vector<Tree> trees;
    std::vector<Downwood> wood;
    std::vector<Span> spans;
    Mesh standing;
    ContactIndex index;
    int revision=0,active=0,bedRevision=0;
    int rootRevision=0,rootVertices=0,rootSpans=0;
    int supportRevision=-1,houseRevision=-1;
    uint32_t cuts=0;
    WoodDebris debris;
    RNG chips{187043};
    struct Damage {
        V3 p{};
        float energy=0;
        int removed=0,grams=0,failed=0,links=0;
        int tree=-1,body=-1;
        bool released=false;
    } last;
    struct Landing {
        int stoneAtoms=0,rockImpacts=0;
        int branchBreaks=0,branchBonds=0;
        float peakStrain=0,peakBend=0;
        V3 breakPoint{};
        Units displaced=0;
        float peakStone=0,peakEarth=0;
        V3 point{};
    } landing;
    std::string feedback;
    // Only a standing tree has a fixed material frame throughout an axe
    // swing. Work on an isolated mesh during the backswing and publish
    // nothing until the ordinary swept contact independently agrees.
    struct Windup {
        enum Pass {Sweep,Resolve,Skin,Separate,Fit,Ready} pass=Sweep;
        WoodImpact hit;
        Mesh source;
        wood::FractureWork work;
        Downwood loose;
        bool detached=false;
        bool matches(const WoodImpact& q)const{
            if(hit.tree!=q.tree||hit.face!=q.face||hit.stone!=q.stone||
               hit.energy!=q.energy||hit.momentum!=q.momentum||hit.span!=q.span||
               hit.thickness!=q.thickness||hit.contacts.size()!=q.contacts.size()||
               !simd_equal(hit.point,q.point)||!simd_equal(hit.motion,q.motion)||
               !simd_equal(hit.blade,q.blade)||!simd_equal(hit.edge,q.edge)||
               !simd_equal(hit.normal,q.normal))return false;
            for(size_t i=0;i<q.contacts.size();i++)
                if(!simd_equal(hit.contacts[i],q.contacts[i]))return false;
            return true;
        }
        void advance(){
            switch(pass){
                case Sweep:work.sweep(source,hit);pass=Resolve;break;
                case Resolve:work.resolve(source,hit,-9.81f*Y,true);pass=Skin;break;
                case Skin:work.skin(source,hit);pass=work.result.separated?Separate:Ready;break;
                case Separate:
                    detached=wood::detach(source,work.result,loose.shape);
                    pass=detached?Fit:Ready;
                    break;
                case Fit:loose.wake();pass=Ready;break;
                case Ready:break;
            }
        }
    };
    std::optional<Windup> windup;
    void prepare(const WoodImpact& contact){
        if(contact.surface!=Impact::Tree||size_t(contact.tree)>=trees.size()||
           !contact.valid()||trees[contact.tree].falling()){
            windup.reset();return;
        }
        auto hit=contact.local({});
        if(!windup||!windup->matches(hit)){
            auto& pending=windup.emplace();
            pending.hit=std::move(hit);
            pending.source=trees[contact.tree].shape;
        }
        windup->advance();
    }
    void rebuild(bool roots=false){
        auto bound=[&]{
            auto& s=spans.back();
            for(int k=s.first;k<s.end;k++)if((standing.v[k].attrs&255)==Leaf)
                s.foliage.add(shaping::xyz(standing.v[k]));
        };
        roots=roots||rootRevision==0||rootSpans!=int(trees.size());
        if(roots){
            windup.reset();
            standing.v.clear();spans.clear();
            for(int i=0;i<int(trees.size());i++){
                auto& m=trees[i].shape;
                int first=int(standing.v.size());
                standing.v.insert(standing.v.end(),m.v.begin(),m.v.end());
                spans.push_back({first,int(standing.v.size()),i,-1});bound();
            }
            ++rootRevision;
            rootVertices=int(standing.v.size());
            rootSpans=int(trees.size());
        }else{
            standing.v.erase(standing.v.begin()+rootVertices,standing.v.end());
            spans.resize(rootSpans);
        }
        active=0;
        for(int i=0;i<int(wood.size());i++){
            auto& body=wood[i];
            if(body.moving()){++active;continue;}
            int first=int(standing.v.size());
            body.submit(standing);
            spans.push_back({first,int(standing.v.size()),-1,i});bound();
        }
        index.build(standing,roots?0:rootVertices);
        ++revision;
    }
    Hit sight(Eye eye)const{
        int face=-1;
        Hit hit;
        if(!index.trace(standing,eye.p,eye.p+eye.forward()*2.93f,hit.location,&face))return {};
        for(auto& r:spans)if(face>=r.first&&face<r.end){
            hit.tree=r.tree;hit.body=r.body;hit.face=face-r.first;
            if(r.body>=0){
                auto& b=wood[r.body];
                auto frame=b.motion.branches.frame(b.pose,wood::selectedLimb(b.shape,hit.face));
                hit.plane=treeparts::locate(b.shape,BranchStrain::local(frame,hit.location-frame.origin),hit.face);
            }
            return hit;
        }
        return {};
    }
    int target(Eye eye)const{return target(eye,sight(eye));}
    int target(Eye eye,const Hit& hit)const{
        int k=hit.tree;
        if(k<0||trees[k].falling())return -1;
        const auto& t=trees[k];
        if(t.cut.felled||simd_distance_squared(t.base.xz,eye.p.xz)>sq(2.8f))return -1;
        return k;
    }
    template<class Rect>bool intersects(const Rect& area)const{
        for(auto& p:wood)if(p.resting)for(auto& l:p.shape.limbs){
            if(l.role==TreeRole::Foliage)continue;
            int n=std::max(1,int(simd_distance(l.a,l.b)/.23f));
            for(int i=0;i<=n;i++){
                float s=i/float(n);
                if(area.touches(p.pose.point(blend(l.a,l.b,s)).xz,blend(l.r0,l.r1,s)))return true;
            }
        }
        return false;
    }
    V2 constrain(V2 at,float height)const{
        for(auto& body:wood)if(body.resting)for(auto& limb:body.shape.limbs){
            if(limb.role==TreeRole::Foliage||limb.r0<.038f)continue;
            V3 a=body.pose.point(limb.a),b=body.pose.point(limb.b);
            V2 side=b.xz-a.xz;
            float s=saturate(simd_dot(side,at-a.xz)/std::max(.00001f,simd_length_squared(side)));
            V3 p=blend(a,b,s);
            float r=blend(limb.r0,limb.r1,s);
            if(p.y+r<height+.32f||p.y-r>height+1.61f)continue;
            V2 d=at-p.xz;
            if(simd_length_squared(d)<sq(.194f+r)&&simd_length_squared(d)>1.e-8f)
                at=p.xz+simd_normalize(d)*(.194f+r);
        }
        return at;
    }
    void eject(wood::Result& result,const WoodImpact& impact,const shaping::Frame& pose,uint64_t origin,uint32_t uid){
        int remaining=result.grams*1000;
        double volume=0;
        std::vector<float> sizes;
        for(auto& chunk:result.fragments){
            float v=kerf::volume(chunk);
            sizes.push_back(v);volume+=v;
        }
        if(!remaining||sizes.empty())return;
        // Give each atom cluster its own share of the impact energy.
        // Avoid allocating energy per fragment (which would multiply it).
        float budget=result.energy*(impact.stone?.035f:.021f);
        for(size_t i=0;i<result.fragments.size();i++){
            int follow=int(sizes.size()-i-1);
            int mg=follow==0?remaining:std::clamp(int(lround(sizes[i]*remaining/std::max(1.e-14,volume))),1,remaining-follow);
            remaining-=mg;volume-=sizes[i];
            WoodChip fragment;
            fragment.origin=origin;fragment.uid=uid;
            fragment.pose=pose;
            fragment.atoms=std::move(result.addresses[i]);
            fragment.milligrams=mg;
            fragment.crushed=impact.stone;
            fragment.shape=std::move(result.fragments[i]);
            V3 center=pose.point(kerf::center(fragment.shape));
            float size=cbrtf(std::max(.00000001f,sizes[i]));
            // The exit direction follows the actual surface normal and
            // the side of the wedge that released this portion. Thin
            // slivers carry more speed per gram than large knots.
            auto normal=simd_length_squared(impact.normal)>.5f?impact.normal:-unit(impact.motion);
            auto outward=center-impact.point;
            auto transverse=outward-normal*simd_dot(outward,normal);
            auto scatter=radial(chips.f()*tau)+Y*chips.range(-.84f,.84f);
            V3 out=unit(transverse+scatter*.014f);
            V3 release=impact.stone?unit(normal*.78f+out*.81f):
                unit(normal*.94f+out*.73f+Y*chips.range(.04f,.62f));
            float limit=sqrtf(2*budget/std::max(.001f,result.grams*.001f));
            float speed=std::min(5.4f,limit)*chips.range(.37f,.92f)*std::clamp(.022f/size,.36f,1.f);
            fragment.velocity=release*speed;
            fragment.omega=unit(cross(normal,scatter)+out*.27f)*std::min(69.f,.41f*speed/size);
            debris.launch(std::move(fragment));
        }
    }
    bool impact(const WoodImpact& contact){
        last={};last.tree=contact.tree;last.body=contact.body;
        if(!contact.valid())return false;
        bool rooted=contact.tree>=0;
        if(rooted?contact.tree>=int(trees.size()):contact.body<0||contact.body>=int(wood.size()))return false;
        Tree* tree=rooted?&trees[contact.tree]:nullptr;
        Downwood* body=rooted?nullptr:&wood[contact.body];
        if((tree&&tree->falling())||(body&&!body->resting))return false;
        Mesh& source=rooted?tree->shape:body->shape;
        int selected=wood::selectedLimb(source,contact.face);
        auto pose=rooted?shaping::Frame{}:body->motion.branches.frame(body->pose,selected);
        auto hit=contact.local(pose);
        V3 gravity=V3{pose.x.y,pose.y.y,pose.z.y}*(-9.81f);
        if(selected<0)return false;
        uint32_t uid=source.limbs[selected].uid;
        bool trunk=source.limbs[selected].role==TreeRole::Trunk;
        bool prepared=rooted&&windup&&windup->pass==Windup::Ready&&windup->matches(hit);
        auto result=prepared?std::move(windup->work.result):wood::fracture(source,hit,gravity,rooted);
        if(prepared)source=std::move(windup->source);
        if(result.limb<0||(!result.separated&&result.removed.empty())){
            if(prepared)windup.reset();
            return false;
        }
        auto origin=source.treeId;
        last.p=contact.point;last.energy=result.energy;
        last.removed=int(result.removed.size());last.grams=result.grams;
        last.failed=result.failed;last.links=int(result.hinge.fibres.size());
        eject(result,contact,pose,origin,uid);
        if(body){
            body->record.reset();body->grams=Downwood::weigh(source);
            if(!body->leaves.points.empty())body->leaves.fit(source);
        }else{
            tree->cut.changed=true;
            tree->cut.removed+=last.removed;
            tree->cut.direction=unit(contact.motion);
        }
        feedback="Cut   "+std::to_string(result.grams)+" g of wood";
        if(result.separated){
            auto& s=result.hinge;
            Downwood loose=prepared?std::move(windup->loose):Downwood{};
            loose.pose=pose;
            V3 impulse=unit(contact.motion)*contact.momentum;
            if(prepared?windup->detached:wood::detach(source,result,loose.shape)){
                loose.id=specimenId(origin,0x220000u+cuts++);
                // Each surviving shoot carries its prior bend and velocity
                // onto the separated limb, matched by source and shoot uid.
                if(body){
                    loose.leaves=body->leaves;
                    loose.motion.branches=body->motion.branches;
                }else if(tree->stir>0){
                    loose.leaves=tree->leaves;
                    tree->leaves.fit(source);
                    if(tree->leaves.points.empty())tree->stir=0;
                }
                if(!prepared)loose.wake();
                else if(!loose.leaves.points.empty())loose.leaves.fit(loose.shape);
                loose.motion.boundedImpulse(pose,contact.point,impulse*.45f,contact.energy*.09f);
                if(rooted&&trunk&&!tree->cut.felled){
                    auto& cut=tree->cut;
                    cut.pivot=s.p;
                    cut.radius=s.radius;
                    cut.moving=loose.id;
                    loose.hinge=contact.tree;
                    if(!s.fibres.empty())for(const auto& g:source.grids)if(g.uid==uid){
                        loose.bridge.setup(s,g,pose,loose.motion,impulse);
                        break;
                    }
                    feedback="Wood tearing   Stand clear";
                }else if(!rooted){
                    body->id=specimenId(origin,0x220000u+cuts++);
                    body->wake();
                    body->motion.boundedImpulse(body->pose,contact.point,impulse*.16f,contact.energy*.04f);
                    feedback="Timber separated";
                }else feedback="Branch detached";
                wood.push_back(std::move(loose));
                last.released=true;
            }
        }
        if(!rooted&&!last.released&&body->wake()){
            // Even when fibres survive, a loose piece can roll or recoil.
            body->motion.boundedImpulse(body->pose,contact.point,unit(contact.motion)*contact.momentum*.37f,contact.energy*.07f);
        }
        rebuild(rooted);
        return true;
    }
    bool pick(int body,Inventory& inv,shaping::Frame* attachment=nullptr){
        if(body<0||body>=int(wood.size())||!wood[body].resting)return false;
        auto& p=wood[body];
        bool handled=bool(p.record);
        if(attachment)*attachment=p.pose;
        if(!p.record){
            auto record=treeparts::toArtifact(p.shape,p.id);
            if(!record){feedback="Leave the branch here";return false;}
            if(record->grams!=p.grams){feedback="Invalid timber weight";return false;}
            if(attachment){
                auto local=treeparts::frame(p.shape);
                *attachment={p.pose.point(local.center),p.pose.direction(local.x),
                    p.pose.direction(local.y),p.pose.direction(local.z)};
            }
            p.record=record;
        }
        auto object=p.record;
        bool haul=object->item==Item::Log&&(object->length>1.4f||object->grams>7000);
        if(!(haul?inv.haul(object):inv.put(object))){
            if(!handled)p.record.reset();
            feedback=haul?"Release the timber first":"Make room for this branch";return false;
        }
        feedback=haul?"Dragging timber   X to release":"Picked up a cut branch";
        wood.erase(wood.begin()+body);
        rebuild();
        return true;
    }
    // After a fracture the material points retain their instantaneous
    // velocity. Refit the inertia around each new mass centre. The rock
    // impulse was applied by the contact solver and must not be applied twice.
    static void inherit(Downwood& p,V3 origin,V3 translation,V3 rotation){
        p.record.reset();
        p.wake();
        p.motion.velocity=translation+cross(rotation,p.motion.center(p.pose)-origin);
        p.motion.omega=rotation;
    }
    // A split liberates the moving material frame on the far side of the
    // failed section. Transfer its bend velocity and the surviving shoots.
    // The old body already received the contact impulse. Preserve total
    // linear and angular momentum across the split without a second blow.
    bool divide(Downwood& p,const wood::Result& result,std::vector<Downwood>& freed){
        auto& m=p.motion;
        auto& modes=m.branches;
        int limb=result.limb;
        V3 origin=m.center(p.pose),velocity=m.velocity,omega=m.omega;
        V3 spin=m.inertia(p.pose,omega);
        auto branchFrame=modes.frame(p.pose,limb);
        V3 rolling=p.pose.direction(modes.axisRate(limb));
        Downwood branch;
        if(!wood::detach(p.shape,result,branch.shape))return false;
        branch.id=specimenId(p.shape.treeId,0x220000u+cuts++);
        branch.pose=branchFrame;
        branch.leaves=p.leaves;
        branch.motion.branches=modes;
        inherit(branch,origin,velocity,omega);
        auto& d=branch.motion;
        V3 end=d.center(branch.pose);
        V3 flex=p.pose.direction(modes.velocity(limb,p.local(end)));
        d.velocity+=flex;
        d.omega+=rolling;
        inherit(p,origin,velocity,omega);
        // A crushing impact may also have liberated separate chips. Their
        // momentum has its own ejection path.
        if(result.grams==0&&m.fitted()&&d.fitted()){
            V3 base=m.center(p.pose);
            float total=m.mass+d.mass;
            V3 center=base+(end-base)*(d.mass/total);
            V3 u=base-center,v=end-center;
            V3 remaining=spin+cross(origin-center,velocity*total)
                -m.inertia(p.pose,m.omega)-d.inertia(branch.pose,d.omega)
                -cross(u,m.velocity*m.mass)-cross(v,d.velocity*d.mass);
            auto column=[&](V3 axis){
                return m.inertia(p.pose,axis)+d.inertia(branch.pose,axis)
                    +cross(u,cross(axis,u))*m.mass+cross(v,cross(axis,v))*d.mass;
            };
            V3 x=column(X),y=column(Y),z=column(Z);
            float determinant=simd_dot(x,cross(y,z));
            if(determinant>0){
                V3 correction=V3{simd_dot(cross(y,z),remaining),simd_dot(cross(z,x),remaining),
                                 simd_dot(cross(x,y),remaining)}/determinant;
                V3 drift=velocity-(m.velocity*m.mass+d.velocity*d.mass)/total;
                m.velocity+=drift+cross(correction,u);m.omega+=correction;
                d.velocity+=drift+cross(correction,v);d.omega+=correction;
            }
        }
        freed.push_back(std::move(branch));
        return true;
    }
    template<class W>
    bool bend(W& world,Downwood& p,std::vector<Downwood>& freed){
        auto yielded=wood::bending::solve(p.shape,p.motion.branches,landing.peakStrain,landing.peakBend);
        auto& cut=yielded.cut;
        if(!cut.failed)return false;
        p.record.reset();
        if(cut.separated){
            V3 point=p.point(cut.limb,cut.hinge.p);
            if(!divide(p,cut,freed)){
                yielded.rollback(p.shape);
                return false;
            }
            ++landing.branchBreaks;
            landing.breakPoint=point;
            if constexpr(requires{world.branchBreak(p,point);})world.branchBreak(p,point);
        }
        landing.branchBonds+=cut.failed;
        return true;
    }
    bool strikeStone(Downwood& p,const TimberStrike& stone,std::vector<Downwood>& freed){
        if(stone.limb<0||stone.limb>=int(p.shape.limbs.size())||stone.joules<=0)return false;
        ++landing.rockImpacts;
        if(stone.joules>landing.peakStone){
            landing.peakStone=stone.joules;landing.point=stone.point;
        }
        // Work at the contact includes rebound, vibration, flexion of the
        // whole crown and friction. Only the crushing part opens the bark.
        auto& l=p.shape.limbs[stone.limb];
        float available=stone.joules*.087f;
        if(available<.025f||l.role==TreeRole::Foliage)return false;
        auto origin=p.shape.treeId;
        auto uid=l.uid;
        WoodImpact contact;
        contact.stone=true;
        contact.point=stone.point;
        contact.normal=stone.normal;
        contact.face=int(l.first);
        contact.energy=available;
        contact.momentum=stone.impulse;
        contact.motion=stone.normal;
        auto fibre=p.motion.branches.frame(p.pose,stone.limb);
        auto hit=contact.local(fibre);
        hit.point=stone.local;hit.contacts={stone.local};
        auto force=-V3{fibre.x.y,fibre.y.y,fibre.z.y}*9.81f;
        auto result=wood::fracture(p.shape,hit,force,false);
        if(result.removed.empty()&&!result.separated)return false;
        landing.stoneAtoms+=int(result.removed.size());
        V3 com=p.motion.center(p.pose),velocity=p.motion.velocity,omega=p.motion.omega;
        eject(result,contact,fibre,origin,uid);
        if(result.separated&&divide(p,result,freed))return true;
        inherit(p,com,velocity,omega);
        return true;
    }
    // One leaf can leave its parent only once. Material indices and the
    // current bend are transferred before rebasing the remaining limbs.
    static WoodChip takeLeaf(Mesh& m,const FoliageContact& leaves,int k,shaping::Frame pose){
        WoodChip leaf;
        if(k<=0||k>=int(m.limbs.size()))return leaf;
        auto l=m.limbs[k];
        if(l.role!=TreeRole::Foliage||!l.milligrams())return leaf;
        leaf.shape=leaves.portion(m,k);
        if(leaf.shape.v.empty())return leaf;
        leaf.pose=pose;
        leaf.foliage=true;
        leaf.origin=m.treeId;
        leaf.uid=l.uid;
        leaf.milligrams=int(l.milligrams());
        if((m.v[l.first].albedo>>24)!=0)
            botany::LeafShear::identify(leaf,0,botany::LeafShear::end(l));
        else for(uint32_t i=0;i<l.count;i+=3)leaf.atoms.push_back(int(i/3));
        for(auto& v:leaf.shape.v)v.attrs&=~0xff00u;
        m.v.erase(m.v.begin()+l.first,m.v.begin()+l.first+l.count);
        m.limbs.erase(m.limbs.begin()+k);
        for(size_t i=k;i<m.limbs.size();i++){
            auto& next=m.limbs[i];
            next.first-=l.count;
            if(next.parent>k)--next.parent;
        }
        return leaf;
    }
    // Solid contacts were resolved against the geometry before the soft
    // sweep. Keep their face references aligned with the surviving wood.
    void brush(PlantSweep& sweep,float clock,WoodImpact* hard=nullptr){
        if(sweep.path.empty())return;
        bool changed=false,roots=false;
        const BranchStrain fixed;
        auto contact=[&](Tree* tree,Downwood* body,bool same){
            Mesh& m=tree?tree->shape:body->shape;
            auto& leaves=tree?tree->leaves:body->leaves;
            const auto& branches=tree?fixed:body->motion.branches;
            auto pose=tree?shaping::Frame{}:body->pose;
            auto hits=leaves.probe(m,pose,branches,sweep,clock);
            if(hits.empty())return;
            leaves.open(m,pose,branches,clock);
            bool broken=false;
            for(auto& h:hits){
                if(body&&body->moving())h.hit.velocity-=body->motion.branchVelocity(pose,h.limb,h.hit.point);
                leaves.respond(m,sweep,h);
                broken|=h.tear;
            }
            if(tree)tree->stir=.88f;
            else if(!body->moving())body->stir=.88f;
            if(!broken)return;
            std::vector<FoliageContact::Seam> cuts;
            for(auto it=hits.rbegin();it!=hits.rend();++it)if(it->tear){
                auto& h=*it;
                auto l=m.limbs[h.limb];
                int old=int(m.v.size());
                WoodChip leaf;
                FoliageContact::Seam seam;
                if(sweep.sharp&&botany::LeafShear::divide(m,h.limb,leaves,h,leaf,seam))
                    cuts.push_back(std::move(seam));
                else leaf=takeLeaf(m,leaves,h.limb,h.pose);
                if(!leaf.foliage)continue;
                if(same&&hard->face>=int(l.first+l.count))hard->face+=int(m.v.size())-old;
                leaf.velocity=h.flight;
                leaf.omega=h.spin;
                if(body&&body->moving()){
                    leaf.velocity+=body->motion.branchVelocity(pose,h.limb,h.hit.point);
                    leaf.omega+=body->motion.omega;
                }
                debris.launch(std::move(leaf));
            }
            if(tree){
                tree->cut.changed=true;
                roots=changed=true;
                leaves.fit(m);
                if(leaves.points.empty())tree->stir=0;
            }else if(!body->moving()){
                float quiet=body->motion.quiet;
                body->record.reset();
                body->wake();
                body->motion.quiet=quiet;
                body->resting=true;
                body->stir=body->leaves.points.empty()?0:.88f;
                changed=true;
            }else{
                auto& motion=body->motion;
                inherit(*body,motion.center(pose),motion.velocity,motion.omega);
            }
            for(auto& seam:cuts)leaves.restore(seam);
        };
        for(const auto& s:spans){
            if(!sweep.near(s.foliage.lo-.22f,s.foliage.hi+.22f))continue;
            bool same=hard&&hard->valid()&&hard->surface==Impact::Tree&&hard->tree==s.tree&&hard->body==s.body;
            if(s.tree>=0)contact(&trees[s.tree],nullptr,same);
            else contact(nullptr,&wood[s.body],same);
        }
        if(active)for(auto& p:wood)if(p.moving()&&!p.leaves.points.empty())contact(nullptr,&p,false);
        if(changed)rebuild(roots);
    }
    bool stirring(const Span& s)const{
        return (s.tree>=0?trees[s.tree].stir:wood[s.body].stir)>0;
    }
    bool releaseLeaves(Downwood& p){
        int k=p.leaves.torn;
        auto& m=p.shape;
        if(k<=0||k>=int(m.limbs.size()))return false;
        auto& motion=p.motion;
        auto spray=takeLeaf(m,p.leaves,k,motion.branches.frame(p.pose,k));
        if(!spray.foliage)return false;
        V3 origin=motion.center(p.pose),velocity=motion.velocity,omega=motion.omega;
        V3 center=spray.pose.point(shaping::bounds(spray.shape).mid());
        spray.velocity=motion.branchVelocity(p.pose,k,center);
        V3 impulse=p.leaves.tearImpulse;
        float perMass=1.e6f/spray.milligrams;
        float delta=simd_length(impulse)*perMass;
        if(delta>0)spray.velocity+=impulse*perMass*std::min(1.f,simd_length(spray.velocity)/delta);
        spray.omega=omega+p.pose.direction(motion.branches.axisRate(k));
        debris.launch(std::move(spray));
        inherit(p,origin,velocity,omega);
        return true;
    }
    // A swept bound for each moving segment rejects the distant forest.
    // The narrow phase follows the actual deformed axes on every substep.
    // Its contacts hold references into wood only until this body has stepped.
    std::vector<TimberNeighbor> partners(const Downwood& body,float dt){
        using Axis=TimberNeighbor::Axis;
        struct Span {Axis local,world;V3 lo,hi;float margin;};
        std::vector<Span> moving;
        std::vector<TimberNeighbor> result;
        shaping::Extents box;
        auto rod=[](const TreeLimb& l,int k){return Axis{l.a,l.b,l.r0,l.r1,k};};
        auto solid=[](const TreeLimb& l){
            return l.role!=TreeRole::Foliage&&l.role!=TreeRole::Root&&
                   std::max(l.r0,l.r1)>0&&simd_distance_squared(l.a,l.b)>1.e-11f;
        };
        moving.reserve(body.shape.limbs.size());
        for(int i=0;i<int(body.shape.limbs.size());i++){
            auto& l=body.shape.limbs[i];
            if(!solid(l))continue;
            auto a=rod(l,i),b=a.world(body.motion.branches.frame(body.pose,i));
            float speed=simd_length(body.motion.velocity)+simd_length(body.motion.omega)*
                std::max(simd_distance(b.a,body.motion.center(body.pose)),simd_distance(b.b,body.motion.center(body.pose)));
            float margin=std::max(l.r0,l.r1)+.004f+dt*(speed+10*dt);
            V3 lo=simd_min(b.a,b.b)-margin,hi=simd_max(b.a,b.b)+margin;
            box.add(lo);box.add(hi);
            moving.push_back({a,b,lo,hi,margin});
        }
        if(moving.empty())return result;
        auto near=[&](const Mesh& shape,Downwood* other){
            bool common=shape.treeId&&shape.treeId==body.shape.treeId;
            for(int j=0;j<int(shape.limbs.size());j++){
                auto& l=shape.limbs[j];
                if(!solid(l)||(!other&&l.role!=TreeRole::Trunk))continue;
                auto b=rod(l,j);
                if(other)b=b.world(other->motion.branches.frame(other->pose,j));
                float r=std::max(l.r0,l.r1);
                V3 lo=simd_min(b.a,b.b)-r,hi=simd_max(b.a,b.b)+r;
                if(simd_any(lo>box.hi)||simd_any(hi<box.lo))continue;
                for(auto& a:moving){
                    if(simd_any(lo>a.hi)||simd_any(hi<a.lo))continue;
                    V2 uv=TimberNeighbor::closest(a.world,b);
                    float d=simd_distance_squared(a.world.at(uv.x),b.at(uv.y));
                    if(d>sq(a.margin+r))continue;
                    // Forks overlap at birth. A newly severed joint is
                    // not an impact between two nested cylinders.
                    if(common&&simd_distance_squared(a.local.at(uv.x),blend(l.a,l.b,uv.y))<
                            sq(a.local.radius(uv.x)+b.radius(uv.y)+.001f))continue;
                    if(other&&!other->prime())continue;
                    result.push_back({a.local,b,other?&other->motion:nullptr,
                            other?other->pose:shaping::Frame{},!other||other->resting,
                            other?int(other-wood.data()):-1});
                }
            }
        };
        for(auto& other:wood)if(&other!=&body)near(other.shape,&other);
        for(auto& tree:trees){
            if(tree.shape.treeId==body.shape.treeId)continue;
            float range=tree.radius+tree.height*.25f+.1f;
            if(simd_any(tree.base.xz>box.hi.xz+range)||simd_any(tree.base.xz<box.lo.xz-range))continue;
            near(tree.shape,nullptr);
        }
        return result;
    }
    template<class W>void tick(W& w,float dt){
        debris.tick(w,dt);
        float wind=0;
        if constexpr(requires{w.meadow.clock;})wind=w.meadow.clock;
        for(auto& t:trees)if(t.stir>0){
            TimberDynamics fixed;
            t.leaves.step(w,t.shape,{},fixed,dt,false,wind);
            t.stir=std::max(0.f,t.stir-dt);
            if(!t.stir)t.leaves={};
        }
        if(wood.empty())return;
        bool changed=false;
        for(auto& p:wood)if(p.stir>0&&p.resting){
            p.stir=std::max(0.f,p.stir-dt);
            p.leaves.step(w,p.shape,p.pose,p.motion,dt,!p.stir,wind);
            if(!p.stir)changed=true;
        }
        int house=0;
        if constexpr(requires{w.housing.revision;})house=w.housing.revision;
        bool earthMoved=bedRevision!=w.bed.revision;
        if(earthMoved||supportRevision!=revision||houseRevision!=house){
            bedRevision=w.bed.revision;
            supportRevision=revision;
            houseRevision=house;
            // Recheck a sleeping pile after its supporting timber is
            // picked up, its roof collapses, or the soil is dug away.
            std::vector<uint8_t> held(wood.size());
            std::vector<std::pair<int,int>> supports;
            std::vector<int> restingOn;
            for(int i=0;i<int(wood.size());++i){
                auto& p=wood[i];
                if(!p.resting)continue;
                bool solved=p.motion.quiet>0;
                if((!earthMoved&&!solved)||(solved&&!p.prime())){held[i]=1;continue;}
                float gap=p.clearance(w,p.pose);
                if(gap>.023f&&solved){
                    restingOn.clear();
                    held[i]=p.motion.supported(w,p.pose,partners(p,0),restingOn);
                    for(int j:restingOn)supports.emplace_back(i,j);
                }else held[i]=gap<=.023f&&(!solved||!earthMoved||gap>=-.002f);
            }
            // Every sleeping component needs a path back to a fixed
            // support. A pair in midair cannot hold one another up.
            bool update=true;
            while(update){
                update=false;
                for(auto [i,j]:supports)if(!held[i]&&held[j]){held[i]=1;update=true;}
            }
            for(size_t i=0;i<wood.size();++i)if(!held[i]&&wood[i].resting){
                wood[i].wake();changed=true;
            }
        }
        if(!active&&!changed)return;
        std::vector<Downwood> freed;
        bool earth=false;
        for(auto& p:wood)if(!p.resting){
            if(!p.motion.fitted()&&!p.wake())continue;
            TimberStump stump;
            Tree* tree=p.hinge>=0?&trees[p.hinge]:nullptr;
            auto& bridge=p.bridge;
            if(tree){
                stump={tree->base,tree->cut.pivot,tree->cut.radius};
                for(auto& grid:tree->shape.grids)if(grid.uid==p.shape.limbs.front().uid){
                    stump.wood=&grid;
                    break;
                }
            }
            bool settled=false;
            auto neighbors=partners(p,dt);
            if(tree&&!bridge.ties.empty()){
                auto tether=bridge.tether(dt,p.motion.about(p.pose,bridge.anchor,bridge.axis));
                p.motion.step(w,p.pose,dt,&tether,nullptr,neighbors);
                bridge.advance(p.motion.angleChange);
                if(p.motion.impactImpulse>0){
                    float strength=0;
                    for(const auto& tie:bridge.ties)strength+=tie.force;
                    if(simd_length(p.motion.reaction)>strength)bridge.ties.clear();
                }
            }else settled=p.motion.step(w,p.pose,dt,nullptr,tree?&stump:nullptr,neighbors);
            if constexpr(requires{w.timberHouse(p.motion.houseHit,p.motion.houseFace);})
                if(p.motion.houseFace>=0)w.timberHouse(p.motion.houseHit,p.motion.houseFace);
            auto soil=p.motion.soilHit;
            auto stone=p.motion.stoneHit;
            if constexpr(requires{w.timberContact(p,stone,true);}){
                for(auto& contact:p.motion.strikes)w.timberContact(p,contact.hit,contact.stone);
            }
            if(soil.joules>0){
                landing.peakEarth=std::max(landing.peakEarth,soil.joules);
                if constexpr(requires{pressSoil(w.bed,soil);}){
                    Units shifted=pressSoil(w.bed,soil);
                    if(shifted){landing.displaced+=shifted;earth=true;settled=false;}
                }
            }
            size_t oldCount=freed.size();
            if(strikeStone(p,stone,freed))settled=false;
            if(bend(w,p,freed))settled=false;
            // A freshly broken branch has already moved this tick. Resolve
            // its leaves once at the impact pose, before its first draw.
            for(size_t i=oldCount;i<freed.size();i++){
                auto& part=freed[i];
                part.leaves.step(w,part.shape,part.pose,part.motion,dt);
                part.pose.origin.y+=part.leaves.jointLift;
                releaseLeaves(part);
            }
            p.leaves.step(w,p.shape,p.pose,p.motion,dt,settled);
            p.pose.origin.y+=p.leaves.jointLift;
            if(releaseLeaves(p))settled=false;
            if(tree){
                V3 delta=p.motion.center(p.pose)-tree->cut.pivot;
                if(simd_length_squared(delta.xz)>.01f)tree->cut.direction=unit(up(delta.xz,0));
            }
            if(settled){
                if(tree){
                    tree->cut.moving=0;tree->cut.felled=true;
                    p.hinge=-1;
                }
                p.resting=true;
                changed=true;
            }
        }
        for(auto& p:wood)if(p.resting&&p.motion.disturbed){
            p.resting=false;
            p.motion.wake();
            p.motion.branches.fit(p.shape);
            p.leaves.fit(p.shape);
            changed=true;
        }
        if constexpr(requires{w.bed.updateMeshes();})if(earth)w.bed.updateMeshes();
        if(!freed.empty()){
            for(auto& p:freed)wood.push_back(std::move(p));
            changed=true;
        }
        if(changed)rebuild();
    }
    void draw(Mesh& mesh)const{
        debris.draw(mesh);
        for(auto& t:trees)if(t.stir>0)t.leaves.submit(mesh,t.shape,{});
        for(auto& p:wood)if(p.moving()||p.stir>0)p.submit(mesh);
    }
};
}
