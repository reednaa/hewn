#include "Session.hpp"
#include "Expedition.hpp"
#include <cassert>

using namespace sw;

// A test flume in a generated valley. Only the trial executable prepares
// the bed, fills the headpond and ties the test timbers. All motion and
// breakage after the first frame go through World::step.
static Eye flume(Session& game){
    auto seed=game.options.worldSeed;
    auto fresh=std::make_unique<World>();
    auto g=std::make_shared<WorldGenerator>(seed);
    g->generate();
    for(int j=0;j<g->N;j++)for(int i=0;i<g->N;i++){
        float x=.5f*i-120,z=.5f*j-120;
        float& y=g->elevation[j*g->N+i];
        float bank=smooth(.69f,1.5f,fabsf(x));
        float bed=.24f+.014f*z+.91f*bank+.9f*smooth(10,12,fabsf(z));
        y=blend(bed,y,smooth(0,6,std::max(fabsf(x)-3,fabsf(z)-12)));
    }
    fresh->terrain=g;fresh->build();
    auto& w=*fresh;
    auto& h=w.housing;
    auto& f=w.water;
    w.spawn=Eye{{2.6f,2.27f,-3.18f}};
    w.spawn.lookAt(V3{0,.52f,.38f});
    // Posts either side, then individual hand-tied horizontal timbers.
    int sequence=0;
    auto stock=[&](Item item){
        return forage::grow(item,specimenId(0x123a772adc474909ULL,++sequence),0);
    };
    for(int side:{-1,1}){
        work::Joint j;
        j.member=stock(Item::Log);
        V2 p={.79f*side,-.075f};
        j.pin=up(p,w.ground(p.x,p.y)-.22f);
        j.pose.origin=j.pin+Y*(.5f*j.member->length);
        j.capacity=1.35e6f*sq(j.member->diameter);
        h.structure.nodes.push_back(j);
    }
    float y=.229f;
    for(int i=0;i<10;i++){
        work::Joint j;
        j.member=stock(Item::Log);
        j.pose=shaping::along(V3{0,y,0},X,Z);
        auto& parent=h.structure.nodes[i%2];
        j.parent=parent.member->id;
        j.bearing=h.structure.nodes[1-i%2].member->id;
        j.pin=V3{parent.pin.x,y,0};j.rest=V3{-parent.pin.x,y,0};
        Inventory bag;
        assert(bag.put(stock(Item::Fibre))&&bag.put(stock(Item::Fibre))&&bag.craft(Item::Cord));
        j.cord=bag.find(Item::Cord);
        j.capacity=work::strength(*j.cord,work::wrapRadius(*j.member,*parent.member));
        if(j.capacity<=0)throw std::runtime_error("Cord too short");
        h.structure.nodes.push_back(j);
        y+=.067f;
    }
    h.restoreFrame();
    for(int i=0;i<f.count;i++){
        V2 p=f.position(i);
        if(fabsf(p.x)>3||fabsf(p.y)>11)continue;
        auto& c=f.cells[i];
        float stage=.29f+smooth(1.6f,3.9f,p.y)*.77f;
        c.depth=std::max(0.f,stage-c.bed);
    }
    f.refresh();f.initial=f.volume();
    game.world=std::move(w);
    game.renderer.upload(game.world);
    return game.world.spawn;
}

