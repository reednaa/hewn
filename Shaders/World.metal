#include <metal_stdlib>
using namespace metal;

// Light from something hot nearby. See `Glow` in Engine/cloud.rs.
struct HotSpot { float4 at,color,toward; };
struct U {
    float4 eye, right, top, axis;
    float4 sun, screen, lightX, lightY;
    float3 lights[6];
    float4 observer,paint,quality,hydro,basin,state;
    float4 focus,veil;
    HotSpot lamps[8];
};
struct Vertex {
    packed_float3 p;
    uint albedo, normal, attrs;
};
struct Hit {
    float4 position [[position]];
    float3 p;
    float3 n;
    float3 rest;
    float2 bary;
    float3 color;
    uint attrs [[flat]];
    float clip [[clip_distance]];
};
struct Screen {
    float4 pos [[position]];
    float2 uv;
};
enum Material : uint {Earth,Stone,Timber,Leaf,Grass,Petal,Plaster,Metal,Water,Snow,Lamp,Highland,Bloom,Foliage,Wheel,Fallen,Falls,Steel,Handle,Loose,Wound=23,Flesh=24,Finish=25};
constant uint Grained=1u<<16,Anchored=1u<<17;
constant float nearZ=.045,farZ=450.;
constexpr sampler linearClamp(coord::normalized,address::clamp_to_edge,filter::linear);
constexpr sampler nearestClamp(coord::normalized,address::clamp_to_edge,filter::nearest);
float hash(float2 p){
    float3 p3=fract(float3(p.xyx)*float3(.1031,.103,.0973));
    p3+=dot(p3,p3.yzx+33.33);
    return fract((p3.x+p3.y)*p3.z);
}
float noise(float2 p){
    float2 i=floor(p),f=fract(p);
    f=f*f*(3.-2.*f);
    return mix(mix(hash(i),hash(i+float2(1,0)),f.x),
               mix(hash(i+float2(0,1)),hash(i+1.),f.x),f.y);
}
float fbm(float2 p){
    return noise(p)*.545+noise(p*2.17+13.5)*.265+noise(p*4.58)*.13+noise(p*9.6)*.06;
}
float3 unpack(uint x){
    return float3((x>>16)&255,(x>>8)&255,x&255)/255.;
}
float4 project(float3 p,constant U& u){
    float3 ray=p-u.eye.xyz;
    float z=dot(u.axis.xyz,ray);
    return float4(dot(u.right.xyz,ray)*u.right.w+u.screen.z*z,dot(u.top.xyz,ray)*u.top.w+u.screen.w*z,(z-nearZ)*farZ/(farZ-nearZ),z);
}
vertex float4 waterLevel(uint v [[vertex_id]],uint k [[instance_id]],
        device const float2* heads [[buffer(0)]],constant U& u [[buffer(1)]],device const int* ids [[buffer(2)]]){
    // Far water is drawn in squares of several cells. The top byte is the
    // binary logarithm of their side.
    int n=int(u.hydro.z),side=1<<(ids[k]>>24),id=ids[k]&0xffffff;
    int x=id%n+side*int(v==2||v==4||v==5),z=id/n+side*int(v==1||v==2||v==4);
    float sum=0,count=0;
    for(int i=-1;i<1;i++)for(int j=-1;j<1;j++){
        int addr=clamp(z+j,0,n-1)*n+clamp(x+i,0,n-1);
        float2 h=heads[addr];
        if(h.y>.001){sum+=h.x;count++;}
    }
    // The corner of a large square may be dry. Take the water inside it.
    if(count==0)for(int i=0;i<side;i++)for(int j=0;j<side;j++){
        float2 h=heads[min(id/n+j,n-1)*n+min(id%n+i,n-1)];
        if(h.y>.001){sum+=h.x;count++;}
    }
    float2 p=(float2(x,z)-n*.5)*u.hydro.w;
    return project(float3(p.x,sum/max(1.,count),p.y),u);
}
float3 unproject(float2 xy,constant U& u){
    xy-=u.screen.zw;
    return u.axis.xyz+u.right.xyz*(xy.x/u.right.w)+u.top.xyz*(xy.y/u.top.w);
}
float viewDepth(float z){return nearZ*farZ/(farZ-z*(farZ-nearZ));}
// Snap the fine shadow region to nearby positions across the playable bed.
float3 bedPos(float3 p,constant U& u){
    float3 v=p-float3(u.lightX.w,u.hydro.x>0.?u.basin.x:1.,u.lightY.w);
    return float3(float2(dot(v,u.lightX.xyz),dot(v,u.lightY.xyz))*(39./12.),.5-dot(u.hydro.x>0.?v:p,u.sun.xyz)/160.);
}
float detailShadow(float3 p,float3 normal,constant U& u,depth2d<float> fine){
    constexpr sampler s(coord::normalized,address::clamp_to_edge,filter::linear,compare_func::less_equal);
    float3 q=bedPos(p+normal*.003,u);
    float edge=max(abs(q.x),abs(q.y));
    if(edge>=1.)return 1.;
    return mix(fine.sample_compare(s,q.xy*float2(.5,-.5)+.5,q.z-.000011),1.,smoothstep(.94,1.,edge));
}
float3 lightPos(float3 p,constant U& u){
    if(u.quality.z>0.)return bedPos(p,u);
    if(u.hydro.x>0.)p-=float3(u.lightX.w,u.basin.x,u.lightY.w);
    return float3(dot(p,u.lightX.xyz),dot(p,u.lightY.xyz),.5-dot(p,u.sun.xyz)/160.);
}
float3 anchored(Vertex a,device const float2* support){
    float3 p=a.p;
    if(a.normal>>31)return p;
    uint index=a.attrs>>16;
    if(index){
        float2 change=support[index-1];
        p.y+=change.x;
        if(change.y>((a.attrs&255)==Stone?.048:.025))p.y=-9.;
    }
    return p;
}
#include "Meadow.metal"
#include "Debris.metal"
vertex float4 lightSpace(uint id [[vertex_id]],device const Vertex *v [[buffer(0)]],constant U& u [[buffer(1)]],device const float2* support [[buffer(2)]]){
    if((v[id].attrs&255)==Finish)return float4(lightPos(v[id].p,u),1);
    return float4(lightPos(anchored(v[id],support),u),1);
}
float3 nearPos(float3 p,constant U& u){
    float3 d=p-u.observer.xyz;
    return float3(dot(d,u.lightX.xyz)*11.,dot(d,u.lightY.xyz)*11.,.5-dot(d,u.sun.xyz)/10.);
}
// The same moving things again, close up around the focus of the simulation.
float3 focusPos(float3 p,constant U& u){
    float3 d=(p-u.focus.xyz)*u.focus.w;
    return float3(dot(d,u.lightX.xyz)*39.,dot(d,u.lightY.xyz)*39.,.5-dot(d,u.sun.xyz)*.125);
}
vertex float4 nearSpace(uint id [[vertex_id]],device const Vertex *v [[buffer(0)]],constant U& u [[buffer(1)]]){
    return float4(nearPos(v[id].p,u),1);
}
vertex float4 closeSpace(uint id [[vertex_id]],device const Vertex *v [[buffer(0)]],constant U& u [[buffer(1)]]){
    return float4(focusPos(v[id].p,u),1);
}
float localLight(float3 p,float3 n,constant U& u,depth2d<float> shadow){
    if(u.observer.w==0.)return 1.;
    constexpr sampler s(coord::normalized,address::clamp_to_edge,filter::linear,compare_func::less_equal);
    float3 q=nearPos(p+.006*n,u);
    if(max(abs(q.x),abs(q.y))>.99||q.z>1.)return 1.;
    return shadow.sample_compare(s,q.xy*float2(.5,-.5)+.5,q.z-.00066);
}
// The sun is half a degree wide. An edge is sharp where it touches what casts
// it and softens with the way it falls.
float closeLight(float3 q,float3 n,constant U& u,depth2d<float> near){
    constexpr sampler s(coord::normalized,address::clamp_to_edge,filter::linear,compare_func::less_equal);
    const float texel=2./float(near.get_width());
    // Depth that a lit surface itself gains across the map.
    float2 slope=float2(dot(n,u.lightX.xyz),dot(n,u.lightY.xyz))*(39.*.125/max(.18,dot(n,u.sun.xyz)));
    float2 uv=q.xy*float2(.5,-.5)+.5;
    float z=min(q.z,.9999)-texel*.2;
    float blockers=0.,depth=0.;
    for(int i=0;i<12;i++){
        float2 o=sqrt((float(i)+.1)/12.)*.018*float2(cos(2.39996*float(i)),sin(2.39996*float(i)));
        float d=near.sample(nearestClamp,uv+o*float2(.5,-.5));
        if(d<z+dot(slope,o)){blockers+=1.;depth+=d;}
    }
    float wide=blockers>0.?clamp((z-depth/blockers)*.044,texel*.8,.018):texel*.8;
    float lit=0.;
    for(int i=0;i<20;i++){
        float2 o=sqrt((float(i)+.5)/20.)*wide*float2(cos(2.39996*float(i)),sin(2.39996*float(i)));
        lit+=near.sample_compare(s,uv+o*float2(.5,-.5),z+dot(slope,o));
    }
    return lit*.05;
}
float movingLight(float3 p,float3 n,constant U& u,depth2d<float> local,depth2d<float> near){
    float3 q=focusPos(p+n*(3./(u.focus.w*float(near.get_width()))),u);
    float edge=max(abs(q.x),abs(q.y));
    if(edge>=.98)return localLight(p,n,u,local);
    float lit=closeLight(q,n,u,near);
    return edge<.92?lit:mix(lit,localLight(p,n,u,local),smoothstep(.92,.98,edge));
}
float3 veilPos(float3 p,constant U& u){
    float3 d=(p-u.veil.xyz)*u.veil.w;
    return float3(dot(d,u.lightX.xyz)*39.,dot(d,u.lightY.xyz)*39.,dot(d,u.sun.xyz));
}
// Sunlight that gets through the gas. The map holds how thick the gas is
// along the way, with the first two moments of where, so it also holds inside.
float gasLight(float3 p,constant U& u,texture2d<float> veil){
    float3 q=veilPos(p,u);
    if(max(abs(q.x),abs(q.y))>=1.)return 1.;
    float3 m=veil.sample(linearClamp,q.xy*float2(.5,-.5)+.5,level(0)).rgb;
    if(m.x<.001)return 1.;
    float mean=m.y/m.x,spread=1.8*sqrt(max(.0004,m.z/m.x-mean*mean));
    // Much of what a drop or a grain of soot turns aside still goes on.
    return exp(-.75*m.x*(1.-smoothstep(mean-spread,mean+spread,q.z)));
}
float visibility(float3 p,float3 normal,constant U& u,depth2d<float> shadow){
    // A hull is thinner than the depth bias. Its far side is dark anyway.
    if(u.paint.w<0.&&dot(normal,u.sun.xyz)<=0.)return 0.;
    constexpr sampler s(coord::normalized,address::clamp_to_edge,filter::linear,compare_func::less_equal);
    float3 q=lightPos(p+normal*.012,u);
    float edge=max(abs(q.x),abs(q.y));
    float2 uv=q.xy*float2(.5,-.5)+.5;
    float z=q.z-.000042;
    float vis=0.;
    for(int i=0;i<4;i++){
        float2 offset=float2((i&1)-.5,(i>>1)-.5);
        vis+=shadow.sample_compare(s,uv+offset*(1.4/float(shadow.get_width())),z);
    }
    return mix(.25*vis,1.,smoothstep(.91,1.,edge));
}
Hit placed(uint vid,Vertex a,constant U& u,device const float2* support){
    float3 p=anchored(a,support);
    float3 n=normalize(unpack(a.normal).zyx*2.-1.);
    if((a.attrs&255)==Wheel){
        float2 q=p.xy-float2(1.35,1.64);
        float angle=-u.eye.w*.284,c=cos(angle),s=sin(angle);
        float2x2 rot=float2x2(float2(c,s),float2(-s,c));
        p.xy=rot*q+float2(1.35,1.64);
        n.xy=rot*n.xy;
    }
    // A wound lies in the surface it marks. Lift it just clear of that.
    if((a.attrs&255)==Wound)p+=normalize(u.eye.xyz-p)*(.0006+.0011*length(u.eye.xyz-p));
    bool grained=a.normal>>31;
    float flex=grained||(a.attrs&255)==Stone||(a.attrs&255)==Flesh?0.:float((a.attrs>>8)&255)/255.;
    if(flex>0.&&(a.attrs&255)!=Earth){
        float t=(a.attrs&255)==Leaf?u.paint.z:u.eye.w;
        float w=sin(p.x*.84+p.z*.37+t*1.51)+.48*sin(p.z*1.6+t*2.39+p.y);
        p.xz+=float2(.037,.019)*flex*w;
    }
    // A flower goes down into the grass where that ends, about 32 m away.
    // Butterflies have petals too, but those carry no mark.
    if((a.attrs&255)==Petal&&a.albedo>>24&&u.hydro.x>0.)p.y-=1.3*smoothstep(25.,32.,length(p.xz-u.eye.xz));
    Hit h;
    h.rest=a.p;h.bary=float2(vid%3==0,vid%3==1);
    if(((a.attrs&255)==Leaf||(a.attrs&255)==Fallen)&&u.paint.y!=1.){
        uint chart=a.albedo>>24;
        h.bary=chart?float2(float(chart>>4)/15.,(float(chart&15)-8.)/6.):float2(-1.,0.);
    }
    h.p=p;h.n=n;h.color=unpack(a.albedo);h.attrs=a.attrs;
    if(grained){
        // Place in the original stem. See Engine/grain.rs.
        int x=int((a.attrs>>8)&1023)-512,z=int((a.albedo>>24)|((a.normal>>24)&3)<<8)-512;
        h.rest=float3(float(x)/800.,float(a.attrs>>19)/256.,float(z)/800.);
        h.attrs=(a.attrs&255)|Grained|((a.normal>>26)&31)<<8|((a.attrs>>18)&1)<<13;
    }else if((a.attrs&255)==Leaf||(a.attrs&255)==Fallen)h.attrs=(a.attrs&255)|((a.normal>>24)&127)<<8;
    else if((a.attrs&255)==Stone&&a.albedo>>24)h.attrs=Stone|(a.albedo>>24)<<8|(a.attrs>>16?Anchored:0);
    h.position=project(p,u);
    h.clip=u.axis.w==1.?p.y-u.hydro.y+.01:1.;
    return h;
}
// Where the parts of machines are now, so that a mark stays put on its part.
struct Part { float3 origin,x,y,z; };
// The other bytes of a worked surface say how it looks. It has no wind, soil
// or grain in them.
Hit finished(uint vid,Vertex a,constant U& u,device const Part* parts){
    Hit h;
    h.p=h.rest=a.p;h.n=normalize(unpack(a.normal).zyx*2.-1.);
    h.bary=float2(vid%3==0,vid%3==1);h.color=unpack(a.albedo);h.attrs=a.attrs;
    uint part=a.albedo>>24;
    if(part&&part<=uint(u.state.z)){
        Part k=parts[part-1];
        float3 d=h.p-k.origin;
        h.rest=float3(dot(d,k.x),dot(d,k.y),dot(d,k.z));
    }
    h.position=project(h.p,u);
    h.clip=u.axis.w==1.?h.p.y-u.hydro.y+.01:1.;
    return h;
}
#define STREAM uint vid [[vertex_id]],device const Vertex *v [[buffer(0)]],constant U& u [[buffer(1)]],device const float2* support [[buffer(2)]], \
               device const Part* parts [[buffer(5)]]
