#pragma once
#include "Mesh.hpp"

namespace sw {
// A small articulated mesh. The inner wing carries the load through the
// downstroke. The wrist trails it on recovery and straightens out in a glide.
inline void gull(Mesh& g,V3 p,V3 forward,float bank,float beat,float effort,float scale){
    V3 out=unit(cross(forward,Y));
    V3 lift=cross(out,forward);
    V3 right=out*cosf(bank)+lift*sinf(bank);
    V3 up=lift*cosf(bank)-out*sinf(bank);
    auto at=[&](float x,float y,float z){return p+scale*(x*right+y*up+z*forward);};
    constexpr C white=0xf9f8eb,mantle=0xa0b6c6,slate=0x536281,tip=0x252f46;
    constexpr auto feather=Loose;
    auto panel=[&](V3 a,V3 b,V3 c,V3 d,C color,V3 n){
        g.tri(a,b,c,color,feather,n);
        g.tri(a,c,d,color,feather,n);
    };
    V3 neck=at(0,.048f,.183f),breast=at(0,-.072f,.063f);
    V3 back=at(0,.059f,.008f),tail=at(0,.007f,-.226f);
    V3 crown=at(0,.092f,.229f),beak=at(0,.045f,.339f);
    for(float s:{-1.f,1.f}){
        V3 side=right*s;
        V3 root=at(s*.068f,.009f,.014f),cheek=at(s*.044f,.048f,.215f);
        g.tri(tail,back,root,mantle,feather,up);
        g.tri(tail,root,breast,white,feather,side);
        panel(back,root,cheek,neck,white,unit(up+side));
        g.tri(breast,cheek,root,white,feather,side);
        g.tri(neck,crown,cheek,white,feather,up);
        g.tri(crown,cheek,beak,0xe29b39,feather,up);
        g.tri(cheek,breast,beak,white,feather,side);
        g.tri(root,at(s*.103f,.016f,-.331f),at(0,.016f,-.303f),white,feather,up);
        float upper=.225f+.68f*effort*sinf(beat);
        float outer=-.182f+effort*(.91f*sinf(beat-.69f)-.15f);
        V3 joint=root+.315f*scale*(side*cosf(upper)+up*sinf(upper)+forward*.094f);
        V3 wrist=joint+.169f*scale*(side*cosf(outer)+up*sinf(outer)+forward*.09f);
        V3 end=wrist+.28f*scale*(side*cosf(outer-.176f)+up*sinf(outer-.176f)-forward*.68f);
        V3 trailing=joint-forward*(.194f*scale);
        V3 covert=wrist-forward*(.158f*scale);
        V3 n=up*cosf(upper)-side*sinf(upper);
        panel(root+forward*(.072f*scale),joint,trailing,root-forward*(.155f*scale),mantle,n);
        n=up*cosf(outer)-side*sinf(outer);
        panel(joint,wrist,covert,trailing,white,n);
        V3 finger=blend(wrist,end,.51f),brace=blend(covert,end,.49f);
        panel(wrist,finger,brace,covert,slate,n);
        g.tri(finger,end,brace,tip,feather,n);
        g.tri(blend(finger,brace,.5f),end-forward*(.048f*scale),covert,tip,feather,n);
    }
}

// Keep the flock out over the sea, bank into each turn, then stretch the
// intervals between wingbeats while riding the rising air above the cove.
inline void seabirds(Mesh& moving,float time){
    constexpr float rate=.431f;
    for(int i=0;i<3;i++){
        float phase=rate*time+.262f+i*.183f;
        float x=10.23f-.86f*i,z=4.87f+.37f*i;
        float bob=phase*2.f+i*.42f;
        V3 p={-5.23f+x*cosf(phase),6.04f+.55f*i+1.27f*sinf(bob),-13.9f+z*sinf(phase)};
        V3 v=unit(V3{-x*sinf(phase),2.54f*cosf(bob),z*cosf(phase)});
        V3 acceleration=V3{-x*cosf(phase),-5.08f*sinf(bob),-z*sinf(phase)}*sq(rate);
        float bank=-atan2f(simd_dot(acceleration,unit(cross(v,Y))),9.81f+acceleration.y);
        float beat=time*(16.8f-.19f*i)+4.57f*i;
        float effort=smooth(.24f,.86f,sinf(time*1.31f+i*2.3f));
        gull(moving,p,v,bank,beat,effort,.976f-.05f*i);
    }
}

inline void butterfly(Mesh& g,V3 p,V3 forward,float angle,float span,C tint){
    V3 right=cross(forward,Y);
    V3 body=forward*(span*.45f);
    g.tri(p-body,p+body-right*span*.08f,p+body+right*span*.08f,0x402729,Loose,Y);
    for(float side:{-1.f,1.f}){
        V3 arm=span*(right*(side*cosf(angle))+Y*sinf(angle));
        V3 n=Y*cosf(angle)-right*(side*sinf(angle));
        V3 tip=p+arm+body*1.47f;
        V3 front=p+arm*.55f+body*1.52f;
        V3 seam=p+arm*.83f+body*.11f;
        V3 tail=p+arm*.57f-body*1.12f;
        V3 fold=p+arm*.614f+body*.69f+n*(.072f*span);
        g.tri(p,front,fold,shade(tint,1.08f),Loose,n);
        g.tri(fold,front,tip,0x433848,Loose,n);
        g.tri(fold,tip,seam,0x353149,Loose,n);
        g.tri(p,fold,seam,tint,Loose,n);
        g.tri(p,tail,seam,shade(tint,.86f),Loose,n);
        g.tri(p,p-body*.6f,tail,tint,Loose,n);
    }
}

// Small visual fauna follow existing flower heads. A site references its
// original support cell, so digging and building retire the same blossoms
// that disappear in the renderer. No ambient object creates a resource.
struct Wildlife {
    struct Site {V3 head{};int cell=-1,stem=-1;};
    struct Insect {
        V3 p{},v{},heading=X;
        float wait=0,fade=0;
        int site=-1;
    };
    // A conservative height bound for the rock ledges and boulders in
    // the glade. The insects still read current terrain and live trunks.
    static constexpr int across=48,along=72;
    std::array<float,across*along> cover{};
    static int col(float x){return std::clamp(int((x+6.f)*4.f),0,across-1);}
    static int row(float z){return std::clamp(int(z*4.f),0,along-1);}
    float obstruction(V2 p)const{return cover[col(p.x)+row(p.y)*across];}
    std::array<Site,64> sites{};
    std::array<Insect,9> bugs{};
    RNG r{0x8d23c};
    int revision=-1;
    double time=0,remainder=0;

