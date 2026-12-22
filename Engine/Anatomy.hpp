#pragma once
#include "Forearm.hpp"

namespace sw::anatomy {

// Local +X is the player's right, +Y points up a limb, -Z is anterior.
// Each section keeps its own material coordinates as the joints move.
enum Part { Head,Neck,Chest,Belly,Hips, LArm,RArm,LFore,RFore,LHand,RHand,
            LThigh,RThigh,LCalf,RCalf,LFoot,RFoot,Parts };
constexpr const char* names[]={"Head","Neck","Chest","Abdomen","Pelvis","Left arm","Right arm",
    "Left forearm","Right forearm","Left hand","Right hand","Left thigh","Right thigh",
    "Left shin","Right shin","Left foot","Right foot"};
enum Tissue { Air,Skin,Fat,Muscle,Tendon,Vessel,Bone,Nerve,Spinal,Brain,LeftEye,RightEye,
              Throat,Heart,LeftLung,RightLung,Liver,Stomach,Spleen,LeftKidney,RightKidney,
              Bowel,Bladder,Vein,Tissues };
// Fracture work per site is a gameplay parameter, in joules.
struct Material {const char* name; C color;float work;};
constexpr Material materials[]={
    {"Air",0,0},{"Skin",0xd99168,.20f},{"Fat",0xf5c77e,.037f},{"Muscle",0xa94a44,.082f},
    {"Tendon",0x88dcbd,.21f},{"Artery",0xf63543,.046f},{"Bone",0xffedbd,1.16f},{"Nerve",0xffc631,.08f},
    {"Spinal cord",0xffd354,.097f},{"Brain",0xe6968a,.058f},{"Left eye",0x71dad9,.032f},
    {"Right eye",0x71dad9,.032f},{"Airway",0x96caba,.089f},{"Heart",0xdf3039,.105f},
    {"Left lung",0xdc7777,.043f},{"Right lung",0xe38b80,.043f},{"Liver",0x8f3830,.075f},
    {"Stomach",0xf3ac83,.048f},{"Spleen",0x924561,.065f},{"Left kidney",0xc8434c,.074f},
    {"Right kidney",0xc8434c,.074f},{"Intestine",0xd48664,.053f},{"Bladder",0xdbac68,.052f},{"Vein",0x684bc9,.041f}
};
static_assert(std::size(materials)==Tissues);
struct Ring {float y,x,z,back=0;};
struct Organ {Tissue type;V3 center,radii;};
struct Tract {Tissue type;V3 a,b;float radius;};
struct Section {
    std::vector<Ring> rings;
    std::vector<Organ> organs;
    std::vector<Tract> paths;
    std::vector<Tract> veins;
    V3 bounds{};
    void organ(Tissue type,V3 center,V3 radii){organs.push_back({type,center,radii});}
    void tube(Tissue type,V3 a,V3 b,float r){paths.push_back({type,a,b,r});}
    void spine(float bottom,float top,float back){
        tube(Spinal,{0,bottom,back},{0,top,back},.007f);
        tube(Bone,{0,bottom,back-.006f},{0,top,back-.006f},.016f);
    }
    Ring slice(float y)const{
        for(size_t i=1;i<rings.size();i++)if(y<=rings[i].y){
            auto a=rings[i-1],b=rings[i];
            float d=saturate((y-a.y)/(b.y-a.y));
            return {y,blend(a.x,b.x,d),blend(a.z,b.z,d),blend(a.back,b.back,d)};
        }
        return rings.back();
    }
    Tissue at(V3 p)const{
        if(simd_any(simd_abs(p)>bounds))return Air;
        auto r=slice(p.y);
        float depth=std::min({(1-sqrtf(sq(p.x/r.x)+sq((p.z-r.back)/r.z)))*std::min(r.x,r.z),
                              p.y-rings.front().y,rings.back().y-p.y});
        // The digits extend past the palm. Their curved outer surfaces
        // are included even where the palm has no cross-section.
        if(depth<.003f){
            for(auto& t:paths)if(t.type==Skin){
                V3 d=t.b-t.a;
                float u=saturate(simd_dot(p-t.a,d)/simd_length_squared(d));
                float radius=simd_distance(p,t.a+u*d);
                if(radius<t.radius)return radius<t.radius*.45f?Bone:radius<t.radius*.8f?Tendon:Skin;
            }
            return depth<0?Air:Skin;
        }
        for(auto& t:paths){
            if(t.type==Skin)continue;
            V3 d=t.b-t.a;
            float u=saturate(simd_dot(p-t.a,d)/simd_length_squared(d));
            if(simd_distance_squared(p,t.a+u*d)<sq(t.radius))return t.type;
        }
        for(auto& o:organs)if(simd_length_squared((p-o.center)/o.radii)<1)return o.type;
        for(auto& t:veins){
            V3 d=t.b-t.a;
            float u=saturate(simd_dot(p-t.a,d)/simd_length_squared(d));
            if(simd_distance_squared(p,t.a+u*d)<sq(t.radius))return Vein;
        }
        return depth<.008f?Fat:Muscle;
    }
};
inline const auto& sections(){
    static const auto data=[]{
        std::array<Section,Parts> s;
        auto& h=s[Head];
        h.rings={{-.113f,.036f,.046f,-.034f},{-.081f,.065f,.079f,-.012f},{-.017f,.080f,.096f},
                 {.041f,.082f,.096f,.004f},{.087f,.061f,.076f,.008f},{.109f,.026f,.035f,.010f}};
        h.organ(LeftEye,{-.032f,0,-.077f},{.013f,.013f,.014f});
        h.organ(RightEye,{.032f,0,-.077f},{.013f,.013f,.014f});
        h.organ(Brain,{0,.041f,.014f},{.065f,.054f,.073f});
        h.organ(Bone,{0,.024f,.005f},{.078f,.082f,.089f});
        h.organ(Bone,{0,-.066f,-.041f},{.058f,.031f,.044f});
        auto& n=s[Neck];
        n.rings={{-.081f,.076f,.069f},{.008f,.051f,.054f},{.080f,.058f,.059f}};
        n.spine(-.075f,.076f,.027f);
        n.tube(Throat,{0,-.070f,-.030f},{0,.075f,-.030f},.013f);
        auto& c=s[Chest];
        c.rings={{-.137f,.136f,.097f},{-.072f,.159f,.112f},{.056f,.182f,.119f},
                 {.116f,.186f,.099f},{.152f,.084f,.071f}};
        c.spine(-.147f,.143f,.075f);
        c.tube(Bone,{0,-.058f,-.096f},{0,.098f,-.092f},.009f);
        c.tube(Vessel,{-.016f,-.142f,.035f},{-.016f,.094f,.035f},.008f);
        c.tube(Throat,{0,.036f,-.008f},{0,.149f,-.008f},.013f);
        c.organ(Heart,{-.033f,-.037f,-.047f},{.045f,.057f,.043f});
        auto& b=s[Belly];
        b.rings={{-.119f,.145f,.101f},{-.044f,.128f,.091f},{.061f,.132f,.097f},{.121f,.144f,.103f}};
        b.spine(-.115f,.117f,.064f);
        b.tube(Vessel,{-.016f,-.119f,.031f},{-.016f,.119f,.031f},.008f);
        b.organ(Liver,{.057f,.063f,-.024f},{.077f,.046f,.055f});
        b.organ(Stomach,{-.052f,.054f,-.036f},{.051f,.048f,.041f});
        b.organ(Spleen,{-.099f,.068f,.004f},{.023f,.046f,.031f});
        b.organ(Bowel,{0,-.042f,-.012f},{.112f,.069f,.069f});
        auto& hips=s[Hips];
        hips.rings={{-.102f,.115f,.074f},{-.043f,.161f,.108f,.009f},{.048f,.154f,.105f},{.103f,.134f,.093f}};
        hips.spine(.006f,.099f,.065f);
        hips.organ(Bladder,{0,-.012f,-.037f},{.042f,.043f,.034f});
        for(int i=0;i<2;i++){
            float side=i?1.f:-1.f;
            n.tube(Vessel,{side*.033f,-.072f,-.009f},{side*.032f,.078f,-.009f},.005f);
            c.organ(i?RightLung:LeftLung,{side*.081f,.009f,0},{.067f,.111f,.083f});
            c.tube(Bone,{0,.11f,-.074f},{side*.167f,.097f,-.035f},.009f);
            for(int j=0;j<8;j++){
                float y=-.111f+.031f*j;
                auto arc=[&](int k){
                    float t=k*pi/10;
                    auto r=c.slice(y);
                    return V3{side*(r.x-.021f)*sinf(t),y-.016f*cosf(t),(.079f-r.z)*.5f-(r.z-.027f)*cosf(t)};
                };
                for(int k=j<2?2:0;k<10;k++)c.tube(Bone,arc(k),arc(k+1),.0054f);
            }
            b.organ(i?RightKidney:LeftKidney,{side*.061f,.021f,.048f},{.029f,.051f,.026f});
            hips.tube(Bone,{0,.023f,.066f},{side*.110f,.045f,.003f},.027f);
            hips.tube(Bone,{side*.110f,.045f,.003f},{side*.087f,-.059f,-.007f},.026f);
            hips.tube(Bone,{side*.087f,-.059f,-.007f},{0,-.044f,-.058f},.016f);
            hips.tube(Vessel,{-.016f,.096f,.031f},{side*.063f,-.092f,-.029f},.006f);
            auto& a=s[LArm+i];
            a.rings={{-.164f,.042f,.042f},{-.062f,.053f,.062f},{.065f,.059f,.064f},{.141f,.064f,.063f},{.189f,.031f,.031f}};
            a.tube(Bone,{0,-.142f,0},{0,.151f,0},.014f);
            auto& f=s[LFore+i];
            f.rings={{-.142f,.034f,.033f},{-.028f,.046f,.046f},{.082f,.058f,.061f},{.145f,.047f,.046f}};
            f.tube(Bone,{-.016f,-.136f,0},{-.021f,.136f,0},.010f);
            f.tube(Bone,{.016f,-.136f,0},{.021f,.136f,0},.010f);
            for(float x:{-.011f,.006f})f.tube(Tendon,{x,-.139f,-.018f},{x,.065f,-.024f},.005f);
            for(auto p:{LArm+i,LFore+i}){
                s[p].tube(Vessel,{-.026f*side,-.129f,-.007f},{-.033f*side,.138f,-.007f},.0048f);
                s[p].tube(Nerve,{0,-.136f,.021f},{0,.135f,.024f},.005f);
            }
            auto& hand=s[LHand+i];
            hand.rings={{-.045f,.037f,.021f},{-.018f,.046f,.024f},{.037f,.035f,.025f},{.059f,.028f,.021f}};
            for(int d=0;d<4;d++){
                float x=side*(d-1.5f)*.019f;
                hand.tube(Bone,{x,-.039f,0},{x*.48f,.045f,0},.005f);
                hand.tube(Tendon,{x,-.038f,-.011f},{x*.5f,.043f,-.012f},.004f);
                hand.tube(Skin,{x,-.039f,0},{x*1.17f,-.113f+.006f*sq(d-1.f),-.014f},.009f);
            }
            hand.tube(Skin,{-side*.026f,.026f,-.009f},{-side*.062f,-.025f,-.035f},.014f);
            auto& thigh=s[LThigh+i];
            thigh.rings={{-.215f,.055f,.059f},{-.106f,.069f,.080f},{.058f,.084f,.091f},{.209f,.082f,.086f}};
            thigh.tube(Bone,{0,-.200f,0},{0,.200f,0},.021f);
            thigh.tube(Vessel,{-.028f*side,-.205f,-.024f},{-.041f*side,.205f,-.039f},.007f);
            thigh.tube(Nerve,{0,-.205f,.037f},{0,.206f,.050f},.006f);
            auto& leg=s[LCalf+i];
            leg.rings={{-.212f,.038f,.046f},{-.100f,.043f,.050f},{.070f,.065f,.071f,.009f},{.201f,.055f,.061f}};
            leg.tube(Bone,{-.009f*side,-.194f,-.009f},{-.008f*side,.196f,-.014f},.016f);
            leg.tube(Bone,{.022f*side,-.186f,0},{.032f*side,.197f,0},.008f);
            leg.tube(Bone,{0,.188f,-.039f},{0,.211f,-.036f},.023f);
            leg.tube(Tendon,{0,-.204f,.030f},{0,-.015f,.046f},.007f);
            leg.tube(Nerve,{0,-.193f,.009f},{0,.193f,.021f},.005f);
            leg.tube(Vessel,{-.025f*side,-.191f,.005f},{-.034f*side,.187f,0},.005f);
            auto& foot=s[LFoot+i];
            foot.rings={{-.046f,.045f,.124f},{-.009f,.052f,.132f},{.025f,.049f,.105f,.019f},{.062f,.038f,.050f,.067f}};
            for(int d=-2;d<=2;d++)foot.tube(Bone,{d*.006f,.008f,.073f},{d*.018f,-.019f,-.100f},.007f);
            foot.tube(Tendon,{0,.047f,.083f},{0,-.002f,.098f},.009f);
        }
        // Vein centre lines run from the periphery back to the heart.
        // Radii are continuous in local space, independent of the voxel pitch.
        auto vein=[&](int part,V3 a,V3 b,float r){s[part].veins.push_back({Vein,a,b,r});};
        vein(Chest,V3{.020f,-.136f,.017f},V3{.018f,.088f,.022f},.009f);
        vein(Belly,V3{.020f,-.113f,.017f},V3{.020f,.114f,.017f},.008f);
        for(int i=0;i<2;i++){
            float side=i?1.f:-1.f;
            vein(Head,V3{.048f*side,.060f,.005f},V3{.023f*side,-.077f,.012f},.0025f);
            vein(Neck,V3{.038f*side,.066f,.008f},V3{.042f*side,-.068f,.012f},.005f);
            vein(Chest,V3{.161f*side,.080f,.005f},V3{.018f,.070f,.022f},.0055f);
            vein(Hips,V3{.066f*side,-.079f,.004f},V3{.020f,.095f,.017f},.006f);
            vein(LArm+i,V3{.013f*side,-.142f,-.032f},V3{.022f*side,.145f,-.044f},.0026f);
            vein(LFore+i,V3{.015f*side,-.129f,-.022f},V3{.020f*side,.102f,-.042f},.002f);
            vein(LFore+i,V3{-.018f*side,-.115f,.018f},V3{.020f*side,.102f,-.042f},.002f);
            vein(LHand+i,V3{.014f*side,-.036f,.011f},V3{.013f*side,.045f,.014f},.002f);
            vein(LThigh+i,V3{-.039f*side,-.197f,.009f},V3{-.056f*side,.199f,.006f},.0057f);
            vein(LCalf+i,V3{-.022f*side,-.180f,.024f},V3{-.038f*side,.185f,.021f},.0037f);
            vein(LFoot+i,V3{.023f*side,-.004f,-.094f},V3{-.016f*side,.036f,.071f},.0021f);
        }
        for(auto& p:s){
            for(auto r:p.rings)p.bounds=simd_max(p.bounds,V3{r.x,fabsf(r.y),r.z+fabsf(r.back)});
            for(auto t:p.paths)p.bounds=simd_max(p.bounds,simd_max(simd_abs(t.a),simd_abs(t.b))+t.radius);
        }
        return s;
    }();
    return data;
}
}
