#pragma once
#include "Meadow.hpp"
namespace sw {
inline void mowerMesh(Mesh& g,const Mower& mower){
    if(!mower.equipped)return;
    const auto& pose=mower.pose;
    V3 x=pose.right,z=-pose.front,y=cross(z,x);
    auto p=[&](float a,float b,float c){return pose.center+a*x+b*y+c*z;};
    auto box=[&](float a,float b,float c,float w,float h,float d,C color,Material mat=Metal){
        g.box(p(a,b,c),x*w,y*h,z*d,color,mat);
    };
    constexpr C tyre=0x292a32,iron=0x435059,red=0xd44c25,cream=0xf4db96,brass=0xdd9a3f;
    V3 r=pose.rotor(),q=cross(r,y);
    g.box(p(0,0,0),r*mower.radius,y*.008f,q*.037f,0x76838c,Steel);
    g.rod(p(0,-.018,0),p(0,.126,0),.028f,.028f,8,iron,Metal);
    g.rod(p(0,.041f,0),p(0,.085f,0),.397f,.392f,24,0x662719,Metal);
    g.rod(p(0,.084,0),p(0,.145,0),.393f,.332f,24,red,Metal);
    box(0,.135,0,.325,.041,.254,red);
    box(0,.209,-.015,.216,.052,.157,iron);
    for(int k=0;k<5;k++)
        box(0,.184f+.018f*k,-.015,.232,.006,.174,k==4?cream:tyre);
    g.rod(p(0,.266,-.024),p(0,.334,-.024),.159,.145,14,tyre,Metal);
    g.rod(p(0,.332,-.024),p(0,.34,-.024),.079,.073,12,brass,Metal);
    for(int k=0;k<13;k++){
        float a=tau*k/13;
        V3 d=x*cosf(a)+z*sinf(a);
        g.box(p(0,.337,-.024)+d*.113f,d*.023f,y*.005f,cross(d,y)*.009f,iron,Metal);
    }
    box(0,.177,.226,.178,.024,.052,red);
    box(0,.202,.222,.117,.006,.032,mower.powered?0x71ff94:0x484a40,mower.powered?Lamp:Metal);
    V3 back=unit(V3{z.x,0,z.z}),side=cross(Y,back);
    V3 grip=pose.center+back*1.17f+Y*.717f;
    for(int k:{-1,1}){
        for(int l:{-1,1}){
            float y0=.119f-mower.clearance;
            V3 a=p(0,y0,l*.296f);
            V3 b=a+x*(k*.397f);
            g.rod(a,b,.021,.021,6,tyre,Metal);
            g.rod(b-x*.052f,b+x*.052f,.127,.127,14,tyre,Metal);
            g.rod(b-x*.061f,b+x*.061f,.081,.081,12,cream,Metal);
            g.rod(b-x*.069f,b+x*.069f,.037,.037,8,iron,Metal);
            for(int i=0;i<13;i++){
                float angle=tau*i/13;
                V3 u=y*cosf(angle)+z*sinf(angle);
                g.box(b+u*.125f,x*.053f,u*.005f,cross(x,u)*.016f,0x393842,Metal);
            }
            g.rod(p(k*.29f,.126f,l*.148f),b,.034,.03,6,red,Metal);
        }
        V3 a=p(k*.24f,.128,.207),c=grip+side*(k*.295f),b=blend(a,c,.81f);
        g.rod(a,b,.022,.022,7,0xabb7b6,Steel);
        g.rod(b,c,.026,.027,7,tyre,Metal);
        g.rod(a,blend(a,c,.24f),.033,.026,7,iron,Metal);
    }
    g.rod(grip-side*.292f,grip+side*.292f,.031,.031,9,tyre,Metal);
    g.box(grip+Y*.011f,side*.096f,Y*.036f,back*.055f,red,Metal);
}
inline void clippingStrip(Mesh& g,const Meadow& meadow,const Cutting& c,bool){
    const auto& source=meadow.stems[c.source];
    ClippedRibbon ribbon(source,c);
    if(c.hi==1)if(auto head=meadow.flowers.find(c.source))
        meadow.flowers.draw(g,*head,Blossoms::frame(ribbon));
    for(int k=1;k<ribbon.count;k++){
        V3 a=ribbon.p[k-1],b=ribbon.p[k];
        V3 u=ribbon.edge[k-1],v=ribbon.edge[k];
        V3 normal=face(a-u,b-v,a+u);
        if(normal.y<0)normal=-normal;
        auto vertex=[&](V3 point,float t){
            V3 light=blend(V3{.549f,.608f,.685f},V3{1.19f,1.18f,1.057f},t);
            g.v.emplace_back(point,normal,hex(rgb(source.color)*light),Grass);
        };
        float start=ribbon.t[k-1],end=ribbon.t[k];
        vertex(a-u,start);vertex(a+u,start);vertex(b-v,end);
        if(end<1){
            vertex(b-v,end);vertex(a+u,start);vertex(b+v,end);
        }
    }
}
// Settled strips are append only between ground edits. Keep them out of
// the transient mesh and upload only the tail that landed this frame.
struct Litter {
    int revision=0;
    size_t rendered=0;
    Mesh mesh;
    void update(Mesh& moving,const Meadow& meadow){
        if(revision!=meadow.landingRevision||rendered>meadow.settled.size()){
            revision=meadow.landingRevision;
            rendered=0;
            mesh.v.clear();
        }
        while(rendered<meadow.settled.size())
            clippingStrip(mesh,meadow,meadow.settled[rendered++],true);
        for(auto& c:meadow.airborne)clippingStrip(moving,meadow,c,false);
    }
};
}
