#if RENDER_REFERENCE
#include "render-reference/Engine/Renderer.hpp"
#else
#include "Renderer.hpp"
#endif
#include "Exhibit.hpp"
#include "Walker.hpp"
#include "RenderPractice.hpp"
#include "MetalBed.hpp"
#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <memory>
#include <string>
#include <vector>

using namespace sw;

struct Sample {
    double step=0,encode=0,gpu=0,end=0;
    int moving=0;
};

int main(int argc,char** argv){
    @autoreleasepool {
        int frames=argc>1?atoi(argv[1]):240;
        std::string shot=argc>2?argv[2]:"idle";
        int width=argc>3?atoi(argv[3]):2560;
        int aa=argc>4?atoi(argv[4]):Renderer::MSAA;
        int depth=argc>5?atoi(argv[5]):2;
        int hud=argc>6?atoi(argv[6]):1;
        int scene=argc>7?atoi(argv[7]):0;
        if(frames<1||frames>1000000||width<128||width>16384||aa<0||aa>6||
           depth<1||depth>3||hud<0||hud>4||scene<0||scene>2||(trial::staged(shot)&&scene!=0)||
           !(trial::staged(shot)||shot=="idle"||shot=="walk"||shot=="ground"||Exhibit::has(shot))){
            fprintf(stderr,"usage: %s [frames [shot [width [aa [in-flight [hud [scene]]]]]]]\n",argv[0]);
            return 2;
        }
        int height=width*9/16;
#if RENDER_REFERENCE
        auto root=std::filesystem::current_path();
        std::filesystem::current_path(root/"build/render-reference");
#endif
        auto renderer=std::make_unique<Renderer>();
        auto& r=*renderer;
#if RENDER_REFERENCE
        std::filesystem::current_path(root);
#endif
        r.configure(width,height,aa,{});
        auto owner=std::make_unique<World>();
        auto& w=*owner;
        w.scene=scene;
        trial::landscape(w,shot);
        w.style=BedStyle::Voronoi;
        if(w.terrain)w.build();
        else {MetalBed caps(r.queue,w.style);w.build(&caps);}
        r.look=3;
        Interface ui;
        Eye eye=trial::begin(w,shot,ui);
        ui.locked=hud==1||hud==4;
        if(hud==4)ui.survival=false;
        r.upload(w);
        Walker walker;
        Exhibit exhibit;
        if(hud==3)ui.show(w);
        constexpr int warm=30;
        std::vector<Sample> rows(frames+warm);
        id<MTLTexture> targets[3]{};
        id<MTLCommandBuffer> commands[3]{};
        for(int j=0;j<depth;j++)targets[j]=r.texture(width,height,r.pixel);
        auto finish=[&](int i){
            if(i<0)return;
            auto cmd=commands[i%depth];
            [cmd waitUntilCompleted];
            if(cmd.error)throw std::runtime_error(cmd.error.localizedDescription.UTF8String);
            rows[i].gpu=(cmd.GPUEndTime-cmd.GPUStartTime)*1000;
            rows[i].end=cmd.GPUEndTime;
        };
        for(int i=0;i<warm+frames;i++)@autoreleasepool {
            finish(i-depth);
            double begin=seconds();
            float t=float(std::max(0,i-warm))/std::max(frames-1,1);
            float time=i/120.f;
            if(shot=="idle"||shot=="valley"){
                walker.advance(w,eye,V2{},false,false,1.f/120);
                w.step(eye,1.f/120);
            }else if(shot=="spin"){
                eye=w.camera(0);
                eye.yaw+=tau*t;
                w.step(eye,1.f/120);
            }else if(trial::arm(shot)||trial::body(shot)){
                trial::simulatePractice(w,eye,shot,i-warm);
            }else if(shot=="walk"||shot=="ground"){
                eye=shot=="walk"?w.camera(t):w.grassCamera(.5f);
                w.step(eye,1.f/120);
            }else{
                time=std::max(0,i-warm)/60.f;
                eye=exhibit.animate(w,shot,t,i<warm?0.f:1.f/60);
            }
            double encode=seconds();
            auto cmd=r.render(w,eye,time,targets[i%depth],hud?&ui:nullptr);
            commands[i%depth]=cmd;
            [cmd commit];
            rows[i].step=(encode-begin)*1000;
            rows[i].encode=(seconds()-encode)*1000;
            rows[i].moving=int(w.moving.v.size());
        }
        for(int i=warm+frames-depth;i<warm+frames;i++)finish(i);
        // Adjacent GPU completion times include any idle gaps caused by
        // simulation or submission. Individual command durations overlap.
        std::vector<double> gaps;
        puts("frame,step_ms,encode_ms,gpu_ms,interval_ms,moving_vertices");
        for(int i=warm;i<warm+frames;i++){
            const auto& s=rows[i];
            gaps.push_back((s.end-rows[i-1].end)*1000);
            printf("%d,%.6f,%.6f,%.6f,%.6f,%d\n",i-warm,s.step,s.encode,s.gpu,gaps.back(),s.moving);
        }
        std::sort(gaps.begin(),gaps.end());
        double elapsed=rows.back().end-rows[warm-1].end;
        fprintf(stderr,"%s, %s, %dx%d, AA %d, %d in flight, HUD %d, scene %d, %d frames\n",
                r.device.name.UTF8String,shot.c_str(),width,height,aa,depth,hud,scene,frames);
        fprintf(stderr,"mean %.3f ms, p95 %.3f ms, %.1f completions/s\n",
                1000*elapsed/frames,gaps[(95*frames-1)/100],frames/elapsed);
        return 0;
    }
}
