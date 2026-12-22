#include "Display.hpp"
#include <cassert>
#include <cstdio>
using namespace sw;

static void same(V2 a,V2 b){
    assert(simd_length(a-b)<.002f);
}

int main(){
    // Presentation is always the drawable. Only world rendering can scale.
    const auto native=FrameSize::forDisplay(2560,1440,100,false);
    assert(native.native());
    const auto oldUltra=FrameSize::forDisplay(1280,720,100,true);
    assert(!oldUltra.native()&&oldUltra.worldWidth==native.width&&oldUltra.worldHeight==native.height);
    for(auto pixels:{V2{2560,1440},V2{3024,1964},V2{1010,600},V2{1511,981},
                     V2{3840,2160},V2{3001,1247},V2{1101,1920},V2{640,480}}){
        for(int scale:{50,70,85,99,100}){
            auto size=FrameSize::forDisplay(int(pixels.x),int(pixels.y),scale,false);
            assert(size.width==pixels.x&&size.height==pixels.y);
            assert(std::abs(size.worldWidth-size.width*scale*.01f)<=.501f);
            assert(std::abs(size.worldHeight-size.height*scale*.01f)<=.501f);
            auto large=FrameSize::forDisplay(size.width,size.height,scale,true);
            assert(large.worldWidth==2*size.worldWidth&&large.worldHeight==2*size.worldHeight);
        }
        for(int zoom=DisplaySettings::minZoom;zoom<=DisplaySettings::maxZoom;zoom++){
            Viewport ui(pixels,zoom);
            same(ui.pixel(ui.center),pixels*.5f);
            same(ui.pixel(ui.topLeft()),{});
            same(ui.pixel(ui.bottomRight()),pixels);
            same((ui.topLeft()-ui.center)*ui.ndcScale(),V2{-1,1});
            same((ui.bottomRight()-ui.center)*ui.ndcScale(),V2{1,-1});
            // Exercise backing scale changes and a rounded window size during live resize.
            for(auto bounds:{pixels,pixels*.5f,V2{ceilf(pixels.x*.5f),ceilf(pixels.y*.5f)},V2{1123,685}}){
                for(int y=0;y<=720;y+=45)for(int x=0;x<=1280;x+=64){
                    V2 p{float(x),float(y)};
                    same(ui.fromView(ui.pixel(p)/pixels*bounds,bounds),p);
                }
            }
        }
    }
    puts("Display sizing, UI alignment and mouse mapping passed");
}
