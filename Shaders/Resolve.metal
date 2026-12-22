// The frame buffer uses display-referred colour. Resolve the scene first and
// render the interface separately so lettering never enters temporal history.
float luma(float3 v){return dot(v,float3(.26,.65,.09));}
float3 spatial(float2 uv,float2 dx,texture2d<float> scene){
    float3 centre=scene.sample(linearClamp,uv).rgb;
    float2 step=dx*.75;
    float nw=luma(scene.sample(linearClamp,uv-step).rgb);
    float ne=luma(scene.sample(linearClamp,uv+float2(step.x,-step.y)).rgb);
    float sw=luma(scene.sample(linearClamp,uv+float2(-step.x,step.y)).rgb);
    float se=luma(scene.sample(linearClamp,uv+step).rgb);
    float lo=min(min(nw,ne),min(sw,se)),hi=max(max(nw,ne),max(sw,se));
    if(hi-lo<max(.026,hi*.105))return centre;
    float2 dir=float2((sw+se)-(nw+ne),(nw+sw)-(ne+se));
    float div=min(abs(dir.x),abs(dir.y))+max(.005,(nw+sw+ne+se)*.035);
    dir=clamp(dir/div,-6.,6.)*dx;
    float3 mid=.5*(scene.sample(linearClamp,uv-dir/6.).rgb+scene.sample(linearClamp,uv+dir/6.).rgb);
    float3 broad=.5*mid+.25*(scene.sample(linearClamp,uv-dir*.5).rgb+scene.sample(linearClamp,uv+dir*.5).rgb);
    float b=luma(broad);
    return mix(centre,b<lo||b>hi?mid:broad,.9);
}
fragment float4 spatialResolve(Screen in [[stage_in]],constant U& u [[buffer(1)]],
                               texture2d<float> src [[texture(0)]]){
    float2 uv=in.uv*float2(.5,-.5)+.5;
    if(u.quality.x==1.)return float4(spatial(uv,1./u.screen.xy,src),1.);
    // Linear filtering at the pixel centre covers all four high-res samples.
    return float4(src.sample(linearClamp,uv).rgb,1.);
}
struct HistoryOutput {
    float4 display [[color(0)]];
    half4 saved [[color(1)]];
};
float3 toLumaChroma(float3 c){
    return float3(dot(c,float3(.25,.5,.25)),(c.r-c.b)*.5,c.g*.5-.25*(c.r+c.b));
}
float3 fromLumaChroma(float3 c){return float3(c.x+c.y-c.z,c.x+c.z,c.x-c.y-c.z);}
fragment HistoryOutput temporalResolve(Screen in [[stage_in]], constant U& u [[buffer(1)]],
        constant U& last [[buffer(2)]],texture2d<float> src [[texture(0)]],
        depth2d<float> depth [[texture(1)]],texture2d<float> prev [[texture(2)]],depth2d<float> river [[texture(3)]]){
    // History and the HUD follow the drawable. Geometry and depth can be
    // smaller on a reduced world setting. Never index those with a display pixel.
    float2 uv=in.uv*float2(.5,-.5)+.5;
    uint2 pixel=min(uint2(uv*u.screen.xy),uint2(u.screen.xy)-1);
    float3 ray=unproject(in.uv+u.screen.zw,u);
    float surface=u.hydro.x>0.?viewDepth(river.read(pixel)):u.eye.y/max(.000001,-ray.y);
    float ground=viewDepth(depth.read(pixel));
    bool water=surface<ground&&u.paint.y==0.;
    float distance=water?surface:ground;
    float4 projected=project(u.eye.xyz+ray*distance,last);
    float2 moved=projected.xy/max(.001,projected.w)-last.screen.zw;
    float2 oldUV=moved*float2(.5,-.5)+.5;
    float3 color=src.sample(linearClamp,uv).rgb;
    float3 current=toLumaChroma(color);
    float4 old=prev.sample(linearClamp,oldUV);
    float nearest=prev.sample(nearestClamp,oldUV).a;
    float mismatch=min(abs(nearest-projected.w),abs(old.a-projected.w))/max(projected.w,.02);
    if(u.quality.y>0.&&projected.w>.012&&all(abs(moved)<.9999)){
        float3 lo=current,hi=current,moment=current,square=current*current;
        float3 blur=0.;
        for(int y=-1;y<=1;y++)for(int x=-1;x<=1;x++){
            if(x==0&&y==0)continue;
            int2 q=clamp(int2(pixel)+int2(x,y),int2(0),int2(u.screen.xy)-1);
            float3 c=toLumaChroma(src.read(uint2(q)).rgb);
            lo=min(lo,c);hi=max(hi,c);
            moment+=c;square+=c*c;
            if(abs(x)+abs(y)==1)blur+=c*.25;
        }
        float3 mean=moment/9.;
        float3 sigma=sqrt(max(float3(0.),square/9.-mean*mean));
        float3 extent=max(sigma*1.38,float3(.009,.004,.004));
        float3 history=clamp(toLumaChroma(old.rgb),max(lo,mean-extent),min(hi,mean+extent));
        float motion=length((oldUV-uv)*u.screen.xy);
        float cut=water?.47:.814;
        float trust=cut*(1.-smoothstep(.031,.29,mismatch)*.81);
        trust*=1.-smoothstep(2.,29.,motion)*.67;
        if(u.paint.y>0.)trust*=.28;
        float3 mixed=mix(current,history,trust);
        color=fromLumaChroma(mixed);
        float3 sharpen=clamp(mixed+(mean-blur)*.21,lo,hi);
        return {float4(fromLumaChroma(sharpen),1.),half4(half3(color),half(distance))};
    }
    return {float4(color,1.),half4(half3(color),half(distance))};
}
