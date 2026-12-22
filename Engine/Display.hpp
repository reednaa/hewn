#pragma once
#include "Math.hpp"

namespace sw {

// Window points describe input. The drawable defines output pixels. The
// world may have a different resolution, but never a different field of view.
struct FrameSize {
    int width=0,height=0,worldWidth=0,worldHeight=0;
    bool operator==(const FrameSize&)const=default;
    bool native()const{return width==worldWidth&&height==worldHeight;}
    static FrameSize forDisplay(int w,int h,int percent,bool supersample){
        auto axis=[&](int n){return std::max(4,(n*percent+50)/100)*(supersample?2:1);};
        return {w,h,axis(w),axis(h)};
    }
};

// Menus are designed on a 1280 x 720 canvas. At 115% the largest panel
// still fits with a margin. Gameplay controls can anchor to the actual
// viewport edges, including taller laptop displays and wider monitors.
struct Viewport {
    static constexpr float width=1280.f,height=720.f;
    static constexpr V2 center{width*.5f,height*.5f};
    V2 pixels{width,height};
    float scale=1;
    Viewport()=default;
    Viewport(V2 size,int zoom):pixels(size),
        scale(std::min(size.x/width,size.y/height)*(zoom*.01f)){}
    V2 pixel(V2 logical)const{return (logical-center)*scale+pixels*.5f;}
    V2 logical(V2 point)const{return (point-pixels*.5f)/scale+center;}
    V2 fromView(V2 point,V2 bounds)const{return logical(point*pixels/bounds);}
    V2 ndcScale()const{return V2{2,-2}*scale/pixels;}
    V2 topLeft()const{return logical({});}
    V2 bottomRight()const{return logical(pixels);}
};

struct DisplaySettings {
    static constexpr int defaultZoom=110;
    static constexpr int minZoom=85,maxZoom=115;
    static constexpr std::array<int,3> renderScales{100,85,70};
    int zoom=defaultZoom;
    int renderScale=100;
};
}