    template<class W>
    void init(const W& w){
        // One candidate per patch, selected from anchored flower triangles.
        for(size_t k=0;k<w.props.v.size();k+=3){
            const auto& a=w.props.v[k];
            int cell=int(a.attrs>>16)-1;
            if constexpr(requires{w.anchorCells.size();})if(cell>=0)
                cell=size_t(cell)<w.anchorCells.size()?w.anchorCells[cell]:-1;
            auto type=a.attrs&255;
            if(cell<0&&(type==Leaf||type==Stone)&&fabsf(a.x)<8.f&&a.z>-1.f&&a.z<19.f){
                const auto& b=w.props.v[k+1];
                const auto& c=w.props.v[k+2];
                V3 lo=simd_min(V3{a.x,a.y,a.z},simd_min(V3{b.x,b.y,b.z},V3{c.x,c.y,c.z}));
                V3 hi=simd_max(V3{a.x,a.y,a.z},simd_max(V3{b.x,b.y,b.z},V3{c.x,c.y,c.z}));
                for(int v=row(lo.z-.06f);v<=row(hi.z+.06f);v++)
                    for(int u=col(lo.x-.06f);u<=col(hi.x+.06f);u++)
                        cover[u+v*across]=std::max(cover[u+v*across],hi.y);
            }
            if(type!=Petal||cell<0||fabsf(a.x)>4.59f||a.z<2.19f||a.z>=15.63f)continue;
            int i=int((a.x+4.6f)*.855f),j=int((a.z-2.19f)*.592f);
            auto& site=sites[j*8+i];
            if(site.cell<0||site.head.y<a.y){
                site={{a.x,a.y,a.z},cell};
                if constexpr(requires{w.meadow.flowers;})site.stem=w.meadow.flowers.stem(a.attrs>>16);
            }
        }
        revision=w.forest.revision;
    }

