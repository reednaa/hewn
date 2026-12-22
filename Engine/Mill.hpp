#pragma once
#include "Plants.hpp"
#include "Buildings.hpp"
namespace sw {
inline void maple(Mesh& g,RNG& r,V3 p,float h,C leaves,int detail){
    float width=h*r.range(.022f,.046f);
    V3 lean=radial(r.f()*tau)*r.range(.013f,.127f)*h;
    V3 a=p-Y*.36f,b=p+Y*h*.39f+lean*.42f,c=p+Y*h*.67f+lean;
    C bark=shade(0x644037,r.range(.65f,1.07f));
    int lower=treeparts::rod(g,-1,TreeRole::Trunk,a,b,width*1.24f,width*.74f,7,bark);
    int upper=treeparts::rod(g,lower,TreeRole::Trunk,b,c,width*.77f,width*.54f,6,bark);
    if(detail>0){
        V3 collar=p+Y*std::min(.30f,width*1.4f);
        for(int i=0;i<5;i++){
            V3 n=radial(i*1.26f+r.f()*.37f);
            treeparts::rod(g,lower,TreeRole::Root,collar,p+(n*3.f-Y*.88f)*width,width*.94f,.045f,5,bark);
            V3 fork=p+Y*h*r.range(.24f,.54f)+lean*.42f;
            treeparts::rod(g,fork.y<b.y?lower:upper,TreeRole::Branch,fork,fork+(n+Y)*width*2.28f,.103f,.027f,5,bark);
        }
    }
    float angle=r.f()*tau;
    int shoots=detail==0?5:detail==1?9:13;
    for(int j=0;j<shoots;j++){
        float f=float(j)/shoots;
        V3 d=radial(angle+j*2.4f);
        V3 ori=blend(b,c,f);
        V3 elbow=ori+(d*r.range(.09f,.25f)+Y*r.range(.04f,.19f))*h;
        V3 q=elbow+(d*r.range(.04f,.15f)+Y*r.range(.06f,.18f))*h;
        float rad=h*r.range(.11f,.23f);
        C shadeLeaf=shade(leaves,r.range(.79f,1.26f));
        int limb,end;
        if(detail>0){
            limb=treeparts::rod(g,upper,TreeRole::Branch,ori,elbow,width*.55f,width*.26f,5,bark);
            end=treeparts::rod(g,limb,TreeRole::Extension,elbow,q,width*.28f,.027f,5,bark);
        }else limb=end=treeparts::rod(g,upper,TreeRole::Branch,ori,q,width*.52f,0.f,3,bark);
        crown(g,r,q,V3{rad,rad*r.range(.76f,1.28f),rad},shadeLeaf,detail==0?3:detail==1?13:42,6,V3{},end,q);
        if(detail>1)for(int i=0;i<5;i++){
            V3 arm=radial(i*2.41f+angle);
            V3 tip=q+arm*rad*.78f+Y*rad*r.range(-.59f,.7f);
            int twig=treeparts::rod(g,limb,TreeRole::Branch,elbow,tip,width*.24f,.019f,4,bark);
            crown(g,r,tip,V3{.64f,.54f,.59f}*rad,shade(shadeLeaf,r.range(.72f,1.17f)),26,5,V3{},twig,tip);
        }
    }
}
inline void wheelHouse(Mesh& g,RNG& r){
    constexpr C wood=0x6a3425,bright=0xab5827,oak=0x76341e,cream=0xffcc81,roof=0x6c3840,iron=0x36303a;
    V3 p{3.74f,.27f,-5.67f};
    g.block(p+Y*.19f,{3.44f,.68f,2.29f},0x867364,Stone);
    g.block(p+Y*2.63f,{3.29f,1.97f,2.24f},cream,Plaster);
    for(float h:{.79f,2.56f,4.51f})g.block(p+Y*h,{3.42f,.108f,2.39f},wood,Timber);
    for(int i=-3;i<=3;i++){
        g.block(p+Y*2.6f+X*(i*1.076f)+Z*2.29f,{.105f,1.97f,.116f},wood,Timber);
        if(i==3)continue;
        V3 b=p+Y*3.47f+X*((i+.5f)*1.076f)+Z*2.29f;
        g.block(b,{.37f,.52f,.124f},wood,Timber);
        g.block(b+Z*.118f,{.286f,.436f,.034f},0xfeae42,Lamp);
        g.block(b+Z*.16f,{.035f,.469f,.057f},wood,Timber);
        g.block(b+Z*.16f,{.303f,.034f,.057f},wood,Timber);
        g.block(b-Y*.52f,{.457f,.071f,.23f},wood,Timber);
    }
    g.block(p+Y*1.59f+X*1.13f+Z*2.38f,{.765f,.92f,.06f},oak,Timber);
    for(int i=0;i<7;i++)
        g.block(p+Y*1.59f+X*(.51f+i*.217f)+Z*2.46f,{.096f,.85f,.05f},shade(bright,r.range(.78f,1.09f)),Timber);
    for(int k:{-1,1}){
        V3 side=Z*float(k);
        V3 slope=side*1.44f-Y*1.19f;
        V3 n=unit(side*1.19f+Y*1.44f);
        V3 center=p+Y*5.51f+side*1.44f;
        g.box(center,X*3.75f,n*.16f,slope*float(k),roof,Plaster);
        for(int j=0;j<10;j++){
            V3 strip=center+slope*(-.9f+.2f*j)+n*.165f;
            g.box(strip,X*3.78f,n*.041f,slope*.102f*float(k),shade(roof,r.range(.98f,1.31f)),Plaster);
        }
        V3 apex=p+Y*6.69f+X*3.29f*float(k);
        g.tri(apex,apex-Y*2.24f+Z*2.42f,apex-Y*2.24f-Z*2.42f,cream,Plaster,X*float(k));
        g.block(p+Y*4.31f+side*2.74f,{3.86f,.1f,.11f},wood,Timber);
        g.block(p+Y*2.6f+X*3.29f*float(k),{.11f,1.97f,2.31f},wood,Timber);
    }
    g.block(p+Y*6.7f,{3.93f,.14f,.134f},wood,Timber);
    g.block(p+Y*6.46f+X*2.14f-Z*.52f,{.39f,1.57f,.418f},0x804031,Stone);
    g.block(p+Y*7.99f+X*2.14f-Z*.52f,{.46f,.14f,.503f},wood,Stone);
    V3 center{1.35f,1.64f,-2.49f};
    g.rod(center-Z*1.35f,center+Z*.91f,.222,.222,10,iron,Metal);
    for(int k=0;k<18;k++){
        float a=k*tau/18;
        V3 q{cosf(a),sinf(a),0},t{-sinf(a),cosf(a),0};
        for(int s:{-1,1}){
            V3 b=center+Z*.49f*float(s);
            g.box(b+q*1.775f,q*.124f,t*.323f,Z*.09f,bright,Wheel);
            g.box(b+q*1.59f,q*.08f,t*.297f,Z*.09f,wood,Wheel);
            if(k%2==0)g.box(b+q*.917f,q*.86f,t*.082f,Z*.07f,oak,Wheel);
        }
        g.box(center+q*1.77f,q*.196f,t*.058f,Z*.618f,shade(oak,r.range(.8f,1.22f)),Wheel);
        g.rod(center+q*1.756f+Z*.594f,center+q*1.756f+Z*.65f,.056,.056,5,iron,Wheel);
    }
    g.rod(center+Z*.42f,center+Z*.74f,.38,.38,10,wood,Wheel);
}
template<class W>
void millGlen(W& w){
    RNG r{73293};
    Mesh& g=w.props;
    if(w.study){
    wheelHouse(g,r);
    cottage(g,V3{-5.6f,w.height(-5.6f,-11.5f)-.21f,-11.5f},-.27f,1.33f,0x673c3b,0xe09d58);
    }
    for(int i=0;i<475;i++){
        float x=r.range(-32,32),z=r.range(-39,27);
        if(fabsf(x-w.path(z))<5.84f&&z>-9)continue;
        if(x>-12&&x<10.6f&&z<4&&z>-14)continue;
        float y=w.height(x,z);
        if(y<.41f)continue;
        int detail=(fabsf(x)<11&&z>-16&&z<18)?1:0;
        V3 base{x,y,z};
        C hues[]={0x904029,0xcd4421,0xff782e,0xf09723,0xfdb42e,0xc54d28};
        bool evergreen=r.chance(.31f);
        float h=evergreen?r.range(6.3f,12.f):r.range(5.59f,10.17f);
        Mesh& plant=w.tree(base,h,.43f,.27f);
        if(evergreen)pine(plant,r,base,h,0x245354,detail);
        else maple(plant,r,base,h,hues[r.pick(6)],detail);
    }
    for(V2 pos:{V2{-3.81f,10.55f},V2{2.82f,12.35f},V2{5.38f,3.41f},V2{-6.85f,4.21f},
            V2{-8.78f,-6.23f},V2{7.75f,-4.19f},V2{-3.47f,17.5f}}){
        if(w.clearing(pos))continue;
        C hue=pos.x<0?0xee9e25:0xe14b21;
        auto base=up(pos,w.height(pos.x,pos.y));
        float h=r.range(6.76f,9.62f);
        maple(w.tree(base,h,.434f,.288f),r,base,h,hue,2);
    }
    for(int i=0;i<335;i++){
        float x=r.range(-22,22);
        float z=w.brook(x)+(r.chance(.5f)?1:-1)*r.range(1.48f,4.43f);
        if(x>-.82f&&x<6.7f&&z<0)continue;
        if(fabsf(x-w.path(z))<1.39f&&z>0)continue;
        float h=w.height(x,z),rad=r.range(.16f,.82f);
        g.stone(r,{x,h,z},V3{rad,.92f*rad,.85f*rad},mixColor(0x614b46,0x9e7854,r.f()));
    }
    for(int j=0;j<8;j++){
        V3 p{-2.21f-.26f*j,-.268f,1.41f-.817f*j};
        g.stone(r,p,V3{r.range(.43f,.86f),.42f,.525f},0x917358);
    }
    for(int i=0;i<3760;i++){
        float z=r.range(1,19),x=w.path(z)+r.range(-4,4);
        float h=w.height(x,z);
        if(h<.08f)continue;
        float s=r.range(.026f,.09f);
        V3 u=radial(r.f()*tau)*s;
        V3 v=cross(u,Y)*.6f;
        C c=mixColor(0xb83916,0xffb70d,r.f());
        if(w.study){
            size_t start=g.v.size();
            g.sprig(V3{x,h+.032f,z},u,v,Y,c,Fallen);
            w.anchor(start,V2{x,z});
            continue;
        }
        // Last season's growth is already detached. Give each curled
        // leaf a stable address in that cohort and its own material mass.
        auto& debris=w.forest.debris;
        using Chip=typename std::remove_reference_t<decltype(debris.chips)>::value_type;
        Chip leaf;
        leaf.origin=specimenId(0x5ea501u,1u);
        leaf.uid=uint32_t(i+1);
        leaf.foliage=leaf.settled=true;
        leaf.pose.origin=V3{x,h,z};
        botany::leaf(leaf.shape,-1,-u*1.29f,-u,u,v,s*(.081f+.129f*random2(i,31)),c,r.seed,false);
        float area=0;
        for(int j=0;j<int(leaf.shape.v.size());j+=3){
            auto a=treeparts::point(leaf.shape.v[j]);
            area+=.5f*simd_length(cross(treeparts::point(leaf.shape.v[j+1])-a,treeparts::point(leaf.shape.v[j+2])-a));
            leaf.atoms.push_back(j/3);
        }
        leaf.milligrams=std::max(1,int(lroundf(34000.f*area)));
        for(auto& v:leaf.shape.v)v.attrs=Fallen;
        debris.chips.push_back(std::move(leaf));
    }
}
}
