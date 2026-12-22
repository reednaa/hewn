#pragma once
#include "Housing.hpp"

namespace sw {

// A projected plan stays legible after the near wall occludes the other
// three. Screen up follows the view, so the player's arrow always faces up.
template<class Canvas>
void planUI(Canvas& ui,const Housing& h,Eye eye) {
    if(!h.active||h.selected()==HousePart::Empty)return;
    constexpr V2 center{1157,583};
    constexpr float edge=36.f;
    constexpr C cream=Canvas::cream, night=Canvas::night, muted=Canvas::muted;
    C accent=h.previewColor;
    const HousePlan& plan=h.proposed();
    V2 east=eye.right().xz, north{sinf(eye.yaw),-cosf(eye.yaw)};
    auto project=[&](V2 d)->V2{return {simd_dot(d,east),-simd_dot(d,north)};};
    auto point=[&](V2 p,C color,float opacity){
        uint32_t tint=color|(uint32_t(saturate(opacity)*255.f+.5f)<<24);
        ui.vertices.push_back({(p-V2{640,360})*ui.scale,Canvas::white,tint});
    };
    auto tri=[&](V2 a,V2 b,V2 c,C tint,float alpha=1.f){
        point(a,tint,alpha); point(b,tint,alpha); point(c,tint,alpha);
    };
    auto quad=[&](V2 a,V2 b,V2 c,V2 d,C tint,float alpha=1.f){
        tri(a,b,c,tint,alpha); tri(a,c,d,tint,alpha);
    };
    auto stroke=[&](V2 a,V2 b,float width,C tint,float alpha=1.f) {
        V2 d=simd_normalize(b-a);
        V2 n=V2{-d.y,d.x}*(width*.5f);
        quad(a-n,a+n,b+n,b-n,tint,alpha);
    };
    auto arrow=[&](V2 p,float size,C color){
        V2 tip=p-V2{0,size};
        V2 tail=p+V2{0,size*.36f};
        tri(tip,tail,p+V2{-size*.81f,size*.78f},color);
        tri(tip,tail,p+V2{ size*.81f,size*.78f},color);
    };

    ui.bevel({1065,480,184,205},5,night,.89f);
    ui.label(center.x,509,"Floor plan",18,cream,Canvas::Book,.5f);
    ui.line(1084,520,146,1,muted,.27f);
    ui.line(1084,647,146,1,muted,.27f);
    arrow(V2{1089,665},6,cream);
    ui.label(1102,670,"You",14,cream);
    ui.line(1146,663,16,4,accent);
    ui.label(1170,670,"Selected",14,muted);

    V2 x=project(plan.right()), z=project(plan.front());
    auto at=[&](float a,float b){return center+x*a+z*b;};
    bool floor=h.selected()==HousePart::Deck;
    bool roof=h.selected()==HousePart::Roof;
    quad(at(-edge,-edge),at(edge,-edge),at(edge,edge),at(-edge,edge),
         floor?accent:Canvas::leaf,floor?.23f:.76f);
    for(float s:{-1.f,1.f})
        stroke(at(s*(edge-2),-edge),at(s*(edge-2),edge),2.f,muted,.46f);

    const auto* fitted=h.selectedHouse()<0?nullptr:&h.houses[h.selectedHouse()].plan;
    if(plan.roof){
        V2 length=project(plan.front(plan.gable))*edge;
        V2 width=project(plan.right(plan.gable))*edge;
        C shade=roof?accent:muted;
        for(float s:{-1.f,1.f}){
            V2 row=center+width*(.245f*s);
            stroke(row-length,row+length,roof?3.f:1.5f,shade,roof?.94f:.47f);
        }
        for(int k=-4;k<=4;k++){
            V2 row=center+length*(k*.174f);
            int ordinal=abs(k)<3?(k>0?1:0):(k>0?3:2);
            bool laced=fitted&&fitted->courses(5)>ordinal;
            stroke(row-width*.307f,row+width*.307f,laced?3.f:1.25f,
                   laced?Canvas::mint:shade,laced?.74f:roof?.68f:.25f);
        }
    }

    for(int i=0;i<4;i++){
        V2 right=project(plan.right(i)), out=project(plan.front(i));
        auto p=[&](float across,float depth=0.f){return center+right*across+out*(edge+depth);};
        bool selected=i==h.selectedSide()&&!floor&&!roof;
        C ink=selected||floor?accent:0xe3be8a;
        auto part=plan.panels[i];
        if(part==HousePart::Empty){
            for(int tick=-3;tick<=3;tick++)stroke(p(tick*10-3),p(tick*10+3),2.f,ink,.62f);
            if(floor&&i==h.selectedSide()){
                // This notch marks the first door suggested after grading.
                stroke(p(-8,-8),p(0,-2),2.f,accent);
                stroke(p( 8,-8),p(0,-2),2.f,accent);
            }
        }else{
            float width=selected?6.f:4.f;
            float gap=part==HousePart::Wall?0.f:part==HousePart::Door?13.f:16.f;
            for(float s:{-1.f,1.f})stroke(p(s*edge),p(s*gap),width,ink);
            if(part==HousePart::Window){
                for(float sign:{-1.f,1.f})stroke(p(-gap,sign*2),p(gap,sign*2),1.5f,ink);
                for(float u:{-5.f,5.f})stroke(p(u,-2),p(u,2),1.5f,ink);
            }
            if(part==HousePart::Door){
                V2 hinge=p(-gap);
                V2 last=p(gap);
                for(int k=1;k<=9;k++){
                    float angle=k*pi/18.f;
                    V2 q=hinge+(right*cosf(angle)-out*sinf(angle))*(gap*2);
                    stroke(last,q,1.25f,ink,.73f);
                    last=q;
                }
                stroke(hinge,plan.open[i]?last:p(5,-18),2.5f,ink);
            }
            if(fitted){
                int n=fitted->courses(i+1);
                for(int k=0;k<n;k++){
                    float x=(float(k)-.5f*(n-1))*10;
                    stroke(p(x-3,5),p(x+3,5),2.5f,Canvas::mint);
                }
            }
            if(selected)stroke(p(-edge,-5),p(edge,-5),2.f,ink,.43f);
        }
        V2 corner=p(edge);
        quad(corner-x*3-z*3,corner+x*3-z*3,corner+x*3+z*3,corner-x*3+z*3,
             floor?accent:cream);
    }
    V2 player=project(eye.p.xz-plan.center)*(edge/plan.radius);
    if(simd_length_squared(player)>sq(53.f))player=simd_normalize(player)*53.f;
    arrow(center+player,9,night);
    arrow(center+player,6.7f,cream);
}

} // namespace sw
