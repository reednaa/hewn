#pragma once
#include "Archery.hpp"
#include "ForearmArt.hpp"
#include "HumanArt.hpp"
#include "Flight.hpp"
#include "Hauling.hpp"
#include "Housing.hpp"
#include "Tool.hpp"
#include "EdgeWear.hpp"
#include "SoilImpact.hpp"

namespace sw {
inline constexpr Item belt[]={Item::Count,Item::Axe,Item::Pick,Item::Bow,Item::Spade};
inline int slotFor(Item item){
    for(int i=0;i<5;i++)if(belt[i]==item)return i;
    return -1;
}
struct Actions {
    Item held=Item::Count;
    Motion motion=Motion::Standard;
    V3 grip{};
    int quarter=0;
    bool estimates=true;
    bool striking()const{
        if(motion!=Motion::Standard)return motion==Motion::Swing||motion==Motion::Thrust||motion==Motion::Scrape;
        return held==Item::Axe||held==Item::Pick;
    }
    bool drawingTool()const{return motion==Motion::Draw||(motion==Motion::Standard&&held==Item::Bow);}
    template<class W>bool useObject(W& w,ArtifactRef object,Motion how,V3 hand){
        auto& inv=w.survival.inv;
        if(!object||object==inv.hauled()||inv.find(object->id)!=object||w.tool.busy()||w.tool.load.volume())return false;
        if(how==Motion::Draw&&workshop::profile(object->parts).span<=0){
            flash("Fit two spring limbs and a tensioned string");return false;
        }
        if(how==Motion::Scoop&&object->item!=Item::Spade){
            auto size=shaping::bounds(object->shape).size();
            if(size.x<.04f||size.y<.04f||size.z<.008f){flash("Too narrow to carry soil");return false;}
        }
        equip(w,Item::Count);inv.prefer(object->id);held=object->item;
        grip=hand;motion=how;
        if(how==Motion::Scoop){w.tool.equipped=true;w.tool.fit(object);}
        else edge.grasp(*object,how,hand);
        return true;
    }
    Archery bow;
    Airborne airborne;
    Hauling haul;
    double remainder=0;
    float swing=0,notice=0;
    bool repeating=false,hit=false;
    std::string message;
    StoneEdge edge;
    float impactPhase=0;
    Eye previousEye{},impactEye{};
    std::vector<Cue> cues;
    
