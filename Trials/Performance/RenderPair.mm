#include "Renderer.hpp"
#include "Exhibit.hpp"
#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <memory>
#include <string>
#include <type_traits>

// See Rendering.md for the archive and build commands. Both renderers read
// the same World, but use their own visibility code, shaders and resources.
namespace reference {
namespace sw {
using namespace ::sw;
using ::sw::pi;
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
Sample render(R& renderer,const World& world,Eye eye,float time,id<MTLTexture> target){
    double start=seconds();
    auto command=renderer.render(world,eye,time,target);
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
           !(Exhibit::has(shot)||shot=="walk"||shot=="mow"||shot=="dig")){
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
        w.build();
        old->look=opt->look=3;
        old->inspect=opt->inspect=inspect;
        auto a=old->texture(width,height,old->pixel,true);
        auto b=opt->texture(width,height,opt->pixel,true);
        old->upload(w);
        opt->upload(w);
        Exhibit exhibit;
        fprintf(stderr,"%s, %s, %dx%d, %d frames\n",opt->device.name.UTF8String,shot.c_str(),width,height,frames);
        puts("frame,cpu_base,gpu_base,wall_base,cpu_opt,gpu_opt,wall_opt,changed_bytes");
        int mismatches=0;
        for(int i=-10;i<frames;i++)@autoreleasepool {
            float t=float(std::max(0,i))/std::max(1,frames-1);
            float dt=i<0?0.f:1.f/60;
            Eye eye=w.camera(t);
            if(Exhibit::has(shot))eye=exhibit.animate(w,shot,t,dt);
            else if(shot=="mow"){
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
                after=render(*opt,w,eye,t*3,b);
                before=render(*old,w,eye,t*3,a);
            }else{
                before=render(*old,w,eye,t*3,a);
                after=render(*opt,w,eye,t*3,b);
            }
            if(i<0)continue;
            auto left=old->read(a),right=opt->read(b);
            if(left.size()!=right.size())throw std::runtime_error("Different render target sizes");
            size_t changed=0;
            for(size_t j=0;j<left.size();j++)changed+=left[j]!=right[j];
            mismatches+=changed!=0;
            printf("%d,%.6f,%.6f,%.6f,%.6f,%.6f,%.6f,%zu\n",i,before.cpu,before.gpu,before.wall,
                   after.cpu,after.gpu,after.wall,changed);
        }
        fprintf(stderr,"%d of %d frames differ\n",mismatches,frames);
        return mismatches!=0;
    }
}
