#pragma once
#include "Inventory.hpp"
#include "Stroke.hpp"
#include "Mesh.hpp"

namespace sw::gear {
inline void arrow(Mesh& mesh,const Artifact& object,V3 tip,V3 direction,V3 right=X){
    auto pose=shaping::along(tip-direction*(.5f*object.length),direction,right);
    shaping::rigid(mesh,object.shape,pose);
}

// Local grasp frame. The palm is outside the tool, fingertips curve
// behind it, and the thumb opposes them on the camera-facing side.
inline void grasp(Mesh& g,Eye eye,V3 grip,V3 along,bool left){
    float mirror=left?-1.f:1.f;
    V3 side=unit(cross(eye.forward(),along))*mirror;
    V3 front=unit(cross(side,along))*mirror;
    auto p=[&](float x,float y,float z){return grip+side*x+along*y+front*z;};
    constexpr C skin=0xba7351,warm=0xd48a60,shade=0x935034;
    auto limb=[&](V3 a,V3 b,float r,float s,C tint){
        g.rod(a,b,r,s,8,tint,Loose,.18f);
    };
    V3 wrist=p(.071f,-.078f,.076f);
    V3 elbow=eye.p-eye.top()*.56f+eye.right()*(.398f*mirror)+eye.forward()*.12f;
    V3 arm=blend(wrist,elbow,.58f);
    limb(elbow,arm,.071f,.06f,skin);
    limb(arm,wrist,.061f,.043f,skin);
    limb(wrist,p(.054f,.005f,.013f),.044f,.04f,skin);
    limb(p(.048f,-.049f,-.012f),p(.046f,.024f,-.008f),.036f,.04f,skin);
    for(int digit=0;digit<4;digit++){
        float y=.025f-.022f*digit,t=1-.052f*digit;
        V3 a=p(.041f,y,-.017f),b=p(-.017f,y-.004f,-.036f);
        V3 c=p(-.041f,y-.009f,-.009f),d=p(-.032f,y-.017f,.021f-.003f*digit);
        limb(a,b,.017f*t,.015f*t,warm);
        limb(b,c,.015f*t,.014f*t,skin);
        limb(c,d,.014f*t,.011f*t,shade);
    }
    V3 a=p(.047f,-.023f,.031f),b=p(.015f,.008f,.046f),c=p(-.018f,.023f,.038f);
    limb(a,b,.028f,.019f,warm);limb(b,c,.019f,.015f,warm);
    g.box(blend(b,c,.69f)+front*.014f,side*.008f,along*.006f,front*.002f,0xe8ac7d,Loose);
}
struct BowHold {
    shaping::Frame frame;
    V3 nock,aim;
};
inline BowHold bowHold(Eye eye,const Artifact& weapon,float draw,float recoil,float clock,
                       const ArtifactRef& arrowhead,bool drawHand,Mesh* bent=nullptr,bool fullBody=false){
    V3 f=eye.forward(),r=eye.right(),u=eye.top();
    float tilt=.36f-.17f*draw+.035f*sinf(clock*1.8f);
    V3 along=u*cosf(tilt)+r*sinf(tilt);
    V3 side=cross(f,along);
    V3 grip=eye.p+f*(.626f+.162f*draw+.033f*recoil)
              +r*(-.232f+.159f*draw)+u*(-.149f+.086f*draw+.007f*sinf(clock*2.1f));
    // Leave room under the sight line for the knuckles at full draw.
    if(drawHand)grip+=(f*.125f-u*.072f-r*.040f)*draw;
    if(fullBody){
        // A shoulder is approximately one arm length from the bow grip.
        grip=eye.p+f*(.495f+.084f*draw+.013f*recoil)+r*(-.18f+.11f*draw)-u*(.20f-.085f*draw);
    }
    shaping::Frame pose{grip,side,along,-f};
    auto profile=workshop::profile(weapon.parts);
    float stroke=arrowhead?std::min(arrowhead->length*.78f,profile.capacity):profile.capacity;
    float tension=draw+recoil*.083f*sinf(21.f*recoil);
    auto local=workshop::limbPose(weapon.parts,tension,stroke,bent);
    return {pose,pose.point(local.nock),unit(pose.direction(local.rest-local.nock))};
}
inline void bow(Mesh& g,Eye eye,const Artifact& weapon,float draw,float recoil,float clock,ArtifactRef arrowhead,
                bool drawHand=false,bool showHand=true){
    Mesh bent;
    auto hold=bowHold(eye,weapon,draw,recoil,clock,arrowhead,drawHand,&bent,!showHand);
    shaping::rigid(g,bent,hold.frame);
    if(arrowhead)arrow(g,*arrowhead,hold.nock+hold.aim*arrowhead->length,hold.aim,hold.frame.x);
    if(showHand)grasp(g,eye,hold.frame.origin,hold.frame.y,true);
}

inline void stoneTool(Mesh& g,const Eye& eye,const Artifact& tool,const StoneEdge& edge,float phase,float time,float pull=0){
    auto p=strokePose(eye,edge,phase,time,pull);
    shaping::rigid(g,tool.shape,p.frame);
    grasp(g,eye,p.hand,p.frame.y,false);
}
}
