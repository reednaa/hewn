#include "Renderer.hpp"
#include "Exhibit.hpp"
#include "Walker.hpp"
#include "RenderPractice.hpp"
#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <memory>
#include <string>
#include <type_traits>

// See FrameRate.md for the archive and build commands. Both renderers read
// the same World, but use their own visibility code, shaders and resources.
namespace reference {
namespace sw {
using namespace ::sw;
using ::sw::pi;
using ::sw::Rect;
}
#include "render-reference/Engine/Renderer.hpp"
}

using namespace sw;
using Reference=reference::sw::Renderer;

template<class R>
auto renderer(int w,int h,int aa){
    if constexpr(std::is_constructible_v<R,int,int,int>)return std::make_unique<R>(w,h,aa);
    else {
        auto r=std::make_unique<R>();
        r->configure(w,h,aa,{});
        return r;
    }
}

struct Sample { double cpu,gpu,wall; };
template<class R>
Sample render(R& renderer,const World& world,Eye eye,float time,id<MTLTexture> target,const Interface* ui){
    double start=seconds();
    auto command=renderer.render(world,eye,time,target,ui);
    [command commit];
    double cpu=seconds()-start;
    [command waitUntilCompleted];
    double wall=seconds()-start;
    if(command.error)throw std::runtime_error(command.error.localizedDescription.UTF8String);
    return {cpu*1000,(command.GPUEndTime-command.GPUStartTime)*1000,wall*1000};
}

int main(int argc,char** argv){
    @autoreleasepool {
        int frames=argc>1?atoi(argv[1]):430;
        std::string shot=argc>2?argv[2]:"cutaway";
        int width=argc>3?atoi(argv[3]):1280;
        int mode=argc>4?atoi(argv[4]):2;
        int scene=argc>5?atoi(argv[5]):0,inspect=argc>6?atoi(argv[6]):0;
        if(frames<=0||width<128||width>16384||mode<0||mode>6||scene<0||scene>2||inspect<0||inspect>3||
           (trial::staged(shot)&&scene!=0)||
           !(Exhibit::has(shot)||trial::staged(shot)||shot=="walk"||shot=="mow"||shot=="dig"||shot=="idle"||shot=="ground"||shot=="hover")){
            fprintf(stderr,"usage: %s [frames [shot [width [aa [scene [inspect]]]]]]\n",argv[0]);
            return 2;
        }
        int height=width*9/16;
        auto root=std::filesystem::current_path();
        std::filesystem::current_path(root/"build/render-reference");
        auto old=renderer<Reference>(width,height,mode);
        std::filesystem::current_path(root);
        auto opt=renderer<Renderer>(width,height,mode);
        auto owner=std::make_unique<World>();
        auto& w=*owner;
        w.scene=scene;
        trial::landscape(w,shot);
        w.build();
        old->look=opt->look=3;
        old->inspect=opt->inspect=inspect;
        auto a=old->texture(width,height,old->pixel,true);
        auto b=opt->texture(width,height,opt->pixel,true);
        Interface ui;
        ui.locked=true;
        Eye still=trial::begin(w,shot,ui);
        old->upload(w);
        opt->upload(w);
        Exhibit exhibit;
        Walker walker;
        fprintf(stderr,"%s, %s, %dx%d, %d frames\n",opt->device.name.UTF8String,shot.c_str(),width,height,frames);
        puts("frame,cpu_base,gpu_base,wall_base,cpu_opt,gpu_opt,wall_opt,changed_bytes");
        int mismatches=0;
        for(int i=-10;i<frames;i++)@autoreleasepool {
            float t=float(std::max(0,i))/std::max(1,frames-1);
            float dt=i<0?0.f:1.f/60;
            Eye eye=w.camera(t);
            if(Exhibit::has(shot))eye=exhibit.animate(w,shot,t,dt);
            else if(shot=="spin"){
                eye.yaw+=tau*t;
                w.step(eye,1.f/120);
            }else if(trial::arm(shot)||trial::body(shot)){
                eye=still;
                trial::simulatePractice(w,eye,shot,i);
            }else if(shot=="idle"||shot=="valley"){
                walker.advance(w,still,{},false,false,1.f/120);
                eye=still;
                w.step(eye,1.f/120);
            }else if(shot=="ground"){
                eye=w.grassCamera(.5f);
                w.step(eye,1.f/120);
            }else if(shot=="hover"){
                // Invalidate the camera bounds and exercise all HUD paths.
                eye=w.camera(floorf(t*10)*.1f);w.step(eye,1.f/120);
                ui.locked=(i/10)%2==0;
                ui.notes=(i/10)%3==1;
                ui.hidden=(i/10)%5==2;
                ui.homeHints=(i/15)%3!=1;
                if(i==34)ui.show(w);
                if(i==62)ui.close();
            }else if(shot=="mow"){
                auto& mower=w.meadow.mower;
                mower.equipped=t<.761f;
                mower.powered=t>=.063f&&t<.735f;
                eye=w.grassCamera(smooth(.085f,.708f,t));
                w.step(eye,dt*2);
            }else if(shot=="dig"){
                float z=3.45f,x=w.path(z);
                eye={{x,w.height(x,z)+1.58f,z},t>=.55f?.54f:0.f,-1.02f};
                w.tool.equipped=true;
                if(i==3)w.tool.start(w.bed,eye);
                w.tool.tipping=t>=.55f&&t<=.87f;
                w.step(eye,dt);
            }else w.step(eye,dt);

            Sample before,after;
            if(i&1){
                after=render(*opt,w,eye,t*3,b,&ui);
                before=render(*old,w,eye,t*3,a,&ui);
            }else{
                before=render(*old,w,eye,t*3,a,&ui);
                after=render(*opt,w,eye,t*3,b,&ui);
            }
            if(i<0)continue;
            auto left=old->read(a),right=opt->read(b);
            if(left.size()!=right.size())throw std::runtime_error("Different render target sizes");
            size_t changed=0;
            if(left!=right){
                int maximum=0;
                size_t first=left.size();
                for(size_t j=0;j<left.size();j++)if(left[j]!=right[j]){
                    ++changed;
                    maximum=std::max(maximum,abs(left[j]-right[j]));
                    first=std::min(first,j);
                }
                if(mismatches<4)
                    fprintf(stderr,"frame %d changed %zu bytes, max %d, first at %zu,%zu\n",
                            i,changed,maximum,(first/4)%width,first/4/width);
            }
            mismatches+=changed!=0;
            printf("%d,%.6f,%.6f,%.6f,%.6f,%.6f,%.6f,%zu\n",i,before.cpu,before.gpu,before.wall,
                   after.cpu,after.gpu,after.wall,changed);
        }
        fprintf(stderr,"%d of %d frames differ\n",mismatches,frames);
        return mismatches!=0;
    }
}
