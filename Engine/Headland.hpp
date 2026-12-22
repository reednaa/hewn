#pragma once
#include "Mill.hpp"
namespace sw {
inline void crag(Mesh& g,RNG& r,V3 p,V3 scale,C under){
    g.stone(r,p,scale,under,7,.19f);
    V3 top=p+Y*scale.y*.793f;
    g.stone(r,top,scale*V3{.647f,.208f,.648f},mixColor(0x416e41,0xabc943,r.f()),7,.12f,Leaf);
    if(r.chance(.61f))skipUnderstory(r);
}
// A headland erodes along its bedding planes. Interpolate the interior
// independently of the silhouette and use world coordinates for relief so
// adjacent sectors meet at the same height and depth.
inline void chalkPanel(Mesh& g,const std::array<V3,8>& a,const std::array<V3,8>& b,C base,C cap){
    constexpr int bands=11,steps=4;
    auto edge=[](const std::array<V3,8>& section,float v){
        V3 p=blend(section[0],section[2],v);
        p.z+=4.f*v*(1.f-v)*(section[1].z-.5f*(section[0].z+section[2].z));
        return p;
    };
    std::array<V3,bands+1> prev{},row{};
    for(int i=0;i<=steps;i++){
        float u=i/float(steps);
        for(int j=0;j<=bands;j++){
            float v=j/float(bands);
            V3 p=blend(edge(a,v),edge(b,v),u);
            float layer=p.y*.93f+p.x*.093f;
            float wear=noise(.67f*p.x,layer*2.1f);
            float ledge=noise(.26f*p.x,floorf(layer*1.5f)*.51f);
            p.z+=4.f*v*(1.f-v)*(.15f+.44f*(wear-.5f)+.42f*(ledge-.5f));
            row[j]=p;
            if(!i||!j)continue;
            C tint=shade(mixColor(base,cap,v),.944f+.088f*ledge);
            auto faceTowardSea=[&](V3 x,V3 y,V3 z){
                V3 n=face(x,y,z);
                // A near-tangent facet at a fold can have either winding.
                g.tri(x,y,z,tint,Stone,n.z<0?-n:n);
            };
            faceTowardSea(prev[j-1],prev[j],row[j]);
            faceTowardSea(prev[j-1],row[j],row[j-1]);
        }
        prev=row;
    }
}
inline void seaArch(Mesh& g){
    RNG r{1740};
    V3 center{-6.8f,0,-27.f};
    constexpr int n=18;
    std::array<V3,8> last;
    for(int i=0;i<=n;i++){
        float t=pi*(i/float(n)*1.06f-.03f);
        float s=sinf(t),c=cosf(t);
        float height=6.09f-.32f*cosf(2.f*t)-1.64f*c;
        V3 inside=center+V3{4.26f*c+r.range(-.41f,.31f)+s*1.13f,height*s+r.range(-.31f,.26f),1.92f*c};
        V3 outside=center+V3{c*(9.12f-1.368f*c)+r.range(-.44f,.36f),s*(height+3.17f-2.48f*c)+r.range(-.54f,.52f),c*1.94f};
        V3 bulge=blend(inside,outside,r.range(.26f,.5f));
        std::array<V3,8> next={inside+Z*r.range(.79f,1.83f),bulge+Z*r.range(1.61f,2.54f),
            outside+Z*r.range(.85f,1.85f),outside+Y*.19f-Z*.78f,outside-Z*r.range(1.06f,1.85f),
            bulge-Z*r.range(1.47f,2.79f),inside-Z*1.45f,inside-Y*.28f};
        if(i){
            C foot=0;
            for(int k=0;k<8;k++){
                bool top=k==2||k==3;
                int j=(k+1)%8;
                C color=top?mixColor(0x608e38,0xb8ca4d,r.f()):mixColor(0xa79788,0xffefd2,r.range(.21f,.92f));
                if(k==0)foot=color;
                else if(k==1)chalkPanel(g,last,next,foot,color);
                else g.quad(last[k],last[j],next[j],next[k],color,top?Leaf:Stone);
            }
        }
        if(s>.28f){
            V3 root=outside+Y*.078f;
            g.stone(r,root,V3{1.336f,.336f,1.356f},mixColor(0x548a3f,0xbdcc53,r.f()),7,.1f,Leaf);
            if(r.chance(.891f)){
                r.skip(1);
                skipUnderstory(r);
            }
            if(i==4||i==6||i==7||i==12||i==13||i==14){
                float h=i==12?5.365f:r.range(2.64f,4.18f);
                pine(g,r,root,h,0x38664a,1);
            }
            // Ivy follows the actual exposed edge and the rock below it.
            // Vary the drop by ledge instead of repeating long vertical spikes.
            for(int k=0;k<7;k++){
                float side=r.range(.04f,.95f),drop=r.range(.133f,.496f);
                if(i%3==1||i<3||i>15)continue;
                V3 tip=blend(next[2],last[2],side);
                V3 down=blend(next[1],last[1],side);
                if(down.y>tip.y)continue;
                V3 mid=blend(tip,down,drop*.46f)+Z*.132f;
                V3 end=blend(tip,down,drop)+Z*.093f;
                C ivy=mixColor(0x427546,0x9baf47,side);
                V3 width=X*(.099f+.181f*side);
                g.tri(tip,mid+width,mid-width,ivy,Leaf,Z);
                g.tri(mid-width,mid+width,end,shade(ivy,.846f),Leaf,Z);
            }
        }
        last=next;
    }
    for(int i=0;i<32;i++){
        float dx=r.range(-8.74f,-5.38f);
        V3 q=center+V3{dx,r.range(1.6f,3.49f),r.range(-2.17f,1.1f)};
        float h=smooth(-11.f,-5.f,dx)*r.range(4.2f,8.73f);
        // Tall rear pillars support the headland. In front, shorter ledges
        // keep a single clean cliff face through its upper half.
        float front=smooth(-1.58f,.61f,q.z-center.z);
        h*=1.f-front*.421f;
        q.z-=.38f*front;
        crag(g,r,q,V3{r.range(1.37f,2.91f),h,r.range(1.62f,2.54f)},mixColor(0xc4b09b,0xeee5ce,r.f()));
    }
    for(int i=0;i<42;i++){
        float side=i%2?-1.f:1.f;
        float dx=r.range(5.74f,11.48f);
        float size=r.range(.41f,2.48f);
        float h=smooth(12.f,5.f,dx)*r.range(1.9f,6.42f);
        V3 q=center+V3{side*dx,.164f,r.range(-2.51f,2.43f)};
        crag(g,r,q,V3{size,h+.42f,size*.913f},mixColor(0xb2a391,0xf7e5c5,r.f()));
    }
}
inline void windTree(Mesh& g,V3 ground){
    RNG r{9375};
    for(int k=0;k<11;k++){
        V2 q=r.disk()*3.57f;
        V3 p=ground+up(q,-.54f);
        float h=3.24f*(1.f-.24f*simd_length(q))+.74f;
        crag(g,r,p,V3{1.66f,h,1.81f},mixColor(0x9e8d77,0xf3dab1,r.f()));
    }
    maple(g,r,ground+Y*2.54f,8.51f,0xf49929,2);
    maple(g,r,ground+Y*1.75f+X*1.83f,6.13f,0xed6329,2);
}
template<class W>
void littoral(W& w){
    auto& g=w.props;
    RNG r{20771};
    for(int i=0;i<37;i++){
        float z=r.range(-12.5f,-4.32f);
        float x=r.range(6.75f,7.96f)+.025f*sq(z+6.f);
        float h=r.range(.24f,1.62f);
        g.stone(r,V3{x,-.208f,z},V3{r.range(.55f,1.32f),h,.874f},mixColor(0x9e8a72,0xdbcdb1,r.f()));
    }
    for(int i=0;i<182;i++){
        float z=r.range(-17,-1.94f),x=7.14f+.012f*sq(z+5)+r.range(-.872f,1.144f);
        float y=w.height(x,z);
        float scale=r.range(.147f,1.225f);
        C c=mixColor(0x99887b,0xffefcf,r.f());
        g.stone(r,V3{x,y+.126f,z},V3{1,.927f,1.215f}*scale,c);
    }
    for(int i=0;i<49;i++){
        float z=r.range(-17,-2.f),x=8.85f+.016f*sq(z+5)+r.range(-.47f,.9f);
        float y=w.height(x,z);
        if(y<-.7f)continue;
        float scale=r.range(.55f,1.52f);
        V3 q{x,y+.48f,z};
        crag(g,r,q,V3{1.08f,1.54f,1.11f}*scale,mixColor(0xc8ae8d,0xf7e7bd,r.f()));
        if(r.chance(.24f))pine(g,r,q+Y*(1.43f*scale),r.range(1.9f,3.64f),0x678438,1);
    }
}
// Moss lives directly on the top facets of each rock. This is useful on
// steep banks where an independently scaled green cap would float.
inline void mossRock(Mesh& g,RNG& r,V3 p,V3 size,C color,C moss){
    size_t first=g.v.size();
    g.stone(r,p,size,color,7,.142f);
    if(!moss)return;
    for(size_t k=first;k<g.v.size();k+=3){
        if(((g.v[k].normal>>8)&255)<202||g.v[k].y<.2f)continue;
        C c=shade(moss,r.range(.81f,1.06f));
        for(int j=0;j<3;j++){g.v[k+j].albedo=c;g.v[k+j].attrs=Leaf;}
    }
}

// The spring crosses three short ledges, then winds through the low stones
// to the brook. Widths and drops are in world space like the surrounding land.
template<class W>
void springRun(W& w){
    Mesh& g=w.props;
    RNG s{219393};
    struct Reach {V3 p;float halfWidth;};
    const Reach channel[]={
        {{-.63f,6.85f,-14.86f},.31f},{{-.88f,6.66f,-14.37f},.38f},
        {{-1.13f,4.93f,-13.58f},.571f},{{-1.19f,4.77f,-13.08f},.739f},
        {{-.98f,4.58f,-12.69f},.591f},{{-.83f,2.78f,-11.91f},.682f},
        {{-.61f,2.64f,-11.26f},.959f},{{-.82f,2.47f,-10.68f},.617f},
        {{-1.22f,1.59f,-9.88f},.607f},{{-1.72f,1.44f,-8.85f},.634f},
        {{-1.66f,1.26f,-7.88f},.502f},{{-1.81f,.793f,-6.85f},.547f},
        {{-2.01f,.498f,-6.13f},.619f},{{-1.91f,.214f,-5.57f},.6f},
        {{-1.84f,-.079f,-4.81f},.757f}
    };
    auto rockTint=[&]{return mixColor(0x423943,0x97735d,s.f());};
    auto moss=[&]{return mixColor(0x45532f,0x9a972e,s.f());};
    constexpr int lanes=15;
    for(size_t i=1;i<std::size(channel);i++){
        auto [a,r0]=channel[i-1];
        auto [b,r1]=channel[i];
        float drop=a.y-b.y;
        bool rapid=drop>.79f;
        if(rapid){
            V3 ledge=blend(a,b,.13f)-Y*drop*.67f;
            g.stone(s,ledge,V3{r0*1.39f,drop*.704f,.45f},0x554751);
        }
        for(int lane=0;lane<lanes;lane++){
            float lo=-1.f+2.f*lane/lanes,hi=-1.f+2.f*(lane+1)/lanes;
            C tint=mixColor(0x3b8886,0xb5e6dd,s.range(.26f,.62f));
            if(rapid)tint=mixColor(tint,0xe0f5ee,s.range(.36f,.91f));
            auto sample=[&](float v,float t){
                V3 p=blend(a,b,t);
                p.x+=v*blend(r0,r1,t);
                if(rapid)p.y+=t*(1.f-t)*drop*.59f;
                return p;
            };
            int steps=rapid?5:2;
            for(int j=0;j<steps;j++){
                float t=float(j)/steps,u=float(j+1)/steps;
                g.quad(sample(lo,t),sample(hi,t),sample(hi,u),sample(lo,u),tint,Falls);
            }
        }
        if(rapid)for(int k=0;k<17;k++){
            V3 p=b+X*r1*s.range(-1.06f,1.06f)+Z*s.range(.03f,.23f);
            float size=s.range(.068f,.182f);
            g.stone(s,p,V3{1.27f,.71f,1.f}*size,0xc6ebe9,5,.14f,Falls);
        }
        for(float sign:{-1.f,1.f}){
            for(int k=0;k<4;k++){
                float scale=s.range(.36f,1.06f)*(i<8?1.32f:.65f);
                float offset=s.range(.54f,1.07f)+(k/2)*1.38f;
                V3 p=blend(a,b,s.f())+X*(sign*(r1+scale*offset));
                float y=w.height(p.x,p.z);
                p.y=std::max(y-.068f,p.y-scale*.76f);
                mossRock(g,s,p,V3{1.f,.72f,1.23f}*scale,rockTint(),s.chance(.47f)?moss():0);
            }
        }
    }
    for(int j=0;j<275;j++){
        float z=s.range(-15.f,-5.f);
        float x=s.range(-9.f,9.f);
        if(fabsf(x+1.13f)<1.75f)continue;
        float y=w.height(x,z);
        if(y<.11f)continue;
        V3 p{x,y-.115f,z};
        float radius=s.range(.134f,1.26f);
        if(s.chance(.38f))mossRock(g,s,p,V3{1.1f,.91f,1.01f}*radius,rockTint(),moss());
        else {s.skip(1);skipUnderstory(s);}
    }
}

// A mature streamside maple on a shelf of water-worn, mossy boulders.
// All ground in the editable strip keeps its existing planting and anchors.
template<class W>
void riverbend(W& w){
    springRun(w);
    RNG r{0xf0197};
    auto& g=w.props;
    for(int i=0;i<43;i++){
        float x=r.range(-1.3f,7.18f);
        float z=std::min(-2.84f,w.brook(x)-r.range(1.73f,3.68f));
        float h=w.height(x,z);
        float span=r.range(.245f,.91f)*(.61f+.54f*noise(.78f*x,z));
        V3 rock{x,h-.057f,z};
        V3 size=V3{1.17f,.83f,.943f}*span;
        C moss=h>.1f&&r.chance(.73f)?mixColor(0x53602e,0x777935,r.f()):0;
        mossRock(g,r,rock,size,mixColor(0x664e49,0xbb8a68,r.f()),moss);
    }
    for(int i=0;i<46;i++){
        float x=r.range(.54f,6.8f),z=r.range(-7.89f,-3.6f);
        float h=w.height(x,z);
        if(h<.24f)continue;
        r.skip(2);
        skipUnderstory(r);
    }
    V3 p={2.69f,w.height(2.69f,-5.47f),-5.47f};
    maple(w.tree(p,8.94f,.66f,.321f),r,p,8.94f,0xf2a429,2);
    V3 q={5.56f,w.height(5.56f,-7.18f),-7.18f};
    pine(w.tree(q,7.4f,.47f,.241f),r,q,7.4f,0x355246,1);
}
}