vertex Hit geometry(STREAM){
    if((v[vid].attrs&255)==Finish)return finished(vid,v[vid],u,parts);
    return placed(vid,v[vid],u,support);
}
// Leaves and wounds are cut out per pixel. A pass that can discard gives up
// the hardware's hidden surface removal, so they are drawn after the rest.
// Both passes read the same stream and drop the triangles of the other.
bool cutout(Vertex a){
    uint m=a.attrs&255;
    return m==Wound||((m==Leaf||m==Fallen)&&((a.normal>>24)&127));
}
vertex Hit solid(STREAM){
    if((v[vid].attrs&255)==Finish)return finished(vid,v[vid],u,parts);
    if(cutout(v[vid])){Hit h={};h.position=float4(0,0,-1,1);return h;}
    return placed(vid,v[vid],u,support);
}
vertex Hit pierced(STREAM){
    if(!cutout(v[vid])){Hit h={};h.position=float4(0,0,-1,1);return h;}
    return placed(vid,v[vid],u,support);
}
#undef STREAM
vertex Screen full(uint id [[vertex_id]]){
    float2 p=float2((id<<1)&2,id&2);
    return {float4(2.*p-1.,1,1),p*2.-1.};
}
#include "Weather.metal"
// Stars, a band of faint ones, and a planet below.
float3 space(float3 d,constant U& u){
    float l=max(0.,dot(u.sun.xyz,d));
    float3 a=abs(d);
    float2 face=a.x>a.y&&a.x>a.z?d.yz/d.x:a.y>a.z?d.xz/d.y+7.:d.xy/d.z+15.;
    float2 cell=floor(face*150.),at=fract(face*150.)-.5;
    float seed=hash(cell);
    float star=step(.988,seed)*(1.-smoothstep(.05,.34,length(at)))*(.35+.65*hash(cell+3.7));
    float3 color=float3(.006,.008,.016)+star*mix(float3(.72,.83,1.),float3(1.,.86,.68),hash(cell+9.1));
    color+=float3(.03,.028,.045)*pow(saturate(1.-abs(dot(d,normalize(float3(.3,.8,.52))))*2.2),2.)*fbm(face*5.);
    float3 centre=normalize(float3(-.32,-.62,-1.));
    float c=dot(d,centre),r=.83;
    if(c>r){
        float2 q=float2(dot(d,normalize(cross(centre,float3(0,1,0)))),dot(d,normalize(cross(centre,cross(centre,float3(0,1,0))))))/sqrt(1.-r*r);
        float3 n=normalize(float3(q,sqrt(max(0.,1.-dot(q,q)))));
        float land=smoothstep(.5,.55,fbm(n.xy*3.1+4.));
        float3 ground=mix(float3(.045,.2,.42),float3(.24,.36,.19),land);
        ground=mix(ground,float3(.93,.95,.97),.85*smoothstep(.54,.66,fbm(n.xy*float2(3.6,6.2)+21.)));
        float day=smoothstep(-.12,.7,dot(n,normalize(float3(-.55,-.35,.62))));
        color=ground*(.02+day)+float3(.16,.36,.62)*pow(1.-n.z,5.)*day;
    }else color+=float3(.12,.3,.6)*exp((c-r)*220.)*.4;
    return color+float3(1.,.97,.9)*(3.*smoothstep(.9994,.9997,l)+.35*pow(l,400.));
}
float3 atmosphere(float3 d,constant U& u){
    if(u.paint.w<0.)return space(d,u);
    float l=max(0.,dot(u.sun.xyz,d));
    if(u.sun.w==0.&&u.paint.x>0.)return seaSky(d,u.eye.w,l);
    float3 horizon=float3(1.0,.94,.785);
    float3 sky=mix(horizon,float3(.24,.741,.936),smoothstep(-.06,.3,d.y));
    sky=mix(sky,float3(.063,.38,.728),smoothstep(.13,.95,d.y));
    if(d.y>0.&&u.sun.w==0.){
        float2 plane=d.xz/(d.y+.04);
        float2 coord=plane*.95+float2(2.5+u.eye.w*.009,-4.);
        float cl=fbm(coord)+.065*noise(coord*12.);
        float fill=smoothstep(.59,.61,cl);
        float lip=saturate((fbm(coord*1.062+.06)-.48)*5.);
        float3 clouds=mix(float3(1.09,1.045,.91),float3(.73,.81,.907),floor(lip*4.)*.25);
        sky=mix(sky,clouds,fill*smoothstep(.024,.158,d.y)*.93);
    }
    if(u.sun.w==1.){
        sky=mix(float3(1.046,.768,.421),float3(.435,.592,.75),smoothstep(-.19,1.,d.y));
        sky+=float3(.74,.38,.12)*pow(l,7.);
    }
    if(u.sun.w==2.){
        float3 moonDir=normalize(float3(.234,.293,-1.));
        float radius=length(d-moonDir);
        float halo=exp(-radius*5.);
        float3 dusk=mix(float3(1.06,.485,.325),float3(.493,.336,.647),smoothstep(.016,.31,d.y));
        dusk=mix(dusk,float3(.082,.11,.355),smoothstep(.21,.608,d.y));
        float2 uv=d.xz/(d.y+.13);
        float wisps=fbm(uv*float2(.81,2.31)+float2(u.eye.w*.012,3.45));
        dusk+=smoothstep(.594,.615,wisps)*float3(.192,.078,.076);
        float stars=step(.996,hash(floor(uv*96.)))*smoothstep(.21,.47,d.y);
        dusk+=float3(1.,.77,.45)*stars+halo*float3(.82,.457,.136);
        return mix(dusk,float3(1.23,1.15,.817),1.-smoothstep(.077,.081,radius));
    }
    return sky+float3(1.,.81,.47)*(.2*pow(l,6.)+.65*pow(l,120.)+2.*smoothstep(.9991,.9995,l));
}
fragment float4 sky(Screen in [[stage_in]],constant U& u [[buffer(1)]]){
    return float4(atmosphere(normalize(unproject(in.uv,u)),u),1);
}
float3 haze(float3 color,float3 v,float d,constant U& u){
    if(u.paint.w<0.)return color;
    float glare=pow(saturate(dot(v,u.sun.xyz)),5.);
    float3 mist=mix(float3(.625,.814,.948),float3(1.,.875,.689),glare);
    float fog=1.-exp(-max(d-2.,0.)*.0078);
    if(u.sun.w==1.){
        mist=mix(float3(.56,.553,.639),float3(1.1,.674,.26),.83*pow(saturate(dot(v,normalize(float3(-.74,.34,-.69)))),4.));
        fog=1.-exp(-max(d-1.,0.)*.023);
    }
    if(u.sun.w==2.){
        float a=pow(saturate(dot(v,normalize(float3(.23,.16,-1.)))),6.);
        mist=mix(float3(.307,.296,.589),float3(.935,.421,.436),a*.88);
        fog=1.-exp(-max(d-1.,0.)*.0144);
    }
    return mix(color,mist,fog);
}
#include "Material.metal"
#include "Pigment.metal"
// Depth-tested world-space ink. Leave the visible grain and old cracks
// under the preview, with a stronger rim and a solid contact line.
fragment float4 strikeMarker(Hit i [[stage_in]]){
    if(i.attrs==22u)return float4(1.22,1.27,1.31,.28);
    if(i.attrs==21u)return float4(1.28,1.36,1.42,.83);
    return float4(2.4,2.4,2.4,1.);
}
#include "Finish.metal"
// What a pipeline can meet. Code for a surface it never draws would still
// take registers from every pixel.
enum Drawn {Solids,Cutouts,Soil,Plain};
// Warm surfaces are lit by hot things nearby, stand in the shade of gas, have a
// close shadow map or are worked. Without any of that the shorter code will do.
template<Drawn Kind,bool Warm> float4 shadeSurface(Hit i,constant U& u,depth2d<float> shadow,depth2d<float> local,depth2d<float> fine,depth2d<float> near,texture2d<float> veil,
                                       texture2d<float> grid={},texture2d_array<float> leaves={}){
    float3 v=i.p-u.eye.xyz;
    float d=length(v);
    v/=d;
    float3 n=normalize(i.n);
    uint m=i.attrs&255;
    if(m==20u)return float4(2.4,2.4,2.4,1.);
    if(m==21u)return float4(.93,.96,1.,1.);
    float3 albedo=i.color;
    float gloss=0.;
    uint kind=(m==Leaf||m==Fallen)?(i.attrs>>8)&127:0;
    constexpr bool Cut=Kind==Cutouts;
    bool natural=Kind!=Soil&&Kind!=Plain&&(i.attrs&Grained)&&(!Warm||m!=Finish)&&u.paint.y==0.;
    bool soil=(Kind==Soil||Kind==Solids)&&m==Earth&&u.paint.x==2.&&u.paint.y==0.;
    bool mineral=Kind==Solids&&m==Stone&&(natural||(i.attrs>>8)&255)&&u.paint.y==0.;
    if(mineral){
        // A loose stone keeps its own frame. Bedrock is fixed in the world.
        uint type=natural?(i.attrs>>8)&3:((i.attrs>>8)&7)-1;
        bool fresh=natural?(i.attrs>>10)&1:(i.attrs>>11)&1;
        bool mossy=!natural&&((i.attrs>>12)&1);
        float pixel=length(fwidth(i.rest))*.6;
        Skin s=rockface(i.rest,n,type,fresh,mossy,i.color,pixel,u.hydro.x>0.||u.sun.w>0.?-99.:0.);
        if((i.attrs&Anchored)&&!fresh)s.albedo=mix(s.albedo,float3(.50,.27,.16),oreVein(i.rest,pixel));
        albedo=s.albedo;
        n=relief(n,i.p,s.height);
        gloss=s.gloss;
        natural=true;
    }else if(Cut&&m==Wound){
        if(u.paint.y!=0.)discard_fragment();
        uint3 c=uint3(round(i.color*255.));
        float3 q=float3(i.rest.x,(i.rest.y-16.)*.25,i.rest.z);
        Skin s=wound(q,c.b|c.g<<8|c.r<<16,speciesOf(i.attrs),(i.attrs>>10)&7,length(fwidth(q))*.6,u.state.x);
        if(s.height<-1.)discard_fragment();
        albedo=s.albedo;
        n=relief(n,i.p,s.height);
        gloss=s.gloss;
    }else if(soil){
        float pixel=length(fwidth(i.p))*.6;
        float dry=i.p.y-(u.hydro.x>0.?u.hydro.y:0.);
        Skin s=groundface(i.p,n,(i.attrs>>8)&255,i.color,pixel,dry,u.sun.w==1.,grid);
        albedo=s.albedo;
        n=relief(n,i.p,s.height);
        gloss=s.gloss;
        natural=true;
    }else if(natural){
        uint species=speciesOf(i.attrs),girth=(i.attrs>>10)&7;
        float pixel=length(fwidth(i.rest))*.6;
        Skin s=m==Handle?timber(i.rest,species,girth,pixel):bark(i.rest,species,girth,pixel);
        // The mesh colour keeps age, scorching and stains.
        albedo=m==Handle?s.albedo*mix(float3(1.),i.color/max(.05,max(i.color.r,max(i.color.g,i.color.b))),.35)
                        :s.albedo*clamp(i.color/barkTone[species],.55,1.7);
        n=relief(n,i.p,s.height);
        gloss=s.gloss;
    }
    if(Cut&&kind&&u.paint.y==0.&&i.bary.x>=0.){
        float3 across=dfdx(i.p);
        Blade b=foliage(i.bary,kind,leaves);
        // Ending here also saves the light and shadow of an empty pixel. On
        // plates seen edge-on the GPU keeps a few of these pixels. Zero made
        // them black specks, so they get the colour of a leaf in shade. It has
        // to be a constant: anything computed came out different every frame.
        if(b.cover<.5){discard_fragment();return float4(.15,.25,.25,1.);}
        uint species=(kind&7)-1;
        float3 leafy=albedo*(.60+.72*b.tone);
        leafy=mix(leafy,leafy*(broadleaved(species)?float3(1.13,.94,.70):float3(.92,1.05,1.10)),b.tone-.4);
        albedo=mix(leafy,species==Maple?float3(.38,.25,.15):broadleaved(species)?float3(.36,.31,.17):species==Fir?float3(.27,.225,.165):float3(.33,.245,.165),b.rib);
        n=normalize(n+.42*clamp(b.lift,-1.,1.)*normalize(cross(n,across+1.e-6)));
    }
    float ndl=dot(n,u.sun.xyz);
    float lit=visibility(i.p,n,u,shadow);
    lit=min(lit,detailShadow(i.p,n,u,fine));
    if(Warm&&u.focus.w>0.)lit*=movingLight(i.p,n,u,local,near);
    else lit*=localLight(i.p,n,u,local);
    if(Warm&&u.veil.w>0.)lit*=gasLight(i.p,u,veil);

    if(u.paint.y==1.){
        float3 bc=float3(i.bary,1.-i.bary.x-i.bary.y);
        float3 dd=bc/max(float3(.0001),fwidth(bc));
        float edge=smoothstep(.14,.94,min(dd.x,min(dd.y,dd.z)));
        float3 plain=float3(.644,.762,.781)*(.487+.463*lit*saturate(ndl));
        return float4(mix(float3(.058,.126,.18),plain,edge),1.);
    }
    if(u.paint.y==2.){
        if(m==Earth){
            uint key=(i.attrs>>8)&255;
            const float3 layer[]={float3(.22),float3(.917,.742,.34),float3(.529,.369,.203),float3(.785,.256,.187),float3(.58,.64,.692)};
            return float4(layer[min(key,4u)]*(.588+.42*saturate(ndl)),1.);
        }
        return float4(i.color*.26,1.);
    }
    if(u.paint.y==3.)return float4(n*.5+.5,1.);
    if(u.paint.x>0.&&!natural&&!kind&&m!=Flesh)albedo=pigment(i,m,albedo,d,ndl,u);
    else if(natural||kind)albedo=wetPigment(i,m,albedo,d,u);
    float skyLight=saturate(n.y*.5+.5);
    float3 ambient=mix(float3(.33,.288,.34),float3(.49,.622,.805),skyLight);
    float3 diffuse=float3(.707,.557,.318)*saturate(ndl+.12);
    // Light under a real sky: neutral shade, warm ground bounce.
    bool soft=u.paint.x==2.;
    if(soft){
        ambient=mix(float3(.285,.262,.222),float3(.455,.545,.655),skyLight);
        diffuse=float3(.80,.675,.475)*saturate(ndl);
    }
    if(m==Leaf||m==Petal||m==Grass){
        diffuse=float3(.75,.574,.286)*saturate(.37+ndl*.8);
    }
    if(m==Flesh){
        // Light travels through skin before it leaves, red farthest. The edge
        // of a shadow on a limb is therefore soft and warm.
        const float3 spread=float3(.34,.12,.05);
        diffuse=(soft?float3(.80,.675,.475):float3(.707,.557,.318))*saturate((ndl+spread)/(1.+spread));
    }
    if((m==Earth||m==Stone)&&!mineral&&!soil){
        float2 patch=floor(i.p.xz*22.)+floor(i.p.y*22.)*float2(31,17);
        float g=hash(patch);
        if(m==Stone)albedo*=1.+(g-.5)*.19*(1.-smoothstep(3.,10.,d));
        float wet=1.-smoothstep(.04,.33,i.p.y+.07*g);
        albedo=mix(albedo,albedo*float3(.72,.731,.76),wet);
    }
    if(u.sun.w==0.){
        diffuse*=float3(.895,.868,.88);
        ambient*=float3(1.073,1.007,1.083);
        if(m==Leaf)ambient+=float3(.053,.079,.052);
    }
    if(u.sun.w==1.){
        diffuse*=float3(1.48,1.03,.66);
        ambient*=float3(1.05,.93,1.01);
        if(m==Leaf){
            ambient+=float3(.268,.17,.095);
            ambient*=1.+.29*saturate(n.y);
        }
        if(m==Leaf)diffuse+=float3(.57,.37,.16)*pow(saturate(dot(v,u.sun.xyz)),2.);
    }
    if(u.sun.w==2.){
        diffuse*=float3(1.66,.98,1.14);
        ambient*=float3(.78,.677,1.13);
        if(m==Petal||m==Leaf)ambient+=float3(.121,.053,.088);
        if(u.paint.w>0.)for(int k=0;k<6;k++){
            float3 l=u.lights[k]-i.p;
            float d2=dot(l,l);
            float w=saturate(dot(n,normalize(l))*.6+.44)*max(0.,1.-d2*.096);
            ambient+=float3(1.84,.829,.27)*w/(.61+.81*d2);
        }
    }
    if(u.paint.x==1.||u.paint.x==3.){
        diffuse=mix(diffuse,floor(diffuse*5.+.52)*.2,.6);
        lit=mix(lit,smoothstep(.17,.77,lit),.42);
    }
    if(Warm&&Kind==Solids&&m==Finish)return float4(haze(worked(i,n,v,albedo,ambient,diffuse,lit,u),v,d,u),1.);
    float3 color=albedo*(ambient+diffuse*lit);
    color+=(soft?float3(.008,.011,.016):float3(.016,.027,.065))*(1.-lit);
    if(m==Steel){
        float fresnel=pow(1.-abs(dot(n,v)),3.);
        float3 bounce=reflect(v,n);
        color=albedo*(.51+.27*lit+.205*bounce.y)+float3(.5,.64,.719)*fresnel;
        color+=float3(1.,.8,.584)*pow(saturate(dot(bounce,u.sun.xyz)),22.);
    }
    if(m==Flesh){
        // Dry skin has a broad faint sheen. Blood and open tissue shine.
        float wet=float((i.attrs>>8)&255)/255.;
        float shine=pow(saturate(dot(reflect(v,n),u.sun.xyz)),mix(9.,70.,wet));
        float rim=pow(1.-saturate(-dot(n,v)),4.);
        color+=float3(1.,.93,.82)*shine*lit*mix(.05,.62,wet*wet)+ambient*rim*mix(.07,.22,wet);
    }
    if(m==Handle)color+=albedo*(natural?.06:.3);
    if(gloss>0.)color+=float3(1.,.93,.8)*gloss*lit*pow(saturate(dot(reflect(v,n),u.sun.xyz)),24.);
    if(m==Loose)color+=albedo*.141;
    if(m==Lamp)color=albedo*float3(1.78,1.43,1.18);
    if(m==Bloom)color=albedo*1.16;
    if(m==Falls){
        float t=u.eye.w;
        float cascade=noise(i.p.xy*float2(9.,.86)+float2(.0,t*3.2));
        float light=step(.6,cascade);
        color=albedo*float3(.72,.84,1.09)*(.93+.27*light);
    }
    if(m==Highland)color=mix(color,float3(.73,.868,1.0),.28);
    if(Warm&&u.state.y>0.)color+=lampLight(i.p,n,-v,albedo,float3(.04),max(.3,.62-gloss),u);
    color=haze(color,v,d,u);
    return float4(color,1);
}
#define LIGHT constant U& u [[buffer(1)]],depth2d<float> shadow [[texture(0)]],depth2d<float> local [[texture(4)]],depth2d<float> fine [[texture(6)]], \
    depth2d<float> near [[texture(8)]],texture2d<float> veil [[texture(9)]]
