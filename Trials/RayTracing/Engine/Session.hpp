#pragma once
#include "Renderer.hpp"
#include <fstream>
#include <cstring>
#include <cstdlib>
#include <memory>
#include <numeric>
#include <stdexcept>

namespace sw {
struct Options {
    int width=800,height=450, scene=0,style=3,frames=0,fps=30, benchmark=0, liveTest=0;
    float start=0,end=1;
    int method=0;
    int look=3,inspect=0,island=1;
    bool loop=false, study=false;
    V3 sun{};
    std::string output, raw, shot="walk", report;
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
            }else if(a=="--sun"){
                float x,y,z;
                if(sscanf(next(),"%f,%f,%f",&x,&y,&z)!=3||y<=0||(x==0&&z==0))
                    throw std::runtime_error("Use --sun x,y,z");
                sun=unit(V3{x,y,z});
            }else if(a=="--shot")shot=next();
            else if(a=="--scene")scene=atoi(next());
            else if(a=="--sun-mode"){
                std::string v=next();
                if(v=="raster")method=0;
                else if(v=="whole")method=1;
                else if(v=="tiles")method=2;
                else if(v=="contact")method=3;
                else if(v=="local")method=4;
                else if(v=="split")method=5;
                else throw std::runtime_error("Unknown sunlight mode: "+v);
            }else if(a=="--look")look=atoi(next());
            else if(a=="--inspect")inspect=atoi(next());
            else if(a=="--island")island=atoi(next());
            else if(a=="--style")style=atoi(next());
            else if(a=="--time")start=atof(next());
            else if(a=="--end")end=atof(next());
            else if(a=="--frames")frames=atoi(next());
            else if(a=="--fps")fps=atoi(next());
            else if(a=="--png")output=next();
            else if(a=="--raw")raw=next();
            else if(a=="--bench")benchmark=atoi(next());
            else if(a=="--window-test")liveTest=atoi(next());
            else if(a=="--report")report=next();
            else if(a=="--tour")loop=true;
            else if(a=="--study")study=true;
            else throw std::runtime_error("Unrecognised option "+a);
        }
        if(scene<0||scene>2||look<0||look>3||inspect<0||inspect>4||style<0||style>3||fps<1||fps>240||frames<0||benchmark<0||liveTest<0)
            throw std::runtime_error("Invalid scene, style or timing");
    }
    bool window()const{return output.empty()&&raw.empty()&&!benchmark;}
};
struct Times {
    std::vector<double> cpu, gpu, wall, as, builds, refits;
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
        describe("AS",as);
        return s;
    }
};
struct Session {
    World world;
    Renderer renderer;
    Options options;
    Eye player;
    float time=0;
    Times times;
    explicit Session(Options args):renderer(args.width,args.height,args.method),options(args){
        load(options.scene);
    }
    void load(int scene){
        double begin=seconds();
        options.scene=scene;
        world=World{};
        world.scene=scene;
        world.study=options.study;
        world.island=options.island;
        world.style=BedStyle(options.style);
        world.build();
        if(options.sun.y>0)world.sun=options.sun;
        renderer.look=options.look;renderer.inspect=options.inspect;
        renderer.upload(world);
        player=world.camera(0);
        fprintf(stderr,"%s | scene %d | %dx%d | %d triangles | world %.2f s | Metal %.1f MiB\n",
              renderer.device.name.UTF8String,scene,options.width,options.height,
              renderer.triangles(),seconds()-begin,
              double(renderer.device.currentAllocatedSize)/1048576.);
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
        if(shot=="walk")return eye;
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
            out<<"cpu_ms,gpu_ms,wall_ms,as_ms,builds,refits\n";
            for(size_t i=0;i<times.wall.size();i++)out<<times.cpu[i]<<","<<times.gpu[i]<<","<<times.wall[i]<<","<<times.as[i]<<","<<times.builds[i]<<","<<times.refits[i]<<"\n";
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
        for(int i=bench?-30:0;i<frames;i++)@autoreleasepool {
            double start=seconds();
            float u=std::max(i,0)/float(std::max(1,frames-1));
            float t=blend(opt.start,opt.end,u);
            time=std::max(i,0)/float(opt.fps);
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
            auto eye=opt.shot=="sunlight"||looks?viewSun(i):animate(t,i<0?0.f:1.f/opt.fps);
            auto cmd=renderer.render(world,eye,time,target);
            [cmd commit];
            double encoded=seconds();
            [cmd waitUntilCompleted];
            double ready=seconds();
            if(cmd.error)throw std::runtime_error(cmd.error.localizedDescription.UTF8String);
            auto& rays=renderer.rays;
            double asMs=rays.gpuMillis();
            if(i==(bench?-30:0))fprintf(stderr,"Sun mode %d. Partition %.2f ms, first hierarchy %.3f ms GPU, %d BVHs, Metal %.1f MiB\n",
                   options.method,rays.startupCPU,asMs,rays.builds,double(renderer.device.currentAllocatedSize)/1048576.);
            if(i==-1)fprintf(stderr,"Ready: %zu caster triangles, %.1f MiB Metal allocated\n",
                            rays.triangles,double(renderer.device.currentAllocatedSize)/1048576.);
            if(i<0)continue;
            times.as.push_back(asMs);
            times.builds.push_back(rays.builds);
            times.refits.push_back(rays.refits);
            times.cpu.push_back((encoded-start)*1000);
            times.gpu.push_back(rays.gpuSpan(cmd));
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
