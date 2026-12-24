// Quarter-resolution light pyramid. Preserve energy around tiny glints.
template<bool Hot> float3 highlights(uint2 tile,texture2d<float,access::read> src,texture2d<float,access::read> gas={}){
    float3 sum=0.;
    for(uint i=0;i<4;i++)for(uint j=0;j<4;j++){
        float3 c=src.read(tile*4+uint2(i,j)).rgb;
        if(Hot){
            float4 g=gas.read(tile*4+uint2(i,j));
            c=c*g.a+g.rgb;
        }
        float value=dot(c,float3(.25,.66,.09));
        sum+=c*smoothstep(.68,1.17,value);
    }
    return sum/16.;
}
kernel void extractLight(texture2d<float,access::read> src [[texture(0)]],
                         texture2d<float,access::write> glow [[texture(1)]],
                         uint2 tile [[thread_position_in_grid]]){
    glow.write(float4(highlights<false>(tile,src),1.),tile);
}
kernel void extractFlame(texture2d<float,access::read> src [[texture(0)]],
                         texture2d<float,access::write> glow [[texture(1)]],
                         texture2d<float,access::read> gas [[texture(2)]],
                         uint2 tile [[thread_position_in_grid]]){
    glow.write(float4(highlights<true>(tile,src,gas),1.),tile);
}
float3 halo(float2 uv,texture2d<float> glow){
    constexpr sampler s(coord::normalized,filter::linear,mip_filter::linear,address::clamp_to_edge);
    float3 broad=glow.sample(s,uv,level(3.8)).rgb;
    float3 med=glow.sample(s,uv,level(2.52)).rgb;
    float3 fine=glow.sample(s,uv,level(1.5)).rgb;
    return broad*.11+med*.103+fine*.094;
}
float ordered(uint2 pixel){
    constexpr float pattern[16]={0.,8.,2.,10.,12.,4.,14.,6.,3.,11.,1.,9.,15.,7.,13.,5.};
    return (pattern[(pixel.x&3)+4*(pixel.y&3)]-7.5)/16.;
}
float3 scatteredLight(float3 dir,float z,uint2 pixel,constant U& u,depth2d<float> shadow){
    if(u.sun.w==2.)return 0.;
    float end=min(z,18.);
    if(end<1.)return 0.;
    float trans=0.;
    // The light projection is affine, so march between projected end points.
    float3 origin=lightPos(u.eye.xyz,u);
    float3 stride=(lightPos(u.eye.xyz+dir*end,u)-origin)/14.;
    float first=.5+ordered(pixel)*.92;
    for(int i=0;i<14;i++){
        float3 q=origin+stride*(first+float(i));
        float d=shadow.sample(nearestClamp,q.xy*float2(.5,-.5)+.5);
        trans+=step(q.z,d);
    }
    float forward=pow(saturate(dot(normalize(dir),u.sun.xyz)),4.);
    float l=trans/14.*(1.-exp(-end*.083))*(.085+.263*forward);
    return float3(1.,.795,.487)*l;
}
float edgeAt(float z,float2 uv,constant U& u,depth2d<float> depth){
    if(z>=96.)return 0.;
    float2 texel=1./u.screen.xy;
    float farthest=z;
    for(float s=-1.;s<=1.;s+=2.){
        farthest=max(farthest,viewDepth(depth.sample(nearestClamp,uv+float2(texel.x*s,0.))));
        farthest=max(farthest,viewDepth(depth.sample(nearestClamp,uv+float2(0.,texel.y*s))));
    }
    return smoothstep(.024,.108,(farthest-z)/z)*(1.-smoothstep(26.,96.,z));
}
template<bool Hot> float3 paint(float3 color,float2 uv,float3 dir,float z,float2 ndc,uint2 pixel,
             constant U& u,texture2d<float> glow,depth2d<float> depth,depth2d<float> shadow,float clear){
    bool crisp=u.paint.x==1.||u.paint.x==3.;
    bool soft=u.paint.x>=2.;
    if(soft){
        color+=halo(uv,glow)*(u.sun.w==2.?1.07:.53);
        color+=scatteredLight(dir,z,pixel,u,shadow);
    }
    float l=dot(color,float3(.26,.645,.095));
    float3 shadowInk=mix(float3(.022,.046,.084),float3(.035,.018,.051),step(1.,u.sun.w));
    color=mix(float3(l),color,crisp?1.117:1.029);
    color+=shadowInk*(1.-smoothstep(.12,.65,l));
    color=(color-.43)*1.103+.43;
    color*=1.-.077*dot(ndc,ndc);
    float3 excess=max(float3(0.),color-.835);
    color=min(color,.835)+excess/(1.+4.13*excess);
    if(crisp){
        float edge=z+.003<viewDepth(depth.sample(nearestClamp,uv))?0.:edgeAt(z,uv,u,depth);
        // Smoke hides the outline of what is behind it.
        if(Hot)edge*=clear;
        color=mix(color,shadowInk,edge*(soft?.16:.305));
        float3 steps=soft?float3(37.,39.,35.):float3(18.,21.,19.);
        color=floor(color*steps+.5+(soft?.52:.76)*ordered(pixel))/steps;
    }
    return color;
}
