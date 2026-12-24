// Each instance supplies the rigid pose and a few values from the flow
// solver. One page table is bound for an entire batch of identical parts.
struct HumanPose {
    float4 origin, x, y, z, extent, phase, fill, chambers;
};
struct Shell {
    float4 position [[position]];
    float3 local;
    uint index [[flat]];
};
struct HumanPixel {
    float4 color [[color(0)]];
    float depth [[depth(any)]];
};
vertex Shell humanBounds(uint vid [[vertex_id]],uint id [[instance_id]],
                         constant U& u [[buffer(1)]],device const HumanPose* poses [[buffer(3)]]){
    HumanPose p=poses[id];
    float3x3 basis=float3x3(p.x.xyz,p.y.xyz,p.z.xyz);
    float3 dims=p.extent.xyz*8.;
    float3 eye=transpose(basis)*(u.eye.xyz-p.origin.xyz)/p.extent.w;
    // Only the three far faces are needed, including when the eye
    // is inside the bounds of a first-person arm.
    uint axis=vid/6,k=vid%6;
    float3 point;
    point[axis]=eye[axis]<dims[axis]*.5?1.:0.;
    point[(axis+1)%3]=float(k==1||k==2||k==4);
    point[(axis+2)%3]=float(k==2||k>=4);
    point*=dims;
    return {project(p.origin.xyz+basis*(point*p.extent.w),u),point,id};
}
float3 humanNormal(uint tag){
    float2 q=float2(tag%15,tag/15)/7.-1.;
    float3 n=float3(q,1.-abs(q.x)-abs(q.y));
    n.xy+=select(float2(1.),float2(-1.),q>=0.)*saturate(-n.z);
    return normalize(n);
}
template<bool Warm> HumanPixel flesh(Shell in,constant U& u,device const uint* pages,device const HumanPose* poses,depth2d<float> shadow,depth2d<float> local,
                                     depth2d<float> fine,depth2d<float> near,texture2d<float> veil){
    HumanPose pose=poses[in.index];
    float3x3 basis=float3x3(pose.x.xyz,pose.y.xyz,pose.z.xyz);
    float pitch=pose.extent.w;
    float3 eye=transpose(basis)*(u.eye.xyz-pose.origin.xyz)/pitch;
    float3 d=normalize(in.local-eye);
    float3 signD=select(float3(-1.),float3(1.),d>=0.);
    float3 inv=signD/max(abs(d),float3(.000001));
    int3 blocks=int3(pose.extent.xyz),dims=blocks*8;
    float3 enter=select(float3(dims),float3(0),d>=0.);
    float3 t0=(enter-eye)*inv;
    float t=max(max(t0.x,max(t0.y,t0.z)),nearZ/max(.000001,pitch*dot(basis*d,u.axis.xyz)));
    float3 end=(float3(dims)-enter-eye)*inv;
    float stop=min(end.x,min(end.y,end.z));
    float3 face=float3(0.);
    uint cell=0;
    // Skip entire empty bricks. In a nonempty brick advance exactly
    // to the next grid face. The first filled voxel supplies real depth.
    for(int j=0;j<640&&t<stop;j++){
        float3 at=eye+d*(t+.001f);
        int3 q=int3(floor(at));
        if(any(q<0)||any(q>=dims))break;
        int3 b=q>>3;
        uint base=pages[b.x+blocks.x*(b.y+blocks.y*b.z)];
        if(base){
            cell=pages[base+(q.x&7)+8*(q.y&7)+64*(q.z&7)];
            if(cell){
                uint tag=cell>>24;
                if(tag<240)break;
                uint lane=tag-240;
                float fill=lane<3?pose.fill[lane]:pose.chambers[lane-3];
                if(float((cell>>16)&255)/255.<fill)break;
                cell=0;
            }
        }
        float3 step=base?float3(q):float3(b*8);
        step+=select(float3(0.),float3(base?1.:8.),d>=0.);
        float3 next=(step-eye)*inv;
        t=min(next.x,min(next.y,next.z));
        face=select(float3(0.),-signD,next==t);
    }
    if(!cell)discard_fragment();
    float3 point=u.eye.xyz+basis*(d*(t*pitch));
    if(u.axis.w==1.&&point.y<u.hydro.y-.01)discard_fragment();
    float4 projected=project(point,u);
    uint tag=cell>>24;
    float3 normal=face,albedo=unpack(cell);
    if(tag<240){
        float3 smoothN=humanNormal(tag);
        float pixels=u.screen.y*u.top.w*pitch/(2.*projected.w);
        normal=mix(smoothN,face,.12+.56*smoothstep(.7,2.6,pixels));
    }else{
        // Bands advance by actual transported volume. Bright crimson is
        // outgoing blood and cool violet identifies the venous return.
        uint lane=tag-240;
        float along=float(cell&65535)/1000.;
        bool venous=lane==1||lane==4||lane==5;
        float travel=pose.phase[lane<3?lane:3];
        float band=fract(along/.071-travel);
        float highlight=smoothstep(.62,.92,band)*(1.-smoothstep(.94,1.,band));
        if(lane==2)highlight*=.6;
        albedo=venous?mix(float3(.35,.19,.73),float3(.52,.87,1.),highlight)
                     :mix(float3(.88,.045,.085),float3(1.,.71,.28),highlight);
        if(lane==2)albedo*=float3(.84,.85,.91);
        if(lane==3||lane==4)albedo+=.22*pose.chambers[lane-3];
    }
    Hit h;
    h.p=point;h.rest=point;h.n=normalize(basis*normal);
    h.attrs=Loose;h.color=albedo;h.bary=float2(.33);h.position=in.position;h.clip=1;
    float4 color=shadeSurface<Plain,Warm>(h,u,shadow,local,fine,near,veil);
    if(tag>=240)color.rgb+=albedo*.26;
    return {color,projected.z/projected.w};
}
fragment HumanPixel humanPixel(Shell in [[stage_in]],LIGHT,device const uint* pages [[buffer(0)]],device const HumanPose* poses [[buffer(3)]]){
    return flesh<false>(in,u,pages,poses,shadow,local,fine,near,veil);
}
fragment HumanPixel humanPixelWarm(Shell in [[stage_in]],LIGHT,device const uint* pages [[buffer(0)]],device const HumanPose* poses [[buffer(3)]]){
    return flesh<true>(in,u,pages,poses,shadow,local,fine,near,veil);
}
// A person's skin. Each vertex follows up to four bones, blended as dual
// quaternions so that a bend or a twist keeps its volume. See Game/skin.rs.
struct SkinPoint { packed_float3 p; uint normal; uchar4 bones,weights; };
struct Bone { float4 q,d; };
struct Wearer { Bone bones[51]; float4 pale; };
float3 turned(float4 q,float3 p){return p+2.*cross(q.xyz,cross(q.xyz,p)+p*q.w);}
Bone blended(SkinPoint a,device const Wearer& w){
    Bone b{float4(0),float4(0)};
    float4 first=w.bones[a.bones[0]].q;
    for(int i=0;i<4;i++){
        Bone k=w.bones[a.bones[i]];
        float share=float(a.weights[i])*(dot(first,k.q)<0.?-1.:1.);
        b.q+=share*k.q;b.d+=share*k.d;
    }
    float n=1./length(b.q);
    b.q*=n;b.d*=n;
    return b;
}
float3 moved(Bone b,float3 p){return turned(b.q,p)+2.*(b.d.xyz*b.q.w-b.q.xyz*b.d.w+cross(b.q.xyz,b.d.xyz));}
vertex Hit skinned(uint vid [[vertex_id]],device const SkinPoint* v [[buffer(0)]],constant U& u [[buffer(1)]],
                   device const Wearer& w [[buffer(3)]],device const uint* tint [[buffer(4)]]){
    SkinPoint a=v[vid];
    Bone b=blended(a,w);
    uint c=tint[vid],wet=c>>24;
    Hit h;
    h.p=moved(b,a.p);h.rest=a.p;h.n=normalize(turned(b.q,unpack(a.normal).zyx*2.-1.));
    // The eyes keep their colour when the skin turns pale.
    h.color=mix(unpack(c),w.pale.xyz,wet<200?w.pale.w:0.);
    h.attrs=Flesh|wet<<8;h.bary=float2(.33);
    h.position=project(h.p,u);
    h.clip=u.axis.w==1.?h.p.y-u.hydro.y+.01:1.;
    return h;
}
vertex float4 skinnedShadow(uint vid [[vertex_id]],device const SkinPoint* v [[buffer(0)]],constant U& u [[buffer(1)]],
                            device const Wearer& w [[buffer(3)]]){
    return float4(nearPos(moved(blended(v[vid],w),v[vid].p),u),1);
}
vertex float4 skinnedClose(uint vid [[vertex_id]],device const SkinPoint* v [[buffer(0)]],constant U& u [[buffer(1)]],
                           device const Wearer& w [[buffer(3)]]){
    return float4(focusPos(moved(blended(v[vid],w),v[vid].p),u),1);
}
