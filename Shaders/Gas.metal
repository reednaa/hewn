// Flame, smoke, steam and mist. See Engine/cloud.rs. A cloud is marched from
// where the ray enters its outline to the first solid thing behind.
struct Cloud { float4 origin,x,y,z,body,glow,flame,burnt,front,cut,drift; };
enum Outline : uint {Ball,Drum,Box};
constexpr sampler whirling(coord::normalized,address::repeat,filter::linear);

// Eight whirls along each side of the sheet, which repeats without a seam.
constant uint whirlSide=64,whirlCells=8;
float3 leaning(int3 c,int salt){
    uint3 k=uint3(c&int(whirlCells-1));
    uint h=(k.x+k.y*57u+k.z*3251u+uint(salt)*7919u)*0x9e3779b9u;
    h^=h>>15;h*=0x85ebca6bu;h^=h>>13;h*=0xc2b2ae35u;h^=h>>16;
    float z=float(h&1023)/511.5-1.,a=float(h>>10&4095)*(6.2831853/4096.);
    return float3(cos(a),sin(a),0.)*sqrt(max(0.,1.-z*z))+float3(0,0,z);
}
float swirl(float3 p,int salt){
    int3 i=int3(floor(p));
    float3 f=p-float3(i),w=f*f*f*(f*(f*6.-15.)+10.);
    float v[2];
    for(int z=0;z<2;z++){
        float e[2];
        for(int y=0;y<2;y++)e[y]=mix(dot(leaning(i+int3(0,y,z),salt),f-float3(0,y,z)),dot(leaning(i+int3(1,y,z),salt),f-float3(1,y,z)),w.x);
        v[z]=mix(e[0],e[1],w.y);
    }
    return mix(v[0],v[1],w.z);
}
kernel void drawWhirls(texture3d<float,access::write> sheet [[texture(0)]],uint3 at [[thread_position_in_grid]]){
    float3 p=(float3(at)+.5)*(float(whirlCells)/float(whirlSide));
    sheet.write(float4(swirl(p,1),swirl(p,2),0,0)*1.7,at);
}

