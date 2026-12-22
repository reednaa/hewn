#pragma once
#include "Workbench.hpp"
#include "Display.hpp"

namespace sw {
struct Rect {
    float x,y,w,h;
    float cx()const{return x+w*.5f;}
    float cy()const{return y+h*.5f;}
    bool contains(V2 p)const{return p.x>=x&&p.y>=y&&p.x<x+w&&p.y<y+h;}
    Rect inset(float n)const{return {x+n,y+n,w-2*n,h-2*n};}
};

// All clickable surfaces use the same logical rectangles for drawing and input.
struct PanelLayout {
    static constexpr float width=Viewport::width,height=Viewport::height;
    static constexpr Rect panel{106,58,1068,604},craftButton{954,574,182,55},closeButton{1066,75,86,38};
    static constexpr Rect kitTab{129,75,132,38},bookTab{266,75,132,38},workTab{403,75,145,38},
        storageTab{553,75,126,38},newButton{801,75,132,38},shareButton{939,75,121,38};
    static constexpr Rect kitEntry{450,601,178,46},workEntry{638,601,190,46};
    static constexpr Rect tryButton{795,138,78,36};
    static Rect siteTab(bool cart){return {cart?822.f:489.f,139,326,42};}
    static Rect siteAction(int i){
        if(i==0)return {489,313,659,43};
        if(i==5)return {933,589,215,43};
        if(i==6)return {489,589,215,43};
        return {489+333.f*((i-1)%2),477+51.f*((i-1)/2),326,43};
    }
    static Rect workPager(bool next){return {next?425.f:129.f,136,39,31};}
    static Rect cell(int i,bool right=false){
        return {float((right?817:129)+68*(i%5)),float(191+78*(i/5)),63,73};
    }
    static Rect packCell(const PackingLayout& pack,int at,bool right=false){
        float x=right?817:129,pitch=335.f/pack.cols;
        if(at<0)return {x+(-at-1)*68,447,63,51};
        return {x+pitch*(at%pack.cols),187+pitch*(at/pack.cols),pitch,pitch};
    }
    static Rect packOption(int i,bool right=false){return {float((right?817:129)+114*i),507,107,33};}
    static Rect pager(bool next,bool right=false){
        return {float((right?817:129)+(next?291:0)),510,44,31};
    }
    static Rect quick(int i){return {129+68.f*i,579,63,59};}
    static constexpr Rect combineToggle{687,75,106,38};
    static constexpr Rect previewBox{498,192,640,172};
    static Rect partCell(int i){return {489+110.f*i,457,104,67};}
    static constexpr Rect previousObject{489,139,43,40},nextObject{1109,139,43,40},
        turnButton{489,534,83,36},parentButton{578,534,84,36},moreButton{668,534,129,36},
        unlashButton{803,534,146,36},pairButton{955,534,197,36};
    static constexpr Rect makeButton{489,588,143,50},putButton{638,588,123,50},placeButton{767,588,151,50},
        dropButton{924,588,110,50},throwButton{1040,588,112,50};
    static constexpr Rect storeButton{507,325,267,44},storeAllButton{507,375,267,40},
        dismantleButton{507,594,267,43};
    static constexpr Rect searchButton{489,140,272,38},previousList{489,602,49,36},nextList{712,602,49,36};
    static Rect recipeCell(int i){return {489,187+51.f*i,272,46};}
    static constexpr Rect followButton{789,591,179,47},editButton{975,591,177,47},includeButton{789,543,363,38};
    static constexpr Rect previewWork{work::Bench::x,work::Bench::y,work::Bench::width,work::Bench::height};
    static Rect roleCell(int i){return {489+195.f*i,185,189,63};}
    static Rect supplyCell(int i){return {489+55.f*(i%7),185+62.f*(i/7),50,57};}
    static Rect operationCell(int i){return {896+87.f*(i%3),171+37.f*(i/3),82,32};}
    static constexpr Rect effortBar{896,373,256,29};
    static constexpr Rect adjustButton{896,588,256,50},leaveButton{896,530,256,42},
        workMore{129,511,335,38},nextRecipe{129,555,335,38};
    static constexpr Rect gripButton{896,173,125,39},flipButton{1027,173,125,39};
    static Rect minus(int i){return {896,222+39.f*i,43,31};}
    static Rect plus(int i){return {1109,222+39.f*i,43,31};}
    static constexpr Rect sizeButton{896,440,125,40},toolSizeButton{1027,440,125,40},
        linkButton{896,489,125,40},linkToolButton{1027,489,125,40};
    static constexpr Rect modelButton{129,510,164,31},realButton{299,510,165,31};
    static constexpr Rect addButton{129,557,164,35},undoButton{299,557,165,35},
        learnButton{129,599,164,39},saveButton{299,599,165,39};
    static constexpr Rect aimButton{489,491,78,31},orbitButton{572,491,76,31},
        resetButton{653,491,95,31},zoomOut{753,491,57,31},zoomIn{815,491,58,31};
    static constexpr Rect applyButton{489,590,384,48},singleButton{489,590,164,48},repeatButton{659,590,214,48};
    static constexpr Rect motionButton{489,590,164,48},equipButton{659,590,214,48};
    static constexpr Rect useButton{896,511,256,37},returnButton{896,556,256,37},anotherButton{896,600,256,38};
};
}