    static constexpr float period=.53f,contact=.55f*period;
    void flash(std::string text,float length=2.2f){
        message=std::move(text);notice=length;
    }
    void sound(Cue cue){if(cues.size()<16)cues.push_back(cue);}
    void release(){
        bow.cancel();repeating=false;
    }
    void clearSwing(){release();swing=0;hit=false;}
    template<class W>
    bool equip(W& w,Item item){
        if(slotFor(item)<0)return false;
        if(validItem(item)&&!w.survival.inv.has(item)){
            flash(std::string("Craft a ")+itemName(item)+" first");
            return false;
        }
        if(w.tool.busy()){flash("Finish the stroke first");return false;}
        if(w.tool.load.volume()&&item!=Item::Spade){flash("Empty the spade first");return false;}
        clearSwing();
        if(w.housing.active)w.housing.toggle();
        w.meadow.mower.equipped=false;w.meadow.mower.powered=false;
        w.tool.equipped=item==Item::Spade;
        w.tool.tipping=false;
        w.tool.fit(item==Item::Spade?w.survival.inv.find(item):ArtifactRef{});
        held=item;motion=Motion::Standard;edge={};quarter=0;
        mount(w);
        return true;
    }
    template<class W>
    bool unlash(W& w,ArtifactRef joint){
        if(!joint||joint->parts.empty())return false;
        Item item=joint->item;
        if(item!=Item::Assembly&&item!=Item::Bow&&item!=Item::Axe&&item!=Item::Pick&&item!=Item::Spade&&item!=Item::Pack)return false;
        if(item==held&&(swing>0||w.tool.busy()||w.tool.load.volume())){
            flash("Finish using the tool first");return false;
        }
        auto& inv=w.survival.inv;
        Inventory next=inv;
        ArtifactRef object;
        if(!next.takeId(joint->id,object)||object!=joint||!next.put(joint->parts)){
            flash(item==Item::Pack?"Lighten the pack first":"Make room for the parts");return false;
        }
        // Keep the recovered inputs first in the same order. A new joint
        // can use this exact pair, or swap a single branch before binding.
        for(auto it=joint->parts.rbegin();it!=joint->parts.rend();++it)next.prefer((*it)->id);
        inv=std::move(next);
        if(held==item)equip(w,Item::Count);
        sound(Cue::Twist);
        flash("Recovered "+std::to_string(joint->parts.size())+" original parts");
        return true;
    }
    template<class W>
    bool craft(W& w,Item item){
        auto& inv=w.survival.inv;
        auto* r=recipeFor(item);
        if(!r||!inv.craft(item)){flash(inv.reason(item));return false;}
        if constexpr(requires{w.notebook;}){
            work::Step step{work::Op::Guide,{item}};
            if(auto result=inv.find(item))w.notebook.log({step,0,0,result->id});
        }
        if(slotFor(item)>0)equip(w,item);
        if(item==Item::Stone)flash("Inspect the stone edges");
        else if(item==Item::Pack)flash("Pack fitted   "+std::to_string(inv.capacity()/1000)+" kg capacity");
        else flash("Made "+std::to_string(r->yield)+" "+itemName(item));
        sound(item==Item::Stone?Cue::Stone:item==Item::Cord?Cue::Twist:Cue::Knock);
        return true;
    }
    template<class W>
    bool setDown(W& w,Eye e){
        haul.follow(w,e);
        if(!haul.release(w)){flash("No room to lower timber here");return false;}
        flash("Timber released");
        sound(Cue::Drop);
        return true;
    }
    template<class W>
    bool discard(W& w,Eye e,Stack amount,uint64_t chosen=0){
        auto& inv=w.survival.inv;
        if(chosen&&(amount.count!=1||!inv.find(chosen)||inv.find(chosen)->item!=amount.item))return false;
        if(inv.hauled()&&amount.item==Item::Log&&(!chosen||inv.hauled()->id==chosen)){
            if(!setDown(w,e))return false;
            if(--amount.count==0)return true;
        }
        if(amount.item==held&&(w.tool.busy()||w.tool.load.volume()||swing>0)){
            flash("Finish using the tool first");return false;
        }
        V2 p=e.p.xz+cross(Y,e.right()).xz*1.24f;
        V3 q=up(p,w.floor(p));
        V3 hit;
        if(w.housing.trace(e.p,q+Y*.13f,hit)||w.rockIndex.trace(w.props,e.p,q+Y*.13f,hit)){
            flash("Choose open ground");return false;
        }
        bool inHand=held==amount.item&&(!chosen||inv.find(held)->id==chosen);
        if(!(chosen?w.survival.discardId(q,chosen):w.survival.discard(q,amount))){
            flash(amount.item==Item::Pack?"Reduce your load first":"Nothing to drop");
            return false;
        }
        if(inHand)equip(w,Item::Count);
        flash("Dropped "+std::to_string(amount.count)+" "+itemName(amount.item));
        sound(Cue::Drop);
        return true;
    }
    template<class W>
    bool buildMode(W& w){
        if(w.housing.active){w.housing.toggle();return true;}
        if(!equip(w,Item::Count))return false;
        w.housing.toggle();
        return true;
    }
    template<class W>
    bool build(W& w,Eye e,bool remove){
        auto& h=w.housing;
        if(!h.active)return false;
        bool ok=remove?h.remove(w,e,w.survival.inv):h.place(w,e,w.survival.inv);
        flash(h.feedback);
        if(ok){
            sound(remove?Cue::Chop:Cue::Build);
            haul.follow(w,e);
            w.updateCover();
        }
        return ok;
    }
    template<class W>
    static bool visible(const W& w,Eye e,V3 point){
        V3 hit;
        auto end=point+unit(e.p-point)*.04f;
        return !w.housing.trace(e.p,end,hit)&&!w.rockIndex.trace(w.props,e.p,end,hit)
            &&!w.forest.index.trace(w.forest.standing,e.p,end,hit);
    }
    template<class W>
    int resource(const W& w,Eye e)const{
        int id=w.survival.target(e,held);
        return id>=0&&visible(w,e,w.survival.focus(id))?id:-1;
    }
    template<class W>
    Forest::Hit downed(const W& w,Eye e)const{
        if(w.forest.wood.empty())return {};
        return downed(w,e,w.forest.sight(e));
    }
    template<class W>
    Forest::Hit downed(const W& w,Eye e,const Forest::Hit& hit)const{
        if(hit.body<0)return {};
        V3 q,end=hit.location-e.forward()*.018f;
        if(w.housing.trace(e.p,end,q)||w.rockIndex.trace(w.props,e.p,end,q)||
           w.storage.trace(e.p,end,q)||w.survival.trace(e.p,end,q))return {};
        return hit;
    }
    template<class W>
    int tree(const W& w,Eye e)const{return tree(w,e,w.forest.sight(e));}
    template<class W>
    int tree(const W& w,Eye e,const Forest::Hit& sight)const{
        int id=w.forest.target(e,sight);
        if(id<0)return -1;
        V3 hit;
        V3 at=w.forest.trees[id].base+Y*.84f;
        if(w.housing.trace(e.p,at,hit)||w.rockIndex.trace(w.props,e.p,at,hit))return -1;
        return id;
    }
    template<class W>
    int embedded(const W& w,Eye e)const{
        int id=bow.target(e,w.arm.inspecting||w.body.inspect);
        if(id<0)return -1;
        const auto& s=bow.shafts[id];
        // Any exposed part of this shaft can be gripped, including the
        // tail of a long arrow projecting through a woven wall.
        for(float t:{.44f,.72f,.93f,.24f,.08f}){
            V3 grip=s.point-unit(s.velocity)*(s.object->length*t);
            if(simd_distance_squared(grip,e.p)<sq(2.43f)&&visible(w,e,grip))return id;
        }
        return -1;
    }
    template<class W>
    bool harvest(W& w,int id,Eye e){
        auto& s=w.survival;
        if(!s.active(id))return false;
        Item key=s.nodes[id].item();
        auto selected=s.nodes[id].objects.front();
        int old=s.inv.count(key);
        if(!s.harvest(id,e,held)){flash(s.hint(id,held));return false;}
        if(s.inv.hauled()==selected){
            haul.attach(selected,forage::restingFrame(s.nodes[id],*selected,{}),e.p);
            flash("Dragging pole   X to release");
        }else flash("+ "+std::to_string(s.inv.count(key)-old)+" "+itemName(key),1.5f);
        sound(Cue::Pickup);
        return true;
    }
    template<class W>
    bool cast(W& w,Eye e,ArtifactRef chosen){
        if(!chosen){flash("Select a loose object to throw");return false;}
        if(swing>0||bow.drawing||w.tool.busy()||w.tool.load.volume()||w.survival.inv.hauled()){
            flash("Free your hands first");return false;
        }
        if(!Thrown::launch(w,e,chosen,airborne.moving)){
            flash("Leave room for the whole object");return false;
        }
        if(held==chosen->item)equip(w,Item::Count);
        sound(Cue::Swish);
        return true;
    }
    template<class W>
    void mount(const W& w){
        if(striking()){
            auto tool=w.survival.inv.find(held);
            if(tool&&(tool->id!=edge.tool||edge.loss!=tool->edgeLoss())){
                if(motion==Motion::Standard)edge.mount(*tool);
                else edge.grasp(*tool,motion,grip,quarter);
            }
        }
    }
    template<class W>bool turnFace(W& w,int delta=1){
        if(!striking()||swing>0)return false;
        auto tool=w.survival.inv.find(held);
        if(!tool)return false;
        if(motion==Motion::Standard){grip=edge.grip;motion=Motion::Swing;}
        quarter=(quarter+delta+4)%4;
        edge.grasp(*tool,motion,grip,quarter);
        flash(edge.profile.edge>.45f?"Edge forward":edge.profile.point>.34f?"Point forward":"Face forward",.75f);
        return true;
    }
    float displayPhase()const{
        float phase=swing/period;
        if(hit&&striking())
            return impactPhase*(1-smooth(.55f,1.f,phase));
        return phase;
    }
    template<class W>
    bool use(W& w,Eye e){
        auto& s=w.survival;
        if(w.housing.active)return build(w,e,false);
        if(w.meadow.mower.equipped){
            auto& m=w.meadow.mower;
            m.powered=!m.powered;
            return true;
        }
        if(w.tool.equipped){
            V3 p,q;
            if(w.bed.hit(e.p,e.forward(),p)&&w.housing.trace(e.p,p,q)){
                flash("Clear the floor before digging");return false;
            }
            if(!w.tool.start(w.bed,e)){
                flash(w.tool.load.volume()?"Tip out the load first":"Aim down at clear ground in the meadow");
                return false;
            }
            sound(Cue::Gravel);
            return true;
        }
        if(!validItem(held))return interact(w,e);
        if(!s.inv.has(held))return false;
        if(w.body.active&&(drawingTool()?w.body.draw():w.body.grip(1))<=0){
            flash(drawingTool()?"Cannot hold the bow and string":"Right hand cannot hold the tool");
            return false;
        }
        if(w.arm.active&&w.arm.limit()<=0){
            flash(drawingTool()?"Right hand cannot hold the string":"Right hand cannot hold the tool");
            return false;
        }
        if(drawingTool()){
            if(!bow.start(s.inv,held)){if(!s.inv.has(Item::Arrow))flash("Craft arrows first");return false;}
            return true;
        }
        repeating=true;
        if(!swing){swing=.0001f;hit=false;previousEye=impactEye=e;sound(Cue::Swish);}
        return true;
    }
    template<class W>
    void releaseUse(W& w,Eye e){
        repeating=false;
        if(drawingTool()&&bow.fire(w,e,held))sound(Cue::Twang);
    }
    // Lift a settled group directly out of the debris solver. Its source
    // can still be present and worn, so this is a disjoint range of atoms,
    // never ownership of the source record itself.
    template<class W>bool recoverChip(W& w,Eye eye,bool quiet=false){
        auto& debris=w.forest.debris;
        float best=.083f;
        int pick=-1;
        for(size_t i=0;i<debris.chips.size();++i){
            auto& c=debris.chips[i];
            if(!c.settled||!c.mineral||c.atoms.empty())continue;
            V3 p=c.pose.point(shaping::bounds(c.shape).mid()),d=p-eye.p;
            float along=simd_dot(d,eye.forward());
            if(along<=0||along>Survival::reach)continue;
            float dist=simd_length(d-eye.forward()*along);
            if(dist<best&&visible(w,eye,p)){pick=int(i);best=dist;}
        }
        if(pick<0){if(!quiet)flash("Aim at a settled stone chip");return false;}
        auto& c=debris.chips[pick];
        auto a=std::make_shared<Artifact>();
        a->id=specimenId(c.origin,0x41000000u+uint32_t(c.atoms.front()));
        a->seed=uint32_t(a->id);a->item=Item::Stone;a->setMass(c.milligrams);
        a->matter=c.matter;
        a->mineralOrigin=c.origin;a->sourceCells=c.atoms;
        a->cellSeed=c.cellSeed;a->cellOrigin=c.cellOrigin;
        // World chips are born in the outcrop's pose. Return the skin
        // to its bedding frame before storing a handheld fragment.
        if(!a->cellSeed)for(auto& rock:w.stoneDamage.rocks){
            auto& g=rock.grid;
            if(rock.source!=c.origin||g.legacy)continue;
            shaping::Frame frame{g.local({}),{g.x.x,g.y.x,g.z.x},
                {g.x.y,g.y.y,g.z.y},{g.x.z,g.y.z,g.z.z}};
            shaping::rigid(a->shape,c.shape,frame);
            a->cellSeed=g.structure.field.seed;
            break;
        }
        if(a->shape.v.empty())a->shape=c.shape;
        auto box=shaping::bounds(a->shape);
        if(a->cellSeed)a->cellOrigin+=box.mid();
        shaping::center(a->shape,box.mid());
        a->length=box.size().y;a->diameter=std::max(box.size().x,box.size().z);
        if(!w.survival.inv.put(a)){flash("Make room for the chip");return false;}
        w.survival.inv.prefer(a->id);
        debris.chips.erase(debris.chips.begin()+pick);
        debris.rebuild();sound(Cue::Pickup);
        flash(specimenName(*a)+"   "+std::to_string(a->milligrams())+" mg");
        return true;
    }
    template<class W>
    bool interact(W& w,Eye e){
        if(w.housing.active)return false;
        if(!validItem(held)&&recoverChip(w,e,true))return true;
        if(int a=embedded(w,e);a>=0){
            if(!bow.recover(a,w.survival.inv)){flash("Make room for an arrow");return false;}
            flash("Arrow recovered");sound(Cue::Pickup);return true;
        }
        if constexpr(requires{w.home;})
            if(!validItem(held)&&w.home.aimed(w,e))return w.home.tend(w,e);
        if(w.housing.doorNear(e)){
            bool ok=w.housing.toggleDoor(e);
            flash(w.housing.feedback);if(ok)sound(Cue::Door);return ok;
        }
        if(auto hit=downed(w,e);hit.body>=0){
            auto& f=w.forest;
            shaping::Frame frame;
            uint64_t identity=f.wood[hit.body].id;
            bool ok=f.pick(hit.body,w.survival.inv,&frame);
            if(ok){
                auto a=w.survival.inv.hauled();
                if(a&&a->id==identity)haul.attach(a,frame,e.p);
                sound(Cue::Pickup);
            }
            flash(f.feedback);
            return ok;
        }
        int id=resource(w,e);
        if(id>=0){
            Item tool=w.survival.nodes[id].tool;
            if(validItem(tool)&&striking()){
                bool ok=use(w,e);repeating=false;return ok;
            }
            return harvest(w,id,e);
        }
        if(tree(w,e)>=0){
            if(striking()){
                bool ok=use(w,e);repeating=false;return ok;
            }
            flash("Use a stone tool to cut this tree");return false;
        }
        if constexpr(requires{w.home;})if(w.home.marked()){
            flash(w.home.near(w,e)?"N   Deliver supplies at the spindle":"N   Find your spindle");
            return false;
        }
        flash(w.survival.guidance());
        return false;
    }
    static Eye interpolate(const Eye& a,const Eye& b,float t){
        if(t<=0)return a;
        if(t>=1)return b;
        Eye e=b;
        e.p=blend(a.p,b.p,t);
        e.pitch=blend(a.pitch,b.pitch,t);
        e.yaw=a.yaw+remainderf(b.yaw-a.yaw,tau)*t;
        return e;
    }
    template<class W>
    WoodImpact contactAt(const W& w,Eye e,float start,float end,const Eye* from=nullptr)const{
        if(!striking()||end<.28f||start>.55f||end<=start)return {};
        auto prior=strokePose(from?*from:e,edge,start,0);
        auto next=strokePose(e,edge,end,0);
        return sweepEdge(w,edge,prior,next,(end-start)*period);
    }
    template<class W>
    static void loosen(W& w,ArtifactRef a,shaping::Frame pose,const WoodImpact& hit,float energy){
        float kg=std::max(.001f,a->milligrams()*1.e-6f);
        float speed=std::min(5.3f,sqrtf(1.4f*std::max(0.f,energy)/kg));
        V3 arm=hit.point-pose.origin;
        V3 impulse=unit(unit(hit.motion)+Y*.61f)*speed;
        V3 spin=cross(arm,impulse)/std::max(.008f,sq(a->length)*.23f);
        if(simd_length(spin)>48.f)spin=unit(spin)*48.f;
        if constexpr(requires{w.housing.toss(a,pose,impulse,spin);})w.housing.toss(a,pose,impulse,spin);
        else w.survival.drop(pose.origin,a,pose.y.xz);
    }
    template<class W>
    void resourceStrike(W& w,WoodImpact hit,const EdgeContact& load){
        auto& s=w.survival;
        auto at=s.contact(hit.source,hit.face);
        auto obj=at.object;
        if(!obj)return;
        hit.face-=at.first;
        if(obj->item==Item::Stone){
            auto& n=s.nodes[at.id];
            float kg=obj->milligrams()*1.e-6f;
            int site=w.bed.at(n.p.xz);
            float wet=site<0?0:w.bed.cells[site].moisture;
            // Resistance of the buried portion to pull-out. A concentrated
            // point can free the whole object before it splits.
            float resistance=kg*9.81f*(.31f+obj->diameter)*(.97f-wet*.49f);
            float work=at.embedded?load.normal:load.normal*kg/(edge.kg+kg);
            bool freed=at.embedded&&work>resistance&&load.pressure>1.25e6f;
            MineralFracture cut;
            V3 local=shaping::inversePoint(at.pose,hit.point);
            float fractureWork=freed?0:work*.087f*saturate(1.f-1.7e7f/std::max(1.f,load.pressure));
            if(cut.cut(obj,at.pose,local,hit.normal,hit.motion,fractureWork,load.driver)){
                obj=cut.remnant;
                if(!s.replace(at,obj))return;
                at.object=obj;
                cut.emit(w.forest.debris);
            }
            int mg=load.abrade(w,hit,held,at.embedded?4.6e7f:1.7e7f,work-cut.spent);
            mount(w);
            sound(Cue::Stone);
            if(freed&&s.inv.put(obj)){
                s.replace(at);
                flash("Freed "+std::to_string(obj->grams)+" g of "+specimenName(*obj)+(mg?"    Edge chipped":""),1.4f);
            }else if((freed||!at.embedded)&&work>.018f&&s.replace(at)){
                loosen(w,obj,at.pose,hit,(work-cut.spent)*.25f);
                flash(freed?"Stone freed   Pack full":"Loose stone struck",1.2f);
            }else flash(cut.milligrams?"Stone chipped":"Stone still embedded",1.2f);
            return;
        }
        if(obj->shape.treeId&&s.replace(at)){
            auto& f=w.forest;
            hit.body=int(f.wood.size());hit.surface=Impact::Tree;
            auto& body=f.wood.emplace_back();
            body.shape=obj->shape;body.pose=at.pose;body.grams=obj->grams;
            body.record=obj;body.id=obj->id;body.resting=true;
            f.rebuild();
            hit.energy*=edge.cutting;
            if(f.impact(hit))flash(f.feedback,1.2f);
            else{
                auto& free=f.wood[hit.body];
                if(free.wake())free.motion.boundedImpulse(free.pose,hit.point,
                    unit(hit.motion)*hit.momentum,hit.energy*.25f);
                f.rebuild();
            }
            sound(Cue::Chop);
        }else if(load.normal>.1f&&s.replace(at)){
            loosen(w,obj,at.pose,hit,load.normal*.14f);
            sound(Cue::Knock);
        }
    }
    template<class W>
    void strike(W& w,Eye e,float start,float end){
        if(!w.survival.inv.has(held))return;
        if(!striking()||end<.28f||start>.55f||end<=start)return;
        auto from=strokePose(previousEye,edge,start,0);
        auto to=strokePose(e,edge,end,0);
        float dt=(end-start)*period;
        auto impact=sweepEdge(w,edge,from,to,dt);
        if constexpr(requires{w.sweepPlants(edge,from.frame,to.frame,dt,impact,true);})
            w.sweepPlants(edge,from.frame,to.frame,dt,impact,true);
        if constexpr(requires{w.meadow.slice(w.bed,edge,from.frame,to.frame,dt,1.f);})
            if(edge.hard&&edge.cutting>.08f)w.meadow.slice(w.bed,edge,from.frame,to.frame,dt,impact.valid()?impact.fraction:1.f);
        if(!impact.valid())return;
        if(w.body.active){
            impact.energy*=sq(w.body.grip(1));
            impact.momentum*=w.body.grip(1);
        }
        impactPhase=blend(start,end,impact.fraction);
        impactEye=interpolate(previousEye,e,impact.fraction);
        hit=true;
        if(motion!=Motion::Standard){
            impact.stone=!edge.hard;
            auto& bag=w.survival.inv;
            auto old=bag.find(held);
            if(!old)return;
            auto worn=std::make_shared<Artifact>(*old);
            float energy=impact.energy;
            worn->wear=std::min(pi,worn->wear+.0004f*energy);
            worn->jointLoad+=old->jointLimit>0?energy*simd_distance(old->anchor,impact.toolPoint)*1.5f:0;
            if(old->jointLimit>0&&worn->jointLoad+energy*4.f>old->jointLimit&&bag.exchange({old},old->parts)){
                equip(w,Item::Count);flash("Binding slipped / parts released");return;
            }
            if(bag.updateTool(old,worn))edge.grasp(*worn,motion,grip,quarter);
            impact.energy*=.95f;
        }
        EdgeContact load(edge,impact,held);
        if(impact.surface==Impact::Source){
            resourceStrike(w,impact,load);
            return;
        }
        if(impact.surface==Impact::Rock&&impact.material==Stone){
            auto change=w.strikeStone({impact.face,impact.point,impact.motion,impact.energy,load.area,load.driver});
            int chip=load.abrade(w,impact,held,change.hardness,load.normal-change.work);
            mount(w);
            sound(Cue::Stone);
            char s[128];
            if(chip)snprintf(s,sizeof(s),"Stone   %.2f g loose     Edge   %.2f g chipped",change.milligrams*.001,chip*.001);
            else if(change.changed())snprintf(s,sizeof(s),"Stone   %.2f g loose     %.1f mm deep",change.milligrams*.001,change.depth*1000);
            else snprintf(s,sizeof(s),"%s",change.work>0?"Stone cracked":"Glancing blow");
            flash(s,1.3f);
            return;
        }
        if(impact.surface==Impact::Soil){
            auto amount=pressSoil(w.bed,{impact.point,impact.normal,{},load.normal,impact.momentum},
                                  load.area,impact.edge.xz*impact.span);
            if(amount){w.bed.updateMeshes();flash("Soil   "+std::to_string(int(amount/1000))+" ml displaced",.85f);}
            sound(Cue::Gravel);
            return;
        }
        if(impact.material==Stone){
            load.abrade(w,impact,held,4.1e7f,load.normal*.085f);
            mount(w);
        }else impact.energy*=edge.cutting;
        if(impact.surface==Impact::House){
            if constexpr(requires{w.housing.impact(w,impact);}){
                if(w.housing.impact(w,impact)){
                    flash(w.housing.feedback,1.35f);
                    w.updateCover();
                }
            }
            sound(impact.material==Stone?Cue::Stone:Cue::Chop);
            return;
        }
        if(impact.surface==Impact::Basket){
            if(w.storage.impact(w,impact,[&](auto obj,auto pose,float energy){
                loosen(w,obj,pose,impact,energy);
            }))flash(w.storage.feedback,1.3f);
            sound(Cue::Knock);
            return;
        }
        if(impact.surface!=Impact::Tree||!w.forest.impact(impact)){sound(Cue::Knock);return;}
        sound(Cue::Chop);
        if(w.forest.last.released){
            repeating=false;
            if(impact.tree>=0&&w.forest.trees[impact.tree].falling())sound(Cue::Fall);
        }
        flash(w.forest.feedback,1.2f);
    }
    // These ray tests can visit a very dense notch. Keep their results
    // separate from text, inventory and tool state, which can change
    // between frames without moving the camera or any solid.
    struct HintTargets {
        // -1 is a real query result when there is no target.
        static constexpr int untested=-2;
        int body=untested,resource=untested,tree=untested;
        Forest::Hit sight{};
    };
    template<class W>
    int hintBody(const W& w,Eye e,HintTargets& target)const{
        if(target.body==HintTargets::untested){
            // One contact ray answers all three questions: downed body,
            // standing trunk and distance to the surface of a fresh notch.
            target.sight=w.forest.sight(e);
            target.body=downed(w,e,target.sight).body;
        }
        return target.body;
    }
    template<class W>
    int hintResource(const W& w,Eye e,HintTargets& target)const{
        if(target.resource==HintTargets::untested)target.resource=resource(w,e);
        return target.resource;
    }
    template<class W>
    std::string hint(const W& w,Eye e,HintTargets* cached=nullptr)const{
        if(w.housing.active)return {};
        if(w.meadow.mower.equipped)return "Click   Rotor      J / K   Cut height";
        if(w.tool.equipped&&w.tool.load.volume())return "Right hold   Pour      Shift   Throw";
        if(embedded(w,e)>=0)return "E   Recover arrow";
        if(w.body.active&&drawingTool()&&w.body.draw()<=0)return "Cannot draw the bow";
        if(w.arm.active&&drawingTool()&&w.arm.limit()<=0)return "Right hand cannot hold the string";
        if constexpr(requires{w.home;})if(!validItem(held)&&w.home.aimed(w,e)){
            if(w.survival.inv.hauled())return "N   Deliver timber      X   Release";
            std::string hint=stockCount(w.home.supplies,Item::Cord)?"E   Take cord":
                w.home.feed.size()==8?"Spindle full":"E   Load flax";
            if(!w.home.next(w.housing).finished())hint+="     N   Deliver";
            return hint+"     X   Pack up spindle";
        }
        if(w.housing.doorNear(e))return "E   Swing door";
        if(bow.drawing)return "Release   Shoot      Right click   Cancel";
        if(auto heavy=w.survival.inv.hauled()){
            return "Hauling   "+std::to_string((heavy->grams+500)/1000)+" kg     X   Release   B   Build";
        }
        HintTargets local;
        auto& target=cached?*cached:local;
        if(int index=hintBody(w,e,target);index>=0){
            const auto& body=w.forest.wood[index];
            auto timber=treeparts::measure(body.shape);
            std::string mass=body.grams<1000?std::to_string(body.grams)+" g":std::to_string(int(lroundf(timber.mass)))+" kg";
            return "E   "+std::string(timber.trunk?"Move trunk   ":"Take branch   ")+mass+(striking()?"    Click   Cut here":"");
        }
        int id=hintResource(w,e,target);
        bool gated=id>=0&&validItem(w.survival.nodes[id].tool);
        if(gated&&striking())return "Click   "+w.survival.hint(id,held);
        if(target.tree==HintTargets::untested)target.tree=tree(w,e,target.sight);
        int t=target.tree;
        if(t>=0&&striking()){
            if(simd_distance(target.sight.location,e.p)>1.16f)return "Move closer to reach the bark";
            return "Click   Strike here      Work around the notch";
        }
        if(id>=0)return (gated?std::string(""):std::string(validItem(held)?"E   ":"Click   "))+w.survival.hint(id,held);
        if(t>=0&&!validItem(held))return "Bind a cutting tool";
        if(w.tool.equipped)return "Click   Dig";
        if(motion!=Motion::Standard)return "Click   Use selected grip";
        if(drawingTool())return Archery::projectile(w.survival.inv)?"Hold   Draw bow":"Craft arrows in your inventory";
        if(striking())return "Click   Swing      Crouch to strike low";
        return {};
    }
    template<class W>
    void update(W& w,Eye eye,double dt){
        mount(w);
        haul.follow(w,eye);
        notice=std::max(0.f,notice-float(dt));
        constexpr double step=1./120.;
        constexpr float tick=float(step);
        remainder+=dt;
        Eye startEye=previousEye;
        Eye armStart=w.body.active?w.body.view:w.arm.view;
        const int steps=int((remainder+1.e-9)/step);
        int substep=0;
        while(remainder>=step-1.e-9){
            remainder-=step;
            float fraction=float(++substep)/steps;
            if(swing>0){
                float prev=swing/period;
                swing+=tick;
                // Sweep from the last simulated hand pose even on a frame
                // where the player also stepped, crouched or turned.
                Eye now=interpolate(startEye,eye,fraction);
                if(!hit)strike(w,now,prev,swing/period);
                previousEye=now;
                if(swing>=period){
                    swing=repeating?.0001f:0.f;
                    if(repeating)sound(Cue::Swish);
                    hit=false;
                }
            }
            w.forest.tick(w,tick);
            if constexpr(requires{w.finishTimber(w.housing);})w.finishTimber(w.housing);
            airborne.step(w,tick);
            bow.recheck(w);
            int flying=0;
            for(auto& s:bow.shafts)flying+=s.impact==Impact::Flight;
            Eye view=(w.arm.active||w.body.active)?interpolate(armStart,eye,fraction):eye;
            bow.step(w,tick,view);
            for(auto& s:bow.shafts)flying-=s.impact==Impact::Flight;
            if(flying>0)sound(Cue::Impact);
        }
    }
    template<class W>
    float retract(const W& w,Eye e,float phase,float time)const{
        // Tuck the head back near an obstruction while carrying the tool.
        // Only the idle portion moves. The active swept pose is unchanged.
        if(phase>=.28f&&phase<=.67f)return 0;
        auto pose=strokePose(e,edge,0,time);
        float back=0;
        auto check=[&](V3 p){
            V3 q;
            float d=simd_distance(e.p,p);
            if(d<=.08f)return;
            auto pull=[&](){back=std::max(back,(d+.032f-simd_distance(e.p,q))/d);};
            if(w.rockIndex.trace(w.props,e.p,p,q))pull();
            if(w.forest.index.trace(w.forest.standing,e.p,p,q))pull();
            if(w.housing.trace(e.p,p,q))pull();
        };
        check(pose.edge);
        check(pose.edge+pose.frame.y*(edge.width*.52f));
        check(pose.edge-pose.frame.y*(edge.width*.52f));
        check(pose.frame.point(edge.center-edge.center.x*X));
        return std::clamp(back,0.f,.66f);
    }
    template<class W>
    void draw(W& w,Eye eye)const{
        auto& mesh=w.moving;
        bow.render(mesh);
        if(w.arm.active&&!striking())gear::forearm(mesh,w.arm);
        if(w.body.active)anatomy::Figure{mesh,w.body}.draw(striking(),drawingTool());
        airborne.draw(mesh);
        float time=w.meadow.clock;
        const auto& inv=w.survival.inv;
        haul.draw(mesh,inv);
        if(auto tool=inv.find(held)){
            if(drawingTool()&&(!w.body.inspect||bow.drawing)&&(!w.body.active||w.body.grip(0)>.01f))gear::bow(mesh,eye,*tool,bow.draw,bow.recoil,time,
                bow.recoil<.42f?Archery::projectile(inv):ArtifactRef{},w.arm.active||w.body.active,!w.body.active);
            if(striking()&&!w.body.inspect){
                Eye display=hit?interpolate(impactEye,eye,smooth(.54f,.84f,swing/period)):eye;
                gear::stoneTool(mesh,display,*tool,edge,displayPhase(),time,retract(w,display,displayPhase(),time));
            }
        }
    }
};
}