    template<class W>
    static bool clear(const W& w,V2 q,float margin){
        for(const auto& h:w.housing.houses)if(h.plan.contains(q,margin))return false;
        return true;
    }
    template<class W>
    static bool trunk(const W& w,V2 q){
        for(const auto& t:w.forest.trees)if(!t.cut.felled&&
            simd_length_squared(q-t.base.xz)<sq(t.radius*1.34f+.137f))return true;
        return false;
    }
    template<class W>
    bool bloom(const W& w,int id,V3& p)const{
        if(id<0)return false;
        const auto& s=sites[id];
        if(s.cell<0)return false;
        V2 shift=w.bed.supports[s.cell];
        if(shift.y>.025f||!clear(w,s.head.xz,.75f))return false;
        p=s.head+Y*shift.x;
        if constexpr(requires{w.meadow.flowers;})if(s.stem>=0){
            if(w.meadow.retained[s.stem]<1)return false;
            p=w.meadow.ribbon(w.bed,s.stem).p[3];
        }
        return p.y>=obstruction(p.xz);
    }
    template<class W>
    void forage(const W& w,Insect& insect,V3 eye,int i){
        float z=4.16f+float(i%4)*2.96f;
        V2 home={w.path(z)+(i%2?1.61f:-1.61f),z};
        if(w.scene==2)home={float(i%3-1)*2.31f,2.87f+float(i/3)*1.83f};
        float best=1.e9f;
        int pick=-1;
        for(int k=0;k<int(sites.size());k++){
            V3 p;
            if(!bloom(w,k,p)||simd_length_squared(p.xz-eye.xz)<sq(1.43f))continue;
            float travel=insect.site<0?0.f:simd_length_squared(p.xz-insect.p.xz);
            if(travel>sq(3.66f)||trunk(w,p.xz))continue;
            if(insect.site>=0&&!clear(w,blend(insect.p.xz,p.xz,.5f),.63f))continue;
            float cost=.75f*simd_length_squared(p.xz-home)+.28f*travel+r.f()*4.2f;
            if(k==insect.site)cost+=6.f;
            if(cost<best){best=cost;pick=k;}
        }
        if(pick>=0&&insect.site<0){
            V3 p;bloom(w,pick,p);
            insect.p=p+Y*r.range(.168f,.42f);
            insect.v=V3{};insect.fade=0;
        }
        if(pick>=0)insect.site=pick;
        insect.wait=r.range(3.34f,7.61f);
    }
    template<class W>
    void pollinate(const W& w,V3 eye,float dt){
        int count=w.scene==2?9:w.scene==1?2:3;
        for(int i=0;i<count;i++){
            auto& b=bugs[i];
            V3 target;
            if(b.site>=0&&!clear(w,b.p.xz,.51f))b=Insect{};
            b.wait-=dt;
            if(b.site>=0&&!bloom(w,b.site,target))b.wait=0;
            if(b.wait<=0)forage(w,b,eye,i);
            if(!bloom(w,b.site,target)){
                b.fade=std::max(0.f,b.fade-dt*3.f);
                if(b.fade==0)b.site=-1;
                continue;
            }
            float t=float(time)+i*2.26f;
            float hover=w.scene==2?.45f:.18f+.104f*sinf(1.84f*t);
            target+=V3{.152f*cosf(2.04f*t),hover+.049f*sinf(6.7f*t),.14f*sinf(1.66f*t)};
            V3 delta=b.p-eye;
            float alarm=smooth(1.8f,.66f,simd_length(delta));
            V3 desired=(target-b.p)*2.68f+unit(delta+Y*.41f)*(alarm*3.f);
            float height=obstruction(b.p.xz+desired.xz*.16f);
            desired.y=std::max(desired.y,(height+.19f-b.p.y)*5.f);
            desired*=std::min(1.f,(1.21f+.74f*alarm)/std::max(.001f,simd_length(desired)));
            b.v+=(desired-b.v)*(dt*6.1f);
            V3 next=b.p+b.v*dt;
            if(!clear(w,next.xz,.56f)||trunk(w,next.xz)){
                b.wait=0;
                b.v*=-.42f;
                b.fade=std::max(0.f,b.fade-dt*3.f);
                continue;
            }
            float floor=std::max(w.ground(next.x,next.z)+.177f,obstruction(next.xz)+.097f);
            if(floor>next.y+.028f){
                next.xz=b.p.xz;
                next.y=b.p.y+dt*.61f;
            }else next.y=std::max(next.y,floor);
            b.p=next;
            b.fade=std::min(1.f,b.fade+dt*1.86f);
            if(simd_length_squared(b.v.xz)>.035f)
                b.heading=unit(blend(b.heading,unit(up(b.v.xz,0)),dt*8.f));
        }
    }
    template<class W>
    void step(W& w,Eye eye,double dt){
        if(revision<0)init(w);
        constexpr double tick=1./60.;
        remainder+=std::clamp(dt,0.,.1);
        while(remainder>=tick-1.e-9){
            remainder-=tick;
            time+=tick;
            pollinate(w,eye.p,float(tick));
        }
        Mesh& g=w.moving;
        if(w.scene==0)seabirds(g,float(time));
        for(int i=0;i<int(bugs.size());i++){
            const auto& b=bugs[i];
            if(b.fade==0||!clear(w,b.p.xz,.51f))continue;
            float d=simd_distance(b.p,eye.p);
            float scale=b.fade*smooth(.78f,1.54f,d)*smooth(15.f,9.f,d);
            if(scale<.01f)continue;
            float t=float(time)+i*2.03f;
            if(w.scene==2){
                float strength=smooth(.18f,.91f,sinf(t*(1.42f+.031f*i)));
                if(strength<.1f)continue;
                float size=.019f*scale*strength;
                g.sprig(b.p,X*size,Y*size,Z,0xeafa8b,Lamp);
                g.sprig(b.p,Z*size,Y*size,X,0xeafa8b,Lamp);
            }else{
                float angle=.576f+.79f*sinf(t*(39.1f+i));
                C tint=i==0?0xffba31:i==1?0xfff5d1:0x5bbde6;
                butterfly(g,b.p,b.heading,angle,.062f*scale,tint);
            }
        }
    }
};
}