struct Puff { float4 position [[position]]; float3 p; uint id [[flat]]; };
// The faces of the box around a cloud that the eye looks out through. Between
// two opposite faces both are such, and inside the cloud all six.
float3 farFace(uint vid,float3 eye){
    uint axis=vid/12,k=vid%6;
    float side=vid%12<6?1.:-1.;
    if(eye[axis]*side>1.)return 0.;
    float3 q;
    q[axis]=side;
    q[(axis+1)%3]=k==1||k==2||k==4?1.:-1.;
    q[(axis+2)%3]=k==2||k>=4?1.:-1.;
    return q;
}
float3 within(float3 p,device const Cloud& c){
    return float3(dot(p,c.x.xyz)/dot(c.x.xyz,c.x.xyz),dot(p,c.y.xyz)/dot(c.y.xyz,c.y.xyz),dot(p,c.z.xyz)/dot(c.z.xyz,c.z.xyz));
}
vertex Puff gasBounds(uint vid [[vertex_id]],uint id [[instance_id]],device const Cloud* clouds [[buffer(0)]],constant U& u [[buffer(1)]]){
    device const Cloud& c=clouds[id];
    float3 q=farFace(vid,within(u.eye.xyz-c.origin.xyz,c));
    float3 p=c.origin.xyz+c.x.xyz*q.x+c.y.xyz*q.y+c.z.xyz*q.z;
    return {project(p,u),p,id};
}
// Where a ray is inside the outline.
float2 crossing(float3 o,float3 d,uint form){
    float2 t=float2(-1.e6,1.e6);
    if(form!=Box){
        float3 w=form==Drum?float3(1,0,1):float3(1);
        float a=max(dot(d*w,d),1.e-9),b=dot(o*w,d),h=b*b-a*(dot(o*w,o)-1.);
        if(h<=0.)return float2(1.,0.);
        t=float2(-1.,1.)*(sqrt(h)/a)-b/a;
    }
    if(form!=Ball){
        float3 inv=1./select(d,float3(1.e-7),abs(d)<1.e-7),lo=-inv*o-abs(inv),hi=-inv*o+abs(inv);
        if(form==Drum){lo.xz=lo.y;hi.xz=hi.y;}
        t=float2(max(t.x,max(lo.x,max(lo.y,lo.z))),min(t.y,min(hi.x,min(hi.y,hi.z))));
    }
    return t;
}
float2 opened(float2 t,float3 eye,float3 dir,float4 cut){
    float toward=dot(cut.xyz,dir),above=dot(cut.xyz,eye)-cut.w;
    if(!any(cut.xyz!=0.))return t;
    if(abs(toward)<1.e-6)return above>0.?float2(1.,0.):t;
    float at=-above/toward;
    return toward<0.?float2(max(t.x,at),t.y):float2(t.x,min(t.y,at));
}
// Whirls keep their place in the cloud, so they may grow with it. Small ones
// are carried less far than large ones, so they slip past each other and the
// gas churns as far as it drifts, at any speed of the film.
float whirls(float3 p,device const Cloud& c,int count,texture3d<float> sheet,thread float& big){
    float seed=c.drift.w;
    p-=c.origin.xyz;
    float3 q=p-c.drift.xyz;
    big=sheet.sample(whirling,(q*c.z.w+fract(seed*float3(.7549,.5698,.3141))*8.)*.125).r;
    float n=big*.56;
    if(count>1){
        q=p-c.drift.xyz*.63;
        q=float3(.8*q.x+.6*q.z,q.y,.8*q.z-.6*q.x);
        n+=.29*sheet.sample(whirling,(q*c.z.w*2.13+fract(seed*float3(.3247,.8191,.6180))*8.)*.125).g;
    }
    if(count>2){
        q=p-c.drift.xyz*.42;
        q=float3(q.x,.6*q.y+.8*q.z,.6*q.z-.8*q.y);
        n+=.17*sheet.sample(whirling,(q*c.z.w*4.6+fract(seed*float3(.1459,.2360,.9021))*8.)*.125).r;
    }
    return n;
}
// Share of the full thickness of the gas at a place. Zero at the outline
// when the edge is soft.
float thickness(float3 q,float n,device const Cloud& c,uint form){
    float r=form==Ball?length(q):form==Drum?max(length(q.xz),abs(q.y)):max(abs(q.x),max(abs(q.y),abs(q.z)));
    float soft=c.x.w,uneven=c.y.w;
    float edge=soft>0.?smoothstep(0.,soft,1.-r-uneven*soft*saturate(.42-1.5*n)):1.;
    return edge*saturate(1.+uneven*(1.9*n-.15));
}
// Distance to the front of the flame, negative behind it. A flame bulges
// towards the fresh gas and folds sharply towards the burnt.
float ahead(float3 p,device const Cloud& c,texture3d<float> sheet){
    float reach=length(p-c.flame.xyz)-c.flame.w;
    float deep=c.y.w*min(.5/max(c.z.w,1.e-3),.4*c.flame.w);
    if(deep<=0.)return reach;
    p-=c.origin.xyz;
    float3 q=p-c.drift.xyz,seed=fract(c.drift.w*float3(.7549,.5698,.3141))*8.;
    float a=sheet.sample(whirling,(q*c.z.w+seed)*.125).r;
    float b=sheet.sample(whirling,((p-c.drift.xyz*.63)*c.z.w*2.2+seed.zxy)*.125).g;
    return reach-deep*(sqrt(a*a+.008)+.3*sqrt(b*b+.008)-.4);
}
// Sun on a mote of gas, past everything solid.
float shaded(float3 p,constant U& u,depth2d<float> shadow,depth2d<float> local,depth2d<float> near){
    constexpr sampler s(coord::normalized,address::clamp_to_edge,filter::linear,compare_func::less_equal);
    float3 q=lightPos(p,u);
    float lit=shadow.sample_compare(s,q.xy*float2(.5,-.5)+.5,q.z-.00005);
    if(u.observer.w==0.)return lit;
    bool close=u.focus.w>0.;
    if(close){q=focusPos(p,u);close=max(abs(q.x),abs(q.y))<.98;}
    if(close)return lit*near.sample_compare(s,q.xy*float2(.5,-.5)+.5,min(q.z,.9999)-.0002);
    q=nearPos(p,u);
    return max(abs(q.x),abs(q.y))>.99||q.z>1.?lit:lit*local.sample_compare(s,q.xy*float2(.5,-.5)+.5,q.z-.0005);
}
struct Lit { float4 sum [[color(0)]]; };
fragment Lit gasPixel(Puff in [[stage_in]],device const Cloud* clouds [[buffer(0)]],constant U& u [[buffer(1)]],
                      depth2d<float> shadow [[texture(0)]],depth2d<float> depth [[texture(2)]],depth2d<float> local [[texture(4)]],
                      depth2d<float> river [[texture(7)]],depth2d<float> near [[texture(8)]],texture2d<float> veil [[texture(9)]],
                      texture3d<float> sheet [[texture(11)]]){
    device const Cloud& c=clouds[in.id];
    uint form=as_type<uint>(c.origin.w);
    uint2 pixel=uint2(in.position.xy);
    float3 eye=u.eye.xyz,dir=normalize(in.p-eye);
    float3 o=within(eye-c.origin.xyz,c),d=within(dir,c);
    float2 t=opened(crossing(o,d,form),eye,dir,c.cut);
    float ahead0=dot(u.axis.xyz,dir);
    bool mirror=u.axis.w==1.;
    t.x=max(t.x,nearZ);
    t.y=min(t.y,viewDepth(depth.read(pixel))/ahead0);
    if(mirror){if(dir.y>0.)t.x=max(t.x,(u.hydro.y-eye.y)/dir.y);}
    else if(u.hydro.x>0.)t.y=min(t.y,viewDepth(river.read(pixel))/ahead0);
    else if(u.paint.w>=0.&&dir.y<0.)t.y=min(t.y,-eye.y/dir.y);
    float span=t.y-t.x;
    if(span<=0.){discard_fragment();return {0.};}
    bool burning=c.flame.w>0.;
    int steps=int(clamp(span*c.z.w*(burning?5.:3.)+6.,8.,burning?64.:40.));
    float stride=span/float(steps);
    // Whirls finer than a pixel only cost time.
    float fine=t.x*2./(u.screen.y*u.top.w)*c.z.w;
    int octaves=fine>.4?1:fine>.18?2:3;
    // The offset stays with the pixel, so nothing flickers in a film.
    float first=.5+.9*ordered(pixel);
    float3 sky=skylight(.62,u),sun=sunlight(u);
    float forward=saturate(dot(dir,u.sun.xyz));
    sun*=.62+.55*forward*forward*forward*forward;
    float through=1.;
    float3 sum=0.;
    float at=t.x,dense=0.,gap=0.;
    float3 light=0.;
    bool dark=true;
    for(int i=0;i<=steps+1;i++){
        float next=i==0?t.x:i>steps?t.y:t.x+(float(i)-1.+first)*stride;
        float3 p=eye+dir*next,q=o+d*next;
        float big,n=whirls(p,c,octaves,sheet,big);
        float thick=thickness(q,n,c,form);
        float s=burning?ahead(p,c,sheet):1.;
        if(i==0){at=next;dense=thick;gap=s;continue;}
        float width=next-at,mean=.5*(thick+dense);
        at=next;
        if(width<=0.||mean<=.0005){dense=thick;gap=s;continue;}
        // Share of this stretch that lies behind the front, and the mean
        // light of the front across it. Both are exact for a flat front.
        float behind=burning?saturate(.5-.5*(s+gap)/max(abs(s-gap),1.e-6)):0.;
        if(burning&&s<=0.&&gap<=0.)behind=1.;
        float sheetLight=0.;
        if(burning){
            float w=max(c.front.w,1.e-5),x=clamp(s/w,-20.,20.),y=clamp(gap/w,-20.,20.);
            sheetLight=abs(x-y)>.02?(tanh(x)-tanh(y))/(x-y):1.-tanh(.5*(x+y))*tanh(.5*(x+y));
        }
        float murk=mean*mix(c.body.w,c.burnt.w,behind);
        // What burnt first has been squeezed the most since, and is the hottest.
        float3 warm=mix(float3(.8,.85,1.25),float3(1.3,1.05,.55),smoothstep(0.,.7*c.flame.w,-s));
        float3 fire=mean*mix(c.glow.rgb,c.burnt.rgb*warm*(1.+.9*n),behind)+sheetLight*c.front.rgb;
        float lost=exp(-murk*width);
        // Soot behind the front takes light in and throws hardly any back.
        float bright=mean*c.body.w*(1.-behind);
        if(bright>1.e-4){
            // Light changes slowly along the way, so two stretches share it.
            if(dark||i&1){
            float lit=shaded(p,u,shadow,local,near)*(u.veil.w>0.?pow(gasLight(p,u,veil),.25):1.);
            // The side of a whirl that faces the sun is the brighter one.
            float other;
            whirls(p+u.sun.xyz*(.3/max(c.z.w,.01)),c,1,sheet,other);
            float side=saturate(.62+1.1*c.y.w*(big-other));
            float upper=saturate(.5+.5*dot(q,float3(c.x.y,c.y.y,c.z.y))/max(1.e-5,length(float3(c.x.y,c.y.y,c.z.y))));
            light=sky*(.78+.38*upper)+sun*(lit*side*2.1);
            for(int k=0;k<int(u.state.y);k++){
                float3 l;
                light+=.3*lampAt(u.lamps[k],p,l);
            }
            dark=false;
            }
            fire+=c.body.rgb*light*bright;
        }
        sum+=through*fire*(murk>1.e-4?(1.-lost)/murk:width);
        through*=lost;
        dense=thick;gap=s;
        if(through<.004){through=0.;break;}
    }
    // Air between the eye and the cloud.
    float3 far=c.origin.xyz-eye;
    float away=length(far);
    float3 air=haze(float3(0.),dir,away,u);
    float kept=haze(float3(1.),dir,away,u).r-air.r;
    return {float4(sum*kept+air*(1.-through),through)};
}
// How much gas the sun shines through, seen from the sun.
struct Shade { float4 position [[position]]; float3 p; uint id [[flat]]; };
vertex Shade gasShade(uint vid [[vertex_id]],uint id [[instance_id]],device const Cloud* clouds [[buffer(0)]],constant U& u [[buffer(1)]]){
    device const Cloud& c=clouds[id];
    float3 q=farFace(vid,within(u.sun.xyz*1.e3,c));
    float3 p=c.origin.xyz+c.x.xyz*q.x+c.y.xyz*q.y+c.z.xyz*q.z;
    return {float4(veilPos(p,u).xy,.5,1.),p,id};
}
fragment float4 gasDepth(Shade in [[stage_in]],device const Cloud* clouds [[buffer(0)]],constant U& u [[buffer(1)]],texture3d<float> sheet [[texture(11)]]){
    device const Cloud& c=clouds[in.id];
    uint form=as_type<uint>(c.origin.w);
    float3 o=within(in.p-c.origin.xyz,c),d=within(u.sun.xyz,c);
    float2 t=opened(crossing(o,d,form),in.p,u.sun.xyz,c.cut);
    float stride=(t.y-t.x)/8.;
    if(stride<=0.)discard_fragment();
    float3 m=0.;
    for(int i=0;i<8;i++){
        float3 p=in.p+u.sun.xyz*(t.x+(float(i)+.5)*stride);
        float big,n=whirls(p,c,2,sheet,big);
        float murk=thickness(o+d*(t.x+(float(i)+.5)*stride),n,c,form)*(c.flame.w>0.&&length(p-c.flame.xyz)<c.flame.w?c.burnt.w:c.body.w)*stride;
        float z=veilPos(p,u).z;
        m+=murk*float3(1.,z,z*z);
    }
    return float4(m,0.);
}
