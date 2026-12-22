#pragma once
#include "World.hpp"
#include "Forging.hpp"

namespace sw::work {
struct Attempt {
    bool changed=false,complete=false;
    uint64_t id=0;
    std::string message;
};
inline V3 siteAt(const World& w,Eye eye){
    V2 p=eye.p.xz+cross(Y,eye.right()).xz*1.42f;
    return up(p,w.ground(p.x,p.y));
}
// The preview and the physical fracture start from the same guide.
inline float cutOffset(const Artifact& a,const Step& s,V3 n){
    auto box=bounds(a.shape);
    float d=simd_dot(n,box.mid()+box.size()*s.at);
    if(s.op==Op::Scrape||s.op==Op::Grind){
        float extreme=-INFINITY;
        for(auto& v:a.shape.v)extreme=std::max(extreme,simd_dot(xyz(v),n));
        float depth=std::min(a.diameter*.19f,s.effort*(s.op==Op::Scrape?.00052f:.00007f));
        d=std::max(d,extreme-depth);
    }
    return d;
}
inline Result shape(ArtifactRef a,ArtifactRef b,const Step& s){
    Result r;
    if(a->matter.iron&&s.op<=Op::Grind)return Forging(*a,b.get(),s).strike(a,b,s);
    if(s.op==Op::Bend){
        if(material(*a).kind!=Substance::Wood||a->length<=.01f){r.why="Choose flexible wood";return r;}
        float change=sqrtf(2*s.effort/std::max(1.f,measure(*a).stiffness));
        float limit=a->length*(.025f+.11f*a->flex);
        if(change>limit){r.why="Bend exceeds the elastic limit";return r;}
        auto after=std::make_shared<Artifact>(*a);
        // Retain a small permanent set after elastic springback.
        float set=change*.22f*(s.side?-1:1);
        after->curve+=set;
        auto axis=rotation(s.angles).x;
        auto map=[&](V3 p){return p+axis*(set*std::max(0.f,1-sq(2*p.y/a->length)));};
        for(auto& v:after->shape.v){auto p=map(xyz(v));v.x=p.x;v.y=p.y;v.z=p.z;}
        for(auto& l:after->shape.limbs){l.a=map(l.a);l.b=map(l.b);}
        r.pieces={after};r.spent=s.effort;
        return r;
    }
    V3 n=rotation(s.angles).x;
    float d=cutOffset(*a,s,n);
    bool shave=s.op==Op::Scrape;
    if(s.op==Op::Grind&&material(*b).hardness<material(*a).hardness){r.why="Use a harder abrasive";return r;}
    float energy=std::min(s.effort,75.f*float(b->milligrams())*1.e-6f+(shave?3.f:0.f));
    return separate(a,b,n,d,energy,shave);
}
inline Attempt perform(World& w,Eye eye,Step s,uint64_t target=0,uint64_t tool=0,bool following=false,
                       const Stock& selected={}){
    auto& bag=w.survival.inv;
    auto& book=w.notebook;
    auto& job=book.job;
    auto fail=[](std::string message){return Attempt{false,false,0,message};};
    if((following&&!job.active())||!s.valid(following?int(job.done.size()):0))return fail("Invalid step link");
    if(w.actions.swing>0||w.actions.bow.drawing||w.tool.load.volume()||w.tool.busy())return fail("Finish the current motion first");
    auto finish=[&](uint64_t id,uint64_t a,uint64_t b,bool ok=true,std::string message=""){
        Record entry{s,a,b,id};
        if(s.op==Op::Bind||s.op==Op::String||s.op==Op::Weave||s.op==Op::Guide)
            if(auto obj=bag.find(id))for(auto& part:obj->parts)
                if(part->id!=a&&part->id!=b)entry.supplies.push_back(part->id);
        book.log(std::move(entry));
        if(following&&ok){
            job.done.push_back(id);job.target=job.tool=0;
        }
        if(ok&&message.empty())message=following&&job.active()?"Step complete / inspect next fit":"Work complete";
        if(validItem(w.actions.held))w.actions.equip(w,Item::Count);
        w.actions.sound(s.op==Op::Strike?Cue::Stone:Cue::Knock);
        return Attempt{true,ok,id,message};
    };
    if(s.op==Op::Guide||s.op==Op::Basket){
        Inventory trial=bag;
        for(auto it=selected.rbegin();it!=selected.rend();++it){
            if(!*it||bag.find((*it)->id)!=*it)return fail("Replace the missing material");
            trial.prefer((*it)->id);
        }
        uint64_t id=0;
        if(s.op==Op::Guide){
            bool manual=!selected.empty();
            if(auto why=trial.reason(s.target.kind,manual);!why.empty())return fail(why);
            if(manual&&trial.ingredients(s.target.kind,true)!=selected)return fail("Check the selected materials");
            if(!trial.craft(s.target.kind,manual))return fail("Choose stock that fits");
            id=trial.find(s.target.kind)->id;
        }else if(!w.storage.create(w,eye,trial))return fail(w.storage.feedback);
        bag=std::move(trial);
        return finish(id,0,0);
    }
    auto a=job.choose(bag,s.target,target);
    if(!a)return fail("Choose a suitable "+std::string(itemName(s.target.kind)));
    auto b=s.needsTool()?job.choose(bag,s.tool,tool,a->id):ArtifactRef{};
    if(s.needsTool()&&!b)return fail(s.tool.sharp?"Select a sharper edge":"Choose a second "+std::string(itemName(s.tool.kind)));
    if(!following){
        s.target=Role::observed(*a);
        if(b){s.tool=Role::observed(*b);s.tool.sharp=s.op==Op::Scrape&&!a->matter.iron;}
    }
    if(s.placed()){
        if(!job.anchored){job.site=siteAt(w,eye);job.anchored=true;}
        Joint j;j.member=a;j.pose=rotation(s.angles,job.site+s.at);j.hinge=s.op==Op::Hinge;
        if(s.op==Op::Place&&s.side){
            if(!w.bed.contains(j.pose.origin.xz))return fail("Choose a site within the valley");
            j.pose.origin.y-=w.housing.structure.clearance(w,j);
        }
        auto& h=w.housing;
        auto previous=h.fit;
        if(h.expanded){
            // Placed feet in a guide are explicitly embedded. Elevated
            // components still need a parent and a physical fastening.
            bool foot=s.op==Op::Place&&s.side;
            h.fit=foot?Housing::Embed:Housing::Join;
            if(foot)j.pose.origin.y-=std::clamp(a->length*.08f,.045f,.19f);
        }
        bool fitted=h.install(w,eye,j,bag);
        h.fit=previous;
        if(!fitted){
            if(!bag.find(a->id))return finish(a->id,a->id,0,false,w.housing.feedback);
            return fail(w.housing.feedback);
        }
        w.actions.haul.follow(w,eye);w.updateCover();
        return finish(a->id,a->id,0);
    }
    if(a==bag.hauled()||(b&&b==bag.hauled()))return fail("Set down hauled stock first");
    Stock used{a},made;
    if(b)used.push_back(b);
    bool ok=true;std::string message;
    if(s.op==Op::Bind){
        for(auto& c:bag.of(Item::Cord))if(c!=a&&c!=b){used.push_back(c);break;}
        auto joint=tied(used,s,message);
        if(!joint)return fail(message);
        made={joint};
    }else if(s.op==Op::Weave){
        for(auto& fibre:bag.of(Item::Fibre)){
            if(fibre==a||fibre==b)continue;
            used.push_back(fibre);
            if(used.size()==size_t(s.strands+2))break;
        }
        auto panel=woven(used,s,message);
        if(!panel)return fail(message);
        made={panel};
    }else if(s.op==Op::Unbind){
        if(a->parts.size()<2||a->item==Item::Cord)return fail("Choose a reusable joint");
        made=a->parts;
    }else if(s.op==Op::String){
        if(a->item!=Item::Stick||b->item!=Item::Stick||std::min(a->length,b->length)<.18f)
            return fail("Choose two flexible limbs");
        auto ties=bag.of(Item::Cord);
        if(ties.size()<2)return fail("Need a binding and a string");
        used.push_back(ties[0]);used.push_back(ties[1]);
        auto fit=workshop::profile(used);
        if(ties[1]->length<fit.span*.78f||fit.stiffness<=0)return fail("String too short for this span");
        made={workshop::bow(used)};
    }else if(s.op==Op::Twist){
        if(a->item!=Item::Fibre||b->item!=Item::Fibre)return fail("Select two fibres");
        made={workshop::twist(used)};
    }else if(s.op<=Op::Bend){
        auto r=shape(a,b,s);
        if(!r)return fail(r.why);
        made=r.pieces;
        if(made.size()>1&&s.side)std::swap(made[0],made[1]);
        if(r.tool)made.push_back(r.tool);
        message=r.why;ok=message.empty();
        if(ok&&s.goal>0&&measure(*made.front()).tip>s.goal){ok=false;message="Point still too wide / adjust and repeat";}
    }else return fail("Open the referenced plan first");
    uint64_t sibling=(s.op<=Op::Grind&&made.size()>2)?made[1]->id:0;
    if(!bag.exchange(used,made)){
        // Keep tool and intended result. A secondary fragment can land at the
        // player's feet only if the complete transfer is possible.
        if(!sibling||made.size()!=3||stockMilligrams(made)!=stockMilligrams(used))
            return fail("Make room for the result");
        Inventory trial=bag;
        for(auto& item:used){
            ArtifactRef removed;
            if(!trial.takeId(item->id,removed)||removed!=item)return fail("Selection changed");
        }
        if(!trial.put(Stock{made[0],made[2]}))return fail("Make room for the result");
        std::swap(trial,bag);
        if(w.survival.drop(eye.p,made[1],eye.forward().xz)<0){
            std::swap(trial,bag);return fail("No room for offcuts");
        }
        message="Offcut placed at your feet";
    }
    if(sibling){
        auto alt=s;alt.side=1-s.side;
        book.log({alt,a->id,b->id,sibling});
    }
    bag.prefer(made.front()->id);
    if(!ok&&following)job.target=made.front()->id;
    return finish(made.front()->id,a->id,b?b->id:0,ok,message);
}
}