int main(int argc,char** argv){@autoreleasepool {
    try{
        Options opt(argc,argv);
        auto game=std::make_unique<Session>(opt);
        auto& s=*game;
        auto& w=s.world;
        s.ui.locked=true;
        auto target=s.renderer.texture(opt.width,opt.height,Renderer::pixel,true);
        int frames=0;
        auto draw=[&](Eye eye,int i){@autoreleasepool {
            s.time=i/30.f;
            auto cmd=s.renderer.render(w,eye,s.time,target,opt.hud?&s.ui:nullptr);
            [cmd commit];[cmd waitUntilCompleted];
            if(cmd.error)throw std::runtime_error(cmd.error.localizedDescription.UTF8String);
            if(opt.raw=="-"){
                auto pixels=s.renderer.read(target);
                if(fwrite(pixels.data(),1,pixels.size(),stdout)!=pixels.size())throw std::runtime_error("Video write failed");
            }
            if(!opt.output.empty()&&frames%30==0)
                s.renderer.png(target,(opt.output+"-"+std::to_string(frames/30)+".png").c_str());
            ++frames;
        }};
        if(opt.shot=="expedition"){
            sw::trial::Expedition run(w);
            if(!run.axe(draw))throw std::runtime_error("Could not complete the axe");
            for(int k=0;k<40;k++){
                run.e.pitch=blend(run.e.pitch,-.19f,.082f);
                w.step(run.e,1./30.);draw(run.e,++run.frames);
            }
            fprintf(stderr,"Axe made from %zu sites %.2fm in %.2fs\n",run.visited.size(),run.metres,frames/30.f);
        }else if(opt.shot=="dam"){
            auto e=flume(s);
            auto& f=w.water;
            size_t members=w.housing.structure.nodes.size();
            for(int i=0;i<opt.frames;i++){
                if(i%15==0)fprintf(stderr,"%.1fs %zu members. Upstream %.3f, downstream %.3f m\n",i/30.,w.housing.structure.nodes.size(),
                    f.cells[f.id({.25f,.25f})].depth,f.cells[f.id({.25f,-2.25f})].depth);
                w.step(e,1./60.);w.step(e,1./60.);
                draw(e,i);
            }
            assert(f.conserved()&&w.housing.structure.nodes.size()<members);
        }else if(opt.shot=="slots"){
            auto e=w.spawn;
            s.save();
            assert(std::filesystem::exists(s.file()));
            auto file=s.file();
            s.switchTo(1);assert(!w.terrain&&w.scene==1);
            s.changeWorld(0,3);assert(w.terrain&&simd_equal(s.player.p,e.p));
            s.valley(opt.worldSeed);assert(s.file()!=file);
            s.valley(0,file);assert(w.terrain->seed==opt.worldSeed&&s.file()==file);
            s.restore();draw(s.player,0);
            fprintf(stderr,"Loaded %s after a classic landscape and second valley\n",file.c_str());
        }else{
            auto& h=w.housing;
            auto e=w.spawn;
            if(opt.shot=="build"){
                int k=w.survival.nearest(e.p,Item::Stick);
                auto& items=w.survival.nodes[k].objects;
                auto a=items.back();items.pop_back();
                w.survival.restore(w);
                assert(w.survival.inv.put(a));
                w.actions.buildMode(w);h.freeBuild=true;h.fit=Housing::Embed;
                e.pitch=-.78f;
                for(int i=0;i<opt.frames;i++){
                    if(i==36||i==122)assert(w.actions.build(w,e,false));
                    if(i==37||i==123){w.actions.buildMode(w);e.lookAt(h.structure.nodes.front().pose.origin);}
                    if(i==78){
                        w.actions.buildMode(w);h.freeBuild=true;
                        assert(w.actions.build(w,e,true)&&w.survival.inv.find(a->id)==a);
                    }
                    if(i>78&&i<120){e.pitch=blend(e.pitch,-.74f,.22f);e.yaw+=.007f;}
                    w.step(e,1./30);draw(e,i);
                }
            }else{
                Walker walker;
                for(int i=0;i<opt.frames;i++){
                    float t=i/float(opt.frames);
                    e.yaw=w.spawn.yaw+.42f*sinf(t*tau);
                    walker.advance(w,e,{0,1},false,false,1.f/30);
                    w.step(e,1./30);draw(e,i);
                }
                fprintf(stderr,"Displacement %.2fm. Pages streamed %d\n",simd_distance(e.p.xz,w.spawn.p.xz),s.renderer.valleyDraw.manager.completed);
            }
        }
    }catch(const std::exception& e){fprintf(stderr,"Field test failed %s\n",e.what());return 1;}
    return 0;
}}
