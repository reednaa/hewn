#include "Session.hpp"
#include <cassert>
#include <cstdio>
#include <cstring>

// Optional on-device checks. Use the same render path as the live window
// without changing the user's preferences, camera, inventory or saves.
using namespace sw;
static void finish(id<MTLCommandBuffer> cmd){
    [cmd waitUntilCompleted];
    if(cmd.error)throw std::runtime_error(cmd.error.localizedDescription.UTF8String);
    assert(cmd.status==MTLCommandBufferStatusCompleted);
}
static void check(int argc,char** argv){
    Options opt(argc,argv);
    opt.generated=false; // Use the fixed cove and its starter materials.
    assert(opt.nativeWindow()&&opt.aa==Renderer::MSAA);
    assert(opt.display.renderScale==100&&opt.display.zoom==DisplaySettings::defaultZoom);
    auto game=std::make_unique<Session>(opt);
    auto& renderer=game->renderer;
    auto& hud=renderer.hud;
    auto& w=game->world;
    auto& ui=game->ui;
    FieldRun run(w);
    run.start();
    run.craft(Item::Stone);
    run.craft(Item::Cord);
    ui.show(w);
    ui.bench.key="field.hatchet@1";
    ui.follow(w,true);
    ui.bench.orbit.z=-.55f;
    ui.bench.refresh(w);
    assert(ui.working());
    auto snapshot=[&]{return archive::capture(w,game->player,game->time);};
    auto before=snapshot();
    assert(!game->display(0,0));
    assert(game->display(2560,1440));
    auto draw=[&](id<MTLTexture> target){
        auto cmd=renderer.render(w,game->player,game->time,target,&ui);
        [cmd commit];
        return cmd;
    };
    // Referencing the same workpiece from the bench, the selection and
    // the item grid should produce separate nonoverlapping preview tiles.
    auto inspect=[&]{
        auto& sheet=hud.inspector;
        assert(sheet.sheet&&sheet.wanted.size()>=2);
        for(auto& view:sheet.wanted){
            auto a=view.tile;
            assert(a.x+a.w<=sheet.sheet.width&&a.y+a.h<=sheet.sheet.height);
            for(auto& other:sheet.wanted)if(&view!=&other){
                auto b=other.tile;
                assert(a.x+a.w<=b.x||b.x+b.w<=a.x||a.y+a.h<=b.y||b.y+b.h<=a.y);
            }
        }
    };
    auto presentation=renderer.texture(2560,1440,Renderer::pixel,true);
    finish(draw(presentation));
    inspect();
    auto reference=renderer.read(presentation);
    auto sheet=hud.inspector.sheet;
    printf("Native workshop preview sheet %lu x %lu, %zu tiles\n",
           sheet.width,sheet.height,hud.inspector.wanted.size());
    assert(sheet.width*sheet.height<2560*1440/2);
    for(int q:{85,70,50}){
        auto d=game->options.display;
        d.renderScale=q;
        assert(game->updateView(Renderer::MSAA,d));
        assert(!renderer.frame.direct());
        finish(draw(presentation));
        assert(hud.inspector.sheet==sheet);
        auto scaled=renderer.read(presentation);
        auto r=ui.panel.inset(12);
        V2 a=hud.viewport.pixel({r.x,r.y}),b=hud.viewport.pixel({r.x+r.w,r.y+r.h});
        size_t total=0;
        for(int y=ceilf(a.y);y<int(b.y);y++){
            auto offset=4*(y*2560+int(ceilf(a.x)));
            auto count=int(b.x)-int(ceilf(a.x));
            assert(memcmp(reference.data()+offset,scaled.data()+offset,4*count)==0);
            total+=count;
        }
        printf("%d%% world, %zu identical interface pixels\n",q,total);
    }
    auto& cache=hud.lettering;
    auto unicode=cache.get("Älg · 大きな枝",0,16,0,160);
    assert(!unicode.shortened&&unicode.advance>0);
    auto abbreviated=cache.get("A long title for a user-created workpiece",0,18,0,98);
    assert(abbreviated.shortened&&abbreviated.advance<=98*cache.scale+.1f);
    auto originalName=ui.bench.guideTitle;
    ui.bench.guideTitle="Hand-fitted workshop hatchet with a very long name";
    ui.pointer={510,153};
    hud.paint(w,game->player,ui);
    assert(hud.fullLabel==ui.bench.guideTitle);
    ui.pointer={-1,-1};
    ui.bench.guideTitle=originalName;
    hud.paint(w,game->player,ui);
    assert(hud.fullLabel.empty());
    assert(cache.get("Älg · 大きな枝",0,16,0,160).start==unicode.start);
    size_t visible=0;
    auto bytes=static_cast<const uint8_t*>(cache.bytes.contents)+unicode.start;
    for(size_t i=0;i<unicode.pitch*unicode.height;i++)visible+=bytes[i]>0;
    assert(visible>50);
    // Swap targets with earlier frames in flight, including odd sizes,
    // scaled history sampling, and the largest and smallest UI settings.
    id<MTLCommandBuffer> last=nil;
    int draws=0;
    for(int mode=Renderer::Off;mode<=Renderer::Ultra;mode++)@autoreleasepool {
        for(int q:{70,100})@autoreleasepool {
            DisplaySettings d;
            d.zoom=q==70?DisplaySettings::maxZoom:DisplaySettings::minZoom;
            d.renderScale=q;
            int width=q==70?1171:1280,height=q==70?641:833;
            assert(game->display(width,height));
            assert(game->updateView(mode,d));
            auto size=FrameSize::forDisplay(width,height,q,mode==Renderer::SSAA||mode==Renderer::Ultra);
            assert(renderer.frame.size==size);
            assert(renderer.sequence==0);
            auto target=renderer.texture(width,height,Renderer::pixel,true);
            int count=renderer.temporal()?3:1;
            for(int k=0;k<count;k++){
                auto next=draw(target);
                if(last)finish(last);
                last=next;
                draws++;
            }
            inspect();
            auto& vp=hud.viewport;
            assert(vp.pixels.x==width&&vp.pixels.y==height);
            assert(simd_all(vp.pixel({ui.panel.x,ui.panel.y})>=0));
            assert(simd_all(vp.pixel({ui.panel.x+ui.panel.w,ui.panel.y+ui.panel.h})<vp.pixels));
            for(auto r:{ui.kitTab,ui.bookTab,ui.workTab,ui.closeButton,ui.previewWork,ui.cell(12)}){
                V2 p{r.cx(),r.cy()};
                assert(r.contains(vp.fromView(vp.pixel(p)*.5f,vp.pixels*.5f)));
            }
            auto original=renderer.frame.color;
            auto history=renderer.sequence;
            d.zoom=100;
            assert(game->updateView(mode,d));
            assert(original==renderer.frame.color&&renderer.sequence==history);
        }
    }
    finish(last);
    assert(snapshot()==before);
    printf("%d frames across all AA modes, zoom and resizing passed. World unchanged.\n",draws);
}
int main(int argc,char** argv){
    @autoreleasepool {
        try{check(argc,argv);}
        catch(const std::exception& e){fprintf(stderr,"%s\n",e.what());return 1;}
    }
    return 0;
}