fragment float4 surface(Hit i [[stage_in]],LIGHT,texture2d<float> grid [[texture(12)]]){return shadeSurface<Solids,false>(i,u,shadow,local,fine,near,veil,grid);}
fragment float4 surfaceWarm(Hit i [[stage_in]],LIGHT,texture2d<float> grid [[texture(12)]]){return shadeSurface<Solids,true>(i,u,shadow,local,fine,near,veil,grid);}
fragment float4 piercedSurface(Hit i [[stage_in]],LIGHT,texture2d_array<float> leaves [[texture(7)]]){
    return shadeSurface<Cutouts,false>(i,u,shadow,local,fine,near,veil,{},leaves);
}
fragment float4 piercedSurfaceWarm(Hit i [[stage_in]],LIGHT,texture2d_array<float> leaves [[texture(7)]]){
    return shadeSurface<Cutouts,true>(i,u,shadow,local,fine,near,veil,{},leaves);
}
// Grass blades and skin.
fragment float4 plainSurface(Hit i [[stage_in]],LIGHT){return shadeSurface<Plain,false>(i,u,shadow,local,fine,near,veil);}
fragment float4 plainSurfaceWarm(Hit i [[stage_in]],LIGHT){
    return shadeSurface<Plain,true>(i,u,shadow,local,fine,near,veil);
}
#include "Grove.metal"
// Bed, distant ground and valley pages emit flat soil triangles in world
// space. Interpolate only position and carry the three packed face words.
struct Ground {
    float4 position [[position]];
    float3 p;
    float3 normal;
    float3 color;
    uint attrs [[flat]];
    float clip [[clip_distance]];
};
vertex Ground ground(uint vid [[vertex_id]],uint cell [[instance_id]],
                     device const Vertex *v [[buffer(0)]],constant U& u [[buffer(1)]]){
    // Each intact valley fan is one instance. All other draws use cell 0.
    Vertex a=v[vid+18*cell];
    Ground h;
    h.p=a.p; h.normal=unpack(a.normal).zyx*2.-1.; h.color=unpack(a.albedo); h.attrs=a.attrs;
    h.position=project(h.p,u);
    h.clip=u.axis.w==1.?h.p.y-u.hydro.y+.01:1.;
    return h;
}
Hit onGround(Ground i){
    Hit h;
    h.p=h.rest=i.p; h.n=normalize(i.normal);
    h.color=i.color; h.attrs=i.attrs; h.bary=0.;
    return h;
}
fragment float4 groundSurface(Ground i [[stage_in]],LIGHT,texture2d<float> grid [[texture(12)]]){return shadeSurface<Soil,false>(onGround(i),u,shadow,local,fine,near,veil,grid);}
fragment float4 groundSurfaceWarm(Ground i [[stage_in]],LIGHT,texture2d<float> grid [[texture(12)]]){return shadeSurface<Soil,true>(onGround(i),u,shadow,local,fine,near,veil,grid);}
#include "Human.metal"
float3 water(float3 scene,float3 p,float3 ray,float thickness,float2 uv,constant U& u,
             depth2d<float> shadow,texture2d<float> reflected,depth2d<float> fine,float sunlit){
    float time=u.eye.w;
    float2 q=p.xz;
    float far=smoothstep(5.,58.,length(p-u.eye.xyz));
    float wave=noise(q*float2(1.35,3.1)+float2(time*.28,time*.53));
    float swell=noise(q*float2(.41,.73)-float2(.14,.21)*time);
    float small=noise(q*float2(4.,12.)-float2(.7,1.13)*time);
    float r=wave*.6+swell*.27+small*.13;
    float2 ripples=float2((wave-.5)*.026,(r-.5)*.113);
    float3 reflection=reflected.sample(linearClamp,uv+ripples*(1.-.62*far)*min(1.,thickness*3.)).rgb;
    if(u.hydro.x>0.)reflection=mix(reflection,atmosphere(reflect(ray,float3(0,1,0)),u),
                                  smoothstep(.12,2.5,abs(p.y-u.hydro.y)));
    float3 shallow=float3(.109,.806,.787);
    float3 deep=float3(.032,.35,.615);
    if(u.sun.w==1.){
        shallow=float3(.136,.424,.42);
        deep=float3(.102,.221,.324);
    }
    if(u.sun.w==2.){
        shallow=float3(.087,.507,.539);
        deep=float3(.12,.116,.38);
    }
    if(u.hydro.x>0.){
        float warmth=u.basin.y;
        float silt=saturate(.52*u.basin.z+.38*warmth);
        if(u.basin.w==3.)silt*=.14;
        shallow=mix(float3(.085,.619,.73),float3(.23,.476,.315),silt);
        deep=mix(float3(.022,.265,.451),float3(.032,.212,.198),silt);
        if(u.basin.w==1.)deep=float3(.042,.19,.271);
    }
    if(u.paint.x==2.){
        // Clear water takes its colour from depth, not from dye.
        shallow=mix(shallow,float3(dot(shallow,float3(.3,.59,.11))),.34)*.74;
        deep=mix(deep,float3(dot(deep,float3(.3,.59,.11))),.22)*.82;
    }
    float3 tint=mix(shallow,deep,saturate(far+(swell-.5)*.28));
    float vis=visibility(p,float3(0,1,0),u,shadow);
    vis=min(vis,detailShadow(p,float3(0,1,0),u,fine));
    vis*=sunlit;
    float glow=smoothstep(.62,.84,r);
    float3 trans=exp(-float3(1.66,.89,.71)*thickness);
    if(u.sun.w==0.&&u.paint.x>0.&&thickness<7.5){
        float2 bed=q+ray.xz*thickness;
        float c=caustic(bed*2.48+float2(.32*swell+.18*small,.54*wave),time);
        // Two drifting nets of light, so no single one reads as a pattern.
        if(u.paint.x==2.)c=sqrt(c*caustic(bed*3.31+float2(.41*wave-7.,.23*swell),time*1.13+4.))*.62;
        float beam=c*smoothstep(.08,.75,thickness)*(1.-smoothstep(3.3,7.5,thickness));
        scene+=float3(.274,.389,.28)*beam*vis;
        tint+=float3(.069,.11,.089)*beam;
    }
    float3 col=scene*trans+(tint+glow*.14)*(.57+.43*vis)*(1.-trans);
    float fresnel=.095+.655*pow(1.-saturate(-ray.y),4.);
    if(u.sun.w==1.)fresnel=.37+fresnel*.91;
    if(u.sun.w==2.)fresnel=.29+fresnel*.937;
    col=mix(col,reflection,fresnel);
    float foam=1.-smoothstep(.01,.085,abs(thickness-.038-.25*r-.067*sin(time*1.47+q.x*1.8)));
    if(u.paint.x==2.)foam*=smoothstep(.38,.66,noise(q*9.+float2(time*.2,-time*.13)))*.8;
    col=mix(col,float3(.96,1.,.931)*(.73+.27*vis),foam*(.44+.55*small));
    float glint=smoothstep(.802,.847,r*.8+small*.2);
    if(u.paint.x>0.&&u.sun.w==0.){
        float ripple=sin(time*1.72-q.y*2.32+noise(q*.68)*3.93)*.5+.5;
        float lapse=smoothstep(.805,.968,wave*.94+small*.29);
        float detail=smoothstep(.29,1.34,thickness)*(1.-smoothstep(3.8,9.1,thickness));
        col+=float3(.387,.319,.256)*ripple*lapse*detail;
        col=mix(col,float3(.5,.79,.89),smoothstep(49.,145.,length(q)));
    }
    return col+glint*vis*float3(1.,1.,.8);
}
// Positive view-space depth points forward. Sample the hemisphere around
// the reconstructed surface rather than darkening all object silhouettes.
float obscurance(float2 uv,float2 xy,float z,constant U& u,depth2d<float> depth){
    float2 tangent=float2(1./u.right.w,1./u.top.w);
    float3 ray=float3(xy*tangent,-1.);
    float3 p=ray*z;
    float3 dx=dfdx(p),dy=dfdy(p);
    float3 n=normalize(cross(dy,dx));
    if(z>49.||abs(dx.z)+abs(dy.z)>z*.12)return 0.;
    float occlusion=0.;
    const float2 spiral[12]={float2(.138,0.),float2(-.167,.162),float2(.026,-.273),
        float2(.212,.268),float2(-.403,-.074),float2(.39,-.241),float2(-.128,.52),
        float2(-.269,-.526),float2(.626,.238),float2(-.712,.271),float2(.365,-.789),float2(.261,.926)};
    float radius=clamp(.169*u.screen.y*u.top.w/z,3.5,39.);
    for(int i=0;i<12;i++){
        float2 v=round(spiral[i]*radius)/u.screen.xy;
        float sampleZ=viewDepth(depth.sample(nearestClamp,uv+v));
        float3 delta=ray*(sampleZ-z)+float3(v*float2(2.,-2.)*tangent*sampleZ,0.);
        float distance=max(.0001,length(delta));
        float hemi=saturate(dot(n,delta)/distance-.127);
        occlusion+=hemi*(1.-smoothstep(.043,.435,distance));
    }
    return saturate(occlusion*.231)*(1.-smoothstep(26.,49.,z));
}
#include "Light.metal"
#include "Gas.metal"
template<bool Hot> float4 composed(Screen in,constant U& u,depth2d<float> shadow,texture2d<float> scene,depth2d<float> depth,texture2d<float> reflected,
        texture2d<float> glow,depth2d<float> fine,depth2d<float> river,texture2d<float> gas={},texture2d<float> veil={}){
    uint2 pixel=uint2(in.pos.xy);
    float2 uv=in.pos.xy/u.screen.xy;
    float3 color=scene.read(pixel).rgb;
    if(u.paint.y>0.)return float4(color,1.);
    float3 dir=unproject(in.uv,u);
    float z=viewDepth(depth.read(pixel));
    float ao=obscurance(uv,in.uv,z,u,depth);
    color*=1.-float3(.79,.76,.652)*ao;
    float surfaceZ=u.hydro.x>0.?viewDepth(river.read(pixel)):u.eye.y/max(.000001,-dir.y);
    if(surfaceZ<z&&u.paint.w>=0.){
        float3 p=u.eye.xyz+surfaceZ*dir;
        float sunlit=1.;
        if(Hot&&u.veil.w>0.)sunlit=gasLight(p,u,veil);
        color=water(color,p,normalize(dir),min(12.,(z-surfaceZ)*length(dir)),uv,u,shadow,reflected,fine,sunlit);
    }
    if(u.sun.w==2.){
        if(u.paint.w>0.)for(int k=0;k<6;k++){
            float3 delta=u.lights[k]-u.eye.xyz;
            float a=clamp(dot(delta,dir)/dot(dir,dir),.0,z);
            float r=length(dir*a-delta);
            color+=float3(1.,.553,.171)*.69*exp(-r*3.);
        }
    }
    float clear=1.;
    if(Hot){
        float4 g=gas.read(pixel);
        color=color*g.a+g.rgb;
        clear=g.a;
    }
    if(u.paint.x>0.)return float4(paint<Hot>(color,uv,dir,min(z,surfaceZ),in.uv,pixel,u,glow,depth,shadow,clear),1.);
    float l=dot(color,float3(.24,.67,.09));
    color=mix(float3(l),color,1.075);
    color=(color-.45)*1.054+.45;
    color*=1.-.063*dot(in.uv,in.uv);
    return float4(color,1);
}
#define SCENE Screen in [[stage_in]],constant U& u [[buffer(1)]],depth2d<float> shadow [[texture(0)]],texture2d<float> scene [[texture(1)]], \
    depth2d<float> depth [[texture(2)]],texture2d<float> reflected [[texture(3)]],texture2d<float> glow [[texture(5)]], \
    depth2d<float> fine [[texture(6)]],depth2d<float> river [[texture(7)]]
