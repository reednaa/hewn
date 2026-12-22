// Produce a shareable field example, load it without built-in guides and
// reconstruct the hinge in each landscape using only local specimens.
#include "RecipeFiles.hpp"
#include "Workbench.hpp"
#include "FieldRun.hpp"
#include "Archive.hpp"
#include <cassert>
using namespace sw;

int main(){@autoreleasepool{
    using namespace sw::work;
    Book local=starters();
    Step include{Op::Include};
    include.include="field.Cord@1";
    Step post{Op::Place,{Item::Stick,.6f}};
    post.at=Y*.295f;
    Step arm{Op::Hinge,{Item::Stick,.68f}};
    arm.at=post.at+X*.22f;arm.angles.z=sw::pi*.5f;
    Design gate{"examples.latch","Pivoting crossbar","A low swinging bar on a single post","Subw","Camp","",1,{include,post,arm}};
    local.entries.emplace(gate.key(),gate);
    auto file="Output/Field/Camp.subwrecipes";
    auto package=local.subset({gate.key()});
    files::write(file,package);
    auto fresh=files::read(file);
    assert(fresh.entries.size()==2);
    for(int scene=0;scene<3;++scene){
        auto world=std::make_unique<World>();
        auto& w=*world;
        w.scene=scene;w.style=BedStyle::Voronoi;w.build();
        FieldRun f(w);f.start();
        auto eye=f.buildingView();
        auto& job=w.notebook.job;
        job.start(fresh.plan(gate.key()));
        while(job.active()){
            auto step=job.steps[job.done.size()];
            auto result=perform(w,eye,step,0,0,true);
            if(!result.complete)fprintf(stderr,"scene %d %s: %s\n",scene,verb(step.op),result.message.c_str());
            assert(result.complete);
        }
        auto& h=w.housing;
        assert(h.structure.nodes.size()==2);
        auto& joint=h.structure.nodes.back();
        assert(joint.hinge&&joint.parent==h.structure.nodes[0].member->id&&joint.cord);
        eye.lookAt(joint.pose.origin);
        assert(h.doorNear(eye)&&h.toggleDoor(eye)&&joint.open);
        printf("Scene %d / %d mg of timber / %.1f N load on the hinge\n",scene,int(joint.member->milligrams()),joint.load);
    }
}}
