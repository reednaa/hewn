#include "Workbench.hpp"
#include "Archive.hpp"
#include "FieldRun.hpp"
#include <cassert>
#include <cstdio>
using namespace sw;
using namespace sw::work;
static std::unique_ptr<World> world(int scene=0){
    auto p=std::make_unique<World>();
    p->scene=scene;p->style=BedStyle::Joined;p->build();
    return p;
}
int main(){
    auto p=world();
    auto& w=*p;
    FieldRun run(w);run.start();
    auto& bag=w.survival.inv;
    auto original=stockMilligrams(bag.stock());
    auto stones=bag.of(Item::Stone);
    auto id=stones[0]->id;
    auto eye=run.buildingView();
    Step strike{Op::Strike};
    strike.at.x=.19f;strike.effort=24;
    assert(!perform(w,eye,strike,id,id).changed);
    strike.at.x=2;assert(!perform(w,eye,strike,id,stones[1]->id).changed);
    strike.at.x=.19f;
    auto hit=perform(w,eye,strike,id,stones[1]->id);
    assert(hit.complete&&!bag.find(id));
    auto edge=bag.find(hit.id);
    assert(edge->item==Item::Stone&&containsId(edge,id)&&!bag.put(stones[0]));
    printf("Worked stone %lld mg, wedge %.2f rad\n",edge->milligrams(),measure(*edge).wedge);
    assert(measure(*edge).sharp());
    auto stick=bag.find(Item::Stick);
    auto radius=measure(*stick).tip;
    Step shave{Op::Scrape,{Item::Stick},{Item::Stone}};
    shave.effort=18;
    auto before=stick;
    for(int i=0;i<12;i++){
        shave.angles={0,-i*sw::pi*.5f,.23f};
        auto change=perform(w,eye,shave,stick->id,edge->id);
        if(!change.changed)fprintf(stderr,"%s\n",change.message.c_str());
        assert(change.changed);
        stick=bag.find(change.id);
        assert(stick&&stockMilligrams(bag.stock())==original);
    }
    printf("Point %.3f -> %.3f mm, %zu retained pieces\n",radius*1000,measure(*stick).tip*1000,bag.stock().size());
    assert(measure(*stick).tip<radius&&containsId(stick,before->id));
    auto learned=w.notebook.learn(stick->id);
    assert(learned.size()==13&&learned.back().tool.from==0);
    auto& job=w.notebook.job;
    job.start(learned);
    auto& notes=w.notebook;
    assert(notes.history.size()==26);
    // Follow a full design with the same staged inputs as the AppKit view.
    {
        auto play=world();
        FieldRun field(*play);field.start();
        auto& inv=play->survival.inv;
        auto weight=stockMilligrams(inv.stock());
        Book book=starters();
        Bench bench;
        bench.book=&book;
        bench.guide(*play,"Stone");
        auto& task=play->notebook.job;
        auto rock=inv.find(bench.a);
        auto hammer=inv.find(bench.b);
        auto weak=separate(rock,hammer,X,0,.001f);
        assert(weak&&weak.pieces.size()==1&&weak.pieces[0]->damageWork>0&&!rock->damageWork);
        bench.apply(*play,field.eye);
        assert(!task.active()&&measure(*inv.find(bench.a)).sharp());
        bench.guide(*play,"stake");
        auto blank=inv.find(bench.a);
        bench.apply(*play,field.eye,true);
        if(task.active())fprintf(stderr,"Stopped at %zu: %s\n",task.done.size(),bench.status.c_str());
        assert(!task.active()&&task.done.size()==12);
        assert(measure(*inv.find(bench.a)).tip<measure(*blank).tip);
        bench.learn(*play);
        assert(bench.draft.steps.size()==12);
        bench.guide(*play,"screen");
        bench.cursor.at.x=4;
        bench.apply(*play,field.eye);
        assert(task.active()&&inv.count(Item::Fibre)==8);
        bench.cursor.at.x=.32f;
        bench.apply(*play,field.eye);
        assert(!task.active()&&inv.find(bench.a)->parts.size()==8);
        assert(inv.count(Item::Fibre)==2&&stockMilligrams(inv.stock())==weight);
        assert(play->actions.unlash(*play,inv.find(bench.a)));
        assert(inv.count(Item::Fibre)==8&&stockMilligrams(inv.stock())==weight);
    }
    auto other=world(1);
    FieldRun route(*other);route.start();
    other->notebook.job.start(learned);
    auto copied=perform(*other,route.eye,learned.front(),0,0,true);
    assert(copied.changed);
    auto next=perform(*other,route.eye,learned[1],0,0,true);
    assert(next.changed);
    Step twist{Op::Twist,{Item::Fibre},{Item::Fibre}};
    assert(perform(w,eye,twist).complete);
    auto shaft=bag.of(Item::Stick);
    auto handle=*std::find_if(shaft.begin(),shaft.end(),[&](auto& a){return a->shape.treeId!=0;});
    Step bind{Op::Bind,{Item::Stick},{Item::Stone}};
    bind.at=Y*(handle->length*.37f)+X*.032f;bind.angles.z=-sw::pi*.5f;
    bind.grip=-Y*handle->length*.37f;
    auto made=perform(w,eye,bind,handle->id,edge->id);
    if(!made.complete)fprintf(stderr,"bind: %s\n",made.message.c_str());
    assert(made.complete);
    auto joint=bag.find(made.id);
    assert(joint->parts.size()==3&&joint->jointLimit>0&&stockMilligrams(bag.stock())==original);
    auto tiedSteps=w.notebook.learn(joint->id);
    assert(tiedSteps.size()==3&&tiedSteps[1].op==Op::Twist&&tiedSteps.back().op==Op::Bind);
    assert(w.actions.useObject(w,joint,Motion::Swing,joint->grip));
    assert(!w.actions.edge.samples.empty());
    auto& blade=w.actions.edge;
    auto stoneVertex=std::find_if(blade.flakes.begin(),blade.flakes.end(),[](int v){return v>=0;});
    assert(stoneVertex!=blade.flakes.end());
    WoodImpact contact;
    contact.energy=40;contact.motion=X*4;contact.normal=-X;
    contact.flake=*stoneVertex;
    EdgeContact load(blade,contact,Item::Assembly);
    int loss=load.abrade(w,contact,Item::Assembly,6.e7f,40);
    joint=bag.find(joint->id);
    assert(loss>0&&joint->parts[1]->edgeLoss()==loss);
    assert(stockMilligrams(bag.stock())+loss==original);
    w.actions.mount(w);
    auto bytes=archive::capture(w,eye,1);
    auto loaded=world();float time;
    archive::resume(*loaded,eye,time,bytes);
    assert(archive::capture(*loaded,eye,time)==bytes);
    assert(loaded->notebook.job.steps.size()==learned.size());
    assert(w.actions.unlash(w,joint)&&bag.find(edge->id)->wear>0);
    assert(perform(w,eye,twist).complete);

    Step place{Op::Place,{Item::Stick}};
    place.at=Y*handle->length*.5f;
    auto placed=perform(w,eye,place,handle->id);
    if(!placed.complete)fprintf(stderr,"place: %s\n",placed.message.c_str());
    assert(placed.complete);
    auto& h=w.housing;
    auto base=h.structure.nodes[0];
    Step gate{Op::Hinge,{Item::Stick}};
    gate.angles.z=sw::pi*.5f;gate.at=base.pose.origin-job.site+X*.23f;
    auto attach=perform(w,eye,gate,stick->id);
    if(!attach.complete)fprintf(stderr,"hinge: %s\n",attach.message.c_str());
    assert(attach.complete);
    auto file=archive::capture(w,eye,1);
    loaded=world();
    archive::resume(*loaded,eye,time,file);
    assert(archive::capture(*loaded,eye,time)==file&&loaded->housing.structure.nodes.size()==2);
    h.structure.nodes[0].damage=1.e7f;
    h.settleFrame(w);
    assert(h.structure.nodes.empty());
    for(int scene=0;scene<3;scene++){
        auto valley=world(scene);
        FieldRun builder(*valley);
        // Exercise the public guides from a fresh kit, then actually swing
        // the result at a trunk through the same contact path as the player.
        builder.start();
        auto guides=starters();
        Bench bench;bench.book=&guides;
        for(auto guide:{"Stone","Cord","hatchet"}){
            bench.guide(*valley,guide);
            bench.apply(*valley,builder.eye);
            assert(!valley->notebook.job.active());
        }
        auto& bag=valley->survival.inv;
        auto hatchet=bag.find(bench.a);
        assert(hatchet&&hatchet->item==Item::Assembly);
        assert(valley->actions.useObject(*valley,hatchet,Motion::Swing,hatchet->grip));
        bool struck=false;
        for(int id=0;id<int(valley->forest.trees.size());id++)if(builder.aimBlow(id,0)){
            auto impact=builder.forecast(builder.eye);
            assert(impact.tree==id&&impact.energy>0);
            builder.chop();
            assert(bag.find(hatchet->id)->wear>hatchet->wear);
            struck=true;break;
        }
        assert(struck);
        auto at=builder.buildingView();
        auto& site=valley->notebook.job;
        site.start(starters().plan("field.frame@1"));
        for(auto step:site.steps){
            builder.collect(Item::Log,1);
            assert(perform(*valley,at,step,0,0,true).complete);
        }
        assert(!site.active()&&valley->housing.sheltered(site.site.xz));
        Bench capture;capture.cursor.op=Op::Place;capture.learn(*valley,at);
        assert(capture.draft.steps.size()+1==site.done.size());
        printf("Scene %d / %zu local rafters provide cover\n",scene,site.done.size());
    }
    puts("Working surfaces, binding, saved progress, placement, hinge and failure passed.");
}
