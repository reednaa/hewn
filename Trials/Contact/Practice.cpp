#include "Exhibit.hpp"
#include "Archive.hpp"
#include "Walker.hpp"
#include <cassert>
#include <cstdio>

using namespace sw;

// Practice saves use the normal acquisition route. Test a real swing
// after loading a fresh instance, leaving the supplied save untouched.
int main(){
    struct Lesson {const char* name;const char* shot;Impact face;};
    for(auto lesson:{Lesson{"Practice","practice",Impact::Tree},
                     Lesson{"Quarry","knap",Impact::Rock},
                     Lesson{"Shelter","ruin",Impact::House},
                     Lesson{"Pick","pickwood",Impact::Tree},
                     Lesson{"Bough","bough",Impact::Flight},
                     Lesson{"Grass","grasscut",Impact::Flight}}){
        bool grass=std::string_view(lesson.shot)=="grasscut";
        bool leaf=std::string_view(lesson.shot)=="bough";
        auto w=std::make_unique<World>();w->style=BedStyle::Voronoi;w->build();
        Exhibit e;
        auto eye=e.animate(*w,lesson.shot,0,1.f/30);
        if(ImpactStudy::has(lesson.shot))eye=e.impact.player;
        auto data=archive::capture(*w,eye,0);
        w.reset();
        auto b=std::make_unique<World>();b->style=BedStyle::Voronoi;b->build();
        float time=0;
        archive::resume(*b,eye,time,data);
        assert(time==0&&data==archive::capture(*b,eye,time));
        Walker walker;
        for(int i=0;i<60;i++){
            walker.advance(*b,eye,{},false,grass||lesson.face==Impact::Rock,1.f/60);
            b->step(eye,1./60.);
        }
        FieldRun f(*b);f.eye=eye;
        auto predicted=f.forecast(eye);
        if(!grass&&!leaf)assert(predicted.valid()&&predicted.surface==lesson.face);
        int cuts=b->meadow.cuts;
        size_t before=b->forest.debris.chips.size();
        f.chop();
        auto chips=b->forest.debris.chips.size()-before;
        if(grass)assert(b->meadow.cuts>cuts&&b->meadow.conserved());
        else if(leaf){
            auto& d=b->forest.debris.chips;
            assert(std::any_of(d.begin()+before,d.end(),[](const auto& c){return c.foliage;}));
        }else assert(chips>0);
        if(lesson.face==Impact::Rock)assert(b->actions.edge.loss>0);
        archive::store(std::string("Output/Field/")+lesson.name+".subw",data);
        printf("%s, %zu bytes, %zu detached fragments, %d severed stems\n",lesson.name,data.size(),chips,b->meadow.cuts-cuts);
    }
}