fragment float4 composite(SCENE){return composed<false>(in,u,shadow,scene,depth,reflected,glow,fine,river);}
fragment float4 compositeGas(SCENE,texture2d<float> veil [[texture(9)]],texture2d<float> gas [[texture(10)]]){
    return composed<true>(in,u,shadow,scene,depth,reflected,glow,fine,river,gas,veil);
}
#undef SCENE

// Project only the land and bed to bound every possible reflection sample.
// A small vertical allowance includes depth quantization at the shoreline.
kernel void findWater(depth2d<float,access::read> ground [[texture(0)]],
                      device atomic_uint* bounds [[buffer(0)]],constant U& u [[buffer(1)]],
                      uint2 pixel [[thread_position_in_grid]],uint lane [[thread_index_in_simdgroup]]){
    float2 ndc=(float2(pixel)+.5f)/u.screen.xy*float2(2,-2)+float2(-1,1);
    float drop=max(.000001f,-unproject(ndc,u).y);
    bool visible=u.eye.y<=drop*viewDepth(ground.read(pixel))+.025f;
    uint2 lo=simd_min(visible?pixel:uint2(~0u));
    uint2 hi=simd_max(visible?pixel:uint2(0));
    if(lane==0&&lo.x!=~0u){
        atomic_fetch_min_explicit(bounds,lo.x,memory_order_relaxed);
        atomic_fetch_min_explicit(bounds+1,lo.y,memory_order_relaxed);
        atomic_fetch_max_explicit(bounds+2,hi.x,memory_order_relaxed);
        atomic_fetch_max_explicit(bounds+3,hi.y,memory_order_relaxed);
    }
}

#include "Resolve.metal"
#include "Ink.metal"
