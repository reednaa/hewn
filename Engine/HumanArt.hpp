#pragma once
#include "Human.hpp"

namespace sw::anatomy {

// Build both views in the same section frames as the collision solver.
struct Figure {
    Mesh& mesh;
    const Human& body;
    shaping::Frame f;
    static constexpr C skin=0xc67e55,light=0xe5a078,hair=0x41271f,beard=0x64392a;
    static constexpr C cloth=0x40736a,edge=0x26514f,linen=0xc9b68c,leather=0x6f3927,
                       dark=0x422d26,gold=0xe0a24a,iron=0x4a5051,boot=0x50392d;
    void rod(V3 a,V3 b,float r,float end,C color,int sides=8){
        mesh.rod(f.point(a),f.point(b),r,end,sides,color,Loose,.14f);
    }
    void box(V3 p,V3 r,C color){
        mesh.box(f.point(p),f.x*r.x,f.y*r.y,f.z*r.z,color,Loose);
    }
    void strip(Ring a,Ring b,C color,int n=14,float shift=0){
        auto pt=[&](Ring r,int i){
            float t=tau*(i%n)/n+shift;
            return f.point({r.x*cosf(t),r.y,r.z*sinf(t)+r.back});
        };
        V3 l=pt(a,0),h=pt(b,0);
        for(int i=1;i<=n;i++){
            auto next=pt(a,i),top=pt(b,i);
            mesh.quad(l,h,top,next,color,Loose);
            l=next;h=top;
        }
    }
    void oval(V3 c,V3 r,C color,int n=10){
        auto save=f;
        f.origin=f.point(c);
        Ring last{-r.y,0,0};
        for(int i=1;i<=6;i++){
            float t=pi*(i/6.f-.5f),k=i==6?0:cosf(t);
            Ring ring{r.y*sinf(t),k*r.x,k*r.z};
            strip(last,ring,color,n);
            last=ring;
        }
        f=save;
    }
    void band(float y,float h,float x,float z,C color,float back=0){
        strip({y,x,z,back},{y+h,x,z,back},color,16);
    }
    void head(){
        // Cheek planes, lashes and a braided crown.
        oval({0,.054f,.012f},{.090f,.072f,.100f},hair,14);
        oval({0,.009f,.069f},{.078f,.096f,.052f},hair);
        oval({0,.106f,.086f},{.045f,.046f,.052f},beard);
        rod({0,.085f,.078f},{0,.098f,.085f},.040f,.038f,gold);
        for(float s:{-1.f,1.f}){
            oval({s*.081f,-.019f,.002f},{.015f,.028f,.016f},skin,8);
            rod({s*.068f,.051f,-.037f},{s*.079f,-.041f,-.023f},.024f,.010f,hair);
            rod({s*.074f,-.028f,-.027f},{s*.047f,-.090f,-.053f},.011f,.026f,beard);
            rod({s*.053f,-.086f,-.056f},{0,-.105f,-.069f},.023f,.031f,beard);
            rod({s*.063f,.013f,-.065f},{s*.012f,.010f,-.100f},.006f,.007f,hair);
            rod({0,-.051f,-.094f},{s*.034f,-.062f,-.084f},.008f,.009f,beard);
            bool open=body.sight(s>0)>.15f&&body.alert()>0;
            V3 eye={s*.032f,-.002f,-.089f};
            oval(eye,{.017f,open?.0078f:.002f,.008f},open?0xffedce:beard,8);
            if(open)oval(eye-Z*.007f,{.0058f,.006f,.003f},0x142728,8);
        }
        for(int i=-3;i<=3;i++){
            float x=i*.022f;
            rod({x,.040f+.003f*i,-.076f+.003f*i*i},{x+.017f,.088f,-.036f},.019f,.023f,
                i%2?0x4e2f24:hair);
        }
        rod({0,.003f,-.092f},{0,-.037f,-.104f},.009f,.014f,light);
        rod({-.018f,-.069f,-.092f},{.018f,-.069f,-.092f},.003f,.003f,dark);
    }
    void clothes(int part,bool grasp){
        float side=(part-LArm)%2?1.f:-1.f;
        if(part==Chest){
            // Leather baldric over a fitted sea-green tunic.
            V3 prior{};
            for(int i=0;i<=12;i++){
                float u=i/12.f,y=.116f-u*.279f;
                auto r=sections()[Chest].slice(y);
                float x=blend(-.117f,.103f,u);
                V3 p={x,y,-r.z*sqrtf(1-sq(x/r.x))-.008f};
                if(i){
                    rod(prior,p,.018f,.018f,leather);
                    rod(prior+V3{.010f,0,-.014f},p+V3{.010f,0,-.014f},.0018f,.0018f,gold,5);
                }
                if(i==4)oval(p-Z*.021f,{.021f,.021f,.007f},gold);
                prior=p;
            }
            for(float s:{-1.f,1.f}){
                oval({s*.170f,.097f,0},{.078f,.061f,.081f},edge);
                oval({s*.155f,.122f,0},{.077f,.038f,.083f},cloth);
                rod({s*.016f,.10f,-.098f},{s*.154f,.14f,-.066f},.013f,.020f,edge);
            }
            strip({.059f,.074f,.043f,-.081f},{.134f,.130f,.076f,-.031f},0xa34526);
            strip({.105f,.126f,.085f,-.025f},{.153f,.099f,.084f,-.013f},0xd26832);
        }else if(part==Neck){
            strip({-.047f,.105f,.095f},{.001f,.073f,.074f},0xc75229);
            band(-.024f,.012f,.093f,.088f,0xf09946);
        }else if(part==Belly){
            rod({.079f,.117f,-.081f},{.120f,-.063f,-.042f},.018f,.019f,leather);
            strip({-.13f,.175f,.122f},{-.040f,.145f,.11f},edge);
            band(-.070f,.062f,.153f,.113f,dark);
            band(-.061f,.044f,.155f,.114f,leather);
            box({0,-.04f,-.115f},{.033f,.026f,.007f},gold);
            box({0,-.04f,-.123f},{.023f,.015f,.004f},dark);
            box({0,-.04f,-.128f},{.016f,.003f,.002f},gold);
            for(float s:{-1.f,1.f})box({s*.070f,-.042f,-.103f},{.009f,.037f,.007f},dark);
        }else if(part==Hips){
            strip({-.088f,.187f,.128f},{.101f,.162f,.12f},edge);
            band(-.09f,.010f,.187f,.129f,0xb48a4d);
            box({.141f,.042f,-.074f},{.043f,.047f,.038f},leather);
            box({.141f,.068f,-.111f},{.045f,.023f,.008f},0x945232);
            oval({.141f,.051f,-.122f},{.008f,.009f,.004f},gold,8);
        }else if(part==LArm||part==RArm){
            band(-.145f,.037f,.059f,.060f,edge);
            band(-.12f,.009f,.06f,.061f,linen);
        }else if(part==LFore||part==RFore){
            strip({-.112f,.042f,.042f},{.051f,.059f,.063f},leather);
            for(float y:{-.114f,.036f}){
                float r=y>0?.064f:.048f;
                band(y,.022f,r,r,dark);
                band(y+.007f,.006f,r+.001f,r+.001f,gold);
            }
            for(int k=0;k<3;k++)rod({side*-.022f,-.077f+k*.035f,-.042f},
                {side*.024f,-.056f+k*.035f,-.051f},.003f,.003f,linen);
        }else if(part==LHand||part==RHand){
            for(auto& t:sections()[part].paths)if(t.type==Skin){
                if(grasp&&t.radius<.012f){
                    V3 knuckle=blend(t.a,t.b,.35f);
                    V3 mid=knuckle+V3{0,-.009f,.028f};
                    V3 tip=mid+V3{0,.019f,.010f};
                    rod(t.a,knuckle,.011f,.010f,skin);
                    rod(knuckle,mid,.011f,.010f,light);
                    rod(mid,tip,.010f,.008f,skin);
                    oval(mid,{.010f,.010f,.010f},light,6);
                }else{
                    rod(t.a,t.b,t.radius,t.radius*.78f,light);
                    oval(t.b,{.008f,.009f,.008f},skin,6);
                }
            }
        }else if(part==LThigh||part==RThigh){
            band(-.106f,.029f,.075f,.087f,dark);
            box({side*.071f,-.090f,0},{.008f,.017f,.021f},gold);
        }else if(part==LCalf||part==RCalf){
            oval({0,.194f,-.037f},{.061f,.065f,.04f},iron);
            strip({-.201f,.047f,.055f},{.106f,.074f,.080f},boot);
            strip({.055f,.079f,.085f},{.114f,.078f,.083f},leather);
            band(.091f,.010f,.080f,.086f,0xc48949);
            for(int k=0;k<3;k++){
                float y=-.151f+.051f*k;
                float r=.056f+k*.005f;
                band(y,.016f,r,r+.008f,dark);
            }
        }else if(part==LFoot||part==RFoot){
            band(-.049f,.021f,.057f,.139f,dark);
            oval({0,-.014f,-.080f},{.055f,.038f,.064f},leather,12);
        }
    }
    void anatomyView(int part,const Section& shape){
        auto& damage=body.lost[part];
        auto tint=[&](Tissue t){return mixColor(materials[t].color,0x7d1228,saturate(damage[t]/34.f));};
        for(auto& t:shape.paths){
            if(t.type==Skin)rod(t.a,t.b,.005f,.004f,tint(Bone),6);
            else rod(t.a,t.b,t.radius,t.radius,tint(t.type),t.type==Bone?8:6);
        }
        for(auto& organ:shape.organs){
            if(part==Head&&organ.type==Bone)continue;
            if(organ.type==Bowel){
                // Fold the intestinal volume into loops within its envelope.
                for(int i=0;i<5;i++){
                    float y=-.084f+.020f*i;
                    float width=.089f-.008f*sq(i-2.f),z=-.026f+.005f*sinf(i);
                    C col=shade(tint(Bowel),.9f+.06f*i);
                    rod({-width,y,z},{width,y+.007f,z},.016f,.015f,col);
                    float side=i%2?-1.f:1.f;
                    oval({side*width,y+.011f,z},{.019f,.019f,.017f},col);
                }
                for(int i=0;i<17;i++){
                    float t=pi*i/16;
                    oval({.092f*cosf(t),.067f*sinf(t)-.061f,-.046f},{.016f,.017f,.017f},0xbd6652,8);
                }
                continue;
            }
            oval(organ.center,organ.radii,tint(organ.type),14);
        }
        if(part==Head){
            for(int i=0;i<2;i++){
                float x=i?.032f:-.032f;
                C bone=tint(Bone);
                for(int j=0;j<10;j++){
                    float t=tau*j/10;
                    oval({x+.021f*cosf(t),.020f*sinf(t),-.076f},{.006f,.007f,.006f},bone,6);
                }
                rod({x*1.85f,-.014f,-.043f},{x*1.65f,-.074f,-.040f},.011f,.012f,bone);
                rod({x*1.65f,-.074f,-.040f},{0,-.084f,-.071f},.012f,.012f,bone);
                rod({x*1.85f,-.014f,-.043f},{0,-.043f,-.080f},.013f,.016f,bone);
                for(int j=0;j<4;j++)
                    box({x*.225f*(j+.5f),-.063f,-.081f+.002f*j},{.003f,.008f,.005f},0xfff2ce);
                for(int j=0;j<6;j++){
                    float angle=(j-2.5f)*.42f;
                    oval({x,.044f+.038f*cosf(angle),.013f+.060f*sinf(angle)},
                         {.029f,.018f,.018f},shade(tint(Brain),.94f+.045f*(j%2)),8);
                }
                oval({x,0,-.090f},{.008f,.008f,.004f},0x183238);
                rod({x,0,-.076f},{0,.012f,-.006f},.004f,.006f,tint(Nerve));
            }
        }
        if(part==Chest){
            for(float s:{-1.f,1.f}){
                rod({0,.043f,-.007f},{s*.078f,.011f,-.055f},.010f,.007f,tint(Throat));
                rod({0,.093f,0},{s*.173f,.091f,0},.007f,.005f,tint(Vessel));
                rod({s*.173f,.091f,0},{s*.158f,.030f,-.013f},.006f,.004f,tint(Vessel));
                oval({s*.111f,.044f,.066f},{.057f,.072f,.013f},tint(Bone));
            }
            for(int i=0;i<10;i++){
                float a=i*pi/9;
                oval({-.036f+.025f*cosf(a),.012f+.022f*sinf(a),-.061f},
                     {.008f,.009f,.008f},tint(Heart),7);
            }
        }
        if(part==Chest||part==Belly||part==Neck){
            float back=shape.paths.front().a.z;
            for(float y=shape.paths.front().a.y;y<shape.paths.front().b.y;y+=.028f)
                oval({0,y,back-.007f},{.024f,.012f,.022f},tint(Bone),8);
        }
        if(part==Hips)for(float x:{-.088f,.088f})oval({x,-.06f,0},{.037f,.04f,.040f},tint(Bone));
        if((part>=LArm&&part<=RFore)||(part>=LThigh&&part<=RCalf)){
            auto a=shape.rings.front(),b=shape.rings.back();
            float r=part>=LThigh?.034f:.022f;
            for(float y:{a.y+.017f,b.y-.016f})oval({0,y,0},{r,r,r},tint(Bone),8);
            // Leave the central half exposed so the supporting bones
            // and the routes of the nerves are visible from the front.
            float side=(part-LArm)%2?1.f:-1.f;
            for(int i=0;i<3;i++){
                float y=(a.y+b.y)*.5f;
                auto ring=shape.slice(y);
                for(float dir:{-1.f,1.f})
                    rod({side*ring.x*.66f,y+dir*(b.y-a.y)*.29f,ring.z*(i-1)*.39f},
                        {0,dir>0?b.y-.011f:a.y+.012f,0},.009f,.004f,tint(Tendon));
                oval({side*ring.x*.70f,y,ring.z*(i-1)*.39f},
                     {ring.x*.27f,(b.y-a.y)*.38f,ring.z*.24f},shade(tint(Muscle),.90f+.12f*i),8);
            }
        }
    }
    void draw(bool striking,bool bow){
        for(int part=0;part<Parts;part++){
            if(!body.inspect&&(part==Head||part==Neck||(striking&&part>=LArm&&part<=RHand)))continue;
            f=body.pose[part];
            auto& shape=sections()[part];
            if(body.inspect&&body.inside){anatomyView(part,shape);continue;}
            C color=part<=Neck?skin:part<=RArm?cloth:part<=RHand?skin:part<=RCalf?0x42414a:boot;
            auto last=shape.rings.front();
            strip({last.y,0,0,last.back},last,color,16);
            for(size_t j=1;j<shape.rings.size();j++){
                auto next=shape.rings[j];strip(last,next,color,16);last=next;
            }
            strip(last,{last.y,0,0,last.back},color,16);
            if(part==Head)head();else clothes(part,bow&&(!body.inspect||body.reach>.5f));
        }
        for(auto [id,loss]:body.wounds){
            int part=id>>24;
            if(!body.inspect&&part==Head)continue;
            auto p=Human::site(id);
            f=body.pose[part];
            if(body.inspect&&body.inside){
                rod(p-Y*.002f,p+Y*.002f,.003f,.003f,0x79212a,5);
            }else if(sections()[part].at(p)==Skin){
                auto r=sections()[part].slice(p.y);
                V3 n=unit(V3{p.x,0,p.z-r.back});
                rod(p-n*.003f,p+n*.014f,.005f,.003f+.002f*loss,0x922b22,6);
            }
        }
    }
};
}
