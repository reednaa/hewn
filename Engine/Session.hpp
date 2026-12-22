#pragma once
#include "Renderer.hpp"
#include "RecipeFiles.hpp"
#include "Practice.hpp"
#include "Walker.hpp"
#include <fstream>
#include <cstring>
#include <cstdlib>
#include <memory>
#include <numeric>
#include <stdexcept>

namespace sw {
struct Options {
    int width=1280,height=720, scene=0,style=int(BedStyle::Voronoi),frames=0,fps=30, benchmark=0, liveTest=0;
    float start=0,end=1;
    int look=3,inspect=0,island=1,aa=6;
    bool loop=false, study=false,cull=true,hud=false,tools=false;
    V3 sun{};
    std::string output, raw, shot="walk", report, resume, save;
    std::filesystem::path saveRoot="Saves";
    Options(int argc,char** argv){
        for(int i=1;i<argc;i++){
            std::string a=argv[i];
            auto next=[&]()->const char*{
                if(++i>=argc)throw std::runtime_error("Missing value after "+a);
                return argv[i];
            };
            if(a=="--size"){
                if(sscanf(next(),"%dx%d",&width,&height)!=2||width<64||height<64||width>4096||height>4096)
                    throw std::runtime_error("Invalid --size");
            }else if(a=="--aa"){
                std::string method=next();
                static const std::string modes[]={"off","fxaa","msaa","ssaa","taa","hybrid","ultra"};
                aa=int(std::find(std::begin(modes),std::end(modes),method)-std::begin(modes));
                if(aa>=7)throw std::runtime_error("Select off, fxaa, msaa, ssaa, taa, hybrid or ultra");
            }else if(a=="--sun"){
                float x,y,z;
                if(sscanf(next(),"%f,%f,%f",&x,&y,&z)!=3||y<=0||(x==0&&z==0))
                    throw std::runtime_error("Use --sun x,y,z");
                sun=unit(V3{x,y,z});
            }else if(a=="--shot")shot=next();
            else if(a=="--scene")scene=atoi(next());
            else if(a=="--look")look=atoi(next());
            else if(a=="--inspect")inspect=atoi(next());
            else if(a=="--island")island=atoi(next());
            else if(a=="--style")style=atoi(next());
            else if(a=="--time")start=atof(next());
            else if(a=="--end")end=atof(next());
            else if(a=="--frames")frames=atoi(next());
            else if(a=="--fps")fps=atoi(next());
            else if(a=="--png")output=next();
            else if(a=="--raw")raw=next();
            else if(a=="--resume")resume=next();
            else if(a=="--save")save=next();
            else if(a=="--save-dir")saveRoot=next();
            else if(a=="--bench")benchmark=atoi(next());
            else if(a=="--window-test")liveTest=atoi(next());
            else if(a=="--report")report=next();
            else if(a=="--tour")loop=true;
            else if(a=="--study")study=true;
            else if(a=="--tools")tools=true;
            else if(a=="--hud")hud=true;
            else if(a=="--no-cull")cull=false;
            else throw std::runtime_error("Unrecognised option "+a);
        }
        if(scene<0||scene>2||look<0||look>3||inspect<0||inspect>3||style<0||style>3||fps<1||fps>240||frames<0||benchmark<0||liveTest<0)
            throw std::runtime_error("Invalid scene, style or timing");
    }
    bool window()const{return output.empty()&&raw.empty()&&!benchmark;}
};
struct Times {
    std::vector<double> cpu, gpu, wall;
    std::string summary() const {
        std::string s;
        auto describe=[&](const char* name,std::vector<double> a){
            if(a.empty())return;
            std::sort(a.begin(),a.end());
            auto p=[&](double f){return a[std::min(a.size()-1,size_t(f*a.size()))];};
            char str[256];
            snprintf(str,sizeof(str),"%-12s   median %6.2f  p95 %6.2f  p99 %6.2f  max %7.2f  mean %6.2f ms\n",
                     name,p(.5),p(.95),p(.99),a.back(),std::accumulate(a.begin(),a.end(),0.)/a.size());
            s+=str;
        };
        describe("CPU",cpu);
        describe("GPU",gpu);
        describe("Wall",wall);
        return s;
    }
};
struct Session {
    World world;
    Exhibit exhibit;
    Renderer renderer;
    Options options;
    Interface ui;
    Walker walker;
    Eye player;
    float time=0;
    Times times;
    PlaySlots slots;
    work::Book library=work::starters();
    std::filesystem::path libraryPath()const{return options.saveRoot/"Library.subwrecipes";}
    bool libraryReadable=true;
    void saveLibrary(work::Book next){
        if(!libraryReadable)throw std::runtime_error("Move the unreadable library aside and reopen Subw");
        files::write(libraryPath(),next);
        library=std::move(next);
        ui.bench.list();
    }
    explicit Session(Options args):renderer(args.width,args.height,args.aa),options(args){
        if(options.resume.empty())load(options.scene);
        else load(options.scene,archive::load(options.resume));
        try{
            if(std::filesystem::exists(libraryPath()))library=files::merged(library,files::read(libraryPath()));
        }catch(const std::exception& e){libraryReadable=false;world.actions.flash(e.what());}
    }
    void load(int scene,const archive::Bytes& data={},int start=0,int destination=-1){
        double begin=seconds();
        auto next=std::make_unique<World>();
        next->scene=scene;
        next->study=options.study;
        next->island=options.island;
        next->style=BedStyle(options.style);
        next->build();
        if(options.sun.y>0)next->sun=options.sun;
        auto position=start?practiceStart(*next,start):next->camera(0);
        float clock=0;
        if(!data.empty()){
            archive::resume(*next,position,clock,data);
            bool trial=playModes[destination<0?slots.mode:destination].poweredTrial;
            if(!options.tools&&((next->meadow.mower.equipped&&!trial)||(next->tool.equipped&&
               (!next->tool.primitive||!next->survival.inv.has(next->actions.held)))))
                throw std::runtime_error("Open this save in the tools sandbox");
        }
        options.scene=scene;
        world=std::move(*next);
        time=clock;
        player=position;
        exhibit=Exhibit{};
        renderer.look=options.look;renderer.inspect=options.inspect;
        renderer.culling=options.cull;
        renderer.upload(world);
        ui={};ui.bench.book=&library;walker={};
        fprintf(stderr,"%s | scene %d | %dx%d | %d triangles | world %.2f s | Metal %.1f MiB\n",
              renderer.device.name.UTF8String,scene,options.width,options.height,
              renderer.triangles(),seconds()-begin,
              double(renderer.device.currentAllocatedSize)/1048576.);
    }
    std::filesystem::path file()const{
        std::string prefix=options.study?"study":options.tools?"tools":slots.prefix();
        return options.saveRoot/"v12"/(prefix+"-"+std::to_string(options.scene)+".subw");
    }
    void changeWorld(int mode,int scene){
        try{
            slots.select(mode,scene,world,player,time,[&](int id,const archive::Bytes& data,int start){
                load(id,data,start,mode);
            });
            const char* names[]={"Sea arch","Amber river","Twilight tarn"};
            if(mode&&scene==0)world.actions.flash(playModes[mode].hint,7.f);
            else world.actions.flash(names[scene]);
        }catch(const std::exception& e){world.actions.flash(e.what());}
    }
    void switchTo(int scene){
        if(scene!=options.scene)changeWorld(slots.mode,scene);
    }
    void save(){
        try{
            archive::store(file(),archive::capture(world,player,time));
            world.actions.flash("Landscape saved");
        }catch(const std::exception& e){world.actions.flash(e.what());}
    }
    void restore(){
        try{
            load(options.scene,archive::load(file()));
            world.actions.flash("Landscape restored");
        }catch(const std::exception& e){world.actions.flash(e.what());}
    }
    void changeAA(){
        static const char* modes[]={"Off","FXAA","4x MSAA","2x2 SSAA","Temporal","MSAA + Temporal","Ultra AA"};
        int target=(options.aa+1)%7;
        try{
            Renderer next(options.width,options.height,target);
            next.upload(world);
            next.culling=options.cull;next.look=renderer.look;next.inspect=renderer.inspect;
            renderer=std::move(next);
            options.aa=target;
            world.actions.flash(std::string("Anti-aliasing   ")+modes[target]);
        }catch(const std::exception&){world.actions.flash("AA mode unavailable");}
    }
    Eye viewSun(int i)const{
        if(i%3==0)return world.camera(0);
        if(i%3==1)return world.camera(.481f);
        float z=3.45f,x=world.path(z);
        return Eye{{x,world.height(x,z)+1.58f,z},0,-1.02f};
    }
    Eye view(float t)const{
        const auto& shot=options.shot;
        Eye eye=world.camera(t);
        if(shot=="survey"){
            int step=std::clamp(int(roundf(5*t)),0,5);
            if(step<3)return world.camera(step*.5f);
            if(step==3){eye=world.camera(1);eye.yaw+=pi;eye.pitch=.16f;return eye;}
            if(step==4){eye=world.camera(.76f);eye.pitch=-1.04f;return eye;}
            eye=world.camera(.53f);eye.pitch=-1.47f;
            return eye;
        }
        if(shot=="walk"||shot=="workshop")return eye;
        if(shot=="player")return player;
        if(shot=="macro"){
            float z=3.41f,x=world.path(z);
            eye.p=V3{x,world.height(x,z)+.55f,z};
            eye.pitch=-.93f;
            return eye;
        }
        if(shot=="ground"){eye=world.camera(.92f);eye.pitch=-1.06f;return eye;}
        if(shot=="back"){eye=world.camera(1);eye.yaw+=pi;eye.pitch=.16f;return eye;}
        if(shot=="side"){eye=world.camera(.85f);eye.yaw+=1.35f;return eye;}
        if(shot=="spin"){eye=world.camera(.6f);eye.yaw+=tau*t;return eye;}
        throw std::runtime_error("Unknown shot "+shot);
    }
    Eye animate(float t,float dt){
        const auto& shot=options.shot;
        if(Exhibit::has(shot))return exhibit.animate(world,shot,t,dt);
        if(shot=="mow"||shot=="mowside"){
            float f=smooth(.085f,.708f,t);
            Eye operatorEye=world.grassCamera(f);
            auto& m=world.meadow.mower;
            m.equipped=t<.761f;
            m.powered=t>=.063f&&t<.735f;
            world.step(operatorEye,dt);
            if(shot=="mowside"){
                V3 p=operatorEye.p+V3{1.73f,-.35f,-.78f};
                Eye observer{p};observer.lookAt(m.pose.center+Y*.208f);
                return observer;
            }
            Eye e=world.grassCamera(f-.94f*smooth(.757f,.981f,t));
            e.pitch+=.327f*smooth(.821f,1.f,t);
            return e;
        }
        if(shot=="dig"||shot=="cut"||shot=="pile"){
            float z=3.45f,x=world.path(z);
            Eye e{{x,world.height(x,z)+1.58f,z},0,-1.02f};
            float a=smooth(.328f,.472f,t);
            float b=smooth(.699f,.86f,t);
            e.yaw=.54f*a-.26f*b;
            e.pitch+=.115f*a-.31f*b;
            auto& shovel=world.tool;
            shovel.equipped=true;
            if(t>=.08f&&shovel.strokes==0)shovel.start(world.bed,e);
            shovel.tipping=t>=.478f&&t<.702f;
            if(shot=="dig")shovel.equipped=t<.862f;
            if(shot=="cut"||shot=="pile"){
                for(int i=0;i<288;i++){
                    if(i==0)shovel.start(world.bed,Eye{{x,e.p.y,z},0,-1.02f});
                    e.yaw=i<92?0:.54f;
                    e.pitch=-1.02f;
                    shovel.tipping=shot=="pile"&&i>=98&&i<214;
                    shovel.advance(world.bed,e,1./60.);
                }
                e.yaw=shot=="cut"?0:.27f;
                e.pitch=-1.14f;
                shovel.equipped=false;
                shovel.tipping=false;
            }
            world.step(e,dt);
            return e;
        }
        Eye e=view(t);
        world.step(e,dt);
        return e;
    }
    void stats(){
        std::string s=times.summary();
        fprintf(stderr,"%s",s.c_str());
        if(!options.report.empty()){
            std::ofstream out(options.report);
            out<<"cpu_ms,gpu_ms,wall_ms\n";
            for(size_t i=0;i<times.wall.size();i++)out<<times.cpu[i]<<","<<times.gpu[i]<<","<<times.wall[i]<<"\n";
            if(!out)throw std::runtime_error("Report write failed");
        }
    }
    void capture(){
        const auto& opt=options;
        int frames=opt.benchmark?opt.benchmark:std::max(1,opt.frames);
        bool bench=opt.benchmark>0;
        auto target=renderer.texture(opt.width,opt.height,Renderer::pixel,!bench);
        FILE* stream=nullptr;
        if(!opt.raw.empty()&&!bench){
            stream=opt.raw=="-"?stdout:fopen(opt.raw.c_str(),"wb");
            if(!stream)throw std::runtime_error("Cannot open BGRA output");
        }
        float initialTime=time;
        for(int i=bench?-30:0;i<frames;i++)@autoreleasepool {
            double start=seconds();
            float u=std::max(i,0)/float(std::max(1,frames-1));
            float t=blend(opt.start,opt.end,u);
            time=initialTime+std::max(i,0)/float(opt.fps);
            if(opt.shot=="sunlight"){
                const V3 lights[]={{-.79f,.66f,.28f},{-.48f,.93f,-.52f},{.71f,.879f,.367f},
                    {-.59f,.827f,-.133f},{-.84f,.71f,-.57f},{.11f,.78f,-.85f}};
                world.sun=unit(lights[std::max(i,0)/3%6]);
                renderer.shadowDirty=true;
            }
            bool looks=opt.shot=="looks";
            if(looks){
                renderer.look=(i/3)%4;
                time=0;
            }
            auto eye=opt.shot=="sunlight"||looks?viewSun(i):animate(t,(i<0||(i==0&&!opt.resume.empty()))?0.f:1.f/opt.fps);
            if(i==frames-1&&!opt.save.empty())archive::store(opt.save,archive::capture(world,eye,time));
            ui.locked=true;
            if(opt.shot=="workshop"){
                ui.open=true;
                if(!ui.bench.open){
                    FieldRun f(world);f.start();f.craft(Item::Stone);f.craft(Item::Cord);
                    ui.bench.show(world);
                    ui.bench.key="field.hatchet@1";
                    ui.bench.edit(world,true);
                    ui.bench.orbit.z=-.55f;ui.bench.refresh(world);
                }
            }
            if(opt.shot=="pack"||opt.shot=="craft"){
                ui.open=true;ui.recipe=opt.shot=="pack"?6:2;
            }
            if(opt.shot=="specimen"||opt.shot=="select"||opt.shot=="inspectbow"){
                ui.open=true;ui.carried=true;
                ui.slot=int(opt.shot=="select"?Item::Stick:opt.shot=="inspectbow"?Item::Bow:Item::Axe);
                ui.rotation=-.75f+t*tau;
                if(opt.shot=="select"&&!ui.pinned)ui.pairBranch(world);
            }
            if(opt.shot=="store"){ui.open=true;ui.basket=0;ui.slot=int(Item::Stick);ui.carried=true;}
            if(opt.shot=="notes")ui.notes=true;
            if(frames==1&&!bench&&renderer.temporal()){
                for(int warm=0;warm<9;warm++){
                    auto preview=renderer.render(world,eye,time,target);
                    [preview commit];[preview waitUntilCompleted];
                    if(preview.error)throw std::runtime_error(preview.error.localizedDescription.UTF8String);
                }
            }
            if(frames==1)start=seconds();
            auto cmd=renderer.render(world,eye,time,target,opt.hud?&ui:nullptr);
            [cmd commit];
            double encoded=seconds();
            [cmd waitUntilCompleted];
            double ready=seconds();
            if(cmd.error)throw std::runtime_error(cmd.error.localizedDescription.UTF8String);
            if(i<0)continue;
            times.cpu.push_back((encoded-start)*1000);
            times.gpu.push_back((cmd.GPUEndTime-cmd.GPUStartTime)*1000);
            times.wall.push_back((ready-start)*1000);
            if(!bench&&!opt.output.empty()){
                std::string name=opt.output;
                if(frames>1){
                    char n[64];
                    snprintf(n,sizeof(n),"-%03d.png",i);
                    name+=n;
                }
                renderer.png(target,name.c_str());
            }
            if(stream){
                auto bytes=renderer.read(target);
                if(fwrite(bytes.data(),1,bytes.size(),stream)!=bytes.size())throw std::runtime_error("BGRA write failed");
            }
        }
        if(stream&&stream!=stdout)fclose(stream);
        if(world.forest.cuts||!world.forest.debris.chips.empty()){
            auto& forest=world.forest;
            auto& fall=forest.landing;
            size_t stone=0,timber=0,leaves=0,minerals=0;
            int64_t mineralMass=0;
            for(const auto& part:forest.debris.chips){
                if(part.mineral){minerals+=part.atoms.size();mineralMass+=part.milligrams;}
                else if(part.foliage)++leaves;
                else if(part.crushed)stone+=part.atoms.size();
                else timber+=part.atoms.size();
            }
            fprintf(stderr,"Wood atoms | %zu edge, %zu impact | %zu fragments, %zu leaf fragments | %.2f J peak stone at %.3f %.3f %.3f | %.2f J peak earth, %.4f L displaced | %d moving timber\n",
                    timber,stone,forest.debris.chips.size(),leaves,fall.peakStone,fall.point.x,fall.point.y,fall.point.z,
                    fall.peakEarth,fall.displaced/double(litre),forest.active);
            fprintf(stderr,"Branch breaks %d | failed bonds %d | %.3f MPa peak nominal demand before fracture | %zu mineral cells, %.3f g | edge loss %.3f g\n",
                    fall.branchBreaks,fall.branchBonds,fall.peakStrain*BranchStrain::modulus*.000001f,minerals,mineralMass*.001,world.actions.edge.loss*.001);
        }
        if(world.meadow.cuts){
            const auto& grass=world.meadow;
            fprintf(stderr,"%zu stems, %d cuts, %zu airborne, %zu landed, %.2f g removed\n",grass.stems.size(),grass.cuts,grass.airborne.size(),
                grass.settled.size(),(grass.total()-grass.standing())*1e-6);
        }
        if(world.tool.strokes){
            auto& tool=world.tool;
            fprintf(stderr,"%d strokes | %.3f kg on blade | %zu airborne | %.3f kg across boundary | %zu active cells\n",
                tool.strokes,tool.load.kg(),tool.parcels.size(),tool.escaped.kg(),world.bed.active.size());
        }
        stats();
    }
};
}
