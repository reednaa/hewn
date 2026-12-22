#pragma once
#include "Shaping.hpp"
#include "TreeParts.hpp"

namespace sw::forage {

// A loose spray still belongs to the twig where it grew. Alternating leaf
// angles leave gaps in a single bough and overlap in a woven windbreak.
inline void spray(Mesh& m,int parent,V3 root,V3 tip,float side,float spread,C tint,RNG& r) {
    for (int j=0;j<7;j++) {
        float front=(j&1)?-1.f:1.f;
        float extent=r.range(.77f,1.22f)*spread;
        V3 q=blend(root,tip,.12f+.14f*j);
        V3 d=V3{side*r.range(.084f,.19f),front*r.range(.109f,.215f),r.range(.033f,.128f)}*extent;
        V3 v=unit(V3{d.y,-d.x,r.range(-.065f,.065f)})*extent*r.range(.048f,.084f);
        V3 edge=q+d;
        V3 mid=q+d*.46f,peak=mid+Z*.029f*extent;
        size_t first=m.v.size();
        C c=shade(tint,r.range(.83f,1.19f));
        m.tri(q,mid-v,peak,c,Leaf);
        m.tri(peak,mid-v,edge,shade(c,1.09f),Leaf);
        m.tri(q,peak,mid+v,shade(c,.79f),Leaf);
        m.tri(peak,edge,mid+v,shade(c,.91f),Leaf);
        treeparts::foliage(m,parent,q,first);
    }
}

// These routines run at world creation only. The result, including every
// vertex and every limb, travels with the material for its entire lifetime.
inline void wood(Artifact& a,RNG& r,bool starter,int slot) {
    bool pole=a.item==Item::Log;
    bool shoot=!pole&&slot==(starter?3:0);
    float length=pole?r.range(2.62f,3.78f):r.range(.554f,.904f);
    float diameter=pole?r.range(.065f,.078f):r.range(.022f,.044f);
    float bend=pole?r.range(-.098f,.098f):r.range(-.014f,.014f);
    if (!pole&&starter) {
        // A stout handle, a pair of supple shoots, and a slim straight stem.
        // Their geometry, grain and measurements still vary with the plant.
        float diameterBase=slot==0?.041f:slot==3?.025f:.033f;
        diameter=diameterBase*r.range(.944f,1.056f);
        length=(slot==0?.594f:slot==3?.746f:.686f)*r.range(.957f,1.043f);
        if (!shoot) bend*=.56f;
    } else if (shoot) diameter=r.range(.022f,.032f);
    if (shoot) bend*=.19f;
    Mesh& m=a.shape;
    treeparts::record(m,a.id);
    int sections=pole?8:4;
    float taper=r.range(.12f,.264f);
    auto radius=[&](float t){return diameter*.5f*(1.f+taper*(1.f-2.f*t));};
    auto center=[&](float t){
        return V3{bend*sinf(pi*t),length*(t-.5f),bend*.31f*sinf(tau*t)};
    };
    C bark=pole?mixColor(0x6e3821,0x99522c,r.f()):mixColor(0x844221,0xbf783e,r.f());
    for (int i=0;i<sections;i++) {
        float u=float(i)/sections,v=float(i+1)/sections;
        TreeRole role=pole?TreeRole::Trunk:i?TreeRole::Extension:TreeRole::Branch;
        treeparts::rod(m,i-1,role,center(u),center(v),radius(u),radius(v),
                       pole?8:6,shade(bark,r.range(.88f,1.15f)));
    }
    // Colour at both fractures and several remaining bark fibres.
    for (int side:{0,1}) {
        int parent=side?sections-1:0;
        V3 p=center(float(side));
        V3 d=unit(m.limbs[parent].b-m.limbs[parent].a)*(side?1.f:-1.f);
        float rad=radius(float(side));
        size_t first=m.v.size();
        m.rod(p-d*.003f,p+d*.003f,rad,rad*.94f,7,0xefbd72,Handle);
        if (pole) {
            m.rod(p+d*.002f,p+d*.005f,rad*.67f,rad*.61f,6,0xca713c,Handle);
            m.rod(p+d*.004f,p+d*.007f,rad*.46f,rad*.41f,6,0xffc46d,Handle);
        }
        treeparts::foliage(m,parent,p,first);
    }
    int shoots=pole?r.pick(4)+9:r.pick(2)+1;
    RNG leaves{hash32(a.seed^0x193baa31u)};
    float spread=leaves.range(.79f,1.55f);
    C tint=mixColor(0x6f8538,0xd88b33,leaves.f());
    for (int i=0;i<shoots;i++) {
        float t=(i+r.range(.29f,.79f))/shoots;
        int parent=std::min(sections-1,int(t*sections));
        auto& limb=m.limbs[parent];
        V3 p=blend(limb.a,limb.b,t*sections-parent);
        float side=(i&1)?1.f:-1.f;
        float span=pole?r.range(.127f,.328f):r.range(.043f,.119f);
        if (shoot) span*=.26f;
        float rise=shoot?r.range(.011f,.033f):r.range(.05f,.142f);
        V3 tip=p+V3{side*span,rise,span*r.range(.23f,.977f)};
        float rad=radius(t)*r.range(.195f,.407f);
        int branch=treeparts::rod(m,parent,TreeRole::Branch,p,tip,rad,rad*.41f,5,shade(bark,.85f));
        if (pole) {
            V3 fork=tip+V3{side*span*.264f,.11f,span*.39f};
            treeparts::rod(m,branch,TreeRole::Branch,tip,fork,rad*.41f,.001f,4,shade(bark,.73f));
            C branchTint=mixColor(tint,0xbba53d,leaves.range(.03f,.45f));
            spray(m,branch,p,tip,side,spread,branchTint,leaves);
        }
    }
    // Dry, partly weathered wood has a lower bulk density than a living stem.
    // Measure each tapered segment and retain its grams in the cut topology.
    float density=r.range(218.f,271.f);
    for (auto& limb:m.limbs) {
        if (pole&&limb.role!=TreeRole::Foliage)
            limb.grams=uint32_t(std::max(1L,lroundf(treeparts::volume(limb)*density*1000.f)));
        a.grams+=int(limb.grams);
    }
    auto measure=treeparts::measure(m);
    a.length=measure.length;
    a.diameter=measure.diameter;
    a.curve=measure.curve;
    a.flex=saturate((length/diameter-5.f)/24.f)*r.range(.73f,.98f);
}

inline void chert(Artifact& a,RNG& r,bool embedded) {
    float length=r.range(.097f,.134f)*(embedded?1.25f:1.f);
    float radius=length*r.range(.287f,.367f);
    V3 foot[7],dark[7],band[7],top[7];
    V3 tilt=radial(r.f()*tau);
    V3 peak=(Y*.5f+tilt*.08f)*length;
    C tint=mixColor(0x344052,0x627c96,r.f());
    for (int k=0;k<7;k++) {
        V3 d=radial((k+r.range(-.13f,.13f))*tau/7)*r.range(.91f,1.09f);
        d.z*=.79f;
        float cut=(-.11f+.148f*simd_dot(d,tilt))*length;
        foot[k]=d*(radius*.59f)-Y*length*.378f;
        dark[k]=d*radius+Y*cut;
        band[k]=d*(radius*.976f)+Y*(cut+length*r.range(.116f,.173f));
        top[k]=d*(radius*r.range(.63f,.817f))+Y*(length*.367f+cut*.19f);
    }
    auto& g=a.shape;
    for (int k=0;k<7;k++) {
        int l=(k+1)%7;
        g.quad(foot[k],dark[k],dark[l],foot[l],shade(tint,.69f),Stone);
        g.quad(dark[k],band[k],band[l],dark[l],0xfde6ba,Stone);
        g.quad(band[k],top[k],top[l],band[l],tint,Stone);
        g.tri(peak,top[l],top[k],shade(tint,k&1?1.28f:1.07f),Stone);
        g.tri(-Y*length*.5f,foot[k],foot[l],tint,Stone);
    }
    V3 size=shaping::bounds(g).size();
    a.length=size.y;
    a.diameter=std::max(size.x,size.z);
    a.grams=int(lround(shaping::volumeEstimate(g)*r.range(2420.f,2610.f)*1000));
}

inline void flax(Artifact& a,RNG& r) {
    auto& m=a.shape;
    float h=r.range(.564f,.912f),radius=r.range(.006f,.0084f);
    a.diameter=2*radius;
    a.length=h;
    a.flex=r.range(.76f,.974f);
    a.curve=r.range(-.012f,.012f);
    auto stem=[&](float t){return V3{a.curve*sinf(pi*t),h*(t-.5f),0};};
    C straw=r.chance(.59f)?0xffcd57:0xeaad39;
    for (int i=0;i<4;i++)
        m.rod(stem(i*.25f),stem((i+1)*.25f),radius*(1.f-.086f*i),radius*(.914f-.086f*i),4,straw,Grass);
    for (int j=0;j<5;j++) {
        V3 d=radial(j*2.021f);
        V3 base=stem(.062f+.13f*j);
        V3 tip=base+(d+Y*1.46f)*r.range(.077f,.127f);
        V3 w=cross(Y,d)*.021f;
        V3 mid=blend(base,tip,.388f)+Y*.041f;
        C hue=j&1?0x99b450:0x71a260;
        m.tri(base,mid+w,mid-w,hue,Grass,unit(Y-d));
        m.tri(tip,mid-w,mid+w,hue,Grass,unit(Y+d));
    }
    V3 b=stem(1);
    if (a.seed%4!=3) {
        V3 n=unit(Y+X*.313f);
        V3 tangent=cross(n,Z);
        for (int j=0;j<5;++j) {
            float angle=j*tau/5;
            V3 tip=tangent*cosf(angle)+Z*sinf(angle),w=cross(tip,n)*.035f;
            V3 edge=b+tip*.061f+n*.009f,peak=edge+tip*.021f+n*.013f;
            m.tri(b,edge+w,peak,j&1?0x68cafe:0x4897ff,Petal,n);
            m.tri(b,peak,edge-w,j&1?0xacebff:0x83d7ff,Petal,n);
        }
        m.sprig(b+n*.011f,Z*.022f,tangent*.022f,n,0xffea67,Petal);
    } else m.rod(b,b+Y*.076f,.021f,.005f,5,0xffce65,Grass);
    // Hollow stalk plus attached leaves and blossom.
    a.grams=std::max(3,int(lround(pi*radius*radius*h*154000.+shaping::area(m)*24.)));
}

inline ArtifactRef grow(Item item,uint64_t id,int slot,bool embedded=false,bool starter=false) {
    auto a=std::make_shared<Artifact>();
    a->id=id;
    a->item=item;
    a->seed=(hash32(uint32_t(id)^uint32_t(id>>32))&~31u)|uint32_t(slot&31);
    RNG r{a->seed};
    switch (item) {
        case Item::Log:
        case Item::Stick:wood(*a,r,starter,slot);break;
        case Item::Stone:chert(*a,r,embedded);break;
        case Item::Fibre:flax(*a,r);break;
        default:return {};
    }
    return a;
}
}
