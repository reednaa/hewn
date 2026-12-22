#pragma once
#include "WorkSession.hpp"
#include <cctype>

namespace sw::work {
struct Bench {
    bool open=false,following=false,showResult=false;
    Book* book=nullptr;
    std::string key,filter,status,guideTitle;
    std::vector<std::string> visible;
    Design draft;
    // Add step records the current operation immediately. Save should only
    // append another step if the player changed it after the last addition.
    bool recorded=false;
    Step previous;
    bool alreadyAdded()const{
        if(!recorded||draft.steps.empty())return false;
        auto same=[](const Role& a,const Role& b){
            return a.kind==b.kind&&a.from==b.from&&a.length==b.length&&a.diameter==b.diameter&&
                a.tolerance==b.tolerance&&a.sharp==b.sharp&&a.substance==b.substance;
        };
        const auto& p=previous;
        const auto& s=cursor;
        return s.op==p.op&&same(s.target,p.target)&&same(s.tool,p.tool)&&s.effort==p.effort&&
            s.goal==p.goal&&s.side==p.side&&s.strands==p.strands&&s.include==p.include&&
            simd_all(s.at==p.at)&&simd_all(s.angles==p.angles)&&simd_all(s.grip==p.grip);
    }
    Design proposal()const{
        Design d=draft;
        if(!alreadyAdded())d.steps.push_back(cursor);
        return d;
    }
    Step cursor;
    uint64_t a=0,b=0;
    V3 orbit{};
    float zoom=1;
    ArtifactRef preview;
    Frame view;
    Extents frame;
    float scale=1;
    std::string detail;
    int motion=1;
    static constexpr const char* modes[]={"","Swing","Thrust","Scrape","Scoop","Draw"};
    static constexpr float x=489,y=257,width=384,height=225;
    static constexpr int rows=8;
    struct Ingredient {Item kind; uint64_t id;};
    std::vector<Ingredient> inputs;
    bool grouped()const{return cursor.op==Op::Guide||cursor.op==Op::Basket;}
    bool multiPass()const{return following&&(cursor.op==Op::Scrape||cursor.op==Op::Grind);}
    void gather(const Inventory& inv){
        inputs.clear();
        if(!grouped())return;
        auto basket=cursor.op==Op::Basket;
        auto& cost=basket?Storage::cost():recipeFor(cursor.target.kind)->inputs;
        auto parts=basket?Stock{}:inv.ingredients(cursor.target.kind);
        for(auto s:cost){
            auto group=parts.empty()?inv.of(s.item):workshop::of(parts,s.item);
            for(int i=0;i<s.count;++i)inputs.push_back({s.item,i<int(group.size())?group[i]->id:0});
        }
    }
    Stock chosen(const Inventory& inv)const{
        Stock stock;
        for(auto& part:inputs)stock.push_back(inv.find(part.id));
        return stock;
    }
    void seatHead(const Inventory& inv){
        if(cursor.op!=Op::Bind||(following&&key!="field.hatchet@1"))return;
        auto handle=inv.find(a),head=inv.find(b);
        if(!handle||!head||handle->item!=Item::Stick||head->item!=Item::Stone)return;
        // Start with coincident contact points on the two actual skins.
        // The player can still slide, rotate or reverse the head.
        auto mount=rotation(cursor.angles);
        auto pin=nearest(*handle,Y*(handle->length*.37f)+X*(handle->diameter*.66f));
        auto seat=nearest(*head,inversePoint(mount,-X*head->length));
        cursor.at=pin-mount.direction(seat);
        cursor.grip=-Y*handle->length*.37f;
    }
    bool assign(World& w,int index,ArtifactRef object,Item standIn=Item::Count){
        if(showResult){status="Choose the next action first";return false;}
        if(grouped()){
            if(!object||index<0||index>=int(inputs.size())||inputs[index].kind!=object->item){
                status="Match the material shown in the slot";return false;
            }
            for(auto& part:inputs)if(part.id==object->id){std::swap(part.id,inputs[index].id);return true;}
            inputs[index].id=object->id;status="Material replaced";return true;
        }
        if(index<0||index>int(cursor.needsTool()))return false;
        auto& role=index?cursor.tool:cursor.target;
        auto& id=index?b:a;
        if(object){
            if(cursor.needsTool()&&object->id==(index?a:b)){
                status="Use two different pieces";return false;
            }
            if(following){
                auto& job=w.notebook.job;
                if(job.choose(w.survival.inv,role,object->id)!=object){
                    status=role.from>=0?"This slot uses an earlier result":role.sharp?"Choose a matching sharp edge":
                        std::string("Choose a fitting ")+itemName(role.kind);
                    return false;
                }
                (index?job.tool:job.target)=object->id;
            }else {role={object->item};role.substance=Role::match(*object);}
            id=object->id;
            seatHead(w.survival.inv);
        }else{
            if(following||!validItem(standIn)){status="Use real materials when following a recipe";return false;}
            role={standIn};placeholder(index,0);
        }
        status.clear();return true;
    }
    void operation(World& w,Op op){
        auto& inv=w.survival.inv;
        auto first=inv.find(a),second=inv.find(b);
        if(following){following=false;w.notebook.job={};}
        inputs.clear();showResult=false;status.clear();
        Step s{op,cursor.target,cursor.tool};
        if(first&&first->item!=s.target.kind)s.target={first->item};
        if(second&&second->item!=s.tool.kind)s.tool={second->item};
        if(s.target.from>=int(draft.steps.size()))s.target.from=-1;
        if(s.tool.from>=int(draft.steps.size()))s.tool.from=-1;
        if(op==Op::Strike){s.at.x=.19f;s.effort=24;}
        if(op==Op::Scrape||op==Op::Grind){s.at=Y*.45f;s.angles.z=.29f;s.effort=18;}
        if(op==Op::Bind){s.at=Y*(first?.37f*first->length:.24f);s.angles.z=-pi*.5f;}
        if(op==Op::Weave)s.at=X*.32f;
        if(op==Op::Place)s.side=1;
        if(op==Op::Twist||op==Op::String||op==Op::Weave){
            Item kind=op==Op::Twist?Item::Fibre:Item::Stick;
            s.target=s.tool={kind};
            if(!first||first->item!=kind)a=0;
            if(!second||second->item!=kind)b=0;
        }
        if(!s.needsTool()){b=0;s.tool={};}
        if(!a&&s.target.from<0&&!s.target.length)if(auto p=w.notebook.job.choose(inv,s.target,0,b))a=p->id;
        if(s.needsTool()&&!b&&s.tool.from<0&&!s.tool.length){
            if(auto p=w.notebook.job.choose(inv,s.tool,0,a))b=p->id;
        }
        if(auto obj=inv.find(a))s.target.substance=Role::match(*obj);
        if(auto obj=inv.find(b))s.tool.substance=Role::match(*obj);
        cursor=s;seatHead(inv);
    }
    void fresh(World& w,ArtifactRef object={}){
        draft={};recorded=false;following=false;w.notebook.job={};cursor={};
        a=object?object->id:0;b=0;zoom=1;orbit={};open=true;
        auto kind=object?object->item:Item::Stone;
        operation(w,kind==Item::Fibre?Op::Twist:kind==Item::Stick?Op::Scrape:
            kind==Item::Log?Op::Place:kind==Item::Assembly?Op::Unbind:Op::Strike);
        refresh(w);
    }
    void list(){
        visible.clear();
        auto lower=[](std::string s){for(char& c:s)c=char(tolower((unsigned char)c));return s;};
        if(!book)return;
        for(auto& [k,d]:book->entries)
            if(k!="field.Axe@1"&&k!="field.Pick@1"&&lower(d.name+" "+d.author+" "+d.collection+" "+d.description).find(lower(filter))!=std::string::npos)
                visible.push_back(k);
        // Keep the two-stone introduction and its follow-ups together.
        constexpr const char* firstGuides[]={"field.Stone@1","field.stake@1","field.Cord@1","field.hatchet@1"};
        auto next=visible.begin();
        for(auto starter:firstGuides){
            auto it=std::find(next,visible.end(),starter);
            if(it!=visible.end()){std::rotate(next,it,it+1);++next;}
        }
        if(std::find(visible.begin(),visible.end(),key)==visible.end())key=visible.empty()?"":visible.front();
    }
    int current()const{return int(std::find(visible.begin(),visible.end(),key)-visible.begin());}
    int first()const{return current()/rows*rows;}
    void browse(int delta){
        int count=int(visible.size());
        if(count)key=visible[((current()+delta)%count+count)%count];
    }
    void stage(World& w){
        showResult=false;
        auto& j=w.notebook.job;
        if(!j.active()){following=false;return;}
        following=true;
        cursor=j.steps[j.done.size()];
        auto& inv=w.survival.inv;
        gather(inv);
        if(grouped()){a=b=0;return;}
        auto p=j.choose(inv,cursor.target,j.target);
        auto q=cursor.needsTool()?j.choose(inv,cursor.tool,j.tool,p?p->id:0):ArtifactRef{};
        a=p?p->id:0;b=q?q->id:0;seatHead(inv);
    }
    void show(World& w,ArtifactRef selected={}){
        open=true;list();
        auto& inv=w.survival.inv;
        if(w.notebook.job.active()){
            if(!following)stage(w);
            else if(grouped()){
                for(auto& part:inputs)if(!inv.find(part.id)){gather(inv);break;}
            }else if(!inv.find(a)||(cursor.needsTool()&&!inv.find(b)))stage(w);
        }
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
        if(showResult)fresh(w,w.survival.inv.find(a));
        if(cursor.op==Op::Guide||cursor.op==Op::Basket){
            status="Drag a material into a matching slot";return;
        }
        auto& inv=w.survival.inv;
        auto& id=second?b:a;
        Stock options=inv.stock();
        if(inv.hauled())options.push_back(inv.hauled());
        if(options.empty())return;
        auto it=std::find(options.begin(),options.end(),inv.find(id));
        int count=int(options.size());
        int i=it==options.end()?(delta>0?-1:0):int(it-options.begin());
        for(int step=1;step<=count;++step){
            auto obj=options[(i+delta*step+count)%count];
            if(assign(w,second,obj))break;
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
        m->diameter=r.diameter>0?r.diameter:r.kind==Item::Stone?.076f:.04f;
        if(r.kind==Item::Stone){
            RNG rock{817};
            m->shape.stone(rock,{},V3{m->diameter,m->length,m->diameter}*.5f,0x799fae);
        }else m->shape.rod(-Y*m->length*.5f,Y*m->length*.5f,m->diameter*.5f,m->diameter*.4f,8,0x648f91,Handle);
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
        if(showResult){
            rigid(model,input->shape,{});
            if(simd_length_squared(cursor.grip)>0)
                model.box(cursor.grip,X*.008f,Y*.008f,Z*.008f,0xa8ffcf,Handle);
        }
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
            if(cursor.op==Op::Twist){
                auto strand=u?u:mock(cursor.tool);
                rigid(model,strand->shape,rotation({},X*(input->diameter+strand->diameter)));
            }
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
                if(w.actions.estimates&&input->matter.iron){
                    Forging(*input,u.get(),cursor).draw(model,*input);
                    for(auto& v:model.v)if((v.attrs&255)==Steel)
                        v.albedo=mixColor(v.albedo,0xff792c,smooth(540,1200,input->matter.temperature));
                }else if(w.actions.estimates){
                    auto method=cursor.op==Op::Scrape?Method::Scrape:Method::Strike;
                    auto cut=fracture(*input,input->shape,n,d,method);
                    float r=std::clamp(input->diameter*.007f,.00022f,.0016f);
                    for(auto& seam:cut.seams)model.rod(seam.p,seam.q,r,r,5,0xffffff,ContactLine);
                    auto offset=std::min(input->diameter*.16f,.002f*sqrtf(cursor.effort));
                    auto shadow=fracture(*input,input->shape,n,d+(cursor.side?offset:-offset),method);
                    for(auto& seam:shadow.seams){
                        auto a=seam.p,b=seam.q;
                        int count=std::clamp(int(simd_distance(a,b)/(r*6)),1,16);
                        for(int k=0;k<count;++k)
                            model.rod(blend(a,b,float(k)/count),blend(a,b,(k+.53f)/count),r*.61f,r*.61f,4,0xd2dce1,DamageLine);
                    }
                }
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
        detail="Drag materials here or plan with models";
        if(!showResult&&cursor.op==Op::Guide){
            if(auto r=recipeFor(cursor.target.kind)){
                detail=r->action;
                auto stock=chosen(inv);
                Inventory trial=inv;
                for(auto i=stock.rbegin();i!=stock.rend();++i)if(*i)trial.prefer((*i)->id);
                auto pieces=trial.reason(cursor.target.kind,true).empty()&&cursor.target.kind!=Item::Stone?
                    fabricate(cursor.target.kind,stock):Stock{};
                if(!pieces.empty()){
                    output->shape={};
                    rigid(output->shape,pieces.front()->shape,combined(rotation(-X*.157f),view));
                }
            }
        }else if(t){
            auto m=measure(*t);
            char buf[128];
            snprintf(buf,sizeof(buf),"%.1f cm long    %.1f mm tip    %.0f deg edge    %.2f kg m2",t->length*100,m.tip*1000,m.wedge*180/pi,m.inertia);
            detail=buf;
            if(t->matter.iron)detail=std::to_string(int(t->matter.temperature))+" °C    /    "+
                std::to_string(int(m.size.x*1000))+" × "+std::to_string(int(m.size.y*1000))+" × "+
                std::to_string(int(m.size.z*1000))+" mm";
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
        if(showResult&&!grip)return;
        auto obj=w.survival.inv.find(a);
        if(!obj)obj=mock(cursor.target);
        auto box=bounds(obj->shape);
        auto mid=frame.mid();
        V2 pixel=(pos-V2{x+width*.5f,y+height*.5f})/scale;
        V3 q=mid+X*pixel.x-Y*pixel.y;
        if(!grip&&(cursor.op==Op::Bind||cursor.op==Op::Weave||cursor.placed())){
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
        status.clear();
        if(grip)cursor.grip=nearest(*obj,at);
        else if(cursor.op==Op::Weave)cursor.at=X*at.x;
        else if(cursor.placed()||cursor.op==Op::Bind)cursor.at=at;
        else cursor.at=(at-box.mid())/simd_max(box.size(),V3{.00001f,.00001f,.00001f});
    }
    void edit(World& w,bool resume){
        showResult=false;
        if(!book||key.empty())return;
        auto& d=book->entries.at(key);
        guideTitle=d.name;orbit={};zoom=1;recorded=false;
        if(resume){
            draft={};w.notebook.job.start(book->plan(key));stage(w);status.clear();
        }else{
            w.notebook.job={};
            following=false;draft=d;cursor=draft.steps.back();draft.steps.pop_back();
            a=b=0;gather(w.survival.inv);status="Editing a copy. Save to keep your changes.";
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
        draft.steps.push_back(s);recorded=true;previous=cursor;status="Step added. Set up the next step or save.";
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
        draft={};recorded=false;draft.steps=steps;cursor=steps.back();draft.steps.pop_back();
        following=false;showResult=false;gather(w.survival.inv);
        status="History captured. Save to keep these steps.";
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
            if(grouped()){
                for(auto& part:inputs)if(!w.survival.inv.find(part.id)){
                    status=std::string("Missing ")+itemName(part.kind);return;
                }
            }else if(!w.survival.inv.find(a)||(cursor.needsTool()&&!w.survival.inv.find(b))){
                status="Fill the slots with real materials first";return;
            }
            result=perform(w,eye,cursor,a,b,following,grouped()?chosen(w.survival.inv):Stock{});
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
        if(result.complete&&cursor.op==Op::Basket){
            gather(w.survival.inv);status="Basket placed. Open it to store items.";
        }
        showResult=result.complete&&!cursor.placed()&&result.id;
        if(auto p=w.survival.inv.find(result.id)){
            a=result.id;
            if(result.complete){
                if(p->matter.iron&&!following&&cursor.op<=Op::Grind){
                    showResult=false;status.clear();
                }else status=result.message=="Work complete"?specimenName(*p)+" ready":result.message;
            }
            else if(following){cursor.target.from=-1;job.steps[job.done.size()]=cursor;}
            if(!w.survival.inv.find(b))b=0;
        }
    }
};
}
