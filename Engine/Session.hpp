#pragma once
#include "Renderer.hpp"
#include "MetalBed.hpp"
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
inline constexpr const char* aaNames[]={"Off","FXAA","4x MSAA","2x2 SSAA","Temporal","MSAA + Temporal","Ultra AA"};

struct Options {
    DisplaySettings display;
    bool explicitSize=false,explicitAA=false,explicitZoom=false,explicitScale=false;
    int width=1280,height=720, scene=0,style=int(BedStyle::Voronoi),frames=0,fps=30, benchmark=0, liveTest=0;
    float start=0,end=1;
    int look=3,inspect=0,island=1,aa=6;
    bool loop=false, study=false,cull=true,hud=false,tools=false;
    bool generated=false,explicitWorld=false;
    uint64_t worldSeed=0;
    static uint64_t parseSeed(const std::string& text){
        if(text.empty()||text.size()>20||text.find_first_not_of("0123456789")!=std::string::npos)
            throw std::runtime_error("A seed needs up to 20 decimal digits");
        return std::stoull(text);
    }
    static uint64_t randomSeed(){uint64_t seed;arc4random_buf(&seed,sizeof(seed));return seed;}
    V3 sun{};
    std::string output, raw, shot="walk", report, resume, save;
    std::filesystem::path saveRoot="Saves", previousSaveRoot;
    // Prefer each new save independently. Writing one landscape must not
    // hide earlier saves in other landscapes or overwrite their originals.
    std::filesystem::path forReading(const std::filesystem::path& current)const{
        if(std::filesystem::exists(current))return current;
        auto previous=current;
        previous.replace_extension(current.extension()==".hewn"?".subw":".subwrecipes");
        if(!previousSaveRoot.empty()&&!std::filesystem::exists(previous))
            return previousSaveRoot/previous.lexically_relative(saveRoot);
        return previous;
    }
    Options(int argc,char** argv){
        bool explicitFPS=false;
        for(int i=1;i<argc;i++){
            std::string a=argv[i];
            auto next=[&]()->const char*{
                if(++i>=argc)throw std::runtime_error("Missing value after "+a);
                return argv[i];
            };
            if(a=="--size"){
                explicitSize=true;
                if(sscanf(next(),"%dx%d",&width,&height)!=2||width<64||height<64||width>4096||height>4096)
                    throw std::runtime_error("Invalid --size");
            }else if(a=="--aa"){
                explicitAA=true;
                std::string method=next();
                static const std::string modes[]={"off","fxaa","msaa","ssaa","taa","hybrid","ultra"};
                aa=int(std::find(std::begin(modes),std::end(modes),method)-std::begin(modes));
                if(aa>=7)throw std::runtime_error("Select off, fxaa, msaa, ssaa, taa, hybrid or ultra");
            }else if(a=="--render-scale"){
                explicitScale=true;
                display.renderScale=atoi(next());
                if(display.renderScale<50||display.renderScale>100)
                    throw std::runtime_error("Use --render-scale 50 through 100");
            }else if(a=="--ui-scale"){
                explicitZoom=true;
                display.zoom=atoi(next());
                if(display.zoom<DisplaySettings::minZoom||display.zoom>DisplaySettings::maxZoom)
                    throw std::runtime_error("Use --ui-scale 85 through 115");
            }else if(a=="--sun"){
                float x,y,z;
                if(sscanf(next(),"%f,%f,%f",&x,&y,&z)!=3||y<=0||(x==0&&z==0))
                    throw std::runtime_error("Use --sun x,y,z");
                sun=unit(V3{x,y,z});
            }else if(a=="--shot")shot=next();
            else if(a=="--scene"){scene=atoi(next());explicitWorld=true;generated=false;}
            else if(a=="--seed"){worldSeed=parseSeed(next());generated=true;explicitWorld=true;}
            else if(a=="--world-mode"){
                std::string kind=next();
                if(kind!="generated"&&kind!="classic")throw std::runtime_error("Choose generated or classic");
                generated=kind=="generated";explicitWorld=true;
            }else if(a=="--world-size"){
                if(std::string(next())!="240")throw std::runtime_error("This build supports 240 metres");
            }
            else if(a=="--look")look=atoi(next());
            else if(a=="--inspect")inspect=atoi(next());
            else if(a=="--island")island=atoi(next());
            else if(a=="--style")style=atoi(next());
            else if(a=="--time")start=atof(next());
            else if(a=="--end")end=atof(next());
            else if(a=="--frames")frames=atoi(next());
            else if(a=="--fps"){fps=atoi(next());explicitFPS=true;}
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
        if(liveTest&&!explicitFPS)fps=60;
        if(scene<0||scene>2||look<0||look>3||inspect<0||inspect>3||style<0||style>3||fps<1||fps>240||frames<0||benchmark<0||liveTest<0)
            throw std::runtime_error("Invalid scene, style or timing");
        // Film captures and explicitly sized window benchmarks retain
        // their old defaults. In play, spend the same samples on real pixels.
        if(!explicitWorld&&nativeWindow()&&!study&&!tools&&!liveTest&&!loop&&resume.empty()&&shot=="walk"){
            generated=true;worldSeed=randomSeed();
        }
        if(nativeWindow()&&!explicitAA)aa=Renderer::MSAA;
        if(!nativeWindow()&&!explicitZoom)display.zoom=100;
    }
    bool nativeWindow()const{
        return window()&&!(liveTest&&explicitSize);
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
    std::filesystem::path valleyFile;
    std::filesystem::path worlds()const{return options.saveRoot/"Worlds";}
    std::filesystem::path newFile(uint64_t seed)const{
        std::string stem=(options.tools?"tools-":"valley-")+std::to_string(seed);
        for(int i=1;;++i){
            auto path=worlds()/(stem+(i==1?"":"-"+std::to_string(i))+".hewn");
            if(path!=valleyFile&&!std::filesystem::exists(path))return path;
        }
    }
    std::filesystem::path latest()const{
        std::filesystem::path result;
        if(std::filesystem::exists(worlds()))
            for(auto& entry:std::filesystem::directory_iterator(worlds())){
                auto p=entry.path();
                if(!entry.is_regular_file()||p.extension()!=".hewn"||!p.filename().string().starts_with("valley-"))continue;
                if(result.empty()||entry.last_write_time()>std::filesystem::last_write_time(result))result=p;
            }
        if(result.empty())throw std::runtime_error("No saved valley yet");
        return result;
    }
    work::Book library=work::starters();
    std::filesystem::path libraryPath()const{return options.saveRoot/"Library.hewnrecipes";}
    bool libraryReadable=true;
    void saveLibrary(work::Book next){
        if(!libraryReadable)throw std::runtime_error("Move the unreadable library aside and reopen Hewn");
        files::write(libraryPath(),next);
        library=std::move(next);
        ui.bench.list();
    }
    explicit Session(Options args):options(args){
        if(!options.nativeWindow())
            renderer.configure(args.width,args.height,args.aa,args.display);
        bool flowing=options.shot=="bleeding"||options.shot=="flow";
        bool collapse=options.shot=="collapse";
        bool vascular=options.shot=="blood"||options.shot=="flow"||options.shot=="veins";
        if(flowing||collapse||vascular||options.shot=="crowd"||options.shot=="body"||options.shot=="anatomy"||
           options.shot=="bodyhit"||options.shot=="bodyview"){
            if(options.study||options.scene!=0)throw std::runtime_error("Use the cove for body practice");
            for(int i=1;i<int(std::size(playModes));i++)if(playModes[i].human())slots.mode=i;
        }
        if(options.shot=="arm"||options.shot=="armhit"){
            if(options.study||options.scene!=0)throw std::runtime_error("Use the cove for the arm practice");
            for(int i=1;i<int(std::size(playModes));i++)if(playModes[i].arm())slots.mode=i;
        }
        if(options.resume.empty())load(options.generated?3:options.scene,{},slots.mode);
        else load(options.scene,archive::load(options.resume));
        if(world.body.practice&&options.resume.empty()){
            world.body.vascular=vascular;
            world.body.inside=options.shot=="anatomy"||world.body.vascular;
            if(flowing||world.body.vascular)world.body.target=19;
            if(options.shot=="veins"){
                world.body.target=anatomy::targetCount-1;
                world.body.zoom=.32f;
            }
            if(options.shot=="crowd"){
                // A rendering trial. These poses share undamaged sections
                // with the player and have no NPC controller or inventory.
                world.body.orbit=0;
                for(int row=0;row<5;row++)for(int col=-2;col<=2;col++){
                    if(!row&&!col)continue;
                    Eye e=player;
                    e.p+=player.right()*(col*.92f+.4f*(row%2))-player.forward()*(1.3f*row);
                    e.p.y=world.floor(e.p.xz)+1.58f;
                    e.yaw+=.33f*sinf(3.1f*row+1.3f*col);
                    auto& person=world.figures.emplace_back();
                    person.active=true;person.inspect=true;
                    person.stride=.81f*col+row;person.moving=.5f;person.place(e);
                }
            }
            if(options.shot=="bodyview"){world.body.inspect=false;player.pitch=-1.24f;}
            if(options.shot=="bodyhit"||flowing||collapse){
                if(!flowing)world.body.target=collapse?3:20;
                if(!world.actions.bow.incoming(world))throw std::runtime_error("Could not stage a body shot");
                int ticks=flowing?135:collapse?315:0;
                for(int i=0;i<ticks;i++)world.actions.bow.step(world,1.f/120,player);
            }
            for(int i=0;i<22;i++)world.step(player,1./120.);
        }
        if(options.shot=="armhit"&&options.resume.empty()){
            if(!world.actions.bow.incoming(world))throw std::runtime_error("Could not stage an arrow");
            for(int i=0;i<18;i++)world.step(player,1./120.);
            world.arm.inspecting=true;
            for(int i=0;i<44;i++)world.step(player,1./120.);
        }
        try{
            auto path=options.forReading(libraryPath());
            if(std::filesystem::exists(path))library=files::merged(library,files::read(path));
        }catch(const std::exception& e){libraryReadable=false;world.actions.flash(e.what());}
    }
    void load(int scene,const archive::Bytes& data={},int start=0,int destination=-1){
        double begin=seconds();
        auto next=std::make_unique<World>();
        uint64_t seed=options.worldSeed;
        if(!data.empty()&&archive::worldSeed(data,seed))scene=3;
        if(scene==3){
            if(start||destination>0)throw std::runtime_error("Open a valley in survival");
            next->generate(seed);
        }
        next->scene=scene==3?0:scene;
        next->study=options.study;
        next->island=options.island;
        next->style=BedStyle(options.style);
        {
            if(next->terrain)next->build();
            else{MetalBed caps(renderer.queue,next->style);next->build(&caps);}
        }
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
        options.generated=scene==3;
        if(options.generated){
            options.worldSeed=seed;
            if(valleyFile.empty())valleyFile=newFile(seed);
        }
        world=std::move(*next);
        time=clock;
        player=position;
        exhibit=Exhibit{};
        renderer.look=options.look;renderer.inspect=options.inspect;
        renderer.culling=options.cull;
        renderer.upload(world);
        ui={};ui.bench.book=&library;walker={};
        ui.survival=(destination<0?slots.mode:destination)==0&&!options.tools&&!options.study;
        ui.axePractice=scene==0&&playModes[destination<0?slots.mode:destination].workshop();
        if(ui.survival&&options.nativeWindow()&&!options.liveTest&&!options.loop&&!world.body.active&&!world.arm.active)
            world.body.start(player,false);
        if(world.body.active){
            walker.stride=world.body.stride;
            walker.crouch=world.body.crouch;
        }
        if(start&&ui.axePractice)ui.show(world);
        auto size=renderer.frame.size;
        std::string output=size.width?std::to_string(size.width)+"x"+std::to_string(size.height):"native window";
        fprintf(stderr,"%s | scene %d | %s | %d triangles | world %.2f s | Metal %.1f MiB\n",
              renderer.device.name.UTF8String,scene,output.c_str(),
              renderer.triangles(),seconds()-begin,
              double(renderer.device.currentAllocatedSize)/1048576.);
    }
    std::filesystem::path file()const{
        if(world.terrain)return valleyFile;
        std::string prefix=options.study?"study":options.tools?"tools":slots.prefix();
        return options.saveRoot/"v17"/(prefix+"-"+std::to_string(options.scene)+".hewn");
    }
    void changeWorld(int mode,int scene){
        try{
            slots.select(mode,scene,world,player,time,[&](int id,const archive::Bytes& data,int start){
                load(id,data,start,mode);
            });
            const char* names[]={"Sea arch","Amber river","Twilight tarn","Generated valley"};
            if(mode&&scene==0)world.actions.flash(playModes[mode].hint,7.f);
            else world.actions.flash(names[scene]);
        }catch(const std::exception& e){world.actions.flash(e.what());}
    }
    // Keep the previous landscape reachable. Opening a second valley saves
    // the one in play before replacing its slot. Never overwrite the file
    // being read or overwrite an older game when reusing a seed.
    void valley(uint64_t seed,std::filesystem::path path={}){
        auto& group=slots.groups[0];
        auto oldSeed=options.worldSeed;
        auto oldFile=valleyFile;
        int from=world.terrain?3:world.scene;
        auto& active=slots.groups.at(slots.mode);
        auto bytes=path.empty()?archive::Bytes{}:archive::load(path);
        if(!path.empty()&&!archive::worldSeed(bytes,seed))throw std::runtime_error("Select a generated world save");
        auto snapshot=archive::capture(world,player,time);
        auto& previous=from==3?snapshot:group.scenes[3];
        if(!previous.empty()&&!oldFile.empty()&&path!=oldFile)archive::store(oldFile,previous);
        valleyFile=path.empty()?newFile(seed):path;
        options.worldSeed=seed;
        try{load(3,bytes,0,0);}
        catch(...){valleyFile=oldFile;options.worldSeed=oldSeed;throw;}
        if(from!=3){
            active.lastScene=from;
            active.scenes[from]=std::move(snapshot);
        }
        archive::Bytes{}.swap(group.scenes[3]);
        group.lastScene=3;slots.mode=0;
        world.actions.flash("Valley  "+std::to_string(seed));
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
            auto path=world.terrain?file():options.forReading(file());
            for(auto version:{"v16","v15","v12"})if(!world.terrain&&!std::filesystem::exists(path))path=options.forReading(options.saveRoot/version/file().filename());
            load(options.scene,archive::load(path));
            world.actions.flash("Landscape restored");
        }catch(const std::exception& e){world.actions.flash(e.what());}
    }
    // The current drawable is authoritative, including during a live
    // resize or the first frame after moving between displays.
    bool display(int width,int height){
        if(width<=0||height<=0)return false;
        const auto& size=renderer.frame.size;
        if(size.width==width&&size.height==height)return true;
        try{
            renderer.configure(width,height,options.aa,options.display);
        }catch(const std::exception&){
            auto fallback=options.display;
            fallback.renderScale=70;
            try{
                renderer.configure(width,height,Renderer::Off,fallback);
                options.aa=Renderer::Off;
                options.display=fallback;
                world.actions.flash("Low graphics memory. Reduced world resolution.");
            }catch(const std::exception& error){
                fprintf(stderr,"Cannot draw %dx%d. %s\n",width,height,error.what());
                return false;
            }
        }
        fprintf(stderr,"Display %dx%d | world %dx%d | %s | UI %d%%\n",
                width,height,size.worldWidth,size.worldHeight,aaNames[options.aa],options.display.zoom);
        return true;
    }
    bool updateView(int aa,DisplaySettings next){
        const auto& size=renderer.frame.size;
        if(size.width)try{
            renderer.configure(size.width,size.height,aa,next);
        }catch(const std::exception&){
            world.actions.flash("Display setting unavailable at this window size");
            return false;
        }
        options.aa=aa;
        options.display=next;
        return true;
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
        if((shot=="walk"&&!world.terrain)||shot=="workshop"||shot=="daypack"||shot=="projects"||shot=="shape")return eye;
        if(world.body.practice)return player;
        if(shot=="player"||shot=="arrival"||shot=="arm"||shot=="armhit")return player;
        if(shot=="macro"){
            float z=3.41f,x=world.path(z);
            eye.p=V3{x,world.height(x,z)+.55f,z};
            eye.pitch=-.93f;
            return eye;
        }
        if(world.terrain){
            Eye e=world.spawn;
            if(shot=="spin")e.yaw+=tau*t;
            if(shot=="ground")e.pitch=-1.06f;
            if(shot=="walk"){
                auto dir=e.forward().xz;
                auto p=e.p.xz+dir*(t*2.9f);
                e.p=up(p,world.floor(p)+1.58f);
            }
            return e;
        }
        if(shot=="ground"){eye=world.camera(.92f);eye.pitch=-1.06f;return eye;}
        if(shot=="back"){eye=world.camera(1);eye.yaw+=pi;eye.pitch=.16f;return eye;}
        if(shot=="side"){eye=world.camera(.85f);eye.yaw+=1.35f;return eye;}
        if(shot=="spin"){eye=world.camera(.6f);eye.yaw+=tau*t;return eye;}
        throw std::runtime_error("Unknown shot "+shot);
    }
    Eye animate(float t,float dt){
        const auto& shot=options.shot;
        if(shot=="idle"){
            walker.advance(world,player,V2{},false,false,dt);
            world.step(player,dt);
            return player;
        }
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
            ui.locked=opt.shot!="arrival";
            if((opt.shot=="daypack"||opt.shot=="projects"||opt.shot=="shape")&&!ui.open){
                FieldRun route(world);route.start();world.actions.notice=0;
                ui.show(world);ui.select(world,world.survival.inv.find(Item::Stone)->id);
                if(opt.shot=="shape")ui.newWork(world,ui.selected(world));
                if(opt.shot=="projects")ui.projects=true;
            }
            if(opt.shot=="workshop"&&!ui.open){
                FieldRun f(world);f.start();f.craft(Item::Stone);f.craft(Item::Cord);
                world.actions.notice=0;
                ui.show(world);
                ui.bench.key="field.hatchet@1";ui.follow(world,true);
                ui.bench.orbit.z=-.55f;ui.bench.refresh(world);
            }
            if(opt.shot=="pack"||opt.shot=="craft"){
                ui.show(world);
                if(opt.shot=="craft"){ui.bench.key="field.hatchet@1";ui.library(world);}
            }
            if(opt.shot=="specimen"||opt.shot=="select"||opt.shot=="inspectbow"||opt.shot=="store"){
                ui.show(world,opt.shot=="store"?0:-1);
                auto kind=opt.shot=="select"||opt.shot=="store"?Item::Stick:opt.shot=="inspectbow"?Item::Bow:Item::Axe;
                if(auto item=world.survival.inv.find(kind))ui.select(world,item->id,false,true);
                ui.rotation=-.75f+t*tau;
                if(opt.shot=="select")ui.pairBranch(world);
            }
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
