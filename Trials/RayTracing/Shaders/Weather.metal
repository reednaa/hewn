// Rounded heads above flat bases. Coordinates follow the viewing direction so
// camera rotation reveals a continuous sky. Small variations drift in the wind.
float dome(float2 p,float x,float y,float w,float h){
    float2 q=(p-float2(x,y))/float2(w,h);
    return 1.-dot(q,q);
}
float bank(float2 p){
    float v=dome(p,.05,.13,.95,.167);
    v=max(v,dome(p,-.391,.214,.362,.264));
    v=max(v,dome(p,-.174,.336,.268,.317));
    v=max(v,dome(p,.057,.161,.364,.242));
    v=max(v,dome(p,.354,.233,.28,.197));
    v=max(v,dome(p,.53,.171,.192,.156));
    v=max(v,dome(p,-.77,.128,.162,.112));
    return v;
}
float3 cumulus(float3 background,float2 p,float scale,float seed){
    if(abs(p.x)>1.19||p.y<-.156||p.y>.884)return background;
    float2 q=p+seed;
    float warp=fbm(float2(q.x*6.,q.y*8.));
    float granules=noise(q*30.)*.061;
    float2 cloud=p+(float2(warp,noise(q*8.))-.53)*.077;
    float edge=bank(cloud)+(warp-.5)*.71+granules;
    float base=cloud.y+noise(q*float2(1.,22.))*.088-.067;
    float fill=smoothstep(.012,.048,edge)*smoothstep(-.016,.001,base);
    if(fill<.001)return background;
    float self=bank(cloud+float2(-.033,.106))+.77*(warp-.5)+granules;
    float lit=saturate(1.-self);
    float lower=smoothstep(.12,.46,cloud.y-.16*cloud.x);
    float shine=saturate(lit*.66+lower*.63+warp*.35-.08);
    float3 shade=mix(float3(.678,.798,.941),float3(.941,.944,.972),step(.268,shine));
    shade=mix(shade,float3(1.071,1.041,.947),step(.567,shine));
    shade=mix(shade,float3(1.23,1.15,1.04),step(.864,shine));
    return mix(background,shade,fill*scale);
}
float3 seaSky(float3 d,float time,float sun){
    float3 horizon=float3(1.,.897,.731);
    float3 c=mix(horizon,float3(.298,.756,.945),smoothstep(-.068,.22,d.y));
    c=mix(c,float3(.067,.388,.814),smoothstep(.051,.68,d.y));
    c=mix(c,float3(.082,.265,.577),smoothstep(.668,1.,d.y));
    if(d.y>.001&&d.y<.79){
        float a=atan2(d.x,-d.z);
        float2 p=float2(a,d.y);
        p.x+=sin(time*.017)*.086;
        float veil=noise(float2(p.x*3.89,p.y*85.1)+21.92)*.58+noise(p*float2(11.,9.))*.42;
        c+=float3(.094,.092,.071)*smoothstep(.68,.793,veil);
        float2 repeat=float2(fract(p.x*1.75+.5)-.5,p.y-.074);
        c=cumulus(c,repeat*4.26,.49,3.29);
        c=cumulus(c,(p-float2(-.73,.119))*float2(1.99,1.91),.97,8.);
        c=cumulus(c,(p-float2(.636,.1))*float2(2.41,2.63),.947,2.);
        c=cumulus(c,(p-float2(1.86,.127))*1.754,.934,11.22);
        c=cumulus(c,(p-float2(-2.29,.117))*1.548,.928,14.7);
    }
    return c+float3(1.,.802,.55)*(.147*pow(sun,5.)+.73*pow(sun,127.)+2.*smoothstep(.9991,.9995,sun));
}
float caustic(float2 p,float time){
    float2 cell=floor(p);
    float2 f=fract(p);
    float n=3.,s=3.;
    for(int j=-1;j<=1;j++)for(int i=-1;i<=1;i++){
        float2 a=float2(i,j);
        float2 seed=float2(hash(cell+a),hash(cell+a+float2(27,4)));
        float2 d=a-f+.5+.377*sin(6.283*seed+time*.85);
        float dd=dot(d,d);
        s=min(s,max(n,dd));n=min(n,dd);
    }
    return 1.-smoothstep(.0,.157,s-n);
}
