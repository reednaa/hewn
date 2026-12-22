#pragma once
#include "WorkSession.hpp"
#include <cctype>

namespace sw::work {
struct Bench {
    bool open=false,following=false,showResult=false;
    Book* book=nullptr;
    std::string key,filter,status;
    std::vector<std::string> visible;
    Design draft;
    Step cursor;
    uint64_t a=0,b=0;
    V3 orbit{};
    float zoom=1;
    ArtifactRef preview;
    Frame view;
    Extents frame;
    float scale=1;
    std::string info,detail;
    int motion=1;
    static constexpr const char* modes[]={"","Swing","Thrust","Scrape","Scoop","Draw"};
    static constexpr float x=385,y=161,width=495,height=321;
    void list(){
        visible.clear();
        auto lower=[](std::string s){for(char& c:s)c=char(tolower((unsigned char)c));return s;};
        if(!book)return;
        for(auto& [k,d]:book->entries)
            if(lower(d.name+" "+d.author+" "+d.collection+" "+d.description).find(lower(filter))!=std::string::npos)
                visible.push_back(k);
        if(std::find(visible.begin(),visible.end(),key)==visible.end())key=visible.empty()?"":visible.front();
    }
    int current()const{return int(std::find(visible.begin(),visible.end(),key)-visible.begin());}
    int first()const{return std::max(0,std::min(current()-4,int(visible.size())-9));}
    void browse(int delta){
        int count=int(visible.size());
        if(count)key=visible[(current()+delta+count)%count];
    }
    void stage(World& w){
        showResult=false;
        auto& j=w.notebook.job;
        if(!j.active()){following=false;return;}
        following=true;
        cursor=j.steps[j.done.size()];
        auto& inv=w.survival.inv;
        auto p=j.choose(inv,cursor.target,j.target);
        auto q=cursor.needsTool()?j.choose(inv,cursor.tool,j.tool,p?p->id:0):ArtifactRef{};
        a=p?p->id:0;b=q?q->id:0;
    }
    void show(World& w,ArtifactRef selected={}){
        open=true;list();
        auto& inv=w.survival.inv;
        if(w.notebook.job.active()&&(!following||!inv.find(a)||(cursor.needsTool()&&!inv.find(b))))stage(w);
        else if(!following&&(selected||!inv.find(a))){
            following=false;
            auto t=selected?selected:inv.find(Item::Stone);
            if(!t&&!inv.stock().empty())t=inv.stock().front();
            a=t?t->id:0;
            cursor.target={t?t->item:Item::Stone};
            if(auto q=w.notebook.job.choose(inv,cursor.tool,0,a))b=q->id;
            else b=0;
        }
        refresh(w);
    }
    void select(World& w,bool second,int delta){
        showResult=false;
        if(cursor.op==Op::Guide||cursor.op==Op::Basket){
            status="Choose materials in the inventory with P";return;
        }
        auto& inv=w.survival.inv;
        auto& id=second?b:a;
        Stock options=inv.stock();
        if(inv.hauled())options.push_back(inv.hauled());
        if(options.empty())return;
        auto it=std::find(options.begin(),options.end(),inv.find(id));
        int count=int(options.size());
        int i=it==options.end()?(delta>0?-1:0):int(it-options.begin());
        auto obj=options[(i+delta+count)%count];
        id=obj->id;
        auto& role=second?cursor.tool:cursor.target;
        role={obj->item};
        if(following){
            auto& j=w.notebook.job;
            (second?j.tool:j.target)=id;
            if(j.active())j.steps[j.done.size()]=cursor;
        }
    }
    void placeholder(bool second,int delta){
        auto& r=second?cursor.tool:cursor.target;
        auto& id=second?b:a;
        id=0;
        r={Item((int(r.kind)+itemCount+delta)%itemCount)};
        r.length=r.kind==Item::Log?3.f:r.kind==Item::Stone?.11f:.65f;
        r.diameter=r.kind==Item::Log?.085f:r.kind==Item::Stone?.065f:.034f;
    }
    static ArtifactRef mock(Role r){
        auto m=std::make_shared<Artifact>();
        m->item=r.kind;m->length=r.length>0?r.length:r.kind==Item::Stone?.12f:.65f;
        m->diameter=r.diameter>0?r.diameter:.04f;
        m->shape.rod(-Y*m->length*.5f,Y*m->length*.5f,m->diameter*.5f,m->diameter*.4f,8,0x648f91,Handle);
        return m;
    }
    void refresh(const World& w){
        static uint64_t stamp=0;
        auto& inv=w.survival.inv;
        auto t=inv.find(a),u=inv.find(b);
        auto input=t?t:mock(cursor.target);
        auto output=std::make_shared<Artifact>();
        output->id=++stamp;
        Mesh model;
        if(showResult){rigid(model,input->shape,{});}
        else if(cursor.placed()){
            auto& j=w.notebook.job;
            auto& rows=following?j.steps:draft.steps;
            for(size_t i=0;i<rows.size();i++){
                auto& step=rows[i];
                if(!step.placed()||(following&&i==j.done.size()))continue;
                int installed=following&&i<j.done.size()?w.housing.structure.index(j.done[i]):-1;
                if(installed>=0){
                    auto& actual=w.housing.structure.nodes[installed];
                    auto pose=actual.pose;pose.origin-=j.site;
                    rigid(model,actual.member->shape,pose);
                }else rigid(model,mock(step.target)->shape,rotation(step.angles,step.at));
            }
            rigid(model,input->shape,rotation(cursor.angles,cursor.at));
        }else{
            rigid(model,input->shape,{});
            if(cursor.op==Op::Bind)
                rigid(model,(u?u:mock(cursor.tool))->shape,rotation(cursor.angles,cursor.at));
            if(cursor.op==Op::Weave){
                auto rail=u?u:mock(cursor.tool);
                rigid(model,rail->shape,rotation({},X*cursor.at.x));
                float height=.83f*std::min(input->length,rail->length);
                for(int i=0;i<cursor.strands;i++){
                    V3 p=Y*(height*((i+.5f)/cursor.strands-.5f));
                    if(fabsf(cursor.at.x)>.001f)model.rod(p,p+X*cursor.at.x,.004f,.004f,5,0xd8b464,Handle);
                }
            }
            if(cursor.op==Op::String){
                auto limb=u?u:mock(cursor.tool);
                rigid(model,limb->shape,along(-Y*(.5f*(limb->length+input->length)-.105f),-Y));
            }
            if(cursor.op<=Op::Grind){
                auto n=rotation(cursor.angles).x;
                float d=cutOffset(*input,cursor,n);
                auto cut=cleave(input->shape,n,d);
                for(auto& seam:cut.seams)model.rod(seam.p,seam.q,.00085f,.00085f,4,0xffc578,Handle);
            }
            if(cursor.op==Op::Bind||simd_length_squared(cursor.grip)>0){
                auto p=cursor.grip;
                model.box(p,X*.008f,Y*.008f,Z*.008f,0xa8ffcf,Handle);
            }
        }
        view=rotation(orbit);
        // Undo the thumbnail camera pitch. Picking uses this same frame.
        rigid(output->shape,model,combined(rotation(-X*.157f),view));
        frame={};for(auto& v:model.v)frame.add(view.point(xyz(v)));
        auto size=simd_max(frame.size(),V3{.00001f,.00001f,.00001f});
        scale=std::min((width-3)/size.x,(height-3)/size.y)*zoom;
        preview=output;
        info=t?std::to_string(t->milligrams())+" mg":"Adjustable stand-in";
        detail="C   Set target dimensions and tolerances";
        if(!showResult&&cursor.op==Op::Guide){
            if(auto r=recipeFor(cursor.target.kind)){
                detail=r->action;
                auto stock=inv.ingredients(cursor.target.kind);
                auto pieces=inv.canCraft(cursor.target.kind)&&cursor.target.kind!=Item::Stone?
                    fabricate(cursor.target.kind,stock):Stock{};
                if(!pieces.empty()){
                    auto model=std::make_shared<Artifact>(*pieces.front());
                    model->id=++stamp;preview=model;
                }
            }
        }else if(t){
            auto m=measure(*t);
            char buf[128];
            snprintf(buf,sizeof(buf),"%.1f cm long    %.1f mm tip    %.0f deg edge    %.2f kg m2",t->length*100,m.tip*1000,m.wedge*180/pi,m.inertia);
            detail=buf;
            if(!showResult&&cursor.op==Op::Bind&&u){
                auto cord=inv.find(Item::Cord);
                float load=cord?strength(*cord,wrapRadius(*t,*u)):0;
                detail=load>0?"Binding strength up to "+std::to_string(int(load))+" N":"Select or twist a longer cord";
                V3 pin;
                auto f=rotation(cursor.angles,cursor.at);
                if(distance(*t,{},*u,f,pin)>.022f)detail="Gap too wide / bring the surfaces together";
            }
        }
    }
    void point(World& w,V2 pos,bool grip){
        showResult=false;
        auto obj=w.survival.inv.find(a);
        if(!obj)obj=mock(cursor.target);
        auto box=bounds(obj->shape);
        auto mid=frame.mid();
        V2 pixel=(pos-V2{x+width*.5f,y+height*.5f})/scale;
        V3 q=mid+X*pixel.x-Y*pixel.y;
        if(cursor.op==Op::Bind||cursor.op==Op::Weave||cursor.placed()){
            V3 d=view.point(cursor.at);q.z=d.z;
        }else{
            // Select the frontmost triangle below the pointer.
            auto& v=obj->shape.v;
            float z=-INFINITY;
            for(size_t i=0;i<v.size();i+=3){
                V3 p=view.point(xyz(v[i])),u=view.point(xyz(v[i+1]))-p,t=view.point(xyz(v[i+2]))-p;
                float det=cross(u,t).z;if(fabsf(det)<1.e-11f)continue;
                float s=cross(q-p,t).z/det,r=cross(u,q-p).z/det;
                if(s>=0&&r>=0&&s+r<=1)z=std::max(z,(p+u*s+t*r).z);
            }
            if(!std::isfinite(z)){status="Aim on a visible surface";return;}
            q.z=z;
        }
        V3 at=inversePoint(view,q);
        if(grip)cursor.grip=nearest(*obj,at);
        else if(cursor.op==Op::Weave)cursor.at=X*at.x;
        else if(cursor.placed()||cursor.op==Op::Bind)cursor.at=at;
        else cursor.at=(at-box.mid())/simd_max(box.size(),V3{.00001f,.00001f,.00001f});
    }
    void edit(World& w,bool resume){
        showResult=false;
        if(!book||key.empty())return;
        auto& d=book->entries.at(key);
        if(resume){
            draft={};w.notebook.job.start(book->plan(key));stage(w);status="Check the fit before each step";
        }else{
            following=false;draft=d;cursor=draft.steps.back();draft.steps.pop_back();
            a=b=0;status="Editing a copy / append or save the last step";
        }
    }
    void guide(World& w,const std::string& id){
        if(!book)return;
        filter.clear();key="field."+id+"@1";open=true;list();
        edit(w,true);refresh(w);
    }
    void append(bool include){
        if(draft.steps.size()>=511){status="Start a new subrecipe";return;}
        if(include&&key.empty())return;
        auto s=cursor;
        if(include){s={};s.op=Op::Include;s.include=key;}
        if(!s.valid(int(draft.steps.size()))){status="Choose an earlier output";return;}
        draft.steps.push_back(s);status="Step added to draft";
    }
    void learn(World& w,Eye eye={}){
        auto steps=w.notebook.learn(a);
        if(cursor.placed()){
            steps.clear();
            auto& j=w.housing.structure.nodes;
            if(!j.empty()){
                std::set<uint64_t> members,needed;
                std::map<uint64_t,int> prior;
                Extents area;
                for(auto& n:j){
                    if(simd_distance(n.pose.origin.xz,eye.p.xz)>6&&!members.contains(n.parent))continue;
                    members.insert(n.member->id);
                    needed.insert(n.member->id);
                    if(n.cord)needed.insert(n.cord->id);
                    area.add(n.pose.origin);
                }
                if(members.empty()){status="Move closer to the structure";return;}
                steps=w.notebook.trace(needed,prior);
                auto first=area.mid();
                first.y=w.ground(first.x,first.z);
                for(auto& n:j)if(members.contains(n.member->id)){
                    Step s{n.hinge?Op::Hinge:Op::Place,Role::observed(*n.member)};
                    if(prior.contains(n.member->id))s.target.from=prior[n.member->id];
                    s.at=n.pose.origin-first;
                    s.side=!n.parent;
                    s.angles.y=asinf(std::clamp(-n.pose.x.z,-1.f,1.f));
                    s.angles.x=atan2f(n.pose.y.z,n.pose.z.z);s.angles.z=atan2f(n.pose.x.y,n.pose.x.x);
                    steps.push_back(s);
                }
            }
        }
        if(steps.empty()){status="No recorded work on this object";return;}
        if(steps.size()>512){status="Capture a smaller section";return;}
        draft={};draft.steps=steps;cursor=steps.back();draft.steps.pop_back();
        following=false;status="History captured / save to library";
    }
    void apply(World& w,Eye eye,bool repeat=false){
        auto& job=w.notebook.job;
        Attempt result;
        for(int pass=1;;++pass){
            if(following&&job.active()){
                if(!cursor.valid(int(job.done.size()))){status="Invalid step link";return;}
                job.steps[job.done.size()]=cursor;
            }
            auto op=cursor.op;
            auto tool=b;
            result=perform(w,eye,cursor,a,b,following);
            status=result.message;
            if(!result.changed)return;
            if(!following||!result.complete||!job.active())break;
            // Keep the user's striking tool on consecutive passes even
            // when the exchange puts a fresher edge first in the pack.
            auto& next=job.steps[job.done.size()];
            if(next.op==op&&next.tool.from<0&&tool&&job.choose(w.survival.inv,next.tool,tool,result.id))
                job.tool=tool;
            stage(w);
            // Assist only the same operation on the same evolving piece.
            if(!repeat||pass>=32||(op!=Op::Scrape&&op!=Op::Grind)||
               op!=cursor.op||a!=result.id||b!=tool||!tool)return;
        }
        if(!w.notebook.job.active())following=false;
        showResult=result.complete&&!cursor.placed();
        if(auto p=w.survival.inv.find(result.id)){
            a=result.id;
            if(result.complete)cursor.target={p->item};
            else if(following){cursor.target.from=-1;job.steps[job.done.size()]=cursor;}
            if(!w.survival.inv.find(b))b=0;
        }
    }
};
}
